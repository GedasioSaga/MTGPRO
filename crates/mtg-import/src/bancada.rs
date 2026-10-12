//! O IR traduzido rodando no motor de verdade: o nível N2 do portão
//! ([`comparar`]) e a fumaça em partida ([`fumaca`]).
//!
//! **N2 (bancada diferencial).** Só para carta que o N1 achou estruturalmente
//! diferente: as duas versões (referência e Forge) jogam a MESMA mesa fixa, nas
//! mesmas sementes, com os mesmos agentes deterministas, e o rastro inteiro tem
//! de bater — cada pergunta do motor com a lista de ações legais e a escolha,
//! e o estado final (log incluído). Igual nos três cenários = EQUIVALENTE.
//!
//! Desvio medido do plano (§6.2 dizia "FirstLegalAgent"): o primeiro legal de
//! prioridade é sempre `PassPriority`, então ninguém lançaria nada; e em
//! "jogador alvo" o primeiro candidato é sempre o próprio jogador, que é
//! exatamente onde moram 5 das 14 divergências da Fase 1 (o compilador manda o
//! segundo efeito para "você"). Por isso cada cenário escolhe por uma regra
//! diferente — primeiro, último, do meio — e o P0 sempre prefere lançar ou
//! ativar a carta em teste. A mesa tem um de cada tipo que os seletores
//! distinguem (criatura com e sem voar, poder 4, artefato, artefato-criatura,
//! encantamento, planeswalker com lealdade) e as cinco cores: é ela que separa
//! "artefato, encantamento ou criatura com voar" do erro do compilador que
//! exige voar dos três.
//!
//! Igualdade vazia não prova nada: se a carta não foi lançada nem ativada em
//! cenário nenhum, o desfecho é INCONCLUSIVO, que conta contra a regra como o
//! DIVERGENTE.
//!
//! **Fumaça.** Partidas inteiras entre bots aleatórios com decks sorteados das
//! cartas traduzidas (plano §6.4 item 7): 0 panic, 0 empate por trava do motor,
//! empate ≤ 50%.
use std::collections::BTreeSet;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::mpsc::{self, Sender};
use std::sync::Arc;
use std::time::Instant;

use mtg_core::action::{Action, Request};
use mtg_core::card::{Ability, CardDatabase, CardDef};
use mtg_core::engine::{turn, Agent, Game, GameConfig, PlayerConfig};
use mtg_core::ids::{CardDefId, ObjectId, PlayerId};
use mtg_core::ir::Keyword;
use mtg_core::mana::{Color, ManaCost, ManaSymbol};
use mtg_core::state::GameOutcome;
use mtg_core::types::{CardType, CounterKind, Rarity, Supertype, TypeLine};
use mtg_core::zone::ZoneId;
use mtg_forge_ir::liberacao::fnv1a;
use mtg_forge_ir::normaliza::zerar_exibicao;

use crate::compile::forge::mensagem_de_panic;

/// Cenários por carta: um por regra de escolha (primeiro, último, do meio).
pub const CENARIOS: u64 = 3;
/// P0, P1, P0: dá para a carta entrar, sofrer um turno do oponente e agir de
/// novo sem enjoo (habilidade de `{T}` de criatura).
const TURNOS_BANCADA: u32 = 3;
const DECISOES_BANCADA: u32 = 3_000;
/// Teto de lançamentos/ativações da carta em teste por cenário: habilidade
/// sem custo além de mana não pode girar a bancada até a trava de decisões.
const EXERCICIOS_MAX: usize = 8;
/// Marca no rastro: o P0 lançou, jogou ou ativou a carta em teste.
const MARCA_EXERCIDA: &str = "== carta em teste exercida ==";
/// Corte das linhas de detalhe no relatório.
const DETALHE_MAX: usize = 1500;

/// Desfecho do N2 para uma carta.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DesfechoN2 {
    Equivalente,
    Divergente { cenario: u64, detalhe: String },
    /// Nada foi exercido, ou a mesa não montou: não prova igualdade.
    Inconclusivo(String),
    /// Panic do MOTOR rodando uma das versões: falha dura.
    Panic { versao: &'static str, mensagem: String },
}

impl DesfechoN2 {
    pub fn resumo(&self) -> String {
        match self {
            DesfechoN2::Equivalente => "EQUIVALENTE".to_string(),
            DesfechoN2::Divergente { cenario, detalhe } => format!("DIVERGENTE no cenário {cenario}: {detalhe}"),
            DesfechoN2::Inconclusivo(m) => format!("INCONCLUSIVO: {m}"),
            DesfechoN2::Panic { versao, mensagem } => format!("PANIC do motor na versão {versao}: {mensagem}"),
        }
    }
}

/// Como um cenário escolhe entre as opções legais.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Regra {
    Primeira,
    Ultima,
    Meio,
}

impl Regra {
    fn do_cenario(c: u64) -> Regra {
        match c % 3 {
            0 => Regra::Primeira,
            1 => Regra::Ultima,
            _ => Regra::Meio,
        }
    }

    fn indice(self, n: usize) -> usize {
        match self {
            Regra::Primeira => 0,
            Regra::Ultima => n.saturating_sub(1),
            Regra::Meio => n / 2,
        }
    }
}

