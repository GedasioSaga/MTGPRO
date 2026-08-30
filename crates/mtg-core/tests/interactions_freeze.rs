// `unwrap`/`expect` em teste e idiomatico: o teste PRECISA explodir quando a
// premissa falha, e a mensagem de panico E o relatorio. O gate de clippy do
// projeto liga `unwrap_used`/`expect_used`, que sao lints da categoria
// `restriction`, pensados para producao. Sem esta isencao o gate nunca fecha.
//
// Precisa estar AQUI e nao no lib.rs: teste de integracao em tests/ e crate
// separado, compilado sem cfg(test) ativo no crate da lib.
#![allow(clippy::unwrap_used, clippy::expect_used)]

//! CR 302.6 / CR 502.1 — congelamento: "doesn't untap during its controller's
//! next untap step" (Kashi-Tribe Warriors, Wall of Frost, Vertigo Spawn,
//! Labyrinth Minotaur, Mercurial Kite, e a família inteira de `Effect::Freeze`).
//!
//! **Por que este arquivo existe.** O revisor da rodada 14 procurou
//! `Freeze|frozen` em `crates/mtg-core/tests/` e não achou UM teste de partida
//! — `Effect::Freeze` (`engine/resolve.rs:306`), `ObjectState::frozen`
//! (`state.rs:106`) e o consumo em `engine/turn.rs:497` funcionavam sem
//! nenhuma prova de que continuariam funcionando. O irmão `StaticMod::DoesNotUntap`
//! tinha `interactions_does_not_untap.rs` desde a rodada 13; este é o par que
//! faltava.
//!
//! A diferença entre os dois não é cosmética, e é ela que este teste fixa:
//! `does_not_untap` é **permanente enquanto a fonte estiver lá**, e congelamento
//! **se gasta** ao pular um passo de desvirar. Um passo, não todos.
//!
//! Como o de desvirar, roda `game.run()` de verdade — `goto_step` só posiciona
//! o estado, não executa a ação automática do passo, e um teste que use
//! `goto_step` aqui passaria sem nunca ter exercitado `untap_permanent`.
//!
//! **NÃO coberto aqui, de propósito:** o caminho que a rodada 14 alterou em
//! `compile/effect_object.rs::freeze` — resolver "it"/"that creature" para
//! `ObjRef::TriggerSource` num gatilho de dano de combate. Aquilo é forma de
//! IR, provada em `mtg-import/src/compile/tests.rs`; montar o combate inteiro
//! aqui provaria o motor de combate, não o congelamento. O que ESTE arquivo
//! garante é que o alvo, uma vez congelado por qualquer caminho, se comporta
//! como a carta diz.
mod common;

use common::*;

use mtg_core::engine::turn;
use mtg_core::ids::PlayerId;
use mtg_core::zone::ZoneId;

const P0: PlayerId = PlayerId::P0;
const P1: PlayerId = PlayerId::P1;

/// CR 502.1 — o passo de desvirar age sobre todos os permanentes do jogador
/// ativo. O congelamento suprime UM desvirar, e some ao fazê-lo.
#[test]
fn criatura_congelada_nao_desvira_e_gasta_o_congelamento() {
    let mut setup = Setup::empty();
    let bear = setup.add_card(creature_def("Urso Congelado de Teste", 2, 2));
    let outro = setup.add_card(creature_def("Urso Livre de Teste", 2, 2));
    setup.fill(P0, bear, 1);
    setup.fill(P0, outro, 1);
    setup.fill(P1, bear, 1);
    // Só o turno 1 (de P0, CR 103.7a): é o passo de desvirar dele que interessa.
    setup.config.max_turns = 1;

    let mut game = setup.build_passing();
    let congelada = put_on_battlefield(&mut game, "Urso Congelado de Teste", P0);
    let controle = put_on_battlefield(&mut game, "Urso Livre de Teste", P0);

    tap(&mut game, congelada);
    tap(&mut game, controle);

    let Some(o) = game.state.object_mut(congelada) else {
        panic!("{congelada} não existe: a criatura precisa estar em campo");
    };
    o.frozen = true;

    game.run();

    let Some(alvo) = game.state.object(congelada) else {
        panic!("{congelada} não pode ter saído do campo: congelar não destrói");
    };
    assert!(
        alvo.tapped,
        "a criatura congelada não pode desvirar no passo de desvirar do próprio \
         controlador"
    );
    assert!(
        !alvo.frozen,
        "o congelamento se GASTA ao pular um desvirar (engine/turn.rs:497-499); \
         se ficasse marcado, a criatura nunca mais desviraria e a carta passaria \
         a valer para sempre em vez de por um passo"
    );

    let Some(livre) = game.state.object(controle) else {
        panic!("{controle} não pode ter saído do campo");
    };
    assert!(
        !livre.tapped,
        "controle: criatura sem congelamento desvira normalmente no mesmo passo"
    );
}

/// CR 400.7 — objeto que muda de zona é um objeto NOVO, e não leva o
/// congelamento junto. `state.rs:217` (`reset_for_zone_change`) zera `frozen`;
/// sem isso, uma criatura congelada que morresse e voltasse ao campo voltaria
/// presa, o que a carta nunca disse.
#[test]
fn congelamento_nao_sobrevive_a_mudanca_de_zona() {
    let mut setup = Setup::empty();
    let bear = setup.add_card(creature_def("Urso Recorrente de Teste", 2, 2));
    setup.fill(P0, bear, 2);
    setup.fill(P1, bear, 1);
    setup.config.max_turns = 1;

    let mut game = setup.build_passing();
    let criatura = put_on_battlefield(&mut game, "Urso Recorrente de Teste", P0);

    tap(&mut game, criatura);
    let Some(o) = game.state.object_mut(criatura) else {
        panic!("{criatura} não existe: a criatura precisa estar em campo");
    };
    o.frozen = true;

    // Campo -> cemitério: quem sair de campo é objeto novo lá (CR 400.7).
    turn::move_object(&mut game, criatura, ZoneId::graveyard(P0));

    let Some(depois) = game.state.object(criatura) else {
        panic!("{criatura} precisa continuar existindo como objeto no cemitério");
    };
    assert!(
        !depois.frozen,
        "CR 400.7: a mudança de zona zera o congelamento (state.rs:217)"
    );
}
