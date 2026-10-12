//! `R:` → a habilidade que o compilador escreve para a mesma regra. Só as
//! construções que o IR já tem:
//!
//! | Forge | IR |
//! |---|---|
//! | `Moved` + `DB$ Tap ETB$ True` | `Replacement(EntersTapped)`, efeito `Nothing` |
//! | idem + `ConditionPresent$ X ConditionCompare$ EQ0` | `Replacement(EntersTappedUnless(existe X))` |
//! | `Untap` no passo de desvirar do controlador | `Static(sel, DoesNotUntap)` |
//! | `DamageDone` com `Prevent$ True` | `Static(sel, PreventAllDamage/Combat/Noncombat)` |
//! | `Counter` da própria mágica, `Layer$ CantHappen` | `Keyword(CantBeCountered)` |
//!
//! "~ enters tapped" (CR 614.1c) é `R:Event$ Moved | ValidCard$ Card.Self |
//! Destination$ Battlefield | ReplaceWith$ X` com `SVar:X:DB$ Tap | ETB$ True |
//! Defined$ Self`; a forma "unless" vira se NÃO houver nenhum X. As duas
//! últimas linhas da tabela são substituições no Forge e estática/palavra-chave
//! no compilador — o que o motor lê é a forma do compilador.
use mtg_core::card::{Ability, ReplacementAbility, ReplacementEvent, StaticAbility, StaticMod};
use mtg_core::ir::{Cmp, Condition, Effect, Keyword, Selector, Value, ZoneScope};

use crate::coletor::Coletor;
use crate::expr::carta::{self, Lugar};
use crate::params::Params;
use crate::recusa::Recusa;
use crate::script::pares;
use crate::static_;

/// `e_magica`: a face é instantâneo/feitiço. Ali só "não pode ser
/// anulada" faz sentido (vale na pilha); o resto recusa.
pub fn traduzir<'s>(valor: &'s str, linha: usize, e_magica: bool, col: &mut Coletor<'s>) -> Result<Ability, Recusa> {
    let ps = pares(valor).map_err(|p| Recusa::new("Script:R", format!("corpo malformado '{p}'")).na_linha(linha))?;
    let Some((("Event", evento), resto)) = ps.split_first().map(|(a, b)| (*a, b)) else {
        return Err(Recusa::new("Script:R", "substituição sem Event$").na_linha(linha));
    };
    let mut p = Params::new(format!("R:{evento}"), resto.to_vec(), linha)?;
    let habilidade = match (evento, e_magica) {
        ("Counter", _) => {
            col.peca("R:Counter");
            col.peca("Prop:Self");
            nao_pode_ser_anulada(&mut p)?
        }
        // A peça de `Moved` sai da SVar (entra virado / a menos que).
        ("Moved", false) => {
            col.peca("Prop:Self");
            Ability::Replacement(entra(&mut p, col)?)
        }
        ("Untap", false) => {
            col.peca("R:Untap");
            nao_desvira(&mut p, col)?
        }
        ("DamageDone", false) => previne(&mut p, col)?,
        (_, true) => {
            return Err(Recusa::new(format!("R:{evento}[em mágica]"), "substituição em instantâneo/feitiço sem regra ainda")
                .na_linha(linha))
        }
        _ => return Err(Recusa::sem_regra(format!("R:{evento}")).na_linha(linha)),
    };
    p.exigir_tudo_consumido()?;
    Ok(habilidade)
}

/// `ActiveZones$ Battlefield` é onde a substituição de um permanente vale de
/// qualquer jeito; outra zona (cemitério, comando) recusa.
fn zona_ativa(p: &mut Params) -> Result<(), Recusa> {
    match p.tomar("ActiveZones") {
        None | Some("Battlefield") => Ok(()),
        Some(z) => Err(p.recusa("ActiveZones", format!("substituição ativa em '{z}'"))),
    }
}

fn estatica(affects: Selector, modification: StaticMod, p: &mut Params) -> Ability {
    let text = p.tomar("Description").unwrap_or_default().to_string();
    Ability::Static(StaticAbility { condition: Condition::Always, affects, modification, text })
}

