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

//! Cascade (CR 702.85), provado contra carta real do catálogo.
//!
//! Mesma razão de ser de `interactions_ward.rs`: o teste de unidade poderia
//! montar tudo à mão, mas não prova que o IR que o compilador de oráculo
//! escreveu em `data/catalog.db` chega ao mesmo lugar —
//! `Ability::Keyword(Keyword::Cascade)` era palavra que o compilador emitia e
//! nenhuma linha do motor lia antes de 24/08/2026.
//!
//! A ordem do topo da biblioteca é forçada por escrita direta em
//! `game.state.zones` (ver [`forcar_topo`]) em vez de confiar no
//! embaralhamento: Cascade é sensível a QUAL carta está no topo, e um teste
//! que dependesse da semente do `rng` estaria provando a sorte, não a regra.
//!
//! Sem `data/catalog.db` estes testes **falham**, e não passam em silêncio.

use std::sync::Arc;

use mtg_core::action::Action;
use mtg_core::card::{CardDatabase, CardDef};
use mtg_core::engine::{cast, stack, turn, Agent, FirstLegalAgent, Game, GameConfig, PlayerConfig};
use mtg_core::event::Step;
use mtg_core::ids::{CardDefId, ObjectId, PlayerId};
use mtg_core::mana::{ManaCost, ManaSymbol};
use mtg_core::types::{CardType, Rarity, TypeLine};
use mtg_core::zone::{ZoneId, ZoneKind};

const P0: PlayerId = PlayerId::P0;

/// {2}{R}{G}, valor de mana 4, Ímpeto + Cascade — a criatura resolvida É a
/// prova de que a mágica original também chegou ao campo depois da cascata.
const CARTA_COM_CASCADE: &str = "Bloodbraid Elf";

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

fn terreno(id: u32, nome: &str) -> CardDef {
    CardDef {
        id: CardDefId(id),
        name: nome.to_string(),
        mana_cost: ManaCost::FREE,
        type_line: TypeLine { supertypes: Vec::new(), types: vec![CardType::Land], subtypes: Vec::new() },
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
        set_code: "TST".to_string(),
        collector_number: String::new(),
        artist: None,
        art_key: None,
    }
}

