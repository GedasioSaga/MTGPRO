#![allow(clippy::unwrap_used, clippy::expect_used)]
//! Tradução de scripts inteiros. Os scripts são escritos à mão para o teste,
//! com nomes inventados: nenhum arquivo do Forge entra no repositório.
use mtg_core::card::{Ability, TriggerCondition};
use mtg_core::ir::{Cost, Effect, Filter, Keyword, ObjRef, PlayerRef, Selector, TargetKind, Value};
use mtg_core::types::CardType;
use mtg_forge_ir::normaliza::canonica;
use mtg_forge_ir::{parse_script, traduzir_face, traduzir_script};

fn efeito_da_magica(script: &str) -> (Effect, Vec<mtg_core::ir::TargetSpec>) {
    let (_, t) = traduzir_script(script).unwrap();
    (t.spell_effect.unwrap(), t.spell_targets)
}

#[test]
fn raio_inventado_vira_o_mesmo_ir_do_compilador() {
    let (e, alvos) = efeito_da_magica(
        "Name:Faisca Inventada\nManaCost:R\nTypes:Instant\n\
         A:SP$ DealDamage | ValidTgts$ Any | NumDmg$ 3 | SpellDescription$ CARDNAME deals 3 damage to any target.\n\
         Oracle:Faisca Inventada deals 3 damage to any target.\n",
    );
    assert_eq!(e, Effect::DealDamage { amount: Value::Const(3), target: ObjRef::Target(0) });
    assert_eq!(alvos.len(), 1);
    assert!(matches!(alvos[0].kind, TargetKind::ObjectOrPlayer(_, PlayerRef::Each)));
}

#[test]
fn sub_habilidade_encadeia_e_targeted_aponta_para_o_pai() {
    let script = "Name:Pacto Inventado\nManaCost:1 B\nTypes:Sorcery\n\
                  A:SP$ Draw | ValidTgts$ Player | NumCards$ 2 | SubAbility$ DBPerde | SpellDescription$ x\n\
                  SVar:DBPerde:DB$ LoseLife | Defined$ Targeted | LifeAmount$ 2\n\
                  Oracle:Target player draws two cards and loses 2 life.\n";
    let (e, alvos) = efeito_da_magica(script);
    assert_eq!(
        e,
        Effect::Sequence(vec![
            Effect::DrawCards { count: Value::Const(2), player: PlayerRef::Target(0) },
            Effect::LoseLife { amount: Value::Const(2), player: PlayerRef::Target(0) },
        ])
    );
    assert_eq!(alvos.len(), 1);
    let (_, t) = traduzir_script(script).unwrap();
    for p in ["API:Draw", "API:LoseLife", "Def:Targeted", "Valid:Player"] {
        assert!(t.pecas.contains(p), "faltou a peça {p}: {:?}", t.pecas);
    }
}

#[test]
fn etb_com_alvo_e_opcional() {
    let (_, t) = traduzir_script(
        "Name:Arqueiro Inventado\nManaCost:1 R\nTypes:Creature Goblin Archer\nPT:1/1\nK:Reach\n\
         T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | OptionalDecider$ You | Execute$ TrigDano | TriggerDescription$ When CARDNAME enters, you may have it deal 1 damage to any target.\n\
         SVar:TrigDano:DB$ DealDamage | ValidTgts$ Any | NumDmg$ 1\n\
         SVar:AIPreference:Qualquer\n\
         Oracle:Reach\\nWhen this creature enters, you may have it deal 1 damage to any target.\n",
    )
    .unwrap();
    assert_eq!(t.abilities.len(), 2);
    assert_eq!(t.abilities[0], Ability::Keyword(Keyword::Reach));
    let Ability::Triggered(g) = &t.abilities[1] else { panic!("esperava gatilho: {:?}", t.abilities[1]) };
    assert_eq!(g.trigger, TriggerCondition::EntersBattlefield(Selector::battlefield(Filter::IsSelf)));
    assert!(g.optional);
    assert_eq!(g.targets.len(), 1);
    assert_eq!(g.effect, Effect::DealDamage { amount: Value::Const(1), target: ObjRef::Target(0) });
    assert!(g.text.contains("Arqueiro Inventado"), "CARDNAME vira o nome no texto exibido");
}

