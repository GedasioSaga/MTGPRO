#![allow(clippy::unwrap_used, clippy::expect_used)]
//! Família zona (F2). Scripts escritos à mão para o teste, com nomes
//! inventados: nenhum arquivo do Forge entra no repositório.
use std::collections::BTreeMap;

use mtg_core::card::Ability;
use mtg_core::ir::{Cost, Effect, Filter, ObjRef, PlayerRef, SearchDest, Selector, TargetKind, Value, ZoneScope};
use mtg_core::mana::ManaSymbol;
use mtg_core::types::{CardType, Supertype};
use mtg_forge_ir::efeito::zona::PECA_QUANTIDADE_DE_ALVOS;
use mtg_forge_ir::{traduzir_script, Coletor, Traducao};

fn magica(corpo: &str) -> Traducao {
    magica_com_oraculo(corpo, "x")
}

/// Merge F1+F2: a F1 ganhou a conferência de "target player" contra o
/// oráculo do script (`efeito::cartas::conferir_jogador_alvo`), que recusa
/// alvo `Player(Each)` quando o oráculo não diz "target player". Os testes da
/// F2 que miram jogador passam por aqui com um oráculo que diz.
fn magica_com_oraculo(corpo: &str, oraculo: &str) -> Traducao {
    let script = format!("Name:Teste Inventado\nManaCost:1 U\nTypes:Instant\n{corpo}\nOracle:{oraculo}\n");
    traduzir_script(&script).map(|(_, t)| t).unwrap()
}

fn recusa(corpo: &str) -> String {
    let script = format!("Name:Teste Inventado\nManaCost:1 U\nTypes:Instant\n{corpo}\nOracle:x\n");
    traduzir_script(&script).unwrap_err().peca
}

fn sel(zone: ZoneScope, filter: Filter, owner: Option<PlayerRef>) -> Selector {
    Selector { zone, filter, owner_scope: owner, max: None }
}

#[test]
fn devolver_criatura_a_mao() {
    let t = magica("A:SP$ ChangeZone | ValidTgts$ Creature | Origin$ Battlefield | Destination$ Hand");
    assert_eq!(t.spell_effect, Some(Effect::ReturnToHand { target: ObjRef::Target(0) }));
    assert_eq!(t.spell_targets.len(), 1);
    assert_eq!(t.spell_targets[0].kind, TargetKind::Object(Selector::creatures()));
    for p in ["API:ChangeZone", "API:ChangeZone[Battlefield>Hand]", "Valid:Creature"] {
        assert!(t.pecas.contains(p), "faltou {p}: {:?}", t.pecas);
    }
}

#[test]
fn do_cemiterio_para_a_mao_e_carta_sua() {
    let t = magica("A:SP$ ChangeZone | Origin$ Graveyard | Destination$ Hand | ValidTgts$ Creature.YouCtrl");
    assert_eq!(t.spell_effect, Some(Effect::ReturnToHand { target: ObjRef::Target(0) }));
    assert_eq!(
        t.spell_targets[0].kind,
        TargetKind::Object(sel(ZoneScope::Graveyard, Filter::HasType(CardType::Creature), Some(PlayerRef::You)))
    );
    // Fora do campo, "Card" é qualquer carta e instantâneo vale.
    let t = magica("A:SP$ ChangeZone | Origin$ Graveyard | Destination$ Exile | ValidTgts$ Card");
    assert_eq!(t.spell_targets[0].kind, TargetKind::Object(sel(ZoneScope::Graveyard, Filter::Any, None)));
    let t = magica("A:SP$ ChangeZone | Origin$ Graveyard | Destination$ Hand | ValidTgts$ Instant.YouOwn,Sorcery.YouOwn");
    assert_eq!(
        t.spell_targets[0].kind,
        TargetKind::Object(sel(
            ZoneScope::Graveyard,
            Filter::Or(vec![Filter::HasType(CardType::Instant), Filter::HasType(CardType::Sorcery)]),
            Some(PlayerRef::You)
        ))
    );
    // "permanent card" no cemitério não é "qualquer carta": é carta que não é
    // instantâneo nem feitiço, com peça própria.
    let t = magica("A:SP$ ChangeZone | Origin$ Graveyard | Destination$ Hand | ValidTgts$ Permanent.YouCtrl");
    let nao_magica =
        Filter::Not(Box::new(Filter::Or(vec![Filter::HasType(CardType::Instant), Filter::HasType(CardType::Sorcery)])));
    assert_eq!(t.spell_targets[0].kind, TargetKind::Object(sel(ZoneScope::Graveyard, nao_magica, Some(PlayerRef::You))));
    assert!(t.pecas.contains("Valid:Permanent[carta]"), "{:?}", t.pecas);
    assert!(!t.pecas.contains("Valid:Permanent"), "a peça do campo não pode medir a forma de fora dele");
}

