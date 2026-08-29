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

//! CR 502-family — "Enchanted creature doesn't untap during its controller's
//! untap step." (Waterknot, Shackles, Locked in the Cemetery, Bonds of
//! Quicksilver, Apathy, e outras ~43 cartas do mesmo parágrafo.)
//!
//! Prova de ponta a ponta pedida pela rodada 12: `StaticMod::DoesNotUntap`
//! (autoria, `mtg_core::card`) era a única peça que faltava —
//! `engine/turn.rs::untap_permanent` e `engine/layers.rs::ModKind::DoesNotUntap`
//! já liam e convertiam a característica antes desta rodada. O teste monta um
//! `Game` de verdade, RESOLVE o passo de desvirar (`game.run()`, não
//! `goto_step` — aquele helper só posiciona o estado, não executa a ação
//! automática do passo) e confere o ESTADO depois: a criatura encantada segue
//! virada mesmo sendo o turno do próprio controlador dela.
mod common;

use common::*;

use mtg_core::card::{Ability, StaticAbility, StaticMod};
use mtg_core::ids::PlayerId;
use mtg_core::ir::{Condition, Filter, Selector};

const P0: PlayerId = PlayerId::P0;
const P1: PlayerId = PlayerId::P1;

fn aura_nao_desvira(name: &str) -> mtg_core::card::CardDef {
    let mut def = aura_def(name);
    def.abilities = vec![Ability::Static(StaticAbility {
        condition: Condition::always(),
        affects: Selector::battlefield(Filter::AttachedHost),
        modification: StaticMod::DoesNotUntap,
        text: "Enchanted creature doesn't untap during its controller's untap step."
            .to_string(),
    })];
    def
}

/// CR 502.1 — o passo de desvirar age sobre TODOS os permanentes do jogador
/// ativo; esta aura suprime só a criatura que encanta, não o resto do campo.
#[test]
fn aura_impede_o_desvirar_da_criatura_encantada() {
    let mut setup = Setup::empty();
    let bear = setup.add_card(creature_def("Urso de Teste", 2, 2));
    let outro = setup.add_card(creature_def("Outro Urso de Teste", 2, 2));
    let aura = setup.add_card(aura_nao_desvira("Amarras de Teste"));
    setup.deck(P0, &[aura]);
    setup.fill(P0, bear, 1);
    setup.fill(P0, outro, 1);
    setup.fill(P1, bear, 1);
    // Só o turno 1 (de P0, CR 103.7a): é o único que este teste precisa ver.
    setup.config.max_turns = 1;

    let mut game = setup.build_passing();
    let host = put_on_battlefield(&mut game, "Urso de Teste", P0);
    let controle = put_on_battlefield(&mut game, "Outro Urso de Teste", P0);
    let enchantment = put_on_battlefield(&mut game, "Amarras de Teste", P0);

    let Some(o) = game.state.object_mut(enchantment) else {
        panic!("{enchantment} não existe: a aura precisa estar em campo");
    };
    o.attached_to = Some(host);
    let Some(o) = game.state.object_mut(host) else {
        panic!("{host} não existe: a criatura hospedeira precisa estar em campo");
    };
    o.attachments.push(enchantment);

    tap(&mut game, host);
    tap(&mut game, controle);

    // A camada já concede a característica antes de o passo rodar — se isto
    // falhar, o defeito é do parser/camada, não do passo de turno.
    let Some(ch) = game.characteristics(host) else {
        panic!("{host} precisa ter características calculáveis em campo");
    };
    assert!(
        ch.does_not_untap,
        "a camada precisa marcar does_not_untap na criatura encantada"
    );

    game.run();

    let Some(hospedeiro) = game.state.object(host) else {
        panic!("{host} não pode ter saído do campo: a aura não o destrói");
    };
    assert!(
        hospedeiro.tapped,
        "CR 502-family: a criatura encantada não pode desvirar no passo de \
         desvirar do próprio controlador"
    );

    let Some(sem_aura) = game.state.object(controle) else {
        panic!("{controle} não pode ter saído do campo");
    };
    assert!(
        !sem_aura.tapped,
        "controle: uma criatura sem a aura desvira normalmente no mesmo passo"
    );
}
