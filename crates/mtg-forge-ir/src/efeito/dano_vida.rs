//! Família dano, vida e compra: `Draw`, `GainLife`, `LoseLife`, `DealDamage`.
//!
//! Formas medidas no `definition` do gabarito: "draw a card" é
//! `DrawCards{Const(1), You}`; "target player draws" põe o jogador em
//! `PlayerRef::Target(i)`; dano a alvo que pode ser objeto é
//! `DealDamage{target: ObjRef::Target(i)}` (inclusive "any target"), e dano a
//! alvo que só pode ser jogador é `DealDamageToPlayer`.
use mtg_core::ir::{Effect, ObjRef, PlayerRef, TargetKind, Value};

use crate::coletor::Coletor;
use crate::expr::defined::{self, Lado};
use crate::expr::{count, valid};
use crate::params::Params;
use crate::recusa::Recusa;

pub fn draw<'s>(p: &mut Params<'s>, col: &mut Coletor<'s>) -> Result<Effect, Recusa> {
    let count = match p.tomar("NumCards") {
        Some(v) => count::quantidade(v, col)?,
        None => Value::Const(1),
    };
    let player = jogador_do_efeito(p, col)?;
    Ok(Effect::DrawCards { count, player })
}

pub fn gain_life<'s>(p: &mut Params<'s>, col: &mut Coletor<'s>) -> Result<Effect, Recusa> {
    let amount = count::quantidade(p.exigir("LifeAmount")?, col)?;
    let player = jogador_do_efeito(p, col)?;
    Ok(Effect::GainLife { amount, player })
}

pub fn lose_life<'s>(p: &mut Params<'s>, col: &mut Coletor<'s>) -> Result<Effect, Recusa> {
    let amount = count::quantidade(p.exigir("LifeAmount")?, col)?;
    let player = jogador_do_efeito(p, col)?;
    Ok(Effect::LoseLife { amount, player })
}

pub fn deal_damage<'s>(p: &mut Params<'s>, col: &mut Coletor<'s>) -> Result<Effect, Recusa> {
    let amount = count::quantidade(p.exigir("NumDmg")?, col)?;
    match (p.tomar("ValidTgts"), p.tomar("Defined")) {
        (Some(_), Some(_)) => Err(p.recusa("Defined", "ValidTgts$ e Defined$ no mesmo elo")),
        (Some(v), None) => {
            let e = valid::alvo(v, p.tomar("TgtPrompt"), col)?;
            let so_jogador = matches!(e.kind, TargetKind::Player(_));
            let i = col.novo_alvo(e.kind, e.descricao)?;
            Ok(if so_jogador {
                Effect::DealDamageToPlayer { amount, player: PlayerRef::Target(i) }
            } else {
                Effect::DealDamage { amount, target: ObjRef::Target(i) }
            })
        }
        (None, Some(d)) => match defined::lado(d, col) {
            Some(Lado::Jogador) => Ok(Effect::DealDamageToPlayer { amount, player: defined::jogador(d, col)? }),
            Some(Lado::Objeto) => Ok(Effect::DealDamage { amount, target: defined::objeto(d, col)? }),
            None => Err(Recusa::sem_regra(format!("Def:{d}")).na_linha(p.linha())),
        },
        (None, None) => Err(p.recusa("ValidTgts", "dano sem alvo nem Defined$")),
    }
}

/// Jogador de compra/vida: alvo (`ValidTgts$`), `Defined$`, ou você.
fn jogador_do_efeito<'s>(p: &mut Params<'s>, col: &mut Coletor<'s>) -> Result<PlayerRef, Recusa> {
    match (p.tomar("ValidTgts"), p.tomar("Defined")) {
        (Some(_), Some(_)) => Err(p.recusa("Defined", "ValidTgts$ e Defined$ no mesmo elo")),
        (Some(v), None) => {
            let e = valid::alvo(v, p.tomar("TgtPrompt"), col)?;
            if !matches!(e.kind, TargetKind::Player(_)) {
                return Err(p.recusa("ValidTgts", format!("alvo de jogador esperado, veio '{v}'")));
            }
            Ok(PlayerRef::Target(col.novo_alvo(e.kind, e.descricao)?))
        }
        (None, Some(d)) => defined::jogador(d, col).map_err(|r| r.na_linha(p.linha())),
        (None, None) => Ok(PlayerRef::You),
    }
}