// ---------------------------------------------------------------------------
// Cartas sintéticas da mesa (nomes inventados, nada do Forge nem do catálogo)
// ---------------------------------------------------------------------------

fn carta(nome: &str, custo: Vec<ManaSymbol>, tipo: TypeLine) -> CardDef {
    CardDef {
        id: CardDefId(0),
        name: nome.to_string(),
        mana_cost: ManaCost { symbols: custo },
        type_line: tipo,
        color_override: None,
        power: None,
        toughness: None,
        loyalty: None,
        abilities: Vec::new(),
        spell_effect: None,
        spell_targets: Vec::new(),
        oracle_text: String::new(),
        flavor_text: None,
        rarity: Rarity::Common,
        set_code: "bancada".to_string(),
        collector_number: String::new(),
        artist: None,
        art_key: None,
    }
}

fn tipo(supertipos: Vec<Supertype>, tipos: Vec<CardType>, subtipos: &[&str]) -> TypeLine {
    TypeLine { supertypes: supertipos, types: tipos, subtypes: subtipos.iter().map(|s| s.to_string()).collect() }
}

fn criatura(nome: &str, custo: Vec<ManaSymbol>, tipos: Vec<CardType>, sub: &str, pt: (i32, i32)) -> CardDef {
    let mut c = carta(nome, custo, tipo(Vec::new(), tipos, &[sub]));
    c.power = Some(pt.0);
    c.toughness = Some(pt.1);
    c
}

/// Os cinco básicos da mesa, com a habilidade de mana que as regras dão ao
/// subtipo (a MESMA função que o importador usa).
fn basicos() -> Vec<CardDef> {
    [
        ("Planície de Bancada", "Plains"),
        ("Ilha de Bancada", "Island"),
        ("Pântano de Bancada", "Swamp"),
        ("Montanha de Bancada", "Mountain"),
        ("Floresta de Bancada", "Forest"),
    ]
    .into_iter()
    .map(|(nome, sub)| {
        let mut c = carta(nome, Vec::new(), tipo(vec![Supertype::Basic], vec![CardType::Land], &[sub]));
        c.abilities = crate::compile::intrinsic_abilities(&c.type_line);
        c
    })
    .collect()
}

/// Um permanente de cada tipo que os seletores distinguem, nas cinco cores.
fn permanentes_da_mesa() -> Vec<CardDef> {
    use ManaSymbol::{Colored, Generic};
    let mut ave = criatura("Ave de Bancada", vec![Generic(1), Colored(Color::White)], vec![CardType::Creature], "Bird", (1, 1));
    ave.abilities = vec![Ability::Keyword(Keyword::Flying)];
    let mut andarilho = carta(
        "Andarilho de Bancada",
        vec![Generic(2), Colored(Color::Black), Colored(Color::Black)],
        tipo(vec![Supertype::Legendary], vec![CardType::Planeswalker], &["Teste"]),
    );
    andarilho.loyalty = Some(3);
    vec![
        criatura("Urso de Bancada", vec![Generic(1), Colored(Color::Green)], vec![CardType::Creature], "Bear", (2, 2)),
        ave,
        criatura(
            "Gigante de Bancada",
            vec![Generic(2), Colored(Color::Red), Colored(Color::Red)],
            vec![CardType::Creature],
            "Giant",
            (4, 4),
        ),
        criatura("Golem de Bancada", vec![Generic(3)], vec![CardType::Artifact, CardType::Creature], "Golem", (3, 3)),
        carta("Totem de Bancada", vec![Generic(2)], tipo(Vec::new(), vec![CardType::Artifact], &[])),
        carta(
            "Amuleto de Bancada",
            vec![Generic(1), Colored(Color::Blue)],
            tipo(Vec::new(), vec![CardType::Enchantment], &[]),
        ),
        andarilho,
    ]
}

/// Uma versão da carta pronta para a bancada: campos de exibição zerados (a
/// mesma regra 1 do N1), para que texto diferente não vire diferença de log.
fn preparar(def: &CardDef) -> Result<CardDef, String> {
    fn sem_texto<T: serde::Serialize + serde::de::DeserializeOwned>(v: &T) -> Result<T, String> {
        let erro = |e: serde_json::Error| format!("IR não faz ida e volta em JSON: {e}");
        serde_json::from_value(zerar_exibicao(serde_json::to_value(v).map_err(erro)?)).map_err(erro)
    }
    let mut d = def.clone();
    d.abilities = sem_texto(&d.abilities)?;
    // Mesma regra 5 do N1: a ordem da lista não é regra da carta, só o índice
    // que identifica a habilidade na ação de ativar. O Forge lista Equip e
    // palavras-chave antes das demais e o compilador segue o oráculo; sem
    // ordenar, "ativar a habilidade 3" × "ativar a 2" apareceria como
    // divergência em toda carta com ativada.
    d.abilities.sort_by_cached_key(chave_de_ordem);
    d.spell_effect = sem_texto(&d.spell_effect)?;
    d.spell_targets = sem_texto(&d.spell_targets)?;
    Ok(d)
}