#[test]
fn subtipo_e_tipo_como_base_ou_propriedade_fora_do_campo() {
    // Busca de "Goblin card" e de "Plains, Island ... card": a forma do compilador.
    let t = magica("A:SP$ ChangeZone | Origin$ Library | Destination$ Hand | ChangeType$ Card.Goblin");
    let Some(Effect::Sequence(passos)) = &t.spell_effect else { panic!("{:?}", t.spell_effect) };
    let Effect::SearchLibrary { filter, .. } = &passos[0] else { panic!("{passos:?}") };
    assert_eq!(*filter, Filter::HasSubtype("Goblin".into()));
    assert!(t.pecas.contains("Prop:<subtipo>"));
    let t = magica("A:SP$ ChangeZone | Origin$ Library | Destination$ Battlefield | ChangeType$ Plains,Island | Tapped$ True");
    let Some(Effect::Sequence(passos)) = &t.spell_effect else { panic!("{:?}", t.spell_effect) };
    let Effect::SearchLibrary { filter, .. } = &passos[0] else { panic!("{passos:?}") };
    assert_eq!(*filter, Filter::Or(vec![Filter::HasSubtype("Plains".into()), Filter::HasSubtype("Island".into())]));
    assert!(t.pecas.contains("Valid:<subtipo>"));
    // Tipo de carta como propriedade: "Card.Creature".
    let t = magica("A:SP$ ChangeZone | Origin$ Graveyard | Destination$ Hand | ValidTgts$ Card.Creature+YouOwn");
    assert_eq!(
        t.spell_targets[0].kind,
        TargetKind::Object(sel(ZoneScope::Graveyard, Filter::HasType(CardType::Creature), Some(PlayerRef::You)))
    );
    // Contramágica de "creature or Aura spell".
    let t = magica("A:SP$ Counter | TargetType$ Spell | ValidTgts$ Creature,Aura");
    assert_eq!(
        t.spell_targets[0].kind,
        TargetKind::SpellOnStack(Filter::Or(vec![Filter::HasType(CardType::Creature), Filter::HasSubtype("Aura".into())]))
    );
    // Palavra que não é tipo nem subtipo não vira subtipo por engano.
    assert_eq!(recusa("A:SP$ ChangeZone | Origin$ Graveyard | Destination$ Hand | ValidTgts$ TargetedCard"), "Valid:TargetedCard");
    assert_eq!(recusa("A:SP$ ChangeZone | Origin$ Graveyard | Destination$ Hand | ValidTgts$ Card.Inventado"), "Prop:Inventado");
}

#[test]
fn reanimar_so_quando_o_controle_bate_com_o_motor() {
    let t = magica("A:SP$ ChangeZone | Origin$ Graveyard | Destination$ Battlefield | ValidTgts$ Creature.YouCtrl");
    assert_eq!(t.spell_effect, Some(Effect::ReturnFromGraveyardToBattlefield { target: ObjRef::Target(0) }));
    // De qualquer cemitério, sem GainControl$: o Forge devolve ao dono, o motor
    // ao controlador do efeito.
    assert_eq!(
        recusa("A:SP$ ChangeZone | Origin$ Graveyard | Destination$ Battlefield | ValidTgts$ Creature"),
        "API:ChangeZone/GainControl"
    );
    let t = magica("A:SP$ ChangeZone | Origin$ Graveyard | Destination$ Battlefield | ValidTgts$ Creature | GainControl$ True");
    assert_eq!(t.spell_effect, Some(Effect::ReturnFromGraveyardToBattlefield { target: ObjRef::Target(0) }));
    assert_eq!(
        recusa("A:SP$ ChangeZone | Origin$ Graveyard | Destination$ Battlefield | ValidTgts$ Creature.YouCtrl | Tapped$ True"),
        "API:ChangeZone[->Battlefield virado]"
    );
}

