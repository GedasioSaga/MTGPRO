//! Bugs achados pelo portão de fidelidade do tradutor do Forge (12/10/2026).
//!
//! O portão compara a tradução do Forge com o IR que o nosso compilador gera
//! para as cartas que JÁ jogam. Nas 14 cartas abaixo as duas divergiam e a
//! triagem (`crates/mtg-forge-ir/mapa/triagem.tsv`) deu o Forge como certo: o
//! erro era nosso. Cada teste usa o oráculo real da carta e a porta da frente.
#![allow(clippy::unwrap_used, clippy::expect_used)]
use mtg_core::card::Ability;
use mtg_core::ir::{Effect, Filter, Keyword, ObjRef, PlayerRef, TargetKind, Value};
use mtg_core::types::CardType;

use super::compile_card;
use crate::scryfall::ScryfallCard;

fn carta(name: &str, type_line: &str, mana: &str, text: &str) -> ScryfallCard {
    ScryfallCard {
        oracle_id: Some("id".to_string()),
        name: Some(name.to_string()),
        mana_cost: Some(mana.to_string()),
        type_line: Some(type_line.to_string()),
        oracle_text: Some(text.to_string()),
        rarity: Some("common".to_string()),
        set: Some("tst".to_string()),
        collector_number: Some("1".to_string()),
        layout: Some("normal".to_string()),
        games: Some(vec!["paper".to_string()]),
        ..Default::default()
    }
}

fn criatura(name: &str, text: &str) -> ScryfallCard {
    let mut c = carta(name, "Creature \u{2014} Human", "{1}{B}", text);
    c.power = Some("1".to_string());
    c.toughness = Some("1".to_string());
    c
}

/// Segunda oração sem sujeito herda o JOGADOR ALVO da primeira — "Target player
/// draws two cards and loses 2 life" (Blood Pact).
#[test]
fn segunda_oracao_sem_sujeito_herda_o_jogador_alvo() {
    let out = compile_card(
        &carta("Blood Pact", "Instant", "{2}{B}", "Target player draws two cards and loses 2 life."),
        0,
    );
    assert!(out.playable, "{:?}", out.reason);
    assert_eq!(
        out.def.spell_effect,
        Some(Effect::Sequence(vec![
            Effect::DrawCards { count: Value::Const(2), player: PlayerRef::Target(0) },
            Effect::LoseLife { amount: Value::Const(2), player: PlayerRef::Target(0) },
        ]))
    );
}

/// Ganhar vida e comprar, na ordem inversa (Kiss of the Amesha).
#[test]
fn ganhar_vida_e_comprar_ficam_no_jogador_alvo() {
    let out = compile_card(
        &carta("Kiss of the Amesha", "Sorcery", "{4}{W}", "Target player gains 7 life and draws two cards."),
        0,
    );
    assert!(out.playable, "{:?}", out.reason);
    assert_eq!(
        out.def.spell_effect,
        Some(Effect::Sequence(vec![
            Effect::GainLife { amount: Value::Const(7), player: PlayerRef::Target(0) },
            Effect::DrawCards { count: Value::Const(2), player: PlayerRef::Target(0) },
        ]))
    );
}

/// O mesmo dentro de gatilho de entrada (Vault Plunderer).
#[test]
fn gatilho_de_entrada_com_jogador_alvo_nas_duas_oracoes() {
    let out = compile_card(
        &criatura("Vault Plunderer", "When this creature enters, target player draws a card and loses 1 life."),
        0,
    );
    assert!(out.playable, "{:?}", out.reason);
    let Some(Ability::Triggered(t)) = out.def.abilities.first() else {
        panic!("esperava gatilho: {:?}", out.def.abilities)
    };
    assert_eq!(
        t.effect,
        Effect::Sequence(vec![
            Effect::DrawCards { count: Value::Const(1), player: PlayerRef::Target(0) },
            Effect::LoseLife { amount: Value::Const(1), player: PlayerRef::Target(0) },
        ])
    );
}

/// "with flying" qualifica só a ÚLTIMA alternativa da lista (Broken Wings):
/// artefato e encantamento são alvo sem exigência de voar.
#[test]
fn adjetivo_final_vale_so_para_a_ultima_alternativa() {
    let out = compile_card(
        &carta("Broken Wings", "Instant", "{2}{G}", "Destroy target artifact, enchantment, or creature with flying."),
        0,
    );
    assert!(out.playable, "{:?}", out.reason);
    let TargetKind::Object(sel) = &out.def.spell_targets[0].kind else {
        panic!("esperava alvo de objeto: {:?}", out.def.spell_targets)
    };
    assert_eq!(
        sel.filter,
        Filter::Or(vec![
            Filter::HasType(CardType::Artifact),
            Filter::HasType(CardType::Enchantment),
            Filter::And(vec![Filter::HasType(CardType::Creature), Filter::HasKeyword(Keyword::Flying)]),
        ])
    );
}

/// Mesma regra para o poder (Make Your Move): "power 4 or greater" é da criatura.
#[test]
fn comparacao_de_poder_final_vale_so_para_a_criatura() {
    let out = compile_card(
        &carta(
            "Make Your Move",
            "Instant",
            "{2}{W}",
            "Destroy target artifact, enchantment, or creature with power 4 or greater.",
        ),
        0,
    );
    assert!(out.playable, "{:?}", out.reason);
    let TargetKind::Object(sel) = &out.def.spell_targets[0].kind else {
        panic!("esperava alvo de objeto: {:?}", out.def.spell_targets)
    };
    let Filter::Or(alternativas) = &sel.filter else { panic!("esperava Or: {:?}", sel.filter) };
    assert_eq!(alternativas.len(), 3, "{alternativas:?}");
    assert_eq!(alternativas[0], Filter::HasType(CardType::Artifact));
    assert_eq!(alternativas[1], Filter::HasType(CardType::Enchantment));
    assert!(
        matches!(&alternativas[2], Filter::And(v) if v.contains(&Filter::HasType(CardType::Creature))),
        "{:?}",
        alternativas[2]
    );
}

/// O nome da própria carta no lugar do sujeito não pode mudar o alvo (Lava
/// Axe): jogador OU planeswalker, não só jogador.
#[test]
fn lava_axe_acerta_jogador_ou_planeswalker() {
    let out = compile_card(
        &carta("Lava Axe", "Sorcery", "{4}{R}", "Lava Axe deals 5 damage to target player or planeswalker."),
        0,
    );
    assert!(out.playable, "{:?}", out.reason);
    let TargetKind::ObjectOrPlayer(sel, who) = &out.def.spell_targets[0].kind else {
        panic!("esperava objeto-ou-jogador: {:?}", out.def.spell_targets[0].kind)
    };
    assert_eq!(sel.filter, Filter::HasType(CardType::Planeswalker));
    assert_eq!(*who, PlayerRef::Each);
    assert_eq!(
        out.def.spell_effect,
        Some(Effect::DealDamage { amount: Value::Const(5), target: ObjRef::Target(0) })
    );
}