/// Chave de ordem de uma habilidade para [`preparar`]. Só o que IDENTIFICA a
/// habilidade (custo da ativada, condição do gatilho): o efeito fica de fora
/// porque é justamente o que a bancada quer comparar, e uma chave que o
/// incluísse poria as duas versões em ordens diferentes quando divergem.
/// Empate mantém a ordem original (a ordenação é estável).
fn chave_de_ordem(a: &Ability) -> String {
    match a {
        Ability::Activated(x) => format!("1|{}|{}", json(&x.cost), json(&x.loyalty_change)),
        Ability::Triggered(x) => format!("2|{}", json(&x.trigger)),
        outra => format!("0|{}", json(outra)),
    }
}

// ---------------------------------------------------------------------------
// Agentes
// ---------------------------------------------------------------------------

/// JSON (legível no relatório); se não serializar, `Debug` — nunca uma
/// mensagem de erro fixa, que seria IGUAL nas duas versões e esconderia a
/// diferença.
fn json<T: serde::Serialize + std::fmt::Debug + ?Sized>(v: &T) -> String {
    serde_json::to_string(v).unwrap_or_else(|_| format!("{v:?}"))
}

fn carta_do_objeto(game: &Game, id: ObjectId) -> Option<CardDefId> {
    game.state.object(id).map(|o| o.card)
}

/// A ação mexe numa cópia da carta `def`?
fn acao_da_carta(game: &Game, a: &Action, def: CardDefId) -> bool {
    match a {
        Action::PlayLand { object, .. } | Action::CastSpell { object, .. } => carta_do_objeto(game, *object) == Some(def),
        Action::ActivateAbility { source, .. } => carta_do_objeto(game, *source) == Some(def),
        _ => false,
    }
}

/// Agente da bancada: escolhe pela regra do cenário e registra tudo.
struct AgenteBancada {
    nome: &'static str,
    regra: Regra,
    /// Só o P0 joga a carta em teste.
    teste: Option<CardDefId>,
    usadas: BTreeSet<(u32, String)>,
    exercicios: usize,
    rastro: Sender<String>,
}

impl AgenteBancada {
    fn prioridade(&mut self, game: &Game, legal: &[Action]) -> Option<Action> {
        let teste = self.teste?;
        if self.exercicios >= EXERCICIOS_MAX {
            return None;
        }
        let turno = game.state.turn;
        let candidatas: Vec<&Action> = legal
            .iter()
            .filter(|a| acao_da_carta(game, a, teste) && !self.usadas.contains(&(turno, json(*a))))
            .collect();
        let escolhida = (*candidatas.get(self.regra.indice(candidatas.len()))?).clone();
        self.usadas.insert((turno, json(&escolhida)));
        self.exercicios += 1;
        self.registrar(MARCA_EXERCIDA.to_string());
        Some(escolhida)
    }

    fn registrar(&self, linha: String) {
        // O receptor vive até o fim do cenário (`rodar_cenario`); envio só
        // falha se ele já caiu, e aí não há rastro a preencher.
        let _ = self.rastro.send(linha);
    }
}

impl Agent for AgenteBancada {
    fn name(&self) -> &str {
        self.nome
    }

    fn decide(&mut self, game: &Game, request: &Request, legal: &[Action]) -> Action {
        let escolha = match request {
            Request::Priority { .. } => self.prioridade(game, legal),
            _ => legal.get(self.regra.indice(legal.len())).cloned(),
        }
        .unwrap_or(Action::PassPriority);
        self.registrar(format!("{} | {} | {} -> {}", self.nome, json(request), json(legal), json(&escolha)));
        escolha
    }
}

// ---------------------------------------------------------------------------
// N2
// ---------------------------------------------------------------------------

/// O que um cenário deixa para comparar.
#[derive(Debug)]
struct Rastro {
    decisoes: Vec<String>,
    exercida: bool,
    log: Vec<String>,
    estado: u64,
    /// Vida e tamanho de mão, biblioteca e cemitério de cada jogador: o que o
    /// relatório mostra quando só o estado final difere.
    placar: String,
}

fn placar(game: &Game) -> String {
    [PlayerId::P0, PlayerId::P1]
        .iter()
        .map(|p| {
            let n = |z: ZoneId| turn::zone_objects(game, z).len();
            format!(
                "{p}: vida {} mão {} biblioteca {} cemitério {}",
                game.state.player(*p).life,
                n(ZoneId::hand(*p)),
                n(ZoneId::library(*p)),
                n(ZoneId::graveyard(*p))
            )
        })
        .collect::<Vec<_>>()
        .join("; ")
}

#[derive(Debug)]
enum Falha {
    Panic(String),
    Montagem(String),
}

/// `catch_unwind` com a mensagem do panic legível: o motor rodando IR novo
/// não pode derrubar o portão nem a fumaça, e o panic é o que eles medem.
fn protegido<T>(f: impl FnOnce() -> T) -> Result<T, String> {
    catch_unwind(AssertUnwindSafe(f)).map_err(|p| mensagem_de_panic(p.as_ref()))
}

