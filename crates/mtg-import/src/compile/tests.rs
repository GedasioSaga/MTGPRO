//! Testes do compilador, todos pela porta da frente: `compile_card`.
//!
//! Nenhum teste chama reconhecedor por dentro. Isso é deliberado — o que tem de
//! continuar valendo é a carta compilada, não o caminho que a compilou, e é o
//! que deixa a tabela de `super::registry` livre para ser reordenada quando o
//! reconhecimento melhorar.
#![allow(clippy::unwrap_used, clippy::expect_used)]
use mtg_core::card::{Ability, FaceLayout, ManaProduction, ReplacementEvent, StaticMod, TriggerCondition};
use mtg_core::ir::{
    Cmp, Condition, CopyModifiers, Cost, Duration, Effect, Filter, Keyword, ObjRef, PlayerRef,
    SearchDest, Selector, TargetKind, Value, ZoneScope,
};
use mtg_core::mana::{Color, ManaSymbol};
use mtg_core::types::{CardType, CounterKind, Supertype};

use super::compile_card;
use crate::scryfall::{CardFace, ScryfallCard};


fn card(name: &str, type_line: &str, mana: &str, text: &str) -> ScryfallCard {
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

fn creature(name: &str, p: &str, t: &str, text: &str) -> ScryfallCard {
    let mut c = card(name, "Creature \u{2014} Human Soldier", "{1}{W}", text);
    c.power = Some(p.to_string());
    c.toughness = Some(t.to_string());
    c
}

#[test]
fn vanilla_creature_is_playable() {
    let out = compile_card(&creature("Grizzly Bears", "2", "2", ""), 0);
    assert!(out.playable, "criatura baunilha deve ser jogável: {:?}", out.reason);
    assert_eq!(out.def.power, Some(2));
    assert!(out.def.abilities.is_empty());
}

#[test]
fn keyword_line_becomes_keyword_abilities() {
    let out = compile_card(&creature("Serra Angel", "4", "4", "Flying, vigilance"), 0);
    assert!(out.playable, "{:?}", out.reason);
    let kws: Vec<&Keyword> = out.def.keywords().collect();
    assert_eq!(kws, vec![&Keyword::Flying, &Keyword::Vigilance]);
}

/// CR 702.73a. Texto real, carta real (Woodland Changeling): a linha vem com
/// texto-lembrete entre parênteses, que `text::paragraphs` corta antes do
/// reconhecedor ver "changeling" puro.
#[test]
fn changeling_com_texto_lembrete_e_reconhecido() {
    let mut c = card(
        "Woodland Changeling",
        "Creature \u{2014} Shapeshifter",
        "{1}{G}",
        "Changeling (This card is every creature type.)",
    );
    c.power = Some("2".to_string());
    c.toughness = Some("2".to_string());
    let out = compile_card(&c, 0);
    assert!(out.playable, "{:?}", out.reason);
    let kws: Vec<&Keyword> = out.def.keywords().collect();
    assert_eq!(kws, vec![&Keyword::Changeling]);
}

/// CR 702.73a. Sem texto-lembrete (templating mais novo, ex.: Orvar, the
/// All-Form): "Changeling" sozinho na linha, sem parênteses.
#[test]
fn changeling_sem_texto_lembrete_e_reconhecido() {
    let mut c = card("Cambiante Sem Lembrete", "Creature \u{2014} Shapeshifter", "{1}{U}", "Changeling");
    c.power = Some("1".to_string());
    c.toughness = Some("1".to_string());
    let out = compile_card(&c, 0);
    assert!(out.playable, "{:?}", out.reason);
    let kws: Vec<&Keyword> = out.def.keywords().collect();
    assert_eq!(kws, vec![&Keyword::Changeling]);
}

/// Teste NEGATIVO: o subtipo impresso "Shapeshifter" não é a palavra-chave.
/// Sem oracle text nenhum, a carta não pode ganhar `Keyword::Changeling` de
/// graça só por ser do tipo de criatura que costuma vir junto dele.
#[test]
fn subtipo_shapeshifter_sozinho_nao_vira_changeling() {
    let mut c = card("Metamorfo Baunilha de Teste", "Creature \u{2014} Shapeshifter", "{2}{U}", "");
    c.power = Some("2".to_string());
    c.toughness = Some("2".to_string());
    let out = compile_card(&c, 0);
    assert!(out.playable, "{:?}", out.reason);
    assert!(out.def.abilities.is_empty(), "não pode ter ganho changeling de graça: {:?}", out.def.abilities);
}

/// Conversão de ponta a ponta com uma carta real de duas habilidades
/// (Barkform Harvester): prova que reconhecer "changeling" não basta sozinho
/// se outra linha da MESMA carta ainda não é reconhecida — as duas precisam
/// passar para a carta inteira virar jogável.
#[test]
fn barkform_harvester_compila_inteira_com_changeling_e_reach() {
    let mut c = card(
        "Barkform Harvester",
        "Artifact Creature \u{2014} Shapeshifter",
        "{3}",
        "Changeling (This card is every creature type.)\nReach\n{2}: Put target card from your graveyard on the bottom of your library.",
    );
    c.power = Some("2".to_string());
    c.toughness = Some("3".to_string());
    let out = compile_card(&c, 0);
    assert!(out.playable, "{:?}", out.reason);
    let kws: Vec<&Keyword> = out.def.keywords().collect();
    assert_eq!(kws, vec![&Keyword::Changeling, &Keyword::Reach]);
}

// -----------------------------------------------------------------------
// Rodada 17 — Bushido, Rampage, Evolve, Modular
// -----------------------------------------------------------------------

/// CR 702.45a. Texto real (Nezumi Ronin, lido em data/catalog.db): "Bushido
/// N" com o texto-lembrete completo entre parênteses.
#[test]
fn bushido_com_texto_lembrete_e_reconhecido() {
    let mut c = card(
        "Nezumi Ronin",
        "Creature \u{2014} Rat Samurai",
        "{2}{B}",
        "Bushido 1 (Whenever this creature blocks or becomes blocked, it gets +1/+1 until end of turn.)",
    );
    c.power = Some("2".to_string());
    c.toughness = Some("2".to_string());
    let out = compile_card(&c, 0);
    assert!(out.playable, "{:?}", out.reason);
    let kws: Vec<&Keyword> = out.def.keywords().collect();
    assert_eq!(kws, vec![&Keyword::Bushido(1)]);
}

/// CR 702.23a. Texto real (Craw Giant): "Rampage N" ao lado de outra
/// palavra-chave simples na mesma carta — prova que `split_items` separa as
/// duas e cada uma reconhece por si.
#[test]
fn rampage_ao_lado_de_outra_palavra_chave_e_reconhecido() {
    let mut c = card(
        "Craw Giant",
        "Creature \u{2014} Giant",
        "{4}{G}{G}",
        "Trample\nRampage 2 (Whenever this creature becomes blocked, it gets +2/+2 until end of turn for each creature blocking it beyond the first.)",
    );
    c.power = Some("6".to_string());
    c.toughness = Some("4".to_string());
    let out = compile_card(&c, 0);
    assert!(out.playable, "{:?}", out.reason);
    let kws: Vec<&Keyword> = out.def.keywords().collect();
    assert_eq!(kws, vec![&Keyword::Trample, &Keyword::Rampage(2)]);
}

/// CR 702.100a. Texto real (Adaptive Snapjaw): "Evolve" sem parâmetro.
#[test]
fn evolve_e_reconhecido() {
    let mut c = card(
        "Adaptive Snapjaw",
        "Creature \u{2014} Turtle",
        "{4}{G}",
        "Evolve (Whenever a creature you control enters, if that creature has greater power or toughness than this creature, put a +1/+1 counter on this creature.)",
    );
    c.power = Some("3".to_string());
    c.toughness = Some("3".to_string());
    let out = compile_card(&c, 0);
    assert!(out.playable, "{:?}", out.reason);
    let kws: Vec<&Keyword> = out.def.keywords().collect();
    assert_eq!(kws, vec![&Keyword::Evolve]);
}

/// CR 702.43a. Texto real (Arcbound Whelp): "Modular N" convivendo com outra
/// habilidade (custo de mana ativado) na mesma carta.
#[test]
fn modular_com_outra_habilidade_na_mesma_carta_e_reconhecido() {
    let mut c = card(
        "Arcbound Whelp",
        "Artifact Creature \u{2014} Insect",
        "{2}",
        "Flying\n{R}: This creature gets +1/+0 until end of turn.\nModular 2 (This creature enters the battlefield with two +1/+1 counters on it. When it dies, you may put its +1/+1 counters on target artifact creature.)",
    );
    c.power = Some("0".to_string());
    c.toughness = Some("0".to_string());
    let out = compile_card(&c, 0);
    assert!(out.playable, "{:?}", out.reason);
    let kws: Vec<&Keyword> = out.def.keywords().collect();
    assert_eq!(kws, vec![&Keyword::Flying, &Keyword::Modular(2)]);
}

/// Teste NEGATIVO: "Modular — Sunburst" (Arcbound Wanderer, CR 702.43a com
/// Sunburst) tem a contagem de marcadores DINÂMICA ("for each color of mana
/// spent to cast it"), que `Keyword::Modular(u8)` não representa — só a
/// forma de contagem FIXA compila. Aceitar aqui com qualquer número fixo
/// mentiria sobre a carta.
///
/// O texto usado aqui é o oráculo PRETENDIDO da carta, escrito com o
/// travessão correto — `data/catalog.db` guarda esta carta com o travessão
/// corrompido em `\u{fffd}` (defeito de importação alheio a esta rodada), e
/// reproduzir o defeito testaria a corrupção, não a regra.
#[test]
fn modular_sunburst_com_contagem_dinamica_nao_compila() {
    let mut c = card(
        "Arcbound Wanderer",
        "Artifact Creature \u{2014} Insect",
        "{4}",
        "Modular \u{2014} Sunburst (This creature enters with a +1/+1 counter on it for each color of mana spent to cast it. When it dies, you may put its +1/+1 counters on target artifact creature.)",
    );
    c.power = Some("0".to_string());
    c.toughness = Some("0".to_string());
    let out = compile_card(&c, 0);
    assert!(!out.playable, "contagem dinâmica de Modular não deveria compilar: {:?}", out.def.abilities);
}

/// Teste NEGATIVO: "Poison Modular N" (Arcbound Mamba) manda os marcadores
/// para um JOGADOR quando o alvo não é criatura-artefato ("target player or
/// artifact creature... they become poison counters") — uma variante que
/// `modular_dies` (engine/derived.rs) não expressa. A carta continua fora, e
/// não vira uma Modular comum por engano.
#[test]
fn poison_modular_nao_compila_como_modular_comum() {
    let mut c = card(
        "Arcbound Mamba",
        "Artifact Creature \u{2014} Snake",
        "{1}",
        "Deathtouch\nPoison Modular 2 (This creature enters the battlefield with two +1/+1 counters on it. When it dies, you may put its +1/+1 counters on target player or artifact creature. If they're put on a player this way, they become poison counters.)",
    );
    c.power = Some("0".to_string());
    c.toughness = Some("0".to_string());
    let out = compile_card(&c, 0);
    assert!(
        !out.playable,
        "'Poison Modular' não é 'Modular': aceitar mentiria sobre para onde os marcadores vão: {:?}",
        out.def.abilities
    );
}

#[test]
fn bolt_compiles_to_damage_with_any_target() {
    let bolt = card(
        "Lightning Bolt",
        "Instant",
        "{R}",
        "Lightning Bolt deals 3 damage to any target.",
    );
    let out = compile_card(&bolt, 0);
    assert!(out.playable, "{:?}", out.reason);
    assert_eq!(
        out.def.spell_effect,
        Some(Effect::DealDamage { amount: Value::Const(3), target: ObjRef::Target(0) })
    );
    assert_eq!(out.def.spell_targets.len(), 1);
    assert!(matches!(out.def.spell_targets[0].kind, TargetKind::ObjectOrPlayer(_, _)));
}

/// "Target creature you control deals damage equal to its power to another
/// target creature." (Fall of the Hammer) — a fonte do dano é o PRIMEIRO
/// alvo, não a mágica: `Value::PowerOf` tem de apontar para `Target(0)`, o
/// mesmo índice que `~'s power` apontaria para `SelfObject` em `damage()`.
#[test]
fn fall_of_the_hammer_fights_with_the_first_target_as_source() {
    let c = card(
        "Fall of the Hammer",
        "Instant",
        "{2}{G}",
        "Target creature you control deals damage equal to its power to another target creature.",
    );
    let out = compile_card(&c, 0);
    assert!(out.playable, "motivo: {:?}", out.reason);
    assert_eq!(
        out.def.spell_effect,
        Some(Effect::DealDamage {
            amount: Value::PowerOf(ObjRef::Target(0)),
            target: ObjRef::Target(1),
        })
    );
    assert_eq!(out.def.spell_targets.len(), 2);
}

#[test]
fn giant_growth_pumps_target_creature() {
    let gg = card(
        "Giant Growth",
        "Instant",
        "{G}",
        "Target creature gets +3/+3 until end of turn.",
    );
    let out = compile_card(&gg, 0);
    assert!(out.playable, "{:?}", out.reason);
    assert_eq!(
        out.def.spell_effect,
        Some(Effect::ModifyPT {
            target: ObjRef::Target(0),
            power: Value::Const(3),
            toughness: Value::Const(3),
            duration: Duration::EndOfTurn,
        })
    );
}

/// "Until end of turn, target creature gets +3/+3" — a mesma frase de
/// `giant_growth_pumps_target_creature`, só com a cláusula de duração no
/// COMEÇO em vez do fim. `text::move_leading_until_end_of_turn` reescreve
/// para a forma que os reconhecedores de bônus entendem antes de qualquer
/// um deles ver a frase.
#[test]
fn leading_until_end_of_turn_clause_is_moved_to_the_end() {
    let c = card(
        "Late Growth",
        "Instant",
        "{G}",
        "Until end of turn, target creature gets +3/+3.",
    );
    let out = compile_card(&c, 0);
    assert!(out.playable, "motivo: {:?}", out.reason);
    assert_eq!(
        out.def.spell_effect,
        Some(Effect::ModifyPT {
            target: ObjRef::Target(0),
            power: Value::Const(3),
            toughness: Value::Const(3),
            duration: Duration::EndOfTurn,
        })
    );
}

/// "Target creature gets -X/-X until end of turn" (Death Wind) — sem
/// cláusula "where X is", o X só pode ser o X pago no lançamento (CR
/// 107.3h). Prova o lado NEGATIVO do bônus simbólico: `Value::Neg`.
#[test]
fn death_wind_shrinks_by_the_paid_x() {
    let c = card(
        "Death Wind",
        "Instant",
        "{X}{B}",
        "Target creature gets -X/-X until end of turn.",
    );
    let out = compile_card(&c, 0);
    assert!(out.playable, "motivo: {:?}", out.reason);
    assert_eq!(
        out.def.spell_effect,
        Some(Effect::ModifyPT {
            target: ObjRef::Target(0),
            power: Value::Neg(Box::new(Value::X)),
            toughness: Value::Neg(Box::new(Value::X)),
            duration: Duration::EndOfTurn,
        })
    );
}

/// "{3}{G}: Target creature gets +X/+X until end of turn, where X is the
/// number of creatures you control." (Elder of Laurels) — o X de escopo
/// LOCAL, definido pela própria cláusula "where X is", diferente do X pago
/// no lançamento do teste anterior.
#[test]
fn elder_of_laurels_pumps_by_creature_count() {
    let c = creature(
        "Elder of Laurels",
        "2",
        "2",
        "{3}{G}: Target creature gets +X/+X until end of turn, where X is the number of creatures you control.",
    );
    let out = compile_card(&c, 0);
    assert!(out.playable, "motivo: {:?}", out.reason);
    let ability = out
        .def
        .abilities
        .iter()
        .find_map(|a| match a {
            Ability::Activated(act) => Some(act),
            _ => None,
        })
        .expect("esperava uma habilidade ativada");
    let Effect::ModifyPT { power, toughness, duration, .. } = &ability.effect else {
        panic!("esperava ModifyPT, veio {:?}", ability.effect);
    };
    let expected = Value::Count(Selector {
        zone: ZoneScope::Battlefield,
        filter: Filter::HasType(CardType::Creature),
        owner_scope: Some(PlayerRef::You),
        max: None,
    });
    assert_eq!(power, &expected);
    assert_eq!(toughness, &expected);
    assert_eq!(*duration, Duration::EndOfTurn);
}

/// Regressão: "where X is its power" sem antecedente de gatilho (mágica, não
/// habilidade disparada) continua reprovando. `characteristic_of` só resolve
/// "its" dentro do escopo de um gatilho (`TriggerAntecedent`) — sem essa
/// guarda ligada, "its power" não tem de onde vir, e aceitar um valor errado
/// aqui seria PIOR que reprovar. Prova que `parse_pt_bonus_with_duration` não
/// afrouxou o parser para aceitar frase que o resto do compilador não
/// resolve.
#[test]
fn where_x_is_its_power_without_trigger_antecedent_stays_unsupported() {
    let c = card(
        "Rush of Blood",
        "Instant",
        "{2}{R}",
        "Target creature gets +X/+0 until end of turn, where X is its power.",
    );
    let out = compile_card(&c, 0);
    assert!(!out.playable, "deveria continuar não jogável, mas compilou: {:?}", out.def.spell_effect);
}

#[test]
fn multi_sentence_spell_becomes_a_sequence() {
    let c = card("Test Drain", "Sorcery", "{B}", "Each opponent loses 2 life. You gain 2 life.");
    let out = compile_card(&c, 0);
    assert!(out.playable, "{:?}", out.reason);
    match out.def.spell_effect {
        Some(Effect::Sequence(v)) => assert_eq!(v.len(), 2),
        other => panic!("esperava sequência, veio {other:?}"),
    }
}

#[test]
fn etb_trigger_compiles() {
    let c = creature(
        "Gray Merchant",
        "2",
        "4",
        "When Gray Merchant enters, each opponent loses 2 life.",
    );
    let out = compile_card(&c, 0);
    assert!(out.playable, "{:?}", out.reason);
    let triggered: Vec<_> = out.def.triggered().collect();
    assert_eq!(triggered.len(), 1);
    assert!(matches!(triggered[0].1.trigger, TriggerCondition::EntersBattlefield(_)));
}

#[test]
fn basic_land_gets_its_intrinsic_mana_ability() {
    let mut forest = card("Forest", "Basic Land \u{2014} Forest", "", "({T}: Add {G}.)");
    forest.colors = Some(vec![]);
    let out = compile_card(&forest, 0);
    assert!(out.playable, "{:?}", out.reason);
    let mana: Vec<_> = out.def.mana_abilities().collect();
    assert_eq!(mana.len(), 1, "terreno básico precisa produzir mana sem texto");
}

#[test]
fn tap_for_mana_ability_compiles() {
    let c = card("Llanowar Elves", "Creature \u{2014} Elf Druid", "{G}", "{T}: Add {G}.");
    let out = compile_card(&c, 0);
    assert!(out.playable, "{:?}", out.reason);
    assert_eq!(out.def.mana_abilities().count(), 1);
}

#[test]
fn anthem_becomes_static_ability() {
    let c = card(
        "Glorious Anthem",
        "Enchantment",
        "{1}{W}{W}",
        "Creatures you control get +1/+1.",
    );
    let out = compile_card(&c, 0);
    assert!(out.playable, "{:?}", out.reason);
    let statics: Vec<_> = out.def.statics().collect();
    assert_eq!(statics.len(), 1);
    assert_eq!(statics[0].1.affects.owner_scope, Some(PlayerRef::You));
}

#[test]
fn unknown_text_marks_card_unplayable_but_keeps_metadata() {
    let c = card(
        "Weird Card",
        "Enchantment",
        "{2}{U}",
        "Whenever a player casts a spell with mana value 3 or greater, that player exiles the top card of their library face down.",
    );
    let out = compile_card(&c, 0);
    assert!(!out.playable);
    assert!(out.reason.is_some(), "não jogável tem que dizer por quê");
    assert_eq!(out.def.name, "Weird Card");
    assert_eq!(out.def.mana_cost.mana_value(), 3, "metadado continua correto");
}

#[test]
fn multiface_card_without_face_data_is_never_playable() {
    let mut c = card("A // B", "Creature \u{2014} Human", "{U}", "");
    c.layout = Some("transform".to_string());
    c.card_faces = Some(vec![Default::default(), Default::default()]);
    let out = compile_card(&c, 0);
    assert!(!out.playable);
    assert_eq!(
        out.reason.as_deref(),
        Some("sem linha de tipo"),
        "face vazia não tem linha de tipo, e é isso que tem de ser dito"
    );
}

// -----------------------------------------------------------------------
// Layout: qual face o compilador lê
// -----------------------------------------------------------------------

/// Carta de duas faces com dado de verdade em cada face, como o Scryfall
/// entrega: a raiz só traz nome e linha de tipo juntados por `//`.
fn two_faced(layout: &str, front: CardFace, back: CardFace) -> ScryfallCard {
    let joined = |a: &Option<String>, b: &Option<String>| {
        format!("{} // {}", a.clone().unwrap_or_default(), b.clone().unwrap_or_default())
    };
    ScryfallCard {
        oracle_id: Some("id".to_string()),
        name: Some(joined(&front.name, &back.name)),
        type_line: Some(joined(&front.type_line, &back.type_line)),
        rarity: Some("common".to_string()),
        set: Some("tst".to_string()),
        collector_number: Some("1".to_string()),
        layout: Some(layout.to_string()),
        games: Some(vec!["paper".to_string()]),
        card_faces: Some(vec![front, back]),
        ..Default::default()
    }
}

fn face(name: &str, cost: &str, type_line: &str, text: &str) -> CardFace {
    CardFace {
        name: Some(name.to_string()),
        mana_cost: Some(cost.to_string()),
        type_line: Some(type_line.to_string()),
        oracle_text: Some(text.to_string()),
        ..Default::default()
    }
}

#[test]
fn transform_front_that_stands_alone_compiles_from_face_zero() {
    // Não existe carta assim no bulk de hoje — toda frente `transform` fala
    // da outra face. O teste prova o MECANISMO: quando a frente se basta,
    // custo, tipo, P/T e texto saem da face 0, nunca da raiz.
    let mut front = face("Lone Sentry", "{1}{U}", "Creature \u{2014} Bird", "Flying");
    front.power = Some("2".to_string());
    front.toughness = Some("3".to_string());
    let back = face("Awakened Sentry", "", "Creature \u{2014} Bird Horror", "Trample");
    let out = compile_card(&two_faced("transform", front, back), 0);

    assert!(out.playable, "frente autossuficiente tem de compilar: {:?}", out.reason);
    assert_eq!(out.def.mana_cost.mana_value(), 2, "custo vem da face 0, não da raiz");
    assert_eq!(out.def.type_line.subtypes, vec!["Bird".to_string()]);
    assert_eq!((out.def.power, out.def.toughness), (Some(2), Some(3)));
    assert_eq!(
        out.def.keywords().count(),
        1,
        "só o Flying da frente entra; o Trample de trás nunca"
    );
    assert_eq!(
        out.def.name, "Lone Sentry // Awakened Sentry",
        "o nome da CARTA continua o da raiz — é a chave do catálogo"
    );
}

#[test]
fn transform_front_that_names_the_other_face_is_not_playable() {
    let mut front = face(
        "Delver of Secrets",
        "{U}",
        "Creature \u{2014} Human Wizard",
        "At the beginning of your upkeep, look at the top card of your library. \
         You may reveal that card. If an instant or sorcery card is revealed this \
         way, transform Delver of Secrets.",
    );
    front.power = Some("1".to_string());
    front.toughness = Some("1".to_string());
    let back = face("Insectile Aberration", "", "Creature \u{2014} Human Insect", "Flying");
    let out = compile_card(&two_faced("transform", front, back), 0);

    // MUDOU DE SENTIDO em 21/08, quando o modelo de face entrou.
    //
    // Antes: `transform` era bloqueio de LAYOUT, e o motivo tinha de nomear a
    // marca ("transform") com `pattern` vazio, porque bloqueio estrutural não é
    // padrão de texto.
    //
    // Agora as duas faces compilam como `CardDef`, e o que reprova o Delver é o
    // TEXTO dele — "look at the top card of your library" não tem IR. É a
    // mudança que este teste existe para registrar: layout parou de ser
    // bloqueio, e o relatório de cobertura passou a apontar a capacidade real
    // que falta em vez de um problema de forma.
    assert!(!out.playable, "o texto da frente ainda não tem IR");
    let why = out.reason.unwrap_or_default();
    assert!(
        !why.contains("layout"),
        "o layout não pode mais ser o motivo; veio: {why}"
    );
    assert!(
        out.pattern.is_some(),
        "bloqueio textual TEM de trazer o padrão — é o insumo do relatório"
    );
}

#[test]
fn a_siege_with_a_faithful_front_trigger_is_playable_like_the_catalog_already_accepts() {
    // MUDOU DE SENTIDO em 28/08 — a premissa original ("Siege sem a face de
    // trás nunca faz o que a carta faz") nunca foi uma regra do compilador:
    // era o efeito colateral de UMA frase que ainda não tinha IR. O catálogo
    // real já tem Siege jogável com gatilho de entrada tão simples quanto este
    // — "Invasion of Dominaria // Serra Faithkeeper" ("When this Siege enters,
    // you gain 4 life and draw a card.") e "Invasion of Xerex // Vertex
    // Paladin" ("...return up to one target creature...") compilam há muito
    // tempo, porque `compile_every_face` (compile/faces.rs) trata o gatilho de
    // entrada do Siege exatamente como o de uma criatura — não há bloqueio
    // estrutural de "battle" nesse caminho (`layout_gate`, que TEM o check de
    // `type_depends_on_other_face`, só roda para os layouts que não compilam
    // todas as faces). "it deals N damage to any target" generalizado em
    // `effect::damage_source_prefix` (28/08/2026) apenas alcança esta Siege
    // sintética pela MESMA porta por onde as duas reais acima já entravam —
    // não abre porta nova nenhuma.
    let front = face(
        "Invasion of Somewhere",
        "{2}{R}",
        "Battle \u{2014} Siege",
        "When this Siege enters, it deals 3 damage to any target.",
    );
    let back = face("Aftermath", "", "Creature \u{2014} Horror", "Haste");
    let out = compile_card(&two_faced("transform", front, back), 0);
    assert!(out.playable, "{:?}", out.reason);
    assert!(out.faces.is_some(), "Siege de duas faces joga com o FaceSet montado");
}

#[test]
fn split_is_blocked_and_the_catalog_keeps_both_halves() {
    let out = compile_card(
        &two_faced(
            "split",
            face("Fire", "{1}{R}", "Instant", "Fire deals 2 damage divided as you choose."),
            face("Ice", "{1}{U}", "Instant", "Tap target permanent."),
        ),
        0,
    );
    // MUDOU DE SENTIDO em 21/08: `split` compila as duas metades como faces, e
    // o que reprova Fire // Ice hoje é o texto de Fire ("divided as you
    // choose"), não a estrutura da carta.
    //
    // O que NÃO mudou, e é o que este teste sempre protegeu: o texto do
    // catálogo carrega as DUAS metades. É por ele que a busca procura, e sem a
    // metade direita a carta some de qualquer busca por "Tap target permanent".
    // A regressão aconteceu de verdade quando o modelo de face entrou, e foi
    // este assert que a pegou.
    assert!(!out.playable, "o texto de Fire ainda não tem IR");
    let why = out.reason.unwrap_or_default();
    assert!(!why.contains("layout"), "layout deixou de ser bloqueio; veio: {why}");
    let text = out.def.oracle_text.clone();
    assert!(text.contains("Fire {1}{R}"), "a metade esquerda entra com nome e custo: {text}");
    assert!(text.contains("Ice {1}{U}"), "a metade direita não pode sumir do catálogo: {text}");
    assert!(text.contains("Tap target permanent."), "o texto da direita também: {text}");
    assert_eq!(
        out.def.type_line.types,
        vec![CardType::Instant],
        "a linha de tipo do catálogo sai da face 0, e não fica vazia como antes"
    );
}

#[test]
fn single_face_layout_reaches_the_text_compiler() {
    // Uma Saga não compila hoje, mas o motivo tem de ser o texto que falta,
    // não a palavra "saga". Essa diferença é o que o relatório de cobertura
    // mostra como trabalho a fazer.
    let mut c = card(
        "Saga de Teste",
        "Enchantment \u{2014} Saga",
        "{1}{W}",
        "I \u{2014} Exile target creature.",
    );
    c.layout = Some("saga".to_string());
    let out = compile_card(&c, 0);
    assert!(!out.playable);
    let why = out.reason.unwrap_or_default();
    assert!(
        !why.contains("layout"),
        "layout de face única não pode mais ser motivo em si, veio: {why}"
    );
    assert!(out.pattern.is_some(), "bloqueio textual tem de virar padrão no relatório");
}

#[test]
fn an_unknown_layout_never_compiles() {
    let mut c = creature("Carta do Futuro", "2", "2", "Flying");
    c.layout = Some("hyperspace_dfc".to_string());
    let out = compile_card(&c, 0);
    assert!(!out.playable, "layout desconhecido é regra desconhecida");
    assert_eq!(out.reason.as_deref(), Some("layout desconhecido 'hyperspace_dfc'"));
}

#[test]
fn variable_power_is_not_playable() {
    let out = compile_card(&creature("Tarmogoyf", "*", "1+*", ""), 0);
    assert!(!out.playable);
    assert_eq!(out.def.power, None);
}

#[test]
fn reminder_text_is_ignored() {
    let out = compile_card(&creature("Flier", "1", "1", "Flying (It can't be blocked except by creatures with flying or reach.)"), 0);
    assert!(out.playable, "{:?}", out.reason);
    assert_eq!(out.def.keywords().count(), 1);
}

#[test]
fn destroy_target_creature_collects_the_target() {
    let c = card("Murder", "Instant", "{1}{B}{B}", "Destroy target creature.");
    let out = compile_card(&c, 0);
    assert!(out.playable, "{:?}", out.reason);
    assert_eq!(out.def.spell_targets.len(), 1);
    assert_eq!(
        out.def.spell_effect,
        Some(Effect::Destroy { target: ObjRef::Target(0), no_regeneration: false })
    );
}

#[test]
fn activated_ability_with_composite_cost() {
    let c = card(
        "Prodigal Pyromancer",
        "Creature \u{2014} Human Wizard",
        "{2}{R}",
        "{T}: Prodigal Pyromancer deals 1 damage to any target.",
    );
    let out = compile_card(&c, 0);
    assert!(out.playable, "{:?}", out.reason);
    let acts: Vec<_> = out.def.activated().collect();
    assert_eq!(acts.len(), 1);
    assert_eq!(acts[0].1.cost, Cost::Tap);
    assert_eq!(acts[0].1.targets.len(), 1);
}

#[test]
fn conditional_anthem_is_rejected_not_truncated() {
    // "Nonartifact creatures get +2/+2 as long as they all share a color":
    // aceitar só o +2/+2 imprimiria uma carta mais forte que a de verdade.
    let c = card(
        "Common Cause",
        "Enchantment",
        "{2}{W}",
        "Nonartifact creatures get +2/+2 as long as they all share a color.",
    );
    let out = compile_card(&c, 0);
    assert!(!out.playable, "condição ignorada não pode virar carta jogável");
}

/// O invariante e "nao truncar", nao "recusar". Enquanto so a primeira
/// passada existia, a unica saida fiel para esta frase era recusa-la; a
/// segunda passada compila a clausula inteira, e ai a carta jogavel PRECISA
/// trazer o `GrantKeywords`. Aceitar sem ele seria a infidelidade que este
/// teste sempre existiu para impedir.
#[test]
fn pump_with_extra_clause_is_never_truncated() {
    let c = card(
        "Might of the Ancestors",
        "Instant",
        "{W}",
        "Target creature you control gets +2/+0 and gains vigilance until end of turn.",
    );
    let out = compile_card(&c, 0);
    if !out.playable {
        return;
    }
    let Some(Effect::Sequence(steps)) = &out.def.spell_effect else {
        panic!("duas clausulas, um efeito so: {:?}", out.def.spell_effect);
    };
    assert!(
        steps.contains(&Effect::ModifyPT {
            target: ObjRef::Target(0),
            power: Value::Const(2),
            toughness: Value::Const(0),
            duration: Duration::EndOfTurn,
        }),
        "faltou o +2/+0: {steps:?}"
    );
    assert!(
        steps.contains(&Effect::GrantKeywords {
            target: ObjRef::Target(0),
            keywords: vec![Keyword::Vigilance],
            duration: Duration::EndOfTurn,
        }),
        "'and gains vigilance' foi descartado em silencio: {steps:?}"
    );
}

#[test]
fn land_with_basic_subtype_taps_for_mana_without_the_supertype() {
    // CR 305.6: a habilidade vem do subtipo. Dryad Arbor não é Basic.
    let mut arbor = card("Dryad Arbor", "Land Creature \u{2014} Forest Dryad", "", "");
    arbor.power = Some("1".to_string());
    arbor.toughness = Some("1".to_string());
    let out = compile_card(&arbor, 0);
    assert!(out.playable, "{:?}", out.reason);
    assert_eq!(out.def.mana_abilities().count(), 1);
}

#[test]
fn modal_spell_gives_each_mode_its_own_targets() {
    // Cada modo pede UM alvo, o dele. Com uma lista por habilidade a mágica
    // exigiria os dois e apontaria para o alvo do outro modo.
    let c = card(
        "Test Charm",
        "Instant",
        "{1}{W}",
        "Choose one \u{2014}\n\u{2022} Destroy target artifact.\n\u{2022} Destroy target enchantment.",
    );
    let out = compile_card(&c, 0);
    assert!(out.playable, "{:?}", out.reason);
    assert!(out.def.spell_targets.is_empty(), "alvo de modo não pertence à mágica inteira");
    let Some(Effect::ModalTargeted { choose, options }) = out.def.spell_effect.as_ref() else {
        panic!("esperava ModalTargeted, veio {:?}", out.def.spell_effect);
    };
    assert_eq!(*choose, 1);
    assert_eq!(options.len(), 2);
    for option in options {
        assert_eq!(option.targets.len(), 1);
        // A numeração reinicia em cada modo.
        assert!(matches!(option.effect, Effect::Destroy { target: ObjRef::Target(0), .. }));
    }
}

#[test]
fn modal_without_targets_stays_a_plain_modal() {
    let c = card(
        "Test Choice",
        "Sorcery",
        "{2}{G}",
        "Choose two \u{2014}\n\u{2022} You gain 3 life.\n\u{2022} Draw a card.\n\u{2022} You gain 1 life.",
    );
    let out = compile_card(&c, 0);
    assert!(out.playable, "{:?}", out.reason);
    let Some(Effect::Modal { choose, options }) = out.def.spell_effect.as_ref() else {
        panic!("esperava Modal, veio {:?}", out.def.spell_effect);
    };
    assert_eq!(*choose, 2);
    assert_eq!(options.len(), 3);
}

#[test]
fn modal_inside_a_trigger_compiles_when_no_mode_targets() {
    let c = creature(
        "Test Cleric",
        "2",
        "2",
        "When Test Cleric enters, choose one \u{2014}\n\u{2022} Cure Wounds \u{2014} You gain 2 life.\n\u{2022} Quick Draw \u{2014} Draw a card.",
    );
    let out = compile_card(&c, 0);
    assert!(out.playable, "{:?}", out.reason);
    let Some(Ability::Triggered(trigger)) = out.def.abilities.first() else {
        panic!("esperava gatilho, veio {:?}", out.def.abilities);
    };
    // O rótulo decorativo do modo não vira IR.
    let Effect::Modal { choose, options } = &trigger.effect else {
        panic!("esperava Modal, veio {:?}", trigger.effect);
    };
    assert_eq!(*choose, 1);
    assert_eq!(options.len(), 2);
    assert!(matches!(options[0].1, Effect::GainLife { .. }), "{:?}", options[0]);
}

#[test]
fn modal_with_targets_inside_a_trigger_is_rejected() {
    // A ação de habilidade não carrega modo, então o alvo escolhido para um
    // modo seria lido por outro na resolução.
    let c = creature(
        "Test Warden",
        "2",
        "2",
        "When Test Warden enters, choose one \u{2014}\n\u{2022} Destroy target artifact.\n\u{2022} Destroy target enchantment.",
    );
    let out = compile_card(&c, 0);
    assert!(!out.playable);
    assert_eq!(out.reason.as_deref(), Some("modal com alvo por modo em habilidade"));
}

#[test]
fn modal_headers_without_a_fixed_count_stay_unsupported() {
    // "choose one or both" SAIU deste teste em 28/08/2026, e "choose one or
    // more" SAIU em 29/08/2026 pelo mesmo motivo: as duas deixaram de ser uma
    // faixa sem contagem fixa porque `effect::parse_choose_one_or_both` e
    // `effect::parse_choose_one_or_more` (compile/effect.rs) passaram a
    // reescrevê-las em opções mutuamente exclusivas — todo SUBCONJUNTO não
    // vazio dos modos, "choose: 1" fixo entre elas; a cobertura de "one or
    // more" agora mora em `compile::effect::tests_choose_one_or_more`.
    // "choose up to one" continua sem contagem fixa nenhuma — o teto é 1, mas
    // o PISO é zero, e nem `parse_choose_one_or_both` nem `parse_choose_one_
    // or_more` cobrem "escolher zero" — e por isso é quem prova esta trava
    // agora.
    let c = card(
        "Test Up To One",
        "Sorcery",
        "{3}{U}",
        "Choose up to one \u{2014}\n\u{2022} Draw a card.\n\u{2022} You gain 2 life.",
    );
    let out = compile_card(&c, 0);
    assert!(!out.playable);
    assert_eq!(out.reason.as_deref(), Some("modal 'choose up to one \u{2014}'"));
}

#[test]
fn enters_with_counters_accepts_fixed_and_dynamic_forms() {
    let fixed = creature(
        "Fixed",
        "0",
        "0",
        "Fixed enters with two +1/+1 counters on it.",
    );
    assert!(compile_card(&fixed, 0).playable);

    // Até 28/08/2026 esta segunda metade fixava "'for each' não pode virar 1":
    // a premissa era que o compilador só sabia número fixo. Nesta rodada
    // `enters_with_dynamic_counters` (compile/replacement.rs) deu ao motor a
    // construção que faltava — `Value::Count(Selector)`, reaproveitando
    // `amount::parse_amount`, e `engine/replacement.rs::apply_one` já resolve
    // qualquer `Value` no evento sem precisar de uma linha nova — então a
    // frase agora compila de verdade, com o número recontado a cada partida
    // em vez de travado em 1. A carta reprovar seria a regressão agora.
    let dynamic = creature(
        "Dynamic",
        "0",
        "0",
        "Dynamic enters with a +1/+1 counter on it for each artifact you control.",
    );
    let out = compile_card(&dynamic, 0);
    assert!(out.playable, "{:?}", out.reason);
    let conta = out.def.abilities.iter().any(|a| {
        matches!(
            a,
            Ability::Replacement(r)
                if r.event == ReplacementEvent::EntersWithCounters(
                    CounterKind::PlusOnePlusOne,
                    Value::Count(Selector {
                        zone: ZoneScope::Battlefield,
                        filter: Filter::HasType(CardType::Artifact),
                        owner_scope: Some(PlayerRef::You),
                        max: None,
                    })
                )
        )
    });
    assert!(conta, "faltou a contagem dinâmica: {:?}", out.def.abilities);
}

/// Undergrowth Scavenger, pela porta da frente: "a number of ... counters ...
/// equal to <quantidade>" (28/08/2026) é uma TERCEIRA forma de
/// `EntersWithCounters`, além da fixa e do "for each" — a quantidade vem por
/// uma expressão inteira (`amount::parse_amount`), aqui contando outra zona
/// (todos os cemitérios) para provar que o fio chega até `CardDef` com o
/// `Selector` certo, não só que a função crua em `replacement.rs` reconhece a
/// frase.
#[test]
fn enters_with_counters_accepts_amount_equal_to_form() {
    let c = creature(
        "Undergrowth Scavenger",
        "0",
        "0",
        "This creature enters with a number of +1/+1 counters on it equal to the \
         number of creature cards in all graveyards.",
    );
    let out = compile_card(&c, 0);
    assert!(out.playable, "{:?}", out.reason);
    let conta = out.def.abilities.iter().any(|a| {
        matches!(
            a,
            Ability::Replacement(r)
                if r.event == ReplacementEvent::EntersWithCounters(
                    CounterKind::PlusOnePlusOne,
                    Value::Count(Selector {
                        zone: ZoneScope::Graveyard,
                        filter: Filter::HasType(CardType::Creature),
                        owner_scope: None,
                        max: None,
                    })
                )
        )
    });
    assert!(conta, "faltou a contagem por quantidade: {:?}", out.def.abilities);
}

/// Ferrafor, Young Yew, pela porta da frente: "double the number of EACH KIND
/// of counter" (28/08/2026) não nomeia marcador, e o efeito guardado tem de
/// ser a `Sequence` inteira — não só que `double_all_counters` reconhece a
/// frase crua, mas que ela chega intacta dentro de `Ability::Activated`.
#[test]
fn double_all_counters_reaches_activated_ability() {
    let c = creature(
        "Ferrafor, Young Yew",
        "3",
        "3",
        "{T}: Double the number of each kind of counter on target creature.",
    );
    let out = compile_card(&c, 0);
    assert!(out.playable, "{:?}", out.reason);
    let ativada = out.def.abilities.iter().find_map(|a| match a {
        Ability::Activated(a) => Some(a),
        _ => None,
    });
    let ativada = ativada.expect("esperava habilidade ativada");
    assert_eq!(ativada.cost, Cost::Tap);
    let Effect::Sequence(steps) = &ativada.effect else {
        panic!("esperava Sequence, veio {:?}", ativada.effect);
    };
    // Cinco marcadores fixos mais os de contabilidade: nenhum a menos, senão
    // uma criatura com só um marcador de contabilidade nunca dobraria o seu.
    // 179, não 87 nem 126 nem 129: o quarto lote de nomes de
    // `counters::BOOKKEEPING` (29/08/2026, mais 50 nomes) também entra nesta
    // soma — o número aqui é mecânico, preso ao tamanho do léxico, não uma
    // regra que mudou de sentido.
    assert_eq!(steps.len(), 5 + 179);
    assert!(
        steps.iter().all(|e| matches!(
            e,
            Effect::AddCounters { target: ObjRef::Target(0), .. }
        )),
        "algum passo não mira o alvo escolhido: {steps:?}"
    );
}

/// Star Pupil, pela porta da frente: "put its counters on X" (28/08/2026) é a
/// palavra-chave Modular escrita por extenso — prova que o gatilho de morte
/// (`self_dies`) e o efeito de transferência chegam JUNTOS a
/// `Ability::Triggered`, não só que a função crua reconhece a frase solta.
#[test]
fn dies_trigger_moves_all_counters_to_chosen_target() {
    let c = creature(
        "Star Pupil",
        "1",
        "1",
        "This creature enters with a +1/+1 counter on it.\n\
         When this creature dies, put its counters on target creature you control.",
    );
    let out = compile_card(&c, 0);
    assert!(out.playable, "{:?}", out.reason);
    let gatilho = out.def.abilities.iter().find_map(|a| match a {
        Ability::Triggered(t) if matches!(t.trigger, TriggerCondition::Dies(_)) => Some(t),
        _ => None,
    });
    let gatilho = gatilho.expect("esperava gatilho de morte");
    let Effect::Sequence(steps) = &gatilho.effect else {
        panic!("esperava Sequence, veio {:?}", gatilho.effect);
    };
    let tem_mais_um_mais_um = steps.iter().any(|e| {
        matches!(
            e,
            Effect::AddCounters {
                target: ObjRef::Target(0),
                kind: CounterKind::PlusOnePlusOne,
                count: Value::CountersOn(ObjRef::SelfObject, CounterKind::PlusOnePlusOne),
            }
        )
    });
    assert!(tem_mais_um_mais_um, "faltou o marcador +1/+1 na sequência: {steps:?}");
}

/// Vampire Hexmage, pela porta da frente: "remove all counters from X"
/// (28/08/2026) sem tipo nomeado — prova que o fio chega até
/// `Ability::Activated` com o custo de sacrifício e a `Sequence` inteira, não
/// só que a função crua reconhece a frase solta.
#[test]
fn remove_all_counters_without_kind_reaches_activated_ability() {
    let c = creature(
        "Vampire Hexmage",
        "2",
        "1",
        "First strike\nSacrifice this creature: Remove all counters from target permanent.",
    );
    let out = compile_card(&c, 0);
    assert!(out.playable, "{:?}", out.reason);
    let ativada = out.def.abilities.iter().find_map(|a| match a {
        Ability::Activated(a) => Some(a),
        _ => None,
    });
    let ativada = ativada.expect("esperava habilidade ativada");
    let Effect::Sequence(steps) = &ativada.effect else {
        panic!("esperava Sequence, veio {:?}", ativada.effect);
    };
    // 179, não 87 nem 126 nem 129: o quarto lote de `counters::BOOKKEEPING`
    // (29/08/2026, mais 50 nomes) também entra nesta soma — o número aqui é
    // mecânico, preso ao tamanho do léxico, não uma regra que mudou de
    // sentido.
    assert_eq!(steps.len(), 5 + 179);
    let tem_mais_um_mais_um = steps.iter().any(|e| {
        matches!(
            e,
            Effect::RemoveCounters { target: ObjRef::Target(0), kind: CounterKind::PlusOnePlusOne, .. }
        )
    });
    assert!(tem_mais_um_mais_um, "faltou o marcador +1/+1 na sequência: {steps:?}");
}

#[test]
fn token_creation_compiles() {
    let c = card(
        "Raise the Alarm",
        "Instant",
        "{1}{W}",
        "Create two 1/1 white Soldier creature tokens.",
    );
    let out = compile_card(&c, 0);
    assert!(out.playable, "{:?}", out.reason);
    match out.def.spell_effect {
        Some(Effect::CreateToken { spec, count, .. }) => {
            assert_eq!(spec.power, 1);
            assert_eq!(spec.type_line.subtypes, vec!["Soldier".to_string()]);
            assert_eq!(count, Value::Const(2));
        }
        other => panic!("esperava ficha, veio {other:?}"),
    }
}

#[test]
fn treasure_token_carries_its_own_mana_ability() {
    let c = card(
        "Strike It Rich",
        "Sorcery",
        "{R}",
        "Create a Treasure token. (It's an artifact with \"{T}, Sacrifice this artifact: Add one mana of any color.\")",
    );
    let out = compile_card(&c, 0);
    assert!(out.playable, "{:?}", out.reason);
    let Some(Effect::CreateToken { spec, count, .. }) = out.def.spell_effect else {
        panic!("esperava ficha");
    };
    assert_eq!(count, Value::Const(1));
    assert_eq!(spec.name, "Treasure");
    assert_eq!(spec.type_line.types, vec![CardType::Artifact]);
    assert_eq!(spec.type_line.subtypes, vec!["Treasure".to_string()]);
    match spec.abilities.as_slice() {
        [Ability::Mana(m)] => {
            assert_eq!(m.production, ManaProduction::AnyColor(1));
            assert_eq!(
                m.cost,
                Cost::Composite(vec![Cost::Tap, Cost::Sacrifice(1, Filter::IsSelf)])
            );
        }
        other => panic!("esperava uma habilidade de mana, veio {other:?}"),
    }
}

#[test]
fn food_token_body_comes_from_the_rules_not_from_the_card() {
    // A carta não descreve o Food; o corpo tem de vir da planta mesmo assim.
    let c = card("Feast", "Sorcery", "{1}{G}", "Create two Food tokens.");
    let out = compile_card(&c, 0);
    assert!(out.playable, "{:?}", out.reason);
    let Some(Effect::CreateToken { spec, count, .. }) = out.def.spell_effect else {
        panic!("esperava ficha");
    };
    assert_eq!(count, Value::Const(2));
    assert_eq!(spec.name, "Food");
    match spec.abilities.as_slice() {
        [Ability::Activated(a)] => {
            assert_eq!(a.effect, Effect::GainLife { amount: Value::c(3), player: PlayerRef::You });
        }
        other => panic!("esperava uma ativada, veio {other:?}"),
    }
}

#[test]
fn clue_and_blood_tokens_draw_a_card() {
    for (name, text) in [("Clue", "Create a Clue token."), ("Blood", "Create a Blood token.")] {
        let out = compile_card(&card("Test", "Instant", "{1}{U}", text), 0);
        assert!(out.playable, "{name}: {:?}", out.reason);
        let Some(Effect::CreateToken { spec, .. }) = out.def.spell_effect else {
            panic!("{name}: esperava ficha");
        };
        assert_eq!(spec.name, name);
        match spec.abilities.as_slice() {
            [Ability::Activated(a)] => assert_eq!(
                a.effect,
                Effect::DrawCards { count: Value::c(1), player: PlayerRef::You }
            ),
            other => panic!("{name}: esperava uma ativada, veio {other:?}"),
        }
    }
}

#[test]
fn lander_token_searches_a_basic_land_onto_the_battlefield_tapped() {
    let out = compile_card(&card("Test", "Sorcery", "{2}", "Create a Lander token."), 0);
    assert!(out.playable, "{:?}", out.reason);
    let Some(Effect::CreateToken { spec, .. }) = out.def.spell_effect else {
        panic!("esperava ficha");
    };
    match spec.abilities.as_slice() {
        [Ability::Activated(a)] => match &a.effect {
            // "then shuffle" faz parte da ficha: busca e depois embaralha.
            Effect::Sequence(passos) => match passos.as_slice() {
                [Effect::SearchLibrary { dest, .. }, Effect::ShuffleLibrary { player }] => {
                    assert_eq!(*dest, SearchDest::Battlefield { tapped: true });
                    assert_eq!(*player, PlayerRef::You);
                }
                other => panic!("esperava busca e embaralhar, veio {other:?}"),
            },
            other => panic!("esperava sequência, veio {other:?}"),
        },
        other => panic!("esperava uma ativada, veio {other:?}"),
    }
}

#[test]
fn tapped_treasure_token_enters_virado() {
    // "create a tapped Treasure token" (Gemcutter Buccaneer): o adjetivo é
    // cláusula de entrada, não nome de ficha diferente — o corpo continua
    // sendo o do Treasure comum, só que com a substituição de CR 614.1 extra.
    let out = compile_card(&card("Test", "Sorcery", "{2}", "Create a tapped Treasure token."), 0);
    assert!(out.playable, "{:?}", out.reason);
    let Some(Effect::CreateToken { spec, .. }) = out.def.spell_effect else {
        panic!("esperava ficha");
    };
    assert_eq!(spec.name, "Treasure");
    let entra_virada = spec
        .abilities
        .iter()
        .any(|a| matches!(a, Ability::Replacement(r) if r.event == ReplacementEvent::EntersTapped));
    assert!(entra_virada, "ficha 'tapped' precisa da substituição de entrada: {:?}", spec.abilities);
    // A habilidade de mana do Treasure continua presente — "tapped" soma à
    // ficha, não troca o corpo por um genérico sem habilidade nenhuma.
    let tem_mana = spec.abilities.iter().any(|a| matches!(a, Ability::Mana(_)));
    assert!(tem_mana, "tapped não pode apagar o corpo do Treasure: {:?}", spec.abilities);
}

#[test]
fn tapped_ficha_desconhecida_continua_sem_corpo() {
    // "tapped" nunca inventa corpo para nome que a regra não conhece — senão
    // uma ficha "Tapped Junk" (nome fictício deste teste) viraria uma criatura
    // muda 0/0 que compila e não faz nada.
    let out = compile_card(&card("Test", "Sorcery", "{2}", "Create a tapped Junk token."), 0);
    assert!(!out.playable, "ficha sem corpo conhecido não pode passar, mesmo com 'tapped'");
}

#[test]
fn unknown_predefined_token_stays_unsupported() {
    // Ficha sem planta não pode virar 0/0 muda: o motor executaria um objeto
    // que não faz nada, e a carta mentiria sobre estar implementada.
    let out = compile_card(&card("Test", "Sorcery", "{2}", "Create a Powerstone token."), 0);
    assert!(!out.playable, "ficha sem corpo conhecido não pode passar");
}

// ---------------------------------------------------------------------------
// Ficha com habilidade citada por extenso (rodada 16, 30/08/2026)
// ---------------------------------------------------------------------------
//
// A tese: o texto DENTRO das aspas é parágrafo de permanente comum, e
// `ability::parse_permanent_paragraph` já sabe lê-lo — faltava só recursar
// para dentro da citação em vez de tratar a frase inteira como opaca. Cada
// teste abaixo prova uma família (mana, gatilho, estática) mais o cuidado de
// "this token" virar autorreferência à FICHA, nunca à carta que a criou.

#[test]
fn ficha_com_habilidade_de_mana_citada_vira_ability_mana() {
    // Eldrazi Spawn, templating "with" (Modern Horizons em diante).
    let out = compile_card(
        &card(
            "Test",
            "Sorcery",
            "{1}{U}",
            "Create a 0/1 colorless Eldrazi Spawn creature token with \"Sacrifice this token: Add {C}.\"",
        ),
        0,
    );
    assert!(out.playable, "{:?}", out.reason);
    let Some(Effect::CreateToken { spec, .. }) = out.def.spell_effect else {
        panic!("esperava ficha");
    };
    assert_eq!(spec.type_line.subtypes, vec!["Eldrazi".to_string(), "Spawn".to_string()]);
    match spec.abilities.as_slice() {
        [Ability::Mana(m)] => {
            // CUIDADO 1: "this token" tem de virar Filter::IsSelf — a
            // habilidade sacrifica a PRÓPRIA ficha, nunca a carta que a criou.
            assert_eq!(m.cost, Cost::Sacrifice(1, Filter::IsSelf));
            assert_eq!(m.production, ManaProduction::Fixed(vec![ManaSymbol::Colorless]));
        }
        other => panic!("esperava uma habilidade de mana, veio {other:?}"),
    }
}

#[test]
fn ficha_com_gatilho_citado_vira_ability_triggered() {
    let out = compile_card(
        &card(
            "Test",
            "Sorcery",
            "{1}{B}",
            "Create a 1/1 black Bat creature token with \"When this token dies, you gain 1 life.\"",
        ),
        0,
    );
    assert!(out.playable, "{:?}", out.reason);
    let Some(Effect::CreateToken { spec, .. }) = out.def.spell_effect else {
        panic!("esperava ficha");
    };
    match spec.abilities.as_slice() {
        [Ability::Triggered(t)] => {
            assert!(matches!(t.trigger, TriggerCondition::Dies(_)), "{:?}", t.trigger);
            assert_eq!(t.effect, Effect::GainLife { amount: Value::c(1), player: PlayerRef::You });
        }
        other => panic!("esperava um gatilho, veio {other:?}"),
    }
}

#[test]
fn ficha_com_estatica_citada_vira_ability_static() {
    let out = compile_card(
        &card(
            "Test",
            "Sorcery",
            "{2}{W}",
            "Create a 1/1 white Spirit creature token with \"This token can't block.\"",
        ),
        0,
    );
    assert!(out.playable, "{:?}", out.reason);
    let Some(Effect::CreateToken { spec, .. }) = out.def.spell_effect else {
        panic!("esperava ficha");
    };
    match spec.abilities.as_slice() {
        [Ability::Static(s)] => assert_eq!(s.modification, StaticMod::CantBlock),
        other => panic!("esperava uma estática, veio {other:?}"),
    }
}

#[test]
fn ficha_predefinida_com_habilidade_extra_citada_soma_a_planta() {
    // Uma ficha predefinida (corpo fixado pelas regras) que a carta ainda
    // completa com uma habilidade impressa a mais: a planta não pode
    // desaparecer, a nova habilidade só SOMA.
    let out = compile_card(
        &card(
            "Test",
            "Sorcery",
            "{2}{R}",
            "Create a Treasure token with \"Whenever you cast a noncreature spell, this token deals 1 damage to each opponent.\"",
        ),
        0,
    );
    assert!(out.playable, "{:?}", out.reason);
    let Some(Effect::CreateToken { spec, .. }) = out.def.spell_effect else {
        panic!("esperava ficha");
    };
    assert_eq!(spec.name, "Treasure");
    let tem_mana = spec.abilities.iter().any(|a| matches!(a, Ability::Mana(_)));
    assert!(tem_mana, "a habilidade de mana do Treasure não pode sumir: {:?}", spec.abilities);
    let tem_gatilho = spec.abilities.iter().any(|a| matches!(a, Ability::Triggered(_)));
    assert!(tem_gatilho, "a habilidade citada tem de somar à planta: {:?}", spec.abilities);
}

/// Negativo: texto dentro da citação que nenhuma regra de
/// `ability::parse_permanent_paragraph` reconhece. Prova que uma citação
/// incompilável reprova a carta inteira em vez de virar ficha muda.
#[test]
fn ficha_com_habilidade_citada_incompilavel_reprova_a_carta() {
    let out = compile_card(
        &card(
            "Test",
            "Sorcery",
            "{2}{U}",
            "Create a 2/2 blue Bird creature token with \"Xilonagolias yourself into oblivion.\"",
        ),
        0,
    );
    assert!(!out.playable, "citação sem IR não pode virar carta jogável");
}

/// Negativo: duas citações no mesmo "with". Este reconhecedor não decompõe a
/// forma composta — precisa continuar recusando, não compilar metade dela.
#[test]
fn ficha_com_duas_citacoes_continua_reprovando() {
    let out = compile_card(
        &card(
            "Test",
            "Sorcery",
            "{2}{G}",
            "Create a 1/1 green Elf creature token with \"This token can't block.\" and \"This token can't attack.\"",
        ),
        0,
    );
    assert!(!out.playable, "duas citações coladas não podem compilar pela metade");
}

/// "with menace and "this token can't block."" — mesma forma composta de
/// "with toxic 1 and "this token can't block."" (Mirrex, Basilica Shepherd e
/// mais 3 cartas reais do catálogo, medido em 30/08/2026); "toxic" ainda não
/// tem `Keyword` no IR (gap pré-existente, fora desta costura), então o teste
/// usa "menace" — mesma forma sintática, palavra-chave que já compila.
#[test]
fn ficha_com_palavra_chave_e_citacao_somadas_compila_as_duas() {
    let out = compile_card(
        &card(
            "Test",
            "Sorcery",
            "{2}{B}",
            "Create a 1/1 black and green Insect creature token with menace and \"This token can't block.\"",
        ),
        0,
    );
    assert!(out.playable, "{:?}", out.reason);
    let Some(Effect::CreateToken { spec, .. }) = out.def.spell_effect else {
        panic!("esperava ficha");
    };
    assert_eq!(spec.keywords, vec![Keyword::Menace]);
    match spec.abilities.as_slice() {
        [Ability::Static(s)] => assert_eq!(s.modification, StaticMod::CantBlock),
        other => panic!("esperava uma estática, veio {other:?}"),
    }
}

/// "with flying, menace, and "<citação>"" — lista de DUAS palavras-chave (com
/// vírgula serial) antes do "and" da citação. O corte tem de sobreviver à
/// vírgula que "and" também fecha em lista comum.
#[test]
fn ficha_com_lista_de_palavras_chave_e_citacao_compila_as_duas() {
    let out = compile_card(
        &card(
            "Test",
            "Sorcery",
            "{3}{R}",
            "Create a 2/2 red Dragon creature token with flying, haste, and \"This token can't block.\"",
        ),
        0,
    );
    assert!(out.playable, "{:?}", out.reason);
    let Some(Effect::CreateToken { spec, .. }) = out.def.spell_effect else {
        panic!("esperava ficha");
    };
    assert_eq!(spec.keywords, vec![Keyword::Flying, Keyword::Haste]);
    assert_eq!(spec.abilities.len(), 1, "{:?}", spec.abilities);
}

/// Negativo: cabeça que não é lista de palavra-chave válida continua
/// reprovando mesmo com a citação depois dela sendo, sozinha, compilável.
#[test]
fn ficha_com_cabeca_invalida_e_citacao_continua_reprovando() {
    let out = compile_card(
        &card(
            "Test",
            "Sorcery",
            "{2}{U}",
            "Create a 1/1 blue Bird creature token with xilonagolias and \"This token can't block.\"",
        ),
        0,
    );
    assert!(!out.playable, "cabeça que não é palavra-chave não pode compilar pela metade");
}

/// Regressão: a forma antiga de lista de palavras-chave continua funcionando
/// depois de o "with" também aceitar citação — as duas não podem se atrapalhar.
#[test]
fn ficha_com_lista_de_palavras_chave_continua_funcionando() {
    let out = compile_card(
        &card(
            "Test",
            "Sorcery",
            "{3}{W}",
            "Create a 1/1 white Soldier creature token with flying and vigilance.",
        ),
        0,
    );
    assert!(out.playable, "{:?}", out.reason);
    let Some(Effect::CreateToken { spec, .. }) = out.def.spell_effect else {
        panic!("esperava ficha");
    };
    assert_eq!(spec.keywords, vec![Keyword::Flying, Keyword::Vigilance]);
    assert!(spec.abilities.is_empty(), "lista de palavra-chave não produz Ability: {:?}", spec.abilities);
}

#[test]
fn ability_word_prefix_is_stripped() {
    let c = card(
        "Test Landfall",
        "Enchantment",
        "{G}",
        "Landfall \u{2014} Whenever a land you control enters, you gain 1 life.",
    );
    let out = compile_card(&c, 0);
    assert!(out.playable, "{:?}", out.reason);
}

#[test]
fn compilation_is_deterministic() {
    let c = card("Murder", "Instant", "{1}{B}{B}", "Destroy target creature.");
    let a = compile_card(&c, 7);
    let b = compile_card(&c, 7);
    assert_eq!(a.def, b.def);
    assert_eq!(a.playable, b.playable);
}

// -----------------------------------------------------------------------
// Segunda passada (`mtg_oracle::compile`)
// -----------------------------------------------------------------------

/// "Each player sacrifices a land of their choice" e vocabulario que so o
/// compilador de `mtg-oracle` tem. O teste afirma o IR INTEIRO, nao so o
/// `playable`: e o texto que manda cada jogador sacrificar UM terreno, e e
/// exatamente isso que tem de estar no `Effect`.
#[test]
fn second_pass_compiles_each_player_sacrifices_with_faithful_ir() {
    let c = card(
        "Tremble",
        "Sorcery",
        "{1}{R}",
        "Each player sacrifices a land of their choice.",
    );
    let out = compile_card(&c, 0);
    assert!(out.playable, "esperava jogavel, veio {:?}", out.reason);
    // Qual passada compilou nao e afirmado: "of their choice" passou a ser
    // vocabulario da primeira, e o que tem de continuar valendo e a IR.
    assert_eq!(
        out.def.spell_effect,
        Some(Effect::Sacrifice {
            player: PlayerRef::Each,
            count: Value::Const(1),
            filter: Filter::HasType(CardType::Land),
        })
    );
    assert!(out.def.spell_targets.is_empty(), "a carta nao tem alvo");
}

/// Custo composto com sacrificio de si mesma, alvo restrito e dano: a IR
/// tem de trazer o custo, o alvo e o dano exatamente como escritos.
#[test]
fn second_pass_compiles_activated_ability_with_faithful_cost_and_target() {
    let mut c = creature(
        "Expendable Troops",
        "2",
        "1",
        "{T}, Sacrifice this creature: It deals 2 damage to target attacking or blocking creature.",
    );
    c.mana_cost = Some("{1}{W}".to_string());
    let out = compile_card(&c, 0);
    assert!(out.playable, "esperava jogavel, veio {:?}", out.reason);
    assert!(out.second_pass);
    let [Ability::Activated(a)] = &out.def.abilities[..] else {
        panic!("esperava uma habilidade ativada, veio {:?}", out.def.abilities);
    };
    assert_eq!(a.cost, Cost::Composite(vec![Cost::Tap, Cost::Sacrifice(1, Filter::IsSelf)]));
    assert_eq!(a.effect, Effect::DealDamage { amount: Value::Const(2), target: ObjRef::Target(0) });
    assert_eq!(a.targets.len(), 1, "um alvo, o da frase");
}

/// O portao de seguranca: a segunda passada nao pode ressuscitar carta
/// barrada por LAYOUT. O texto da face frontal aqui compila sozinho, e
/// mesmo assim a carta tem de continuar fora — a outra metade nao existe
/// no IR e jogar so a frente seria jogar outra carta.
/// O teste POSITIVO do modelo de face: split cujas duas metades compilam entra
/// no catálogo jogável, com o `FaceSet` montado.
///
/// Trocou de sentido em 21/08. Antes ele se chamava
/// `second_pass_does_not_rescue_a_card_blocked_by_layout` e afirmava que
/// `split` era bloqueio estrutural que nem a segunda passada resgatava. Isso
/// deixou de ser verdade quando cada face virou um `CardDef` — e a asserção que
/// sobra é mais forte, porque cobre o caminho feliz que antes não existia.
#[test]
fn split_com_as_duas_metades_compilaveis_entra_jogavel() {
    let mut c = card("Fire // Ice", "Instant // Instant", "", "");
    c.layout = Some("split".to_string());
    c.card_faces = Some(vec![
        CardFace {
            name: Some("Fire".to_string()),
            mana_cost: Some("{1}{R}".to_string()),
            type_line: Some("Instant".to_string()),
            oracle_text: Some("Each player sacrifices a land of their choice.".to_string()),
            ..Default::default()
        },
        CardFace {
            name: Some("Ice".to_string()),
            mana_cost: Some("{1}{U}".to_string()),
            type_line: Some("Instant".to_string()),
            oracle_text: Some("Draw a card.".to_string()),
            ..Default::default()
        },
    ]);
    let out = compile_card(&c, 0);
    assert!(out.playable, "as duas metades compilam: {:?}", out.reason);
    assert!(!out.second_pass, "quem compilou foi este crate, não a segunda passada");

    let faces = out.faces.expect("split jogável tem de trazer o FaceSet");
    assert_eq!(faces.layout, FaceLayout::Split);
    assert_eq!(faces.alternates.len(), 1, "face 0 é a carta; a metade direita é a alternativa");
    assert_eq!(faces.alternates[0].name, "Ice");

    // A face 0 carrega o nome da CARTA, que é a chave do catálogo — não o da
    // metade esquerda. Trocar um pelo outro quebraria a busca por nome.
    assert_eq!(out.def.name, "Fire // Ice");
    // E o texto do catálogo tem as duas metades, senão a carta some de qualquer
    // busca pelo texto da direita.
    assert!(out.def.oracle_text.contains("Draw a card."), "{}", out.def.oracle_text);
}

/// Carta que o compilador deste crate ja aceitava nao pode mudar de IR por
/// causa da segunda passada — ela so entra depois de um `Err`.
#[test]
fn second_pass_never_touches_a_card_the_first_pass_accepted() {
    let bolt = card(
        "Lightning Bolt",
        "Instant",
        "{R}",
        "Lightning Bolt deals 3 damage to any target.",
    );
    let out = compile_card(&bolt, 0);
    assert!(out.playable);
    assert!(!out.second_pass, "primeira passada aceitou, a segunda nao roda");
}

/// Sujeito livre no gatilho: o dono do evento é o do sintagma, não o da carta.
/// Trocar isto faz a partida mentir sem quebrar.
#[test]
fn gatilho_de_sujeito_livre_guarda_o_dono_do_sintagma() {
    let c = card(
        "Vigia",
        "Creature — Human",
        "{1}{W}",
        "Whenever a creature you control attacks, you gain 1 life.",
    );
    let out = compile_card(&c, 0);
    assert!(out.playable, "motivo: {:?}", out.reason);
    let def = out.def;
    let Some(Ability::Triggered(t)) = def.abilities.first() else {
        panic!("esperava gatilho, veio {:?}", def.abilities);
    };
    let TriggerCondition::Attacks(sel) = &t.trigger else {
        panic!("esperava Attacks, veio {:?}", t.trigger);
    };
    assert_eq!(sel.filter, Filter::HasType(CardType::Creature));
    assert_eq!(sel.owner_scope, Some(PlayerRef::You));
    assert!(!t.triggers_from_graveyard, "atacar nao dispara do cemiterio");
}

/// "Whenever ~ enters or attacks" são duas condições numa frase só.
#[test]
fn gatilho_composto_vira_any_com_as_duas_condicoes() {
    let c = card(
        "Batedor",
        "Creature — Elf Scout",
        "{G}",
        "Whenever Batedor enters or attacks, you gain 1 life.",
    );
    let out = compile_card(&c, 0);
    assert!(out.playable, "motivo: {:?}", out.reason);
    let def = out.def;
    let Some(Ability::Triggered(t)) = def.abilities.first() else {
        panic!("esperava gatilho, veio {:?}", def.abilities);
    };
    let TriggerCondition::Any(list) = &t.trigger else {
        panic!("esperava Any, veio {:?}", t.trigger);
    };
    assert_eq!(list.len(), 2);
    assert!(matches!(list[0], TriggerCondition::EntersBattlefield(_)));
    assert!(matches!(list[1], TriggerCondition::Attacks(_)));
}

/// Gatilho de conjuração: o filtro da mágica e o dono têm de sair separados.
#[test]
fn gatilho_de_conjuracao_separa_filtro_de_dono() {
    let c = card(
        "Sentinela",
        "Creature — Human Wizard",
        "{2}{U}",
        "Whenever an opponent casts a noncreature spell, you draw a card.",
    );
    let out = compile_card(&c, 0);
    assert!(out.playable, "motivo: {:?}", out.reason);
    let def = out.def;
    let Some(Ability::Triggered(t)) = def.abilities.first() else {
        panic!("esperava gatilho, veio {:?}", def.abilities);
    };
    let TriggerCondition::SpellCast(sel) = &t.trigger else {
        panic!("esperava SpellCast, veio {:?}", t.trigger);
    };
    assert_eq!(sel.owner_scope, Some(PlayerRef::Opponents));
    assert_eq!(sel.filter, Filter::Not(Box::new(Filter::HasType(CardType::Creature))));
    assert_eq!(t.effect, Effect::DrawCards { player: PlayerRef::You, count: Value::Const(1) });
}

/// Palavra fora do vocabulário fechado tem de derrubar o gatilho inteiro. Um
/// filtro frouxo aqui faria a habilidade disparar com a mágica errada.
///
/// **Exemplo trocado em 21/08/2026.** O caso era "Spirit or Arcane", que
/// deixou de servir: subtipo de mágica passou a ter filtro, e o motor já sabe
/// executá-lo (`Filter::HasSubtype` em `engine/query.rs`).
///
/// **Exemplo trocado de novo em 24/08/2026, e a decisão sobre "historic"
/// venceu.** A versão anterior usava "historic" como exemplo do que não cabe no
/// filtro, com o argumento de que ele reúne três características. Reunir
/// característica é justamente o que `Filter::Or` faz, e `engine/query.rs` já
/// avalia os três braços (`HasType`, `HasSupertype`, `HasSubtype`) para objeto
/// na pilha — não faltava construção nenhuma, faltava a linha no léxico. Agora
/// "historic" COMPILA, e o exemplo de recusa passou a ser "kicked", que depende
/// de o motor lembrar se o kicker foi pago — coisa que ele não guarda.
#[test]
fn conjuracao_de_tipo_desconhecido_continua_fora() {
    let kicker = card(
        "Monge",
        "Creature — Human Monk",
        "{1}{W}",
        "Whenever you cast a kicked spell, you gain 1 life.",
    );
    assert!(
        !compile_card(&kicker, 0).playable,
        "'kicked' exige saber se o custo adicional foi pago, e o motor não guarda isso"
    );

    let historic = card(
        "Monge",
        "Creature — Human Monk",
        "{1}{W}",
        "Whenever you cast a historic spell, you gain 1 life.",
    );
    let out = compile_card(&historic, 0);
    assert!(out.playable, "motivo: {:?}", out.reason);
    let Some(Ability::Triggered(t)) = out.def.abilities.first() else {
        panic!("esperava gatilho");
    };
    let TriggerCondition::SpellCast(sel) = &t.trigger else {
        panic!("esperava SpellCast, veio {:?}", t.trigger);
    };
    assert_eq!(
        sel.filter,
        Filter::Or(vec![
            Filter::HasType(CardType::Artifact),
            Filter::HasSupertype(Supertype::Legendary),
            Filter::HasSubtype("Saga".to_string()),
        ])
    );
}

/// Fase e passo nomeando outro jogador não podem virar gatilho do controlador.
#[test]
fn passo_de_oponente_nao_vira_passo_proprio() {
    let c = card(
        "Cobrador",
        "Enchantment",
        "{2}{B}",
        "At the beginning of each opponent's upkeep, you gain 1 life.",
    );
    let out = compile_card(&c, 0);
    assert!(out.playable, "motivo: {:?}", out.reason);
    let def = out.def;
    let Some(Ability::Triggered(t)) = def.abilities.first() else {
        panic!("esperava gatilho, veio {:?}", def.abilities);
    };
    assert_eq!(t.trigger, TriggerCondition::BeginningOfUpkeep(PlayerRef::Opponents));
}

// ---------------------------------------------------------------------------
// Custo de lançamento, quantidade dinâmica e marcadores
// ---------------------------------------------------------------------------

/// Redutor que mora num permanente e fala de outra mágica é o que `cast.rs`
/// sabe executar: ele varre o campo de batalha somando `CostReduction`.
#[test]
fn redutor_de_custo_em_permanente_compila() {
    let c = card("Foundry Inspector", "Artifact", "{3}", "Artifact spells you cast cost {1} less to cast.");
    let out = compile_card(&c, 0);
    assert!(out.playable, "motivo: {:?}", out.reason);
    let Some(Ability::Static(s)) = out.def.abilities.first() else {
        panic!("esperava estática, veio {:?}", out.def.abilities);
    };
    let expected = Filter::And(vec![
        Filter::HasType(CardType::Artifact),
        Filter::ControlledBy(PlayerRef::You),
    ]);
    assert_eq!(s.modification, StaticMod::CostReduction(Value::Const(1), expected));
}

#[test]
fn aumentador_de_custo_sem_dono_atinge_todo_mundo() {
    let c = card("Thorn of Amethyst", "Artifact", "{2}", "Noncreature spells cost {1} more to cast.");
    let out = compile_card(&c, 0);
    assert!(out.playable, "motivo: {:?}", out.reason);
    let Some(Ability::Static(s)) = out.def.abilities.first() else {
        panic!("esperava estática, veio {:?}", out.def.abilities);
    };
    let expected = Filter::Not(Box::new(Filter::HasType(CardType::Creature)));
    assert_eq!(s.modification, StaticMod::CostIncrease(Value::Const(1), expected));
}

/// Afinidade e parentes descrevem a carta enquanto ela está na mão, zona que a
/// varredura de `cast::cost_delta` não visita. Compilar isso daria uma carta
/// que cobra o custo cheio.
#[test]
fn reducao_da_propria_magica_continua_fora() {
    let c = card(
        "Refurbished Familiar",
        "Artifact",
        "{4}",
        "This spell costs {1} less to cast for each artifact you control.",
    );
    assert!(!compile_card(&c, 0).playable);
}

#[test]
fn entrar_com_marcador_de_outro_tipo_compila() {
    let c = creature("Chainbreaker", "4", "4", "This creature enters with two -1/-1 counters on it.");
    let out = compile_card(&c, 0);
    assert!(out.playable, "motivo: {:?}", out.reason);
    let Some(Ability::Replacement(r)) = out.def.abilities.first() else {
        panic!("esperava substituição, veio {:?}", out.def.abilities);
    };
    assert_eq!(
        r.event,
        ReplacementEvent::EntersWithCounters(CounterKind::MinusOneMinusOne, Value::Const(2))
    );
}

/// Marcador de escudo muda o que acontece com o dano, e o motor não lê isso.
/// Entrar com ele viraria uma criatura sem a proteção que a carta promete.
#[test]
fn entrar_com_marcador_de_escudo_continua_fora() {
    let c = creature("Swooping Protector", "2", "2", "This creature enters with a shield counter on it.");
    assert!(!compile_card(&c, 0).playable);
}

/// `X` agora compila para `Value::X`. Até 28/08/2026 esta função recusava a
/// carta inteira: quem aplicava a substituição (`engine/replacement.rs::apply_one`)
/// avaliava o valor num `EvalCtx` que nunca carregava X, e devolver
/// `Value::Const` para um texto com "X" teria avaliado com X sempre 0, em
/// silêncio — pior do que recusar a carta. Consertado em 29/08/2026:
/// `stack::resolve_spell` grava o X do lançamento em `Game::pending_enter_x`
/// e `apply_one` o consome antes de avaliar o `Value` do evento (CR 107.3b),
/// então a substituição agora enxerga o X real e a carta compila.
///
/// Uma hidra 0/0 lançada com X=0 ainda morre na entrada — isso é CR 704.5g
/// fazendo o trabalho dela, não o bug que este teste travava antes.
#[test]
fn entrar_com_x_marcadores_compila() {
    let c = creature("Benevolent Hydra", "0", "0", "This creature enters with X +1/+1 counters on it.");
    let out = compile_card(&c, 0);
    assert!(out.playable, "motivo: {:?}", out.reason);
    let Some(Ability::Replacement(r)) = out.def.abilities.first() else {
        panic!("esperava substituição, veio {:?}", out.def.abilities);
    };
    assert_eq!(
        r.event,
        ReplacementEvent::EntersWithCounters(CounterKind::PlusOnePlusOne, Value::X)
    );
}

#[test]
fn tirar_marcador_de_alvo_compila() {
    let c = card("Remoção", "Instant", "{1}{G}", "Remove two +1/+1 counters from target creature.");
    let out = compile_card(&c, 0);
    assert!(out.playable, "motivo: {:?}", out.reason);
    assert_eq!(
        out.def.spell_effect,
        Some(Effect::RemoveCounters {
            target: ObjRef::Target(0),
            kind: CounterKind::PlusOnePlusOne,
            count: Value::Const(2),
        })
    );
}

#[test]
fn compra_igual_a_uma_contagem_vira_count() {
    let c = card("Contagem", "Sorcery", "{2}{U}", "Draw cards equal to the number of creatures you control.");
    let out = compile_card(&c, 0);
    assert!(out.playable, "motivo: {:?}", out.reason);
    let Some(Effect::DrawCards { count, .. }) = out.def.spell_effect else {
        panic!("esperava compra, veio {:?}", out.def.spell_effect);
    };
    let Value::Count(sel) = count else { panic!("esperava contagem, veio {count:?}") };
    assert_eq!(sel.filter, Filter::HasType(CardType::Creature));
    assert_eq!(sel.owner_scope, Some(PlayerRef::You));
}

#[test]
fn compra_por_cada_permanente_vira_a_mesma_contagem() {
    let c = card("Por Cada", "Sorcery", "{2}{U}", "Draw a card for each artifact you control.");
    let out = compile_card(&c, 0);
    assert!(out.playable, "motivo: {:?}", out.reason);
    let Some(Effect::DrawCards { count, .. }) = out.def.spell_effect else {
        panic!("esperava compra, veio {:?}", out.def.spell_effect);
    };
    let Value::Count(sel) = count else { panic!("esperava contagem, veio {count:?}") };
    assert_eq!(sel.filter, Filter::HasType(CardType::Artifact));
}

#[test]
fn compra_igual_a_mao_vira_cartas_na_mao() {
    let c = card("Mão Cheia", "Sorcery", "{2}{U}", "Draw cards equal to the number of cards in your hand.");
    let out = compile_card(&c, 0);
    assert!(out.playable, "motivo: {:?}", out.reason);
    assert_eq!(
        out.def.spell_effect,
        Some(Effect::DrawCards {
            count: Value::CardsInHandOf(PlayerRef::You),
            player: PlayerRef::You
        })
    );
}

/// Alvo de cemitério não pode sair com zona de campo: o motor procuraria a
/// carta no lugar errado e o efeito viraria "não faz nada".
#[test]
fn devolver_do_cemiterio_alveja_a_zona_cemiterio() {
    let out = compile_card(
        &card(
            "Raise Dead",
            "Sorcery",
            "{B}",
            "Return target creature card from your graveyard to your hand.",
        ),
        0,
    );
    assert!(out.playable, "{:?}", out.reason);
    assert_eq!(out.def.spell_effect, Some(Effect::ReturnToHand { target: ObjRef::Target(0) }));
    let TargetKind::Object(sel) = &out.def.spell_targets[0].kind else {
        panic!("esperava alvo de objeto, veio {:?}", out.def.spell_targets[0].kind);
    };
    assert_eq!(sel.zone, ZoneScope::Graveyard);
    assert_eq!(sel.filter, Filter::HasType(CardType::Creature));
    assert_eq!(sel.owner_scope, Some(PlayerRef::You));
}

/// O motor entrega o permanente reanimado a quem resolveu o efeito. Com
/// "from a graveyard" sem "under your control" isso seria roubo silencioso.
#[test]
fn reanimar_de_cemiterio_alheio_exige_dono_explicito() {
    let com_dono = compile_card(
        &card(
            "Endless Obedience",
            "Sorcery",
            "{4}{B}{B}",
            "Put target creature card from a graveyard onto the battlefield under your control.",
        ),
        0,
    );
    assert!(com_dono.playable, "{:?}", com_dono.reason);
    assert_eq!(
        com_dono.def.spell_effect,
        Some(Effect::ReturnFromGraveyardToBattlefield { target: ObjRef::Target(0) })
    );

    let sem_dono = compile_card(
        &card(
            "Obediencia Muda",
            "Sorcery",
            "{4}{B}{B}",
            "Put target creature card from a graveyard onto the battlefield.",
        ),
        0,
    );
    assert!(!sem_dono.playable, "sem dono explícito o controlador seria inventado");
}

/// "to the battlefield tapped" pede um modificador que `ReturnFromGraveyard...`
/// não carrega; aceitar viraria uma carta melhor que a impressa.
#[test]
fn voltar_do_cemiterio_virado_continua_fora() {
    let out = compile_card(
        &creature(
            "Sombra",
            "2",
            "1",
            "{B}: Return this card from your graveyard to the battlefield tapped.",
        ),
        0,
    );
    assert!(!out.playable, "'tapped' não cabe no efeito de retorno");
}

/// Buscar e pôr na mão é uma frase só, com vírgulas; o embaralhar faz parte dela.
#[test]
fn buscar_terreno_basico_vira_busca_e_embaralhar() {
    let out = compile_card(
        &card(
            "Lay of the Land",
            "Sorcery",
            "{G}",
            "Search your library for a basic land card, reveal it, put it into your hand, then shuffle.",
        ),
        0,
    );
    assert!(out.playable, "{:?}", out.reason);
    let Some(Effect::Sequence(steps)) = &out.def.spell_effect else {
        panic!("esperava sequência, veio {:?}", out.def.spell_effect);
    };
    assert_eq!(
        steps[0],
        Effect::SearchLibrary {
            count: Value::Const(1),
            filter: Filter::And(vec![
                Filter::HasSupertype(Supertype::Basic),
                Filter::HasType(CardType::Land),
            ]),
            player: PlayerRef::You,
            dest: SearchDest::Hand,
        }
    );
    assert_eq!(steps[1], Effect::ShuffleLibrary { player: PlayerRef::You });
}

/// Decisão vencida em 21/08/2026: `SearchDest` passou a carregar o destino e a
/// cláusula "virado", então buscar para o campo deixou de ficar fora. O limite
/// antigo ("destino campo ainda não é traduzido") caiu com o IR, não com um bug.
#[test]
fn buscar_para_o_campo_virado() {
    let out = compile_card(
        &card(
            "Rampant Growth",
            "Sorcery",
            "{1}{G}",
            "Search your library for a basic land card, put that card onto the battlefield tapped, then shuffle.",
        ),
        0,
    );
    assert!(out.playable, "{:?}", out.reason);
    let Some(Effect::Sequence(steps)) = &out.def.spell_effect else {
        panic!("esperava sequência, veio {:?}", out.def.spell_effect);
    };
    assert_eq!(
        steps[0],
        Effect::SearchLibrary {
            count: Value::Const(1),
            filter: Filter::And(vec![
                Filter::HasSupertype(Supertype::Basic),
                Filter::HasType(CardType::Land),
            ]),
            player: PlayerRef::You,
            dest: SearchDest::Battlefield { tapped: true },
        }
    );
    assert_eq!(steps[1], Effect::ShuffleLibrary { player: PlayerRef::You });
}

/// A cláusula "tapped" é o que separa Rampant Growth de Nature's Lore: sem ela a
/// terra entra desvirada e o turno seguinte muda. Compilar as duas igual seria
/// infidelidade silenciosa.
#[test]
fn buscar_para_o_campo_desvirado() {
    let out = compile_card(
        &card(
            "Nature's Lore",
            "Sorcery",
            "{1}{G}",
            "Search your library for a Forest card, put that card onto the battlefield, then shuffle.",
        ),
        0,
    );
    assert!(out.playable, "{:?}", out.reason);
    let Some(Effect::Sequence(steps)) = &out.def.spell_effect else {
        panic!("esperava sequência, veio {:?}", out.def.spell_effect);
    };
    let Effect::SearchLibrary { dest, .. } = &steps[0] else {
        panic!("esperava busca, veio {:?}", steps[0])
    };
    assert_eq!(*dest, SearchDest::Battlefield { tapped: false });
}

/// "up to two" é quantidade, não plural decorativo: a busca traz duas cartas.
#[test]
fn buscar_duas_terras_para_o_campo() {
    let out = compile_card(
        &card(
            "Explosive Vegetation",
            "Sorcery",
            "{3}{G}",
            "Search your library for up to two basic land cards, put them onto the battlefield tapped, then shuffle.",
        ),
        0,
    );
    assert!(out.playable, "{:?}", out.reason);
    let Some(Effect::Sequence(steps)) = &out.def.spell_effect else {
        panic!("esperava sequência, veio {:?}", out.def.spell_effect);
    };
    let Effect::SearchLibrary { count, dest, .. } = &steps[0] else {
        panic!("esperava busca, veio {:?}", steps[0])
    };
    assert_eq!(*count, Value::Const(2));
    assert_eq!(*dest, SearchDest::Battlefield { tapped: true });
}

/// "then shuffle and put that card on top": o embaralhar vem **antes** de a carta
/// subir, e é isso que `SearchDest::TopOfLibrary` já faz. Um `ShuffleLibrary`
/// depois enterraria de volta a carta que o texto manda deixar no topo, então o
/// efeito sai sozinho, sem sequência.
#[test]
fn buscar_para_o_topo_nao_reembaralha_depois() {
    let out = compile_card(
        &card(
            "Sylvan Scrying",
            "Sorcery",
            "{1}{G}",
            "Search your library for a land card, reveal it, then shuffle and put that card on top.",
        ),
        0,
    );
    assert!(out.playable, "{:?}", out.reason);
    assert_eq!(
        out.def.spell_effect,
        Some(Effect::SearchLibrary {
            count: Value::Const(1),
            filter: Filter::HasType(CardType::Land),
            player: PlayerRef::You,
            dest: SearchDest::TopOfLibrary,
        })
    );
}

/// Buscar direto para o cemitério é o destino de quem enche o cemitério de
/// propósito; nada de revelar, nada de mão.
#[test]
fn buscar_para_o_cemiterio() {
    let out = compile_card(
        &card(
            "Entomb",
            "Instant",
            "{B}",
            "Search your library for a card, put that card into your graveyard, then shuffle.",
        ),
        0,
    );
    assert!(out.playable, "{:?}", out.reason);
    let Some(Effect::Sequence(steps)) = &out.def.spell_effect else {
        panic!("esperava sequência, veio {:?}", out.def.spell_effect);
    };
    let Effect::SearchLibrary { dest, .. } = &steps[0] else {
        panic!("esperava busca, veio {:?}", steps[0])
    };
    assert_eq!(*dest, SearchDest::Graveyard);
}

/// Destino repartido entre as cartas achadas ("uma no campo, a outra na mão")
/// virou DUAS buscas de "até uma" cada, uma por destino (28/08/2026). A
/// premissa antiga — que um `SearchDest` só sabe um destino para todas — segue
/// verdadeira, mas deixou de travar a carta: `ask_select` já pede seleção com
/// mínimo zero (CR 701.19b), então declinar a primeira busca e aceitar a
/// segunda dá ao jogador exatamente a mesma escolha que o texto descreve
/// quando só uma das duas é achada. Cultivate e Kodama's Reach são a mesma
/// frase.
#[test]
fn buscar_com_destino_repartido_vira_duas_buscas() {
    let out = compile_card(
        &card(
            "Nissa's Pilgrimage",
            "Sorcery",
            "{2}{G}",
            "Search your library for up to two basic land cards, reveal those cards, put one onto the battlefield tapped and the other into your hand, then shuffle.",
        ),
        0,
    );
    assert!(out.playable, "{:?}", out.reason);
    let Some(Effect::Sequence(steps)) = &out.def.spell_effect else {
        panic!("esperava sequência, veio {:?}", out.def.spell_effect);
    };
    assert_eq!(steps.len(), 2, "uma busca por destino, sem embaralhar à parte");
    let filtro_terra_basica =
        Filter::And(vec![Filter::HasSupertype(Supertype::Basic), Filter::HasType(CardType::Land)]);
    assert_eq!(
        steps[0],
        Effect::SearchLibrary {
            count: Value::Const(1),
            filter: filtro_terra_basica.clone(),
            player: PlayerRef::You,
            dest: SearchDest::Battlefield { tapped: true },
        }
    );
    assert_eq!(
        steps[1],
        Effect::SearchLibrary {
            count: Value::Const(1),
            filter: filtro_terra_basica,
            player: PlayerRef::You,
            dest: SearchDest::Hand,
        }
    );
}

/// A ordem das duas metades também compila: "the other" pode vir depois de
/// qualquer destino, e o guarda de contagem só aceita "até duas" — "the
/// other" não existe para nenhum outro número.
#[test]
fn buscar_com_destino_repartido_mao_e_cemiterio() {
    let out = compile_card(
        &card(
            "Fork in the Road",
            "Sorcery",
            "{1}{G}",
            "Search your library for up to two basic land cards, reveal them, put one into your hand and the other into your graveyard, then shuffle.",
        ),
        0,
    );
    assert!(out.playable, "{:?}", out.reason);
    let Some(Effect::Sequence(steps)) = &out.def.spell_effect else {
        panic!("esperava sequência, veio {:?}", out.def.spell_effect);
    };
    let Effect::SearchLibrary { dest: dest_a, .. } = &steps[0] else {
        panic!("esperava busca, veio {:?}", steps[0])
    };
    let Effect::SearchLibrary { dest: dest_b, .. } = &steps[1] else {
        panic!("esperava busca, veio {:?}", steps[1])
    };
    assert_eq!(*dest_a, SearchDest::Hand);
    assert_eq!(*dest_b, SearchDest::Graveyard);
}

/// "Up to three ... one here and the other there" não é gramatical — "the
/// other" só existe para duas. Sem o guarda de contagem a carta compilaria uma
/// regra que o oráculo não escreve; fica de fora.
#[test]
fn destino_duplo_exige_contagem_dois() {
    let out = compile_card(
        &card(
            "Falso Cultivate",
            "Sorcery",
            "{3}{G}",
            "Search your library for up to three basic land cards, reveal those cards, put one onto the battlefield tapped and the other into your hand, then shuffle.",
        ),
        0,
    );
    assert!(!out.playable, "destino duplo com contagem != 2 não é frase real");
}

/// "put THE CARD on top" — o pronome de retomada aparece com artigo definido
/// em vez de demonstrativo em parte do catálogo; é a mesma carta que "it"/"that
/// card" apontam, só outra grafia.
#[test]
fn buscar_pronome_the_card_no_destino() {
    let out = compile_card(
        &card(
            "Worldly Tutor",
            "Instant",
            "{G}",
            "Search your library for a creature card, reveal it, then shuffle and put the card on top.",
        ),
        0,
    );
    assert!(out.playable, "{:?}", out.reason);
    assert_eq!(
        out.def.spell_effect,
        Some(Effect::SearchLibrary {
            count: Value::Const(1),
            filter: Filter::HasType(CardType::Creature),
            player: PlayerRef::You,
            dest: SearchDest::TopOfLibrary,
        })
    );
}

/// "a legendary card" é adjetivo sozinho, sem substantivo de tipo — o mesmo
/// buraco que `amount::parse_card_filter` já tapava para "historic cards" em
/// qualquer outro efeito (`sintagma_de_carta_so_com_adjetivo`), só que a busca
/// tinha o próprio caminho e não herdava o conserto. Captain Sisay é a carta
/// real que a amostra do catálogo trouxe.
#[test]
fn buscar_carta_por_adjetivo_lendaria() {
    let out = compile_card(
        &creature(
            "Captain Sisay",
            "2",
            "2",
            "{T}: Search your library for a legendary card, reveal that card, put it into your hand, then shuffle.",
        ),
        0,
    );
    assert!(out.playable, "{:?}", out.reason);
    let Some(Ability::Activated(a)) = out.def.abilities.first() else {
        panic!("esperava ativada, veio {:?}", out.def.abilities);
    };
    let Effect::Sequence(steps) = &a.effect else {
        panic!("esperava sequência, veio {:?}", a.effect);
    };
    let Effect::SearchLibrary { filter, .. } = &steps[0] else {
        panic!("esperava busca, veio {:?}", steps[0])
    };
    assert!(
        matches!(filter, Filter::And(parts) if parts.contains(&Filter::HasSupertype(Supertype::Legendary))),
        "filtro não carrega o supertipo lendário: {filter:?}"
    );
}

/// A mesma lacuna, do lado da negação — "a nonland card" (Grim Reminder).
#[test]
fn buscar_carta_por_adjetivo_nao_terreno() {
    let out = compile_card(
        &card(
            "Grim Reminder",
            "Sorcery",
            "{1}{B}",
            "Search your library for a nonland card, reveal it, put it into your hand, then shuffle.",
        ),
        0,
    );
    assert!(out.playable, "{:?}", out.reason);
    let Some(Effect::Sequence(steps)) = &out.def.spell_effect else {
        panic!("esperava sequência, veio {:?}", out.def.spell_effect);
    };
    let Effect::SearchLibrary { filter, .. } = &steps[0] else {
        panic!("esperava busca, veio {:?}", steps[0])
    };
    let terreno = Filter::Not(Box::new(Filter::HasType(CardType::Land)));
    assert!(
        matches!(filter, Filter::And(parts) if parts.contains(&terreno)),
        "filtro não carrega a negação de terreno: {filter:?}"
    );
}

/// "up to X ... cards, where X is ..." é a MESMA cláusula de quantidade
/// dinâmica que `amount::parse_amount` já lê para scry/mill/dano — só não
/// tinha chegado à posição de contagem da busca. Boundless Realms conta
/// terrenos que o jogador já controla.
#[test]
fn buscar_quantidade_definida_na_propria_frase() {
    let out = compile_card(
        &card(
            "Boundless Realms",
            "Sorcery",
            "{2}{G}{G}",
            "Search your library for up to X basic land cards, where X is the number of lands you control, put them onto the battlefield tapped, then shuffle.",
        ),
        0,
    );
    assert!(out.playable, "{:?}", out.reason);
    let Some(Effect::Sequence(steps)) = &out.def.spell_effect else {
        panic!("esperava sequência, veio {:?}", out.def.spell_effect);
    };
    let Effect::SearchLibrary { count, filter, dest, .. } = &steps[0] else {
        panic!("esperava busca, veio {:?}", steps[0])
    };
    assert_eq!(
        *count,
        Value::Count(Selector {
            zone: ZoneScope::Battlefield,
            filter: Filter::HasType(CardType::Land),
            owner_scope: Some(PlayerRef::You),
            max: None,
        })
    );
    assert_eq!(
        *filter,
        Filter::And(vec![Filter::HasSupertype(Supertype::Basic), Filter::HasType(CardType::Land)])
    );
    assert_eq!(*dest, SearchDest::Battlefield { tapped: true });
}

/// A mesma cláusula, mas a quantidade vem de característica da própria fonte
/// ("~'s power") em vez de uma contagem de conjunto — Rampant Rejuvenator
/// busca terrenos iguais ao poder de si mesma quando morre.
#[test]
fn buscar_quantidade_igual_ao_poder_da_fonte() {
    let out = compile_card(
        &creature(
            "Rampant Rejuvenator",
            "4",
            "4",
            "When this creature dies, search your library for up to X basic land cards, where X is this creature's power, put them onto the battlefield, then shuffle.",
        ),
        0,
    );
    assert!(out.playable, "{:?}", out.reason);
    let Some(Ability::Triggered(a)) = out.def.abilities.first() else {
        panic!("esperava gatilho, veio {:?}", out.def.abilities);
    };
    let Effect::Sequence(steps) = &a.effect else {
        panic!("esperava sequência, veio {:?}", a.effect);
    };
    let Effect::SearchLibrary { count, dest, .. } = &steps[0] else {
        panic!("esperava busca, veio {:?}", steps[0])
    };
    assert_eq!(*count, Value::PowerOf(ObjRef::SelfObject));
    assert_eq!(*dest, SearchDest::Battlefield { tapped: false });
}

/// Agregado que o IR não expressa ("the greatest power among creatures you
/// control", um MÁXIMO, não uma contagem) continua reprovando — a cláusula
/// nova só cobre "where x is" quando `amount::parse_amount` já sabe ler o que
/// vem depois; inventar um valor aproximado aqui é o erro que este
/// compilador não pode cometer.
#[test]
fn buscar_quantidade_com_agregado_desconhecido_continua_reprovando() {
    let out = compile_card(
        &card(
            "Traverse the Outlands",
            "Sorcery",
            "{3}{G}{G}",
            "Search your library for up to X basic land cards, where X is the greatest power among creatures you control. Put those cards onto the battlefield tapped, then shuffle.",
        ),
        0,
    );
    assert!(!out.playable, "\"greatest ... among\" não é contagem que o IR calcule");
}

/// "a card named X or Y" é filtro por NOME — Dragonstorm Forecaster procura
/// uma entre duas cartas específicas, não um tipo de carta.
#[test]
fn buscar_carta_por_nome_com_alternativa() {
    let out = compile_card(
        &creature(
            "Dragonstorm Forecaster",
            "2",
            "2",
            "{2}, {T}: Search your library for a card named Dragonstorm Globe or Boulderborn Dragon, reveal it, put it into your hand, then shuffle.",
        ),
        0,
    );
    assert!(out.playable, "{:?}", out.reason);
    let Some(Ability::Activated(a)) = out.def.abilities.first() else {
        panic!("esperava ativada, veio {:?}", out.def.abilities);
    };
    let Effect::Sequence(steps) = &a.effect else {
        panic!("esperava sequência, veio {:?}", a.effect);
    };
    assert_eq!(
        steps[0],
        Effect::SearchLibrary {
            count: Value::Const(1),
            filter: Filter::Or(vec![
                // O reconhecedor lê o texto já em minúsculas; a comparação no
                // motor (`view.name().eq_ignore_ascii_case`) não liga para
                // caixa, então o nome guardado em minúsculas ainda acha a
                // carta certa.
                Filter::HasName("dragonstorm globe".to_string()),
                Filter::HasName("boulderborn dragon".to_string()),
            ]),
            player: PlayerRef::You,
            dest: SearchDest::Hand,
        }
    );
}

/// Autorreferência ("a card named ~") fica de fora: `text::substitute_name` já
/// trocou o nome verdadeiro por "~" antes de qualquer reconhecedor ver a
/// frase, e um `Filter::HasName("~")` procuraria uma carta que não existe — a
/// busca voltaria vazia sempre, em silêncio, o erro que este compilador não
/// pode cometer. Fica `Unsupported` até o nome verdadeiro chegar até aqui.
#[test]
fn buscar_carta_por_nome_de_si_mesma_fica_fora() {
    let out = compile_card(
        &creature(
            "Screaming Seahawk",
            "2",
            "2",
            "Flying\nWhen this creature enters, you may search your library for a card named Screaming Seahawk, reveal it, put it into your hand, then shuffle.",
        ),
        0,
    );
    assert!(!out.playable, "\"~\" não é o nome verdadeiro da carta");
}

/// "and/or" entre duas cláusulas de nome não é "X or Y" — Alpine Houndmaster
/// tem DUAS buscas independentes, não uma alternativa. Até 28/08/2026 este
/// teste só provava que a carta ficava de fora, porque o único jeito que
/// existia de compilar a frase era `Filter::HasName("alpine watchdog and/or a
/// card named igneous cur")` — um nome que não bate com carta nenhuma e faria
/// a busca voltar vazia sempre, em silêncio.
///
/// `search::named_duo` (28/08/2026) deu ao compilador a construção que
/// faltava: duas `Effect::SearchLibrary` de `count: 1`, uma por nome, cada uma
/// opcional por conta própria. A premissa do teste antigo — "esta frase nunca
/// compila direito" — caducou; o que ele precisa provar agora é que compila
/// CERTO, não que fica de fora.
#[test]
fn buscar_duas_cartas_por_nome_com_and_or_vira_duas_buscas() {
    let out = compile_card(
        &creature(
            "Alpine Houndmaster",
            "2",
            "2",
            "When this creature enters, you may search your library for a card named Alpine Watchdog and/or a card named Igneous Cur, reveal them, put them into your hand, then shuffle.",
        ),
        0,
    );
    assert!(out.playable, "{:?}", out.reason);
    let Some(Ability::Triggered(a)) = out.def.abilities.first() else {
        panic!("esperava gatilho de entrada: {:?}", out.def.abilities);
    };
    // "you may" num gatilho vira o campo `optional` da própria
    // `TriggeredAbility` (quem decide se resolve é o controlador na hora do
    // gatilho, CR 603.3d) — o reconhecedor de gatilho já descasca o "you may"
    // ANTES de compilar o resto, então `a.effect` é a sequência pura, sem
    // `Effect::May` por cima dela.
    assert!(a.optional, "\"you may\" deveria marcar o gatilho como opcional");
    let Effect::Sequence(steps) = &a.effect else {
        panic!("esperava sequência de duas buscas: {:?}", a.effect);
    };
    assert_eq!(
        steps.as_slice(),
        &[
            Effect::SearchLibrary {
                count: Value::Const(1),
                filter: Filter::HasName("alpine watchdog".to_string()),
                player: PlayerRef::You,
                dest: SearchDest::Hand,
            },
            Effect::SearchLibrary {
                count: Value::Const(1),
                filter: Filter::HasName("igneous cur".to_string()),
                player: PlayerRef::You,
                dest: SearchDest::Hand,
            },
        ]
    );
}

/// Dano por frase em vez de número: o valor é lido do estado na resolução.
#[test]
fn dano_igual_ao_poder_vira_valor_calculado() {
    let out = compile_card(
        &creature(
            "Arremesso",
            "3",
            "3",
            "{T}: This creature deals damage equal to its power to target creature.",
        ),
        0,
    );
    assert!(out.playable, "{:?}", out.reason);
    let Some(Ability::Activated(a)) = out.def.abilities.first() else {
        panic!("esperava ativada, veio {:?}", out.def.abilities);
    };
    assert_eq!(
        a.effect,
        Effect::DealDamage {
            amount: Value::PowerOf(ObjRef::SelfObject),
            target: ObjRef::Target(0),
        }
    );
}

/// "It" é o alvo que a frase anterior escolheu, e por isso as duas frases têm
/// de sair apontando para o mesmo índice.
#[test]
fn nao_desvirar_no_proximo_desvirar_vira_freeze() {
    let out = compile_card(
        &card(
            "Crippling Chill",
            "Instant",
            "{2}{U}",
            "Tap target creature. It doesn't untap during its controller's next untap step.\nDraw a card.",
        ),
        0,
    );
    assert!(out.playable, "{:?}", out.reason);
    // Cada parágrafo vira uma sequência própria, e os parágrafos entram numa
    // sequência externa: por isso o alvo e o congelamento estão aninhados.
    let Some(Effect::Sequence(paragraphs)) = &out.def.spell_effect else {
        panic!("esperava sequência, veio {:?}", out.def.spell_effect);
    };
    assert_eq!(
        paragraphs[0],
        Effect::Sequence(vec![
            Effect::Tap { target: ObjRef::Target(0) },
            Effect::Freeze { target: ObjRef::Target(0) },
        ])
    );

}

#[test]
fn devoid_compila_e_a_carta_sai_incolor() {
    // Devoid é o único caso em que a cor impressa não sai do custo de mana, e é
    // para ele que `color_override` existe. O parágrafo não pode virar
    // habilidade: a cor já está no campo, e duplicá-la deixaria os dois livres
    // para divergir.
    let mut c = creature("Void Grafter", "2", "3", "Devoid (This card has no color.)\nFlash");
    c.colors = Some(Vec::new());
    let out = compile_card(&c, 0);
    assert!(out.playable, "devoid deve compilar: {:?}", out.reason);
    assert!(
        out.def.color_override.is_some_and(|c| c.0 == 0),
        "a carta tem de sair incolor, e não com a cor do custo"
    );
    assert_eq!(
        out.def.abilities,
        vec![Ability::Keyword(Keyword::Flash)],
        "o parágrafo do devoid não pode produzir habilidade"
    );
}

#[test]
fn equipamento_modifica_a_criatura_equipada_e_nao_a_si() {
    // Lightning Greaves é a nº 2 das cartas mais jogadas nas listas do usuário,
    // e travava em "substantivo 'equipped' não reconhecido".
    let mut c = card(
        "Lightning Greaves",
        "Artifact \u{2014} Equipment",
        "{0}",
        "Equipped creature has haste and shroud.",
    );
    c.oracle_text = Some("Equipped creature has haste and shroud.".to_string());
    let out = compile_card(&c, 0);
    assert!(out.playable, "equipamento deve compilar: {:?}", out.reason);
    let Some(Ability::Static(st)) = out.def.abilities.first() else {
        panic!("esperava estática, veio {:?}", out.def.abilities)
    };
    assert_eq!(
        st.affects.filter,
        Filter::AttachedHost,
        "o alvo é a criatura equipada, não o próprio equipamento"
    );
    assert_eq!(
        st.modification,
        StaticMod::GrantKeywords(vec![Keyword::Haste, Keyword::Shroud])
    );
}

#[test]
fn aura_com_bonus_de_pt_aponta_para_o_encantado() {
    let c = card(
        "Aura de Teste",
        "Enchantment \u{2014} Aura",
        "{1}{W}",
        "Enchanted creature gets +2/+2.",
    );
    let out = compile_card(&c, 0);
    assert!(out.playable, "aura deve compilar: {:?}", out.reason);
    let Some(Ability::Static(st)) = out.def.abilities.first() else {
        panic!("esperava estática, veio {:?}", out.def.abilities)
    };
    assert_eq!(st.affects.filter, Filter::AttachedHost);
}

/// "{G}: Regenerate ~" é a forma mais comum da capacidade: o custo é ativação
/// normal e o efeito inteiro é pôr o escudo na própria criatura.
#[test]
fn regenerar_a_si_mesma_vira_escudo_no_proprio_objeto() {
    let out = compile_card(
        &creature("Ancient Silverback", "6", "5", "{1}{G}: Regenerate this creature."),
        0,
    );
    assert!(out.playable, "{:?}", out.reason);
    let Some(Ability::Activated(a)) = out.def.abilities.first() else {
        panic!("esperava ativada, veio {:?}", out.def.abilities)
    };
    assert_eq!(a.effect, Effect::RegenerationShield { target: ObjRef::SelfObject });
    assert!(a.targets.is_empty(), "regenerar a si mesma não escolhe alvo");
}

/// Mágica que regenera outra criatura: o escudo vai para o alvo escolhido, e o
/// alvo tem de existir em `spell_targets` para o motor pedir a escolha.
#[test]
fn regenerar_alvo_vira_escudo_no_alvo() {
    let out = compile_card(
        &card("Regeneration Spell", "Instant", "{G}", "Regenerate target creature."),
        0,
    );
    assert!(out.playable, "{:?}", out.reason);
    assert_eq!(
        out.def.spell_effect,
        Some(Effect::RegenerationShield { target: ObjRef::Target(0) })
    );
    assert_eq!(out.def.spell_targets.len(), 1);
}

/// Aura regenera o hospedeiro (CR 301.5c), não a si mesma.
#[test]
fn regenerar_encantada_aponta_para_o_hospedeiro() {
    let out = compile_card(
        &card(
            "Aura Regeneradora",
            "Enchantment \u{2014} Aura",
            "{1}{G}",
            "{G}: Regenerate enchanted creature.",
        ),
        0,
    );
    assert!(out.playable, "{:?}", out.reason);
    let Some(Ability::Activated(a)) = out.def.abilities.first() else {
        panic!("esperava ativada, veio {:?}", out.def.abilities)
    };
    assert_eq!(a.effect, Effect::RegenerationShield { target: ObjRef::Attached });
}

/// A cláusula de não-regeneração pertence à destruição, não ao verbo
/// "regenerate": o reconhecedor novo não pode roubá-la e transformar a negação
/// em escudo.
#[test]
fn nao_pode_ser_regenerada_continua_sendo_da_destruicao() {
    let out = compile_card(
        &card("Pongify", "Instant", "{U}", "Destroy target creature. It can't be regenerated."),
        0,
    );
    assert!(out.playable, "{:?}", out.reason);
    assert_eq!(
        out.def.spell_effect,
        Some(Effect::Destroy { target: ObjRef::Target(0), no_regeneration: true })
    );
}

/// A identidade de cor do comandante limita o baralho inteiro, então mana fora
/// dela não pagaria nada: a cauda é redundante e some no IR.
#[test]
fn mana_da_identidade_do_comandante_vira_qualquer_cor() {
    let out = compile_card(
        &card(
            "Arcane Signet",
            "Artifact",
            "{2}",
            "{T}: Add one mana of any color in your commander's color identity.",
        ),
        0,
    );
    assert!(out.playable, "{:?}", out.reason);
    let Some(Ability::Mana(m)) = out.def.abilities.first() else {
        panic!("esperava habilidade de mana, veio {:?}", out.def.abilities)
    };
    assert_eq!(m.production, ManaProduction::AnyColor(1));
}

/// DECISÃO EXPIRADA (24/08/2026): até aqui `ManaProduction` não tinha onde
/// guardar "que um terreno de um oponente poderia produzir" e a carta ficava
/// de fora inteira. `ir.rs::ColorPool` + `Effect::AddManaRestricted` (motor) e
/// `compile/effect_player.rs::restricted_pool_mana` (parser) fecham essa
/// costura pelo lado de EFEITO: a habilidade deixa de ser mana ability de
/// verdade (CR 605.1a — usa a pilha, pode ser respondida, o bot não a soma em
/// `collect_sources`) e vira ativada comum, mas o `Selector` que
/// `query::color_pool` avalia é o recorte real da carta — cardápio vazio
/// (nenhum terreno do oponente na mesa) continua produzindo mana nenhum, não
/// "qualquer cor". Pior regra, mesma cor; melhor que a carta não fazer nada.
#[test]
fn mana_que_o_oponente_poderia_produzir_vira_ativada_com_cardapio() {
    let out = compile_card(
        &card(
            "Exotic Orchard",
            "Land",
            "",
            "{T}: Add one mana of any color that a land an opponent controls could produce.",
        ),
        0,
    );
    assert!(out.playable, "{:?}", out.reason);
    let Some(Ability::Activated(a)) = out.def.abilities.first() else {
        panic!("esperava ativada comum (CR 605.1a), veio {:?}", out.def.abilities)
    };
    assert!(matches!(
        a.effect,
        mtg_core::ir::Effect::AddManaRestricted {
            pool: mtg_core::ir::ColorPool::CouldProduce(_),
            ..
        }
    ));
}

/// Gamble: depois de "put that card into your hand" sobra uma oração que não
/// é cláusula de busca — "discard a card at random" é efeito à parte, de
/// sujeito jogador. Antes o segmento desconhecido reprovava a frase inteira;
/// agora `search_library` tenta compilá-lo como frase solta e o sequencia
/// depois da busca. (24/08/2026)
#[test]
fn busca_seguida_de_oracao_solta_vira_sequencia() {
    let out = compile_card(
        &card(
            "Gamble",
            "Sorcery",
            "{R}",
            "Search your library for a card, put that card into your hand, \
             discard a card at random, then shuffle.",
        ),
        0,
    );
    assert!(out.playable, "{:?}", out.reason);
    let Some(Effect::Sequence(steps)) = &out.def.spell_effect else {
        panic!("esperava Sequence, veio {:?}", out.def.spell_effect)
    };
    assert!(
        matches!(steps.as_slice(), [Effect::SearchLibrary { .. }, Effect::Discard { random: true, .. }, Effect::ShuffleLibrary { .. }]),
        "esperava busca, descarte aleatório e embaralhamento nesta ordem, veio {steps:?}"
    );
}

/// "their library" pertence a outro jogador: o segmento sobrando não pode
/// assumir "you" implícito, então continua reprovando como antes.
#[test]
fn oracao_solta_apos_busca_de_terceiro_continua_fora() {
    let out = compile_card(
        &card(
            "Busca de Outro Dono",
            "Sorcery",
            "{2}",
            "Target opponent searches their library for a card, puts that card into \
             their hand, discards a card at random, then shuffles.",
        ),
        0,
    );
    assert!(!out.playable, "dono 'their' não pode herdar sujeito 'you' implícito");
}

/// O supertipo escrito uma vez vale para cada alternativa da lista; sem
/// distribuí-lo a busca aceitaria uma Montanha não-básica.
#[test]
fn buscar_basico_de_tipos_listados_distribui_o_supertipo() {
    let out = compile_card(
        &card(
            "Jeskai Monument",
            "Artifact",
            "{3}",
            "When this artifact enters, search your library for a basic Island, Mountain, or Plains card, reveal it, put it into your hand, then shuffle.",
        ),
        0,
    );
    assert!(out.playable, "{:?}", out.reason);
    let Some(Ability::Triggered(tr)) = out.def.abilities.first() else {
        panic!("esperava gatilho, veio {:?}", out.def.abilities)
    };
    let Effect::Sequence(steps) = &tr.effect else {
        panic!("esperava sequência, veio {:?}", tr.effect)
    };
    let Effect::SearchLibrary { filter, .. } = &steps[0] else {
        panic!("esperava busca, veio {:?}", steps[0])
    };
    let basico_de = |sub: &str| {
        Filter::And(vec![
            Filter::HasSupertype(Supertype::Basic),
            Filter::HasSubtype(sub.to_string()),
        ])
    };
    assert_eq!(
        *filter,
        Filter::Or(vec![basico_de("Island"), basico_de("Mountain"), basico_de("Plains")])
    );
}

// -----------------------------------------------------------------------
// Lexico de seletor: dono, qualificador negado, anexado, conjuncao
// -----------------------------------------------------------------------

/// "Tap enchanted creature": na posicao de objeto, o que a aura encanta tem
/// referencia propria no IR. Sem ela a frase caia como objeto desconhecido.
#[test]
fn aura_tapa_o_que_encanta() {
    let c = card(
        "Waterknot",
        "Enchantment \u{2014} Aura",
        "{1}{U}{U}",
        "Enchant creature\nWhen Waterknot enters, tap enchanted creature.",
    );
    let out = compile_card(&c, 0);
    assert!(out.playable, "{:?}", out.reason);
    let gatilhos: Vec<_> = out.def.triggered().collect();
    assert_eq!(gatilhos[0].1.effect, Effect::Tap { target: ObjRef::Attached });
    assert!(gatilhos[0].1.targets.is_empty(), "o encantado nao e alvo escolhido");
}

/// "target creature an opponent controls with mana value 3 or less": o dono e
/// dito ANTES do qualificador, e o corte do " with " tem de deixar o sufixo de
/// dono ainda legivel.
#[test]
fn dono_antes_do_qualificador_e_reconhecido() {
    let c = card(
        "Baffling Test",
        "Instant",
        "{1}{W}",
        "Destroy target creature an opponent controls with mana value 3 or less.",
    );
    let out = compile_card(&c, 0);
    assert!(out.playable, "{:?}", out.reason);
    let TargetKind::Object(sel) = &out.def.spell_targets[0].kind else {
        panic!("esperava alvo de objeto, veio {:?}", out.def.spell_targets[0].kind)
    };
    assert_eq!(sel.owner_scope, Some(PlayerRef::Opponents));
    assert_eq!(
        sel.filter,
        Filter::And(vec![Filter::HasType(CardType::Creature), Filter::ManaValueAtMost(3)])
    );
}

/// "each creature without flying": o "without" e o "with" com a resposta
/// invertida, e o filtro tem de sair negado — nunca o conjunto todo.
#[test]
fn qualificador_negado_vira_filtro_negado() {
    let c = card(
        "Seismic Shudder",
        "Instant",
        "{1}{R}",
        "Seismic Shudder deals 1 damage to each creature without flying.",
    );
    let out = compile_card(&c, 0);
    assert!(out.playable, "{:?}", out.reason);
    let Some(Effect::DealDamage { target: ObjRef::All(sel), .. }) = &out.def.spell_effect else {
        panic!("esperava dano em conjunto, veio {:?}", out.def.spell_effect)
    };
    assert_eq!(
        sel.filter,
        Filter::And(vec![
            Filter::HasType(CardType::Creature),
            Filter::Not(Box::new(Filter::HasKeyword(Keyword::Flying))),
        ])
    );
}

/// "target player or planeswalker": jogador e permanente na mesma escolha.
#[test]
fn alvo_jogador_ou_planeswalker() {
    let c = card("Lava Spike", "Sorcery", "{R}", "Lava Spike deals 3 damage to target player or planeswalker.");
    let out = compile_card(&c, 0);
    assert!(out.playable, "{:?}", out.reason);
    let TargetKind::ObjectOrPlayer(sel, who) = &out.def.spell_targets[0].kind else {
        panic!("esperava objeto-ou-jogador, veio {:?}", out.def.spell_targets[0].kind)
    };
    assert_eq!(sel.filter, Filter::HasType(CardType::Planeswalker));
    assert_eq!(*who, PlayerRef::Each);
    assert_eq!(
        out.def.spell_effect,
        Some(Effect::DealDamage { amount: Value::Const(3), target: ObjRef::Target(0) })
    );
}

/// "all artifacts and enchantments": o "e" liga dois conjuntos, e acertar os
/// dois e acertar a uniao.
#[test]
fn conjuncao_de_tipos_vira_uniao() {
    let c = card("Purify", "Sorcery", "{3}{W}{W}", "Destroy all artifacts and enchantments.");
    let out = compile_card(&c, 0);
    assert!(out.playable, "{:?}", out.reason);
    let Some(Effect::Destroy { target: ObjRef::All(sel), .. }) = &out.def.spell_effect else {
        panic!("esperava destruicao em conjunto, veio {:?}", out.def.spell_effect)
    };
    assert_eq!(
        sel.filter,
        Filter::Or(vec![
            Filter::HasType(CardType::Artifact),
            Filter::HasType(CardType::Enchantment),
        ])
    );
}

/// ATUALIZADO (28/08/2026): quando este teste nasceu, o compilador não tinha
/// separador para " and " ligando duas orações completas — só existia o
/// separador de filtro (`selector::parse_conjunction`, que trata "and" como
/// união de tipos). A premissa era literal: aceitar esta frase SEM esse
/// separador só podia significar que o filtro tinha engolido a segunda
/// oração por engano, perdendo metade do texto — daí o nome do teste.
///
/// `effect::and_sequence` fechou exatamente essa lacuna: agora a frase separa
/// em DUAS orações com verbo próprio ("tap target creature ..." e "put three
/// stun counters on it"), a segunda retomando o alvo da primeira por "it" —
/// não uma leitura de filtro, e não perde nada do texto. A prova de que o
/// filtro continua sem engolir oração está no teste vizinho
/// `conjuncao_de_tipos_vira_uniao`, que `and_sequence` não altera (o lado
/// direito de "artifacts and enchantments" não tem verbo, então
/// `and_sequence` desiste e quem compila continua sendo o filtro).
#[test]
fn conjuncao_que_emenda_oracao_vira_duas_oracoes_com_and_sequence() {
    let c = card(
        "Tranquilize Test",
        "Instant",
        "{1}{U}",
        "Tap target creature an opponent controls and put three stun counters on it.",
    );
    let out = compile_card(&c, 0);
    assert!(out.playable, "{:?}", out.reason);
    assert_eq!(out.def.spell_targets.len(), 1, "as duas orações apontam para a MESMA criatura");
    assert_eq!(
        out.def.spell_effect,
        Some(Effect::Sequence(vec![
            Effect::Tap { target: ObjRef::Target(0) },
            Effect::AddCounters {
                target: ObjRef::Target(0),
                kind: CounterKind::Stun,
                count: Value::Const(3),
            },
        ]))
    );
}

// ---------------------------------------------------------------------------
// Custo adicional de lancamento (CR 601.2f)
// ---------------------------------------------------------------------------

/// O sacrificio vira parcela do CUSTO, e nao efeito: cobrado uma vez so.
#[test]
fn custo_adicional_de_sacrificio_entra_no_custo() {
    let c = card(
        "Altar's Reap",
        "Instant",
        "{1}{B}",
        "As an additional cost to cast this spell, sacrifice a creature.\nDraw two cards.",
    );
    let out = compile_card(&c, 0);
    assert!(out.playable, "{:?}", out.reason);
    assert_eq!(
        out.def.additional_cost(),
        Some(Cost::Sacrifice(1, Filter::HasType(CardType::Creature)))
    );
    assert_eq!(out.def.spell_effect, Some(Effect::DrawCards { player: PlayerRef::You, count: Value::Const(2) }));
}

/// "an artifact or creature": a disjuncao chega inteira ao filtro do custo.
#[test]
fn custo_adicional_aceita_disjuncao_de_tipos() {
    let c = card(
        "Costly Plunder",
        "Instant",
        "{1}{B}",
        "As an additional cost to cast this spell, sacrifice an artifact or creature.\nDraw two cards.",
    );
    let out = compile_card(&c, 0);
    assert!(out.playable, "{:?}", out.reason);
    assert_eq!(
        out.def.additional_cost(),
        Some(Cost::Sacrifice(
            1,
            Filter::Or(vec![
                Filter::HasType(CardType::Artifact),
                Filter::HasType(CardType::Creature),
            ])
        ))
    );
}

/// Exilio do cemiterio como custo, numa criatura: o custo adicional nao e
/// exclusividade de magica.
#[test]
fn custo_adicional_de_permanente_exila_do_cemiterio() {
    let mut c = creature("Stitched Drake", "3", "4", "As an additional cost to cast this spell, exile a creature card from your graveyard.\nFlying");
    c.type_line = Some("Creature \u{2014} Zombie Drake".to_string());
    let out = compile_card(&c, 0);
    assert!(out.playable, "{:?}", out.reason);
    assert_eq!(
        out.def.additional_cost(),
        Some(Cost::ExileFromGraveyard(1, Filter::HasType(CardType::Creature)))
    );
}

/// O custo opcional ("you may") e outra regra: aceitar como obrigatorio faria a
/// carta cobrar o que ela deixa escolher.
#[test]
fn custo_adicional_opcional_continua_fora() {
    let c = card(
        "Rite of the Dragoncaller",
        "Sorcery",
        "{2}{R}",
        "As an additional cost to cast this spell, you may reveal a Dragon card from your hand.\nDraw a card.",
    );
    let out = compile_card(&c, 0);
    assert!(!out.playable, "custo opcional nao pode virar custo obrigatorio");
}

/// Virar a fonte nao e pagavel por magica: quando o custo e pago ela esta na
/// pilha, e o motor viraria o objeto errado.
#[test]
fn custo_adicional_que_vira_a_fonte_continua_fora() {
    let c = card(
        "Tap Test",
        "Instant",
        "{U}",
        "As an additional cost to cast this spell, {T}.\nDraw a card.",
    );
    let out = compile_card(&c, 0);
    assert!(!out.playable, "{{T}} como custo de magica nao tem fonte no campo");
}

// ---------------------------------------------------------------------------
// P/T caracteristico (CR 208.2)
// ---------------------------------------------------------------------------

/// "*/*" com a habilidade que o define: camada 7a, os dois lados iguais.
#[test]
fn pt_caracteristico_define_os_dois_lados() {
    let c = creature(
        "Master of Etherium",
        "*",
        "*",
        "Master of Etherium's power and toughness are each equal to the number of artifacts you control.",
    );
    let out = compile_card(&c, 0);
    assert!(out.playable, "{:?}", out.reason);
    let contagem = Value::Count(Selector {
        zone: ZoneScope::Battlefield,
        filter: Filter::HasType(CardType::Artifact),
        owner_scope: Some(PlayerRef::You),
        max: None,
    });
    let Some(Ability::Static(s)) = out.def.abilities.first() else {
        panic!("esperava estatica, veio {:?}", out.def.abilities)
    };
    assert_eq!(s.modification, StaticMod::CharacteristicPT(contagem.clone(), contagem));
    // O numero impresso e irrelevante: a camada 7a sobrescreve os dois lados.
    assert_eq!(out.def.power, Some(0));
    assert_eq!(out.def.toughness, Some(0));
}

/// "*/4": so o poder e variavel, e a resistencia continua sendo a impressa.
#[test]
fn pt_caracteristico_com_um_lado_impresso() {
    let c = creature(
        "Serpent of the Endless Sea",
        "*",
        "4",
        "Serpent of the Endless Sea's power is equal to the number of Islands you control.",
    );
    let out = compile_card(&c, 0);
    assert!(out.playable, "{:?}", out.reason);
    let Some(Ability::Static(s)) = out.def.abilities.first() else {
        panic!("esperava estatica, veio {:?}", out.def.abilities)
    };
    let StaticMod::CharacteristicPT(_, toughness) = &s.modification else {
        panic!("esperava P/T caracteristico, veio {:?}", s.modification)
    };
    assert_eq!(*toughness, Value::Const(4));
}

/// "that number plus 1": a resistencia e a MESMA contagem somada de um, e nao
/// uma contagem propria — duas leituras poderiam divergir entre si.
#[test]
fn pt_caracteristico_soma_um_na_resistencia() {
    let c = creature(
        "Mortivore",
        "*",
        "*",
        "Mortivore's power is equal to the number of creature cards in all graveyards and its toughness is equal to that number plus 1.",
    );
    let out = compile_card(&c, 0);
    assert!(out.playable, "{:?}", out.reason);
    let contagem = Value::Count(Selector {
        zone: ZoneScope::Graveyard,
        filter: Filter::HasType(CardType::Creature),
        owner_scope: None,
        max: None,
    });
    let Some(Ability::Static(s)) = out.def.abilities.first() else {
        panic!("esperava estatica, veio {:?}", out.def.abilities)
    };
    assert_eq!(
        s.modification,
        StaticMod::CharacteristicPT(
            contagem.clone(),
            Value::Add(Box::new(contagem), Box::new(Value::Const(1)))
        )
    );
}

/// "*" sem a habilidade que o define continua reprovando: aceitar daria uma
/// criatura 0/0 que morre ao entrar.
#[test]
fn pt_variavel_sem_definicao_continua_fora() {
    let c = creature("Sem Definicao", "*", "*", "Flying");
    let out = compile_card(&c, 0);
    assert!(!out.playable, "P/T variavel sem definicao no texto nao pode entrar");
}

/// Contagem que o seletor nao descreve reprova a carta inteira, em vez de
/// contar outra coisa.
#[test]
fn pt_caracteristico_com_contagem_desconhecida_reprova() {
    let c = creature(
        "Ancient Ooze",
        "*",
        "*",
        "Ancient Ooze's power and toughness are each equal to the total mana value of other creatures you control.",
    );
    let out = compile_card(&c, 0);
    assert!(!out.playable, "contagem fora do IR nao pode virar carta jogavel");
}

/// "instant" e "sorcery" são tipo de carta como qualquer outro; faltavam no
/// léxico só porque nenhum deles aparece no campo de batalha.
#[test]
fn alvo_de_cemiterio_aceita_instantanea_ou_feiticaria() {
    let out = compile_card(
        &card(
            "Relearn",
            "Sorcery",
            "{1}{U}{U}",
            "Return target instant or sorcery card from your graveyard to your hand.",
        ),
        0,
    );
    assert!(out.playable, "{:?}", out.reason);
    assert_eq!(out.def.spell_effect, Some(Effect::ReturnToHand { target: ObjRef::Target(0) }));
    let TargetKind::Object(sel) = &out.def.spell_targets[0].kind else {
        panic!("esperava alvo de objeto, veio {:?}", out.def.spell_targets[0].kind);
    };
    assert_eq!(sel.zone, ZoneScope::Graveyard);
    assert_eq!(
        sel.filter,
        Filter::Or(vec![
            Filter::HasType(CardType::Instant),
            Filter::HasType(CardType::Sorcery),
        ])
    );
}

/// "attacking or blocking creature" diz o substantivo uma vez só. Sem repor o
/// substantivo na primeira parcela ela é adjetivo solto e não filtra nada.
#[test]
fn disjuncao_de_adjetivos_herda_o_substantivo_do_fim() {
    let out = compile_card(
        &card(
            "Steer Clear",
            "Instant",
            "{1}{R}",
            "Steer Clear deals 2 damage to target attacking or blocking creature.",
        ),
        0,
    );
    assert!(out.playable, "{:?}", out.reason);
    let TargetKind::Object(sel) = &out.def.spell_targets[0].kind else {
        panic!("esperava alvo de objeto, veio {:?}", out.def.spell_targets[0].kind);
    };
    assert_eq!(
        sel.filter,
        Filter::Or(vec![
            Filter::And(vec![Filter::Attacking, Filter::HasType(CardType::Creature)]),
            Filter::And(vec![Filter::Blocking, Filter::HasType(CardType::Creature)]),
        ])
    );
}

/// "It gains ..." depois de "target creature" é o mesmo alvo, não a fonte.
#[test]
fn pronome_retoma_o_alvo_da_frase_anterior() {
    let out = compile_card(
        &card(
            "Spectacular Tactics",
            "Instant",
            "{1}{W}",
            "Put a +1/+1 counter on target creature. It gains hexproof until end of turn.",
        ),
        0,
    );
    assert!(out.playable, "{:?}", out.reason);
    assert_eq!(out.def.spell_targets.len(), 1, "um alvo só: {:?}", out.def.spell_targets);
    assert_eq!(
        out.def.spell_effect,
        Some(Effect::Sequence(vec![
            Effect::AddCounters {
                target: ObjRef::Target(0),
                kind: CounterKind::PlusOnePlusOne,
                count: Value::c(1),
            },
            Effect::GrantKeywords {
                target: ObjRef::Target(0),
                keywords: vec![Keyword::Hexproof],
                duration: Duration::EndOfTurn,
            },
        ]))
    );
}

/// **Reescrito em 21/08/2026.** Afirmava que o pronome de gatilho sem alvo
/// antes continuava reprovando, porque "adivinhar entre a fonte e o objeto do
/// gatilho trocaria a carta por outra". Deixou de haver adivinhação: o corpo
/// do gatilho passou a receber o objeto do evento como antecedente declarado,
/// e `ObjRef::TriggerObject` é justamente o que o motor resolve em
/// `engine/query.rs`. A regra de "só olhar para trás" continua valendo e virou
/// o teste seguinte.
#[test]
fn pronome_de_gatilho_retoma_o_objeto_do_evento() {
    let out = compile_card(
        &creature(
            "Somberwald Alpha",
            "3",
            "3",
            "Whenever a creature you control becomes blocked, it gets +1/+1 until end of turn.",
        ),
        0,
    );
    assert!(out.playable, "o objeto do gatilho é antecedente do pronome: {:?}", out.reason);
    let Some(Ability::Triggered(t)) = out.def.abilities.first() else {
        panic!("esperava habilidade disparada: {:?}", out.def.abilities)
    };
    assert_eq!(
        t.effect,
        Effect::ModifyPT {
            target: ObjRef::TriggerObject,
            power: Value::c(1),
            toughness: Value::c(1),
            duration: Duration::EndOfTurn,
        }
    );
}

/// O demonstrativo exige o substantivo do antecedente, e o objeto do evento o
/// declara: "a creature you control" diz "creature", então "that creature"
/// retoma.
#[test]
fn demonstrativo_de_gatilho_exige_o_substantivo_do_evento() {
    let out = compile_card(
        &creature(
            "Battlegrace Angel",
            "4",
            "4",
            "Whenever a creature you control attacks alone, that creature gets +1/+1 until end of turn.",
        ),
        0,
    );
    assert!(out.playable, "'that creature' retoma o que atacou: {:?}", out.reason);
    let Some(Ability::Triggered(t)) = out.def.abilities.first() else {
        panic!("esperava habilidade disparada: {:?}", out.def.abilities)
    };
    assert_eq!(
        t.effect,
        Effect::ModifyPT {
            target: ObjRef::TriggerObject,
            power: Value::c(1),
            toughness: Value::c(1),
            duration: Duration::EndOfTurn,
        }
    );
}

/// Subtipo de mágica no gatilho de conjuração. O motor já filtra objeto de
/// pilha por subtipo (`Filter::HasSubtype` em `engine/query.rs`), então o que
/// faltava era só o léxico reconhecer "Arcane" ao lado de "Spirit".
#[test]
fn gatilho_de_conjuracao_aceita_subtipo_de_magica() {
    let out = compile_card(
        &creature(
            "Kami of the Hunt",
            "3",
            "3",
            "Whenever you cast a Spirit or Arcane spell, this creature gets +1/+1 until end of turn.",
        ),
        0,
    );
    assert!(out.playable, "subtipo de mágica no gatilho: {:?}", out.reason);
    let Some(Ability::Triggered(t)) = out.def.abilities.first() else {
        panic!("esperava habilidade disparada: {:?}", out.def.abilities)
    };
    let TriggerCondition::SpellCast(sel) = &t.trigger else {
        panic!("esperava gatilho de conjuração: {:?}", t.trigger)
    };
    assert_eq!(sel.zone, ZoneScope::Stack);
    assert_eq!(
        sel.filter,
        Filter::Or(vec![
            Filter::HasSubtype("Spirit".to_string()),
            Filter::HasSubtype("Arcane".to_string()),
        ])
    );
}

/// Gatilho de ganho de vida não entrega objeto nenhum — o motor manda
/// `trigger_object: None` em `engine/triggers.rs` —, então o pronome fica sem
/// antecedente e a carta tem de continuar de fora. Aceitá-la seria imprimir
/// uma carta que exila o nada na hora de resolver.
#[test]
fn gatilho_sem_objeto_nao_da_antecedente_ao_pronome() {
    let out = compile_card(
        &creature("Sanguessuga Sem Sujeito", "2", "2", "Whenever you gain life, exile it."),
        0,
    );
    assert!(!out.playable, "evento sem objeto não pode virar antecedente: {:?}", out.def);
}

/// A oração relativa restringe o conjunto que veio antes dela. Cortada tarde,
/// o "or" do fim engoliria a cabeça do sintagma.
#[test]
fn oracao_relativa_restringe_o_sintagma_da_cabeca() {
    let out = compile_card(
        &card(
            "Wolf Hunt",
            "Instant",
            "{R}",
            "Wolf Hunt deals 3 damage to target creature that's a Wolf or a Werewolf.",
        ),
        0,
    );
    assert!(out.playable, "{:?}", out.reason);
    let TargetKind::Object(sel) = &out.def.spell_targets[0].kind else {
        panic!("esperava alvo de objeto, veio {:?}", out.def.spell_targets[0].kind);
    };
    assert_eq!(
        sel.filter,
        Filter::And(vec![
            Filter::HasType(CardType::Creature),
            Filter::Or(vec![
                Filter::HasSubtype("Wolf".to_string()),
                Filter::HasSubtype("Werewolf".to_string()),
            ]),
        ])
    );
}

// ---------------------------------------------------------------------------
// "~ entra virado a menos que ..." e o corte por ", then"
// ---------------------------------------------------------------------------

fn condicao_de_entrada(out: &super::Compiled) -> Condition {
    let Some(Ability::Replacement(r)) = out.def.abilities.first() else {
        panic!("esperava substituição, veio {:?}", out.def.abilities);
    };
    let ReplacementEvent::EntersTappedUnless(condition) = &r.event else {
        panic!("esperava EntersTappedUnless, veio {:?}", r.event);
    };
    condition.clone()
}

/// A *check land*: o sintagma tem " or " e não é comparação. Ler o " or " como
/// conectivo de contagem daria um terreno que entra virado na hora errada.
#[test]
fn check_land_pergunta_por_dois_subtipos() {
    let out = compile_card(
        &card(
            "Glacial Fortress",
            "Land",
            "",
            "This land enters tapped unless you control a Plains or an Island.\n{T}: Add {W} or {U}.",
        ),
        0,
    );
    assert!(out.playable, "{:?}", out.reason);
    assert_eq!(
        condicao_de_entrada(&out),
        Condition::Compare(
            Value::Count(Selector {
                zone: ZoneScope::Battlefield,
                filter: Filter::Or(vec![
                    Filter::HasSubtype("Plains".to_string()),
                    Filter::HasSubtype("Island".to_string()),
                ]),
                owner_scope: Some(PlayerRef::You),
                max: None,
            }),
            Cmp::Ge,
            Value::Const(1),
        )
    );
    assert!(matches!(out.def.abilities[1], Ability::Mana(_)));
}

/// A *fast land* conta para baixo, e conta só os **outros** terrenos: o próprio
/// já está na lista da zona quando a substituição roda.
#[test]
fn fast_land_conta_outros_terrenos_para_baixo() {
    let out = compile_card(
        &card(
            "Seachrome Coast",
            "Land",
            "",
            "This land enters tapped unless you control two or fewer other lands.\n{T}: Add {W} or {U}.",
        ),
        0,
    );
    assert!(out.playable, "{:?}", out.reason);
    assert_eq!(
        condicao_de_entrada(&out),
        Condition::Compare(
            Value::Count(Selector {
                zone: ZoneScope::Battlefield,
                filter: Filter::And(vec![Filter::IsOther, Filter::HasType(CardType::Land)]),
                owner_scope: Some(PlayerRef::You),
                max: None,
            }),
            Cmp::Le,
            Value::Const(2),
        )
    );
}

#[test]
fn entrada_condicional_pode_perguntar_pelo_campo_do_oponente() {
    let out = compile_card(
        &card(
            "Turbulent Fen",
            "Land",
            "",
            "This land enters tapped unless your opponents control eight or more lands.\n{T}: Add {B} or {G}.",
        ),
        0,
    );
    assert!(out.playable, "{:?}", out.reason);
    let Condition::Compare(Value::Count(sel), cmp, n) = condicao_de_entrada(&out) else {
        panic!("esperava comparação de contagem");
    };
    assert_eq!(sel.owner_scope, Some(PlayerRef::Opponents));
    assert_eq!((cmp, n), (Cmp::Ge, Value::Const(8)));
}

/// Vida de "um jogador qualquer" não é `Condition`, e aproximar daria outra
/// carta. Enquanto o IR não a escrever, a carta fica de fora.
#[test]
fn entrada_condicional_por_vida_continua_fora() {
    let out = compile_card(
        &card(
            "Abandoned Campground",
            "Land",
            "",
            "This land enters tapped unless a player has 13 or less life.\n{T}: Add {W} or {U}.",
        ),
        0,
    );
    assert!(!out.playable, "vida de jogador qualquer ainda não é condição");
}

#[test]
fn compra_e_descarte_na_mesma_frase_viram_sequencia() {
    let out = compile_card(
        &card("Faithless Looting", "Sorcery", "{R}", "Draw two cards, then discard two cards."),
        0,
    );
    assert!(out.playable, "{:?}", out.reason);
    assert_eq!(
        out.def.spell_effect,
        Some(Effect::Sequence(vec![
            Effect::DrawCards { count: Value::Const(2), player: PlayerRef::You },
            Effect::Discard {
                count: Value::Const(2),
                player: PlayerRef::You,
                filter: Filter::Any,
                random: false,
            },
        ]))
    );
}

/// O sujeito dito uma vez vale para as duas orações. Solta, a segunda viraria
/// imperativo e faria o **controlador** descartar — outra carta.
///
/// `effect_player::split_player_clauses` (25/08/2026) é quem preserva isto:
/// "draws two cards, then discards two cards" vira duas cláusulas do MESMO
/// `PlayerRef::Target(0)`, nunca uma frase solta que cairia em `You` por
/// imperativo. Antes desta capacidade a carta era barrada de propósito —
/// falso negativo era mais seguro que sujeito errado.
#[test]
fn sujeito_herdado_na_segunda_oracao_e_mantido() {
    let out = compile_card(
        &card(
            "Tutelagem",
            "Sorcery",
            "{1}{U}",
            "Target player draws two cards, then discards two cards.",
        ),
        0,
    );
    assert!(out.playable, "{:?}", out.reason);
    assert_eq!(
        out.def.spell_effect,
        Some(Effect::Sequence(vec![
            Effect::DrawCards { count: Value::Const(2), player: PlayerRef::Target(0) },
            Effect::Discard {
                count: Value::Const(2),
                player: PlayerRef::Target(0),
                filter: Filter::Any,
                random: false,
            },
        ]))
    );
}

/// O corte por ", then" não pode roubar a frase de busca, que já tem dono e
/// trata o "then shuffle" por dentro.
#[test]
fn busca_com_then_shuffle_continua_inteira() {
    let out = compile_card(
        &card(
            "Rampant Growth",
            "Sorcery",
            "{1}{G}",
            "Search your library for a basic land card, put it onto the battlefield tapped, then shuffle.",
        ),
        0,
    );
    assert!(out.playable, "{:?}", out.reason);
    // Quem compila é a família de busca, que trata o "then shuffle" por dentro:
    // o corte devolveu a frase porque "shuffle" sozinho não é oração conhecida.
    let Some(Effect::Sequence(parts)) = &out.def.spell_effect else {
        panic!("esperava busca com embaralhamento, veio {:?}", out.def.spell_effect);
    };
    assert!(
        matches!(parts.first(), Some(Effect::SearchLibrary { dest: SearchDest::Battlefield { tapped: true }, .. })),
        "a cláusula 'onto the battlefield tapped' não pode se perder: {parts:?}"
    );
}


// ---------------------------------------------------------------------------
// Mana como efeito e vida com quantidade dinâmica (21/08/2026)
// ---------------------------------------------------------------------------

/// Ritual: o mana é efeito da mágica, não habilidade de mana.
#[test]
fn mana_de_magica_vai_para_a_reserva() {
    let out = compile_card(&card("Seismic Rite", "Instant", "{1}{R}", "Add {R}{R}."), 0);
    assert!(out.playable, "{:?}", out.reason);
    assert_eq!(
        out.def.spell_effect,
        Some(Effect::AddMana {
            symbols: vec![
                ManaSymbol::Colored(Color::Red),
                ManaSymbol::Colored(Color::Red),
            ],
            player: PlayerRef::You,
        })
    );
}

/// "Add one mana of any color" fora de habilidade de mana: a cor é escolha de
/// quem resolve, e por isso o IR guarda contagem, não símbolo.
#[test]
fn qualquer_cor_como_efeito_e_escolha_na_resolucao() {
    let out = compile_card(
        &creature("Outcaster", "3", "3", "When this creature enters, add one mana of any color."),
        0,
    );
    assert!(out.playable, "{:?}", out.reason);
    let Some(Ability::Triggered(t)) = out.def.abilities.first() else {
        panic!("esperava gatilho, veio {:?}", out.def.abilities);
    };
    assert_eq!(
        t.effect,
        Effect::AddManaAnyColor { count: Value::Const(1), player: PlayerRef::You }
    );
}

/// "{T}: Add {G}" continua sendo habilidade de MANA. O reconhecedor de efeito
/// não pode roubá-la: mana na pilha não paga custo (CR 605.1a).
#[test]
fn habilidade_de_mana_nao_vira_efeito_de_ativada() {
    let out = compile_card(&card("Forest Mock", "Land", "", "{T}: Add {G}."), 0);
    assert!(out.playable, "{:?}", out.reason);
    assert!(
        matches!(out.def.abilities.first(), Some(Ability::Mana(_))),
        "esperava habilidade de mana, veio {:?}",
        out.def.abilities
    );
}

/// "Add two mana of any one color" fica de fora de propósito: as duas são da
/// MESMA cor, e `AddManaAnyColor` escolheria uma cor por mana.
#[test]
fn duas_da_mesma_cor_nao_viram_duas_escolhas_livres() {
    let out = compile_card(
        &card("Ritual Mock", "Sorcery", "{G}", "Add two mana of any one color."),
        0,
    );
    assert!(!out.playable, "mana de cor única em quantidade ainda não é expressável");
}

/// "N life for each <conjunto>" é multiplicação, não soma escrita por extenso.
#[test]
fn vida_por_cada_multiplica_a_contagem() {
    let out = compile_card(
        &card(
            "Tribute Mock",
            "Sorcery",
            "{2}{W}",
            "You gain 2 life for each creature you control.",
        ),
        0,
    );
    assert!(out.playable, "{:?}", out.reason);
    let Some(Effect::GainLife { amount, .. }) = &out.def.spell_effect else {
        panic!("esperava ganho de vida, veio {:?}", out.def.spell_effect);
    };
    let Value::Mul(a, b) = amount else {
        panic!("esperava multiplicação, veio {amount:?}");
    };
    assert_eq!(**a, Value::Const(2));
    assert!(matches!(**b, Value::Count(_)), "esperava contagem, veio {b:?}");
}

/// Com o fator 1 a multiplicação é a própria contagem: guardar `1 * n` daria
/// duas IR diferentes para a mesma carta e quebraria comparação de fixture.
#[test]
fn uma_vida_por_cada_e_a_contagem_crua() {
    let out = compile_card(
        &card("Wellwish Mock", "Sorcery", "{G}", "You gain 1 life for each Elf you control."),
        0,
    );
    assert!(out.playable, "{:?}", out.reason);
    assert!(
        matches!(&out.def.spell_effect, Some(Effect::GainLife { amount: Value::Count(_), .. })),
        "veio {:?}",
        out.def.spell_effect
    );
}

/// "gain control of ..." entra pelo mesmo verbo "gain " e não pode ser lida
/// como vida — o reconhecedor tem de devolver a frase para o próximo.
#[test]
fn ganhar_controle_nao_e_ganhar_vida() {
    let out = compile_card(
        &card("Control Mock", "Sorcery", "{2}{U}", "You gain control of target creature."),
        0,
    );
    assert!(
        !matches!(out.def.spell_effect, Some(Effect::GainLife { .. })),
        "'gain control' virou ganho de vida: {:?}",
        out.def.spell_effect
    );
}

/// "Its controller" e anafora: aponta para o alvo que a frase anterior
/// escolheu, nao para o controlador da magica.
#[test]
fn seu_controlador_retoma_o_alvo_da_frase_anterior() {
    let out = compile_card(
        &card(
            "Snag Mock",
            "Instant",
            "{U}",
            "Destroy target creature. Its controller loses 1 life.",
        ),
        0,
    );
    assert!(out.playable, "{:?}", out.reason);
    let Some(Effect::Sequence(parts)) = &out.def.spell_effect else {
        panic!("esperava duas oracoes, veio {:?}", out.def.spell_effect);
    };
    let Some(Effect::LoseLife { player, .. }) = parts.get(1) else {
        panic!("esperava perda de vida, veio {parts:?}");
    };
    assert_eq!(*player, PlayerRef::ControllerOf(Box::new(ObjRef::Target(0))));
}

/// Pronome sem antecedente nao vira o controlador por omissao: "that player"
/// numa frase solta faria OUTRA carta, e a carta tem de reprovar.
#[test]
fn aquele_jogador_sem_antecedente_nao_vira_voce() {
    let out = compile_card(&card("Solto Mock", "Sorcery", "{B}", "That player discards a card."), 0);
    assert!(!out.playable, "anafora sem antecedente nao pode virar 'voce'");
}

// ---------------------------------------------------------------------------
// "~ can't be blocked" (24/08/2026) — CR 509.1b, evasão estática.
// ---------------------------------------------------------------------------

/// Phantom Warrior: forma absoluta, sem exceção nenhuma.
#[test]
fn cant_be_blocked_absoluto() {
    let out = compile_card(&creature("Phantom Warrior", "2", "2", "This creature can't be blocked."), 0);
    assert!(out.playable, "{:?}", out.reason);
    let Some(Ability::Static(st)) = out.def.abilities.first() else {
        panic!("esperava estática, veio {:?}", out.def.abilities)
    };
    assert_eq!(st.modification, StaticMod::CantBeBlocked);
}

/// Steel Leaf Champion: "by creatures with power N or less" é a NEGAÇÃO do
/// qualificador — quem bloqueia é quem NÃO casa com ele.
#[test]
fn cant_be_blocked_by_power_vira_negacao() {
    let out = compile_card(
        &creature(
            "Steel Leaf Champion",
            "5",
            "4",
            "This creature can't be blocked by creatures with power 2 or less.",
        ),
        0,
    );
    assert!(out.playable, "{:?}", out.reason);
    let Some(Ability::Static(st)) = out.def.abilities.first() else {
        panic!("esperava estática, veio {:?}", out.def.abilities)
    };
    assert_eq!(
        st.modification,
        StaticMod::CantBeBlockedExceptBy(Filter::Not(Box::new(Filter::PowerAtMost(2))))
    );
}

/// Treetop Scout: "except by creatures with X" é o filtro DIRETO, sem negar.
#[test]
fn cant_be_blocked_except_by_flying() {
    let out = compile_card(
        &creature(
            "Treetop Scout",
            "3",
            "3",
            "This creature can't be blocked except by creatures with flying.",
        ),
        0,
    );
    assert!(out.playable, "{:?}", out.reason);
    let Some(Ability::Static(st)) = out.def.abilities.first() else {
        panic!("esperava estática, veio {:?}", out.def.abilities)
    };
    assert_eq!(
        st.modification,
        StaticMod::CantBeBlockedExceptBy(Filter::HasKeyword(Keyword::Flying))
    );
}

/// Elven Riders: "Walls and/or creatures with flying" é um "ou" entre DOIS
/// substantivos, não o qualificador de um só — a árvore certa é
/// `Or(Wall, Flying)`, nunca `And(Or(Wall, Creature), Flying)`.
#[test]
fn cant_be_blocked_except_by_and_or_disjuncao() {
    let out = compile_card(
        &creature(
            "Elven Riders",
            "3",
            "3",
            "This creature can't be blocked except by Walls and/or creatures with flying.",
        ),
        0,
    );
    assert!(out.playable, "{:?}", out.reason);
    let Some(Ability::Static(st)) = out.def.abilities.first() else {
        panic!("esperava estática, veio {:?}", out.def.abilities)
    };
    assert_eq!(
        st.modification,
        StaticMod::CantBeBlockedExceptBy(Filter::Or(vec![
            Filter::HasSubtype("Wall".to_string()),
            Filter::HasKeyword(Keyword::Flying),
        ]))
    );
}

/// Sacred Knight: "black and/or red creatures" empresta o substantivo
/// "creatures" pra parcela "black", que sozinha não é sintagma.
#[test]
fn cant_be_blocked_by_and_or_cor_sem_substantivo_repetido() {
    let out = compile_card(
        &creature(
            "Sacred Knight",
            "3",
            "3",
            "This creature can't be blocked by black and/or red creatures.",
        ),
        0,
    );
    assert!(out.playable, "{:?}", out.reason);
    let Some(Ability::Static(st)) = out.def.abilities.first() else {
        panic!("esperava estática, veio {:?}", out.def.abilities)
    };
    assert_eq!(
        st.modification,
        StaticMod::CantBeBlockedExceptBy(Filter::Not(Box::new(Filter::Or(vec![
            Filter::HasColor(Color::Black),
            Filter::HasColor(Color::Red),
        ]))))
    );
}

/// Norwood Riders: "can't be blocked by more than one creature" é restrição de
/// QUANTIDADE de bloqueadores, não de filtro sobre quem bloqueia — é o oposto
/// de Ameaçar, que exige pelo menos dois.
///
/// Este teste já foi o inverso, e a premissa de então era "o motor não tem essa
/// construção". Tem, desde que `Keyword::CantBeBlockedByMoreThanOne` passou a
/// ser imposta em `engine::combat` (`single_blocker_ok`, chamada tanto em
/// `legalize_block` quanto em `validate_block_assignment`). A prova de que a
/// regra corre em partida, e não só que o texto vira IR, mora em
/// `crates/mtg-core/tests/interactions_block_restrictions.rs`.
#[test]
fn cant_be_blocked_by_quantidade_vira_palavra_chave() {
    let out = compile_card(
        &creature(
            "Norwood Riders",
            "3",
            "3",
            "This creature can't be blocked by more than one creature.",
        ),
        0,
    );
    assert!(out.playable, "motivo: {:?}", out.reason);
    assert_eq!(
        out.def.abilities,
        vec![Ability::Keyword(Keyword::CantBeBlockedByMoreThanOne)],
        "a restrição de quantidade não pode virar um \"can't be blocked\" absoluto"
    );
}

// ---------------------------------------------------------------------------
// "Prevent all [combat/noncombat] damage that would be dealt to X" (24/08/2026)
// — CR 615, sabor "(a)": escudo TOTAL e CONTÍNUO. `StaticMod::PreventAllDamage`
// já existia em `ir.rs` sem regra de parser nenhuma que o emitisse — zero
// cartas do catálogo o usavam antes desta função. `PreventCombatDamage` e
// `PreventNoncombatDamage` são novos, para que "prevent all COMBAT damage"
// não barre dano de mágica (ver `DamageKindScope`, já usado pelo
// multiplicador de dano em `engine/damage.rs::multiply`).
// ---------------------------------------------------------------------------

/// Bubble Matrix: sem escopo de combate, sem fonte — o caso mais largo da
/// família.
#[test]
fn bubble_matrix_previne_todo_dano_as_criaturas() {
    let out = compile_card(
        &card(
            "Bubble Matrix",
            "Artifact",
            "{5}",
            "Prevent all damage that would be dealt to creatures.",
        ),
        0,
    );
    assert!(out.playable, "{:?}", out.reason);
    let Some(Ability::Static(st)) = out.def.abilities.first() else {
        panic!("esperava estática, veio {:?}", out.def.abilities)
    };
    assert_eq!(st.modification, StaticMod::PreventAllDamage);
}

/// Cho-Manno, Revolutionary: a carta fala do próprio nome, que `text.rs` já
/// normaliza para `~` antes de qualquer reconhecedor rodar.
#[test]
fn cho_manno_previne_todo_dano_a_si_mesmo() {
    let out = compile_card(
        &creature(
            "Cho-Manno, Revolutionary",
            "2",
            "4",
            "Prevent all damage that would be dealt to Cho-Manno.",
        ),
        0,
    );
    assert!(out.playable, "{:?}", out.reason);
    let Some(Ability::Static(st)) = out.def.abilities.first() else {
        panic!("esperava estática, veio {:?}", out.def.abilities)
    };
    assert_eq!(st.modification, StaticMod::PreventAllDamage);
    assert_eq!(st.affects.filter, Filter::IsSelf);
}

/// Everdawn Champion: só dano de COMBATE — dano de mágica não pode ser
/// barrado por esta estática (é o que distingue `PreventCombatDamage` de
/// `PreventAllDamage`, e o que `DamageKindScope` já separa no multiplicador).
#[test]
fn everdawn_champion_previne_so_dano_de_combate() {
    let out = compile_card(
        &creature(
            "Everdawn Champion",
            "3",
            "4",
            "Prevent all combat damage that would be dealt to this creature.",
        ),
        0,
    );
    assert!(out.playable, "{:?}", out.reason);
    let Some(Ability::Static(st)) = out.def.abilities.first() else {
        panic!("esperava estática, veio {:?}", out.def.abilities)
    };
    assert_eq!(st.modification, StaticMod::PreventCombatDamage);
    assert_eq!(st.affects.filter, Filter::IsSelf);
}

/// Mark of Asylum: só dano FORA de combate.
#[test]
fn mark_of_asylum_previne_so_dano_fora_de_combate() {
    let out = compile_card(
        &card(
            "Mark of Asylum",
            "Enchantment",
            "{2}{W}",
            "Prevent all noncombat damage that would be dealt to creatures you control.",
        ),
        0,
    );
    assert!(out.playable, "{:?}", out.reason);
    let Some(Ability::Static(st)) = out.def.abilities.first() else {
        panic!("esperava estática, veio {:?}", out.def.abilities)
    };
    assert_eq!(st.modification, StaticMod::PreventNoncombatDamage);
}

/// Emmara Tandris: o sujeito não é `~` nem "creatures" puro — "creature
/// tokens you control" precisa do adjetivo "token" que `selector.rs` já lê
/// (`Filter::Token`), sem eu precisar mexer em `selector.rs`.
#[test]
fn emmara_tandris_previne_dano_as_fichas_de_criatura_que_controla() {
    let out = compile_card(
        &creature(
            "Emmara Tandris",
            "2",
            "4",
            "Prevent all damage that would be dealt to creature tokens you control.",
        ),
        0,
    );
    assert!(out.playable, "{:?}", out.reason);
    let Some(Ability::Static(st)) = out.def.abilities.first() else {
        panic!("esperava estática, veio {:?}", out.def.abilities)
    };
    assert_eq!(st.modification, StaticMod::PreventAllDamage);
}

/// Dolmen Gate: "attacking creatures you control" — outro adjetivo que
/// `selector.rs` já lê (`Filter::Attacking`).
#[test]
fn dolmen_gate_previne_dano_de_combate_as_atacantes_que_controla() {
    let out = compile_card(
        &card(
            "Dolmen Gate",
            "Artifact",
            "{3}",
            "Prevent all combat damage that would be dealt to attacking creatures you control.",
        ),
        0,
    );
    assert!(out.playable, "{:?}", out.reason);
    let Some(Ability::Static(st)) = out.def.abilities.first() else {
        panic!("esperava estática, veio {:?}", out.def.abilities)
    };
    assert_eq!(st.modification, StaticMod::PreventCombatDamage);
}

/// Argothian Treefolk: "by artifact sources" pede um filtro de FONTE que
/// `StaticMod::PreventAllDamage`/`Characteristics::prevent_all_damage` não
/// carregam — a característica é lida de quem RECEBE o dano, cega para quem
/// causou. Negativo deliberado: prova que o parser recusa em vez de emitir
/// uma estática que ignora silenciosamente a restrição de fonte (o que
/// preveniria dano de MAIS fontes do que a carta diz).
#[test]
fn argothian_treefolk_com_fonte_nao_compila() {
    let out = compile_card(
        &creature(
            "Argothian Treefolk",
            "2",
            "4",
            "Prevent all damage that would be dealt to this creature by artifact sources.",
        ),
        0,
    );
    assert!(
        !out.playable,
        "escopo de FONTE ainda não existe no motor — não devia compilar: {:?}",
        out.def.abilities
    );
}

/// Fog: "this turn" pede um efeito contínuo TEMPORÁRIO criado por um
/// instante, não uma estática impressa num permanente — `StaticAbility` dura
/// enquanto o permanente durar, nunca só até o fim do turno. Negativo
/// deliberado, pelo mesmo motivo do teste acima.
#[test]
fn fog_com_this_turn_nao_compila_como_estatica() {
    let out = compile_card(
        &card(
            "Fog",
            "Instant",
            "{G}",
            "Prevent all combat damage that would be dealt this turn.",
        ),
        0,
    );
    assert!(
        !out.playable,
        "\"this turn\" pede efeito temporário de mágica, que a estática não modela: {:?}",
        out.def.abilities
    );
}

/// Tormod's Crypt: "exile target player's graveyard" não fala de um
/// permanente, fala da zona inteira de um jogador escolhido como alvo. O
/// alvo é de JOGADOR (CR 115.1 — "target player" é alvo legal por si), e o
/// `owner_scope` do seletor de cemitério é o `PlayerRef::Target` que esse
/// alvo produz — não um `Filter` novo, porque cemitério não é permanente.
#[test]
fn tormods_crypt_exila_o_cemiterio_do_jogador_alvo() {
    let c = card(
        "Tormod's Crypt",
        "Artifact",
        "{0}",
        "{T}, Sacrifice this artifact: Exile target player's graveyard.",
    );
    let out = compile_card(&c, 0);
    assert!(out.playable, "{:?}", out.reason);
    let activated: Vec<_> = out.def.activated().collect();
    assert_eq!(activated.len(), 1, "uma habilidade ativada só");
    let ability = activated[0].1;
    assert_eq!(
        ability.effect,
        Effect::Exile {
            target: ObjRef::All(Selector {
                zone: ZoneScope::Graveyard,
                filter: Filter::Any,
                owner_scope: Some(PlayerRef::Target(0)),
                max: None,
            }),
            until_source_leaves: false,
        }
    );
    assert_eq!(ability.targets.len(), 1, "o alvo é o jogador, não uma carta do cemitério");
    assert!(matches!(ability.targets[0].kind, TargetKind::Player(PlayerRef::Each)));
}

/// Dawnglare Invoker: "tap all creatures target player controls" não fala de
/// um dono FIXO como "you control" — é um jogador que esta habilidade escolhe
/// ao ativar (CR 115.1). Por isso o `owner_scope` do seletor tem de ser o
/// `PlayerRef::Target` que aquele alvo produz, e a habilidade pede alvo de
/// JOGADOR, não de criatura nenhuma.
#[test]
fn tap_all_creatures_que_o_jogador_alvo_controla() {
    let c = card(
        "Dawnglare Invoker",
        "Creature \u{2014} Human Wizard",
        "{4}{U}{U}",
        "Flying\n{8}: Tap all creatures target player controls.",
    );
    let out = compile_card(&c, 0);
    assert!(out.playable, "{:?}", out.reason);
    let activated: Vec<_> = out.def.activated().collect();
    assert_eq!(activated.len(), 1, "uma habilidade ativada só");
    let ability = activated[0].1;
    assert_eq!(
        ability.effect,
        Effect::Tap {
            target: ObjRef::All(Selector {
                zone: ZoneScope::Battlefield,
                filter: Filter::HasType(CardType::Creature),
                owner_scope: Some(PlayerRef::Target(0)),
                max: None,
            }),
        }
    );
    assert_eq!(ability.targets.len(), 1, "o alvo é o jogador, não uma das criaturas");
    assert!(matches!(ability.targets[0].kind, TargetKind::Player(PlayerRef::Each)));
}

/// Simoon: a mesma frase com "opponent" no lugar de "player" restringe o
/// conjunto de quem pode ser escolhido (CR 115.1 de novo, só que sem você
/// mesmo na lista) — e não deve ser confundida com "an opponent controls"
/// (`strip_owner`), que não empurra alvo nenhum.
#[test]
fn each_creature_que_o_oponente_alvo_controla() {
    let c = card(
        "Simoon",
        "Sorcery",
        "{1}{R}",
        "Simoon deals 1 damage to each creature target opponent controls.",
    );
    let out = compile_card(&c, 0);
    assert!(out.playable, "{:?}", out.reason);
    let targets: Vec<_> = out.def.spell_targets.iter().map(|s| &s.kind).collect();
    assert_eq!(targets, vec![&TargetKind::Player(PlayerRef::Opponents)]);
}

/// "Whenever this creature attacks, tap target creature." não pode ganhar o
/// caminho novo por engano: sem "each"/"all" na frente, "target creature" não
/// tem sufixo de dono nenhum e continua sendo um alvo de OBJETO comum. Sem
/// este teste, um `strip_targeted_owner` frouxo demais poderia casar o meio de
/// uma frase que não é "each X target player controls".
#[test]
fn target_creature_sem_each_continua_alvo_de_objeto() {
    let c = creature(
        "Prod Warden",
        "2",
        "2",
        "Whenever this creature attacks, tap target creature.",
    );
    let out = compile_card(&c, 0);
    assert!(out.playable, "{:?}", out.reason);
    let triggered: Vec<_> = out
        .def
        .abilities
        .iter()
        .filter_map(|a| match a {
            Ability::Triggered(t) => Some(t),
            _ => None,
        })
        .collect();
    assert_eq!(triggered.len(), 1);
    assert!(matches!(triggered[0].effect, Effect::Tap { target: ObjRef::Target(0) }));
}

/// Fiend Binder: "target creature defending player controls" não é "target
/// creature you don't control" — o dono é quem está SENDO atacado (CR
/// 506.4d), e num jogo de mais de dois isso não é o mesmo conjunto que
/// "opponent". `PlayerRef::TriggerPlayer` já existe e já é o que
/// `effect_player::SUBJECTS` usa para "defending player" como sujeito de
/// frase; aqui ele fecha um sintagma de dono em vez de abrir uma oração.
#[test]
fn target_creature_que_o_jogador_defensor_controla() {
    let c = creature(
        "Fiend Binder",
        "3",
        "3",
        "Whenever this creature attacks, tap target creature defending player controls.",
    );
    let out = compile_card(&c, 0);
    assert!(out.playable, "{:?}", out.reason);
    let triggered: Vec<_> = out
        .def
        .abilities
        .iter()
        .filter_map(|a| match a {
            Ability::Triggered(t) => Some(t),
            _ => None,
        })
        .collect();
    assert_eq!(triggered.len(), 1);
    assert_eq!(triggered[0].effect, Effect::Tap { target: ObjRef::Target(0) });
    assert_eq!(
        triggered[0].targets[0].kind,
        TargetKind::Object(Selector {
            zone: ZoneScope::Battlefield,
            filter: Filter::HasType(CardType::Creature),
            owner_scope: Some(PlayerRef::TriggerPlayer),
            max: Some(1),
        })
    );
}

/// Demonic Taskmaster: "sacrifice a creature other than this creature" exclui
/// a própria fonte do conjunto — a mesma exclusão de "another creature", só
/// que dita depois do substantivo porque o oráculo precisou nomear a fonte por
/// extenso ("this creature", já normalizado para `~` antes de chegar aqui).
#[test]
fn sacrifice_creature_other_than_self_exclui_a_fonte() {
    let c = creature(
        "Demonic Taskmaster",
        "3",
        "3",
        "At the beginning of your upkeep, sacrifice a creature other than this creature.",
    );
    let out = compile_card(&c, 0);
    assert!(out.playable, "{:?}", out.reason);
    let triggered: Vec<_> = out
        .def
        .abilities
        .iter()
        .filter_map(|a| match a {
            Ability::Triggered(t) => Some(t),
            _ => None,
        })
        .collect();
    assert_eq!(triggered.len(), 1);
    assert_eq!(
        triggered[0].effect,
        Effect::Sacrifice {
            player: PlayerRef::You,
            count: Value::Const(1),
            filter: Filter::And(vec![Filter::HasType(CardType::Creature), Filter::IsOther]),
        }
    );
}

/// Sporogenic Infection: "other than enchanted creature" exclui o hospedeiro
/// desta própria Aura, não "outro objeto qualquer" — `Filter::AttachedHost`
/// já identifica esse hospedeiro sozinho, e como só existe UM por fonte,
/// negá-lo é exatamente "não é o encantado por esta Aura".
#[test]
fn sacrifice_creature_other_than_enchanted_exclui_o_hospedeiro() {
    let c = card(
        "Sporogenic Infection",
        "Enchantment \u{2014} Aura",
        "{1}{B}",
        "Enchant creature\nWhen this Aura enters, target player sacrifices a creature of their choice other than enchanted creature.",
    );
    let out = compile_card(&c, 0);
    assert!(out.playable, "{:?}", out.reason);
    let triggered: Vec<_> = out
        .def
        .abilities
        .iter()
        .filter_map(|a| match a {
            Ability::Triggered(t) => Some(t),
            _ => None,
        })
        .collect();
    assert_eq!(triggered.len(), 1);
    assert_eq!(
        triggered[0].effect,
        Effect::Sacrifice {
            player: PlayerRef::Target(0),
            count: Value::Const(1),
            filter: Filter::And(vec![
                Filter::HasType(CardType::Creature),
                Filter::Not(Box::new(Filter::AttachedHost)),
            ]),
        }
    );
}

/// Devout Decree: "creature or planeswalker that's black or red" tem DUAS
/// disjunções, e a segunda ("black or red") não tem substantivo nenhum depois
/// dela — o tipo já veio da cabeça da oração relativa. Sem um último recurso
/// para disjunção só de adjetivo, "black" sozinho não descreve conjunto algum
/// e a carta inteira caía.
#[test]
fn cor_em_disjuncao_sem_substantivo_compartilhado() {
    let c = card(
        "Devout Decree",
        "Instant",
        "{1}{W}",
        "Exile target creature or planeswalker that's black or red.",
    );
    let out = compile_card(&c, 0);
    assert!(out.playable, "{:?}", out.reason);
    assert_eq!(
        out.def.spell_effect,
        Some(Effect::Exile { target: ObjRef::Target(0), until_source_leaves: false })
    );
    assert_eq!(
        out.def.spell_targets[0].kind,
        TargetKind::Object(Selector {
            zone: ZoneScope::Battlefield,
            filter: Filter::And(vec![
                Filter::Or(vec![
                    Filter::HasType(CardType::Creature),
                    Filter::HasType(CardType::Planeswalker),
                ]),
                Filter::Or(vec![Filter::HasColor(Color::Black), Filter::HasColor(Color::Red)]),
            ]),
            owner_scope: None,
            max: Some(1),
        })
    );
}

/// Surge of Righteousness: a mesma lacuna com adjetivo de estado no lugar de
/// cor — "attacking or blocking" sem substantivo compartilhado nenhum.
#[test]
fn estado_em_disjuncao_sem_substantivo_compartilhado() {
    let c = card(
        "Surge of Righteousness",
        "Instant",
        "{1}{W}",
        "Destroy target creature that's attacking or blocking.",
    );
    let out = compile_card(&c, 0);
    assert!(out.playable, "{:?}", out.reason);
    assert_eq!(
        out.def.spell_effect,
        Some(Effect::Destroy { target: ObjRef::Target(0), no_regeneration: false })
    );
    assert_eq!(
        out.def.spell_targets[0].kind,
        TargetKind::Object(Selector {
            zone: ZoneScope::Battlefield,
            filter: Filter::And(vec![
                Filter::HasType(CardType::Creature),
                Filter::Or(vec![Filter::Attacking, Filter::Blocking]),
            ]),
            owner_scope: None,
            max: Some(1),
        })
    );
}

/// Terror: "nonartifact, nonblack creature" tem vírgula sem "and"/"or" nenhum
/// entre as parcelas — não é enumeração (o oráculo sempre escreve o conectivo
/// antes da última quando quer "ou"), é adjetivo coordenado, e "creature" no
/// fim vale para os dois. Sem tratar isto à parte, a vírgula ficava colada na
/// palavra ("nonartifact,") e nenhum léxico reconhece isso.
#[test]
fn adjetivos_coordenados_por_virgula_sem_conectivo() {
    let c = card(
        "Shriekmaw",
        "Creature \u{2014} Elemental Horror",
        "{4}{B}{B}",
        "Fear\nWhen this creature enters, destroy target nonartifact, nonblack creature.",
    );
    let out = compile_card(&c, 0);
    assert!(out.playable, "{:?}", out.reason);
    let triggered: Vec<_> = out
        .def
        .abilities
        .iter()
        .filter_map(|a| match a {
            Ability::Triggered(t) => Some(t),
            _ => None,
        })
        .collect();
    assert_eq!(triggered.len(), 1);
    assert_eq!(
        triggered[0].effect,
        Effect::Destroy { target: ObjRef::Target(0), no_regeneration: false }
    );
    assert_eq!(
        triggered[0].targets[0].kind,
        TargetKind::Object(Selector {
            zone: ZoneScope::Battlefield,
            filter: Filter::And(vec![
                Filter::Not(Box::new(Filter::HasType(CardType::Artifact))),
                Filter::And(vec![
                    Filter::Not(Box::new(Filter::HasColor(Color::Black))),
                    Filter::HasType(CardType::Creature),
                ]),
            ]),
            owner_scope: None,
            max: Some(1),
        })
    );
}

/// Morningtide: "exile all graveyards" não escolhe jogador nenhum — é a
/// união dos cemitérios de TODOS (CR 400.2, cada jogador tem o seu). Por
/// isso `owner_scope` fica `None` e a mágica não pede alvo algum.
#[test]
fn morningtide_exila_todos_os_cemiterios_sem_alvo() {
    let c = card("Morningtide", "Sorcery", "{1}{W}", "Exile all graveyards.");
    let out = compile_card(&c, 0);
    assert!(out.playable, "{:?}", out.reason);
    assert_eq!(
        out.def.spell_effect,
        Some(Effect::Exile {
            target: ObjRef::All(Selector {
                zone: ZoneScope::Graveyard,
                filter: Filter::Any,
                owner_scope: None,
                max: None,
            }),
            until_source_leaves: false,
        })
    );
    assert!(out.def.spell_targets.is_empty(), "\"all graveyards\" não escolhe jogador");
}

/// Dauntless Scrapbot (primeira frase): "exile each opponent's graveyard"
/// não tem "target" nenhum — "each opponent" já nomeia o conjunto de
/// jogadores sem escolha, então não deveria empurrar alvo algum. Mesma
/// diferença que `parse_object_phrase` já faz entre "target creature" e
/// "each creature you control" para permanente, agora para cemitério.
#[test]
fn each_opponents_graveyard_nao_pede_alvo() {
    let c = creature(
        "Dauntless Scrapbot",
        "1",
        "1",
        "When this creature enters, exile each opponent's graveyard.",
    );
    let out = compile_card(&c, 0);
    assert!(out.playable, "{:?}", out.reason);
    let triggered: Vec<_> = out.def.triggered().collect();
    assert_eq!(triggered.len(), 1);
    let ability = triggered[0].1;
    assert_eq!(
        ability.effect,
        Effect::Exile {
            target: ObjRef::All(Selector {
                zone: ZoneScope::Graveyard,
                filter: Filter::Any,
                owner_scope: Some(PlayerRef::Opponents),
                max: None,
            }),
            until_source_leaves: false,
        }
    );
    assert!(ability.targets.is_empty(), "\"each opponent\" não escolhe ninguém");
}

/// Curator of Mysteries (carta real do catálogo): ciclar é descartar (CR
/// 702.29a), e os dois caminhos do motor emitem o mesmo
/// `GameEvent::CardDiscarded` — "cycle or discard" não precisa de vocabulário
/// novo, só reconhecer que é a mesma frase de "discards a card" com um nome a
/// mais. Fim a fim, e não só no léxico do gatilho, porque é aqui que um
/// reconhecedor guloso apareceria: se o corpo (scry 1) não compilasse também,
/// a carta continuaria de fora mesmo com o gatilho correto.
#[test]
fn curator_of_mysteries_ciclar_ou_descartar_carta_real() {
    let out = compile_card(
        &creature("Curator of Mysteries", "3", "4", "Whenever you cycle or discard another card, scry 1."),
        0,
    );
    assert!(out.playable, "motivo: {:?}", out.reason);
    let Some(Ability::Triggered(t)) = out.def.abilities.first() else {
        panic!("esperava gatilho, veio {:?}", out.def.abilities);
    };
    assert_eq!(t.trigger, TriggerCondition::CardDiscarded(PlayerRef::You));
}

/// Up the Beanstalk (carta real do catálogo): "When ~ enters and whenever
/// you cast a spell with mana value 5 or greater, draw a card." Duas
/// condições de disparo bem diferentes (entrar no campo, conjurar) somadas
/// pelo mesmo "and" que já vale para "entrar e upkeep" — a novidade aqui é a
/// segunda metade ser delegada ao léxico de conjuração em vez de a passo de
/// turno.
#[test]
fn up_the_beanstalk_entra_e_conjuracao_carta_real() {
    let out = compile_card(
        &card(
            "Up the Beanstalk",
            "Enchantment",
            "{2}{G}",
            "When Up the Beanstalk enters and whenever you cast a spell with mana value 5 or greater, draw a card.",
        ),
        0,
    );
    assert!(out.playable, "motivo: {:?}", out.reason);
    let Some(Ability::Triggered(t)) = out.def.abilities.first() else {
        panic!("esperava gatilho, veio {:?}", out.def.abilities);
    };
    let TriggerCondition::Any(partes) = &t.trigger else { panic!("não virou Any: {:?}", t.trigger) };
    assert_eq!(partes[0], TriggerCondition::EntersBattlefield(Selector::battlefield(Filter::IsSelf)));
    assert!(matches!(partes[1], TriggerCondition::SpellCast(_)));
}


/// Ammit Eternal: "remove all -1/-1 counters from it" — antes desta rodada o
/// motivo gravado no catálogo era `quantidade 'all'`, porque `parse_amount`
/// não lê "all" como número (não é: é "o que tiver"). As outras duas
/// habilidades já compilavam sozinhas; só a quantidade dinâmica faltava.
#[test]
fn ammit_eternal_remove_all_no_proprio_compila() {
    let out = compile_card(
        &creature(
            "Ammit Eternal",
            "3",
            "2",
            "Afflict 3 (Whenever this creature becomes blocked, defending player loses 3 life.)\n\
             Whenever an opponent casts a spell, put a -1/-1 counter on this creature.\n\
             Whenever this creature deals combat damage to a player, remove all -1/-1 counters from it.",
        ),
        0,
    );
    assert!(out.playable, "motivo: {:?}", out.reason);
    let remove_all = out.def.abilities.iter().any(|a| match a {
        Ability::Triggered(t) => matches!(
            &t.effect,
            Effect::RemoveCounters { kind: CounterKind::MinusOneMinusOne, count: Value::CountersOn(_, _), .. }
        ),
        _ => false,
    });
    assert!(remove_all, "faltou o remove all: {:?}", out.def.abilities);
}

/// Coalition Relic: "remove all charge counters from this artifact" tem alvo
/// "this artifact" — objeto que `selector::parse_object_phrase` ainda não
/// resolve para `SelfObject` (só entende "~"/"itself"). Negativo deliberado:
/// prova que `removed_count` sozinho não basta para esta família, e o pedido
/// de IR fica marcado no motivo, não escondido atrás de um "funcionou".
#[test]
fn remove_all_com_this_artifact_continua_fora() {
    let out = compile_card(
        &card(
            "Coalition Relic",
            "Artifact",
            "{2}",
            "{T}: Add one mana of any color.\n\
             {T}: Put a charge counter on this artifact.\n\
             At the beginning of your first main phase, remove all charge counters from this \
             artifact. Add one mana of any color for each charge counter removed this way.",
        ),
        0,
    );
    assert!(
        !out.playable,
        "\"this artifact\" como objeto ainda não resolve, e a reutilização \
         de \"removed this way\" também não — não devia compilar: {:?}",
        out.reason
    );
}

/// "Sacrifice another creature or artifact: Put a +1/+1 counter on this
/// creature. It gains menace until end of turn." (Vito's Inquisitor) — a
/// primeira frase age sobre a FONTE ("~", depois de `text::paragraphs`
/// normalizar "this creature") e não empurra alvo nenhum, porque não é
/// "target": sem `Targets::note_self_object`, "it" não tinha absolutamente
/// nenhum antecedente para retomar, e a carta reprovava com o motivo genérico
/// `objeto 'it'`. (28/08/2026)
#[test]
fn it_retoma_a_fonte_quando_a_frase_anterior_age_sobre_ela_sem_alvo() {
    let out = compile_card(
        &creature(
            "Vito's Inquisitor",
            "2",
            "2",
            "{B}, Sacrifice another creature or artifact: Put a +1/+1 counter on this creature. \
             It gains menace until end of turn.",
        ),
        0,
    );
    assert!(out.playable, "motivo: {:?}", out.reason);
    let Some(a) = out.def.abilities.iter().find_map(|ab| match ab {
        Ability::Activated(a) => Some(a),
        _ => None,
    }) else {
        panic!("esperava habilidade ativada: {:?}", out.def.abilities);
    };
    assert_eq!(
        a.effect,
        Effect::Sequence(vec![
            Effect::AddCounters {
                target: ObjRef::SelfObject,
                kind: CounterKind::PlusOnePlusOne,
                count: Value::c(1),
            },
            Effect::GrantKeywords {
                target: ObjRef::SelfObject,
                keywords: vec![Keyword::Menace],
                duration: Duration::EndOfTurn,
            },
        ])
    );
}

/// Negativo do teste acima: quando um alvo de verdade aparece DEPOIS da
/// menção à fonte, é o alvo que "it" retoma, não a fonte — a regra é "quem o
/// texto citou por último", nunca "a fonte sempre que ela aparecer antes em
/// algum lugar". Sem este desempate por posição, uma implementação ingênua
/// que sempre preferisse a fonte trocaria o alvo de "It gains indestructible"
/// pela própria criatura, uma carta diferente da impressa.
#[test]
fn it_ainda_prefere_o_alvo_mais_recente_que_a_mencao_a_fonte() {
    let out = compile_card(
        &creature(
            "Antecedente Sintético",
            "2",
            "2",
            "{1}: This creature gets +1/+1 until end of turn. Destroy target artifact. \
             It gains indestructible until end of turn.",
        ),
        0,
    );
    assert!(out.playable, "motivo: {:?}", out.reason);
    let Some(a) = out.def.abilities.iter().find_map(|ab| match ab {
        Ability::Activated(a) => Some(a),
        _ => None,
    }) else {
        panic!("esperava habilidade ativada: {:?}", out.def.abilities);
    };
    let Effect::Sequence(steps) = &a.effect else {
        panic!("esperava sequência de três passos: {:?}", a.effect);
    };
    assert!(
        steps.contains(&Effect::GrantKeywords {
            target: ObjRef::Target(0),
            keywords: vec![Keyword::Indestructible],
            duration: Duration::EndOfTurn,
        }),
        "\"it gains indestructible\" tinha de apontar para o ALVO (o artefato \
         destruído), que é o antecedente mais recente, não para `SelfObject`: \
         {steps:?}"
    );
}

/// "Each other creature you control that's a Fungus or Saproling gets
/// +1/+1." (Sporecrown Thallid) — "Saproling" era subtipo ausente de
/// `selector::SUBTYPES`; a carta inteira reprovava com `substantivo
/// 'saproling'` antes de ele entrar na lista. (28/08/2026)
#[test]
fn subtipo_saproling_reconhecido_na_disjuncao_com_fungus() {
    let out = compile_card(
        &creature(
            "Sporecrown Thallid",
            "2",
            "2",
            "Each other creature you control that's a Fungus or Saproling gets +1/+1.",
        ),
        0,
    );
    assert!(out.playable, "motivo: {:?}", out.reason);
    let Some(Ability::Static(s)) = out.def.abilities.first() else {
        panic!("esperava estática, veio {:?}", out.def.abilities);
    };
    assert_eq!(s.affects.owner_scope, Some(PlayerRef::You));
    assert_eq!(
        s.affects.filter,
        Filter::And(vec![
            Filter::And(vec![Filter::IsOther, Filter::HasType(CardType::Creature)]),
            Filter::Or(vec![
                Filter::HasSubtype("Fungus".to_string()),
                Filter::HasSubtype("Saproling".to_string()),
            ]),
        ]),
        "seletor da estática: {:?}",
        s
    );
}

/// "{3}{W}: Put a +1/+1 counter on target Mount or Vehicle." (Daring
/// Mechanic) — "Mount" é o subtipo introduzido em Bloomburrow; sem ele na
/// lista a habilidade ativada inteira reprovava. "Vehicle" já compilava
/// antes, prova de que a disjunção em si não era o problema.
#[test]
fn subtipo_mount_reconhecido_na_disjuncao_com_vehicle() {
    let out = compile_card(
        &creature(
            "Daring Mechanic",
            "2",
            "2",
            "{3}{W}: Put a +1/+1 counter on target Mount or Vehicle.",
        ),
        0,
    );
    assert!(out.playable, "motivo: {:?}", out.reason);
}

/// "When this creature enters, destroy target token an opponent controls."
/// (Kraul Whipcracker) — "token" é substantivo E adjetivo no léxico
/// (`adjective_filter` também o reconhece, para "token creature"); o laço de
/// `parse_noun_group` classificava pelo adjetivo primeiro e "target token"
/// sobrava sem substantivo nenhum, motivo `sintagma 'token'`.
#[test]
fn substantivo_token_sozinho_vira_alvo() {
    let out = compile_card(
        &creature(
            "Kraul Whipcracker",
            "2",
            "2",
            "Reach\nWhen this creature enters, destroy target token an opponent controls.",
        ),
        0,
    );
    assert!(out.playable, "motivo: {:?}", out.reason);
    let Some(t) = out.def.abilities.iter().find_map(|a| match a {
        Ability::Triggered(t) => Some(t),
        _ => None,
    }) else {
        panic!("esperava gatilho: {:?}", out.def.abilities);
    };
    assert_eq!(
        t.effect,
        Effect::Destroy { target: ObjRef::Target(0), no_regeneration: false }
    );
    assert_eq!(t.targets.len(), 1);
    let TargetKind::Object(sel) = &t.targets[0].kind else {
        panic!("esperava alvo de objeto: {:?}", t.targets[0].kind);
    };
    assert_eq!(sel.filter, Filter::Token);
    assert_eq!(sel.owner_scope, Some(PlayerRef::Opponents));
}

/// "you may sacrifice a token" (Chitterspitter, primeira frase) — mesma
/// palavra dual, agora dentro de um efeito opcional em vez de custo de alvo.
/// A segunda frase da carta real ("If you do, put an acorn counter...") fica
/// de fora de propósito: é um bloqueio de "if you do" em gatilho que não tem
/// nada a ver com "token" — ver `ficou_de_fora`.
#[test]
fn substantivo_token_sozinho_dentro_de_efeito_opcional() {
    let out = compile_card(
        &card(
            "Chitterspitter",
            "Artifact",
            "{2}",
            "At the beginning of your upkeep, you may sacrifice a token.",
        ),
        0,
    );
    assert!(out.playable, "motivo: {:?}", out.reason);
}

/// "Exile target spell." (Ashiok's Erasure, primeira frase) — "spell" nunca
/// era substantivo conhecido em `parse_object_phrase`: a mágica ainda está na
/// pilha, e o alvo certo é `TargetKind::SpellOnStack`, não um seletor de
/// permanente (que nunca casaria nada, porque nada no campo de batalha "é"
/// uma mágica). Motivo de antes: `substantivo 'spell'`. (28/08/2026)
#[test]
fn exile_target_spell_e_spell_on_stack() {
    let out = compile_card(
        &card(
            "Ashiok's Erasure",
            "Enchantment",
            "{2}{U}",
            "Flash\nWhen this enchantment enters, exile target spell.",
        ),
        0,
    );
    assert!(out.playable, "motivo: {:?}", out.reason);
    let Some(t) = out.def.abilities.iter().find_map(|a| match a {
        Ability::Triggered(t) => Some(t),
        _ => None,
    }) else {
        panic!("esperava gatilho: {:?}", out.def.abilities);
    };
    assert_eq!(t.effect, Effect::Exile { target: ObjRef::Target(0), until_source_leaves: false });
    assert_eq!(t.targets[0].kind, TargetKind::SpellOnStack(Filter::Any));
}

/// A mesma capacidade, agora numa mágica de verdade — "Reprieve" real
/// (28/08/2026): "Return target spell to its owner's hand." é o `spell_effect`
/// inteiro, e o alvo tem de ser `TargetKind::SpellOnStack(Filter::Any)`.
#[test]
fn return_target_spell_vira_spell_on_stack() {
    let out = compile_card(
        &card("Reprieve", "Instant", "{1}{U}", "Return target spell to its owner's hand.\nDraw a card."),
        0,
    );
    assert!(out.playable, "motivo: {:?}", out.reason);
    assert_eq!(
        out.def.spell_effect,
        Some(Effect::Sequence(vec![
            Effect::ReturnToHand { target: ObjRef::Target(0) },
            Effect::DrawCards { count: Value::Const(1), player: PlayerRef::You },
        ]))
    );
    assert_eq!(out.def.spell_targets.len(), 1);
    assert_eq!(out.def.spell_targets[0].kind, TargetKind::SpellOnStack(Filter::Any));
}

/// "Exile target spell with mana value 4 or less." (Spell Queller, primeira
/// frase) — o qualificador " with " de sintagma de mágica é o MESMO léxico de
/// `QUALIFIER_RULES` que já vale para permanente; só o substantivo "spell"
/// faltava.
#[test]
fn spell_on_stack_aceita_qualificador_de_mana_value() {
    let out = compile_card(
        &card(
            "Spell Snuff",
            "Instant",
            "{1}{U}",
            "Exile target spell with mana value 4 or less.",
        ),
        0,
    );
    assert!(out.playable, "motivo: {:?}", out.reason);
    assert_eq!(
        out.def.spell_effect,
        Some(Effect::Exile { target: ObjRef::Target(0), until_source_leaves: false })
    );
    assert_eq!(
        out.def.spell_targets[0].kind,
        TargetKind::SpellOnStack(Filter::And(vec![Filter::Any, Filter::ManaValueAtMost(4)]))
    );
}

/// "Counter target instant or sorcery spell." continua batendo no mesmo
/// caminho de `effect_object::counter_spell` — a mudança em
/// `parse_object_phrase` não pode roubar essa frase, porque `counter_spell`
/// nunca chama `parse_object_phrase` (o prefixo "counter " é dela, não de
/// nenhuma função de `effect_object` que passe por aqui). Prova de não-
/// regressão: a contramágica continua jogável e com o MESMO filtro de antes.
#[test]
fn counter_target_spell_nao_muda_de_caminho() {
    let out = compile_card(
        &card(
            "Essence Scatter",
            "Instant",
            "{1}{U}",
            "Counter target creature spell.",
        ),
        0,
    );
    assert!(out.playable, "motivo: {:?}", out.reason);
    assert_eq!(
        out.def.spell_targets[0].kind,
        TargetKind::SpellOnStack(Filter::HasType(CardType::Creature))
    );
}

/// "another target spell" não é grafia do oráculo — a exclusão de "outro" fica
/// atrás de `exclude_self` de propósito, e não pode fazer "spell" cair no
/// caminho de permanente escondido atrás de `Filter::IsOther`. Sem carta real
/// para esta forma, o teste prova só que o caminho de permanente (que SEMPRE
/// reprovava "spell" como substantivo) continua reprovando — nenhuma
/// regressão silenciosa.
#[test]
fn another_target_spell_continua_fora() {
    let out = compile_card(
        &card("Fantasia", "Instant", "{1}{U}", "Exile another target spell."),
        0,
    );
    assert!(!out.playable, "'another target spell' não é forma real: {:?}", out.def.spell_effect);
}

/// "Creatures you control with +1/+1 counters on them have trample." (Emil,
/// Vastlands Roamer / Training Regimen / Sphere Grid, texto real, 28/08/2026)
/// — mesma semântica de "with a +1/+1 counter on it" (`qualifier_counter`),
/// só que o sujeito do filtro é plural e o oráculo concorda o pronome.
/// `HasCounter` não distingue "um" de "vários": a checagem é presença, não
/// contagem, então o mesmo `Filter` de antes serve para o plural sem precisar
/// de vocabulário novo no IR.
#[test]
fn qualificador_de_contador_aceita_pronome_plural() {
    let out = compile_card(
        &creature(
            "Emil, Vastlands Roamer",
            "3",
            "3",
            "Creatures you control with +1/+1 counters on them have trample.",
        ),
        0,
    );
    assert!(out.playable, "motivo: {:?}", out.reason);
    let Some(Ability::Static(s)) = out.def.abilities.first() else {
        panic!("esperava estática: {:?}", out.def.abilities);
    };
    assert_eq!(s.modification, StaticMod::GrantKeywords(vec![Keyword::Trample]));
    assert_eq!(
        s.affects.filter,
        Filter::And(vec![Filter::HasType(CardType::Creature), Filter::HasCounter(CounterKind::PlusOnePlusOne)])
    );
    assert_eq!(s.affects.owner_scope, Some(PlayerRef::You));
}

/// "-1/-1 counters on them" — a mesma concordância de plural, com o contador
/// negativo. Sem carta real específica só desta forma isolada no catálogo
/// (28/08/2026 buscou e não achou uma cuja PRIMEIRA frase fosse exatamente
/// esta), o teste prova o léxico com uma carta sintética — a fidelidade do
/// `Filter` é o que importa, não a raridade da forma exata.
#[test]
fn qualificador_de_contador_minus_aceita_pronome_plural() {
    let out = compile_card(
        &creature(
            "Blight Chorus",
            "2",
            "2",
            "Creatures you control with -1/-1 counters on them have deathtouch.",
        ),
        0,
    );
    assert!(out.playable, "motivo: {:?}", out.reason);
    let Some(Ability::Static(s)) = out.def.abilities.first() else {
        panic!("esperava estática: {:?}", out.def.abilities);
    };
    assert_eq!(
        s.affects.filter,
        Filter::And(vec![Filter::HasType(CardType::Creature), Filter::HasCounter(CounterKind::MinusOneMinusOne)])
    );
}

/// Trapjaw Tyrant (carta real, texto integral, 28/08/2026): a família inteira
/// do "exílio-empréstimo" (Banisher Priest e afins) travava porque `exile`
/// mandava a cláusula de duração inteira — "until this creature leaves the
/// battlefield" e tudo — para `parse_object_phrase`, que só sabe achar o dono
/// no FIM do sintagma. `Effect::Exile::until_source_leaves` já existe no IR e
/// já é lido em `engine/resolve.rs`; faltava só reconhecer o sufixo e marcar
/// `true` em vez de hardcodar `false`. Motivo de antes: `substantivo
/// 'opponent'`.
#[test]
fn trapjaw_tyrant_exila_ate_a_fonte_sair() {
    let out = compile_card(
        &creature(
            "Trapjaw Tyrant",
            "5",
            "5",
            "Enrage — Whenever this creature is dealt damage, exile target creature an opponent controls until this creature leaves the battlefield.",
        ),
        0,
    );
    assert!(out.playable, "motivo: {:?}", out.reason);
    let triggered: Vec<_> = out.def.triggered().collect();
    assert_eq!(triggered.len(), 1, "só o gatilho de Enrage: {:?}", out.def.abilities);
    let ability = triggered[0].1;
    assert_eq!(
        ability.effect,
        Effect::Exile { target: ObjRef::Target(0), until_source_leaves: true },
        "a criatura exilada tem de voltar quando Trapjaw Tyrant sair do campo, não ficar exilada para sempre"
    );
}

/// Detention Chariot (carta real, só a frase de exílio: 28/08/2026 — o resto
/// do texto tem Crew, que é outra capacidade, não reconhecida ainda e fora
/// deste arquivo). Prova a variante "this Vehicle" da autorreferência: por
/// `text::substitute_name` rodar ANTES de qualquer reconhecedor, ela já virou
/// `~` do mesmo jeito que "this creature" — não precisa de léxico duplicado
/// aqui para cada tipo de permanente.
#[test]
fn detention_chariot_exila_ate_o_veiculo_sair() {
    let out = compile_card(
        &card(
            "Detention Chariot",
            "Artifact \u{2014} Vehicle",
            "{4}{W}{W}",
            "When this Vehicle enters, exile target artifact or creature an opponent controls until this Vehicle leaves the battlefield.",
        ),
        0,
    );
    assert!(out.playable, "motivo: {:?}", out.reason);
    let triggered: Vec<_> = out.def.triggered().collect();
    assert_eq!(triggered.len(), 1);
    let ability = triggered[0].1;
    assert_eq!(ability.effect, Effect::Exile { target: ObjRef::Target(0), until_source_leaves: true });
}

/// Liminal Hold (carta real, texto integral, 28/08/2026): a mesma capacidade
/// composta com DUAS coisas que já existiam separadas — alvo contado ("up to
/// one target", `spread_counted`) e uma segunda frase na mesma habilidade
/// (`effect::parse_effect_block` junta em `Effect::Sequence`). Prova que o
/// sufixo de duração não precisa de tratamento especial em nenhuma das duas:
/// ele já sai da frase antes de `spread_counted` ver o sintagma, e a frase
/// seguinte ("You gain 2 life.") nem chega a `exile` porque `split_sentences`
/// já a separou. Motivo de antes: `objeto 'up to one target nonland
/// permanent'`.
#[test]
fn liminal_hold_alvo_contado_e_ganho_de_vida_depois() {
    let out = compile_card(
        &card(
            "Liminal Hold",
            "Enchantment",
            "{2}{W}",
            "When this enchantment enters, exile up to one target nonland permanent an opponent controls until this enchantment leaves the battlefield. You gain 2 life.",
        ),
        0,
    );
    assert!(out.playable, "motivo: {:?}", out.reason);
    let triggered: Vec<_> = out.def.triggered().collect();
    assert_eq!(triggered.len(), 1);
    let ability = triggered[0].1;
    assert_eq!(
        ability.effect,
        Effect::Sequence(vec![
            Effect::Exile { target: ObjRef::Target(0), until_source_leaves: true },
            Effect::GainLife { amount: Value::Const(2), player: PlayerRef::You },
        ])
    );
}

/// Calix, Destiny's Hand (−3, carta real, isolada como ativada porque
/// habilidade de lealdade é outra capacidade): "until target enchantment you
/// control leaves the battlefield" NÃO é "até a FONTE sair" — é até um
/// segundo alvo, escolhido à parte, sair. `until_source_leaves` só pode dizer
/// "a fonte desta habilidade", e forçar `true` aqui mentiria sobre qual
/// objeto o motor deveria observar. Por isso o sufixo reconhecido é
/// exatamente `" until ~ leaves the battlefield"` — com `~` já resolvido pela
/// autorreferência — e não um "until ... leaves the battlefield" genérico que
/// casasse qualquer sintagma antes de "leaves". A carta continua não jogável
/// pelo motivo de sempre (nenhum reconhecedor sabe expressar o segundo alvo).
#[test]
fn until_outro_alvo_sair_nao_e_ate_a_fonte_sair() {
    let out = compile_card(
        &card(
            "Sham Ward",
            "Enchantment",
            "{2}{U}",
            "{2}{U}: Exile target creature or enchantment you don't control until target enchantment you control leaves the battlefield.",
        ),
        0,
    );
    assert!(
        !out.playable,
        "duração amarrada a um SEGUNDO alvo não é 'until_source_leaves': {:?}",
        out.def.abilities
    );
}

/// Unhallowed Pact (carta real, texto integral, 29/08/2026): "return that card
/// to the battlefield under your control" sem cláusula de cemitério nenhuma —
/// o sujeito já é o próprio objeto do gatilho de morte, e não um "from
/// a/your graveyard" que `return_from_graveyard` esperaria. Motivo de antes:
/// `frase 'return that card to the battlefield'`.
#[test]
fn unhallowed_pact_reanima_o_que_encantava() {
    let out = compile_card(
        &card(
            "Unhallowed Pact",
            "Enchantment \u{2014} Aura",
            "{2}{B}{B}",
            "Enchant creature\nWhen enchanted creature dies, return that card to the battlefield under your control.",
        ),
        0,
    );
    assert!(out.playable, "motivo: {:?}", out.reason);
    let triggered: Vec<_> = out.def.triggered().collect();
    assert_eq!(triggered.len(), 1, "só o gatilho de morte: {:?}", out.def.abilities);
    assert_eq!(
        triggered[0].1.effect,
        Effect::ReturnFromGraveyardToBattlefield { target: ObjRef::TriggerObject }
    );
}

/// Unholy Indenture (carta real, texto integral, 29/08/2026): a mesma
/// reanimação de `Unhallowed Pact`, mais o rider "with a +1/+1 counter on
/// it" — duas ações sobre o MESMO objeto sem precisar de `ObjRef::Remembered`,
/// porque `ObjRef::TriggerObject` já é estável entre as duas (o motor não
/// troca o ID do objeto ao mudar de zona, `engine/resolve.rs`).
#[test]
fn unholy_indenture_reanima_com_marcador() {
    let out = compile_card(
        &card(
            "Unholy Indenture",
            "Enchantment \u{2014} Aura",
            "{3}{B}",
            "Enchant creature\nWhen enchanted creature dies, return that card to the battlefield under your control with a +1/+1 counter on it.",
        ),
        0,
    );
    assert!(out.playable, "motivo: {:?}", out.reason);
    let triggered: Vec<_> = out.def.triggered().collect();
    assert_eq!(triggered.len(), 1);
    assert_eq!(
        triggered[0].1.effect,
        Effect::Sequence(vec![
            Effect::ReturnFromGraveyardToBattlefield { target: ObjRef::TriggerObject },
            Effect::AddCounters {
                target: ObjRef::TriggerObject,
                kind: CounterKind::PlusOnePlusOne,
                count: Value::Const(1),
            },
        ])
    );
}

/// "under its owner's control" NÃO é o mesmo efeito que "under your control":
/// o motor sempre atribui o controlador da HABILIDADE
/// (`engine/resolve.rs::resolve`), nunca o dono, e uma criatura roubada que
/// morre devolvida assim voltaria para o LADRÃO, não para a dona — o oposto do
/// que a carta promete. A carta continua reprovando pelo motivo de sempre em
/// vez de mentir sobre o controlador.
#[test]
fn reanimar_sob_o_dono_nao_e_reanimar_sob_o_controlador() {
    let out = compile_card(
        &card(
            "Pacto Falso",
            "Enchantment \u{2014} Aura",
            "{2}{W}",
            "Enchant creature\nWhen enchanted creature dies, return that card to the battlefield under its owner's control.",
        ),
        0,
    );
    assert!(
        !out.playable,
        "'under its owner's control' não pode virar ReturnFromGraveyardToBattlefield: {:?}",
        out.def.abilities
    );
}

/// Condicional na cauda ("if it's a Samurai card", Oathkeeper, Takeno's
/// Daisho — recorte real): `Effect::ReturnFromGraveyardToBattlefield` não tem
/// ramo condicional, e aceitar a frase inteira faria a reanimação acontecer
/// SEMPRE, mesmo quando a criatura morta não é Samurai. Continua reprovando.
#[test]
fn reanimar_condicional_fica_de_fora() {
    let out = compile_card(
        &card(
            "Guardiao Falso",
            "Enchantment \u{2014} Aura",
            "{1}{W}",
            "Enchant creature\nWhen enchanted creature dies, return that card to the battlefield under your control if it's a Samurai card.",
        ),
        0,
    );
    assert!(!out.playable, "condicional não vira reanimação incondicional: {:?}", out.def.abilities);
}

/// Extinguish All Hope: "nonenchantment" faltava no léxico de adjetivo, e
/// nenhum outro tipo de carta negado ("nonartifact", "noncreature"...) casa a
/// mesma frase — "destroy all nonenchantment creatures" caía com o motivo
/// absurdo `substantivo 'nonenchantment'`, como se a palavra fosse o
/// substantivo da frase. (28/08/2026)
#[test]
fn nonenchantment_nega_o_tipo_encantamento() {
    let out = compile_card(
        &card("Extinguish All Hope", "Sorcery", "{4}{B}{B}", "Destroy all nonenchantment creatures."),
        0,
    );
    assert!(out.playable, "motivo: {:?}", out.reason);
    assert_eq!(
        out.def.spell_effect,
        Some(Effect::Destroy {
            target: ObjRef::All(Selector {
                zone: ZoneScope::Battlefield,
                filter: Filter::And(vec![
                    Filter::Not(Box::new(Filter::HasType(CardType::Enchantment))),
                    Filter::HasType(CardType::Creature),
                ]),
                owner_scope: None,
                max: None,
            }),
            no_regeneration: false,
        })
    );
}

/// Vanishing Verse: "monocolored" não precisa de contador de cor novo no
/// IR — CR 202.2 já define "uma cor" como "não incolor e não multicolor", e os
/// dois já existem como `Filter` que o motor executa (`view.colors()`). Antes
/// desta regra a palavra caía como substantivo desconhecido, mesmo a frase
/// sendo trivial fora dela. (28/08/2026)
#[test]
fn monocolored_e_nao_incolor_e_nao_multicolor() {
    let out = compile_card(&card("Vanishing Verse", "Instant", "{W}{B}", "Exile target monocolored permanent."), 0);
    assert!(out.playable, "motivo: {:?}", out.reason);
    assert_eq!(
        out.def.spell_targets[0].kind,
        TargetKind::Object(Selector {
            zone: ZoneScope::Battlefield,
            // "permanent" sem mais nada é `Filter::Any` (mesmo acordo de
            // `spell_object_filter`/`graveyard_filter`: o substantivo neutro
            // continua presente no `And`, só não estreita o conjunto) — por
            // isso o adjetivo entra ANTES dele, não sozinho.
            filter: Filter::And(vec![
                Filter::And(vec![
                    Filter::Not(Box::new(Filter::Colorless)),
                    Filter::Not(Box::new(Filter::Multicolored)),
                ]),
                Filter::Any,
            ]),
            owner_scope: None,
            max: Some(1),
        })
    );
}

/// Agent Phil Coulson: "hero" era o contraponto que faltava de "villain"
/// (mesmo conjunto Marvel, mesmo crivo de `type_line_text` do bulk) — sem ele
/// "each other Hero you control" caía com o motivo `substantivo 'hero'`,
/// tratando a criatura como se fosse o sujeito da frase. (28/08/2026)
#[test]
fn hero_e_subtipo_do_lexico() {
    let out = compile_card(
        &creature(
            "Agent Phil Coulson",
            "2",
            "2",
            "Vigilance\n{T}: Put a +1/+1 counter on each other Hero you control.",
        ),
        0,
    );
    assert!(out.playable, "motivo: {:?}", out.reason);
    let activated: Vec<_> = out
        .def
        .abilities
        .iter()
        .filter_map(|a| match a {
            Ability::Activated(a) => Some(a),
            _ => None,
        })
        .collect();
    assert_eq!(activated.len(), 1);
    let Effect::AddCounters { target: ObjRef::All(sel), .. } = &activated[0].effect else {
        panic!("esperava AddCounters sobre um conjunto: {:?}", activated[0].effect);
    };
    assert_eq!(sel.filter, Filter::And(vec![Filter::IsOther, Filter::HasSubtype("Hero".to_string())]));
    assert_eq!(sel.owner_scope, Some(PlayerRef::You));
}

/// Teste negativo: "noncolorless" não é grafia de oráculo nenhuma (a carta
/// sempre diz "colorless" puro, nunca a negação dele) — continua reprovando
/// como substantivo desconhecido, e não deve colar por acidente em nenhum dos
/// braços novos de `adjective_filter`.
#[test]
fn noncolorless_nao_e_palavra_do_lexico() {
    let out = compile_card(&card("Teste", "Instant", "{1}{U}", "Exile target noncolorless permanent."), 0);
    assert!(!out.playable);
    assert_eq!(out.reason.as_deref(), Some("substantivo 'noncolorless'"));
}

/// "Destroy target creature with a counter on it." (Hunter of Eyeblights,
/// texto real) — o oráculo não diz qual marcador, e antes desta regra a
/// frase reprovava com `qualificador 'a counter on it'` porque o léxico só
/// sabia ler os quatro tipos nomeados (+1/+1, -1/-1, shield, stun).
#[test]
fn contador_generico_sem_tipo_e_qualquer_marcador() {
    let out = compile_card(
        &creature(
            "Hunter of Eyeblights",
            "2",
            "2",
            "{2}{B}, {T}: Destroy target creature with a counter on it.",
        ),
        0,
    );
    assert!(out.playable, "{:?}", out.reason);
    let (_, ability) = out.def.activated().next().expect("habilidade ativada");
    let Effect::Destroy { target: ObjRef::Target(0), .. } = &ability.effect else {
        panic!("esperava Destroy sobre o alvo 0: {:?}", ability.effect);
    };
    let Some(spec) = ability.targets.first() else { panic!("esperava um alvo") };
    let TargetKind::Object(sel) = &spec.kind else { panic!("esperava alvo de objeto") };
    assert_eq!(
        sel.filter,
        Filter::And(vec![
            Filter::HasType(CardType::Creature),
            Filter::Or(vec![
                Filter::HasCounter(CounterKind::PlusOnePlusOne),
                Filter::HasCounter(CounterKind::MinusOneMinusOne),
                Filter::HasCounter(CounterKind::Loyalty),
                Filter::HasCounter(CounterKind::Charge),
                Filter::HasCounter(CounterKind::Stun),
                Filter::HasCounter(CounterKind::Shield),
            ]),
        ])
    );
}

/// A mesma frase no plural: "Each creature you control with a counter on it
/// has ward {1}." (Cathedral Acolyte, texto real) — concordância singular/
/// plural do sujeito, mesmo filtro.
#[test]
fn contador_generico_no_plural_tambem_reconhece() {
    let out = compile_card(
        &creature(
            "Cathedral Acolhyte Test",
            "2",
            "2",
            "Each creature you control with a counter on it has ward {1}.",
        ),
        0,
    );
    assert!(out.playable, "{:?}", out.reason);
}

/// Teste negativo: "with a counter" sem "on it" continua fora do léxico —
/// não é a mesma frase, e aceitar o prefixo sozinho abriria a porta para
/// "with a counter of protection" e outras frases que o oráculo nunca escreve
/// assim.
#[test]
fn contador_sem_on_it_continua_reprovando() {
    let out =
        compile_card(&card("Teste", "Instant", "{1}{B}", "Destroy target creature with a counter."), 0);
    assert!(!out.playable);
}

/// "Exile target permanent you own or control." (Telim'Tor's Edict, texto
/// real) — antes desta regra, "you own or control" caía no caminho da
/// disjunção genérica (" or " no meio do sufixo) e "own" virava a primeira
/// parcela sem substantivo, reprovando com `substantivo 'you'`.
#[test]
fn dono_ou_controlador_e_disjuncao_das_duas_relacoes() {
    let out = compile_card(
        &card("Telim'Tor's Edict", "Sorcery", "{2}{B}", "Exile target permanent you own or control."),
        0,
    );
    assert!(out.playable, "{:?}", out.reason);
    let Some(Effect::Exile { target: ObjRef::Target(0), .. }) = &out.def.spell_effect else {
        panic!("esperava Exile sobre o alvo 0: {:?}", out.def.spell_effect);
    };
    let TargetKind::Object(sel) = &out.def.spell_targets[0].kind else {
        panic!("esperava alvo de objeto");
    };
    assert_eq!(
        sel.filter,
        Filter::And(vec![
            Filter::Any,
            Filter::Or(vec![Filter::OwnedBy(PlayerRef::You), Filter::ControlledBy(PlayerRef::You)]),
        ])
    );
    // "you own" sozinho continua só posse — a disjunção é exclusiva de
    // "own or control" junto, não um efeito colateral de "own" ter passado a
    // aceitar qualquer coisa depois dele.
    let so = super::selector::parse_filter_phrase("creature you own").expect("sintagma");
    assert_eq!(
        so.filter,
        Filter::And(vec![Filter::HasType(CardType::Creature), Filter::OwnedBy(PlayerRef::You)])
    );
}

/// "Whenever Hercules attacks, put a +1/+1 counter on him. He gains
/// indestructible until end of turn." (Hercules, Olympian Hero — texto real,
/// 29/08/2026): "him"/"he" são o mesmo pronome de "it", só flexionado para
/// personagem com nome — antes desta regra as duas frases reprovavam com
/// `substantivo 'him'`/`objeto 'he'` mesmo o antecedente (a própria fonte)
/// estando disponível pelo mesmo caminho que já resolve "it".
#[test]
fn him_e_he_retomam_o_mesmo_antecedente_que_it() {
    let out = compile_card(
        &creature(
            "Hercules",
            "4",
            "4",
            "Whenever Hercules attacks, put a +1/+1 counter on him. He gains indestructible until end of turn.",
        ),
        0,
    );
    assert!(out.playable, "{:?}", out.reason);
    let (_, ability) = out
        .def
        .triggered()
        .find(|(_, a)| matches!(a.trigger, TriggerCondition::Attacks(_)))
        .expect("gatilho de ataque");
    let Effect::Sequence(steps) = &ability.effect else {
        panic!("esperava Sequence de duas frases: {:?}", ability.effect);
    };
    assert_eq!(steps.len(), 2);
    // As duas frases apontam para a MESMA fonte — "him" na primeira e "he" na
    // segunda não são objetos diferentes.
    let Effect::AddCounters { target: ObjRef::TriggerObject, .. } = &steps[0] else {
        panic!("primeira frase deveria mirar TriggerObject: {:?}", steps[0]);
    };
    let Effect::GrantKeywords { target: ObjRef::TriggerObject, keywords, .. } = &steps[1] else {
        panic!("segunda frase deveria mirar TriggerObject: {:?}", steps[1]);
    };
    assert_eq!(keywords, &vec![Keyword::Indestructible]);
}

/// Sem antecedente nenhum, "he"/"him" continuam sem referência — não viram
/// suposição nenhuma, igual ao que já vale para "they" sem grupo anterior.
#[test]
fn he_sem_antecedente_continua_reprovando() {
    let out = compile_card(&card("Fake He", "Instant", "{1}{W}", "He gains flying until end of turn."), 0);
    assert!(!out.playable, "sem antecedente, 'he' nao devia compilar");
}

/// "Gain control of target artifact or creature until end of turn. Untap
/// that permanent." (Systems Override, prefixo real da carta, 29/08/2026):
/// o alvo anterior é uma DISJUNÇÃO de tipos ("artifact or creature"), e
/// "permanent" — o supertipo que CR 110.1 dá a qualquer coisa no campo de
/// batalha — é como o oráculo retoma isso sem repetir a disjunção inteira.
/// Antes desta regra a segunda frase reprovava com `objeto 'that permanent'`
/// porque a descrição do alvo ("target artifact or creature") não contém a
/// palavra "permanent" literalmente.
#[test]
fn that_permanent_retoma_alvo_de_tipo_disjuntivo() {
    let out = compile_card(
        &card(
            "Systems Override",
            "Sorcery",
            "{3}{U}{U}",
            "Gain control of target artifact or creature until end of turn. Untap that permanent.",
        ),
        0,
    );
    assert!(out.playable, "{:?}", out.reason);
    let Some(Effect::Sequence(steps)) = &out.def.spell_effect else {
        panic!("esperava Sequence de duas frases: {:?}", out.def.spell_effect);
    };
    let Effect::GainControl { target: ObjRef::Target(0), .. } = &steps[0] else {
        panic!("primeira frase deveria ganhar controle do alvo 0: {:?}", steps[0]);
    };
    // "that permanent" aponta para O MESMO alvo — não um novo alvo, não a
    // fonte.
    let Effect::Untap { target: ObjRef::Target(0) } = &steps[1] else {
        panic!("'that permanent' deveria apontar para o alvo 0: {:?}", steps[1]);
    };
}

/// "Whenever this creature attacks, it deals 1 damage to defending player."
/// (Falkenrath Perforator, texto real, 29/08/2026) — antes desta regra a
/// vítima reprovava com `objeto 'defending player'` porque `parse_player_
/// phrase` não conhecia a frase e o despachante de dano caía para o caminho
/// de objeto, que também não sabe ler jogador nenhum.
#[test]
fn defending_player_e_o_jogador_do_ataque() {
    let out = compile_card(
        &creature(
            "Falkenrath Perforator",
            "2",
            "1",
            "Whenever this creature attacks, it deals 1 damage to defending player.",
        ),
        0,
    );
    assert!(out.playable, "{:?}", out.reason);
    let (_, ability) = out
        .def
        .triggered()
        .find(|(_, a)| matches!(a.trigger, TriggerCondition::Attacks(_)))
        .expect("gatilho de ataque");
    assert_eq!(
        ability.effect,
        Effect::DealDamageToPlayer { amount: Value::Const(1), player: PlayerRef::TriggerPlayer }
    );
}

/// Waterknot, texto oracle real conferido em `data/catalog.db` (29/08/2026).
///
/// Buraco que o revisor da rodada 13 achou, fechou com um teste ad-hoc e
/// **reverteu**: `crates/mtg-core/tests/interactions_does_not_untap.rs` prova
/// que o MOTOR respeita `does_not_untap`, mas monta o `Ability::Static` à mão
/// em Rust. Nada exercitava `static_ability::does_not_untap` pelo parser, e o
/// mecanismo inteiro poderia perder o chamador sem nenhum teste vermelho — que
/// é exatamente como `mark_trigger_body` ficou inerte por rodadas a fio.
///
/// A frase é a TERCEIRA da carta: as duas antes dela ("Enchant creature" e o
/// gatilho de entrada) têm de compilar juntas, senão o teste passaria por uma
/// carta que nem chega ao reconhecedor novo.
#[test]
fn aura_que_impede_desvirar_compila_pelo_parser_de_verdade() {
    let c = card(
        "Waterknot",
        "Enchantment",
        "{1}{U}{U}",
        "Enchant creature\nWhen this Aura enters, tap enchanted creature.\n\
         Enchanted creature doesn't untap during its controller's untap step.",
    );
    let out = compile_card(&c, 0);
    assert!(out.playable, "motivo: {:?}", out.reason);
    assert!(
        out.def
            .abilities
            .iter()
            .any(|a| matches!(a, Ability::Static(s) if s.modification == StaticMod::DoesNotUntap)),
        "esperava StaticMod::DoesNotUntap entre as habilidades, veio {:?}",
        out.def.abilities
    );
}

/// Grim Monolith, texto oracle real conferido em `data/catalog.db`
/// (29/08/2026) — rodada 14. Forma IRMÃ de Waterknot: em vez de "enchanted
/// creature ... its controller's untap step" (Aura falando do hospedeiro), a
/// fonte fala de SI MESMA com "your untap step" — 37 cartas do catálogo
/// (Basalt Monolith, Mana Vault, Nettle Sentinel e o resto da família) usavam
/// exatamente esta frase e continuavam bloqueadas até esta rodada porque
/// `does_not_untap` só casava o sufixo "its controller's". As duas outras
/// linhas (habilidade de mana e a ativada que desvira) já eram suportadas —
/// isolam que o ganho é mesmo a estática nova, não o resto da carta.
#[test]
fn fonte_que_fala_de_si_mesma_nao_desvira_com_your_untap_step() {
    let c = card(
        "Grim Monolith",
        "Artifact",
        "{2}",
        "This artifact doesn't untap during your untap step.\n\
         {T}: Add {C}{C}{C}.\n\
         {4}: Untap this artifact.",
    );
    let out = compile_card(&c, 0);
    assert!(out.playable, "motivo: {:?}", out.reason);
    assert!(
        out.def
            .abilities
            .iter()
            .any(|a| matches!(a, Ability::Static(s) if s.modification == StaticMod::DoesNotUntap)),
        "esperava StaticMod::DoesNotUntap entre as habilidades, veio {:?}",
        out.def.abilities
    );
}

/// Take into Custody, texto oracle real (`data/catalog.db`, 29/08/2026) — a
/// forma "next untap step" (CR 611/603) é efeito DE UMA VEZ, não estática
/// permanente, e a costura desta rodada NÃO mexeu nela: o motor JÁ a executa
/// por inteiro desde antes (`Effect::Freeze`, `Characteristics::frozen` em
/// `crates/mtg-core/src/state.rs:106`, consumido em
/// `engine/turn.rs::untap_permanent:498`) e o parser já a reconhecia
/// (`effect_object::freeze`, forma singular). Este teste só prova pela porta
/// da frente algo que os testes internos de `effect_object.rs`
/// (`freeze_singular_form_is_unaffected_by_the_plural_addition`, com outro
/// nome de carta) já cobriam — para não reintroduzir por engano a suposição
/// de que esta família estava faltando.
#[test]
fn next_untap_step_ja_e_efeito_de_uma_vez_executado_pelo_motor() {
    let c = card(
        "Take into Custody",
        "Instant",
        "{1}{W}",
        "Tap target creature. It doesn't untap during its controller's next untap step.",
    );
    let out = compile_card(&c, 0);
    assert!(out.playable, "motivo: {:?}", out.reason);
    assert_eq!(
        out.def.spell_effect,
        Some(Effect::Sequence(vec![
            Effect::Tap { target: ObjRef::Target(0) },
            Effect::Freeze { target: ObjRef::Target(0) },
        ]))
    );
}

/// Kashi-Tribe Warriors, texto oracle real (`data/catalog.db`, 29/08/2026) —
/// rodada 14. `effect_object::freeze` (SINGULAR) assumia sempre
/// `ObjRef::Target(0)` e reprovava com "sem alvo anterior único" toda vez que
/// "it"/"that creature" retomava o ANTECEDENTE DE GATILHO em vez de um alvo
/// explícito — caso deste ciclo inteiro (Kashi-Tribe Warriors/Elite/Reaver,
/// Matsu-Tribe Birdstalker/Decoy/Sniper, Orochi Ranger, Frostwalk Bastion,
/// Quiet Contemplation, Code of Constraint, Triton Tactics — 12 cartas no
/// catálogo com "... and it doesn't untap during its controller's next untap
/// step"). Corrigido delegando o sujeito a `parse_object_phrase`, a MESMA
/// anáfora que `tap`/`untap` já usam — resolve tanto alvo explícito quanto
/// antecedente de gatilho sem reimplementar a escolha.
#[test]
fn tap_e_freeze_na_mesma_oracao_resolvem_o_antecedente_de_gatilho() {
    let c = creature(
        "Kashi-Tribe Warriors",
        "2",
        "2",
        "Whenever this creature deals combat damage to a creature, tap that creature and it doesn't untap during its controller's next untap step.",
    );
    let out = compile_card(&c, 0);
    assert!(out.playable, "motivo: {:?}", out.reason);
    let (_, ability) = out
        .def
        .triggered()
        .find(|(_, a)| matches!(a.trigger, TriggerCondition::DealsCombatDamage(_)))
        .expect("gatilho de dano de combate");
    assert_eq!(
        ability.effect,
        Effect::Sequence(vec![
            Effect::Tap { target: ObjRef::TriggerSource },
            Effect::Freeze { target: ObjRef::TriggerSource },
        ])
    );
}

/// Acha a `Conditional` dentro do efeito de uma habilidade ativada — os testes
/// da família abaixo não fixam a POSIÇÃO dela na `Sequence`, só a existência,
/// porque a primeira sentença ("look at the top card") pode ganhar mais efeitos
/// sem que a leitura da segunda mude.
fn condicional_da_ativada(out: &super::Compiled) -> (&Condition, &Effect) {
    let ability = out
        .def
        .abilities
        .iter()
        .find_map(|a| match a {
            Ability::Activated(a) => Some(a),
            _ => None,
        })
        .expect("esperava habilidade ativada");
    let sequencia = match &ability.effect {
        Effect::Sequence(list) => list.as_slice(),
        outro => std::slice::from_ref(outro),
    };
    sequencia
        .iter()
        .find_map(|e| match e {
            Effect::Conditional { cond, then_do, .. } => Some((cond, then_do.as_ref())),
            _ => None,
        })
        .expect("esperava efeito condicional na sequência")
}

/// Dryad Greenseeker, texto oracle real conferido em `data/catalog.db`
/// (29/08/2026): `{T}: Look at the top card of your library. If it's a land
/// card, you may reveal it and put it into your hand.`
///
/// O que este teste protege é a leitura de **"it"**, não a de "land card": o
/// "it" da segunda sentença é a carta que a PRIMEIRA olhou —
/// `ObjRef::Remembered(0)`, gravado por `Effect::RevealTopOfLibrary`
/// (`engine/resolve.rs:1013`, `ctx.remembered.extend(cards)`) — e não a fonte
/// da habilidade, que é para onde o caminho genérico de condição resolveria
/// qualquer "it's" solto depois de normalizar a contração.
///
/// As duas leituras produzem `Condition::Matches` com o MESMO `Filter` e
/// NENHUMA das duas falha em compilar. Por isso a diferença não aparece como
/// erro, só como carta que pergunta a coisa errada em silêncio — e por isso
/// `effect::if_then` tenta `reveal_top_card_if_type` ANTES do genérico, em vez
/// de como recuperação de um `Err` dele.
#[test]
fn olhar_topo_e_puxar_pergunta_da_carta_olhada_nao_da_fonte() {
    let c = card(
        "Dryad Greenseeker",
        "Creature",
        "{1}{G}",
        "{T}: Look at the top card of your library. If it's a land card, \
         you may reveal it and put it into your hand.",
    );
    let out = compile_card(&c, 0);
    assert!(out.playable, "motivo: {:?}", out.reason);

    let (cond, then_do) = condicional_da_ativada(&out);
    let Condition::Matches(alvo, _) = cond else {
        panic!("esperava Condition::Matches, veio {cond:?}");
    };
    assert_eq!(
        *alvo,
        ObjRef::Remembered(0),
        "a condição tem de olhar a carta REVELADA, não a fonte da habilidade"
    );
    let Effect::May { do_, .. } = then_do else {
        panic!("'you may' tem de virar Effect::May, veio {then_do:?}");
    };
    assert_eq!(**do_, Effect::ReturnToHand { target: ObjRef::Remembered(0) });
}

/// Frost Augur, texto oracle real: `{S}, {T}: Look at the top card of your
/// library. If it's a snow card, you may reveal it and put it into your hand.`
///
/// Mesma família, sintagma de tipo diferente — é o que prova que o léxico veio
/// de `search::search_noun_phrase` (o mesmo de "search your library for a
/// \<tipo\> card") em vez de uma lista curta duplicada no reconhecedor.
#[test]
fn olhar_topo_aceita_tipo_que_a_busca_ja_sabia_ler() {
    let c = card(
        "Frost Augur",
        "Snow Creature",
        "{U}",
        "{S}, {T}: Look at the top card of your library. If it's a snow card, \
         you may reveal it and put it into your hand.",
    );
    let out = compile_card(&c, 0);
    assert!(out.playable, "motivo: {:?}", out.reason);
    let (cond, _) = condicional_da_ativada(&out);
    assert!(
        matches!(cond, Condition::Matches(ObjRef::Remembered(0), _)),
        "veio {cond:?}"
    );
}

/// A variante com cemitério fica FORA de propósito, e este teste existe para
/// que continue ficando.
///
/// "If you don't put the card into your hand, you may put it into your
/// graveyard" (Archghoul of Thraben, Sarinth Steelseeker, Territory Culler)
/// pede mover `Remembered(0)` para o cemitério, e o único efeito genérico de
/// cemitério por `ObjRef` é `Effect::DiscardObject`, que exige a carta estar na
/// MÃO (`engine/turn.rs::discard_card`). Aceitá-la hoje produziria carta
/// jogável cuja segunda metade não faz NADA, em silêncio — pior que a carta
/// não existir.
#[test]
fn olhar_topo_com_ramo_de_cemiterio_continua_fora() {
    let c = card(
        "Fake Territory Culler",
        "Creature",
        "{2}{G}",
        "{T}: Look at the top card of your library. If it's a land card, \
         you may reveal it and put it into your hand. If you don't put the \
         card into your hand, you may put it into your graveyard.",
    );
    let out = compile_card(&c, 0);
    assert!(
        !out.playable,
        "o ramo de cemitério ainda não tem IR; aceitar aqui vira metade inerte"
    );
}

// -----------------------------------------------------------------------
// O topo da biblioteca como objeto (rodada 14)
//
// Até aqui só existia `ObjRef::Remembered(0)`, e ele só vale DEPOIS de uma
// revelação na mesma `Sequence` (a família acima). "Exile the top card of
// your library." não revela nada antes — o objeto tinha de nascer como
// referência por si só. `ObjRef::TopOfLibrary` (`mtg-core/src/ir.rs`) mais a
// resolução em `engine/query.rs::resolve_objects` são essa costura; quem
// reconhece a frase é `compile::selector::parse_top_of_library_phrase`.
// -----------------------------------------------------------------------

/// "Exile the top card of your library." (Theater of Horrors, texto real,
/// 29/08/2026, primeira frase isolada) — a forma mais comum do bloqueio
/// "objeto 'the top card of your library'" (67 cartas medidas em
/// 29/08/2026).
#[test]
fn exila_o_topo_da_propria_biblioteca_como_objeto() {
    let c = card(
        "Fake Theater of Horrors",
        "Enchantment",
        "{2}{R}",
        "At the beginning of your upkeep, exile the top card of your library.",
    );
    let out = compile_card(&c, 0);
    assert!(out.playable, "motivo: {:?}", out.reason);
    let Some(Ability::Triggered(t)) = out.def.abilities.first() else {
        panic!("esperava gatilho, veio {:?}", out.def.abilities);
    };
    assert!(
        matches!(t.trigger, TriggerCondition::BeginningOfUpkeep(PlayerRef::You)),
        "veio {:?}",
        t.trigger
    );
    assert_eq!(
        t.effect,
        Effect::Exile { target: ObjRef::TopOfLibrary(PlayerRef::You), until_source_leaves: false }
    );
}

/// "Whenever you cast a blue spell, exile the top card of target player's
/// library." (Circu, Dimir Lobotomist, texto real, 29/08/2026, primeira
/// frase isolada) — a posse por extenso escolhe um ALVO de verdade, pelo
/// MESMO [`super::selector::parse_player_phrase`] que já resolve "target
/// player" em posição de sujeito.
#[test]
fn exila_o_topo_da_biblioteca_de_um_alvo() {
    let c = card(
        "Fake Circu",
        "Creature \u{2014} Human Wizard",
        "{2}{U}{U}",
        "Whenever you cast a blue spell, exile the top card of target player's library.",
    );
    let out = compile_card(&c, 0);
    assert!(out.playable, "motivo: {:?}", out.reason);
    let Some(Ability::Triggered(t)) = out.def.abilities.first() else {
        panic!("esperava gatilho, veio {:?}", out.def.abilities);
    };
    assert_eq!(t.targets.len(), 1, "'target player' tem de virar alvo de verdade");
    assert!(
        matches!(t.targets[0].kind, TargetKind::Player(PlayerRef::Each)),
        "veio {:?}",
        t.targets[0].kind
    );
    assert_eq!(
        t.effect,
        Effect::Exile {
            target: ObjRef::TopOfLibrary(PlayerRef::Target(0)),
            until_source_leaves: false
        }
    );
}

/// "At the beginning of your upkeep, exile the top card of each opponent's
/// library." (Stolen Strategy, texto real, 29/08/2026, primeira frase
/// isolada) — posse coletiva: um objeto POR oponente, resolvido em
/// `engine/query.rs::resolve_objects`.
#[test]
fn exila_o_topo_da_biblioteca_de_cada_oponente() {
    let c = card(
        "Fake Stolen Strategy",
        "Enchantment",
        "{2}{U}{R}",
        "At the beginning of your upkeep, exile the top card of each opponent's library.",
    );
    let out = compile_card(&c, 0);
    assert!(out.playable, "motivo: {:?}", out.reason);
    let Some(Ability::Triggered(t)) = out.def.abilities.first() else {
        panic!("esperava gatilho, veio {:?}", out.def.abilities);
    };
    assert_eq!(
        t.effect,
        Effect::Exile {
            target: ObjRef::TopOfLibrary(PlayerRef::Opponents),
            until_source_leaves: false
        }
    );
}

/// "Exile the top card of each player's library." (Lidless Gaze, texto
/// real, 29/08/2026, primeira frase isolada) — mesma família, agora como
/// efeito de MÁGICA, não de habilidade: prova que o objeto novo entra por
/// `parse_object_phrase` de verdade, não por um atalho só de gatilho.
#[test]
fn exila_o_topo_da_biblioteca_de_cada_jogador_como_magica() {
    let c = card(
        "Fake Lidless Gaze",
        "Instant",
        "{1}{U}{B}",
        "Exile the top card of each player's library.",
    );
    let out = compile_card(&c, 0);
    assert!(out.playable, "motivo: {:?}", out.reason);
    assert_eq!(
        out.def.spell_effect,
        Some(Effect::Exile {
            target: ObjRef::TopOfLibrary(PlayerRef::Each),
            until_source_leaves: false
        })
    );
}

/// "When ~ deals combat damage to an opponent, exile the top card of that
/// player's library." (The Magic Bandit, texto real, 29/08/2026, primeira
/// frase isolada) — "that player" retoma o jogador do EVENTO de dano
/// (`PlayerRef::TriggerPlayer`), não um alvo escolhido: prova que a posse
/// anafórica reaproveita `parse_player_phrase` do mesmo jeito que a família
/// de jogador já faz em posição de sujeito.
#[test]
fn exila_o_topo_da_biblioteca_de_quem_foi_atingido() {
    let c = card(
        "The Magic Bandit",
        "Creature \u{2014} Human Rogue",
        "{2}{U}{R}",
        "When The Magic Bandit deals combat damage to an opponent, exile \
         the top card of that player's library.",
    );
    let out = compile_card(&c, 0);
    assert!(out.playable, "motivo: {:?}", out.reason);
    let Some(Ability::Triggered(t)) = out.def.abilities.first() else {
        panic!("esperava gatilho, veio {:?}", out.def.abilities);
    };
    assert_eq!(
        t.effect,
        Effect::Exile {
            target: ObjRef::TopOfLibrary(PlayerRef::TriggerPlayer),
            until_source_leaves: false
        }
    );
}

/// "Exile the top card of your library face down." (Bomat Courier, texto
/// real, 29/08/2026, frase do meio isolada) continua reprovando DE
/// PROPÓSITO: virar carta face para baixo muda a característica dela para
/// 2/2 incolor sem nome (CR 707), e o motor não tem efeito para isso —
/// `ObjectState::face_down` (`mtg-core/src/state.rs:99`) existe, mas nada o
/// liga em `true` em lugar nenhum do motor. Aceitar a frase e ignorar o
/// "face down" mostraria a carta virada para cima, que é outro jogo.
#[test]
fn exilar_face_para_baixo_continua_fora() {
    let c = card(
        "Fake Bomat Courier",
        "Creature \u{2014} Rebel",
        "{R}",
        "Whenever this creature attacks, exile the top card of your library face down.",
    );
    let out = compile_card(&c, 0);
    assert!(
        !out.playable,
        "face para baixo pede um estado (2/2 incolor sem nome) que o motor não tem"
    );
    assert_eq!(
        out.reason.as_deref(),
        Some("objeto 'the top card of your library face down'"),
        "trava a recusa: a frase continua caindo no motivo genérico de objeto"
    );
}

/// "Manifest the top card of your library." (Sultai Emissary, texto real,
/// 29/08/2026) continua fora: `manifest` (CR 701.40) não tem `Effect` em
/// `ir.rs`, e nenhum lugar do motor liga `ObjectState::face_down` em `true`
/// (mesmo endereço do teste acima).
#[test]
fn manifestar_o_topo_da_biblioteca_continua_fora() {
    let c = card(
        "Fake Sultai Emissary",
        "Creature \u{2014} Naga Warrior",
        "{1}{B}{G}",
        "When this creature dies, manifest the top card of your library.",
    );
    let out = compile_card(&c, 0);
    assert!(!out.playable, "manifest não tem IR no motor");
}

/// "Exile the top card of your library. Until end of turn, you may play
/// that card." (Abbot of Keral Keep, texto real, 29/08/2026, segunda frase
/// isolada) continua INTEIRA fora, mesmo depois de `ObjRef::TopOfLibrary`
/// existir: a primeira sentença agora compila sozinha, mas "you may play
/// that card" pede lançar uma carta de FORA da mão — não existe
/// `Effect::Cast`/`Effect::Play` em `ir.rs` (só habilidade de mana e o fluxo
/// normal de `engine/cast.rs`, que já pressupõe a carta na mão). Este teste
/// é o que prova que esta costura NÃO deixa a família de "impulse draw"
/// (a maioria das 67 cartas medidas) compilar mentindo — só destrava a
/// referência ao objeto, não o "pode jogar depois".
#[test]
fn exilar_e_poder_jogar_depois_continua_fora_por_inteiro() {
    let c = card(
        "Fake Abbot of Keral Keep",
        "Creature \u{2014} Human Monk",
        "{1}{R}",
        "When this creature enters, exile the top card of your library. \
         Until end of turn, you may play that card.",
    );
    let out = compile_card(&c, 0);
    assert!(
        !out.playable,
        "'you may play that card' ainda não tem efeito no motor (lançar de fora da mão)"
    );
    assert_ne!(
        out.reason.as_deref(),
        Some("objeto 'the top card of your library'"),
        "a referência ao objeto já compila sozinha; o que falta agora é OUTRA coisa"
    );
}

// ---------------------------------------------------------------------------
// "This spell can't be countered" (CR 701.5c) — rodada 14
// ---------------------------------------------------------------------------

/// Texto real do catálogo (`data/catalog.db`, coluna `oracle_text`), lido em
/// 29/08/2026 — Regra 4 do orquestrador: texto de oráculo vem do banco, nunca
/// da memória. "This spell can't be countered." é a forma de longe mais
/// comum das 52 cartas que travavam por este motivo exato.
#[test]
fn carnage_tyrant_this_spell_cant_be_countered_becomes_keyword() {
    let mut c = card(
        "Carnage Tyrant",
        "Creature \u{2014} Dinosaur",
        "{4}{G}{G}",
        "This spell can't be countered.\nTrample, hexproof",
    );
    c.power = Some("7".to_string());
    c.toughness = Some("6".to_string());
    let out = compile_card(&c, 0);
    assert!(out.playable, "motivo: {:?}", out.reason);
    let kws: Vec<&Keyword> = out.def.keywords().collect();
    assert_eq!(
        kws,
        vec![&Keyword::CantBeCountered, &Keyword::Trample, &Keyword::Hexproof],
        "as três palavras-chave têm de sobreviver na ordem impressa"
    );
}

/// A forma que nomeia a própria carta em vez de dizer "this spell":
/// `substitute_name` troca "Test Beast" por "~" antes de qualquer
/// reconhecedor ver a frase, e "~ can't be countered" tem de casar a mesma
/// `Keyword::CantBeCountered` — mesma regra (CR 701.5c), outra superfície.
///
/// Sintética de propósito: no catálogo real, a única carta que usa esta forma
/// isolada (sem "this spell") é Kevin, Questing Dragon, e ela combina a
/// cláusula com "devour 2" na mesma linha — coberta, ainda travada, pelo
/// teste `kevin_devour_combo_ainda_nao_joga` logo abaixo. Este teste isola a
/// forma "~ can't be countered" sozinha, sem o Devour que não existe no
/// motor, para provar que o reconhecedor da FORMA está certo independente do
/// vizinho que falta.
#[test]
fn self_named_cant_be_countered_becomes_the_same_keyword() {
    let c = creature("Test Beast", "3", "3", "Test Beast can't be countered.");
    let out = compile_card(&c, 0);
    assert!(out.playable, "motivo: {:?}", out.reason);
    let kws: Vec<&Keyword> = out.def.keywords().collect();
    assert_eq!(kws, vec![&Keyword::CantBeCountered]);
}

/// Kevin, Questing Dragon — texto real do catálogo, lido em 29/08/2026.
/// "Kevin can't be countered, devour 2" normaliza para "~ can't be
/// countered, devour 2"; `keyword::split_items` separa as duas cláusulas
/// pela vírgula e cada uma precisa reconhecer sozinha (`parse_keyword_line`
/// só aceita a linha inteira quando TODO item reconhece). A primeira agora
/// casa `Keyword::CantBeCountered`; a segunda, "devour 2", continua sem
/// reconhecedor — `Keyword::Devour` não existe em
/// `crates/mtg-core/src/ir.rs` (grep confirma: zero ocorrências de "Devour"
/// em `mtg-core` ou `mtg-import`) — então a carta continua RECUSADA. Recusa
/// com endereço, não aceitação que mente.
#[test]
fn kevin_devour_combo_ainda_nao_joga() {
    let c = creature(
        "Kevin, Questing Dragon",
        "5",
        "5",
        "Kevin can't be countered, devour 2\n\
         Flying, mountainwalk, rampage 2, bushido 2, trample over planeswalkers\n\
         Damage can't be prevented.\n\
         Players can't gain life.\n\
         Whenever Kevin deals combat damage to a player, gain control of target land \
         that player controls. Untap it.",
    );
    let out = compile_card(&c, 0);
    assert!(
        !out.playable,
        "'devour 2' não tem IR (Keyword::Devour não existe); \
         aceitar a carta inteira por causa da meia linha reconhecida mentiria"
    );
}

/// Prowling Serpopard — texto real do catálogo, lido em 29/08/2026. É outra
/// carta ("this spell can't be countered" na PRÓPRIA mágica), mas o segundo
/// parágrafo é uma família DIFERENTE: "Creature spells you control can't be
/// countered" CONCEDE a outras mágicas uma imunidade que esta costura não
/// cobre — o alvo é qualquer mágica de criatura que o controlador lance
/// depois, não a própria Prowling Serpopard, e isso pede um efeito contínuo
/// de concessão que não existe.
///
/// RECUSADA de propósito, com endereço do que falta: nenhuma variante de
/// `mtg_core::ir::Effect`/`StaticMod` concede "não pode ser anular" a um
/// FILTRO de mágicas (`crates/mtg-core/src/ir.rs`), e
/// `crates/mtg-import/src/compile/static_ability.rs` não tem reconhecedor
/// para "\<filtro\> spells you control can't be countered". Aceitar a carta
/// aqui faria "Creature spells you control can't be countered" virar
/// decoração — a segunda mágica de criatura seria anulada normalmente.
#[test]
fn prowling_serpopard_grant_family_ainda_fora_de_escopo() {
    let c = card(
        "Prowling Serpopard",
        "Creature \u{2014} Cat Snake",
        "{1}{G}{G}",
        "This spell can't be countered.\nCreature spells you control can't be countered.",
    );
    let out = compile_card(&c, 0);
    assert!(
        !out.playable,
        "conceder imunidade a OUTRAS mágicas é família diferente da desta \
         costura (só a própria mágica); motivo: {:?}",
        out.reason
    );
}

// -----------------------------------------------------------------------
// Costura "Um Value que sabe contar" (rodada 15): "for each"/"where x is"
// presos na VÍTIMA de dano, não no número. CR 608.2 continua mandando
// calcular no momento da RESOLUÇÃO — os dois `Value::Count` abaixo são
// avaliados por `engine/query.rs::eval_value` quando o efeito roda, nunca no
// lançamento; o teste de PARTIDA que prova esse momento (não só o IR) vive em
// `crates/mtg-core/tests/`. Ver `amount::strip_trailing_for_each` e
// `amount::strip_trailing_where_x_is` para a gramática.
// -----------------------------------------------------------------------

/// Lotleth Giant, texto real do catálogo: "it deals 1 damage to target
/// opponent for each creature card in your graveyard." Antes desta rodada a
/// vítima capturada por `effect::damage` era "target opponent for each
/// creature card in your graveyard" inteira, e o analisador de jogador
/// reprovava com o motivo `substantivo 'opponent'` — a cláusula de contagem
/// nunca chegava a virar `Value`, e a carta ficava de fora achando que o
/// problema era o SUBSTANTIVO, não a composição.
#[test]
fn dano_multiplicado_por_for_each_preso_na_vitima() {
    let c = card(
        "Lotleth Giant",
        "Creature \u{2014} Zombie Giant",
        "{5}{B}{B}",
        "Undergrowth \u{2014} When this creature enters, it deals 1 damage to target opponent for each creature card in your graveyard.",
    );
    let out = compile_card(&c, 0);
    assert!(out.playable, "{:?}", out.reason);
    let Some(Ability::Triggered(tr)) = out.def.abilities.first() else {
        panic!("esperava gatilho, veio {:?}", out.def.abilities)
    };
    assert_eq!(
        tr.effect,
        Effect::DealDamageToPlayer {
            amount: Value::Count(Selector {
                zone: ZoneScope::Graveyard,
                filter: Filter::HasType(CardType::Creature),
                owner_scope: Some(PlayerRef::You),
                max: None,
            }),
            // "target opponent" empurra um alvo de jogador — o mesmo formato
            // de qualquer outro "target <jogador>" do catálogo — em vez de
            // `PlayerRef::Opponents` fixo, que seria a leitura de "each
            // opponent" sem escolha.
            player: PlayerRef::Target(0),
        }
    );
}

/// Chain Reaction, texto real: "Chain Reaction deals X damage to each
/// creature, where X is the number of creatures on the battlefield." A
/// cláusula "where X is ..." gruda em "each creature," (com a vírgula), e
/// antes desta rodada o analisador de conjunto reprovava com `substantivo
/// 'creature,'` — a vírgula sobrando não é o problema real, é só o sintoma de
/// a cláusula de contagem ainda estar colada na vítima.
#[test]
fn dano_definido_por_where_x_is_preso_na_vitima() {
    let c = card(
        "Chain Reaction",
        "Sorcery",
        "{3}{R}{R}",
        "Chain Reaction deals X damage to each creature, where X is the number of creatures on the battlefield.",
    );
    let out = compile_card(&c, 0);
    assert!(out.playable, "{:?}", out.reason);
    let Some(Effect::DealDamage { amount, target: ObjRef::All(sel) }) = &out.def.spell_effect
    else {
        panic!("esperava dano em conjunto, veio {:?}", out.def.spell_effect)
    };
    assert_eq!(sel.filter, Filter::HasType(CardType::Creature));
    assert_eq!(
        *amount,
        Value::Count(Selector {
            zone: ZoneScope::Battlefield,
            filter: Filter::HasType(CardType::Creature),
            owner_scope: None,
            max: None,
        })
    );
}

/// Scourge of Valkas, texto real: "it deals X damage to any target, where X
/// is the number of Dragons you control." A vítima aqui é "any target" — a
/// forma mais comum de alvo solto do catálogo — e precisa sair da cláusula
/// LIMPA (sem o ", where x is ..." colado) antes de `deal_to` comparar com o
/// literal "any target"; sem a limpeza a comparação nunca bate e a carta
/// reprova tentando ler a frase inteira como sintagma de objeto.
#[test]
fn dano_any_target_com_where_x_is_preso_na_vitima() {
    let c = card(
        "Scourge of Valkas",
        "Creature \u{2014} Dragon",
        "{4}{R}{R}",
        "Flying\nWhenever this creature or another Dragon you control enters, it deals X damage to any target, where X is the number of Dragons you control.\n{R}: This creature gets +1/+0 until end of turn.",
    );
    let out = compile_card(&c, 0);
    assert!(out.playable, "{:?}", out.reason);
    // Índice 1: "Flying" ocupa a posição 0 como `Ability::Keyword`.
    let Some(Ability::Triggered(tr)) = out.def.abilities.get(1) else {
        panic!("esperava gatilho na posição 1, veio {:?}", out.def.abilities)
    };
    let Effect::DealDamage { amount, target: ObjRef::Target(_) } = &tr.effect else {
        panic!("esperava dano em alvo solto, veio {:?}", tr.effect)
    };
    assert_eq!(
        *amount,
        Value::Count(Selector {
            zone: ZoneScope::Battlefield,
            filter: Filter::HasSubtype("Dragon".to_string()),
            owner_scope: Some(PlayerRef::You),
            max: None,
        })
    );
}

/// Negativo: "2 damage ..., where x is ..." não tem X nenhum para a cláusula
/// substituir — o número da frente já é uma constante. Aceitar aqui
/// silenciosamente descartaria a cláusula (a carta causaria sempre 2, nunca a
/// contagem) ou a multiplicaria por engano; a resposta certa é reprovar a
/// frase inteira, com o motivo apontando para a quantidade original.
#[test]
fn where_x_is_sem_x_na_frente_reprova() {
    let c = card(
        "Teste Sem X",
        "Sorcery",
        "{1}{R}",
        "Teste Sem X deals 2 damage to target creature, where x is the number of Elves you control.",
    );
    let out = compile_card(&c, 0);
    assert!(!out.playable, "sem 'x' na frente não há o que a cláusula substitua");
    assert_eq!(out.reason.as_deref(), Some("quantidade '2'"));
}

/// "cards named ~ in your graveyard" (Galvanic Bombardment, depois de
/// `text::substitute_name` trocar o nome próprio por "~": "X is 2 plus the
/// number of cards named ~ in your graveyard."). `Filter::HasName` JÁ EXISTE
/// em `crates/mtg-core/src/ir.rs` e já é avaliado
/// (`engine/query.rs::eval_filter`) — `search.rs::search_noun_phrase` até usa
/// para "search for a card named X". O que falta é DUAS coisas na posição de
/// CONTAGEM (`amount.rs::parse_card_filter`, chamado por `count_of`):
/// (1) nenhum ramo reconhece "named X" ali, só tipo/subtipo/qualificador; e
/// (2) mesmo com o ramo, "named ~" é uma ARMADILHA que `search_noun_phrase`
/// já documenta e recusa de propósito — `Filter::HasName("~")` comparado
/// contra `view.name()` NUNCA bate (nenhum objeto se chama literalmente
/// "~"), porque o motor não sabe que "~" aqui significa "o mesmo nome da
/// fonte" (CR 201.4 compara nomes reais, e nada resolve "~" de volta ao nome
/// impresso na hora do `eval_filter`). Aceitar sem esta segunda parte faria a
/// contagem valer sempre zero, em silêncio.
///
/// A cláusula "where x is" e a soma "2 plus ..." já funcionam (a mesma
/// composição provada acima) — o que falta é só o filtro de nome, com a
/// mesma guarda de auto-referência que `search.rs` já tem.
/// Endereço: `crates/mtg-import/src/compile/amount.rs::parse_card_filter`
/// (ramo "named" novo) espelhando `search.rs::search_noun_phrase`'s guarda de
/// "~".
#[test]
fn cartas_com_nome_proprio_no_filtro_ainda_fora_de_escopo() {
    let c = card(
        "Galvanic Bombardment",
        "Sorcery",
        "{R}",
        "Galvanic Bombardment deals X damage to target creature, where X is 2 plus the number of cards named Galvanic Bombardment in your graveyard.",
    );
    let out = compile_card(&c, 0);
    assert_eq!(
        out.reason.as_deref(),
        Some("sintagma de carta 'cards named ~'"),
        "se isto mudar de motivo, o filtro de nome pode ter nascido — \
         documentar onde antes de apagar este teste"
    );
}

/// Honored Dreyleader, texto real: "put a +1/+1 counter on it for each other
/// Squirrel and/or Food you control." A MESMA cláusula presa ao alvo do
/// marcador (não ao número) que `effect::damage` já corrige acima — aqui em
/// `effect_object::counter_effect`, que "put a/N counter(s) on X" usa. Antes
/// desta rodada "it for each other Squirrel and/or Food you control" ia
/// inteiro para `parse_object_phrase` como sintagma de alvo.
#[test]
fn contador_multiplicado_por_for_each_preso_no_alvo() {
    let c = card(
        "Honored Dreyleader",
        "Creature \u{2014} Squirrel",
        "{3}{G}",
        "Trample\nWhen this creature enters, put a +1/+1 counter on it for each other Squirrel and/or Food you control.",
    );
    let out = compile_card(&c, 0);
    assert!(out.playable, "{:?}", out.reason);
    // Índice 1: "Trample" ocupa a posição 0 como `Ability::Keyword`.
    let Some(Ability::Triggered(tr)) = out.def.abilities.get(1) else {
        panic!("esperava gatilho na posição 1, veio {:?}", out.def.abilities)
    };
    assert_eq!(
        tr.effect,
        Effect::AddCounters {
            // "it" retoma o objeto do próprio gatilho de entrada, não
            // `SelfObject` direto — o mesmo antecedente que `~'s power` etc.
            // resolveriam diferente (ver `amount::characteristic_of`).
            target: ObjRef::TriggerObject,
            kind: CounterKind::PlusOnePlusOne,
            // "other" da primeira alternativa vale para a lista inteira
            // (`selector.rs::distribute_other`, 12/10/2026): antes ele só se
            // prendia a "Squirrel" e a fonte contava como "Food" de si mesma.
            count: Value::Count(Selector {
                zone: ZoneScope::Battlefield,
                filter: Filter::Or(vec![
                    Filter::And(vec![Filter::IsOther, Filter::HasSubtype("Squirrel".to_string())]),
                    Filter::And(vec![Filter::IsOther, Filter::HasSubtype("Food".to_string())]),
                ]),
                owner_scope: Some(PlayerRef::You),
                max: None,
            }),
        }
    );
}

/// A mesma composição de dano multiplicado por "for each" (ver
/// `dano_multiplicado_por_for_each_preso_na_vitima`, com Lotleth Giant), só
/// com o número da frente sendo uma constante MAIOR que 1 — "2 damage ... for
/// each Mountain you control" (o mesmo formato de Black Market Tycoon: "deals
/// 2 damage to you for each Treasure you control", texto real; usa Mountain
/// aqui porque "Treasure" não está no léxico de subtipo de
/// `selector.rs::SUBTYPES` — gap de VOCABULÁRIO, não desta costura). Prova que
/// a multiplicação (`Value::Mul`), não só a substituição direta, funciona
/// quando a cláusula gruda na vítima.
#[test]
fn dano_com_constante_multiplicada_por_for_each_preso_na_vitima() {
    let c = card(
        "Teste Multiplicador",
        "Creature \u{2014} Human Rogue",
        "{2}{B}",
        "At the beginning of your upkeep, this creature deals 2 damage to you for each Mountain you control.",
    );
    let out = compile_card(&c, 0);
    assert!(out.playable, "{:?}", out.reason);
    let Some(Ability::Triggered(tr)) = out.def.abilities.first() else {
        panic!("esperava gatilho, veio {:?}", out.def.abilities)
    };
    assert_eq!(
        tr.effect,
        Effect::DealDamageToPlayer {
            amount: Value::Mul(
                Box::new(Value::Const(2)),
                Box::new(Value::Count(Selector {
                    zone: ZoneScope::Battlefield,
                    filter: Filter::HasSubtype("Mountain".to_string()),
                    owner_scope: Some(PlayerRef::You),
                    max: None,
                })),
            ),
            player: PlayerRef::You,
        }
    );
}

/// Lightning Storm, texto real (só a primeira frase — a segunda tem
/// habilidade ativada com custo "Discard a land card:" que
/// `crate::compile::cost` ainda não lê, bloqueio de OUTRA família, não
/// desta): "deals X damage to any target, where X is 3 plus the number of
/// charge counters on Lightning Storm." Prova que `sum_of` ("3 plus ...") e
/// `Value::CountersOn` já existentes compõem com a cláusula presa à vítima
/// ("any target, where x is...") sem conflito.
#[test]
fn dano_soma_com_where_x_is_preso_na_vitima() {
    let c = card(
        "Lightning Storm",
        "Instant",
        "{1}{R}",
        "Lightning Storm deals X damage to any target, where X is 3 plus the number of charge counters on Lightning Storm.",
    );
    let out = compile_card(&c, 0);
    assert!(out.playable, "{:?}", out.reason);
    assert_eq!(
        out.def.spell_effect,
        Some(Effect::DealDamage {
            amount: Value::Add(
                Box::new(Value::Const(3)),
                Box::new(Value::CountersOn(ObjRef::SelfObject, CounterKind::Charge)),
            ),
            target: ObjRef::Target(0),
        })
    );
}

// -----------------------------------------------------------------------
// Recusadas de propósito, com endereço — a cauda que esta costura NÃO ataca.
// -----------------------------------------------------------------------

/// "put a +1/+1 counter on this creature for each permanent destroyed this
/// way" (Bane of Progress) / "... for each creature destroyed this way"
/// (Whiptongue Hydra): a cláusula de contagem já sai presa corretamente do
/// alvo (`strip_trailing_for_each` funciona), mas "destroyed this way" nomeia
/// um CONJUNTO de tamanho variável que uma frase anterior da MESMA resolução
/// produziu — não um número (`Value::ChosenNumber` já cobre número), e não um
/// conjunto que qualquer `Selector` describe (zona/dono/tipo). Endereço do
/// que falta: `crates/mtg-core/src/ir.rs` (`ObjRef::Remembered` só endereça
/// UM objeto por índice, não uma lista para contar) e
/// `crates/mtg-import/src/compile/amount.rs::count_of` (nenhum ramo reconhece
/// "X destroyed/discarded/exiled this way" como seletor).
#[test]
fn conjunto_destroyed_this_way_ainda_fora_de_escopo() {
    let c = card(
        "Bane of Progress",
        "Creature \u{2014} Horror",
        "{5}{G}{G}",
        "When this creature enters, destroy all artifacts and enchantments. Put a +1/+1 counter on this creature for each permanent destroyed this way.",
    );
    let out = compile_card(&c, 0);
    assert!(
        !out.playable,
        "'destroyed this way' como CONJUNTO contável não existe no IR; \
         motivo: {:?}",
        out.reason
    );
}

/// "the number of cards in **their** hand" (Viseling) — a VÍTIMA "that
/// player" já resolvia para `PlayerRef::TriggerPlayer`
/// (`selector.rs::parse_player_phrase`, gated por `Targets::in_trigger_body`);
/// o que faltava era o DONO do conjunto contado (`amount::count_of` via a
/// nova família de sufixo "in their hand", e `selector.rs::strip_owner` via
/// "they control"/"that player controls") reconhecer o PRONOME. Rodada 16:
/// `selector::push_player_count_antecedent`, ligado por
/// `trigger::parse_triggered` para o corpo inteiro (o pronome aponta por
/// padrão para quem disparou) e sombreado por
/// `effect_player::parse_player_sentence` quando a própria frase escolhe um
/// sujeito mais específico (ver os dois testes abaixo).
#[test]
fn their_como_dono_de_contagem_retoma_quem_disparou() {
    let c = card(
        "Viseling",
        "Creature \u{2014} Horror",
        "{3}{B}",
        "At the beginning of each opponent's upkeep, this creature deals X damage to that player, where X is the number of cards in their hand minus 4.",
    );
    let out = compile_card(&c, 0);
    assert!(out.playable, "motivo: {:?}", out.reason);
    let (_, ability) = out
        .def
        .triggered()
        .find(|(_, a)| matches!(a.trigger, TriggerCondition::BeginningOfUpkeep(PlayerRef::Opponents)))
        .expect("gatilho de upkeep de oponente");
    assert_eq!(
        ability.effect,
        Effect::DealDamageToPlayer {
            amount: Value::Sub(
                Box::new(Value::CardsInHandOf(PlayerRef::TriggerPlayer)),
                Box::new(Value::Const(4)),
            ),
            player: PlayerRef::TriggerPlayer,
        }
    );
}

/// "untapped lands **they** control" (Citadel of Pain) — mesmo ciclo de
/// Viseling, agora com o dono do lado de `strip_owner` ("they control", não
/// "in ... hand") e sem subtração: prova que o antecedente de gatilho
/// alcança as DUAS famílias (`amount::count_of` e `selector::strip_owner`),
/// não só a que Viseling exercita.
#[test]
fn they_control_como_dono_de_contagem_retoma_quem_disparou() {
    let c = card(
        "Citadel of Pain",
        "Enchantment",
        "{3}",
        "At the beginning of each player's end step, this enchantment deals X damage to that player, where X is the number of untapped lands they control.",
    );
    let out = compile_card(&c, 0);
    assert!(out.playable, "motivo: {:?}", out.reason);
    let (_, ability) = out
        .def
        .triggered()
        .find(|(_, a)| matches!(a.trigger, TriggerCondition::BeginningOfEndStep(PlayerRef::Each)))
        .expect("gatilho de fim de passo de cada jogador");
    assert_eq!(
        ability.effect,
        Effect::DealDamageToPlayer {
            amount: Value::Count(Selector {
                zone: ZoneScope::Battlefield,
                filter: Filter::And(vec![Filter::Untapped, Filter::HasType(CardType::Land)]),
                owner_scope: Some(PlayerRef::TriggerPlayer),
                max: None,
            }),
            player: PlayerRef::TriggerPlayer,
        }
    );
}

/// "for each untapped land **that player** controls" (Mana Cache) — o
/// antecedente não está preso a "that player" como VÍTIMA de dano; aqui quem
/// recebe o marcador é a própria fonte ("this enchantment"), e "that player"
/// aparece só dentro da cláusula de contagem. Prova que o antecedente de
/// gatilho é lido também por `effect_object::counter_effect`, não só por
/// `effect::damage`.
#[test]
fn that_player_controls_dentro_de_clausula_de_marcador() {
    let c = card(
        "Mana Cache",
        "Enchantment",
        "{4}",
        "At the beginning of each player's end step, put a charge counter on this enchantment for each untapped land that player controls.",
    );
    let out = compile_card(&c, 0);
    assert!(out.playable, "motivo: {:?}", out.reason);
    let (_, ability) = out
        .def
        .triggered()
        .find(|(_, a)| matches!(a.trigger, TriggerCondition::BeginningOfEndStep(PlayerRef::Each)))
        .expect("gatilho de fim de passo de cada jogador");
    assert_eq!(
        ability.effect,
        Effect::AddCounters {
            target: ObjRef::SelfObject,
            kind: CounterKind::Charge,
            count: Value::Count(Selector {
                zone: ZoneScope::Battlefield,
                filter: Filter::And(vec![Filter::Untapped, Filter::HasType(CardType::Land)]),
                owner_scope: Some(PlayerRef::TriggerPlayer),
                max: None,
            }),
        }
    );
}

/// "target player loses 1 life for each tapped artifact **they** control"
/// (Burden of Greed, texto real, 30/08/2026) — mágica SOLTA, sem gatilho
/// nenhum: o antecedente aqui não pode vir de `trigger::parse_triggered`
/// (nunca roda para mágica), e sim do SUJEITO já resolvido desta frase
/// (`effect_player::parse_player_sentence` liga `PlayerRef::Target(0)`, o
/// jogador-alvo escolhido). Prova que o antecedente de sujeito funciona
/// mesmo fora de qualquer corpo de gatilho.
#[test]
fn they_control_retoma_o_sujeito_de_uma_magica_solta() {
    let c = card(
        "Fake Burden of Greed",
        "Sorcery",
        "{2}{B}",
        "Target player loses 1 life for each tapped artifact they control.",
    );
    let out = compile_card(&c, 0);
    assert!(out.playable, "motivo: {:?}", out.reason);
    assert_eq!(
        out.def.spell_effect,
        Some(Effect::LoseLife {
            amount: Value::Count(Selector {
                zone: ZoneScope::Battlefield,
                filter: Filter::And(vec![Filter::Tapped, Filter::HasType(CardType::Artifact)]),
                owner_scope: Some(PlayerRef::Target(0)),
                max: None,
            }),
            player: PlayerRef::Target(0),
        })
    );
}

// -----------------------------------------------------------------------
// Anáfora de JOGADOR ("they"/"their"/"that player") — recusadas de
// propósito, com endereço.
// -----------------------------------------------------------------------

/// "the number of untapped lands **they controlled at the beginning of this
/// turn**" (Power Surge) — mesmo ciclo de Citadel of Pain, mas com um
/// SEGUNDO bloqueador: passado + retrato histórico de um instante que já
/// virou turno anterior. `strip_owner`/`count_of` só leem o CONTROLE ATUAL
/// (`engine/query.rs` não guarda snapshot de posse por turno); aceitar o
/// pronome aqui e ignorar "at the beginning of this turn" contaria terras
/// DE AGORA, um número diferente do que a carta pede sempre que alguém jogou
/// ou perdeu uma terra durante o turno — carta jogável MENTINDO, não uma
/// aproximação aceitável. Endereço: nenhum `ZoneScope`/`Filter` do IR
/// (`crates/mtg-core/src/ir.rs`) carrega "como estava no início do turno";
/// precisaria de um registro histórico que o motor não tem hoje.
#[test]
fn controlled_at_the_beginning_of_this_turn_ainda_fora_de_escopo() {
    let c = card(
        "Power Surge",
        "Enchantment",
        "{2}{R}{R}",
        "At the beginning of each player's upkeep, this enchantment deals X damage to that player, where X is the number of untapped lands they controlled at the beginning of this turn.",
    );
    let out = compile_card(&c, 0);
    assert!(
        !out.playable,
        "retrato histórico de posse ('at the beginning of this turn') não \
         existe no motor; motivo: {:?}",
        out.reason
    );
}

/// "each opponent loses 1 life for each creature **they** control"
/// (Netherborn Phalanx, texto real, 30/08/2026) — o SUJEITO "each opponent"
/// é um CONJUNTO (`PlayerRef::Opponents`), não um jogador só. O motor
/// calcula o `Value` da quantidade UMA VEZ (`engine/resolve.rs::value_of`) e
/// aplica o MESMO número a todo jogador de `players_of` — "cada oponente
/// perde vida IGUAL AO QUE ELE MESMO controla" pede uma conta por jogador
/// que o motor não faz. Aceitar o pronome aqui daria o número de UM oponente
/// (o antecedente que `strip_owner` resolvesse) para TODOS — em mesa de mais
/// de dois, errado e silencioso. `push_player_count_antecedent`
/// (`selector.rs`) filtra `PlayerRef::Opponents`/`Each` para `None` de
/// propósito; este teste prova que o filtro realmente barra, não só que
/// existe. Endereço: `engine/resolve.rs` (`Effect::LoseLife`/`GainLife`/dano
/// em massa precisariam avaliar o `Value` uma vez POR jogador de
/// `players_of`, não uma vez só) — capacidade de motor, fora desta costura.
#[test]
fn each_opponent_como_sujeito_nao_vira_dono_de_contagem() {
    let c = card(
        "Netherborn Phalanx",
        "Creature \u{2014} Zombie Berserker",
        "{4}{B}",
        "When this creature enters, each opponent loses 1 life for each creature they control.",
    );
    let out = compile_card(&c, 0);
    assert!(
        !out.playable,
        "'each opponent' como sujeito não pode virar dono de contagem \
         (motor calcula o valor uma vez só); motivo: {:?}",
        out.reason
    );
}

// ---------------------------------------------------------------------------
// "create a token that's a copy of ..." (CR 707.2)
// ---------------------------------------------------------------------------

/// Forma mais comum do catálogo real — Self-Reflection, Quasiduplicate,
/// Cackling Counterpart, Rally the Galadhrim, Replicate — alvo simples, sem
/// exceção nenhuma. `parse_object_phrase` já sabia ler "target creature you
/// control"; a única peça nova é o próprio `Effect::CreateTokenCopy`.
#[test]
fn copy_of_target_creature_you_control_compiles() {
    let c = card(
        "Test",
        "Instant",
        "{2}{U}",
        "Create a token that's a copy of target creature you control.",
    );
    let out = compile_card(&c, 0);
    assert!(out.playable, "{:?}", out.reason);
    assert_eq!(
        out.def.spell_effect,
        Some(Effect::CreateTokenCopy {
            source: ObjRef::Target(0),
            controller: PlayerRef::You,
            modifiers: CopyModifiers::default(),
        })
    );
    assert_eq!(out.def.spell_targets.len(), 1, "tem de pedir exatamente um alvo");
}

/// "~"/"this creature" na posição de origem (Myr Propagator, Stormsplitter,
/// Joo Dee) — a própria fonte da habilidade, sem alvo nenhum empurrado.
#[test]
fn copy_of_self_via_this_creature_uses_self_object() {
    let out = compile_card(
        &creature(
            "Myr Propagator",
            "1",
            "1",
            "{3}, {T}: Create a token that's a copy of this creature.",
        ),
        0,
    );
    assert!(out.playable, "{:?}", out.reason);
    let ativada = out
        .def
        .abilities
        .iter()
        .find_map(|a| match a {
            Ability::Activated(a) => Some(a),
            _ => None,
        })
        .expect("esperava habilidade ativada");
    assert_eq!(
        ativada.effect,
        Effect::CreateTokenCopy {
            source: ObjRef::SelfObject,
            controller: PlayerRef::You,
            modifiers: CopyModifiers::default(),
        }
    );
}

/// Anáfora "it" retomando o alvo de uma frase anterior — a MESMA leitura que
/// `destroy`/`exile` já compartilham, sem vocabulário novo nenhum.
#[test]
fn copy_of_it_resolves_to_earlier_target() {
    let out = compile_card(
        &card(
            "Test",
            "Sorcery",
            "{2}{U}",
            "Exile target permanent. Create a token that's a copy of it.",
        ),
        0,
    );
    assert!(out.playable, "{:?}", out.reason);
    assert_eq!(
        out.def.spell_effect,
        Some(Effect::Sequence(vec![
            Effect::Exile { target: ObjRef::Target(0), until_source_leaves: false },
            Effect::CreateTokenCopy {
                source: ObjRef::Target(0),
                controller: PlayerRef::You,
                modifiers: CopyModifiers::default(),
            },
        ]))
    );
}

/// "You create a token that's a copy of that creature." (Supplant Form) —
/// dois vocabulários novos ao mesmo tempo: anáfora "that creature" por
/// SUBSTANTIVO (não só "it"), e o sujeito explícito "you", que
/// `effect_player::parse_player_sentence` entrega intacto de volta a esta
/// família porque nenhuma entrada de `PLAYER_RULES` reconhece "create".
#[test]
fn you_create_a_copy_of_that_creature_after_return() {
    let out = compile_card(
        &card(
            "Test",
            "Instant",
            "{2}{U}",
            "Return target creature to its owner's hand. \
             You create a token that's a copy of that creature.",
        ),
        0,
    );
    assert!(out.playable, "{:?}", out.reason);
    assert_eq!(
        out.def.spell_effect,
        Some(Effect::Sequence(vec![
            Effect::ReturnToHand { target: ObjRef::Target(0) },
            Effect::CreateTokenCopy {
                source: ObjRef::Target(0),
                controller: PlayerRef::You,
                modifiers: CopyModifiers::default(),
            },
        ]))
    );
}

/// "..., except it isn't legendary" — Tempestra, Quantum Misalignment,
/// Osgood, Hosting Season, Impostor Syndrome, Multiversal Recruitment,
/// Multiversal Incursion, Shredder Shadow Master, Living Laser (grafia "the
/// token isn't legendary") — texto real, 30/08/2026.
#[test]
fn copy_except_not_legendary() {
    let out = compile_card(
        &card(
            "Test",
            "Sorcery",
            "{3}{U}",
            "Create a token that's a copy of target creature you control, \
             except it isn't legendary.",
        ),
        0,
    );
    assert!(out.playable, "{:?}", out.reason);
    assert_eq!(
        out.def.spell_effect,
        Some(Effect::CreateTokenCopy {
            source: ObjRef::Target(0),
            controller: PlayerRef::You,
            modifiers: CopyModifiers { not_legendary: true, ..Default::default() },
        })
    );
}

/// "the token isn't legendary" / "the copy isn't legendary" — outras duas
/// grafias reais da mesma exceção (Living Laser, The Water Maro).
#[test]
fn copy_except_not_legendary_alternate_spellings() {
    for spelling in ["the token isn't legendary", "the copy isn't legendary"] {
        let c = card(
            "Test",
            "Sorcery",
            "{3}{U}",
            &format!(
                "Create a token that's a copy of target creature you control, except {spelling}."
            ),
        );
        let out = compile_card(&c, 0);
        assert!(out.playable, "{spelling}: {:?}", out.reason);
        let Some(Effect::CreateTokenCopy { modifiers, .. }) = out.def.spell_effect else {
            panic!("{spelling}: esperava CreateTokenCopy");
        };
        assert!(modifiers.not_legendary, "{spelling}: devia marcar not_legendary");
    }
}

/// "..., except it has haste" — Splinter Twin, Kiki-Jiki, Fable of the
/// Mirror-Breaker.
#[test]
fn copy_except_haste() {
    let out = compile_card(
        &card(
            "Test",
            "Instant",
            "{1}{R}",
            "Create a token that's a copy of target creature you control, except it has haste.",
        ),
        0,
    );
    assert!(out.playable, "{:?}", out.reason);
    let Some(Effect::CreateTokenCopy { modifiers, .. }) = out.def.spell_effect else {
        panic!("esperava CreateTokenCopy: {:?}", out.def.spell_effect);
    };
    assert_eq!(modifiers.add_keywords, vec![Keyword::Haste]);
}

/// "..., except it's an artifact in addition to its other types" — Saheeli's
/// Artistry, Faerie Artisans, Molten Duplication, Feldon of the Third Path,
/// Vaultborn Tyrant.
#[test]
fn copy_except_artifact_in_addition_to_its_other_types() {
    let out = compile_card(
        &card(
            "Test",
            "Sorcery",
            "{3}{U}",
            "Create a token that's a copy of target creature you control, \
             except it's an artifact in addition to its other types.",
        ),
        0,
    );
    assert!(out.playable, "{:?}", out.reason);
    let Some(Effect::CreateTokenCopy { modifiers, .. }) = out.def.spell_effect else {
        panic!("esperava CreateTokenCopy: {:?}", out.def.spell_effect);
    };
    assert_eq!(modifiers.add_types.types, vec![CardType::Artifact]);
    assert!(modifiers.add_types.subtypes.is_empty());
}

/// Combinação de DUAS cláusulas por " and " — "it's not legendary and it's a
/// 4/4 Hero in addition to its other types" (Ember Island Production): P/T,
/// subtipo novo E não-lendária na mesma exceção.
#[test]
fn copy_except_not_legendary_and_pt_and_subtype_combo() {
    let out = compile_card(
        &card(
            "Test",
            "Sorcery",
            "{4}{R}",
            "Create a token that's a copy of target creature you control, except it's not \
             legendary and it's a 4/4 Hero in addition to its other types.",
        ),
        0,
    );
    assert!(out.playable, "{:?}", out.reason);
    let Some(Effect::CreateTokenCopy { modifiers, .. }) = out.def.spell_effect else {
        panic!("esperava CreateTokenCopy: {:?}", out.def.spell_effect);
    };
    assert!(modifiers.not_legendary);
    assert_eq!(modifiers.set_pt, Some((4, 4)));
    assert_eq!(modifiers.add_types.subtypes, vec!["Hero".to_string()]);
}

/// Cor explícita dentro do "in addition to its other COLORS and types"
/// (Ratadrabik of Urborg, Anikthea) — a cor SUBSTITUI (nunca soma) mesmo
/// dentro de uma cláusula que fala de somar tipo.
#[test]
fn copy_except_color_and_subtype_in_addition_to_its_other_colors_and_types() {
    let out = compile_card(
        &card(
            "Test",
            "Sorcery",
            "{2}{B}",
            "Create a token that's a copy of target creature you control, except it's a 2/2 \
             black Zombie in addition to its other colors and types.",
        ),
        0,
    );
    assert!(out.playable, "{:?}", out.reason);
    let Some(Effect::CreateTokenCopy { modifiers, .. }) = out.def.spell_effect else {
        panic!("esperava CreateTokenCopy: {:?}", out.def.spell_effect);
    };
    assert_eq!(modifiers.set_pt, Some((2, 2)));
    assert_eq!(modifiers.set_colors, Some(vec![Color::Black]));
    assert_eq!(modifiers.add_types.subtypes, vec!["Zombie".to_string()]);
}

/// Negativo: "except it's a 1/1 green Frog." (Croaking Counterpart) — sem "in
/// addition to its other types" o oráculo está trocando o tipo INTEIRO, forma
/// que `CopyModifiers` não expressa de propósito (ver o comentário de
/// `strip_copy_descriptor_clause`, effect_object.rs). Reprovar é mais
/// correto que uma ficha que promete "além dos outros tipos" e na verdade
/// substitui.
#[test]
fn copy_except_full_type_replacement_without_in_addition_is_rejected() {
    let out = compile_card(
        &card(
            "Test",
            "Sorcery",
            "{2}{U}",
            "Create a token that's a copy of target creature you control, except it's a 1/1 \
             green Frog.",
        ),
        0,
    );
    assert!(
        !out.playable,
        "substituição de tipo inteiro sem 'in addition' não é expressável neste IR"
    );
    assert!(
        out.reason.as_deref().is_some_and(|r| r.contains("cópia")),
        "motivo devia apontar para a cláusula de cópia, não para o genérico: {:?}",
        out.reason
    );
}

/// Negativo: "except he has hexproof." (Oko, the Ringleader) — pronome "he"
/// fora do vocabulário fechado desta gramática (só "it"/"the token"/"the
/// copy").
#[test]
fn copy_except_unrecognized_pronoun_is_rejected() {
    let out = compile_card(
        &card(
            "Test",
            "Sorcery",
            "{3}{U}",
            "Create a token that's a copy of target creature you control, except he has \
             hexproof.",
        ),
        0,
    );
    assert!(!out.playable, "pronome 'he' está fora do vocabulário fechado de except");
}

/// Negativo: lista de TRÊS cláusulas por vírgula (Haunting Imitation, Soul
/// Separator) — a gramática só combina exatamente DUAS cláusulas, por um
/// único " and ", de propósito (ver o comentário de `parse_copy_modifiers`).
#[test]
fn copy_except_three_clause_comma_list_is_rejected() {
    let out = compile_card(
        &card(
            "Test",
            "Sorcery",
            "{3}{U}",
            "Create a token that's a copy of target creature you control, except it's 1/1, \
             it's a Spirit in addition to its other types, and it has flying.",
        ),
        0,
    );
    assert!(!out.playable, "lista de três cláusulas por vírgula não é a gramática fechada aceita");
}

// ---------------------------------------------------------------------------
// Conceder Ability inteira, não só Keyword (rodada 17, CR 613.6)
// ---------------------------------------------------------------------------

/// Squirrel Nest: "Enchant land\nEnchanted land has "{T}: Create a 1/1 green
/// Squirrel creature token."" — Aura concede uma habilidade ATIVADA inteira
/// ao permanente encantado, não uma palavra-chave. `StaticMod::GrantAbility`
/// é quem carrega a citação, sempre com `affects = AttachedHost` (a forma
/// ESTRUTURAL que `Game::abilities_of` reconhece).
#[test]
fn aura_grants_full_activated_ability_to_enchanted_land() {
    let out = compile_card(
        &card(
            "Squirrel Nest",
            "Enchantment — Aura",
            "{1}{G}{G}",
            "Enchant land\nEnchanted land has \"{T}: Create a 1/1 green Squirrel creature token.\"",
        ),
        0,
    );
    assert!(out.playable, "motivo: {:?}", out.reason);
    let granted = out.def.abilities.iter().find_map(|ab| match ab {
        Ability::Static(sa) => match &sa.modification {
            StaticMod::GrantAbility(inner) => Some((sa, inner.as_ref())),
            _ => None,
        },
        _ => None,
    });
    let Some((sa, inner)) = granted else {
        panic!("Squirrel Nest devia emitir StaticMod::GrantAbility: {:?}", out.def.abilities);
    };
    assert_eq!(
        sa.affects,
        Selector::battlefield(Filter::AttachedHost),
        "concessão de Aura tem de mirar o hospedeiro anexado, não outra coisa"
    );
    assert_eq!(sa.condition, Condition::Always);
    let Ability::Activated(a) = inner else {
        panic!("a habilidade citada é ativada, não {:?}", inner);
    };
    assert_eq!(a.cost, Cost::Tap, "\"{{T}}:\" é o custo inteiro, sem mais nada");
}

/// Viridian Longbow: "Equipped creature has "{T}: This creature deals 1
/// damage to any target."\nEquip {3}" — mesma concessão, agora por
/// Equipamento, e com autorreferência dentro da citação: "this creature" já
/// chega virado "~" pelo normalizador global (`text::SELF_PHRASES`), então o
/// alvo do dano continua livre ("any target") mas a FONTE do dano é quem
/// recebe a habilidade — provado em partida em
/// `interactions_grant_ability.rs`, não só aqui.
#[test]
fn equipment_grants_full_activated_ability_to_equipped_creature() {
    let out = compile_card(
        &card(
            "Viridian Longbow",
            "Artifact — Equipment",
            "{3}",
            "Equipped creature has \"{T}: This creature deals 1 damage to any target.\"\nEquip {3}",
        ),
        0,
    );
    assert!(out.playable, "motivo: {:?}", out.reason);
    let granted = out.def.abilities.iter().find_map(|ab| match ab {
        Ability::Static(sa) if sa.affects == Selector::battlefield(Filter::AttachedHost) => {
            match &sa.modification {
                StaticMod::GrantAbility(inner) => Some(inner.as_ref()),
                _ => None,
            }
        }
        _ => None,
    });
    let Some(Ability::Activated(a)) = granted else {
        panic!("Viridian Longbow devia conceder uma ativada: {:?}", out.def.abilities);
    };
    assert_eq!(a.cost, Cost::Tap);
}

/// Retraction Helix: "Until end of turn, target creature gains "{T}: Return
/// target nonland permanent to its owner's hand."" — texto de oráculo de
/// verdade, com a duração no PREFIXO da frase
/// (`text::move_leading_until_end_of_turn` a move para o sufixo antes de
/// qualquer reconhecedor rodar). Mecanismo DIFERENTE do "has": aqui é
/// `Effect::GrantAbility`/`StaticModRuntime` (CUIDADO 1 do relatório da
/// rodada) — duração travada em `EndOfTurn`, não "enquanto durar a fonte".
#[test]
fn temporary_effect_grants_full_activated_ability_until_end_of_turn() {
    let out = compile_card(
        &card(
            "Retraction Helix",
            "Instant",
            "{U}",
            "Until end of turn, target creature gains \"{T}: Return target nonland permanent \
             to its owner's hand.\"",
        ),
        0,
    );
    assert!(out.playable, "motivo: {:?}", out.reason);
    let Some(Effect::GrantAbility { ability, duration, .. }) = &out.def.spell_effect else {
        panic!("Retraction Helix devia compilar para Effect::GrantAbility: {:?}", out.def.spell_effect);
    };
    assert_eq!(*duration, Duration::EndOfTurn, "\"has\" e \"gains ... until end of turn\" NÃO são sinônimos");
    let Ability::Activated(a) = ability.as_ref() else {
        panic!("a habilidade citada é ativada, não {:?}", ability);
    };
    assert_eq!(a.cost, Cost::Tap);
}

/// Negativo: Cryptolith Rite, "Creatures you control have "{T}: Add one mana
/// of any color."" — a mesma forma do Anthem, fora do escopo desta rodada de
/// propósito (mapa no relatório): concederia a TODA criatura que casar um
/// seletor geral, e `Game::abilities_of` só reconhece a forma ESTRUTURAL
/// "enchanted X"/"equipped creature" (checagem direta por `attached_to`, sem
/// reentrar em `characteristics()`). Sem este teste, um reconhecedor futuro
/// que generalizasse `grant_ability_citation` por engano criaria exatamente o
/// ciclo que o comentário de `Game::abilities_of` documenta.
#[test]
fn anthem_style_ability_grant_is_rejected() {
    let out = compile_card(
        &card(
            "Cryptolith Rite",
            "Enchantment",
            "{2}{G}",
            "Creatures you control have \"{T}: Add one mana of any color.\"",
        ),
        0,
    );
    assert!(
        !out.playable,
        "concessão de Ability por seletor geral (Anthem) não é suportada nesta rodada: {:?}",
        out.reason
    );
}

/// Negativo: Hankyu, "Equipped creature has "{T}: Put an aim counter on
/// Hankyu" and "{T}, Remove all aim counters from Hankyu: This creature deals
/// damage to any target equal to the number of aim counters removed this
/// way."" — DUAS citações coladas por "and". `StaticMod::GrantAbility`
/// carrega uma habilidade só; `token_body::parse_granted_ability` recusa
/// aspa sobrando dentro do recorte, e `grant_ability_citation` cai no
/// `continue` (nunca finge escolher a primeira citação e descartar a
/// segunda).
#[test]
fn compound_ability_citation_is_rejected() {
    let out = compile_card(
        &card(
            "Hankyu",
            "Artifact — Equipment",
            "{2}",
            "Equipped creature has \"{T}: Put an aim counter on Hankyu\" and \"{T}, Remove all aim \
             counters from Hankyu: This creature deals damage to any target equal to the number of \
             aim counters removed this way.\"\nEquip {4}",
        ),
        0,
    );
    assert!(!out.playable, "citação composta (duas habilidades) não é suportada: {:?}", out.reason);
}

// ---------------------------------------------------------------------------
// Infecção e Tóxico (CR 702.90, CR 702.164) — rodada 17
// ---------------------------------------------------------------------------
//
// Metade da máquina já existia antes desta rodada (marcador de veneno em
// `PlayerState::poison`, derrota por dez em `sba.rs`, evento de veneno em
// `event.rs`). O que faltava era só `Keyword::Infect`/`Keyword::Toxic` e a
// redireção de dano — e por isso a maioria dos testes abaixo não testa
// gramática NOVA nenhuma: testa que a máquina GENÉRICA que já existia para
// toda outra palavra-chave (linha solta, lista com vírgula, Aura, Equipamento,
// ficha, pump temporário) aceita esta sem precisar de reconhecedor dedicado.

/// Glistener Elf: Infecção como palavra-chave solta, sem parâmetro — a forma
/// mais comum da família (43 das 58 cartas de Infecção no catálogo).
#[test]
fn infect_palavra_chave_simples_compila() {
    let out = compile_card(
        &creature(
            "Glistener Elf",
            "1",
            "1",
            "Infect (This creature deals damage to creatures in the form of -1/-1 counters \
             and to players in the form of poison counters.)",
        ),
        0,
    );
    assert!(out.playable, "motivo: {:?}", out.reason);
    assert_eq!(out.def.keywords().collect::<Vec<_>>(), vec![&Keyword::Infect]);
}

/// Branchblight Stalker: Tóxico N solto, sem outra habilidade.
#[test]
fn toxic_n_palavra_chave_simples_compila() {
    let out = compile_card(
        &creature(
            "Branchblight Stalker",
            "3",
            "1",
            "Toxic 2 (Players dealt combat damage by this creature also get two poison counters.)",
        ),
        0,
    );
    assert!(out.playable, "motivo: {:?}", out.reason);
    assert_eq!(out.def.keywords().collect::<Vec<_>>(), vec![&Keyword::Toxic(2)]);
}

/// Phyrexian Ornithopter: Tóxico na MESMA linha que outra palavra-chave,
/// separadas por vírgula — prova que `split_items` continua funcionando com a
/// palavra-chave nova ao lado de uma já conhecida.
#[test]
fn toxic_na_mesma_linha_que_outra_palavra_chave_compila() {
    let out = compile_card(&creature("Phyrexian Ornithopter", "0", "2", "Flying, toxic 1"), 0);
    assert!(out.playable, "motivo: {:?}", out.reason);
    assert_eq!(
        out.def.keywords().collect::<Vec<_>>(),
        vec![&Keyword::Flying, &Keyword::Toxic(1)]
    );
}

/// Phyresis: Aura concede Infecção via "Enchanted creature has infect." — a
/// MESMA máquina genérica de concessão (`static_ability::parse_keyword_line`)
/// que já concede qualquer outra palavra-chave por Aura, sem nada escrito à
/// parte para Infecção.
#[test]
fn aura_concede_infect_compila() {
    let out = compile_card(
        &card(
            "Phyresis",
            "Enchantment \u{2014} Aura",
            "{1}{B}",
            "Enchant creature\n\
             Enchanted creature has infect. (It deals damage to creatures in the form of -1/-1 \
             counters and to players in the form of poison counters.)",
        ),
        0,
    );
    assert!(out.playable, "motivo: {:?}", out.reason);
    let grant = out.def.abilities.iter().find_map(|a| match a {
        Ability::Static(s) => Some(&s.modification),
        _ => None,
    });
    assert_eq!(grant, Some(&StaticMod::GrantKeywords(vec![Keyword::Infect])));
}

/// Prosthetic Injector: Equipamento concede Tóxico via "Equipped creature ...
/// has toxic 1." — mesma máquina genérica de concessão, do lado de Equipar em
/// vez de Encantar.
#[test]
fn equipamento_concede_toxic_compila() {
    let out = compile_card(
        &card(
            "Prosthetic Injector",
            "Artifact \u{2014} Equipment",
            "{1}",
            "Equipped creature gets +0/+2 and has toxic 1. (Players dealt combat damage by \
             equipped creature also get a poison counter.)\n\
             Equip {1}",
        ),
        0,
    );
    assert!(out.playable, "motivo: {:?}", out.reason);
    // "+0/+2" e "has toxic 1" viram DUAS estáticas — uma por `StaticMod` —,
    // então a concessão é procurada, não assumida na primeira posição.
    let grant = out.def.abilities.iter().find_map(|a| match a {
        Ability::Static(s) if matches!(s.modification, StaticMod::GrantKeywords(_)) => Some(s),
        _ => None,
    });
    let Some(st) = grant else {
        panic!("esperava concessão de palavra-chave, veio {:?}", out.def.abilities)
    };
    assert_eq!(st.affects.filter, Filter::AttachedHost);
    assert_eq!(st.modification, StaticMod::GrantKeywords(vec![Keyword::Toxic(1)]));
}

/// Carrion Call: ficha criada JÁ com Infecção — prova que a leitura de
/// `TokenSpec::keywords` (`token_body::parse_keyword_and_quoted_ability`)
/// aceita a palavra-chave nova pelo mesmo caminho de qualquer outra.
#[test]
fn ficha_criada_com_infect_compila() {
    let out = compile_card(
        &card(
            "Carrion Call",
            "Instant",
            "{3}{G}",
            "Create two 1/1 green Phyrexian Insect creature tokens with infect. (They deal \
             damage to creatures in the form of -1/-1 counters and to players in the form of \
             poison counters.)",
        ),
        0,
    );
    assert!(out.playable, "motivo: {:?}", out.reason);
}

/// Tainted Strike: pump temporário concedendo Infecção — "gains infect until
/// end of turn" é a MESMA gramática de "gains flying until end of turn" que
/// já existia para qualquer outra palavra-chave.
#[test]
fn pump_concede_infect_ate_o_fim_do_turno_compila() {
    let out = compile_card(
        &card(
            "Tainted Strike",
            "Instant",
            "{B}",
            "Target creature gets +1/+0 and gains infect until end of turn. (It deals damage to \
             creatures in the form of -1/-1 counters and to players in the form of poison \
             counters.)",
        ),
        0,
    );
    assert!(out.playable, "motivo: {:?}", out.reason);
}

/// Negativo — Viridian Betrayers: "has infect AS LONG AS an opponent is
/// poisoned" é concessão CONDICIONADA a um estado que este IR não tem
/// `Condition` para expressar ("um oponente está envenenado"). A rodada 13
/// recusou a forma incondicional sem redireção pelo mesmo motivo de fundo —
/// aceitar aqui SEM a condição daria Infecção o tempo todo, mudando quando a
/// carta liga. Continua fora, e é a recusa certa.
#[test]
fn infect_condicionado_a_oponente_envenenado_continua_fora() {
    let out = compile_card(
        &creature(
            "Viridian Betrayers",
            "3",
            "1",
            "This creature has infect as long as an opponent is poisoned. (It deals damage to \
             creatures in the form of -1/-1 counters and to players in the form of poison \
             counters.)",
        ),
        0,
    );
    assert!(
        !out.playable,
        "condição 'as long as an opponent is poisoned' não é modelada; aceitar sem ela mentiria"
    );
}

/// Negativo — FALSO POSITIVO do motivo de bloqueio medido para esta costura,
/// não desta família: Diseased Vermin usa "infection counter", um marcador
/// NOMEADO diferente de `Keyword::Infect` (CR 702.90 nunca fala de "infection
/// counter" — é habilidade nomeada própria de Genestealer's Kiss/Children of
/// the Cult, de Tyranid). O substring "infect" no motivo de bloqueio antigo
/// pegava esta carta por engano; ela não faz parte do alvo de 58 e continua
/// fora pelo MESMO motivo de sempre — sem relação com Infecção ou Tóxico.
#[test]
fn infection_counter_nao_e_a_mesma_coisa_que_infect_e_continua_fora() {
    let out = compile_card(
        &creature(
            "Diseased Vermin",
            "1",
            "1",
            "Whenever this creature deals combat damage to a player, put an infection counter \
             on it.\n\
             At the beginning of your upkeep, this creature deals X damage to target opponent \
             previously dealt damage by it, where X is the number of infection counters on it.",
        ),
        0,
    );
    assert!(
        !out.playable,
        "'infection counter' é marcador nomeado à parte, não Keyword::Infect"
    );
    assert!(
        !out.def.keywords().any(|k| *k == Keyword::Infect),
        "não pode ter aprendido Infecção sozinho: {:?}",
        out.def.abilities
    );
}

#[test]
fn zz_scratch() {
    let casos = std::fs::read_to_string(std::env::var("ZZ_IN").unwrap()).unwrap();
    for bloco in casos.split("\n====\n") {
        let (cab, texto) = bloco.split_once('\n').unwrap();
        let mut p = cab.split('|');
        let (nome, tl, mc) = (p.next().unwrap(), p.next().unwrap(), p.next().unwrap());
        let mut c = card(nome, tl, mc, texto);
        if tl.contains("Creature") { c.power = Some("1".into()); c.toughness = Some("1".into()); }
        let out = compile_card(&c, 0);
        println!("## {nome}: playable={} reason={:?}", out.playable, out.reason);
        if out.playable { println!("{:#?}", out.def.abilities); }
    }
}