#[test]
fn exilar_com_ganho_de_vida_encadeado() {
    let t = magica(
        "A:SP$ ChangeZone | ValidTgts$ Creature | Origin$ Battlefield | Destination$ Exile | SubAbility$ DBVida\n\
         SVar:DBVida:DB$ GainLife | Defined$ TargetedController | LifeAmount$ 3",
    );
    assert_eq!(
        t.spell_effect,
        Some(Effect::Sequence(vec![
            Effect::Exile { target: ObjRef::Target(0), until_source_leaves: false },
            Effect::GainLife {
                amount: Value::Const(3),
                player: PlayerRef::ControllerOf(Box::new(ObjRef::Target(0)))
            },
        ]))
    );
    // "until ~ leaves the battlefield": a forma do compilador, com peça própria.
    let t = magica("A:SP$ ChangeZone | ValidTgts$ Creature | Origin$ Battlefield | Destination$ Exile | Duration$ UntilHostLeavesPlay");
    assert_eq!(t.spell_effect, Some(Effect::Exile { target: ObjRef::Target(0), until_source_leaves: true }));
    assert!(t.pecas.contains("Duration:UntilHostLeavesPlay"));
    assert_eq!(
        recusa("A:SP$ ChangeZone | ValidTgts$ Creature | Origin$ Battlefield | Destination$ Exile | Duration$ UntilEndOfTurn"),
        "API:ChangeZone/Duration"
    );
    assert_eq!(
        recusa("A:SP$ ChangeZone | ValidTgts$ Card | Origin$ Graveyard | Destination$ Exile | Duration$ UntilHostLeavesPlay"),
        "API:ChangeZone/Duration",
        "fora do campo não há 'até a fonte sair' no IR"
    );
}

#[test]
fn sem_alvo_nem_defined_e_a_propria_fonte() {
    let (_, t) = traduzir_script(
        "Name:Espirito Inventado\nManaCost:3 W\nTypes:Creature Spirit\nPT:2/2\n\
         A:AB$ ChangeZone | Cost$ 0 | Origin$ Battlefield | Destination$ Hand | SpellDescription$ Return CARDNAME to its owner's hand.\nOracle:x\n",
    )
    .unwrap();
    let Ability::Activated(a) = &t.abilities[0] else { panic!("esperava ativada") };
    assert_eq!(a.effect, Effect::ReturnToHand { target: ObjRef::SelfObject });
    assert!(a.targets.is_empty());
    assert!(t.pecas.contains("Def:Self"));
    // Fora do campo a fonte implícita não vale (a carta já mudou de zona).
    assert_eq!(recusa("A:SP$ ChangeZone | Origin$ Graveyard | Destination$ Hand"), "API:ChangeZone/ValidTgts");
}

#[test]
fn ate_dois_alvos_repete_o_efeito_por_posicao() {
    let t = magica("A:SP$ ChangeZone | ValidTgts$ Creature | TargetMin$ 0 | TargetMax$ 2 | Origin$ Battlefield | Destination$ Hand");
    assert_eq!(
        t.spell_effect,
        Some(Effect::Sequence(vec![
            Effect::ReturnToHand { target: ObjRef::Target(0) },
            Effect::ReturnToHand { target: ObjRef::Target(1) },
        ]))
    );
    assert_eq!((t.spell_targets[0].min, t.spell_targets[0].max), (0, 2));
    assert!(t.pecas.contains(PECA_QUANTIDADE_DE_ALVOS));
    // "Defined$ Targeted" depois de dois alvos falaria dos dois: recusa.
    assert_eq!(
        recusa(
            "A:SP$ ChangeZone | ValidTgts$ Creature | TargetMax$ 2 | Origin$ Battlefield | Destination$ Hand | SubAbility$ DBP\n\
             SVar:DBP:DB$ LoseLife | Defined$ TargetedController | LifeAmount$ 1"
        ),
        "Def:TargetedController"
    );
}