/// Mesa fixa com a carta `teste` na mão do P0 e roda os turnos da bancada.
fn rodar_cenario(teste: &CardDef, cenario: u64) -> Result<Rastro, Falha> {
    let mut cartas = vec![teste.clone()];
    cartas.extend(basicos());
    cartas.extend(permanentes_da_mesa());
    for (i, c) in cartas.iter_mut().enumerate() {
        c.id = CardDefId(u32::try_from(i).map_err(|_| Falha::Montagem("catálogo da mesa grande demais".into()))?);
    }
    let id_teste = CardDefId(0);
    let ids_basicos: Vec<CardDefId> = (1..=5).map(CardDefId).collect();
    let ids_mesa: Vec<CardDefId> = (6..=12).map(CardDefId).collect();
    let urso = CardDefId(6);
    let mut db = CardDatabase::new(cartas);
    db.reindex();

    // Biblioteca: o que vai para a mesa e para a mão sai daqui; o resto compra.
    let deck = |com_teste: bool| -> Vec<CardDefId> {
        let mut d = Vec::new();
        if com_teste {
            d.extend([id_teste, id_teste]);
        }
        for b in &ids_basicos {
            d.extend(std::iter::repeat_n(*b, 5));
        }
        d.extend(ids_mesa.iter().copied());
        d.extend(std::iter::repeat_n(urso, 3));
        d
    };
    let regra = Regra::do_cenario(cenario);
    let (tx, rx) = mpsc::channel::<String>();
    let agentes: Vec<Box<dyn Agent>> = vec![
        Box::new(AgenteBancada { nome: "P0", regra, teste: Some(id_teste), usadas: BTreeSet::new(), exercicios: 0, rastro: tx.clone() }),
        Box::new(AgenteBancada { nome: "P1", regra, teste: None, usadas: BTreeSet::new(), exercicios: 0, rastro: tx }),
    ];
    let config = GameConfig {
        starting_life: 20,
        starting_hand_size: 0,
        allow_mulligan: false,
        max_turns: TURNOS_BANCADA,
        max_decisions: DECISOES_BANCADA,
        ..GameConfig::default()
    };
    let jogadores = vec![PlayerConfig::new("P0", deck(true)), PlayerConfig::new("P1", deck(false))];
    let mut game = Game::new(Arc::new(db), jogadores, agentes, config, cenario)
        .map_err(|e| Falha::Montagem(format!("Game::new: {e}")))?;

    let jogado = protegido(|| {
        montar_mesa(&mut game, id_teste, &ids_basicos, &ids_mesa);
        game.run();
        // `Debug`, não JSON: `GameState::zones` tem chave de tupla, que o
        // serde_json recusa — o JSON viraria a MESMA mensagem de erro nas duas
        // versões e esconderia toda diferença de estado (medido: Pacto
        // Inventado com vida 18/20 × 20/18 dava hash igual). O estado só tem
        // `BTreeMap`, então o `Debug` é determinístico.
        (format!("{:?}", game.state), game.state.log.iter().map(|e| e.text.clone()).collect::<Vec<_>>(), placar(&game))
    });
    let (estado, log, placar) = jogado.map_err(Falha::Panic)?;
    drop(game);
    let decisoes: Vec<String> = rx.try_iter().collect();
    let exercida = decisoes.iter().any(|l| l == MARCA_EXERCIDA);
    Ok(Rastro { decisoes, exercida, log, estado: fnv1a(estado.as_bytes()), placar })
}

/// Primeiro objeto da biblioteca do jogador com a definição `def`.
fn da_biblioteca(game: &Game, jogador: PlayerId, def: CardDefId) -> Option<ObjectId> {
    turn::zone_objects(game, ZoneId::library(jogador))
        .into_iter()
        .find(|id| carta_do_objeto(game, *id) == Some(def))
}

fn para_o_campo(game: &mut Game, jogador: PlayerId, def: CardDefId) {
    let Some(id) = da_biblioteca(game, jogador, def) else { return };
    turn::move_object(game, id, ZoneId::BATTLEFIELD);
    if let Some(o) = game.state.object_mut(id) {
        o.summoning_sick = false;
        o.tapped = false;
    }
}

/// P0: quatro de cada básico e um de cada permanente; P1: dois básicos e um
/// de cada permanente; a carta em teste na mão do P0. Planeswalker entra com
/// a lealdade impressa (a entrada pelo efeito não a põe sozinha).
fn montar_mesa(game: &mut Game, teste: CardDefId, basicos: &[CardDefId], mesa: &[CardDefId]) {
    for b in basicos {
        for _ in 0..4 {
            para_o_campo(game, PlayerId::P0, *b);
        }
    }
    for b in basicos.iter().take(2) {
        para_o_campo(game, PlayerId::P1, *b);
    }
    for jogador in [PlayerId::P0, PlayerId::P1] {
        for p in mesa {
            para_o_campo(game, jogador, *p);
        }
    }
    let campo = turn::zone_objects(game, ZoneId::BATTLEFIELD);
    for id in campo {
        let lealdade = carta_do_objeto(game, id).and_then(|c| game.db.get(c)).and_then(|d| d.loyalty);
        if let (Some(l), Some(o)) = (lealdade, game.state.object_mut(id)) {
            o.add_counter(CounterKind::Loyalty, l);
        }
    }
    if let Some(id) = da_biblioteca(game, PlayerId::P0, teste) {
        turn::move_object(game, id, ZoneId::hand(PlayerId::P0));
    }
    // A montagem não é jogo: nenhum gatilho dela pode resolver no turno 1.
    game.state.event_queue.clear();
    game.state.pending_triggers.clear();
    game.match_events.clear();
}

