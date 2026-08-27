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

//! Ward (CR 702.21) contra **carta real do catálogo**, não sintética.
//!
//! Os testes de unidade em `engine/derived.rs` montam a criatura com ward à
//! mão. Isso prova que o motor executa a regra, mas não prova que o IR que o
//! compilador de oráculo de fato guardou no `data/catalog.db` chega ao mesmo
//! lugar — e foi exatamente essa distância entre "sintético passa" e "a carta
//! do banco funciona" que escondeu, por rodadas, palavras-chave que contavam
//! como jogáveis sem fazer nada.
//!
//! Por isso aqui a carta vem do banco, com o `definition` que o importador
//! escreveu, desserializado pelo mesmo `serde` que a partida usa.
//!
//! Sem `data/catalog.db` o teste **falha**, e não passa em silêncio: um teste
//! de fidelidade que se auto-desliga é pior que nenhum.

use std::sync::Arc;

use mtg_core::action::{Action, TargetChoice};
use mtg_core::card::{Ability, CardDatabase, CardDef};
use mtg_core::engine::PlayerConfig;
use mtg_core::engine::{cast, stack, triggers, turn, Agent, FirstLegalAgent, Game, GameConfig};
use mtg_core::event::Step;
use mtg_core::ids::{CardDefId, ObjectId, PlayerId};
use mtg_core::ir::{Effect, Keyword, ObjRef, Selector, TargetKind, TargetSpec};
use mtg_core::mana::{ManaCost, ManaSymbol};
use mtg_core::types::{CardType, Rarity, TypeLine};
use mtg_core::zone::{ZoneId, ZoneKind};

const P0: PlayerId = PlayerId::P0;
const P1: PlayerId = PlayerId::P1;

/// Carta-cenário: criatura com `Flying` + `Ward {2}` e nada mais no corpo.
/// Escolhida por ser o caso limpo — o gatilho de ward é a única coisa que pode
/// acontecer quando ela vira alvo.
const CARTA_COM_WARD: &str = "Waterfall Aerialist";

/// Id sintético do feitiço de remoção. Fora da faixa dos ids do catálogo para
/// não colidir com carta nenhuma quando o `CardDatabase` reindexa.
const ID_REMOCAO: u32 = 900_001;

/// Onde está o `data/catalog.db` visto de dentro do teste. Mesma regra de
/// `tests/fuzz.rs`: `cargo test` roda com o diretório do crate como cwd, então
/// a raiz do workspace vem de `CARGO_MANIFEST_DIR`, e `MTG_DB_PATH` continua
/// mandando quando definido (é o que faz o A/B com banco de rascunho valer).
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

/// Feitiço sintético "destrua a criatura alvo", grátis. O único preço que estes
/// testes cobram é o do ward; um custo de lançamento misturaria os dois.
fn removedor() -> CardDef {
    CardDef {
        id: CardDefId(ID_REMOCAO),
        name: "Remoção de Teste".to_string(),
        mana_cost: ManaCost::FREE,
        type_line: TypeLine {
            supertypes: Vec::new(),
            types: vec![CardType::Sorcery],
            subtypes: Vec::new(),
        },
        color_override: None,
        power: None,
        toughness: None,
        loyalty: None,
        abilities: Vec::new(),
        spell_effect: Some(Effect::Destroy {
            target: ObjRef::Target(0),
            no_regeneration: false,
        }),
        spell_targets: vec![TargetSpec::single(
            TargetKind::Object(Selector::creatures()),
            "criatura alvo",
        )],
        oracle_text: "Destroy target creature.".to_string(),
        flavor_text: None,
        rarity: Rarity::Common,
        set_code: "TST".to_string(),
        collector_number: String::new(),
        artist: None,
        art_key: None,
    }
}

