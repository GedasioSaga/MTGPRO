//! Controle de fluxo. Fase 1: só `Cleanup`.
//!
//! `Cleanup` limpa a memória de resolução do Forge (lembrados, impressos,
//! escolhidos). No IR essa memória já morre com a resolução, e nesta fase nada
//! que LEMBRE é traduzido (`Remember*` recusa por parâmetro não consumido) —
//! então limpar é no-op de verdade, e vira `Nothing`, que o encadeamento tira
//! da `Sequence`.
use mtg_core::ir::Effect;

use crate::coletor::Coletor;
use crate::params::Params;
use crate::recusa::Recusa;

const LIMPEZAS: &[&str] = &["ClearRemembered", "ClearImprinted", "ClearChosenCard", "ClearNamedCard", "ClearChosenPlayer"];

pub fn cleanup<'s>(p: &mut Params<'s>, _col: &mut Coletor<'s>) -> Result<Effect, Recusa> {
    for chave in LIMPEZAS {
        match p.tomar(chave) {
            None | Some("True") => {}
            Some(v) => return Err(p.recusa(chave, format!("valor '{v}'"))),
        }
    }
    Ok(Effect::Nothing)
}
