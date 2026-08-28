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

//! Trava a regressão do commit 128acaa: `note_produced` grava o número
//! **realizado** por um passo para o passo seguinte ler como
//! [`Value::ChosenNumber`] ("aquela quantidade") — mas `GainLife`, `LoseLife`
//! e `DealDamageToPlayer` gravavam o valor **por jogador**, não o total.
//!
//! Duelo nunca pega isso: com um oponente só, "por jogador" e "total"
//! coincidem. É preciso mesa de três ou mais para o bug aparecer — Kokusho,
//! the Evening Star ("each opponent loses 5 life. You gain life equal to the
//! life lost this way") numa mesa de quatro devia devolver 15 (3 oponentes ×
//! 5) e, com o bug, devolvia 5.
mod common;

use std::sync::Arc;

use common::*;

use mtg_core::card::CardDatabase;
use mtg_core::engine::resolve;
use mtg_core::engine::{Agent, Game, GameConfig, GameFormat, PlayerConfig};
use mtg_core::ids::{CardDefId, PlayerId};
use mtg_core::ir::{Effect, PlayerRef, Value};

/// Assentos da mesa: um lançador e três oponentes, o mesmo formato do relato
/// do bug (Kokusho numa mesa de quatro).
const SEATS: usize = 4;

/// Mesa sintética de `SEATS` jogadores, sem catálogo real nem comandante — o
/// que este arquivo testa é o motor de vida em mesa de mais de dois, não
/// nenhuma carta específica. `game_with_defs` (em `common`) só monta duas
/// cadeiras, por isso a montagem manual aqui em vez de reaproveitá-la.
fn table() -> Game {
    let mut defs = vec![creature_def("Bicho", 1, 1)];
    for (i, def) in defs.iter_mut().enumerate() {
        def.id = CardDefId(i as u32);
    }
    let mut db = CardDatabase::new(defs);
    db.reindex();
    let deck: Vec<CardDefId> = std::iter::repeat_n(CardDefId(0), DECK_COPIES).collect();

    let mut players = Vec::with_capacity(SEATS);
    let mut agents: Vec<Box<dyn Agent>> = Vec::with_capacity(SEATS);
    for seat in 0..SEATS {
        players.push(PlayerConfig {
            name: format!("P{seat}"),
            deck: deck.clone(),
            commander: None,
        });
        agents.push(FixedAgent::passing(&format!("P{seat}")).boxed());
    }

    let config = GameConfig {
        starting_hand_size: 0,
        allow_mulligan: false,
        max_turns: 20,
        max_decisions: 100_000,
        ..GameConfig::for_format(GameFormat::Constructed)
    };
    match Game::new(Arc::new(db), players, agents, config, TEST_SEED) {
        Ok(g) => g,
        Err(err) => panic!("montagem da mesa de {SEATS} jogadores falhou: {err}"),
    }
}

/// CR 608.2 / `Value::ChosenNumber` — "cada oponente perde N, você ganha
/// aquele tanto" numa mesa de mais de dois tem de somar os N de TODOS os
/// oponentes, não repassar o N de um só.
///
/// Reverter o commit 128acaa faz este teste falhar: `note_produced` volta a
/// gravar o valor por jogador (5) em vez do total (15), e a asserção de
/// `caster_life` abaixo espera 55, não 45. Confirmado manualmente: com a
/// correção revertida localmente, `cargo test -p mtg-core --lib
/// multiplayer_life_total -j 2` falha exatamente nessa asserção; desfeita a
/// reversão, volta a passar.
#[test]
fn cada_oponente_perde_vida_e_o_lancador_ganha_o_total_da_mesa() {
    let mut game = table();

    let caster = PlayerId(0);
    let opponents = [PlayerId(1), PlayerId(2), PlayerId(3)];
    assert_eq!(
        game.state.opponents(caster).len(),
        opponents.len(),
        "montagem: a mesa tem de ter exatamente três oponentes para {caster:?}"
    );

    set_life(&mut game, caster, 40);
    for &p in &opponents {
        set_life(&mut game, p, 40);
    }

    // A fonte do efeito: qualquer permanente do lançador serve, o efeito não
    // olha para as características dele.
    let source = put_on_battlefield(&mut game, "Bicho", caster);
    let mut ctx = eval_ctx(source, caster, Vec::new());

    // "each opponent loses 5 life. You gain life equal to the life lost this
    // way" — exatamente a forma de Kokusho, the Evening Star.
    let effect = Effect::Sequence(vec![
        Effect::LoseLife {
            amount: Value::Const(5),
            player: PlayerRef::Opponents,
        },
        Effect::GainLife {
            amount: Value::ChosenNumber,
            player: PlayerRef::You,
        },
    ]);
    resolve::resolve_effect(&mut game, &effect, &mut ctx);

    for &p in &opponents {
        assert_eq!(
            life(&game, p),
            35,
            "{p:?} tinha que perder exatamente 5, não o total repassado por engano"
        );
    }

    let per_player = 5;
    let total_lost = per_player * opponents.len() as i32;
    assert_eq!(
        life(&game, caster),
        40 + total_lost,
        "o lançador tem de ganhar o TOTAL perdido pela mesa (3 oponentes × 5 = 15), \
         não os 5 de um oponente só — essa é a regressão do commit 128acaa"
    );
}