#[test]
fn quantidade_de_alvos_hostil_recusa_sem_panico() {
    for q in ["TargetMax$ 0", "TargetMax$ X", "TargetMax$ 255", "TargetMin$ 3 | TargetMax$ 2", "TargetMin$ -1", "TargetMax$ 99999999999"] {
        let p = recusa(&format!("A:SP$ ChangeZone | ValidTgts$ Creature | {q} | Origin$ Battlefield | Destination$ Hand"));
        assert!(p.starts_with("API:ChangeZone/Target"), "{q}: {p}");
    }
    // O coletor também não deixa a posição estourar u8.
    let svars = BTreeMap::new();
    let mut c = Coletor::new("X", &svars);
    // Merge F2+F4: `novo_alvo_contado` devolve todas as posições (forma da
    // F4), não só a primeira; o que se testa aqui (estouro de u8) não muda.
    let mut ultimo = Ok(Vec::new());
    for _ in 0..30 {
        ultimo = c.novo_alvo_contado(TargetKind::Object(Selector::creatures()), "c".into(), 0, 10);
        if ultimo.is_err() {
            break;
        }
    }
    assert!(ultimo.is_err(), "300 posições não cabem em u8");
    assert!(c.novo_alvo_contado(TargetKind::Object(Selector::creatures()), "c".into(), 2, 1).is_err());
}

#[test]
fn buscar_terreno_basico_e_embaralhar() {
    let t = magica("A:SP$ ChangeZone | Origin$ Library | Destination$ Battlefield | ChangeType$ Land.Basic | Tapped$ True | ChangeNum$ 1");
    let busca = Effect::SearchLibrary {
        count: Value::Const(1),
        filter: Filter::And(vec![Filter::HasType(CardType::Land), Filter::HasSupertype(Supertype::Basic)]),
        player: PlayerRef::You,
        dest: SearchDest::Battlefield { tapped: true },
    };
    assert_eq!(t.spell_effect, Some(Effect::Sequence(vec![busca, Effect::ShuffleLibrary { player: PlayerRef::You }])));
    assert!(t.spell_targets.is_empty());
    // Para o topo, o motor já embaralha antes de pôr a carta lá.
    let t = magica("A:SP$ ChangeZone | Origin$ Library | Destination$ Library | ChangeType$ Card | Mandatory$ True");
    assert_eq!(
        t.spell_effect,
        Some(Effect::SearchLibrary {
            count: Value::Const(1),
            filter: Filter::Any,
            player: PlayerRef::You,
            dest: SearchDest::TopOfLibrary
        })
    );
}

#[test]
fn busca_que_o_motor_faria_diferente_recusa() {
    let base = "A:SP$ ChangeZone | Origin$ Library | Destination$ Hand | ChangeType$ Creature";
    assert_eq!(recusa(&format!("{base} | Shuffle$ False")), "API:ChangeZone/Shuffle");
    assert_eq!(recusa(&format!("{base} | Optional$ True")), "API:ChangeZone/Optional");
    assert_eq!(recusa(&format!("{base} | ChangeNum$ X")), "API:ChangeZone/ChangeNum");
    // Opcional que embaralha mesmo recusando é o que o motor faz.
    let t = magica(&format!("{base} | Optional$ True | ShuffleNonMandatory$ True"));
    assert!(matches!(t.spell_effect, Some(Effect::Sequence(_))));
    // Sozinho (o "você pode" está no gatilho), não muda nada.
    let t2 = magica(&format!("{base} | ShuffleNonMandatory$ True"));
    assert_eq!(t2.spell_effect, t.spell_effect);
    // Escolha de zona conhecida sem alvo ("return a creature you control").
    assert_eq!(
        recusa("A:SP$ ChangeZone | Origin$ Battlefield | Destination$ Hand | Hidden$ True | ChangeType$ Creature.YouCtrl"),
        "API:ChangeZone/ValidTgts"
    );
    // Combinação de zonas sem regra traz a peça da combinação.
    assert_eq!(
        recusa("A:SP$ ChangeZone | Origin$ Graveyard,Exile | Destination$ Hand | ValidTgts$ Card"),
        "API:ChangeZone[Graveyard,Exile>Hand]"
    );
}

