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

//! Riot (CR 702.153), provado contra carta real do catálogo.
//!
//! Mesma razão de ser de `interactions_ward.rs` e
//! `interactions_palavras_disparadas.rs`: o teste de unidade em
//! `engine/replacement.rs` monta a criatura à mão e prova que o motor executa
//! a regra, mas não prova que o IR que o compilador de oráculo escreveu em
//! `data/catalog.db` chega ao mesmo lugar. Antes de 24/08/2026
//! `Ability::Keyword(Keyword::Riot)` era palavra que o compilador emitia e
//! nenhuma linha do motor lia: a criatura entrava sem marcador e sem ímpeto.
//!
//! Sem `data/catalog.db` estes testes **falham**, e não passam em silêncio.

use std::sync::Arc;

use mtg_core::action::{Action, Request};
use mtg_core::card::CardDef;
use mtg_core::engine::{layers, turn, Agent, FirstLegalAgent, Game, GameConfig, PlayerConfig};
use mtg_core::ids::{CardDefId, ObjectId, PlayerId};
use mtg_core::ir::Keyword;
use mtg_core::types::CounterKind;
use mtg_core::zone::ZoneId;

const P0: PlayerId = PlayerId::P0;
const P1: PlayerId = PlayerId::P1;

/// Riot puro: 2/2 sem nenhuma outra habilidade, então qualquer marcador ou
/// ímpeto observado só pode ter vindo da palavra-chave.
const CARTA_COM_RIOT: &str = "Zhur-Taa Goblin";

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

/// Agente que, diante de `Request::ChooseModes`, escolhe a opção de índice
/// `self.0` — e se comporta como `FirstLegalAgent` para qualquer outro pedido.
/// É o que permite exercitar os DOIS ramos de Riot na mesma carta: o motor não
/// tem como saber qual o jogador quer sem perguntar, e o teste precisa
/// controlar a resposta para provar cada ramo isoladamente.
struct EscolheModo(u8);

impl Agent for EscolheModo {
    fn name(&self) -> &str {
        "escolhe-modo"
    }
    fn decide(&mut self, _game: &Game, request: &Request, legal: &[Action]) -> Action {
        if matches!(request, Request::ChooseModes { .. }) {
            if let Some(a) = legal.iter().find(|a| {
                matches!(a, Action::ChooseModes { modes } if modes.first().copied() == Some(self.0))
            }) {
                return a.clone();
            }
        }
        legal.first().cloned().unwrap_or(Action::PassPriority)
    }
}

/// Mesa de duas pessoas com a carta do catálogo pronta para entrar
/// diretamente no campo de P0 (ainda na biblioteca), sob o agente que decide
/// `escolha` (0 = marcador, 1 = ímpeto).
fn mesa(nome_do_catalogo: &str, escolha: u8) -> (Game, CardDefId) {
    let real = carta_do_catalogo(nome_do_catalogo);
    let mut db = mtg_core::card::CardDatabase::new(vec![real]);
    db.reindex();
    let id_real = db.cards[0].id;

    let deck: Vec<CardDefId> = (0..40).map(|_| id_real).collect();
    let players = vec![
        PlayerConfig { name: "A".into(), deck: deck.clone(), commander: None },
        PlayerConfig { name: "B".into(), deck, commander: None },
    ];
    let agents: Vec<Box<dyn Agent>> =
        vec![Box::new(EscolheModo(escolha)), Box::new(FirstLegalAgent)];
    let config = GameConfig { allow_mulligan: false, ..Default::default() };
    let game = match Game::new(Arc::new(db), players, agents, config, 42) {
        Ok(g) => g,
        Err(e) => panic!("montagem da partida falhou: {e}"),
    };
    (game, id_real)
}

/// Tira da biblioteca de `dono` uma cópia da carta e a põe no campo direto —
/// Riot dispara em QUALQUER entrada (CR 614.12), não só ao ser lançada, e ir
/// direto evita ter de montar mana e pilha só para isto.
fn entrar_no_campo(game: &mut Game, dono: PlayerId, card: CardDefId) -> ObjectId {
    let id = turn::zone_objects(game, ZoneId::library(dono))
        .into_iter()
        .find(|o| game.state.object(*o).is_some_and(|s| s.card == card))
        .unwrap_or_else(|| panic!("nenhuma cópia de {card:?} na biblioteca de {dono:?}"));
    game.state.event_queue.clear();
    game.state.pending_triggers.clear();
    turn::move_object(game, id, ZoneId::BATTLEFIELD);
    id
}

