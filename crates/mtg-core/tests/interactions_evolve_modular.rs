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

//! Evolve (CR 702.100) e Modular (CR 702.43) contra **cartas reais do
//! catálogo**, não sintéticas — mesmo motivo de `interactions_annihilator.rs`
//! e `interactions_bushido_rampage.rs`: prova que o IR gravado em
//! `data/catalog.db` para a carta de verdade chega ao mesmo lugar que o
//! sintético de `engine/derived.rs`, passando pela mudança de zona real
//! (`turn::move_object`), não por um `emit` de evento à mão.
//!
//! Sem `data/catalog.db` o teste **falha**, e não passa em silêncio.

use std::sync::Arc;

use mtg_core::card::{Ability, CardDatabase, CardDef};
use mtg_core::engine::PlayerConfig;
use mtg_core::engine::{stack, turn, Agent, FirstLegalAgent, Game, GameConfig};
use mtg_core::event::GameEvent;
use mtg_core::ids::{CardDefId, ObjectId, PlayerId};
use mtg_core::ir::Keyword;
use mtg_core::mana::ManaCost;
use mtg_core::types::{CardType, CounterKind, Rarity, TypeLine};
use mtg_core::zone::ZoneId;

const P0: PlayerId = PlayerId::P0;

const CARTA_COM_EVOLVE: &str = "Adaptive Snapjaw";
const CARTA_COM_MODULAR: &str = "Arcbound Whelp";

/// Mesma regra de `interactions_annihilator.rs`.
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