#[test]
fn entra_ou_ataca_vira_um_gatilho_so_com_any() {
    let (_, t) = traduzir_script(
        "Name:Titã Inventado\nManaCost:4 R R\nTypes:Creature Giant\nPT:6/6\n\
         T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ TrigDano | TriggerDescription$ x\n\
         T:Mode$ Attacks | ValidCard$ Card.Self | Execute$ TrigDano | Secondary$ True | TriggerDescription$ x\n\
         SVar:TrigDano:DB$ DealDamage | ValidTgts$ Any | NumDmg$ 3\n\
         Oracle:Whenever this creature enters or attacks, it deals 3 damage to any target.\n",
    )
    .unwrap();
    let [Ability::Triggered(g)] = t.abilities.as_slice() else { panic!("esperava UM gatilho: {:?}", t.abilities) };
    assert_eq!(
        g.trigger,
        TriggerCondition::Any(vec![
            TriggerCondition::EntersBattlefield(Selector::battlefield(Filter::IsSelf)),
            TriggerCondition::Attacks(Selector::battlefield(Filter::IsSelf)),
        ])
    );
    assert!(t.pecas.contains("T:Secondary") && t.pecas.contains("T:Attacks"), "{:?}", t.pecas);
    // Metades que fazem coisas diferentes não se juntam: recusa.
    let p = recusa(
        "Name:B\nManaCost:R\nTypes:Creature Giant\nPT:1/1\n\
         T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ TrigA\n\
         T:Mode$ Attacks | ValidCard$ Card.Self | Execute$ TrigB | Secondary$ True\n\
         SVar:TrigA:DB$ Draw\nSVar:TrigB:DB$ Draw | NumCards$ 2\nOracle:x\n",
    );
    assert_eq!(p, "T:Secondary");
}

#[test]
fn ativada_com_custo_composto() {
    let (_, t) = traduzir_script(
        "Name:Tomo Inventado\nManaCost:3\nTypes:Artifact\n\
         A:AB$ Draw | Cost$ 4 T | NumCards$ 1 | SpellDescription$ Draw a card.\n\
         Oracle:{4}, {T}: Draw a card.\n",
    )
    .unwrap();
    let Ability::Activated(a) = &t.abilities[0] else { panic!("esperava ativada") };
    assert_eq!(a.cost, Cost::Composite(vec![Cost::Mana(vec![mtg_core::mana::ManaSymbol::Generic(4)]), Cost::Tap]));
    assert_eq!(a.effect, Effect::DrawCards { count: Value::Const(1), player: PlayerRef::You });
    assert_eq!(a.text, "{4}, {T}: Draw a card.");
}

#[test]
fn pump_ativado_com_limite_por_turno() {
    let (_, t) = traduzir_script(
        "Name:Carnical Inventado\nManaCost:1 B\nTypes:Creature Zombie\nPT:2/2\n\
         A:AB$ Pump | Cost$ Sac<1/Creature.Other/another creature> | NumAtt$ +2 | NumDef$ +2 | ActivationLimit$ 1 | SpellDescription$ CARDNAME gets +2/+2 until end of turn. Activate only once each turn.\n\
         Oracle:Sacrifice another creature: Carnical Inventado gets +2/+2 until end of turn. Activate only once each turn.\n",
    )
    .unwrap();
    let Ability::Activated(a) = &t.abilities[0] else { panic!("esperava ativada") };
    assert_eq!(a.uses_per_turn, Some(1));
    assert_eq!(
        a.effect,
        Effect::ModifyPT {
            target: ObjRef::SelfObject,
            power: Value::Const(2),
            toughness: Value::Const(2),
            duration: mtg_core::ir::Duration::EndOfTurn
        }
    );
    for p in ["API:Pump", "Def:Self", "AB:ActivationLimit"] {
        assert!(t.pecas.contains(p), "faltou a peça {p}: {:?}", t.pecas);
    }
    let r = traduzir_script(
        "Name:A\nManaCost:B\nTypes:Creature Zombie\nPT:1/1\nA:AB$ Pump | Cost$ B | NumAtt$ +1 | ActivationLimit$ X\nOracle:x\n",
    )
    .unwrap_err();
    assert_eq!(r.peca, "API:Pump/ActivationLimit");
}

