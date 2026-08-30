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

//! Infecção (CR 702.90) e Tóxico (CR 702.164), rodada 17.
//!
//! As duas compartilham o marcador de veneno e por isso vieram na mesma
//! costura — mas são mecanismos DIFERENTES, e é isso que estes testes provam
//! na prática, não só no IR:
//!
//!   - **Infecção troca.** `engine::damage` redireciona o dano inteiro: a
//!     jogador vira veneno em vez de perda de vida, a criatura vira -1/-1 em
//!     vez de dano marcado (CR 702.90b/c). Não é gatilho — é desvio no funil
//!     único de dano.
//!   - **Tóxico soma.** É uma habilidade DISPARADA (`engine::derived::toxic`,
//!     traduzida a partir de `Keyword::Toxic`) que dispara sobre
//!     "dano de combate a jogador" e ACRESCENTA veneno por cima do dano
//!     normal, que continua reduzindo vida como sempre.
//!
//! A rodada 13 recusou Infecção de propósito porque aceitar a palavra sem a
//! redireção produzia criatura que bate e não envenena — jogável mentindo.
//! Sem o teste de combate abaixo (não só o de `compile_card`), não dá para
//! saber se esta rodada construiu o mecanismo ou só a decoração: a
//! palavra-chave existiria no IR e o motor continuaria ignorando-a.

mod common;

use common::*;

use mtg_core::engine::{combat, sba, Game};
use mtg_core::event::{Defender, Step};
use mtg_core::ids::PlayerId;
use mtg_core::ir::Keyword;
use mtg_core::types::CounterKind;

const P0: PlayerId = PlayerId::P0;
const P1: PlayerId = PlayerId::P1;

/// `PlayerState::poison` é campo público sem getter em `common/mod.rs` —
/// lido direto, como `life()` de lá lê `.life`.
fn poison(game: &Game, player: PlayerId) -> i32 {
    game.state.player(player).poison
}

/// Mesa sintética com as três criaturas que os testes abaixo precisam:
/// atacante com Infecção, atacante com Tóxico 2, e uma baunilha grande o
/// bastante para SOBREVIVER a 2 marcadores -1/-1 (a criatura de teste, não a
/// atacante) — sobreviver é o que deixa examinar o marcador em vez de
/// discutir o momento exato em que a SBA de resistência zero a levou embora.
fn mesa() -> Game {
    let mut game = game_with_defs(
        vec![
            creature_def_costed("Infectante", "{1}{G}", 2, 2, &[Keyword::Infect]),
            creature_def_costed("Toxicante", "{1}{B}", 2, 2, &[Keyword::Toxic(2)]),
            creature_def_costed("Baunilha Robusta", "{1}{G}", 2, 4, &[]),
        ],
        passing_agents(),
    );
    goto_step(&mut game, Step::DeclareAttackers);
    game
}

/// CR 702.90c — o teste OBRIGATÓRIO desta costura: criatura com Infecção
/// ataca o jogador desprotegido e ele ganha VENENO, e NÃO perde vida nenhuma.
#[test]
fn infect_ataca_jogador_ganha_veneno_e_nao_perde_vida() {
    let mut game = mesa();
    let atacante = put_ready(&mut game, "Infectante", P0);

    assert_eq!(life(&game, P1), 20, "pré-condição: ninguém perdeu vida ainda");
    assert_eq!(poison(&game, P1), 0, "pré-condição: ninguém tem veneno ainda");

    combat::declare_attackers(&mut game, &[(atacante, Defender::Player(P1))]);
    combat::combat_damage_step(&mut game, false);

    assert_eq!(
        poison(&game, P1),
        2,
        "CR 702.90c — 2 de dano de fonte com Infecção vira 2 marcadores de veneno"
    );
    assert_eq!(
        life(&game, P1),
        20,
        "CR 702.90c — dano de Infecção NUNCA reduz vida, nem parcialmente"
    );
}

/// CR 702.90b — a outra metade da redireção, contra CRIATURA: o dano vira
/// marcador -1/-1, e nunca chega a marcar dano de verdade no objeto. A
/// bloqueadora é 2/4 de propósito — sobrevive aos 2 pontos (toughness efetivo
/// 4-2=2) e permanece consultável depois do passo de dano.
#[test]
fn infect_ataca_criatura_vira_marcador_menos1_menos1_nao_dano_marcado() {
    let mut game = mesa();
    let atacante = put_ready(&mut game, "Infectante", P0);
    let bloqueadora = put_ready(&mut game, "Baunilha Robusta", P1);

    combat::declare_attackers(&mut game, &[(atacante, Defender::Player(P1))]);
    combat::declare_blockers(&mut game, &[(bloqueadora, atacante)]);
    combat::combat_damage_step(&mut game, false);

    assert_eq!(
        damage_on(&game, bloqueadora),
        0,
        "CR 702.90b — dano de Infecção não marca dano no objeto, vira contador"
    );
    let counters = game
        .state
        .object(bloqueadora)
        .map(|o| o.counter(&CounterKind::MinusOneMinusOne))
        .unwrap_or(-1);
    assert_eq!(
        counters, 2,
        "CR 702.90b — 2 de poder da atacante viram 2 marcadores -1/-1 na bloqueadora"
    );
    assert_eq!(
        pt(&game, bloqueadora),
        (0, 2),
        "2/4 menos dois -1/-1 é 0/2 — a redireção afeta P/T de verdade, pela camada 7c"
    );

    sba::check_until_stable(&mut game);
    assert!(
        on_battlefield(&game, bloqueadora),
        "resistência 2 > 0: a bloqueadora não deveria ter morrido"
    );
}

/// CR 702.164a — Tóxico é gatilho comum: o dano de combate continua reduzindo
/// vida NORMALMENTE, e o jogador recebe veneno ALÉM disso. Contraprova direta
/// de que Tóxico não é a mesma máquina de Infecção — se fosse TROCA em vez de
/// SOMA, a vida ficaria em 20, não em 18.
#[test]
fn toxic_ataca_jogador_perde_vida_normal_e_ganha_veneno_a_mais() {
    let mut game = mesa();
    let atacante = put_ready(&mut game, "Toxicante", P0);

    combat::declare_attackers(&mut game, &[(atacante, Defender::Player(P1))]);
    combat::combat_damage_step(&mut game, false);
    // O gatilho de Tóxico ainda não resolveu — só entrou na fila de eventos;
    // `resolve_stack` coleta, empilha e esvazia, como o laço de prioridade faria.
    resolve_stack(&mut game);

    assert_eq!(
        life(&game, P1),
        18,
        "CR 702.164a — Tóxico não redireciona nada: 2 de dano de combate reduz vida normalmente"
    );
    assert_eq!(
        poison(&game, P1),
        2,
        "CR 702.164a — Tóxico 2 soma 2 marcadores de veneno, por cima da vida já perdida"
    );
}
