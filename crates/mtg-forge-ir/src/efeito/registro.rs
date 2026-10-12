//! Tabela de regras de efeito: UMA linha por API do Forge.
//!
//! Regra nova = uma função no arquivo da família + uma linha aqui. É a linha
//! daqui que dá chamador à regra; o portão mede por peça (`API:<nome>`), então
//! regra sem linha aparece como "suporte 0" e reprova a peça.
use mtg_core::ir::Effect;

use super::{cartas, dano_vida, ficha_marcador, fluxo, mana, pt_keyword, zona};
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
    // F1: dano, vida, descarte, moinho, scry, surveil, mana.
    ("DamageAll", dano_vida::damage_all),
    ("SetLife", dano_vida::set_life),
    ("Poison", dano_vida::poison),
    ("Discard", cartas::discard),
    ("Mill", cartas::mill),
    ("Scry", cartas::scry),
    ("Surveil", cartas::surveil),
    ("Mana", mana::efeito),
    ("DamageResolve", dano_vida::damage_resolve),
    // F4: ficha e marcador.
    ("Token", ficha_marcador::token),
    ("Investigate", ficha_marcador::investigate),
    ("PutCounter", ficha_marcador::put_counter),
    ("PutCounterAll", ficha_marcador::put_counter_all),
    ("RemoveCounter", ficha_marcador::remove_counter),
    ("MultiplyCounter", ficha_marcador::multiply_counter),
    ("CopyPermanent", ficha_marcador::copy_permanent),
    // F2: zona, remoção, anular, sacrificar.
    ("ChangeZone", zona::change_zone),
    ("ChangeZoneAll", zona::change_zone_all),
    ("DestroyAll", zona::destroy_all),
    ("Sacrifice", zona::sacrifice),
    ("Counter", zona::counter),
    ("Attach", zona::attach),
    ("SacrificeAll", zona::sacrifice_all),
    // F3: P/T e palavra-chave.
    ("Pump", pt_keyword::pump),
    ("PumpAll", pt_keyword::pump_all),
    ("Debuff", pt_keyword::debuff),
    ("Protection", pt_keyword::protection),
    ("Animate", pt_keyword::animate),
    ("AnimateAll", pt_keyword::animate_all),
];

pub fn regra(api: &str) -> Option<Regra> {
    API_REGRAS.iter().find(|(nome, _)| *nome == api).map(|(_, r)| *r)
}