/// "This spell can't be countered."
fn nao_pode_ser_anulada(p: &mut Params) -> Result<Ability, Recusa> {
    let (valida, sa, camada) = (p.exigir("ValidCard")?, p.tomar("ValidSA"), p.tomar("Layer"));
    if !carta::e_a_propria(valida) || !matches!(sa, None | Some("Spell")) || camada != Some("CantHappen") {
        return Err(p.recusa("ValidCard", "anular outra coisa que não esta mágica"));
    }
    p.tomar("Description");
    Ok(Ability::Keyword(Keyword::CantBeCountered))
}

/// "~ doesn't untap during your untap step." / "Enchanted creature doesn't
/// untap during its controller's untap step." (`ValidStepTurnToController$
/// You` = no passo de desvirar do controlador do objeto).
fn nao_desvira(p: &mut Params, col: &mut Coletor) -> Result<Ability, Recusa> {
    zona_ativa(p)?;
    let valida = p.exigir("ValidCard")?;
    if p.tomar("ValidStepTurnToController") != Some("You") || p.tomar("Layer") != Some("CantHappen") {
        return Err(p.recusa("ValidStepTurnToController", "fora do passo de desvirar do próprio controlador"));
    }
    let affects = static_::seletor_do_campo(valida, col)?;
    Ok(estatica(affects, StaticMod::DoesNotUntap, p))
}

/// "Prevent all [combat|noncombat] damage that would be dealt to X." O
/// compilador escreve como estática de prevenção (CR 615), não como
/// substituição.
fn previne(p: &mut Params, col: &mut Coletor) -> Result<Ability, Recusa> {
    if p.tomar("Prevent") != Some("True") {
        // Substituição de dano de verdade (`ReplaceWith$`): sem regra ainda.
        return Err(Recusa::sem_regra("R:DamageDone").na_linha(p.linha()));
    }
    zona_ativa(p)?;
    let affects = static_::seletor_do_campo(p.exigir("ValidTarget")?, col)?;
    let m = match p.tomar("IsCombat") {
        None => StaticMod::PreventAllDamage,
        Some("True") => StaticMod::PreventCombatDamage,
        Some("False") => StaticMod::PreventNoncombatDamage,
        Some(v) => return Err(p.recusa("IsCombat", format!("valor '{v}'"))),
    };
    col.peca("R:DamageDone[Prevent]");
    Ok(estatica(affects, m, p))
}

fn entra<'s>(p: &mut Params<'s>, col: &mut Coletor<'s>) -> Result<ReplacementAbility, Recusa> {
    let valida = p.exigir("ValidCard")?;
    let destino = p.exigir("Destination")?;
    if !carta::e_a_propria(valida) || destino != "Battlefield" || p.tomar("Origin").is_some() {
        return Err(Recusa::sem_regra("R:Moved[*>Battlefield]").na_linha(p.linha()));
    }
    match p.tomar("ReplacementResult") {
        None | Some("Updated") => {}
        Some(v) => return Err(p.recusa("ReplacementResult", format!("valor '{v}'"))),
    }
    let nome = p.exigir("ReplaceWith")?;
    let descricao = p.tomar("Description");
    // A SVar é lida só depois de todo parâmetro da linha ter sido visto: uma
    // linha com parâmetro estranho recusa por ELE, não pela SVar.
    p.exigir_tudo_consumido()?;
    let event = entra_virado(nome, col)?;
    Ok(ReplacementAbility { event, replacement: Effect::Nothing, text: col.texto(descricao) })
}

