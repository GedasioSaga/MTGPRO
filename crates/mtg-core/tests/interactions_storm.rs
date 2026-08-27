// `unwrap`/`expect` em teste e idiomatico: o teste PRECISA explodir quando a
// premissa falha, e a mensagem de panico E o relatorio. O gate de clippy do
// projeto liga `unwrap_used`/`expect_used`, que sao lints da categoria
// `restriction`, pensados para producao. Sem esta isencao o gate nunca fecha,
// e quem roda o gate reporta falha que nao e dele.
//
// Precisa estar AQUI e nao no lib.rs: teste de integracao em tests/ e crate
// separado, compilado sem cfg(test) ativo no crate da lib, entao
// #![cfg_attr(test, allow(...))] no lib.rs nao alcanca este arquivo.
#![allow(clippy::unwrap_used, clippy::expect_used)]

//! Storm (CR 702.40), provado contra carta real do catálogo.
//!
//! Mesma razão de ser de `interactions_ward.rs`: o teste de unidade em
//! `engine/stack.rs` poderia montar tudo à mão, mas não prova que o IR que o
//! compilador de oráculo escreveu em `data/catalog.db` chega ao mesmo lugar —
//! `Ability::Keyword(Keyword::Storm)` era palavra que o compilador emitia e
//! nenhuma linha do motor lia antes de 24/08/2026.
//!
//! Sem `data/catalog.db` estes testes **falham**, e não passam em silêncio.

use std::sync::Arc;

use mtg_core::action::Action;
use mtg_core::card::{CardDatabase, CardDef};
use mtg_core::engine::{cast, stack, turn, Agent, FirstLegalAgent, Game, GameConfig, PlayerConfig};
use mtg_core::event::Step;
use mtg_core::ids::{CardDefId, ObjectId, PlayerId};
use mtg_core::ir::Effect;
use mtg_core::mana::ManaCost;
use mtg_core::types::{CardType, Rarity, TypeLine};
use mtg_core::zone::ZoneId;

const P0: PlayerId = PlayerId::P0;

/// "You gain 3 life. Storm (...)" — instantâneo simples, e o ganho de vida é
/// um número fácil de multiplicar à mão: com N cópias, o total é `3 * (N+1)`.
const CARTA_COM_STORM: &str = "Weather the Storm";

fn catalog_db_path() -> std::path::PathBuf {
    if let Ok(explicit) = std::env::var(mtg_db::DB_PATH_ENV) {
        return std::path::PathBuf::from(explicit);
    }
    std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(mtg_db::DEFAULT_DB_PATH)
}

fn carta_do_catalogo(nome: &str) -> CardDef {
    let path = catalog_db_path();
    let conn = match rusqlite::Connection::open(&path) {
        Ok(c) => c,
        Err(e) => panic!("não abriu {}: {e}", path.display()),
    };
    let definition: String = match conn.query_row(
        "SELECT definition FROM cards WHERE name = ?1 AND playable = 1",
        [nome],
        |row| row.get(0),
    ) {
        Ok(d) => d,
        Err(e) => panic!("'{nome}' não está jogável em {}: {e}", path.display()),
    };
    match serde_json::from_str(&definition) {
        Ok(def) => def,
        Err(e) => panic!("o IR de '{nome}' não desserializa: {e}"),
    }
}

