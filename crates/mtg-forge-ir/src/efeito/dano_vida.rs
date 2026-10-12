//! Família dano, vida e compra: `Draw`, `GainLife`, `LoseLife`, `DealDamage`,
//! `DamageAll`, `SetLife`, `Poison`.
//!
//! Formas medidas no `definition` do gabarito: "draw a card" é
//! `DrawCards{Const(1), You}`; "target player draws" põe o jogador em
//! `PlayerRef::Target(i)`; dano a alvo que pode ser objeto é
//! `DealDamage{target: ObjRef::Target(i)}` (inclusive "any target"), e dano a
//! alvo que só pode ser jogador é `DealDamageToPlayer`.
//!
//! Dano a vários alvos imita `compile/effect.rs`: "deals N damage to each of up
//! to two targets" é um spec contado e um `DealDamage` por posição
//! (`effect_object::one_per_position`); "N damage divided as you choose among"
//! é `DivideDamage{total, targets}` sobre as posições do spec; "deals N damage
//! to each creature and each player" é `DealDamage{All(seletor)}` seguido de
//! `DealDamageToPlayer` (a ordem do compilador: objetos, depois jogadores).
use mtg_core::ir::{Effect, ObjRef, PlayerRef, TargetKind, Value};

use crate::coletor::Coletor;
use crate::efeito::achatar;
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

/// "Your life total becomes N" / "target player's life total becomes N".
pub fn set_life<'s>(p: &mut Params<'s>, col: &mut Coletor<'s>) -> Result<Effect, Recusa> {
    let amount = count::quantidade(p.exigir("LifeAmount")?, col)?;
    let player = jogador_do_efeito(p, col)?;
    Ok(Effect::SetLife { amount, player })
}

/// "Target player gets N poison counters" (CR 122.1f). `Num$` é obrigatório
/// no Forge (`PoisonEffect` lê sem padrão).
pub fn poison<'s>(p: &mut Params<'s>, col: &mut Coletor<'s>) -> Result<Effect, Recusa> {
    let amount = count::quantidade(p.exigir("Num")?, col)?;
    let player = jogador_do_efeito(p, col)?;
    Ok(Effect::AddPoisonCounters { amount, player })
}

pub fn deal_damage<'s>(p: &mut Params<'s>, col: &mut Coletor<'s>) -> Result<Effect, Recusa> {
    let bruto = p.exigir("NumDmg")?;
    let amount = count::quantidade(bruto, col)?;
    fonte_propria(p)?;
    mapa_de_dano(p)?;
    let faixa = faixa_de_alvos(p)?;
    let dividido = p.tomar("DividedAsYouChoose");
    match (p.tomar("ValidTgts"), p.tomar("Defined")) {
        (Some(_), Some(_)) => Err(p.recusa("Defined", "ValidTgts$ e Defined$ no mesmo elo")),
        (Some(v), None) => {
            let e = valid::alvo(v, p.tomar("TgtPrompt"), col)?;
            let so_jogador = matches!(e.kind, TargetKind::Player(_));
            let (min, max) = faixa.unwrap_or((1, 1));
            if let Some(total) = dividido {
                // O Forge escreve o total duas vezes (`NumDmg$ 3 |
                // DividedAsYouChoose$ 3`); se os dois diferirem, não há como
                // saber qual dos dois a carta divide.
                if total.trim() != bruto.trim() {
                    return Err(p.recusa("DividedAsYouChoose", format!("total dividido '{total}' diferente do dano '{bruto}'")));
                }
                if max < 2 {
                    return Err(p.recusa("DividedAsYouChoose", "dano dividido com um alvo só"));
                }
                let targets = col.novos_alvos(e.kind, e.descricao, min, max)?;
                return Ok(Effect::DivideDamage { total: amount, targets });
            }
            let posicoes = col.novos_alvos(e.kind, e.descricao, min, max)?;
            let passos = posicoes
                .into_iter()
                .map(|i| {
                    if so_jogador {
                        Effect::DealDamageToPlayer { amount: amount.clone(), player: PlayerRef::Target(i) }
                    } else {
                        Effect::DealDamage { amount: amount.clone(), target: ObjRef::Target(i) }
                    }
                })
                .collect();
            Ok(achatar(passos))
        }
        (None, Some(d)) => {
            if faixa.is_some() {
                return Err(p.recusa("TargetMax", "quantidade de alvos sem ValidTgts$"));
            }
            if dividido.is_some() {
                return Err(p.recusa("DividedAsYouChoose", "dano dividido sem ValidTgts$"));
            }
            match defined::lado(d, col) {
                Some(Lado::Jogador) => Ok(Effect::DealDamageToPlayer { amount, player: defined::jogador(d, col)? }),
                Some(Lado::Objeto) => Ok(Effect::DealDamage { amount, target: defined::objeto(d, col)? }),
                None => Err(Recusa::sem_regra(format!("Def:{d}")).na_linha(p.linha())),
            }
        }
        (None, None) => Err(p.recusa("ValidTgts", "dano sem alvo nem Defined$")),
    }
}