fn marcadores_mais_um(game: &Game, obj: ObjectId) -> i32 {
    game.state
        .object(obj)
        .map(|o| o.counter(&CounterKind::PlusOnePlusOne))
        .unwrap_or_else(|| panic!("{obj} não existe"))
}

fn tem_impeto(game: &Game, obj: ObjectId) -> bool {
    layers::characteristics(game, obj)
        .unwrap_or_else(|| panic!("{obj} não tem características"))
        .has_keyword(&Keyword::Haste)
}

/// CR 702.153a com a carta do banco, ramo do marcador: a criatura entra com
/// um +1/+1 e sem ímpeto (ela é 2/2 sumoning sick de resto).
#[test]
fn riot_de_carta_real_escolhendo_marcador_entra_com_um_mais_um_e_sem_impeto() {
    let (mut game, id_real) = mesa(CARTA_COM_RIOT, 0);
    let goblin = entrar_no_campo(&mut game, P0, id_real);

    assert_eq!(
        marcadores_mais_um(&game, goblin),
        1,
        "'{CARTA_COM_RIOT}' tem Riot: escolhendo marcador, entra com um +1/+1"
    );
    assert!(
        !tem_impeto(&game, goblin),
        "escolhendo marcador, a criatura NÃO ganha ímpeto"
    );
    assert!(
        game.state
            .object(goblin)
            .is_some_and(|o| o.summoning_sick),
        "sem ímpeto, a criatura continua com doença de invocação"
    );
}

/// CR 702.153a com a carta do banco, ramo do ímpeto: a criatura entra sem
/// marcador e pode atacar/ativar habilidade de {T} apesar da doença de
/// invocação — é o que `Keyword::Haste` sobrescreve em `layers`.
#[test]
fn riot_de_carta_real_escolhendo_impeto_entra_sem_marcador_e_com_impeto() {
    let (mut game, id_real) = mesa(CARTA_COM_RIOT, 1);
    let goblin = entrar_no_campo(&mut game, P0, id_real);

    assert_eq!(
        marcadores_mais_um(&game, goblin),
        0,
        "escolhendo ímpeto, a criatura NÃO entra com marcador"
    );
    assert!(
        tem_impeto(&game, goblin),
        "'{CARTA_COM_RIOT}' tem Riot: escolhendo ímpeto, a criatura ganha a palavra-chave"
    );
}

/// O ímpeto concedido por Riot não é "até o fim do turno": dura enquanto o
/// permanente for ESTE permanente (`Duration::WhileSourcePresent`), então
/// continua valendo no turno seguinte — diferente de um pump temporário.
#[test]
fn impeto_de_riot_continua_valendo_no_turno_seguinte() {
    let (mut game, id_real) = mesa(CARTA_COM_RIOT, 1);
    let goblin = entrar_no_campo(&mut game, P0, id_real);
    assert!(tem_impeto(&game, goblin));

    game.state.emit(mtg_core::event::GameEvent::TurnBegan { player: P1, turn: 2 });
    mtg_core::engine::triggers::collect(&mut game);
    game.state.emit(mtg_core::event::GameEvent::TurnBegan { player: P0, turn: 3 });
    mtg_core::engine::triggers::collect(&mut game);

    assert!(
        tem_impeto(&game, goblin),
        "CR 611.2b — o efeito acompanhante de Riot dura enquanto a fonte estiver em jogo, \
         não só até o fim do turno em que entrou"
    );
}

/// Não-regressão: uma cópia SEGUINTE da mesma carta, entrando depois, dispara
/// a escolha de novo e de forma independente — Riot não é "uma vez por
/// partida" nem grava estado global nenhum.
#[test]
fn riot_dispara_de_novo_para_cada_copia_que_entra() {
    let (mut game, id_real) = mesa(CARTA_COM_RIOT, 0);
    let primeiro = entrar_no_campo(&mut game, P0, id_real);
    let segundo = entrar_no_campo(&mut game, P0, id_real);

    assert_eq!(marcadores_mais_um(&game, primeiro), 1);
    assert_eq!(
        marcadores_mais_um(&game, segundo),
        1,
        "a segunda cópia recebe a MESMA escolha, de forma independente"
    );
}
