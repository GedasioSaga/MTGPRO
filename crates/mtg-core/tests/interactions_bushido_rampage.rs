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

//! Bushido (CR 702.45) e Rampage (CR 702.23) contra **cartas reais do
//! catálogo**, não sintéticas — mesmo motivo de `interactions_annihilator.rs`:
//! os testes de unidade em `engine/derived.rs` provam que o motor executa a
//! regra com uma criatura montada à mão; o que falta provar é que o IR que o
//! compilador de oráculo guardou no `data/catalog.db` chega ao mesmo lugar, e
//! que o gatilho passa pela declaração de bloqueio real
//! (`combat::declare_blockers`), não por um `emit` de evento sintético.
//!
//! Sem `data/catalog.db` o teste **falha**, e não passa em silêncio.

use std::sync::Arc;

use mtg_core::card::{Ability, CardDatabase, CardDef};
use mtg_core::engine::PlayerConfig;
use mtg_core::engine::{combat, layers, stack, turn, Agent, FirstLegalAgent, Game, GameConfig};
use mtg_core::event::{Defender, Step};
use mtg_core::ids::{CardDefId, ObjectId, PlayerId};
use mtg_core::ir::Keyword;
use mtg_core::mana::ManaCost;
use mtg_core::types::{CardType, Rarity, TypeLine};
use mtg_core::zone::ZoneId;

const P0: PlayerId = PlayerId::P0;
const P1: PlayerId = PlayerId::P1;

const CARTA_COM_BUSHIDO: &str = "Nezumi Ronin";
const CARTA_COM_RAMPAGE: &str = "Craw Giant";

/// Mesma regra de `interactions_annihilator.rs`: `MTG_DB_PATH` manda quando
/// definido, senão a raiz do workspace vem de `CARGO_MANIFEST_DIR`.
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

