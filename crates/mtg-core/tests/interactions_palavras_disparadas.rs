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

//! Palavras-chave que **são** habilidades disparadas (CR 702), provadas contra
//! carta real do catálogo — Ímpeto, Exaltar e Aflição.
//!
//! Mesma razão de ser de `interactions_ward.rs`: o teste de unidade em
//! `engine/derived.rs` monta a criatura à mão e prova que o motor executa a
//! regra, mas não prova que o IR que o compilador de oráculo escreveu em
//! `data/catalog.db` chega ao mesmo lugar. Foi essa distância que deixou, por
//! rodadas, palavra-chave contando como jogável sem fazer nada.
//!
//! Sem `data/catalog.db` estes testes **falham**, e não passam em silêncio.

use std::sync::Arc;

use mtg_core::action::Action;
use mtg_core::card::{CardDatabase, CardDef};
use mtg_core::engine::PlayerConfig;
use mtg_core::engine::{cast, layers, stack, triggers, turn, Agent, FirstLegalAgent, Game,
                       GameConfig};
use mtg_core::event::{GameEvent, Step};
use mtg_core::ids::{CardDefId, ObjectId, PlayerId};
use mtg_core::ir::{Effect, PlayerRef, Value};
use mtg_core::mana::ManaCost;
use mtg_core::types::{CardType, Rarity, TypeLine};
use mtg_core::zone::ZoneId;

const P0: PlayerId = PlayerId::P0;
const P1: PlayerId = PlayerId::P1;

/// Ímpeto puro: o corpo da carta é a palavra-chave e nada mais, então o único
/// disparo possível na mesa é o dela.
const CARTA_COM_PROWESS: &str = "Bloodfire Expert";
/// Exaltar puro, pelo mesmo motivo.
const CARTA_COM_EXALTED: &str = "Akrasan Squire";
/// Aflição 1 pura.
const CARTA_COM_AFFLICT: &str = "Khenra Eternal";

/// Ids sintéticos fora da faixa do catálogo, para não colidir com carta nenhuma
/// quando o `CardDatabase` reindexa.
const ID_MAGICA_NAO_CRIATURA: u32 = 900_001;
const ID_MAGICA_CRIATURA: u32 = 900_002;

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

