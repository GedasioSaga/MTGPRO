#![allow(clippy::unwrap_used, clippy::expect_used)]

//! `Agent::abandoned` — a partida que ninguém mais assiste para na próxima
//! decisão, em vez de rodar até o teto de turnos numa thread que só gasta CPU.
//! É o caso do servidor quando o cliente WebSocket fecha a aba no meio.
mod common;

use common::{creature_def, default_action, game_with_defs};

use mtg_core::action::{Action, Request};
use mtg_core::engine::{Agent, Game};
use mtg_core::state::GameOutcome;

/// Bot que passa sempre e diz se a partida foi abandonada.
struct Assento {
    abandonado: bool,
}

impl Agent for Assento {
    fn name(&self) -> &str {
        "assento"
    }
    fn decide(&mut self, _game: &Game, _request: &Request, legal: &[Action]) -> Action {
        default_action(legal)
    }
    fn abandoned(&self) -> bool {
        self.abandonado
    }
}

fn mesa(abandonado: bool) -> Game {
    let agents: Vec<Box<dyn Agent>> = vec![
        Box::new(Assento { abandonado }),
        Box::new(Assento { abandonado }),
    ];
    game_with_defs(vec![creature_def("Bicho", 1, 1)], agents)
}

#[test]
fn partida_abandonada_empata_na_primeira_decisao() {
    let mut game = mesa(true);
    let outcome = game.run();
    assert_eq!(outcome, GameOutcome::Draw, "abandonada não tem vencedor");
    assert!(
        game.decisions_made <= 1,
        "parou na primeira decisão, não rodou a partida: {} decisões",
        game.decisions_made
    );
    assert_eq!(game.state.turn, 1, "nenhum turno a mais depois do abandono");
}

#[test]
fn partida_com_alguem_assistindo_segue_normal() {
    let mut game = mesa(false);
    game.run();
    assert!(game.decisions_made > 1, "sem abandono a partida joga de verdade");
}