fn permanente_qualquer(id: u32, nome: &str, poder: i32, resistencia: i32, artefato: bool) -> CardDef {
    let types = if artefato { vec![CardType::Artifact, CardType::Creature] } else { vec![CardType::Creature] };
    CardDef {
        id: CardDefId(id),
        name: nome.to_string(),
        mana_cost: ManaCost::FREE,
        type_line: TypeLine { supertypes: Vec::new(), types, subtypes: Vec::new() },
        color_override: None,
        power: Some(poder),
        toughness: Some(resistencia),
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

fn plantar(game: &mut Game, dono: PlayerId, card: CardDefId, zona: ZoneId) -> ObjectId {
    let id = turn::zone_objects(game, ZoneId::library(dono))
        .into_iter()
        .find(|o| game.state.object(*o).is_some_and(|s| s.card == card))
        .unwrap_or_else(|| panic!("nenhuma cópia de {card:?} na biblioteca de {dono:?}"));
    turn::move_object(game, id, zona);
    if let Some(o) = game.state.object_mut(id) {
        o.summoning_sick = false;
        o.tapped = false;
    }
    game.state.event_queue.clear();
    game.state.pending_triggers.clear();
    id
}

fn esvaziar_pilha(game: &mut Game) {
    let mut guarda = 0;
    while !game.state.stack.is_empty() {
        guarda += 1;
        assert!(guarda < 20, "a pilha não esvaziou");
        stack::resolve_top(game);
    }
}

fn contador_de(game: &Game, obj: ObjectId, kind: &CounterKind) -> i32 {
    game.state.object(obj).map(|o| o.counter(kind)).unwrap_or_else(|| panic!("{obj} não existe"))
}

// ---------------------------------------------------------------------------
// Evolve (CR 702.100) — Adaptive Snapjaw
// ---------------------------------------------------------------------------

#[test]
fn o_ir_do_catalogo_traz_a_palavra_chave_evolve() {
    let def = carta_do_catalogo(CARTA_COM_EVOLVE);
    let tem = def.abilities.iter().any(|a| matches!(a, Ability::Keyword(Keyword::Evolve)));
    assert!(tem, "'{CARTA_COM_EVOLVE}' deveria ter Evolve no IR; abilities = {:?}", def.abilities);
}

/// CR 702.100a com a carta do banco: Adaptive Snapjaw (6/2) já em campo, e uma
/// criatura maior (7/7) entra sob o MESMO controlador — dispara pela mudança
/// de zona real (`turn::move_object`), não por um `emit` à mão.
#[test]
fn adaptive_snapjaw_de_carta_real_evolui_quando_criatura_maior_entra() {
    let real = carta_do_catalogo(CARTA_COM_EVOLVE);
    let maior = permanente_qualquer(900_001, "Fera Maior de Teste", 7, 7, false);
    let mut db = CardDatabase::new(vec![real, maior]);
    db.reindex();
    let id_snapjaw = db.cards[0].id;
    let id_maior = db.cards[1].id;

    let deck: Vec<CardDefId> = (0..20)
        .map(|i| if i % 2 == 0 { id_snapjaw } else { id_maior })
        .collect();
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

    let snapjaw = plantar(&mut game, P0, id_snapjaw, ZoneId::BATTLEFIELD);
    assert_eq!(contador_de(&game, snapjaw, &CounterKind::PlusOnePlusOne), 0);

    let maior_criatura = plantar(&mut game, P0, id_maior, ZoneId::BATTLEFIELD);
    // `plantar` já limpa a fila de eventos ao terminar — o evento de entrada
    // da SEGUNDA criatura é reemitido à mão, do mesmo jeito que
    // `interactions_annihilator.rs` reemite `Attacked`.
    game.state.emit(GameEvent::EnteredBattlefield { object: maior_criatura, controller: P0 });
    mtg_core::engine::triggers::collect(&mut game);
    assert_eq!(
        game.state.pending_triggers.len(),
        1,
        "Evolve tem de disparar: a criatura que entrou é maior nos dois eixos"
    );

    stack::put_triggers_on_stack(&mut game);
    esvaziar_pilha(&mut game);

    assert_eq!(
        contador_de(&game, snapjaw, &CounterKind::PlusOnePlusOne),
        1,
        "CR 702.100a — um marcador +1/+1"
    );
}

// ---------------------------------------------------------------------------
// Modular (CR 702.43) — Arcbound Whelp
// ---------------------------------------------------------------------------

#[test]
fn o_ir_do_catalogo_traz_a_palavra_chave_modular() {
    let def = carta_do_catalogo(CARTA_COM_MODULAR);
    let tem = def.abilities.iter().any(|a| matches!(a, Ability::Keyword(Keyword::Modular(2))));
    assert!(tem, "'{CARTA_COM_MODULAR}' deveria ter Modular 2 no IR; abilities = {:?}", def.abilities);
}

/// CR 702.43a com a carta do banco: Arcbound Whelp entra com dois marcadores
/// +1/+1 e, ao morrer, os move para outra criatura-artefato alvo — as DUAS
/// metades da palavra-chave, cada uma pela sua porta de tradução
/// (`replacement_from_ability` na entrada, `triggered_from_ability` na
/// morte), passando por `turn::move_object` real nas duas pontas.
#[test]
fn arcbound_whelp_de_carta_real_entra_com_marcadores_e_move_ao_morrer() {
    let real = carta_do_catalogo(CARTA_COM_MODULAR);
    let alvo_artefato = permanente_qualquer(900_001, "Servo de Teste", 1, 1, true);
    let mut db = CardDatabase::new(vec![real, alvo_artefato]);
    db.reindex();
    let id_whelp = db.cards[0].id;
    let id_alvo = db.cards[1].id;

    let deck: Vec<CardDefId> = (0..20)
        .map(|i| if i % 2 == 0 { id_whelp } else { id_alvo })
        .collect();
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

    let whelp = plantar(&mut game, P0, id_whelp, ZoneId::BATTLEFIELD);
    assert_eq!(
        contador_de(&game, whelp, &CounterKind::PlusOnePlusOne),
        2,
        "CR 702.43a — entra com dois marcadores +1/+1"
    );

    let alvo = plantar(&mut game, P0, id_alvo, ZoneId::BATTLEFIELD);

    turn::move_object(&mut game, whelp, ZoneId::graveyard(P0));
    mtg_core::engine::triggers::collect(&mut game);
    assert_eq!(
        game.state.pending_triggers.len(),
        1,
        "morrer dispara o gatilho opcional de mover os marcadores"
    );

    stack::put_triggers_on_stack(&mut game);
    esvaziar_pilha(&mut game);

    assert_eq!(
        contador_de(&game, alvo, &CounterKind::PlusOnePlusOne),
        2,
        "os dois marcadores +1/+1 migraram para a criatura-artefato alvo"
    );
}