#[test]
fn anular_com_e_sem_custo() {
    let t = magica("A:SP$ Counter | TargetType$ Spell | ValidTgts$ Card | UnlessCost$ 3");
    assert_eq!(
        t.spell_effect,
        Some(Effect::CounterSpell {
            target: ObjRef::Target(0),
            unless_pays: Some(Cost::Mana(vec![ManaSymbol::Generic(3)]))
        })
    );
    assert_eq!(t.spell_targets[0].kind, TargetKind::SpellOnStack(Filter::Any));
    let t = magica("A:SP$ Counter | TargetType$ Spell | ValidTgts$ Card.nonCreature");
    assert_eq!(t.spell_targets[0].kind, TargetKind::SpellOnStack(Filter::Not(Box::new(Filter::HasType(CardType::Creature)))));
    assert_eq!(t.spell_effect, Some(Effect::CounterSpell { target: ObjRef::Target(0), unless_pays: None }));
    assert_eq!(recusa("A:SP$ Counter | TargetType$ Spell | ValidTgts$ Card | UnlessCost$ X"), "API:Counter/UnlessCost");
    assert_eq!(recusa("A:SP$ Counter | TargetType$ Activated | ValidTgts$ Card"), "API:Counter/TargetType");
    assert_eq!(recusa("A:SP$ Counter | TargetType$ Spell | ValidTgts$ Card.YouCtrl"), "Valid:controlador");
    assert_eq!(recusa("A:SP$ Counter | TargetType$ Spell | ValidTgts$ Card | Destination$ Exile"), "API:Counter/Destination");
}

#[test]
fn destruir_tudo_e_mover_tudo() {
    let t = magica("A:SP$ DestroyAll | ValidCards$ Creature | NoRegen$ True");
    assert_eq!(t.spell_effect, Some(Effect::Destroy { target: ObjRef::All(Selector::creatures()), no_regeneration: true }));
    // "Destroy all Forests": subtipo como base no campo.
    let t = magica("A:SP$ DestroyAll | ValidCards$ Forest");
    assert_eq!(
        t.spell_effect,
        Some(Effect::Destroy {
            target: ObjRef::All(Selector::battlefield(Filter::HasSubtype("Forest".into()))),
            no_regeneration: false
        })
    );
    assert!(t.pecas.contains("Valid:<subtipo>"));
    // Oráculo com "target player": conferência da F1 (ver `magica_com_oraculo`).
    let t = magica_com_oraculo(
        "A:SP$ ChangeZoneAll | ValidTgts$ Player | Origin$ Graveyard | Destination$ Exile | ChangeType$ Card",
        "Exile target player's graveyard.",
    );
    assert_eq!(
        t.spell_effect,
        Some(Effect::Exile {
            target: ObjRef::All(sel(ZoneScope::Graveyard, Filter::Any, Some(PlayerRef::Target(0)))),
            until_source_leaves: false
        })
    );
    assert_eq!(t.spell_targets[0].kind, TargetKind::Player(PlayerRef::Each));
    let t = magica("A:SP$ ChangeZoneAll | ChangeType$ Creature | Origin$ Battlefield | Destination$ Hand");
    assert_eq!(t.spell_effect, Some(Effect::ReturnToHand { target: ObjRef::All(Selector::creatures()) }));
    assert_eq!(
        recusa("A:SP$ ChangeZoneAll | ChangeType$ Creature | Origin$ Exile | Destination$ Battlefield"),
        "API:ChangeZoneAll[Exile>Battlefield]"
    );
}

