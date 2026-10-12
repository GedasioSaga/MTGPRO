//! Família zona. Fase 1: só `Destroy` (alvo único ou `Defined$`).
//!
//! "Destroy target creature. It can't be regenerated." é
//! `Destroy{target, no_regeneration: true}` no compilador, e é o `NoRegen$ True`
//! do Forge.
use mtg_core::ir::{Effect, TargetKind};

use crate::coletor::Coletor;
use crate::expr::{defined, valid};
use crate::params::Params;
use crate::recusa::Recusa;

pub fn destroy<'s>(p: &mut Params<'s>, col: &mut Coletor<'s>) -> Result<Effect, Recusa> {
    let no_regeneration = match p.tomar("NoRegen") {
        None => false,
        Some("True") => true,
        Some(v) => return Err(p.recusa("NoRegen", format!("valor '{v}'"))),
    };
    let target = match (p.tomar("ValidTgts"), p.tomar("Defined")) {
        (Some(_), Some(_)) => return Err(p.recusa("Defined", "ValidTgts$ e Defined$ no mesmo elo")),
        (Some(v), None) => {
            let e = valid::alvo(v, p.tomar("TgtPrompt"), col)?;
            if !matches!(e.kind, TargetKind::Object(_)) {
                return Err(p.recusa("ValidTgts", format!("destruir pede objeto, veio '{v}'")));
            }
            mtg_core::ir::ObjRef::Target(col.novo_alvo(e.kind, e.descricao)?)
        }
        (None, Some(d)) => defined::objeto(d, col).map_err(|r| r.na_linha(p.linha()))?,
        (None, None) => return Err(p.recusa("ValidTgts", "destruir sem alvo nem Defined$")),
    };
    Ok(Effect::Destroy { target, no_regeneration })
}
