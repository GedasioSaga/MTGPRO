//! Tabela de regras de efeito: UMA linha por API do Forge.
//!
//! Regra nova = uma função no arquivo da família + uma linha aqui. É a linha
//! daqui que dá chamador à regra; o portão mede por peça (`API:<nome>`), então
//! regra sem linha aparece como "suporte 0" e reprova a peça.
use mtg_core::ir::Effect;

use super::{dano_vida, fluxo, zona};
use crate::coletor::Coletor;
use crate::params::Params;
use crate::recusa::Recusa;

pub type Regra = for<'s> fn(&mut Params<'s>, &mut Coletor<'s>) -> Result<Effect, Recusa>;

pub const API_REGRAS: &[(&str, Regra)] = &[
    ("Draw", dano_vida::draw),
    ("GainLife", dano_vida::gain_life),
    ("LoseLife", dano_vida::lose_life),
    ("DealDamage", dano_vida::deal_damage),
    ("Destroy", zona::destroy),
    ("Cleanup", fluxo::cleanup),
    // F2 — zona.
    ("ChangeZone", zona::change_zone),
    ("ChangeZoneAll", zona::change_zone_all),
    ("DestroyAll", zona::destroy_all),
    ("Sacrifice", zona::sacrifice),
    ("Counter", zona::counter),
    ("Attach", zona::attach),
    ("SacrificeAll", zona::sacrifice_all),
];

pub fn regra(api: &str) -> Option<Regra> {
    API_REGRAS.iter().find(|(nome, _)| *nome == api).map(|(_, r)| *r)
}