/// Feitiço grátis, sem alvo, que não faz nada — só serve para incrementar
/// `spells_cast_this_turn` sem interferir em mais nada da mesa.
fn feitico_de_enchimento(id: u32, nome: &str) -> CardDef {
    CardDef {
        id: CardDefId(id),
        name: nome.to_string(),
        mana_cost: ManaCost::FREE,
        type_line: TypeLine { supertypes: Vec::new(), types: vec![CardType::Sorcery], subtypes: Vec::new() },
        color_override: None,
        power: None,
        toughness: None,
        loyalty: None,
        abilities: Vec::new(),
        spell_effect: Some(Effect::Nothing),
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

/// Mesa de duas pessoas com a carta real de Storm e dois feitiços de
/// enchimento na mão de P0, mais mana à vontade, na fase principal dele.
/// Devolve `(game, storm, enchimento_a, enchimento_b)`.
fn mesa() -> (Game, ObjectId, ObjectId, ObjectId) {
    let real = carta_do_catalogo(CARTA_COM_STORM);
    let enchimento = feitico_de_enchimento(900_101, "Feitiço de Enchimento");
    let mut db = CardDatabase::new(vec![real, enchimento]);
    db.reindex();
    let ids: Vec<CardDefId> = db.cards.iter().map(|c| c.id).collect();
    let (id_storm, id_enchimento) = (ids[0], ids[1]);

    let deck: Vec<CardDefId> = (0..40).map(|i| if i % 2 == 0 { id_storm } else { id_enchimento }).collect();
    let players = vec![
        PlayerConfig { name: "A".into(), deck: deck.clone(), commander: None },
        PlayerConfig { name: "B".into(), deck, commander: None },
    ];
    let agents: Vec<Box<dyn Agent>> = vec![Box::new(FirstLegalAgent), Box::new(FirstLegalAgent)];
    let config = GameConfig { allow_mulligan: false, ..Default::default() };
    let mut game = match Game::new(Arc::new(db), players, agents, config, 42) {
        Ok(g) => g,
        Err(e) => panic!("montagem da partida falhou: {e}"),
    };

    game.state.active_player = P0;
    game.state.priority_player = P0;
    game.state.step = Step::PrecombatMain;
    game.state.consecutive_passes = 0;
    let pool = &mut game.state.player_mut(P0).mana_pool;
    pool.colored = [10; 5];
    pool.colorless = 10;

    let storm = plantar(&mut game, id_storm, ZoneId::hand(P0));
    let a = plantar(&mut game, id_enchimento, ZoneId::hand(P0));
    let b = plantar(&mut game, id_enchimento, ZoneId::hand(P0));
    game.state.event_queue.clear();
    game.state.pending_triggers.clear();
    (game, storm, a, b)
}

fn plantar(game: &mut Game, card: CardDefId, zona: ZoneId) -> ObjectId {
    let id = turn::zone_objects(game, ZoneId::library(P0))
        .into_iter()
        .find(|o| game.state.object(*o).is_some_and(|s| s.card == card))
        .unwrap_or_else(|| panic!("nenhuma cópia de {card:?} na biblioteca"));
    turn::move_object(game, id, zona);
    id
}

fn lancar(game: &mut Game, magica: ObjectId) {
    let acao = Action::CastSpell {
        object: magica,
        face: 0,
        targets: Vec::new(),
        x: 0,
        modes: Vec::new(),
        mana_plan: Vec::new(),
    };
    if let Err(e) = cast::execute(game, P0, acao) {
        panic!("lançar a mágica de teste falhou: {e}");
    }
}

fn esvaziar_pilha(game: &mut Game) {
    let mut guarda = 0;
    while !game.state.stack.is_empty() {
        guarda += 1;
        assert!(guarda < 50, "a pilha não esvaziou");
        stack::resolve_top(game);
    }
}

/// CR 702.40a com a carta do banco, sem nenhuma mágica antes: storm copia
/// zero vezes, e o efeito acontece uma vez só — a mesma vida de sempre.
#[test]
fn storm_de_carta_real_sem_magica_antes_nao_copia() {
    let (mut game, storm, _a, _b) = mesa();
    let antes = game.state.player(P0).life;

    lancar(&mut game, storm);
    esvaziar_pilha(&mut game);

    assert_eq!(
        game.state.player(P0).life,
        antes + 3,
        "'{CARTA_COM_STORM}' sem storm nenhum acumulado: só o efeito original"
    );
}

/// **O teste desta etapa.** CR 702.40a com a carta do banco: duas mágicas
/// lançadas antes dão duas cópias, e cada uma resolve o efeito impresso —
/// 3 (original) + 3 + 3 = 9 de vida total.
#[test]
fn storm_de_carta_real_copia_uma_vez_por_magica_lancada_antes() {
    let (mut game, storm, a, b) = mesa();
    let antes = game.state.player(P0).life;

    lancar(&mut game, a);
    esvaziar_pilha(&mut game);
    lancar(&mut game, b);
    esvaziar_pilha(&mut game);

    assert_eq!(
        game.state.player(P0).spells_cast_this_turn,
        2,
        "duas mágicas de enchimento já foram lançadas neste turno"
    );

    lancar(&mut game, storm);
    esvaziar_pilha(&mut game);

    assert_eq!(
        game.state.player(P0).life,
        antes + 9,
        "'{CARTA_COM_STORM}' tem storm: duas mágicas antes dela ⇒ duas cópias ⇒ \
         3 (original) + 3 + 3 de vida"
    );
}

/// Storm conta TODAS as mágicas lançadas no turno, não só as do controlador
/// da mágica com storm (CR 702.40a fala de "spells cast", sem "you").
#[test]
fn storm_de_carta_real_conta_magica_do_oponente_tambem() {
    let real = carta_do_catalogo(CARTA_COM_STORM);
    let enchimento = feitico_de_enchimento(900_102, "Feitiço do Oponente");
    let mut db = CardDatabase::new(vec![real, enchimento]);
    db.reindex();
    let ids: Vec<CardDefId> = db.cards.iter().map(|c| c.id).collect();
    let (id_storm, id_enchimento) = (ids[0], ids[1]);

    let deck: Vec<CardDefId> = (0..40).map(|i| if i % 2 == 0 { id_storm } else { id_enchimento }).collect();
    let players = vec![
        PlayerConfig { name: "A".into(), deck: deck.clone(), commander: None },
        PlayerConfig { name: "B".into(), deck, commander: None },
    ];
    let agents: Vec<Box<dyn Agent>> = vec![Box::new(FirstLegalAgent), Box::new(FirstLegalAgent)];
    let config = GameConfig { allow_mulligan: false, ..Default::default() };
    let mut game = match Game::new(Arc::new(db), players, agents, config, 42) {
        Ok(g) => g,
        Err(e) => panic!("montagem da partida falhou: {e}"),
    };

    game.state.active_player = PlayerId::P1;
    game.state.priority_player = PlayerId::P1;
    game.state.step = Step::PrecombatMain;
    game.state.consecutive_passes = 0;
    for p in [PlayerId::P0, PlayerId::P1] {
        let pool = &mut game.state.player_mut(p).mana_pool;
        pool.colored = [10; 5];
        pool.colorless = 10;
    }

    let opponent_spell = plantar(&mut game, id_enchimento, ZoneId::hand(PlayerId::P1));
    let storm = plantar(&mut game, id_storm, ZoneId::hand(PlayerId::P0));
    game.state.event_queue.clear();
    game.state.pending_triggers.clear();

    let acao = Action::CastSpell {
        object: opponent_spell,
        face: 0,
        targets: Vec::new(),
        x: 0,
        modes: Vec::new(),
        mana_plan: Vec::new(),
    };
    if let Err(e) = cast::execute(&mut game, PlayerId::P1, acao) {
        panic!("lançar a mágica do oponente falhou: {e}");
    }
    esvaziar_pilha(&mut game);

    game.state.active_player = PlayerId::P0;
    game.state.priority_player = PlayerId::P0;
    let antes = game.state.player(PlayerId::P0).life;

    lancar(&mut game, storm);
    esvaziar_pilha(&mut game);

    assert_eq!(
        game.state.player(PlayerId::P0).life,
        antes + 6,
        "a mágica do OPONENTE conta para storm: uma antes ⇒ uma cópia ⇒ 3 + 3"
    );
}
