//! Bugs achados pelo portão de fidelidade do tradutor do Forge (12/10/2026).
//!
//! O portão compara a tradução do Forge com o IR que o nosso compilador gera
//! para as cartas que JÁ jogam. Nas 14 cartas abaixo as duas divergiam e a
//! triagem (`crates/mtg-forge-ir/mapa/triagem.tsv`) deu o Forge como certo: o
//! erro era nosso. Cada teste usa o oráculo real da carta e a porta da frente.
#![allow(clippy::unwrap_used, clippy::expect_used)]
use mtg_core::card::Ability;
use mtg_core::ir::{Cost, Effect, Filter, Keyword, ObjRef, PlayerRef, TargetKind, Value};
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

/// "Any target" é criatura, planeswalker, batalha ou jogador (CR 115.4); o
/// compilador esquecia a batalha, e o tradutor do Forge copiava o esquecimento.
#[test]
fn any_target_alcanca_batalha() {
    let out = compile_card(
        &carta("Lightning Bolt", "Instant", "{R}", "Lightning Bolt deals 3 damage to any target."),
        0,
    );
    assert!(out.playable, "{:?}", out.reason);
    let TargetKind::ObjectOrPlayer(sel, who) = &out.def.spell_targets[0].kind else {
        panic!("esperava objeto-ou-jogador: {:?}", out.def.spell_targets[0].kind)
    };
    assert_eq!(
        sel.filter,
        Filter::Or(vec![
            Filter::HasType(CardType::Creature),
            Filter::HasType(CardType::Planeswalker),
            Filter::HasType(CardType::Battle),
        ])
    );
    assert_eq!(*who, PlayerRef::Each);
}

/// Filtro do custo de sacrifício da primeira habilidade ativada.
fn filtro_do_sacrificio(out: &super::Compiled) -> Filter {
    let Some(Ability::Activated(a)) = out.def.abilities.iter().find(|a| matches!(a, Ability::Activated(_))) else {
        panic!("esperava habilidade ativada: {:?}", out.def.abilities)
    };
    fn acha(cost: &Cost) -> Option<Filter> {
        match cost {
            Cost::Sacrifice(_, f) => Some(f.clone()),
            Cost::Composite(v) => v.iter().find_map(acha),
            _ => None,
        }
    }
    acha(&a.cost).unwrap_or_else(|| panic!("sem custo de sacrifício: {:?}", a.cost))
}

fn outra(tipo: CardType) -> Filter {
    Filter::And(vec![Filter::IsOther, Filter::HasType(tipo)])
}

/// "another" na primeira parcela vale para a lista toda (Acolyte of Aclazotz,
/// Ahriman, Thraxodemon): "another creature or artifact" não é "another
/// creature, or any artifact".
#[test]
fn another_vale_para_todas_as_alternativas_do_sacrificio() {
    let out = compile_card(
        &criatura(
            "Ahriman",
            "{3}, Sacrifice another creature or artifact: Draw a card.",
        ),
        0,
    );
    assert!(out.playable, "{:?}", out.reason);
    assert_eq!(
        filtro_do_sacrificio(&out),
        Filter::Or(vec![outra(CardType::Creature), outra(CardType::Artifact)])
    );
}

/// Artefato e terreno (Slagdrill Scrapper): a própria fonte é artefato e não
/// pode se pagar como "another artifact".
#[test]
fn another_artefato_ou_terreno_exclui_a_propria_fonte() {
    let out = compile_card(
        &criatura("Slagdrill Scrapper", "{2}, {T}, Sacrifice another artifact or land: Draw a card."),
        0,
    );
    assert!(out.playable, "{:?}", out.reason);
    assert_eq!(
        filtro_do_sacrificio(&out),
        Filter::Or(vec![outra(CardType::Artifact), outra(CardType::Land)])
    );
}

/// Ficha na lista (Ice Cream Kitty): "another creature or token" exclui a
/// fonte também como ficha.
#[test]
fn another_criatura_ou_ficha_exclui_a_fonte_nas_duas() {
    let out = compile_card(
        &criatura("Ice Cream Kitty", "{2}, Sacrifice another creature or token: Draw a card. Activate only as a sorcery."),
        0,
    );
    assert!(out.playable, "{:?}", out.reason);
    assert_eq!(
        filtro_do_sacrificio(&out),
        Filter::Or(vec![outra(CardType::Creature), Filter::And(vec![Filter::IsOther, Filter::Token])])
    );
}

/// Parcela com artigo próprio ("or AN enchantment") abre sintagma novo e
/// continua como o compilador sempre leu: o "another" fica na primeira.
#[test]
fn another_nao_atravessa_artigo_repetido() {
    let out = compile_card(
        &criatura("Skophos Warleader", "{R}, Sacrifice another creature or an enchantment: This creature gains menace until end of turn."),
        0,
    );
    assert!(out.playable, "{:?}", out.reason);
    assert_eq!(
        filtro_do_sacrificio(&out),
        Filter::Or(vec![outra(CardType::Creature), Filter::HasType(CardType::Enchantment)])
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

/// "Thopter artifact creature token": "artifact" é tipo de carta da ficha, não
/// subtipo (Thopter Foundry, Blade Splicer). Como subtipo a ficha entrava na
/// mesa como Creature "Thopter Artifact" e deixava de contar como artefato.
#[test]
fn ficha_artefato_criatura_guarda_o_tipo_de_carta() {
    let out = compile_card(
        &carta(
            "Thopter Foundry",
            "Sorcery",
            "{2}",
            "Create a 1/1 colorless Thopter artifact creature token with flying.",
        ),
        0,
    );
    assert!(out.playable, "{:?}", out.reason);
    let Some(Effect::CreateToken { spec, .. }) = out.def.spell_effect else {
        panic!("esperava ficha: {:?}", out.def.spell_effect)
    };
    assert_eq!(spec.name, "Thopter");
    assert_eq!(spec.type_line.types, vec![CardType::Artifact, CardType::Creature]);
    assert_eq!(spec.type_line.subtypes, vec!["Thopter".to_string()]);
    assert_eq!(spec.keywords, vec![Keyword::Flying]);
}

/// Encantamento e artefato na mesma ficha (Hammer of Purphoros), na ordem do oráculo.
#[test]
fn ficha_com_dois_tipos_de_carta_segue_a_ordem_do_oraculo() {
    let out = compile_card(
        &carta(
            "Hammer of Purphoros",
            "Sorcery",
            "{2}",
            "Create a 3/3 colorless Golem enchantment artifact creature token.",
        ),
        0,
    );
    assert!(out.playable, "{:?}", out.reason);
    let Some(Effect::CreateToken { spec, .. }) = out.def.spell_effect else {
        panic!("esperava ficha: {:?}", out.def.spell_effect)
    };
    assert_eq!(spec.type_line.types, vec![CardType::Enchantment, CardType::Artifact, CardType::Creature]);
    assert_eq!(spec.type_line.subtypes, vec!["Golem".to_string()]);
}
