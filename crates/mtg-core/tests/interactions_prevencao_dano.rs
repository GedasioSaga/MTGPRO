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

//! Prevenção total e contínua de dano (CR 615), sabor "(a)" da família.
//!
//! `StaticMod::PreventAllDamage` existia em `ir.rs` desde antes desta rodada,
//! sem regra de parser nenhuma que o emitisse: zero cartas do catálogo real o
//! usavam (`select count(*) from cards where playable=1 and definition like
//! '%PreventAllDamage%'` dava zero). O lado do motor (`prevention_reason` em
//! `engine/damage.rs`) já lia a característica corretamente — o buraco era só
//! a costura entre texto de oráculo e IR, que é o que este arquivo prova do
//! lado do motor (o lado do parser está em
//! `mtg-import/src/compile/tests.rs`).
//!
//! `PreventCombatDamage` e `PreventNoncombatDamage` são novos: sem eles
//! "prevent all COMBAT damage" teria de usar `PreventAllDamage` e barrar
//! também dano de mágica — o mesmo erro de escopo que a rodada 10 evitou no
//! multiplicador de dano com `DamageKindScope`.
mod common;

use common::*;

use mtg_core::action::TargetChoice;
use mtg_core::card::{Ability, CardDef, StaticAbility, StaticMod};
use mtg_core::engine::{combat, resolve, Game};
use mtg_core::event::{Defender, Step};
use mtg_core::ids::{ObjectId, PlayerId};
use mtg_core::ir::{Condition, Effect, Filter, ObjRef, Selector, Value};

const P0: PlayerId = PlayerId::P0;
const P1: PlayerId = PlayerId::P1;

fn with_static(mut def: CardDef, modification: StaticMod, text: &str) -> CardDef {
    def.oracle_text = text.to_string();
    def.abilities.push(Ability::Static(StaticAbility {
        condition: Condition::Always,
        affects: Selector::battlefield(Filter::IsSelf),
        modification,
        text: text.to_string(),
    }));
    def
}

/// "Prevent all damage that would be dealt to ~." — Cho-Manno, Revolutionary.
fn shielded_all() -> CardDef {
    with_static(
        creature_def("Escudado Total", 2, 4),
        StaticMod::PreventAllDamage,
        "Prevent all damage that would be dealt to ~.",
    )
}

/// "Prevent all combat damage that would be dealt to ~." — Everdawn Champion.
fn shielded_combat() -> CardDef {
    with_static(
        creature_def("Escudado de Combate", 3, 4),
        StaticMod::PreventCombatDamage,
        "Prevent all combat damage that would be dealt to ~.",
    )
}

/// "Prevent all noncombat damage that would be dealt to ~." — variante de
/// Mark of Asylum recortada para a própria criatura, só para isolar o escopo
/// oposto no mesmo formato de teste.
fn shielded_noncombat() -> CardDef {
    with_static(
        creature_def("Escudado Fora de Combate", 3, 4),
        StaticMod::PreventNoncombatDamage,
        "Prevent all noncombat damage that would be dealt to ~.",
    )
}

fn bare_bear() -> CardDef {
    creature_def("Urso Sem Escudo", 3, 4)
}

fn attacker() -> CardDef {
    creature_def("Atacante de Teste", 5, 5)
}

fn damage_cards() -> Vec<CardDef> {
    vec![shielded_all(), shielded_combat(), shielded_noncombat(), bare_bear(), attacker()]
}

/// Manda `fonte` causar `amount` de dano de EFEITO (não-combate) a `target`.
fn bolt_object(game: &mut Game, fonte: ObjectId, target: ObjectId, amount: i32) {
    let mut ctx = eval_ctx(fonte, P0, vec![TargetChoice::Object(target)]);
    resolve::resolve_effect(
        game,
        &Effect::DealDamage { amount: Value::c(amount), target: ObjRef::Target(0) },
        &mut ctx,
    );
}

fn damage_marked(game: &Game, id: ObjectId) -> i32 {
    game.state.object(id).map(|o| o.damage).unwrap_or(-1)
}

// ---------------------------------------------------------------------------
// Negativo — separa "implementei a prevenção" de "afrouxei o funil de dano"
// ---------------------------------------------------------------------------

#[test]
fn sem_prevencao_o_dano_marca_normal() {
    let mut game = game_with_defs(damage_cards(), passing_agents());
    let fonte = put_ready(&mut game, "Atacante de Teste", P0);
    let alvo = put_ready(&mut game, "Urso Sem Escudo", P1);

    bolt_object(&mut game, fonte, alvo, 3);

    assert_eq!(damage_marked(&game, alvo), 3, "sem escudo o dano de efeito marca normal");
}