/// A SVar da substituição: `DB$ Tap | ETB$ True | Defined$ Self`, com ou sem
/// a condição "a menos que".
fn entra_virado(nome: &str, col: &mut Coletor) -> Result<ReplacementEvent, Recusa> {
    let svar = col
        .svar(nome)
        .ok_or_else(|| Recusa::new("Script:SVar", format!("SVar '{nome}' referenciada e ausente")))?;
    let ps = pares(&svar.valor)
        .map_err(|p| Recusa::new("Script:SVar", format!("corpo malformado '{p}'")).na_linha(svar.numero))?;
    let Some((("DB", api), resto)) = ps.split_first().map(|(a, b)| (*a, b)) else {
        return Err(Recusa::new("R:Moved/ReplaceWith", "substituição que não é DB$").na_linha(svar.numero));
    };
    if api != "Tap" {
        return Err(Recusa::sem_regra(format!("R:Moved[ETB {api}]")).na_linha(svar.numero));
    }
    let mut p = Params::new("R:Moved[ETBTapped]", resto.to_vec(), svar.numero)?;
    match (p.tomar("ETB"), p.tomar("Defined")) {
        (Some("True"), Some("Self" | "ReplacedCard")) => {}
        _ => return Err(p.recusa("ETB", "virar que não é o da própria carta entrando")),
    }
    let event = match (p.tomar("ConditionPresent"), p.tomar("ConditionCompare")) {
        (None, None) => {
            col.peca("R:Moved[ETBTapped]");
            ReplacementEvent::EntersTapped
        }
        (Some(presente), Some("EQ0")) => {
            let (filtro, dono) = carta::filtro(presente, Lugar::Campo, col)?;
            let quantos = Value::Count(Selector { zone: ZoneScope::Battlefield, filter: filtro, owner_scope: dono, max: None });
            col.peca("R:Moved[ETBTappedUnless]");
            ReplacementEvent::EntersTappedUnless(Condition::Compare(quantos, Cmp::Ge, Value::Const(1)))
        }
        _ => return Err(p.recusa("ConditionCompare", "condição de entrar virado sem forma no IR")),
    };
    p.exigir_tudo_consumido()?;
    Ok(event)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]
    use super::*;
    use crate::script::Svar;
    use mtg_core::ir::Filter;
    use mtg_core::types::{CardType, Supertype};
    use std::collections::BTreeMap;

    fn habilidade(linha: &str, corpo: &str, e_magica: bool) -> Result<Ability, Recusa> {
        let mut svars = BTreeMap::new();
        svars.insert("ETBTapped".to_string(), Svar { valor: corpo.to_string(), numero: 5 });
        let mut c = Coletor::new("Teste", &svars);
        traduzir(linha, 1, e_magica, &mut c)
    }

    fn substituicao(linha: &str, corpo: &str) -> Result<ReplacementAbility, Recusa> {
        match habilidade(linha, corpo, false)? {
            Ability::Replacement(r) => Ok(r),
            outra => panic!("não é substituição: {outra:?}"),
        }
    }

    const MOVED: &str =
        "Event$ Moved | ValidCard$ Card.Self | Destination$ Battlefield | ReplacementResult$ Updated | ReplaceWith$ ETBTapped";

    #[test]
    fn entra_virado() {
        let r = substituicao(MOVED, "DB$ Tap | Defined$ Self | ETB$ True").unwrap();
        assert_eq!(r.event, ReplacementEvent::EntersTapped);
        assert_eq!(r.replacement, Effect::Nothing);
    }

    #[test]
    fn entra_virado_a_menos_que() {
        let r = substituicao(
            MOVED,
            "DB$ Tap | Defined$ Self | ETB$ True | ConditionPresent$ Land.Basic+YouCtrl | ConditionCompare$ EQ0",
        )
        .unwrap();
        let sel = Selector {
            zone: ZoneScope::Battlefield,
            filter: Filter::And(vec![Filter::HasType(CardType::Land), Filter::HasSupertype(Supertype::Basic)]),
            owner_scope: Some(mtg_core::ir::PlayerRef::You),
            max: None,
        };
        assert_eq!(
            r.event,
            ReplacementEvent::EntersTappedUnless(Condition::Compare(Value::Count(sel), Cmp::Ge, Value::Const(1)))
        );
    }

    #[test]
    fn nao_desvira_e_nao_pode_ser_anulada_sao_a_forma_do_compilador() {
        let h = habilidade(
            "Event$ Untap | ValidCard$ Card.Self | ValidStepTurnToController$ You | Layer$ CantHappen | Description$ x",
            "",
            false,
        )
        .unwrap();
        let Ability::Static(s) = h else { panic!("{h:?}") };
        assert_eq!((s.affects, s.modification), (Selector::battlefield(Filter::IsSelf), StaticMod::DoesNotUntap));
        let anular = "Event$ Counter | ValidCard$ Card.Self | ValidSA$ Spell | Layer$ CantHappen | Description$ x";
        assert_eq!(habilidade(anular, "", true).unwrap(), Ability::Keyword(Keyword::CantBeCountered));
        assert_eq!(habilidade(anular, "", false).unwrap(), Ability::Keyword(Keyword::CantBeCountered));
        // Desvirar no passo de OUTRO jogador não é a mesma regra.
        let r = habilidade("Event$ Untap | ValidCard$ Card.Self | Layer$ CantHappen", "", false);
        assert_eq!(r.unwrap_err().peca, "R:Untap/ValidStepTurnToController");
        let h = habilidade(
            "Event$ Untap | ActiveZones$ Battlefield | ValidCard$ Creature.EnchantedBy | ValidStepTurnToController$ You | Layer$ CantHappen",
            "",
            false,
        )
        .unwrap();
        let Ability::Static(s) = h else { panic!("{h:?}") };
        assert_eq!(s.affects, Selector::battlefield(Filter::AttachedHost));
    }

    #[test]
    fn prevencao_vira_estatica_por_tipo_de_dano() {
        let previne = |linha: &str| match habilidade(linha, "", false).unwrap() {
            Ability::Static(s) => (s.affects, s.modification),
            outra => panic!("{outra:?}"),
        };
        let (sel, m) = previne("Event$ DamageDone | ActiveZones$ Battlefield | Prevent$ True | ValidTarget$ Card.Self");
        assert_eq!((sel, m), (Selector::battlefield(Filter::IsSelf), StaticMod::PreventAllDamage));
        let (sel, m) = previne(
            "Event$ DamageDone | ActiveZones$ Battlefield | Prevent$ True | ValidTarget$ Creature.YouCtrl | IsCombat$ True",
        );
        assert_eq!(sel, Selector::battlefield(Filter::HasType(CardType::Creature)).yours());
        assert_eq!(m, StaticMod::PreventCombatDamage);
        let (_, m) = previne("Event$ DamageDone | Prevent$ True | ValidTarget$ Creature | IsCombat$ False");
        assert_eq!(m, StaticMod::PreventNoncombatDamage);
        // Jogador como alvo da prevenção não é objeto no campo.
        let r = habilidade("Event$ DamageDone | Prevent$ True | ValidTarget$ You", "", false);
        assert_eq!(r.unwrap_err().peca, "Valid:You");
        let r = habilidade("Event$ DamageDone | ValidTarget$ Card.Self | ReplaceWith$ X", "", false);
        assert_eq!(r.unwrap_err().peca, "R:DamageDone");
    }

    #[test]
    fn outras_formas_recusam() {
        let r = substituicao(MOVED, "DB$ Tap | Defined$ Self | ETB$ True | ConditionPresent$ Land.YouCtrl | ConditionCompare$ GE3");
        assert_eq!(r.unwrap_err().peca, "R:Moved[ETBTapped]/ConditionCompare");
        let r = substituicao(MOVED, "DB$ PutCounter | Defined$ Self | ETB$ True | CounterType$ P1P1 | CounterNum$ 1");
        assert_eq!(r.unwrap_err().peca, "R:Moved[ETB PutCounter]");
        let r = substituicao("Event$ DamageDone | ValidTarget$ Card.Self | ReplaceWith$ ETBTapped", "DB$ Tap");
        assert_eq!(r.unwrap_err().peca, "R:DamageDone");
        let r = substituicao(
            "Event$ Moved | ValidCard$ Creature.YouCtrl | Destination$ Battlefield | ReplaceWith$ ETBTapped",
            "DB$ Tap | Defined$ ReplacedCard | ETB$ True",
        );
        assert_eq!(r.unwrap_err().peca, "R:Moved[*>Battlefield]");
        let r = habilidade(MOVED, "DB$ Tap | Defined$ Self | ETB$ True", true);
        assert_eq!(r.unwrap_err().peca, "R:Moved[em mágica]");
    }
}