fn permanente_qualquer(id: u32, nome: &str) -> CardDef {
    CardDef {
        id: CardDefId(id),
        name: nome.to_string(),
        mana_cost: ManaCost::FREE,
        type_line: TypeLine { supertypes: Vec::new(), types: vec![CardType::Creature], subtypes: Vec::new() },
        color_override: None,
        power: Some(1),
        toughness: Some(1),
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

/// Mesa de duas pessoas com uma carta real e N permanentes quaisquer do outro
/// lado. Devolve `(game, carta_real, [permanentes quaisquer])`.
fn mesa<const N: usize>(nome_real: &str) -> (Game, ObjectId, [ObjectId; N]) {
    let real = carta_do_catalogo(nome_real);
    let mut outros: Vec<CardDef> = (0..N).map(|i| permanente_qualquer(900_001 + i as u32, "Alvo")).collect();
    let mut cards = vec![real];
    cards.append(&mut outros);
    let mut db = CardDatabase::new(cards);
    db.reindex();
    let id_real = db.cards[0].id;
    let ids_outros: Vec<CardDefId> = (0..N).map(|i| db.cards[1 + i].id).collect();

    let deck_p0: Vec<CardDefId> = (0..20).map(|_| id_real).collect();
    let deck_p1: Vec<CardDefId> = (0..20)
        .map(|i| ids_outros[i % ids_outros.len().max(1)])
        .collect();
    let players = vec![
        PlayerConfig { name: "A".into(), deck: deck_p0, commander: None },
        PlayerConfig { name: "B".into(), deck: deck_p1, commander: None },
    ];
    let agents: Vec<Box<dyn Agent>> = vec![Box::new(FirstLegalAgent), Box::new(FirstLegalAgent)];
    let config = GameConfig { allow_mulligan: false, ..Default::default() };
    let mut game = match Game::new(Arc::new(db), players, agents, config, 42) {
        Ok(g) => g,
        Err(e) => panic!("montagem da partida falhou: {e}"),
    };

    game.state.active_player = P0;
    game.state.priority_player = P0;
    game.state.step = Step::DeclareAttackers;
    game.state.consecutive_passes = 0;

    let real_obj = plantar(&mut game, P0, id_real, ZoneId::BATTLEFIELD);
    let outros_obj: Vec<ObjectId> =
        ids_outros.iter().map(|id| plantar(&mut game, P1, *id, ZoneId::BATTLEFIELD)).collect();
    let outros_arr: [ObjectId; N] = outros_obj.try_into().unwrap_or_else(|v: Vec<ObjectId>| {
        panic!("esperava {N} permanentes quaisquer, montou {}", v.len())
    });
    (game, real_obj, outros_arr)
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

fn forca_de(game: &Game, obj: ObjectId) -> i32 {
    layers::characteristics(game, obj).map(|c| c.power).unwrap_or_else(|| panic!("{obj} sem características"))
}

fn resistencia_de(game: &Game, obj: ObjectId) -> i32 {
    layers::characteristics(game, obj).map(|c| c.toughness).unwrap_or_else(|| panic!("{obj} sem características"))
}

// ---------------------------------------------------------------------------
// Bushido (CR 702.45) — Nezumi Ronin
// ---------------------------------------------------------------------------

#[test]
fn o_ir_do_catalogo_traz_a_palavra_chave_bushido() {
    let def = carta_do_catalogo(CARTA_COM_BUSHIDO);
    let tem = def.abilities.iter().any(|a| matches!(a, Ability::Keyword(Keyword::Bushido(1))));
    assert!(tem, "'{CARTA_COM_BUSHIDO}' deveria ter Bushido 1 no IR; abilities = {:?}", def.abilities);
}

/// CR 702.45a com a carta do banco: Nezumi Ronin (3/1) bloqueia um atacante
/// qualquer e recebe +1/+1 até o final do turno — a habilidade executando de
/// ponta a ponta por `combat::declare_blockers` real.
#[test]
fn nezumi_ronin_de_carta_real_cresce_ao_bloquear() {
    let (mut game, ronin, [atacante]) = mesa::<1>(CARTA_COM_BUSHIDO);
    // O atacante é do lado de fora (P1); Nezumi Ronin (P0) é quem bloqueia,
    // então é P1 quem precisa atacar P0 primeiro.
    game.state.active_player = P1;
    game.state.priority_player = P1;
    game.state.consecutive_passes = 0;

    let (poder_antes, resistencia_antes) = (forca_de(&game, ronin), resistencia_de(&game, ronin));

    combat::declare_attackers(&mut game, &[(atacante, Defender::Player(P0))]);
    game.state.step = Step::DeclareBlockers;
    combat::declare_blockers(&mut game, &[(ronin, atacante)]);
    assert_eq!(
        game.state.pending_triggers.len(),
        1,
        "Bushido tem de disparar quando Nezumi Ronin bloqueia"
    );

    stack::put_triggers_on_stack(&mut game);
    esvaziar_pilha(&mut game);

    assert_eq!(forca_de(&game, ronin), poder_antes + 1, "CR 702.45a — +1/+1");
    assert_eq!(resistencia_de(&game, ronin), resistencia_antes + 1);
}

// ---------------------------------------------------------------------------
// Rampage (CR 702.23) — Craw Giant
// ---------------------------------------------------------------------------

#[test]
fn o_ir_do_catalogo_traz_a_palavra_chave_rampage() {
    let def = carta_do_catalogo(CARTA_COM_RAMPAGE);
    let tem = def.abilities.iter().any(|a| matches!(a, Ability::Keyword(Keyword::Rampage(2))));
    assert!(tem, "'{CARTA_COM_RAMPAGE}' deveria ter Rampage 2 no IR; abilities = {:?}", def.abilities);
}

/// CR 702.23a com a carta do banco: Craw Giant (6/4) ataca e é bloqueado por
/// TRÊS criaturas — duas além da primeira, cada uma valendo Rampage 2, então
/// +4/+4 até o final do turno.
#[test]
fn craw_giant_de_carta_real_escala_com_tres_bloqueadoras() {
    let (mut game, craw_giant, bloqueadoras) = mesa::<3>(CARTA_COM_RAMPAGE);
    let poder_antes = forca_de(&game, craw_giant);

    combat::declare_attackers(&mut game, &[(craw_giant, Defender::Player(P1))]);
    game.state.step = Step::DeclareBlockers;
    let atribuicoes: Vec<(ObjectId, ObjectId)> =
        bloqueadoras.iter().map(|&b| (b, craw_giant)).collect();
    combat::declare_blockers(&mut game, &atribuicoes);
    assert_eq!(
        game.state.pending_triggers.len(),
        1,
        "Rampage tem de disparar quando Craw Giant se torna bloqueado"
    );

    stack::put_triggers_on_stack(&mut game);
    esvaziar_pilha(&mut game);

    assert_eq!(
        forca_de(&game, craw_giant),
        poder_antes + 4,
        "CR 702.23a — (3 bloqueadoras − 1) × rampage 2 = +4/+4"
    );
}
