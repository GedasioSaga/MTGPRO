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

//! Prova de motor da capacidade "contramágica condicional (unless its
//! controller pays)": CR 118.5 + CR 601.2b.
//!
//! Antes da correção de 24/08/2026, `resolve::counter_spell` oferecia o
//! custo com `x` FIXO em `0` (`offer_cost(game, owner, cost, None, 0, ...)`),
//! não com o X que a própria contramágica foi lançada pagando. Para preço
//! `Cost::Mana([ManaSymbol::X])` ("unless its controller pays {X}", como em
//! Mindswipe e Clash of Wills) isso zerava os pips em `build_reqs` e "pagar
//! {X}" virava pagar nada — a contramágica NUNCA contramagicava, não importa
//! quanta mana o pagador tivesse. Os dois testes abaixo isolam exatamente
//! esse ramo: o mesmo `unless_pays: Some(Cost::Mana([ManaSymbol::X]))`,
//! lançado com X=3, uma vez com o pagador tendo mana para 3 genérico (não
//! deveria ser anulada) e uma vez sem (deveria).
mod common;

use common::*;

use mtg_core::action::{Action, TargetChoice};
use mtg_core::ir::{Cost, Effect, Filter, ObjRef, TargetKind, TargetSpec};
use mtg_core::mana::{Color, ManaSymbol};
use mtg_core::engine::stack;
use mtg_core::ids::PlayerId;
use mtg_core::zone::ZoneId;

const P0: PlayerId = PlayerId::P0;
const P1: PlayerId = PlayerId::P1;

fn counter_unless_x_setup() -> Setup {
    let mut setup = Setup::empty();
    let counter = setup.add_card(instant_def(
        "Contramágica de Teste",
        Effect::CounterSpell {
            target: ObjRef::Target(0),
            unless_pays: Some(Cost::Mana(vec![ManaSymbol::X])),
        },
        vec![TargetSpec::single(TargetKind::SpellOnStack(Filter::Any), "mágica alvo")],
    ));
    let bear = setup.add_card(creature_def("Urso de Teste", 2, 2));
    let mountain = setup.add_card(land_def("Montanha de Teste", ManaSymbol::Colored(Color::Red)));
    setup.deck(P0, &[counter]);
    setup.fill(P0, bear, 5);
    setup.fill(P1, bear, 5);
    setup.fill(P1, mountain, 5);
    setup
}

/// CR 118.5 + 601.2b — pagador com mana suficiente para {X} (X=3, três
/// Montanhas) paga e a mágica NÃO é anulada.
#[test]
fn contramagica_com_x_deixa_pagar_quando_ha_mana_para_x() {
    let setup = counter_unless_x_setup();
    let mut game = setup.build(vec![
        FixedAgent::passing("Alice").boxed(),
        FixedAgent::new("Bob", vec![Action::Confirm { yes: true }]).boxed(),
    ]);

    let mountains: Vec<_> = (0..3)
        .map(|_| put_on_battlefield_ready(&mut game, "Montanha de Teste", P1))
        .collect();
    let victim = cast_onto_stack(&mut game, "Urso de Teste", P1, Vec::new());

    cast_onto_stack_x(
        &mut game,
        "Contramágica de Teste",
        P0,
        vec![TargetChoice::Object(victim)],
        3,
    );

    stack::resolve_top(&mut game);

    assert!(
        mountains.iter().all(|&m| is_tapped(&game, m)),
        "as três Montanhas pagaram os três genéricos de {{X}}"
    );
    assert!(
        !in_graveyard(&game, victim),
        "pagou o preço: CR 118.5 diz que a mágica não é anulada"
    );
    assert_eq!(
        zone(&game, ZoneId::STACK),
        vec![victim],
        "o Urso continua na pilha, não anulado"
    );
}

/// Mesmo preço, mesmo X=3, mas o pagador não tem mana nenhuma: sem como pagar
/// {X}, a mágica É anulada — a diferença do teste acima isola só a presença
/// de mana, não uma mudança de preço.
#[test]
fn contramagica_com_x_anula_quando_nao_ha_mana_para_x() {
    let setup = counter_unless_x_setup();
    let mut game = setup.build_passing();

    let victim = cast_onto_stack(&mut game, "Urso de Teste", P1, Vec::new());

    cast_onto_stack_x(
        &mut game,
        "Contramágica de Teste",
        P0,
        vec![TargetChoice::Object(victim)],
        3,
    );

    stack::resolve_top(&mut game);

    assert!(
        in_graveyard(&game, victim),
        "sem mana para {{X}}, CR 118.5 anula a mágica"
    );
}
