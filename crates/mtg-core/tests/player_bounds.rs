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

//! Trava a regressão do HANDOFF: `PlayerId` fora de faixa não pode mais
//! derrubar o processo. `GameState::player`/`zone` continuam com pânico
//! documentado (nenhum chamador interno comprovado passa id inválido), mas
//! agora existe uma variante que devolve `Option` — é essa variante que este
//! arquivo prova.
mod common;

use common::*;

use mtg_core::ids::PlayerId;
use mtg_core::zone::ZoneId;

/// A partida sintética de dois jogadores só tem `PlayerId(0)` e `PlayerId(1)`.
/// Um id fora dessa faixa (aqui, 5) é exatamente o "PlayerId inválido" do
/// HANDOFF — antes só existia `player()`/`zone()`, que indexam direto e
/// entram em pânico. Devolver `None` é a correção.
#[test]
fn player_fora_da_faixa_devolve_none_em_vez_de_panico() {
    let mut game = game_with_defs(vec![creature_def("Bicho", 1, 1)], passing_agents());

    assert!(
        game.state.try_player(PlayerId(5)).is_none(),
        "id fora de faixa devia devolver None, não indexar"
    );
    assert!(
        game.state.try_player_mut(PlayerId(5)).is_none(),
        "variante mutável tem que ter a mesma garantia"
    );
}

/// Mesma garantia para zona por jogador: `ZoneId::hand`/`library`/`graveyard`/
/// `command` de um `PlayerId` inválido não é uma chave que exista no mapa de
/// zonas — antes disso panicava via `Index`/`expect`, agora devolve `None`.
#[test]
fn zona_de_player_fora_da_faixa_devolve_none_em_vez_de_panico() {
    let mut game = game_with_defs(vec![creature_def("Bicho", 1, 1)], passing_agents());
    let fora = PlayerId(5);

    assert!(game.state.try_zone(ZoneId::hand(fora)).is_none());
    assert!(game.state.try_zone(ZoneId::library(fora)).is_none());
    assert!(game.state.try_zone(ZoneId::graveyard(fora)).is_none());
    assert!(game.state.try_zone(ZoneId::command(fora)).is_none());
    assert!(game.state.try_zone_mut(ZoneId::hand(fora)).is_none());
}

/// A borda que o caminho feliz nunca vê: `try_player`/`try_zone` continuam
/// funcionando normalmente para um id válido — a correção não pode ter
/// trocado "pânico" por "sempre None".
#[test]
fn player_e_zona_validos_continuam_acessiveis_pela_variante_segura() {
    let game = game_with_defs(vec![creature_def("Bicho", 1, 1)], passing_agents());

    assert!(game.state.try_player(PlayerId::P0).is_some());
    assert!(game.state.try_player(PlayerId::P1).is_some());
    assert!(game.state.try_zone(ZoneId::hand(PlayerId::P0)).is_some());
    assert!(game.state.try_zone(ZoneId::BATTLEFIELD).is_some());

    // E a API que panica continua correta para id válido — não virou sempre
    // pânico nem foi removida por engano.
    assert_eq!(game.state.player(PlayerId::P0).id, PlayerId::P0);
}

/// A checagem é por `players.len()`, não um número mágico: nesta mesa
/// sintética de dois jogadores, o id 2 — que seria o terceiro assento — já
/// está fora da faixa, mesmo sendo um valor "pequeno" que passaria
/// despercebido se a correção tivesse fixado o teto em algo como "menor
/// que 4".
#[test]
fn a_faixa_valida_segue_o_numero_real_de_assentos() {
    let game = game_with_defs(vec![creature_def("Bicho", 1, 1)], passing_agents());
    assert_eq!(game.state.players.len(), 2);
    assert!(game.state.try_player(PlayerId(2)).is_none());
}