#[test]
fn aura_conjura_pelo_enchant_sem_sp() {
    let (_, t) = traduzir_script(
        "Name:Bencao Inventada\nManaCost:W\nTypes:Enchantment Aura\nK:Enchant:Creature\n\
         T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ TrigCompra | TriggerDescription$ When CARDNAME enters, draw a card.\n\
         SVar:TrigCompra:DB$ Draw\n\
         Oracle:Enchant creature\\nWhen Bencao Inventada enters, draw a card.\n",
    )
    .unwrap();
    assert_eq!(t.abilities[0], Ability::Keyword(Keyword::Enchant(Box::new(Filter::HasType(CardType::Creature)))));
    assert!(t.spell_effect.is_none(), "Aura não tem SP$: é permanente");
    assert!(t.pecas.contains("K:Enchant"));
}

#[test]
fn cleanup_some_da_sequencia() {
    let (e, _) = efeito_da_magica(
        "Name:Limpo Inventado\nManaCost:W\nTypes:Instant\n\
         A:SP$ GainLife | LifeAmount$ 4 | SubAbility$ DBLimpa\nSVar:DBLimpa:DB$ Cleanup | ClearRemembered$ True\n\
         Oracle:You gain 4 life.\n",
    );
    assert_eq!(e, Effect::GainLife { amount: Value::Const(4), player: PlayerRef::You });
}

#[test]
fn destruir_sem_regenerar_com_filtro() {
    let (e, alvos) = efeito_da_magica(
        "Name:Golpe Inventado\nManaCost:1 B\nTypes:Instant\n\
         A:SP$ Destroy | ValidTgts$ Creature.nonArtifact | NoRegen$ True\n\
         Oracle:Destroy target nonartifact creature. It can't be regenerated.\n",
    );
    assert_eq!(e, Effect::Destroy { target: ObjRef::Target(0), no_regeneration: true });
    let TargetKind::Object(sel) = &alvos[0].kind else { panic!("esperava objeto") };
    assert_eq!(
        sel.filter,
        Filter::And(vec![Filter::HasType(CardType::Creature), Filter::Not(Box::new(Filter::HasType(CardType::Artifact)))])
    );
}

// ---------------------------------------------------------------------------
// Recusas: cada uma com a peça certa.
// ---------------------------------------------------------------------------

fn recusa(script: &str) -> String {
    traduzir_script(script).unwrap_err().peca
}

#[test]
fn parametro_nao_consumido_recusa_com_a_peca() {
    let p = recusa(
        "Name:A\nManaCost:R\nTypes:Instant\nA:SP$ DealDamage | ValidTgts$ Any | NumDmg$ 2 | DamageSource$ Remembered\nOracle:x\n",
    );
    assert_eq!(p, "API:DealDamage/DamageSource");
}

#[test]
fn face_com_lealdade_usa_a_peca_da_quarentena_fixa() {
    let (_, t) = traduzir_script(
        "Name:Andarilho Inventado\nManaCost:2 W\nTypes:Legendary Planeswalker Teste\nLoyalty:3\nK:Vigilance\nOracle:Vigilance\n",
    )
    .unwrap();
    assert!(t.pecas.contains(mtg_forge_ir::liberacao::PECA_LEALDADE), "{:?}", t.pecas);
    assert!(mtg_forge_ir::liberacao::QUARENTENA_FIXA.contains(&mtg_forge_ir::liberacao::PECA_LEALDADE));
    let (_, sem) = traduzir_script("Name:Urso Inventado\nManaCost:1 G\nTypes:Creature Bear\nPT:2/2\nK:Vigilance\nOracle:Vigilance\n")
        .unwrap();
    assert!(!sem.pecas.contains(mtg_forge_ir::liberacao::PECA_LEALDADE), "só quem tem Loyalty usa a peça");
}

#[test]
fn api_sem_regra_recusa_com_a_peca() {
    // `Counter` ganhou regra na F2; `Clash` segue sem regra em todas as famílias.
    assert_eq!(recusa("Name:A\nManaCost:U\nTypes:Instant\nA:SP$ Clash\nOracle:x\n"), "API:Clash");
    assert_eq!(
        recusa("Name:A\nManaCost:U\nTypes:Instant\nA:SP$ DelayedTrigger | Mode$ Phase\nOracle:x\n"),
        "API:DelayedTrigger",
        "peça da tabela de recusas"
    );
}