// ---------------------------------------------------------------------------
// PreventAllDamage — bloqueia QUALQUER dano, de qualquer tipo
// ---------------------------------------------------------------------------

#[test]
fn prevent_all_damage_bloqueia_dano_de_efeito() {
    let mut game = game_with_defs(damage_cards(), passing_agents());
    let fonte = put_ready(&mut game, "Atacante de Teste", P0);
    let alvo = put_ready(&mut game, "Escudado Total", P1);

    bolt_object(&mut game, fonte, alvo, 3);

    assert_eq!(damage_marked(&game, alvo), 0, "CR 615 — PreventAllDamage barra dano de efeito");
}

#[test]
fn prevent_all_damage_bloqueia_dano_de_combate_tambem() {
    // CR 615 não distingue combate de efeito quando o escudo é "all damage" —
    // só as variantes com escopo (`PreventCombatDamage`/`PreventNoncombatDamage`)
    // fazem essa distinção.
    let mut game = game_with_defs(damage_cards(), passing_agents());
    goto_step(&mut game, Step::DeclareAttackers);
    let atacante = put_ready(&mut game, "Atacante de Teste", P0);
    let bloqueador = put_ready(&mut game, "Escudado Total", P1);
    combat::declare_attackers(&mut game, &[(atacante, Defender::Player(P1))]);
    combat::declare_blockers(&mut game, &[(bloqueador, atacante)]);

    combat::combat_damage_step(&mut game, false);

    assert_eq!(
        damage_marked(&game, bloqueador),
        0,
        "PreventAllDamage também barra dano de combate (CR 510.2)"
    );
}

// ---------------------------------------------------------------------------
// PreventCombatDamage — só combate. Dano de mágica tem de PASSAR.
// ---------------------------------------------------------------------------

#[test]
fn prevent_combat_damage_deixa_passar_dano_de_efeito() {
    // Este é o teste que prova que "prevent all COMBAT damage" não virou
    // "prevent all damage" por engano — RESPEITAR O ESCOPO DO DANO é a
    // instrução central desta capacidade.
    let mut game = game_with_defs(damage_cards(), passing_agents());
    let fonte = put_ready(&mut game, "Atacante de Teste", P0);
    let alvo = put_ready(&mut game, "Escudado de Combate", P1);

    bolt_object(&mut game, fonte, alvo, 3);

    assert_eq!(
        damage_marked(&game, alvo),
        3,
        "PreventCombatDamage não barra dano de efeito — só de combate"
    );
}

#[test]
fn prevent_combat_damage_bloqueia_dano_de_combate() {
    let mut game = game_with_defs(damage_cards(), passing_agents());
    goto_step(&mut game, Step::DeclareAttackers);
    let atacante = put_ready(&mut game, "Atacante de Teste", P0);
    let bloqueador = put_ready(&mut game, "Escudado de Combate", P1);
    combat::declare_attackers(&mut game, &[(atacante, Defender::Player(P1))]);
    combat::declare_blockers(&mut game, &[(bloqueador, atacante)]);

    combat::combat_damage_step(&mut game, false);

    assert_eq!(damage_marked(&game, bloqueador), 0, "CR 510.2 — dano de combate é barrado");
}

// ---------------------------------------------------------------------------
// PreventNoncombatDamage — o espelho: só fora de combate.
// ---------------------------------------------------------------------------

#[test]
fn prevent_noncombat_damage_bloqueia_dano_de_efeito() {
    let mut game = game_with_defs(damage_cards(), passing_agents());
    let fonte = put_ready(&mut game, "Atacante de Teste", P0);
    let alvo = put_ready(&mut game, "Escudado Fora de Combate", P1);

    bolt_object(&mut game, fonte, alvo, 3);

    assert_eq!(damage_marked(&game, alvo), 0, "PreventNoncombatDamage barra dano de efeito");
}

#[test]
fn prevent_noncombat_damage_deixa_passar_dano_de_combate() {
    let mut game = game_with_defs(damage_cards(), passing_agents());
    goto_step(&mut game, Step::DeclareAttackers);
    let atacante = put_ready(&mut game, "Atacante de Teste", P0);
    let bloqueador = put_ready(&mut game, "Escudado Fora de Combate", P1);
    combat::declare_attackers(&mut game, &[(atacante, Defender::Player(P1))]);
    combat::declare_blockers(&mut game, &[(bloqueador, atacante)]);

    combat::combat_damage_step(&mut game, false);

    assert_eq!(
        damage_marked(&game, bloqueador),
        5,
        "PreventNoncombatDamage não barra dano de combate — só de efeito"
    );
}