/// "~ deals N damage to each creature [and each player]".
///
/// `ValidCards$` é um seletor do campo de batalha (o Forge filtra
/// `getCardsIn(Battlefield)`), e `ValidPlayers$` é um `Defined$` de jogador
/// (`AbilityUtils.getDefinedPlayers`) — por isso passa por
/// [`defined::jogador`], com as mesmas peças `Def:`.
pub fn damage_all<'s>(p: &mut Params<'s>, col: &mut Coletor<'s>) -> Result<Effect, Recusa> {
    let amount = count::quantidade(p.exigir("NumDmg")?, col)?;
    fonte_propria(p)?;
    let mut passos = Vec::new();
    if let Some(v) = p.tomar("ValidCards") {
        let selector = match valid::alvo(v, None, col)?.kind {
            TargetKind::Object(s) => s,
            _ => return Err(p.recusa("ValidCards", format!("seletor de objeto esperado, veio '{v}'"))),
        };
        passos.push(Effect::DealDamage { amount: amount.clone(), target: ObjRef::All(selector) });
    }
    if let Some(d) = p.tomar("ValidPlayers") {
        let player = defined::jogador(d, col).map_err(|r| r.na_linha(p.linha()))?;
        passos.push(Effect::DealDamageToPlayer { amount, player });
    }
    if passos.is_empty() {
        return Err(p.recusa("ValidCards", "dano em massa sem ValidCards$ nem ValidPlayers$"));
    }
    Ok(achatar(passos))
}

/// `DamageResolve`: o fim do "mapa de dano" do Forge (abaixo). No IR o dano de
/// cada elo já foi causado quando o elo resolveu, então fechar o mapa não
/// tem o que fazer — vira `Nothing`, que o encadeamento tira da `Sequence`.
pub fn damage_resolve<'s>(_p: &mut Params<'s>, _col: &mut Coletor<'s>) -> Result<Effect, Recusa> {
    Ok(Effect::Nothing)
}

/// `DamageMap$ True`: o Forge junta o dano dos elos seguintes num lote só e o
/// causa no `DamageResolve` ("deals 4 damage to any target and 2 damage to
/// you", Char). O compilador e a Lua escrevem a mesma frase como `Sequence`
/// de um `DealDamage` por vítima (Char, Chandra's Outrage, Brothers of Fire no
/// gabarito) — a aproximação que `compile/effect.rs` já documenta para
/// "each creature and each player". Imitar a forma deles é o que mantém o
/// motor nos caminhos provados.
fn mapa_de_dano(p: &mut Params) -> Result<(), Recusa> {
    match p.tomar("DamageMap") {
        None | Some("True") => Ok(()),
        Some(v) => Err(p.recusa("DamageMap", format!("valor '{v}'"))),
    }
}

/// `DamageSource$`: o IR não guarda fonte de dano — quem causa é sempre a
/// fonte do efeito (`ctx.source`). Só `Self`, que é o padrão do Forge
/// (`getDefinedCards(null)` devolve a própria carta), cabe.
fn fonte_propria(p: &mut Params) -> Result<(), Recusa> {
    match p.tomar("DamageSource") {
        None | Some("Self") => Ok(()),
        Some(v) => Err(p.recusa("DamageSource", format!("fonte de dano '{v}' diferente da carta: o IR não guarda fonte de dano"))),
    }
}

/// `TargetMin$`/`TargetMax$` literais. `None` quando nenhum dos dois vem (um
/// alvo, obrigatório); o que falta vale 1, o padrão do Forge
/// (`TargetRestrictions`).
pub(crate) fn faixa_de_alvos(p: &mut Params) -> Result<Option<(u8, u8)>, Recusa> {
    let (min, max) = (p.tomar("TargetMin"), p.tomar("TargetMax"));
    if min.is_none() && max.is_none() {
        return Ok(None);
    }
    let ler = |chave: &str, v: Option<&str>| -> Result<u8, Recusa> {
        match v {
            None => Ok(1),
            Some(t) => t
                .trim()
                .parse::<u8>()
                .map_err(|_| p.recusa(chave, format!("quantidade de alvos '{t}' não é número fixo"))),
        }
    };
    let (min, max) = (ler("TargetMin", min)?, ler("TargetMax", max)?);
    if max == 0 || min > max {
        return Err(p.recusa("TargetMax", format!("faixa de alvos {min}..={max}")));
    }
    Ok(Some((min, max)))
}

/// Jogador de compra/vida/descarte/moinho: alvo (`ValidTgts$`), `Defined$`, ou
/// você — o padrão do Forge (`getTargetPlayers` sem `Defined$` é quem ativa).
pub(crate) fn jogador_do_efeito<'s>(p: &mut Params<'s>, col: &mut Coletor<'s>) -> Result<PlayerRef, Recusa> {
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
