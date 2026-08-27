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

//! Aniquilador (CR 702.108) contra **carta real do catálogo**, não sintética.
//!
//! Os testes de unidade em `engine/derived.rs` montam a criatura com
//! Aniquilador à mão. Isso prova que o motor executa a regra, mas não prova
//! que o IR que o compilador de oráculo guardou no `data/catalog.db` chega ao
//! mesmo lugar — e foi exatamente essa distância entre "sintético passa" e "a
//! carta do banco funciona" que deixou Aniquilador contando como jogável (23
//! cartas impressas) sem que a habilidade que dá nome à palavra-chave jamais
//! executasse: `grep -rn "Annihilator" crates/mtg-core/src/engine/` dava zero
//! antes desta rodada.
//!
//! Por isso aqui a carta vem do banco, com o `definition` que o importador
//! escreveu, desserializada pelo mesmo `serde` que a partida usa, e o gatilho
//! passa pela declaração de ataque real (`combat::declare_attackers`), não por
//! um `emit` de evento sintético.
//!
//! Sem `data/catalog.db` o teste **falha**, e não passa em silêncio: um teste
//! de fidelidade que se auto-desliga é pior que nenhum.

use std::sync::Arc;

use mtg_core::card::{Ability, CardDatabase, CardDef};
use mtg_core::engine::PlayerConfig;
use mtg_core::engine::{combat, stack, turn, Agent, FirstLegalAgent, Game, GameConfig};
use mtg_core::event::{Defender, Step};
use mtg_core::ids::{CardDefId, ObjectId, PlayerId};
use mtg_core::ir::Keyword;
use mtg_core::mana::ManaCost;
use mtg_core::types::{CardType, Rarity, TypeLine};
use mtg_core::zone::{ZoneId, ZoneKind};

const P0: PlayerId = PlayerId::P0;
const P1: PlayerId = PlayerId::P1;

/// Carta-cenário: 6/6 sem voar nem alcançar, Aniquilador 1 e mais duas
/// habilidades (sacrifício de recompra, ciclar) que não interferem no combate
/// — é a mesma carta que o `pedidoDeIr` da rodada citou por nome.
const CARTA_COM_ANNIHILATOR: &str = "Eldrazi Ravager";

/// Onde está o `data/catalog.db` visto de dentro do teste. Mesma regra de
/// `tests/fuzz.rs` e `tests/interactions_ward.rs`: `cargo test` roda com o
/// diretório do crate como cwd, então a raiz do workspace vem de
/// `CARGO_MANIFEST_DIR`, e `MTG_DB_PATH` continua mandando quando definido —
/// é o que faz o A/B com banco de rascunho valer.
fn catalog_db_path() -> std::path::PathBuf {
    if let Ok(explicit) = std::env::var(mtg_db::DB_PATH_ENV) {
        return std::path::PathBuf::from(explicit);
    }
    std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(mtg_db::DEFAULT_DB_PATH)
}

/// Lê UMA carta jogável do banco pelo nome, já desserializada para `CardDef`.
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

