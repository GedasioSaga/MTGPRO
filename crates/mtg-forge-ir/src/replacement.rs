//! `R:` → `ReplacementAbility`. Só a construção que o IR já tem e que o
//! compilador escreve: "~ enters tapped" e "~ enters tapped unless you control
//! X" (CR 614.1c).
//!
//! No Forge as duas são `R:Event$ Moved | ValidCard$ Card.Self | Destination$
//! Battlefield | ReplaceWith$ X` com `SVar:X:DB$ Tap | ETB$ True | Defined$
//! Self`, e a forma "unless" põe `ConditionPresent$ <filtro> |
//! ConditionCompare$ EQ0` (vira se NÃO houver nenhum). No IR a substituição é o
//! próprio evento (`EntersTapped`/`EntersTappedUnless`) e o efeito é `Nothing`,
//! como no `definition` do gabarito.
use mtg_core::card::{ReplacementAbility, ReplacementEvent};
use mtg_core::ir::{Cmp, Condition, Effect, Selector, Value, ZoneScope};

use crate::coletor::Coletor;
use crate::expr::carta::{self, Lugar};
use crate::params::Params;
use crate::recusa::Recusa;
use crate::script::pares;

pub fn traduzir<'s>(valor: &'s str, linha: usize, col: &mut Coletor<'s>) -> Result<ReplacementAbility, Recusa> {
    let ps = pares(valor).map_err(|p| Recusa::new("Script:R", format!("corpo malformado '{p}'")).na_linha(linha))?;
    let Some((("Event", evento), resto)) = ps.split_first().map(|(a, b)| (*a, b)) else {
        return Err(Recusa::new("Script:R", "substituição sem Event$").na_linha(linha));
    };
    if evento != "Moved" {
        return Err(Recusa::sem_regra(format!("R:{evento}")).na_linha(linha));
    }
    let mut p = Params::new("R:Moved", resto.to_vec(), linha)?;
    let valida = p.exigir("ValidCard")?;
    let destino = p.exigir("Destination")?;
    if !carta::e_a_propria(valida) || destino != "Battlefield" || p.tomar("Origin").is_some() {
        return Err(Recusa::sem_regra("R:Moved[*>Battlefield]").na_linha(linha));
    }
    match p.tomar("ReplacementResult") {
        None | Some("Updated") => {}
        Some(v) => return Err(p.recusa("ReplacementResult", format!("valor '{v}'"))),
    }
    let nome = p.exigir("ReplaceWith")?;
    let descricao = p.tomar("Description");
    p.exigir_tudo_consumido()?;

    let event = entra_virado(nome, col)?;
    col.peca("Prop:Self");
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

    fn substituicao(linha: &str, corpo: &str) -> Result<ReplacementAbility, Recusa> {
        let mut svars = BTreeMap::new();
        svars.insert("ETBTapped".to_string(), Svar { valor: corpo.to_string(), numero: 5 });
        let mut c = Coletor::new("Teste", &svars);
        traduzir(linha, 1, &mut c)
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
    }
}