fn molde(id: u32, nome: &str, tipos: Vec<CardType>) -> CardDef {
    CardDef {
        id: CardDefId(id),
        name: nome.to_string(),
        mana_cost: ManaCost::FREE,
        type_line: TypeLine { supertypes: Vec::new(), types: tipos, subtypes: Vec::new() },
        color_override: None,
        power: None,
        toughness: None,
        loyalty: None,
        abilities: Vec::new(),
        spell_effect: Some(Effect::GainLife { amount: Value::Const(1), player: PlayerRef::You }),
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

/// Feitiço sem alvo e sem custo. Grátis de propósito: ímpeto olha o LANÇAMENTO,
/// e um custo só traria a chance de o lançamento falhar por mana.
fn magica_nao_criatura() -> CardDef {
    molde(ID_MAGICA_NAO_CRIATURA, "Feitiço de Teste", vec![CardType::Sorcery])
}

/// O contraexemplo de ímpeto: mágica de CRIATURA, que não dispara nada.
fn magica_criatura() -> CardDef {
    let mut def = molde(ID_MAGICA_CRIATURA, "Bicho de Teste", vec![CardType::Creature]);
    def.power = Some(1);
    def.toughness = Some(1);
    def.spell_effect = None;
    def
}

/// Mesa de duas pessoas com a carta do catálogo no campo de P0 e as duas
/// mágicas sintéticas na mão dele, na fase principal de P0.
///
/// Devolve `(game, permanente do catálogo, mágica não-criatura, mágica criatura)`.
fn mesa(nome_do_catalogo: &str) -> (Game, ObjectId, ObjectId, ObjectId) {
    let real = carta_do_catalogo(nome_do_catalogo);
    let mut db = CardDatabase::new(vec![real, magica_nao_criatura(), magica_criatura()]);
    db.reindex();
    // `reindex` RENUMERA por posição: o id impresso no `definition` do banco não
    // sobrevive. A âncora estável é a posição no vetor.
    let ids: Vec<CardDefId> = db.cards.iter().map(|c| c.id).collect();
    let (id_real, id_nao_criatura, id_criatura) = (ids[0], ids[1], ids[2]);

    // 60 cartas em ciclo de três: a mão inicial come sete, e o que `plantar`
    // procura tem de sobrar na biblioteca depois disso.
    let deck: Vec<CardDefId> = (0..60).map(|i| ids[i % 3]).collect();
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

    let permanente = plantar(&mut game, P0, id_real, ZoneId::BATTLEFIELD);
    let nao_criatura = plantar(&mut game, P0, id_nao_criatura, ZoneId::hand(P0));
    let criatura = plantar(&mut game, P0, id_criatura, ZoneId::hand(P0));
    (game, permanente, nao_criatura, criatura)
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

/// Qual `CardDef` está por trás do objeto. Existe para montar um segundo
/// permanente igual sem tomar emprestado `game` duas vezes na mesma chamada.
fn carta_de(game: &Game, obj: ObjectId) -> CardDefId {
    game.state.object(obj).map(|o| o.card).unwrap_or_else(|| panic!("{obj} não existe"))
}

fn lancar(game: &mut Game, quem: PlayerId, magica: ObjectId) {
    let acao = Action::CastSpell {
        object: magica,
        face: 0,
        targets: Vec::new(),
        x: 0,
        modes: Vec::new(),
        mana_plan: Vec::new(),
    };
    if let Err(e) = cast::execute(game, quem, acao) {
        panic!("lançar a mágica de teste falhou: {e}");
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

/// Força e resistência já com as camadas aplicadas (CR 613) — é aí que o
/// `ModifyPT` do gatilho aparece, e não no que está impresso na carta.
fn forca_e_resistencia(game: &Game, obj: ObjectId) -> (i32, i32) {
    let ch = layers::characteristics(game, obj)
        .unwrap_or_else(|| panic!("{obj} não tem características"));
    (ch.power, ch.toughness)
}

/// Dispara e resolve tudo o que a fila de eventos acumulou.
fn resolver_gatilhos(game: &mut Game) {
    triggers::collect(game);
    stack::put_triggers_on_stack(game);
    esvaziar_pilha(game);
}

// ---------------------------------------------------------------------------
// Ímpeto (CR 702.108)
// ---------------------------------------------------------------------------

/// CR 702.108a com a carta do banco: lançar mágica não-criatura dá +1/+1 até o
/// fim do turno. Antes de 24/08/2026 `Keyword::Prowess` era palavra que o
/// compilador emitia e nenhuma linha do motor lia.
#[test]
fn prowess_de_carta_real_cresce_com_magica_nao_criatura() {
    let (mut game, criatura, feitico, _) = mesa(CARTA_COM_PROWESS);
    let (p0, t0) = forca_e_resistencia(&game, criatura);

    lancar(&mut game, P0, feitico);
    resolver_gatilhos(&mut game);

    assert_eq!(
        forca_e_resistencia(&game, criatura),
        (p0 + 1, t0 + 1),
        "'{CARTA_COM_PROWESS}' tem ímpeto: a mágica não-criatura dá +1/+1"
    );
}

/// CR 702.108a — mágica de CRIATURA não dispara ímpeto. Sem este teste o
/// gatilho poderia estar casando com qualquer lançamento e o de cima passaria.
#[test]
fn prowess_de_carta_real_ignora_magica_de_criatura() {
    let (mut game, criatura, _, bicho) = mesa(CARTA_COM_PROWESS);
    let antes = forca_e_resistencia(&game, criatura);

    lancar(&mut game, P0, bicho);
    triggers::collect(&mut game);
    assert!(
        game.state.pending_triggers.is_empty(),
        "mágica de criatura não dispara ímpeto"
    );

    stack::put_triggers_on_stack(&mut game);
    esvaziar_pilha(&mut game);
    assert_eq!(
        forca_e_resistencia(&game, criatura),
        antes,
        "sem gatilho, a força não muda"
    );
}

/// CR 702.108a fala de mágica que **você** lança. A do oponente não conta.
#[test]
fn prowess_de_carta_real_ignora_magica_do_oponente() {
    let (mut game, criatura, feitico, _) = mesa(CARTA_COM_PROWESS);
    let antes = forca_e_resistencia(&game, criatura);

    // Passa a mágica para a mão de P1 e dá a prioridade a ele. É o caminho
    // curto para ter o MESMO feitiço lançado pelo outro lado da mesa, com o
    // controlador do objeto sendo a única diferença entre os dois testes.
    turn::move_object(&mut game, feitico, ZoneId::hand(P1));
    if let Some(o) = game.state.object_mut(feitico) {
        o.controller = P1;
        o.owner = P1;
    }
    game.state.active_player = P1;
    game.state.priority_player = P1;
    game.state.event_queue.clear();
    game.state.pending_triggers.clear();

    lancar(&mut game, P1, feitico);
    triggers::collect(&mut game);
    assert!(
        game.state.pending_triggers.is_empty(),
        "ímpeto só olha mágica do próprio controlador (CR 702.108a)"
    );
    resolver_gatilhos(&mut game);
    assert_eq!(forca_e_resistencia(&game, criatura), antes);
}

// ---------------------------------------------------------------------------
// Exaltar (CR 702.83)
// ---------------------------------------------------------------------------

/// CR 702.83a com a carta do banco: criatura que ataca SOZINHA ganha +1/+1.
///
/// O evento é emitido à mão, e não por um combate inteiro, porque
/// `GameEvent::AttackersDeclared` é exatamente o que `combat.rs:946` publica ao
/// fim da declaração — montar o combate completo aqui testaria o combate, não a
/// tradução da palavra-chave.
#[test]
fn exalted_de_carta_real_cresce_quando_ataca_sozinha() {
    let (mut game, escudeiro, _, _) = mesa(CARTA_COM_EXALTED);
    let (p0, t0) = forca_e_resistencia(&game, escudeiro);

    game.state.emit(GameEvent::AttackersDeclared { attackers: vec![escudeiro] });
    resolver_gatilhos(&mut game);

    assert_eq!(
        forca_e_resistencia(&game, escudeiro),
        (p0 + 1, t0 + 1),
        "'{CARTA_COM_EXALTED}' tem exaltar: atacando sozinha, +1/+1"
    );
}

/// CR 702.83a — "sozinha" é literal: com dois atacantes o gatilho não existe.
#[test]
fn exalted_de_carta_real_nao_dispara_com_dois_atacantes() {
    let (mut game, escudeiro, _, _) = mesa(CARTA_COM_EXALTED);
    let antes = forca_e_resistencia(&game, escudeiro);
    let mesma_carta = carta_de(&game, escudeiro);
    let acompanhante = plantar(&mut game, P0, mesma_carta, ZoneId::BATTLEFIELD);

    game.state.emit(GameEvent::AttackersDeclared {
        attackers: vec![escudeiro, acompanhante],
    });
    triggers::collect(&mut game);
    assert!(
        game.state.pending_triggers.is_empty(),
        "dois atacantes: exaltar não dispara"
    );
    resolver_gatilhos(&mut game);
    assert_eq!(forca_e_resistencia(&game, escudeiro), antes);
}

// ---------------------------------------------------------------------------
// Aflição (CR 702.130)
// ---------------------------------------------------------------------------

/// CR 702.130a com a carta do banco: ao ser bloqueada, o jogador defensor perde
/// N de vida. O defensor é lido como o controlador do bloqueador, que é o único
/// jeito de nomeá-lo sem `PlayerRef` novo.
#[test]
fn afflict_de_carta_real_drena_o_defensor_ao_ser_bloqueada() {
    let (mut game, atacante, _, _) = mesa(CARTA_COM_AFFLICT);
    // Bloqueador do outro lado da mesa: é o controlador DELE que aflição cobra.
    let mesma_carta = carta_de(&game, atacante);
    let bloqueador = plantar(&mut game, P1, mesma_carta, ZoneId::BATTLEFIELD);
    let vida_do_defensor = game.state.player(P1).life;
    let vida_do_atacante = game.state.player(P0).life;

    game.state.emit(GameEvent::Blocked { attacker: atacante, blockers: vec![bloqueador] });
    resolver_gatilhos(&mut game);

    assert_eq!(
        game.state.player(P1).life,
        vida_do_defensor - 1,
        "'{CARTA_COM_AFFLICT}' tem aflição 1: o defensor perde 1 de vida"
    );
    assert_eq!(
        game.state.player(P0).life,
        vida_do_atacante,
        "quem perde vida é o defensor, não o controlador da criatura com aflição"
    );
}