fn corta(s: &str) -> String {
    match s.char_indices().nth(DETALHE_MAX) {
        Some((i, _)) => format!("{}…", s.get(..i).unwrap_or_default()),
        None => s.to_string(),
    }
}

/// Onde dois rastros se separam, em texto curto; `None` se são iguais.
fn diferenca(r: &Rastro, f: &Rastro) -> Option<String> {
    for (i, (a, b)) in r.decisoes.iter().zip(&f.decisoes).enumerate() {
        if a != b {
            return Some(format!("decisão {i}: referência «{}» × Forge «{}»", corta(a), corta(b)));
        }
    }
    if r.decisoes.len() != f.decisoes.len() {
        return Some(format!("número de decisões: referência {} × Forge {}", r.decisoes.len(), f.decisoes.len()));
    }
    if r.estado == f.estado {
        return None;
    }
    for (i, (a, b)) in r.log.iter().zip(&f.log).enumerate() {
        if a != b {
            return Some(format!("log {i}: referência «{}» × Forge «{}»", corta(a), corta(b)));
        }
    }
    if r.placar != f.placar {
        return Some(format!("estado final: referência «{}» × Forge «{}»", r.placar, f.placar));
    }
    Some(format!("estado final difere (hash {:016x} × {:016x}) com o mesmo log e placar", r.estado, f.estado))
}

/// N2: as duas versões da MESMA carta na bancada.
pub fn comparar(referencia: &CardDef, forge: &CardDef) -> DesfechoN2 {
    comparar_com(referencia, forge, rodar_cenario)
}

/// [`comparar`] com o executor de cenário à parte, para o teste provar o
/// caminho de panic e de mesa que não monta sem precisar de IR que derrube o
/// motor de verdade.
fn comparar_com(
    referencia: &CardDef,
    forge: &CardDef,
    rodar: impl Fn(&CardDef, u64) -> Result<Rastro, Falha>,
) -> DesfechoN2 {
    let (r, f) = match (preparar(referencia), preparar(forge)) {
        (Ok(r), Ok(f)) => (r, f),
        (Err(e), _) | (_, Err(e)) => return DesfechoN2::Inconclusivo(e),
    };
    let mut exercida = false;
    for c in 0..CENARIOS {
        let a = match rodar(&r, c) {
            Ok(a) => a,
            Err(Falha::Panic(m)) => return DesfechoN2::Panic { versao: "referência", mensagem: m },
            Err(Falha::Montagem(m)) => return DesfechoN2::Inconclusivo(m),
        };
        let b = match rodar(&f, c) {
            Ok(b) => b,
            Err(Falha::Panic(m)) => return DesfechoN2::Panic { versao: "Forge", mensagem: m },
            Err(Falha::Montagem(m)) => return DesfechoN2::Inconclusivo(m),
        };
        if let Some(detalhe) = diferenca(&a, &b) {
            return DesfechoN2::Divergente { cenario: c, detalhe };
        }
        exercida |= a.exercida;
    }
    if exercida {
        DesfechoN2::Equivalente
    } else {
        DesfechoN2::Inconclusivo("a carta não foi lançada, jogada nem ativada em nenhum cenário".to_string())
    }
}

// ---------------------------------------------------------------------------
// Fumaça
// ---------------------------------------------------------------------------

/// Motivo de empate que é regra de simulação (partida longa), não defeito.
const MOTIVO_TETO: &str = "limite de turnos atingido";
const CARTAS_POR_DECK: usize = 24;
const TERRENOS_POR_DECK: usize = 16;

/// SplitMix64 — o mesmo gerador das amostras com semente fixa do projeto.
struct SplitMix(u64);

impl SplitMix {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// Índice uniforme em `0..n` (`n > 0`).
    fn indice(&mut self, n: usize) -> usize {
        // `n` é tamanho de vetor em memória (cabe em u64), e o resto da divisão
        // por ele é menor que ele, então volta para usize sem truncar.
        (self.next() % n as u64) as usize
    }
}

/// Bot aleatório determinístico (o mesmo LCG do `fuzz.rs`), que avisa quando
/// lança ou joga uma carta do pool.
struct AgenteAleatorio {
    nome: &'static str,
    estado: u64,
    /// Ids `< pool` são cartas traduzidas.
    pool: u32,
    lancadas: Sender<CardDefId>,
    /// (turno, habilidades ativadas por este agente nele).
    ativacoes: (u32, u32),
}

/// Teto de habilidades ativadas (não de mana) por agente e por turno na
/// fumaça. Uma habilidade de custo `{0}` (Viscid Lemures: "{0}: ~ gets -1/-0
/// and gains swampwalk") é legal para sempre, e o sorteio uniforme a escolhe
/// até a trava de prioridade do motor (20 mil voltas) empatar a partida —
/// medido na semente 13 da F3, 12/10/2026. Isso é o bot que não sabe parar,
/// não o motor que não converge; a trava continua valendo para o resto.
const ATIVACOES_POR_TURNO: u32 = 16;