/// Criatura barata (valor de mana 1) sem habilidade nenhuma — o alvo que
/// Cascade deve achar e lançar de graça. Ser PERMANENTE é o que permite provar
/// "foi lançada" olhando o campo de batalha depois, e não só o log.
fn alvo_barato(id: u32, nome: &str) -> CardDef {
    CardDef {
        id: CardDefId(id),
        name: nome.to_string(),
        mana_cost: ManaCost { symbols: vec![ManaSymbol::Generic(1)] },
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

/// Reescreve a biblioteca de `player` para que `topo` seja exatamente o
/// prefixo, na ordem dada, e o resto continue como estava (em qualquer
/// ordem). Contorna o embaralhamento de `Game::new` sem depender de nenhuma
/// função privada de `turn`/`replacement` — só escreve o mesmo campo público
/// que `Zone::push_top`/`push_bottom` mantêm.
fn forcar_topo(game: &mut Game, player: PlayerId, topo: &[ObjectId]) {
    let resto: Vec<ObjectId> = turn::zone_objects(game, ZoneId::library(player))
        .into_iter()
        .filter(|o| !topo.contains(o))
        .collect();
    let mut nova = topo.to_vec();
    nova.extend(resto);
    match game.state.zones.get_mut(&(ZoneKind::Library, player.0)) {
        Some(zone) => zone.objects = nova,
        None => panic!("biblioteca de {player:?} não existe"),
    }
}

fn objetos_na_biblioteca(game: &Game, player: PlayerId, card: CardDefId) -> Vec<ObjectId> {
    turn::zone_objects(game, ZoneId::library(player))
        .into_iter()
        .filter(|o| game.state.object(*o).is_some_and(|s| s.card == card))
        .collect()
}

/// Leva uma cópia de `card` para a mão de `player`, de onde quer que ela
/// esteja (mão inicial pode ou não tê-la sorteado — o baralho de teste é
/// pequeno demais para garantir uma coisa ou outra). Pânico se não achar em
/// zona nenhuma: aí o baralho de teste está montado errado.
fn levar_para_a_mao(game: &mut Game, player: PlayerId, card: CardDefId) -> ObjectId {
    let ja_na_mao = turn::zone_objects(game, ZoneId::hand(player))
        .into_iter()
        .find(|o| game.state.object(*o).is_some_and(|s| s.card == card));
    if let Some(id) = ja_na_mao {
        return id;
    }
    let id = objetos_na_biblioteca(game, player, card)
        .into_iter()
        .next()
        .unwrap_or_else(|| panic!("nenhuma cópia de {card:?} na mão nem na biblioteca de {player:?}"));
    turn::move_object(game, id, ZoneId::hand(player));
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

fn criaturas_no_campo(game: &Game, card: CardDefId) -> usize {
    turn::zone_objects(game, ZoneId::BATTLEFIELD)
        .into_iter()
        .filter(|o| game.state.object(*o).is_some_and(|s| s.card == card))
        .count()
}

/// **O teste desta etapa.** CR 702.85a com a carta do banco: dois terrenos no
/// topo (pulados, não qualificam) e uma criatura barata logo depois — Cascade
/// exila os dois terrenos, acha a criatura (valor de mana 1 < 4), e a lança
/// sem pagar. A criatura original (Bloodbraid Elf) também resolve depois —
/// prova de que a pilha continuou intacta por baixo do gatilho.
#[test]
fn cascade_de_carta_real_lanca_de_graca_a_carta_mais_barata_pulando_terrenos() {
    let real = carta_do_catalogo(CARTA_COM_CASCADE);
    let mut db = CardDatabase::new(vec![
        real,
        terreno(900_201, "Terreno de Teste"),
        alvo_barato(900_202, "Alvo Barato"),
    ]);
    db.reindex();
    let ids: Vec<CardDefId> = db.cards.iter().map(|c| c.id).collect();
    let (id_cascade, id_terreno, id_alvo) = (ids[0], ids[1], ids[2]);

    let deck: Vec<CardDefId> = (0..40)
        .map(|i| match i % 3 {
            0 => id_cascade,
            1 => id_terreno,
            _ => id_alvo,
        })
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

    game.state.active_player = P0;
    game.state.priority_player = P0;
    game.state.step = Step::PrecombatMain;
    game.state.consecutive_passes = 0;
    let pool = &mut game.state.player_mut(P0).mana_pool;
    pool.colored = [10; 5];
    pool.colorless = 10;

    // A carta com Cascade vai para a mão (senão ela mesma seria candidata a
    // "topo" da própria busca).
    let cascade = levar_para_a_mao(&mut game, P0, id_cascade);

    let terrenos: Vec<ObjectId> =
        objetos_na_biblioteca(&game, P0, id_terreno).into_iter().take(2).collect();
    let alvo: ObjectId = objetos_na_biblioteca(&game, P0, id_alvo)[0];
    assert_eq!(terrenos.len(), 2, "precisa de dois terrenos na biblioteca para o teste");
    let mut topo = terrenos.clone();
    topo.push(alvo);
    forcar_topo(&mut game, P0, &topo);
    game.state.event_queue.clear();
    game.state.pending_triggers.clear();

    lancar(&mut game, cascade);
    esvaziar_pilha(&mut game);

    assert_eq!(
        criaturas_no_campo(&game, id_alvo),
        1,
        "CR 702.85a — Cascade achou '{}' (valor de mana 1 < 4) e a lançou sem pagar",
        "Alvo Barato"
    );
    assert!(
        game.state.object(alvo).is_some_and(|o| o.zone.kind == ZoneKind::Battlefield),
        "o objeto exilado é EXATAMENTE o que está no campo agora"
    );
    assert_eq!(
        criaturas_no_campo(&game, id_cascade),
        1,
        "'{CARTA_COM_CASCADE}' também resolveu: a pilha continuou intacta por baixo do gatilho"
    );
    for terreno_obj in &terrenos {
        assert!(
            turn::zone_objects(&game, ZoneId::library(P0)).contains(terreno_obj),
            "os dois terrenos pulados voltaram para a biblioteca (CR 702.85a — fundo, ordem aleatória)"
        );
        assert!(
            !turn::zone_objects(&game, ZoneId::EXILE).contains(terreno_obj),
            "nenhum terreno pulado fica preso no exílio"
        );
    }
}

/// CR 702.85a — sem carta qualificada (biblioteca só de terrenos), Cascade
/// não lança nada, e TODA a biblioteca exilada volta — o efeito líquido é
/// "biblioteca embaralhada de novo", não "biblioteca perdida".
#[test]
fn cascade_de_carta_real_sem_carta_qualificada_nao_lanca_nada_e_devolve_tudo() {
    let real = carta_do_catalogo(CARTA_COM_CASCADE);
    let mut db = CardDatabase::new(vec![real, terreno(900_211, "Terreno de Teste")]);
    db.reindex();
    let ids: Vec<CardDefId> = db.cards.iter().map(|c| c.id).collect();
    let (id_cascade, id_terreno) = (ids[0], ids[1]);

    // Biblioteca pequena e só de terrenos: nenhuma carta qualifica, e o laço
    // de busca esvazia a biblioteca inteira.
    let deck: Vec<CardDefId> = std::iter::once(id_cascade).chain((0..12).map(|_| id_terreno)).collect();
    let players = vec![
        PlayerConfig { name: "A".into(), deck: deck.clone(), commander: None },
        PlayerConfig { name: "B".into(), deck: (0..13).map(|_| id_terreno).collect(), commander: None },
    ];
    let agents: Vec<Box<dyn Agent>> = vec![Box::new(FirstLegalAgent), Box::new(FirstLegalAgent)];
    let config = GameConfig { allow_mulligan: false, ..Default::default() };
    let mut game = match Game::new(Arc::new(db), players, agents, config, 7) {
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

    let cascade = levar_para_a_mao(&mut game, P0, id_cascade);
    let biblioteca_antes = turn::zone_objects(&game, ZoneId::library(P0)).len();
    game.state.event_queue.clear();
    game.state.pending_triggers.clear();

    lancar(&mut game, cascade);
    esvaziar_pilha(&mut game);

    assert_eq!(
        turn::zone_objects(&game, ZoneId::EXILE).len(),
        0,
        "nada fica preso no exílio quando não há carta qualificada"
    );
    assert_eq!(
        turn::zone_objects(&game, ZoneId::library(P0)).len(),
        biblioteca_antes,
        "a biblioteca inteira volta: Cascade não perdeu cartas nem gastou nenhuma"
    );
    assert_eq!(
        criaturas_no_campo(&game, id_cascade),
        1,
        "'{CARTA_COM_CASCADE}' resolveu normalmente mesmo sem cascata bem-sucedida"
    );
}
