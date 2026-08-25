//! Motor de regras. `Game` é a única coisa que muta estado.
//!
//! Modelo de execução: síncrono com callback. Quando o motor precisa de uma
//! decisão, ele monta uma `Request`, enumera as `Action` legais e chama o
//! `Agent` do jogador na hora. Não há estado suspenso nem continuação — o que
//! elimina a classe de bug mais cara em motor de card game.
//!
//! Divisão de responsabilidade (cada submódulo é dono do seu pedaço):
//!   - `query`    — leitura pura: filtros, seletores, valores, alvos legais
//!   - `layers`   — características atuais de um objeto (CR 613)
//!   - `turn`     — estrutura de turno, prioridade, mudança de zona (CR 117, 500)
//!   - `stack`    — colocar na pilha e resolver (CR 601, 608)
//!   - `cast`     — legalidade de lançamento, custos, mana (CR 601, 202)
//!   - `combat`   — ataque, bloqueio, atribuição do dano (CR 506–511)
//!   - `damage`   — funil único de dano: combate e efeito (CR 119, 120, 615)
//!   - `derived`  — palavra-chave que É habilidade (Equipar, Ciclar) (CR 702)
//!   - `sba`      — ações baseadas em estado (CR 704)
//!   - `commander`— regras próprias de Commander (CR 903)
//!   - `replacement` — efeitos de substituição (CR 614, 616)
//!   - `triggers` — casamento de evento com gatilho (CR 603)
//!   - `resolve`  — interpretador do IR de efeitos
//!   - `viewgen`  — projeção redigida para a UI
use std::sync::Arc;

use rand::SeedableRng;
use rand_chacha::ChaCha8Rng;
use serde::{Deserialize, Serialize};

use crate::action::{Action, ActionError, Request};
use crate::card::CardDatabase;
use crate::ids::{CardDefId, ObjectId, PlayerId};
use crate::ir::Keyword;
use crate::mana::ColorSet;
use crate::state::{GameOutcome, GameState};
use crate::types::TypeLine;
use crate::view::{GameView, MatchEvent, Observer};

pub mod cast;
pub mod combat;
pub mod commander;
pub mod damage;
pub mod derived;
pub mod layers;
pub mod query;
pub mod replacement;
pub mod resolve;
pub mod sba;
pub mod stack;
pub mod triggers;
pub mod turn;
pub mod viewgen;

// ---------------------------------------------------------------------------
// Agente
// ---------------------------------------------------------------------------

/// Quem toma decisões por um jogador. Bot, humano via canal, ou script de teste.
///
/// Recebe `&Game` para poder simular, mas deve consultar `game.view(observer)`
/// para respeitar informação oculta — ver `Observer`.
pub trait Agent: Send {
    fn name(&self) -> &str;
    fn decide(&mut self, game: &Game, request: &Request, legal: &[Action]) -> Action;
    /// Chamado uma vez no fim da partida. Útil para bots que aprendem.
    fn on_game_end(&mut self, _game: &Game, _outcome: GameOutcome) {}
}

/// Agente que sempre escolhe a primeira ação legal. Usado como placeholder
/// durante o swap temporário em `Game::ask`, e como baseline de comparação.
#[derive(Debug, Default)]
pub struct FirstLegalAgent;

impl Agent for FirstLegalAgent {
    fn name(&self) -> &str {
        "first-legal"
    }
    fn decide(&mut self, _game: &Game, _request: &Request, legal: &[Action]) -> Action {
        legal.first().cloned().unwrap_or(Action::PassPriority)
    }
}

// ---------------------------------------------------------------------------
// Características
// ---------------------------------------------------------------------------

/// Características de um objeto depois de aplicar todas as camadas.
/// Nunca ler `CardDef` direto para decidir regra — sempre passar por aqui.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Characteristics {
    pub name: String,
    pub colors: ColorSet,
    pub type_line: TypeLine,
    pub mana_value: u32,
    pub power: i32,
    pub toughness: i32,
    pub loyalty: i32,
    pub keywords: Vec<Keyword>,
    pub controller: PlayerId,
    pub cant_attack: bool,
    pub cant_block: bool,
    pub cant_be_blocked: bool,
    pub prevent_all_damage: bool,
    pub prevent_combat_damage: bool,
    pub prevent_noncombat_damage: bool,
    pub does_not_untap: bool,
}