#[test]
fn estatica_substituicao_e_chave_estranha_recusam() {
    assert_eq!(
        recusa("Name:A\nManaCost:G\nTypes:Creature Elf\nPT:1/1\nS:Mode$ Panharmonicon | ValidMode$ ChangesZone\nOracle:x\n"),
        "S:Panharmonicon"
    );
    assert_eq!(
        recusa("Name:A\nManaCost:G\nTypes:Creature Elf\nPT:1/1\nR:Event$ Draw | ValidPlayer$ You | ReplaceWith$ X\nOracle:x\n"),
        "R:Draw"
    );
    assert_eq!(
        recusa("Name:A\nManaCost:G\nTypes:Instant\nA:SP$ Draw\nS:Mode$ ReduceCost | ValidCard$ Card.Self | Type$ Spell | Amount$ 1\nOracle:x\n"),
        "S:ReduceCost[em mágica]"
    );
    assert_eq!(recusa("Name:A\nManaCost:G\nTypes:Creature Elf\nPT:1/1\nText:fora do script\nOracle:x\n"), "Script:chave Text");
}

#[test]
fn svar_de_habilidade_orfa_recusa() {
    assert_eq!(
        recusa("Name:A\nManaCost:G\nTypes:Creature Elf\nPT:1/1\nK:Trample\nSVar:DBNada:DB$ Draw | NumCards$ 1\nOracle:Trample\n"),
        "Script:SVar órfã"
    );
}

#[test]
fn ciclo_de_svar_recusa_sem_estourar_a_pilha() {
    let p = recusa(
        "Name:A\nManaCost:R\nTypes:Sorcery\nA:SP$ Draw | SubAbility$ DBA\n\
         SVar:DBA:DB$ Draw | SubAbility$ DBB\nSVar:DBB:DB$ Draw | SubAbility$ DBA\nOracle:x\n",
    );
    assert_eq!(p, "Script:SubAbility");
}

#[test]
fn magica_sem_sp_e_permanente_com_sp_recusam() {
    assert_eq!(recusa("Name:A\nManaCost:R\nTypes:Sorcery\nK:Flash\nOracle:x\n"), "Script:SP$");
    assert_eq!(
        recusa("Name:A\nManaCost:1 G\nTypes:Creature Elf\nPT:1/1\nA:SP$ PermanentCreature | Cost$ 3\nOracle:x\n"),
        "API:PermanentCreature[SP$ em permanente]"
    );
    assert_eq!(
        recusa("Name:A\nManaCost:R\nTypes:Instant\nA:SP$ Draw\nA:AB$ Draw | Cost$ 1\nOracle:x\n"),
        "API:Draw[AB$ em mágica]"
    );
    assert_eq!(
        recusa("Name:A\nManaCost:W\nTypes:Enchantment Aura\nK:Enchant:Creature\nA:SP$ Attach | ValidTgts$ Creature\nOracle:x\n"),
        "API:Attach[SP$ em permanente]",
        "a Aura conjura pelo Enchant; SP$ Attach é outra regra"
    );
}

#[test]
fn multiface_fica_para_depois() {
    assert_eq!(recusa("Name:A\nTypes:Creature\nPT:1/1\nALTERNATE\nName:B\nTypes:Creature\nPT:2/2\n"), "Layout:multiface");
}

#[test]
fn entrada_hostil_nao_entra_em_panico() {
    for lixo in ["", ":", "A:", "A:|||", "A:SP$", "T:Mode$", "SVar::", "\u{0}\u{0}", "K:Toxic:999999", "PT:/", "Types:"] {
        let s = parse_script(lixo);
        for f in &s.faces {
            let _ = traduzir_face(f);
        }
        let _ = traduzir_script(lixo);
    }
}

#[test]
fn forma_canonica_iguala_a_mesma_carta_escrita_de_dois_jeitos() {
    // O mesmo efeito com a sub-habilidade vazia (Cleanup) e sem ela.
    let (_, t1) = traduzir_script("Name:A\nManaCost:W\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 2\nOracle:x\n").unwrap();
    let (_, t2) = traduzir_script(
        "Name:A\nManaCost:W\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 2 | SubAbility$ L\nSVar:L:DB$ Cleanup | ClearRemembered$ True\nOracle:y\n",
    )
    .unwrap();
    assert_eq!(
        canonica(&t1.abilities, t1.spell_effect.as_ref(), &t1.spell_targets),
        canonica(&t2.abilities, t2.spell_effect.as_ref(), &t2.spell_targets)
    );
}
