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
    /// Este assento é um humano de verdade, do outro lado de um socket?
    ///
    /// `false` por padrão — todo bot, script de teste e `FirstLegalAgent`
    /// herdam sem tocar em nada. Só `HumanAgent` (crate `mtg-server`)
    /// sobrescreve para `true`.
    ///
    /// Existe para uma única decisão: `cast::collect_mana_activation_actions`
    /// só oferece ativação manual de habilidade de mana (defeito 8) quando
    /// isto é `true`. CR 605.3a diz que a habilidade de mana não usa a
    /// pilha, então o motor já resolve mana sozinho por trás (`pay_mana`
    /// solve o custo de qualquer mágica/habilidade automaticamente); expor a
    /// ativação manual ao BOT criaria um ramo extra em toda decisão de
    /// prioridade em que ele tem terreno desvirado, sem nenhum ganho tático
    /// — só ruído na árvore de busca (a força medida do bot, 88,5% contra
    /// aleatório, é o que está em jogo).
    fn is_human(&self) -> bool {
        false
    }
    /// Aceita a oferta de empate de outro jogador (CR 104.4a)?
    ///
    /// `false` por padrão — todo bot, script de teste e `FirstLegalAgent`
    /// herdam sem tocar em nada, exatamente como `is_human`. Sem um padrão
    /// seguro, os 1034 testes que constroem `Agent` sem pensar em empate
    /// passariam a aceitar qualquer oferta por acidente.
    ///
    /// Chamado fora do ciclo normal de `Action`/`Request`:
    /// `Game::resolver_oferta_de_empate` empresta o agente do jeito de
    /// `Game::ask` (linha 340 acima) e pergunta direto, porque um empate por
    /// acordo não é uma decisão que compete com as outras da vez de ninguém
    /// — é uma pergunta lateral, feita a cada assento vivo que não é quem
    /// ofereceu.
    fn accepts_draw(&mut self, _game: &Game) -> bool {
        false
    }
    /// Ninguém mais acompanha esta partida — o cliente que a pediu foi
    /// embora. `Game::ask` consulta isto antes de cada decisão e, sendo
    /// `true`, encerra a partida em empate em vez de seguir até o teto de
    /// turnos numa thread que só gasta CPU.
    ///
    /// `false` por padrão: só o invólucro de transmissão do servidor sabe se
    /// o canal com o cliente fechou.
    fn abandoned(&self) -> bool {
        false
    }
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
    /// CR 107.3b — o X com que uma mágica foi lançada, mantido só até a
    /// entrada do permanente que ela cria consumi-lo. `(objeto, x)`: a chave
    /// pelo objeto é o que impede um X pendente de vazar para uma entrada de
    /// OUTRO objeto que aconteça no meio do caminho — cópia extra que um
    /// efeito de substituição traga, ficha criada por um acompanhante — antes
    /// de o original ser lido.
    ///
    /// Vive aqui, e não no `EvalCtx` que `entering_battlefield` monta (que só
    /// tem `source`/`controller`), porque o valor só existe entre
    /// `stack::resolve_spell` e `replacement::apply_one`: dar a `move_object`
    /// um parâmetro para isso tocaria os ~40 chamadores do motor que nunca
    /// lançam mágica com X. `None` é a resposta certa em todo outro caminho de
    /// entrada — reanimar, copiar, criar por efeito — porque X só existe
    /// enquanto a mágica que o carrega está sendo lançada: CR 107.3b diz que
    /// um permanente que entra sem ter sido lançado tem X = 0, e o
    /// `EvalCtx::default()` já é 0 sem precisar deste campo.
    pub pending_enter_x: Option<(ObjectId, u32)>,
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
            pending_enter_x: None,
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
        // Antes do atalho de ação única: uma sequência de jogadas forçadas
        // também não deve seguir depois que ninguém mais assiste.
        if self.agents.get(player.index()).is_some_and(|a| a.abandoned()) {
            turn::force_draw(self, "partida abandonada: ninguém mais acompanha");
            return legal.into_iter().next().unwrap_or(Action::PassPriority);
        }
        if legal.len() == 1 {
            self.state.pending = request;
            // `legal.len() == 1` acabou de ser checado na condição do `if`
            // acima: `legal` é um `Vec` local, e nenhuma chamada entre a
            // checagem e aqui recebe `&mut legal` — só `&mut self`, que não
            // alcança essa variável. Não pode ser vazio.
            #[allow(clippy::expect_used)]
            return legal.into_iter().next().expect("checado acima");
        }

        self.decisions_made += 1;
        if self.decisions_made > self.config.max_decisions {
            turn::force_draw(self, "limite de decisões atingido");
            // `legal.is_empty()` já foi checado logo após `legal` nascer,
            // linhas acima. `force_draw` recebe `&mut self`, não `&mut
            // legal` — não pode ter esvaziado o `Vec` local.
            #[allow(clippy::expect_used)]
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
            return chosen;
        }
        // Defeito 9 — o cardápio de `legal` para combate é heurístico e
        // capado (`combat::MAX_COMBAT_OPTIONS`): uma atribuição real que o
        // jogador montou par a par pode simplesmente não estar nele. Antes de
        // descartar como "ilegal", valida SEMÂNTICA contra a regra em vez de
        // contra o cardápio — só entra aqui quando `chosen` já falhou a
        // checagem barata acima, então bot nenhum passa por este caminho:
        // todo bot escolhe dentro de `legal`, e `legal.contains` já teria
        // aceitado.
        if let Some(valid) = self.validate_combat_action(&request, &chosen) {
            return valid;
        }
        self.state.push_log(
            format!("ação ilegal do agente descartada: {}", chosen.label()),
            Some(player),
        );
        // Mesmo invariante das duas ocorrências acima: `legal.is_empty()`
        // foi checado quando `legal` nasceu, e nem `agent.decide` (recebe
        // `&legal`, não `&mut`) nem `push_log` tocam esse `Vec` local.
        #[allow(clippy::expect_used)]
        legal.into_iter().next().expect("checado acima")
    }

    /// A ponte do defeito 9: `chosen` é uma `Action::Attack`/`Action::Block`
    /// que não está no cardápio enumerado, mas é legal de verdade?
    ///
    /// `Some(chosen.clone())` só quando o TIPO de `chosen` combina com o TIPO
    /// de `request` (um `Action::Block` respondendo a um `DeclareAttackers`
    /// não faz sentido e cai em `None`, igual a qualquer outra request) E a
    /// atribuição passa `combat::validate_attack_assignment`/
    /// `validate_block_assignment` — validação PAR A PAR contra a regra, tudo
    /// ou nada (um único par ilegal reprova o conjunto inteiro).
    ///
    /// Ponto único: `ask` usa isto para aceitar sem exigir presença em
    /// `legal`; `mtg-server` usa a MESMA função para validar antes de mandar
    /// a resposta pelo canal do agente, podendo então recusar com uma
    /// mensagem específica em vez do descarte genérico e silencioso que `ask`
    /// faria sozinho.
    pub fn validate_combat_action(&self, request: &Request, chosen: &Action) -> Option<Action> {
        match (request, chosen) {
            (Request::DeclareAttackers { player, .. }, Action::Attack { assignments }) => {
                combat::validate_attack_assignment(self, *player, assignments)
                    .ok()
                    .map(|()| chosen.clone())
            }
            (Request::DeclareBlockers { player, attackers, .. }, Action::Block { assignments }) => {
                combat::validate_block_assignment(self, *player, assignments, attackers)
                    .ok()
                    .map(|()| chosen.clone())
            }
            _ => None,
        }
    }

    /// CR 104.4a — empate por acordo exige que TODOS os jogadores concordem.
    /// Pergunta a cada assento ainda na partida, exceto `proponente`, e para
    /// no primeiro "não": um único recuso já invalida o acordo, não há razão
    /// para incomodar o resto da mesa.
    ///
    /// Mesmo padrão de empréstimo de `ask` (linha 340 acima): tira o agente
    /// da lista com `mem::replace` por um `FirstLegalAgent` para poder passar
    /// `&Game` imutável para `accepts_draw`, e devolve antes de seguir para o
    /// próximo — inclusive no caminho de saída antecipada, para nunca deixar
    /// um assento com o placeholder depois de retornar.
    pub fn resolver_oferta_de_empate(&mut self, proponente: PlayerId) -> bool {
        let respondentes: Vec<PlayerId> = self
            .state
            .players
            .iter()
            .filter(|p| !p.has_lost && p.id != proponente)
            .map(|p| p.id)
            .collect();

        for player in respondentes {
            let idx = player.index();
            let placeholder: Box<dyn Agent> = Box::new(FirstLegalAgent);
            let mut agent = std::mem::replace(&mut self.agents[idx], placeholder);
            let aceitou = agent.accepts_draw(self);
            self.agents[idx] = agent;
            if !aceitou {
                return false;
            }
        }
        true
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

    /// Habilidades IMPRESSAS neste objeto — as da carta, ou as da ficha. Não
    /// enxerga concessão nenhuma (rodada 17): quem quer o quadro completo
    /// pergunta a `abilities_of`, logo abaixo. Privada de propósito — o resto
    /// do motor tem de passar pelo funil único, nunca por este atalho.
    ///
    /// Quando o `TokenSpec` traz habilidades, é ele a autoridade: a ficha é
    /// literal (CR 111.1) e o que está impresso nela não vem de carta nenhuma.
    /// Spec sem habilidade continua caindo na carta de mesmo nome, que é o que
    /// faz a ficha com nome de carta real herdar o corpo dela.
    fn printed_abilities(&self, id: ObjectId) -> &[crate::card::Ability] {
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

    /// Habilidades que valem para este objeto AGORA: as impressas
    /// (`printed_abilities`) mais toda habilidade CITADA que outra coisa lhe
    /// concedeu inteira (CR 613.6, rodada 17) — não só palavra-chave, que já
    /// vivia em `characteristics().keywords` desde antes. Sem isto, "enchanted
    /// creature has "<ability>"" e "target creature gains "<ability>" until
    /// end of turn" compilavam (rodada 16 já sabia ler a citação) e o motor
    /// não tinha onde guardar o resultado — a carta virava jogável MENTINDO.
    ///
    /// Segundo funil, irmão de `def_of`: quem enumera ou resolve habilidade
    /// (cast, replacement) já passa por aqui, então ganha a concessão de
    /// graça. Exceção conhecida: `triggers::handle_event` continua lendo o
    /// catálogo direto por desempenho (evita clonar a lista IMPRESSA a cada
    /// objeto a cada evento) e chama só `granted_abilities` (abaixo) por cima
    /// — mesma concessão, sem pagar o clone que não precisa pagar.
    ///
    /// Índice ESTÁVEL: concedidas entram sempre DEPOIS das impressas, então
    /// nenhum índice já gravado (`ability_uses`, `once_per_turn`,
    /// `ManaSourceChoice::ability_index`) muda de posição quando uma
    /// concessão aparece ou desaparece de um turno para o outro.
    ///
    /// Duas fontes, na ordem em que o motor as descobre:
    ///   1. `state.continuous` — "gains ... until end of turn" (CR 611.2c):
    ///      lista de afetados já explícita, não avalia seletor nenhum.
    ///   2. Aura/Equipamento anexado a `id` — "has" (CR 613.6): checagem
    ///      ESTRUTURAL por `attached_to`, não pelo avaliador geral de seletor.
    ///      `query::matches_selector` chama `characteristics()` para QUALQUER
    ///      filtro, até o estrutural `AttachedHost` (`query.rs::matches_filter_at`
    ///      monta a característica antes de olhar qual filtro é); e
    ///      `abilities_of` é chamado de dentro de `layers::collect_static_mods`,
    ///      que roda para cada permanente do campo a cada consulta de
    ///      característica. Reentrar em `characteristics()` dali multiplicaria
    ///      esse custo por permanente, e o guard de profundidade de
    ///      `layers.rs` foi pensado para OUTRO ciclo (estática que consulta a
    ///      si mesma), não para este. Por isso só a forma EXATA que o
    ///      compilador emite é aceita — `Selector::battlefield(Filter::AttachedHost)`
    ///      com `Condition::Always` — comparada por igualdade estrutural, que
    ///      não pergunta nada ao resto do jogo.
    ///
    /// Retorna posse (`Vec`), não fatia: as duas fontes de concessão não têm
    /// como compartilhar armazenamento contíguo com a lista impressa. O clone
    /// é o preço — já pago hoje por `cast`/`replacement`, que clonavam a
    /// habilidade escolhida antes de mutar o jogo.
    /// Devolve `Cow` e não `Vec` de propósito, e a diferença é de ordem de
    /// grandeza, não de estilo.
    ///
    /// Esta função é chamada de dentro do cálculo de camadas
    /// (`layers.rs:341` e `:470`), que roda para CADA permanente do campo a
    /// cada consulta de característica. Devolvendo `Vec`, cada uma dessas
    /// chamadas clonava a lista impressa inteira — e `Ability` carrega
    /// `String`s. Medido em 30/08/2026: o teste de 100 mesas de Commander
    /// (`tests/multiplayer.rs`) foi de fração de segundo para **940s**.
    ///
    /// O caso comum é não haver concessão nenhuma; nele o empréstimo sai de
    /// graça. Só quem tem Aura, Equipamento ou efeito "gains" paga a cópia.
    pub fn abilities_of(&self, id: ObjectId) -> std::borrow::Cow<'_, [crate::card::Ability]> {
        let granted = self.granted_abilities(id);
        if granted.is_empty() {
            return std::borrow::Cow::Borrowed(self.printed_abilities(id));
        }
        let mut out = self.printed_abilities(id).to_vec();
        out.extend(granted);
        std::borrow::Cow::Owned(out)
    }

    /// Só a METADE concedida do que `abilities_of` devolve — as duas fontes
    /// descritas lá, sem a lista impressa na frente. `Vec::new()` sem alocar
    /// no caso (esmagadoramente comum) de `id` não ter concessão nenhuma.
    ///
    /// Existe separada de `abilities_of` só para `triggers::handle_event`:
    /// aquele laço roda para **todo** objeto a cada evento, e clonar a lista
    /// IMPRESSA inteira ali (às vezes vários parágrafos) a cada chamada seria
    /// pagar de novo o custo que o comentário histórico daquele arquivo já
    /// evita. A metade concedida é o único pedaço que `abilities_of` calcula
    /// e que `handle_event` não tinha como enxergar do catálogo compartilhado.
    pub(crate) fn granted_abilities(&self, id: ObjectId) -> Vec<crate::card::Ability> {
        // Saída antecipada: sem anexo e sem efeito contínuo não há o que
        // conceder, e é o caso da esmagadora maioria dos objetos. Sem ela,
        // toda chamada percorria `state.continuous` inteiro e construía um
        // `Selector` só para descobrir que não havia nada — multiplicado por
        // cada permanente do campo, a cada consulta de característica.
        let sem_anexo = self.state.object(id).is_none_or(|o| o.attachments.is_empty());
        if sem_anexo && self.state.continuous.is_empty() {
            return Vec::new();
        }

        let mut out = Vec::new();

        for eff in &self.state.continuous {
            if !eff.affected.contains(&id) || !layers::effect_source_present(self, eff) {
                continue;
            }
            if let crate::ir::StaticModRuntime::GrantAbility(ability) = &eff.modification {
                out.push((**ability).clone());
            }
        }

        // Os anexos de `id` estão gravados NELE (`ObjectState::attachments`), então
        // esta metade custa O(anexos) — quase sempre zero ou um.
        //
        // Era uma varredura de `zone_objects(BATTLEFIELD)` filtrando por
        // `attached_to == Some(id)`, e isso tornava `abilities_of` O(campo).
        // Como `abilities_of` é chamada a cada consulta de característica, o
        // custo da mesa inteira virava quadrático: o teste de 100 mesas de
        // Commander passou de fração de segundo para 940s. Medido em
        // 30/08/2026, na rodada 17, antes deste conserto.
        let Some(host) = self.state.object(id) else { return out };
        let expected_affects = crate::ir::Selector::battlefield(crate::ir::Filter::AttachedHost);
        for attacher in host.attachments.iter().copied() {
            let Some(astate) = self.state.object(attacher) else { continue };
            // A anexação é gravada nos DOIS lados; confiar só na lista do
            // hospedeiro deixaria passar um anexo já desligado que ainda não
            // saiu dela.
            if astate.attached_to != Some(id) {
                continue;
            }
            for ability in self.printed_abilities(attacher) {
                let crate::card::Ability::Static(sa) = ability else { continue };
                let crate::card::StaticMod::GrantAbility(inner) = &sa.modification else {
                    continue;
                };
                if sa.condition != crate::ir::Condition::Always || sa.affects != expected_affects {
                    continue;
                }
                out.push((**inner).clone());
            }
        }

        out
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

#[cfg(test)]
mod tests {
    // `unwrap`/`expect` em teste é idiomático — o teste PRECISA explodir
    // quando a premissa falha. Interno ao módulo de teste para o código de
    // produção acima continuar coberto pelo lint.
    #![allow(clippy::unwrap_used, clippy::expect_used)]
    use super::*;
    use crate::card::{CardDatabase, CardDef};
    use crate::engine::turn;
    use crate::event::Defender;
    use crate::ids::CardDefId;
    use crate::mana::ManaCost;
    use crate::types::{CardType, Rarity, TypeLine};
    use crate::zone::ZoneId;
    use std::sync::Arc;

    fn creature(id: u32, name: &str, power: i32, toughness: i32) -> CardDef {
        CardDef {
            id: CardDefId(id),
            name: name.to_string(),
            mana_cost: ManaCost::FREE,
            type_line: TypeLine {
                supertypes: Vec::new(),
                types: vec![CardType::Creature],
                subtypes: vec!["Test".to_string()],
            },
            color_override: None,
            power: Some(power),
            toughness: Some(toughness),
            loyalty: None,
            abilities: Vec::new(),
            spell_effect: None,
            spell_targets: Vec::new(),
            oracle_text: String::new(),
            flavor_text: None,
            rarity: Rarity::Common,
            set_code: "TST".to_string(),
            collector_number: String::new(),
            artist: None,
            art_key: None,
        }
    }

    /// Partida com `count` jogadores, todos com o agente padrão
    /// (`FirstLegalAgent`) — o teste troca o assento que precisa depois.
    fn build_players(defs: Vec<CardDef>, count: usize) -> Game {
        let db = CardDatabase::new(defs);
        let deck: Vec<CardDefId> = (0..db.cards.len() as u32)
            .flat_map(|i| std::iter::repeat_n(CardDefId(i), 4))
            .collect();
        let config = GameConfig {
            starting_life: 20,
            starting_hand_size: 0,
            allow_mulligan: false,
            max_turns: 60,
            max_decisions: 100_000,
            ..GameConfig::default()
        };
        let names = ["A", "B", "C", "D"];
        let mut players: Vec<PlayerConfig> = Vec::with_capacity(count);
        let mut agents: Vec<Box<dyn Agent>> = Vec::with_capacity(count);
        for i in 0..count {
            let Some(name) = names.get(i) else {
                panic!("teste pediu {count} jogadores; há nome para {}", names.len());
            };
            players.push(PlayerConfig::new(*name, deck.clone()));
            agents.push(Box::new(FirstLegalAgent));
        }
        match Game::new(Arc::new(db), players, agents, config, 7) {
            Ok(g) => g,
            Err(e) => panic!("montagem de teste falhou: {e}"),
        }
    }

    /// Coloca uma cópia de `def` no campo sob controle de `player`, já sem enjoo.
    fn deploy(game: &mut Game, player: PlayerId, def: CardDefId) -> ObjectId {
        let card = turn::zone_objects(game, ZoneId::library(player))
            .into_iter()
            .find(|id| game.state.object(*id).is_some_and(|o| o.card == def));
        let Some(card) = card else {
            panic!("nenhuma cópia de {def} restante na biblioteca");
        };
        turn::move_object(game, card, ZoneId::BATTLEFIELD);
        if let Some(obj) = game.state.object_mut(card) {
            obj.summoning_sick = false;
        }
        card
    }

    /// Agente de teste do defeito 9: para `Request::DeclareAttackers` devolve
    /// sempre a MESMA `Action::Attack` montada à mão, sem olhar o cardápio.
    /// Qualquer outra requisição cai no primeiro legal — é só o suficiente
    /// para não travar a montagem da partida.
    struct AtaqueMontadoAgent {
        assignments: Vec<(ObjectId, Defender)>,
    }

    impl Agent for AtaqueMontadoAgent {
        fn name(&self) -> &str {
            "ataque-montado-de-teste"
        }
        fn decide(&mut self, _game: &Game, request: &Request, legal: &[Action]) -> Action {
            if matches!(request, Request::DeclareAttackers { .. }) {
                Action::Attack { assignments: self.assignments.clone() }
            } else {
                legal.first().cloned().unwrap_or(Action::PassPriority)
            }
        }
    }

    /// O CORAÇÃO do defeito 9: dois atacantes, cada um contra um defensor
    /// diferente, numa ordem que `combat::spread_assignments` NUNCA produz
    /// (a única forma espalhada gerada é a1→P1/a2→P2; esta é a inversa) —
    /// `Game::ask` precisa aceitar mesmo assim, porque a atribuição É legal,
    /// só não está no cardápio heurístico.
    #[test]
    fn ask_aceita_ataque_montado_fora_do_cardapio_quando_legal() {
        let mut game = build_players(vec![creature(0, "Recruta", 2, 2)], 3);
        let a1 = deploy(&mut game, PlayerId::P0, CardDefId(0));
        let a2 = deploy(&mut game, PlayerId::P0, CardDefId(0));
        let montado = vec![
            (a1, Defender::Player(PlayerId(2))),
            (a2, Defender::Player(PlayerId::P1)),
        ];
        let request = Request::DeclareAttackers { player: PlayerId::P0, eligible: vec![a1, a2] };
        let legal = game.legal_actions_for(&request);
        assert!(
            !legal.contains(&Action::Attack { assignments: montado.clone() }),
            "pré-condição do teste: esta atribuição tem de estar FORA do cardápio, \
             senão o teste não prova nada sobre o defeito 9"
        );

        game.agents[0] = Box::new(AtaqueMontadoAgent { assignments: montado.clone() });
        let action = game.ask(request);
        assert_eq!(action, Action::Attack { assignments: montado });
    }

    /// A recusa não é silenciosa: cai no "não atacar" seguro (não no primeiro
    /// item do cardápio ao acaso — aqui os dois coincidem, mas o que importa é
    /// que o log prova que algo foi descartado, não que o jogo continuou como
    /// se nada tivesse sido pedido.
    #[test]
    fn ask_recusa_ataque_montado_ilegal_e_registra_no_log() {
        let mut game = build_players(vec![creature(0, "Recruta", 2, 2)], 2);
        let a1 = deploy(&mut game, PlayerId::P0, CardDefId(0));
        let inventado = ObjectId(999_999);
        game.agents[0] = Box::new(AtaqueMontadoAgent {
            assignments: vec![
                (a1, Defender::Player(PlayerId::P1)),
                (inventado, Defender::Player(PlayerId::P1)),
            ],
        });

        let action = game.ask(Request::DeclareAttackers {
            player: PlayerId::P0,
            eligible: vec![a1],
        });
        assert_eq!(
            action,
            Action::Attack { assignments: Vec::new() },
            "recusado por inteiro (tudo ou nada): cai no 'não atacar' seguro"
        );
        assert!(
            game.state
                .log
                .iter()
                .any(|e| e.text.contains("ação ilegal do agente descartada")),
            "a recusa tem de ficar registrada — não pode ser silenciosa"
        );
    }
}