impl AgenteAleatorio {
    fn new(nome: &'static str, semente: u64, pool: u32, lancadas: Sender<CardDefId>) -> AgenteAleatorio {
        let estado = semente.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        AgenteAleatorio { nome, estado, pool, lancadas, ativacoes: (0, 0) }
    }
}

impl Agent for AgenteAleatorio {
    fn name(&self) -> &str {
        self.nome
    }

    fn decide(&mut self, game: &Game, _request: &Request, legal: &[Action]) -> Action {
        self.estado = self.estado.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        if legal.is_empty() {
            return Action::PassPriority;
        }
        if self.ativacoes.0 != game.state.turn {
            self.ativacoes = (game.state.turn, 0);
        }
        let ativa = |a: &&Action| matches!(a, Action::ActivateAbility { .. });
        let candidatas: Vec<&Action> = if self.ativacoes.1 >= ATIVACOES_POR_TURNO && legal.iter().any(|a| !ativa(&a)) {
            legal.iter().filter(|a| !ativa(a)).collect()
        } else {
            legal.iter().collect()
        };
        // `candidatas.len()` cabe em u64 e o resto é menor que ele: volta sem truncar.
        let escolha = candidatas
            .get(((self.estado >> 33) % candidatas.len() as u64) as usize)
            .map(|a| (*a).clone())
            .unwrap_or(Action::PassPriority);
        if matches!(escolha, Action::ActivateAbility { .. }) {
            self.ativacoes.1 = self.ativacoes.1.saturating_add(1);
        }
        let objeto = match &escolha {
            Action::CastSpell { object, .. } | Action::PlayLand { object, .. } => Some(*object),
            _ => None,
        };
        if let Some(def) = objeto.and_then(|o| carta_do_objeto(game, o)).filter(|d| d.0 < self.pool) {
            // Receptor vive até o fim da fumaça; envio só falha se ele caiu.
            let _ = self.lancadas.send(def);
        }
        escolha
    }
}

/// Resultado da fumaça.
#[derive(Debug, Default)]
pub struct Fumaca {
    pub partidas: u64,
    pub vitorias: u64,
    pub empates_teto: u64,
    /// Empate por trava de segurança do motor: defeito, tolerância zero.
    pub empates_trava: Vec<String>,
    pub panics: Vec<String>,
    pub em_andamento: Vec<u64>,
    pub cartas_no_pool: usize,
    /// Cartas distintas do pool lançadas ou jogadas ao menos uma vez.
    pub cartas_lancadas: usize,
    pub lancamentos: u64,
    pub segundos: f64,
}

impl Fumaca {
    pub fn empates(&self) -> u64 {
        self.empates_teto + u64::try_from(self.empates_trava.len()).unwrap_or(u64::MAX)
    }

    /// Taxa de empate em %, 0 quando não houve partida.
    pub fn taxa_empate(&self) -> f64 {
        if self.partidas == 0 {
            return 0.0;
        }
        // Contagens de partida (centenas) são exatas em f64.
        self.empates() as f64 * 100.0 / self.partidas as f64
    }

    /// Critério do plano §6.4 item 7.
    pub fn passou(&self) -> bool {
        self.partidas > 0 && self.panics.is_empty() && self.empates_trava.is_empty() && self.taxa_empate() <= 50.0
    }
}

/// Deck de 40: 24 cartas do pool (com repetição) e 16 básicos nas cores delas.
fn montar_deck(rng: &mut SplitMix, pool: &[CardDef], basicos: &[CardDefId; 5]) -> Vec<CardDefId> {
    let mut deck: Vec<CardDefId> = (0..CARTAS_POR_DECK).filter_map(|_| pool.get(rng.indice(pool.len())).map(|c| c.id)).collect();
    let mut cores: Vec<usize> = Vec::new();
    for id in &deck {
        if let Some(c) = pool.iter().find(|c| c.id == *id) {
            for cor in c.colors().iter() {
                let i = cor.index();
                if !cores.contains(&i) {
                    cores.push(i);
                }
            }
        }
    }
    if cores.is_empty() {
        cores = (0..5).collect();
    }
    for k in 0..TERRENOS_POR_DECK {
        if let Some(b) = cores.get(k % cores.len()).and_then(|i| basicos.get(*i)) {
            deck.push(*b);
        }
    }
    deck
}