#[test]
fn anexar_a_fonte_ao_alvo() {
    let (_, t) = traduzir_script(
        "Name:Lamina Inventada\nManaCost:2\nTypes:Artifact Equipment\n\
         T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ TrigAnexa | TriggerDescription$ x\n\
         SVar:TrigAnexa:DB$ Attach | ValidTgts$ Creature.YouCtrl | TgtPrompt$ Select target creature you control\nOracle:x\n",
    )
    .unwrap();
    let Ability::Triggered(g) = &t.abilities[0] else { panic!("esperava gatilho") };
    assert_eq!(g.effect, Effect::AttachTo { equipment: ObjRef::SelfObject, target: ObjRef::Target(0) });
    assert_eq!(g.targets[0].kind, TargetKind::Object(Selector::creatures().yours()));
    // Anexar outro objeto, a mais de um alvo ou a si mesmo recusa.
    let base = "Name:Lamina Inventada\nManaCost:2\nTypes:Artifact Equipment\nA:AB$ Attach | Cost$ 1";
    let r = |resto: &str| traduzir_script(&format!("{base} | {resto}\nOracle:x\n")).unwrap_err().peca;
    assert_eq!(r("ValidTgts$ Creature | Object$ Remembered"), "API:Attach/Object");
    assert_eq!(r("ValidTgts$ Creature | TargetMax$ 2"), "API:Attach/TargetMax");
    assert_eq!(r("Defined$ Self"), "API:Attach/ValidTgts");
}

#[test]
fn sacrificar() {
    // Oráculo com "target player": conferência da F1 (ver `magica_com_oraculo`).
    let t = magica_com_oraculo("A:SP$ Sacrifice | ValidTgts$ Player | SacValid$ Creature", "Target player sacrifices a creature.");
    assert_eq!(
        t.spell_effect,
        Some(Effect::Sacrifice { player: PlayerRef::Target(0), count: Value::Const(1), filter: Filter::HasType(CardType::Creature) })
    );
    let t = magica("A:SP$ Sacrifice | Defined$ Player.Opponent | SacValid$ Creature | Amount$ 2 | SacMessage$ Creature");
    assert_eq!(
        t.spell_effect,
        Some(Effect::Sacrifice { player: PlayerRef::Opponents, count: Value::Const(2), filter: Filter::HasType(CardType::Creature) })
    );
    assert_eq!(recusa("A:SP$ Sacrifice | SacValid$ Creature | Amount$ X"), "API:Sacrifice/Amount");
    assert_eq!(recusa("A:SP$ Sacrifice | SacValid$ Creature | Optional$ True"), "API:Sacrifice/Optional");
    // Sem SacValid$ é a própria fonte (padrão do Forge), como "sacrifice ~".
    let (_, t) = traduzir_script(
        "Name:Raio Vivo Inventado\nManaCost:R\nTypes:Creature Elemental\nPT:3/1\n\
         A:AB$ Sacrifice | Cost$ R | SpellDescription$ Sacrifice CARDNAME.\nOracle:x\n",
    )
    .unwrap();
    let Ability::Activated(a) = &t.abilities[0] else { panic!("esperava ativada") };
    assert_eq!(a.effect, Effect::Sacrifice { player: PlayerRef::You, count: Value::Const(1), filter: Filter::IsSelf });
    // "Sacrifice all creatures you control": TODAS, cada uma pelo controlador.
    let t = magica("A:SP$ SacrificeAll | ValidCards$ Creature.YouCtrl");
    assert_eq!(
        t.spell_effect,
        Some(Effect::SacrificeObject { target: ObjRef::All(Selector::creatures().yours()) })
    );
    assert_eq!(recusa("A:SP$ SacrificeAll | ValidCards$ Creature | RememberSacrificed$ True"), "API:SacrificeAll/RememberSacrificed");
    assert_eq!(recusa("A:SP$ SacrificeAll"), "API:SacrificeAll/ValidCards");
}