/// Permanente-alvo: uma criatura baunilha qualquer, para o defensor ter o que
/// sacrificar. `id` fora da faixa do catálogo para não colidir quando o
/// `CardDatabase` reindexa.
fn permanente_qualquer(id: u32, nome: &str) -> CardDef {
    CardDef {
        id: CardDefId(id),
        name: nome.to_string(),
        mana_cost: ManaCost::FREE,
        type_line: TypeLine {
            supertypes: Vec::new(),
            types: vec![CardType::Creature],
            subtypes: Vec::new(),
        },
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

/// Mesa de duas pessoas: P0 com a criatura do catálogo, P1 com dois
/// permanentes quaisquer para poder escolher qual sacrificar (Aniquilador 1
/// só leva um; o segundo é o controle de que o efeito não zera o campo
/// inteiro), fase de declaração de atacantes, ativo P0.
///
/// Devolve `(game, atacante, [permanente P1 #1, permanente P1 #2])`.
fn mesa() -> (Game, ObjectId, [ObjectId; 2]) {
    let real = carta_do_catalogo(CARTA_COM_ANNIHILATOR);
    let mut db = CardDatabase::new(vec![real, permanente_qualquer(900_001, "Alvo 1"), permanente_qualquer(900_002, "Alvo 2")]);
    db.reindex();
    // `reindex` renumera por posição — a âncora estável é a posição no vetor,
    // não o id impresso no `definition` do banco.
    let id_atacante = db.cards[0].id;
    let id_alvo_1 = db.cards[1].id;
    let id_alvo_2 = db.cards[2].id;

    let deck_p0: Vec<CardDefId> = (0..20).map(|_| id_atacante).collect();
    let deck_p1: Vec<CardDefId> =
        (0..20).map(|i| if i % 2 == 0 { id_alvo_1 } else { id_alvo_2 }).collect();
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

    let atacante = plantar(&mut game, P0, id_atacante, ZoneId::BATTLEFIELD);
    let alvo_1 = plantar(&mut game, P1, id_alvo_1, ZoneId::BATTLEFIELD);
    let alvo_2 = plantar(&mut game, P1, id_alvo_2, ZoneId::BATTLEFIELD);
    (game, atacante, [alvo_1, alvo_2])
}

/// Tira da biblioteca de `dono` a primeira cópia da carta pedida e a põe na
/// zona. Entra em pânico se ela não estiver lá — em teste, não achar é falha.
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

fn zona_de(game: &Game, obj: ObjectId) -> ZoneKind {
    game.state
        .object(obj)
        .map(|o| o.zone.kind)
        .unwrap_or_else(|| panic!("{obj} não existe"))
}

/// Pré-condição explícita: o IR que o banco guardou para a carta-cenário tem
/// mesmo a palavra-chave. Se o compilador de oráculo mudar e parar de emitir
/// `Annihilator`, é este assert que avisa — e não o teste de combate abaixo
/// passando por motivo errado.
#[test]
fn o_ir_do_catalogo_traz_a_palavra_chave_annihilator() {
    let def = carta_do_catalogo(CARTA_COM_ANNIHILATOR);
    let tem_annihilator = def
        .abilities
        .iter()
        .any(|a| matches!(a, Ability::Keyword(Keyword::Annihilator(1))));
    assert!(
        tem_annihilator,
        "'{CARTA_COM_ANNIHILATOR}' deveria ter Annihilator 1 no IR; abilities = {:?}",
        def.abilities
    );
}

/// CR 702.108a com a carta do banco: atacar com Eldrazi Ravager faz o
/// DEFENSOR sacrificar um permanente — a habilidade que dá nome à carta,
/// executando de ponta a ponta pelo `combat::declare_attackers` real.
#[test]
fn ravager_de_carta_real_ataca_e_defensor_sacrifica() {
    let (mut game, atacante, [alvo_1, alvo_2]) = mesa();

    combat::declare_attackers(&mut game, &[(atacante, Defender::Player(P1))]);
    assert_eq!(
        game.state.pending_triggers.len(),
        1,
        "'{CARTA_COM_ANNIHILATOR}' atacou: Aniquilador tem de disparar"
    );

    stack::put_triggers_on_stack(&mut game);
    esvaziar_pilha(&mut game);

    let restantes =
        [alvo_1, alvo_2].into_iter().filter(|&o| zona_de(&game, o) == ZoneKind::Battlefield).count();
    assert_eq!(
        restantes, 1,
        "Aniquilador 1 sacrifica exatamente um dos dois permanentes do defensor"
    );
    assert_eq!(
        zona_de(&game, atacante),
        ZoneKind::Battlefield,
        "quem sacrifica é o defensor (P1) — o próprio Ravager não sai do campo"
    );
}