impl Characteristics {
    pub fn has_keyword(&self, k: &Keyword) -> bool {
        self.keywords.iter().any(|x| x == k)
    }
    pub fn is_creature(&self) -> bool {
        self.type_line.is_creature()
    }
    pub fn remaining_toughness(&self, damage: i32) -> i32 {
        self.toughness - damage
    }
}

// ---------------------------------------------------------------------------
// Configuração
// ---------------------------------------------------------------------------

/// Formato da partida, no que o **motor** precisa saber.
///
/// Standard, Modern e Pauper compartilham exatamente as mesmas regras de motor
/// (20 de vida, sem zona de comando), e diferem só na lista de cartas legal —
/// validação de deck é responsabilidade de outra camada. Por isso os três caem
/// em `Constructed` e só Commander ganha variante própria: variante de enum que
/// não muda comportamento é ramo morto esperando divergir.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum GameFormat {
    #[default]
    Constructed,
    Commander,
}

impl GameFormat {
    /// CR 103.3 / CR 903.7 — vida inicial por formato.
    pub fn default_starting_life(self) -> i32 {
        match self {
            GameFormat::Constructed => 20,
            GameFormat::Commander => 40,
        }
    }
    pub fn is_commander(self) -> bool {
        matches!(self, GameFormat::Commander)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GameConfig {
    /// Regras de motor específicas do formato (zona de comando, taxa, 903.10).
    #[serde(default)]
    pub format: GameFormat,
    pub starting_life: i32,
    pub starting_hand_size: usize,
    pub allow_mulligan: bool,
    /// Trava de segurança para simulação: empata após N turnos.
    pub max_turns: u32,
    /// Trava contra loop infinito de prioridade/gatilho.
    pub max_decisions: u32,
}

impl Default for GameConfig {
    fn default() -> Self {
        GameConfig {
            format: GameFormat::Constructed,
            starting_life: GameFormat::Constructed.default_starting_life(),
            starting_hand_size: 7,
            allow_mulligan: true,
            max_turns: 60,
            max_decisions: 100_000,
        }
    }
}

impl GameConfig {
    /// Configuração base de um formato, com a vida inicial que ele manda.
    pub fn for_format(format: GameFormat) -> GameConfig {
        GameConfig {
            format,
            starting_life: format.default_starting_life(),
            ..GameConfig::default()
        }
    }
    /// CR 903.7 — Commander começa com 40 de vida.
    pub fn commander() -> GameConfig {
        GameConfig::for_format(GameFormat::Commander)
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlayerConfig {
    pub name: String,
    /// Cartas do deck, na ordem em que entram na biblioteca antes do embaralho.
    pub deck: Vec<CardDefId>,
    /// CR 903.6 — comandante deste jogador. Um só por jogador nesta rodada:
    /// Partner e Commander de duas cabeças pedem uma lista e uma regra de
    /// identidade de cor combinada, que ficam para depois.
    #[serde(default)]
    pub commander: Option<CardDefId>,
}

impl PlayerConfig {
    pub fn new(name: impl Into<String>, deck: Vec<CardDefId>) -> PlayerConfig {
        PlayerConfig { name: name.into(), deck, commander: None }
    }
    pub fn with_commander(mut self, commander: CardDefId) -> PlayerConfig {
        self.commander = Some(commander);
        self
    }
}

// ---------------------------------------------------------------------------
// Motor
// ---------------------------------------------------------------------------

pub struct Game {
    pub state: GameState,
    pub db: Arc<CardDatabase>,
    pub rng: ChaCha8Rng,
    pub config: GameConfig,
    pub agents: Vec<Box<dyn Agent>>,
    /// Eventos para a UI, drenados pelo servidor.
    pub match_events: Vec<MatchEvent>,
    pub decisions_made: u32,
    pub seed: u64,
    /// Profundidade da cadeia de efeitos trazidos por uma substituição
    /// (CR 614): entrada no campo, morte substituída, dano substituído e compra
    /// substituída. Zero fora de um evento substituível.
    ///
    /// Existe só como trava. CR 614.5 impede a **mesma** habilidade de se
    /// aplicar duas vezes ao **mesmo** evento, e não impede nada além disso: o
    /// efeito que uma substituição traz pode gerar um evento **novo**, do mesmo
    /// tipo, que a mesma habilidade substitui de novo — uma carta que se
    /// auto-replica ao entrar, um par de cartas que trocam dano entre si, uma
    /// substituição de compra que compra. Sem teto isso recorre até estourar a
    /// pilha nativa, e travar a partida é pior que parar a cadeia e registrar.
    ///
    /// Contador único para os quatro eventos de propósito: o que ele limita é a
    /// recursão de substituição, e ela atravessa os tipos de evento (o efeito
    /// de uma entrada pode causar dano, o do dano pode pôr algo em jogo). Um
    /// contador por evento deixaria a cadeia cruzada sem teto nenhum.
    ///
    /// Não faz parte de `GameState` porque não é estado de jogo — não é
    /// observável por carta nenhuma e não vai para o replay.
    pub replacement_effect_depth: u32,
}

impl Game {
    /// Monta a partida: cria zonas, popula bibliotecas, embaralha e distribui
    /// as mãos iniciais (com mulligan de Londres, se habilitado).
    pub fn new(
        db: Arc<CardDatabase>,
        players: Vec<PlayerConfig>,
        agents: Vec<Box<dyn Agent>>,
        config: GameConfig,
        seed: u64,
    ) -> Result<Game, ActionError> {
        let state = turn::initial_state(&db, &players, &config)?;
        let mut game = Game {
            state,
            db,
            rng: ChaCha8Rng::seed_from_u64(seed),
            config,
            agents,
            match_events: Vec::new(),
            decisions_made: 0,
            seed,
            replacement_effect_depth: 0,
        };
        // CR 903.6 — o comandante sai do deck e vai para a zona de comando
        // antes do embaralho, para que o embaralho não dependa dele.
        commander::setup(&mut game, &players);
        turn::shuffle_all_libraries(&mut game);
        turn::opening_hands(&mut game);
        Ok(game)
    }

    /// Joga a partida inteira. Retorna o resultado.
    pub fn run(&mut self) -> GameOutcome {
        turn::run_game(self);
        self.state.outcome
    }

    /// Pergunta ao agente do jogador. Ponto único de decisão do motor.
    ///
    /// A ação devolvida é validada contra a lista legal; agente que responde
    /// coisa ilegal cai na primeira ação legal em vez de corromper o estado.
    pub fn ask(&mut self, request: Request) -> Action {
        let Some(player) = request.player() else {
            return Action::PassPriority;
        };
        let legal = self.legal_actions_for(&request);
        if legal.is_empty() {
            return Action::PassPriority;
        }
        if legal.len() == 1 {
            self.state.pending = request;
            return legal.into_iter().next().expect("checado acima");
        }

        self.decisions_made += 1;
        if self.decisions_made > self.config.max_decisions {
            turn::force_draw(self, "limite de decisões atingido");
            return legal.into_iter().next().expect("checado acima");
        }

        self.state.pending = request.clone();
        let idx = player.index();
        // Tira o agente da lista para poder emprestar `&Game` imutável.
        let placeholder: Box<dyn Agent> = Box::new(FirstLegalAgent);
        let mut agent = std::mem::replace(&mut self.agents[idx], placeholder);
        let chosen = agent.decide(self, &request, &legal);
        self.agents[idx] = agent;

        if legal.contains(&chosen) {
            chosen
        } else {
            self.state.push_log(
                format!("ação ilegal do agente descartada: {}", chosen.label()),
                Some(player),
            );
            legal.into_iter().next().expect("checado acima")
        }
    }

    /// Ações legais para uma request específica.
    pub fn legal_actions_for(&self, request: &Request) -> Vec<Action> {
        match request {
            Request::GameOver => Vec::new(),
            Request::Priority { player } => cast::priority_actions(self, *player),
            Request::Mulligan { .. } => vec![Action::KeepHand, Action::Mulligan],
            Request::BottomCards { player, count } => {
                turn::bottom_card_options(self, *player, *count)
            }
            Request::DeclareAttackers { player, eligible } => {
                combat::attack_options(self, *player, eligible)
            }
            Request::DeclareBlockers { player, eligible, attackers } => {
                combat::block_options(self, *player, eligible, attackers)
            }
            Request::OrderBlockers { attacker, blockers, .. } => {
                combat::order_options(*attacker, blockers)
            }
            Request::AssignCombatDamage { attacker, blockers, total, .. } => {
                combat::damage_assignment_options(self, *attacker, blockers, *total)
            }
            Request::OrderTriggers { triggers, .. } => stack::trigger_order_options(triggers),
            Request::ConfirmOptional { .. } => {
                vec![Action::Confirm { yes: true }, Action::Confirm { yes: false }]
            }
            Request::ChooseModes { options, choose, .. } => {
                resolve::mode_options(options.len(), *choose)
            }
            Request::SelectObjects { candidates, min, max, .. } => {
                resolve::selection_options(candidates, *min, *max)
            }
            Request::ChooseColor { .. } => crate::mana::Color::ALL
                .into_iter()
                .map(|color| Action::ChooseColor { color })
                .collect(),
            Request::ArrangeCards { cards, .. } => resolve::arrange_options(cards),
        }
    }

    pub fn view(&self, observer: Observer) -> GameView {
        viewgen::build_view(self, observer)
    }

    pub fn drain_events(&mut self) -> Vec<MatchEvent> {
        std::mem::take(&mut self.match_events)
    }

    pub fn push_event(&mut self, e: MatchEvent) {
        self.match_events.push(e);
    }

    /// Características atuais de um objeto, com todas as camadas aplicadas.
    pub fn characteristics(&self, id: ObjectId) -> Option<Characteristics> {
        layers::characteristics(self, id)
    }

    /// Definição da face que o objeto mostra agora.
    ///
    /// Funil único: tudo que o motor lê como "o que está impresso neste objeto"
    /// passa por aqui, e não por `db.get(state.card)`. Uma face é um `CardDef`
    /// inteiro, então quem lia a carta continua lendo a mesma coisa — a
    /// diferença é que agora lê a face certa.
    pub fn def_of(&self, id: ObjectId) -> Option<&crate::card::CardDef> {
        let state = self.state.object(id)?;
        self.db.face(state.card, state.face)
    }

    /// Habilidades impressas neste objeto — as da carta, ou as da ficha.
    ///
    /// Segundo funil, irmão de `def_of`: quem pergunta "o que este objeto sabe
    /// fazer?" pergunta aqui. A ficha não tem entrada no catálogo, então
    /// `def_of` devolve `None` para ela e todo corpo que a ficha carregasse
    /// ficaria invisível ao motor — é exatamente o que impedia Treasure e Food
    /// de existirem.
    ///
    /// Quando o `TokenSpec` traz habilidades, é ele a autoridade: a ficha é
    /// literal (CR 111.1) e o que está impresso nela não vem de carta nenhuma.
    /// Spec sem habilidade continua caindo na carta de mesmo nome, que é o que
    /// faz a ficha com nome de carta real herdar o corpo dela.
    pub fn abilities_of(&self, id: ObjectId) -> &[crate::card::Ability] {
        const NONE: &[crate::card::Ability] = &[];
        let Some(state) = self.state.object(id) else { return NONE };
        if let Some(spec) = state.token_spec.as_deref() {
            if !spec.abilities.is_empty() {
                return &spec.abilities;
            }
        }
        match self.db.face(state.card, state.face) {
            Some(def) => &def.abilities,
            None => NONE,
        }
    }

    pub fn card_name(&self, id: ObjectId) -> String {
        self.characteristics(id)
            .map(|c| c.name)
            .unwrap_or_else(|| "?".to_string())
    }

    pub fn is_over(&self) -> bool {
        self.state.is_over()
    }
}

impl std::fmt::Debug for Game {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Game")
            .field("turn", &self.state.turn)
            .field("step", &self.state.step)
            .field("outcome", &self.state.outcome)
            .finish()
    }
}