/// `partidas` partidas inteiras entre bots aleatórios, decks sorteados do pool.
pub fn fumaca(pool_original: &[CardDef], partidas: u64) -> Fumaca {
    let inicio = Instant::now();
    let mut f = Fumaca { cartas_no_pool: pool_original.len(), ..Fumaca::default() };
    if pool_original.is_empty() {
        return f;
    }
    let mut cartas: Vec<CardDef> = pool_original.to_vec();
    let base = cartas.len();
    cartas.extend(basicos());
    for (i, c) in cartas.iter_mut().enumerate() {
        let Ok(id) = u32::try_from(i) else { return f };
        c.id = CardDefId(id);
    }
    let Ok(pool_ids) = u32::try_from(base) else { return f };
    // `basicos()` vem na ordem W, U, B, R, G — a mesma de `Color::index`, que
    // é como `montar_deck` indexa. `pool_ids + 4` cabe: o laço acima já
    // converteu todo índice até `cartas.len() - 1 = pool_ids + 4` para u32.
    let basicos_por_cor: [CardDefId; 5] = [0, 1, 2, 3, 4].map(|k| CardDefId(pool_ids + k));
    let pool: Vec<CardDef> = cartas.iter().take(base).cloned().collect();
    let mut db = CardDatabase::new(cartas);
    db.reindex();
    let db = Arc::new(db);
    let (tx, rx) = mpsc::channel::<CardDefId>();
    for semente in 0..partidas {
        f.partidas += 1;
        let mut rng = SplitMix(semente ^ 0x00F0_46E5_F0F0_2026);
        let deck_a = montar_deck(&mut rng, &pool, &basicos_por_cor);
        let deck_b = montar_deck(&mut rng, &pool, &basicos_por_cor);
        let agentes: Vec<Box<dyn Agent>> = vec![
            Box::new(AgenteAleatorio::new("alice", semente, pool_ids, tx.clone())),
            Box::new(AgenteAleatorio::new("bob", semente ^ 0x5DEE_CE66, pool_ids, tx.clone())),
        ];
        let config = GameConfig {
            starting_life: 20,
            starting_hand_size: 7,
            allow_mulligan: true,
            max_turns: 40,
            max_decisions: 60_000,
            ..GameConfig::default()
        };
        let jogadores = vec![PlayerConfig::new("alice", deck_a), PlayerConfig::new("bob", deck_b)];
        let db = Arc::clone(&db);
        let jogo = protegido(move || -> Result<(GameOutcome, Option<String>), String> {
            let mut game = Game::new(db, jogadores, agentes, config, semente).map_err(|e| e.to_string())?;
            let outcome = game.run();
            let motivo = game.state.log.iter().rev().find_map(|e| e.text.strip_prefix("empate: ").map(str::to_string));
            Ok((outcome, motivo))
        });
        match jogo {
            Err(p) => f.panics.push(format!("semente {semente}: {p}")),
            Ok(Err(e)) => f.panics.push(format!("semente {semente}: montagem falhou: {e}")),
            Ok(Ok((GameOutcome::Winner(_), _))) => f.vitorias += 1,
            Ok(Ok((GameOutcome::Draw, motivo))) => match motivo.as_deref() {
                Some(MOTIVO_TETO) => f.empates_teto += 1,
                outro => f.empates_trava.push(format!("semente {semente}: {}", outro.unwrap_or("empate sem motivo registrado"))),
            },
            Ok(Ok((GameOutcome::Ongoing, _))) => f.em_andamento.push(semente),
        }
    }
    drop(tx);
    let lancadas: Vec<CardDefId> = rx.try_iter().collect();
    f.lancamentos = u64::try_from(lancadas.len()).unwrap_or(u64::MAX);
    f.cartas_lancadas = lancadas.into_iter().collect::<BTreeSet<_>>().len();
    f.segundos = inicio.elapsed().as_secs_f64();
    f
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]
    use super::*;
    use mtg_core::ir::{Effect, PlayerRef, TargetKind, TargetSpec, Value};

    fn feitico(nome: &str, efeito: Effect, alvos: Vec<TargetSpec>) -> CardDef {
        let mut c = carta(nome, vec![ManaSymbol::Generic(1), ManaSymbol::Colored(Color::Black)], tipo(Vec::new(), vec![CardType::Sorcery], &[]));
        c.spell_effect = Some(efeito);
        c.spell_targets = alvos;
        c
    }

    /// "Target player draws two cards and loses 2 life", certo e com o erro
    /// do compilador da Fase 1 (a perda vai para "você").
    fn pacto(perde: PlayerRef) -> CardDef {
        feitico(
            "Pacto Inventado",
            Effect::Sequence(vec![
                Effect::DrawCards { count: Value::Const(2), player: PlayerRef::Target(0) },
                Effect::LoseLife { amount: Value::Const(2), player: perde },
            ]),
            vec![TargetSpec::single(TargetKind::Player(PlayerRef::Each), "jogador alvo")],
        )
    }

    #[test]
    fn mesma_carta_e_equivalente_e_texto_nao_conta() {
        let a = pacto(PlayerRef::Target(0));
        let mut b = a.clone();
        b.spell_targets[0].description = "outro texto de exibição".into();
        assert_eq!(comparar(&a, &b), DesfechoN2::Equivalente);
    }

    /// Artefato com duas ativadas de custos diferentes, na ordem dada.
    fn totem(ordem_invertida: bool, vida: i32) -> CardDef {
        use mtg_core::card::ActivatedAbility;
        use mtg_core::ir::{Condition, Cost, TimingRestriction};
        let ativada = |generico: u8, efeito: Effect| {
            Ability::Activated(ActivatedAbility {
                cost: Cost::Mana(vec![ManaSymbol::Generic(generico)]),
                targets: Vec::new(),
                effect: efeito,
                timing: TimingRestriction::Instant,
                restriction: Condition::Always,
                uses_per_turn: None,
                loyalty_change: None,
                text: String::new(),
            })
        };
        let mut abilities = vec![
            ativada(1, Effect::DrawCards { count: Value::Const(1), player: PlayerRef::You }),
            ativada(2, Effect::GainLife { amount: Value::Const(vida), player: PlayerRef::You }),
        ];
        if ordem_invertida {
            abilities.reverse();
        }
        let mut c = carta("Totem Inventado", vec![ManaSymbol::Generic(1)], tipo(Vec::new(), vec![CardType::Artifact], &[]));
        c.abilities = abilities;
        c
    }

    #[test]
    fn ordem_das_habilidades_nao_e_diferenca_mas_efeito_trocado_e() {
        // O índice da ação de ativar muda com a ordem da lista; a habilidade
        // (o que o jogador paga e recebe) é a mesma.
        assert_eq!(comparar(&totem(false, 3), &totem(true, 3)), DesfechoN2::Equivalente);
        assert!(matches!(comparar(&totem(false, 3), &totem(true, 5)), DesfechoN2::Divergente { .. }));
    }

    #[test]
    fn segundo_efeito_no_jogador_errado_e_divergente() {
        // No cenário 0 (primeiro candidato = o próprio P0) as duas versões
        // fazem o mesmo; só escolher o oponente separa. É o caso que o
        // FirstLegalAgent do plano deixaria passar.
        let certo = pacto(PlayerRef::Target(0));
        let errado = pacto(PlayerRef::You);
        match comparar(&errado, &certo) {
            DesfechoN2::Divergente { cenario, .. } => assert_ne!(cenario, 0, "o cenário 0 não distingue"),
            outro => panic!("esperava DIVERGENTE: {outro:?}"),
        }
    }

    #[test]
    fn carta_que_nunca_e_lancada_e_inconclusiva() {
        // Custo impagável na mesa (sete de uma cor só): nada é exercido nas
        // duas versões, e igualdade vazia não pode virar EQUIVALENTE.
        let mut a = pacto(PlayerRef::Target(0));
        a.mana_cost = ManaCost { symbols: vec![ManaSymbol::Colored(Color::Black); 7] };
        let mut b = pacto(PlayerRef::You);
        b.mana_cost = a.mana_cost.clone();
        assert!(matches!(comparar(&a, &b), DesfechoN2::Inconclusivo(_)), "{:?}", comparar(&a, &b));
    }

    #[test]
    fn panic_do_motor_vira_falha_com_mensagem() {
        let r: Result<u8, String> = protegido(|| panic!("laço de gatilho (simulado)"));
        assert_eq!(r.unwrap_err(), "laço de gatilho (simulado)");
        assert_eq!(protegido(|| 5_u8).unwrap(), 5);
    }

    #[test]
    fn panic_ou_mesa_que_nao_monta_numa_versao_decide_o_n2() {
        // Executor falso: a versão marcada "forge" falha; a outra joga igual.
        let a = pacto(PlayerRef::Target(0));
        let mut b = a.clone();
        b.collector_number = "forge".into();
        let ok = || Rastro { decisoes: vec![MARCA_EXERCIDA.into()], exercida: true, log: vec![], estado: 0, placar: String::new() };
        let panica = |d: &CardDef, _c: u64| if d.collector_number == "forge" { Err(Falha::Panic("estouro".into())) } else { Ok(ok()) };
        assert_eq!(comparar_com(&a, &b, panica), DesfechoN2::Panic { versao: "Forge", mensagem: "estouro".into() });
        let nao_monta =
            |d: &CardDef, _c: u64| if d.collector_number == "forge" { Err(Falha::Montagem("deck vazio".into())) } else { Ok(ok()) };
        assert_eq!(comparar_com(&a, &b, nao_monta), DesfechoN2::Inconclusivo("deck vazio".into()));
        assert_eq!(comparar_com(&a, &b, |_: &CardDef, _: u64| Ok(ok())), DesfechoN2::Equivalente);
    }

    #[test]
    fn regra_de_escolha_cobre_lista_vazia() {
        for r in [Regra::Primeira, Regra::Ultima, Regra::Meio] {
            assert_eq!(r.indice(0), 0);
            assert!(r.indice(5) < 5);
        }
        assert_eq!(Regra::Ultima.indice(5), 4);
        assert_eq!(Regra::Meio.indice(5), 2);
    }

    #[test]
    fn fumaca_com_pool_vazio_nao_joga_e_nao_passa() {
        let f = fumaca(&[], 3);
        assert_eq!(f.partidas, 0);
        assert!(!f.passou(), "sem partida não há prova");
    }

    #[test]
    fn fumaca_joga_partidas_inteiras_e_lanca_cartas_do_pool() {
        let pool = vec![
            criatura("Urso Inventado", vec![ManaSymbol::Generic(1), ManaSymbol::Colored(Color::Green)], vec![CardType::Creature], "Bear", (2, 2)),
            feitico(
                "Raio Inventado",
                Effect::DealDamageToPlayer { amount: Value::Const(3), player: PlayerRef::Target(0) },
                vec![TargetSpec::single(TargetKind::Player(PlayerRef::Each), "jogador alvo")],
            ),
        ];
        let f = fumaca(&pool, 4);
        assert_eq!(f.partidas, 4);
        assert!(f.panics.is_empty(), "{:?}", f.panics);
        assert!(f.cartas_lancadas > 0, "nenhuma carta do pool foi lançada");
        assert_eq!(f.vitorias + f.empates() + u64::try_from(f.em_andamento.len()).unwrap(), 4);
    }
}