/// Mesa de duas pessoas: P0 com a criatura do catálogo, P1 com a remoção na
/// mão, prioridade e fase principal de P1, e `mana` no pool dele.
///
/// Devolve `(game, criatura de P0, mágica na mão de P1)`.
fn mesa(mana: u16) -> (Game, ObjectId, ObjectId) {
    let real = carta_do_catalogo(CARTA_COM_WARD);
    let mut db = CardDatabase::new(vec![real, removedor()]);
    db.reindex();
    // `reindex` RENUMERA por posição — o `CardDefId(15045)` que veio do banco
    // vira `CardDefId(0)` neste catálogo de duas cartas. A âncora estável é a
    // posição no vetor, nunca o id impresso no `definition`; ler o id daqui é o
    // que faz os decks abaixo apontarem para as cartas certas.
    let id_criatura = db.cards[0].id;
    let id_magica = db.cards[1].id;

    // 40 cartas alternadas: as sete da mão inicial são compradas na montagem, e
    // o que `plantar` procura tem de sobrar na biblioteca depois disso.
    let deck: Vec<CardDefId> = (0..40)
        .map(|i| if i % 2 == 0 { id_criatura } else { id_magica })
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

    game.state.active_player = P1;
    game.state.priority_player = P1;
    game.state.step = Step::PrecombatMain;
    game.state.consecutive_passes = 0;
    let pool = &mut game.state.player_mut(P1).mana_pool;
    pool.colored = [mana; 5];
    pool.colorless = mana;

    let criatura = plantar(&mut game, P0, id_criatura, ZoneId::BATTLEFIELD);
    let magica = plantar(&mut game, P1, id_magica, ZoneId::hand(P1));
    (game, criatura, magica)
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

fn lancar(game: &mut Game, quem: PlayerId, magica: ObjectId, alvo: ObjectId) {
    let acao = Action::CastSpell {
        object: magica,
        face: 0,
        targets: vec![TargetChoice::Object(alvo)],
        x: 0,
        modes: Vec::new(),
        mana_plan: Vec::new(),
    };
    if let Err(e) = cast::execute(game, quem, acao) {
        panic!("lançar a remoção falhou: {e}");
    }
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
/// `Ward`, é este assert que avisa — e não os dois testes abaixo passando por
/// motivo errado.
#[test]
fn o_ir_do_catalogo_traz_a_palavra_chave_ward() {
    let def = carta_do_catalogo(CARTA_COM_WARD);
    let tem_ward = def
        .abilities
        .iter()
        .any(|a| matches!(a, Ability::Keyword(Keyword::Ward(_))));
    assert!(
        tem_ward,
        "'{CARTA_COM_WARD}' deveria ter Ward no IR; abilities = {:?}",
        def.abilities
    );
}

/// CR 702.21b com a carta do banco: o oponente que não pode pagar {2} tem a
/// remoção anulada, e a criatura fica no campo.
#[test]
fn ward_de_carta_real_anula_a_remocao_nao_paga() {
    // Pool vazio contra ward {2}. `mesa` enche as seis reservas de mana com o
    // valor pedido, então qualquer número acima de zero já pagaria o ward.
    let (mut game, criatura, magica) = mesa(0);

    lancar(&mut game, P1, magica, criatura);
    triggers::collect(&mut game);
    assert_eq!(
        game.state.pending_triggers.len(),
        1,
        "'{CARTA_COM_WARD}' virou alvo de mágica do oponente: o ward tem de disparar"
    );

    stack::put_triggers_on_stack(&mut game);
    esvaziar_pilha(&mut game);

    assert_eq!(
        zona_de(&game, criatura),
        ZoneKind::Battlefield,
        "a criatura do catálogo sobreviveu: o ward anulou a remoção"
    );
    assert_eq!(
        zona_de(&game, magica),
        ZoneKind::Graveyard,
        "CR 701.5 — a mágica anulada vai ao cemitério"
    );
}

/// O outro lado: com mana para pagar, o ward não anula nada.
#[test]
fn ward_de_carta_real_pago_deixa_a_remocao_resolver() {
    let (mut game, criatura, magica) = mesa(5);
    let pool_antes = game.state.player(P1).mana_pool.total();

    lancar(&mut game, P1, magica, criatura);
    triggers::collect(&mut game);
    stack::put_triggers_on_stack(&mut game);
    esvaziar_pilha(&mut game);

    assert_eq!(
        zona_de(&game, criatura),
        ZoneKind::Graveyard,
        "ward pago não anula: a remoção resolveu"
    );
    assert_eq!(
        pool_antes - game.state.player(P1).mana_pool.total(),
        2,
        "o {{2}} do ward saiu do pool de quem lançou"
    );
}

/// Sanidade do custo lido do banco: o ward da carta-cenário é mesmo {2}
/// genérico. Se o importador passar a emitir outro custo, o teste acima
/// continuaria verde por acidente enquanto o preço mudava.
#[test]
fn o_custo_de_ward_lido_do_banco_e_dois_genericos() {
    let def = carta_do_catalogo(CARTA_COM_WARD);
    let custo = def.abilities.iter().find_map(|a| match a {
        Ability::Keyword(Keyword::Ward(c)) => Some((**c).clone()),
        _ => None,
    });
    assert_eq!(
        custo,
        Some(mtg_core::ir::Cost::Mana(vec![ManaSymbol::Generic(2)])),
        "o custo de ward de '{CARTA_COM_WARD}' mudou no banco"
    );
}
