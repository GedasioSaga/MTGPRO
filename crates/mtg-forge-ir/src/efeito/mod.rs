//! Despacho por `API$` e encadeamento de sub-habilidades.
//!
//! Uma linha `SP$ X | ... | SubAbility$ DBY` mais `SVar:DBY:DB$ Y | ...` vira
//! `Effect::Sequence([X, Y])`, na ordem do Forge. Cada elo é uma regra de
//! [`registro::API_REGRAS`]; o despacho chama a regra, encadeia o
//! `SubAbility$` e exige que TODO parâmetro do elo tenha sido consumido.
//!
//! Regra de revisão: nenhuma regra aqui tem braço curinga que devolva `Ok`.
pub mod cartas;
pub mod dano_vida;
pub mod ficha_marcador;
pub mod fluxo;
pub mod mana;
pub mod pt_keyword;
pub mod registro;
pub mod zona;

use mtg_core::ir::Effect;

use crate::coletor::Coletor;
use crate::params::Params;
use crate::recusa::Recusa;
use crate::script::pares;

/// Cadeia mais funda que isto é ciclo de SVar ou script patológico: recusa.
pub const PROFUNDIDADE_MAXIMA: u8 = 16;

/// Traduz um elo já separado em `API$` e parâmetros, mais a cauda dele.
pub fn traduzir_efeito<'s>(api: &str, mut p: Params<'s>, col: &mut Coletor<'s>, prof: u8) -> Result<Effect, Recusa> {
    if prof > PROFUNDIDADE_MAXIMA {
        return Err(Recusa::new("Script:SubAbility", "cadeia de SVar funda demais (ciclo?)").na_linha(p.linha()));
    }
    let regra = registro::regra(api).ok_or_else(|| Recusa::sem_regra(format!("API:{api}")).na_linha(p.linha()))?;
    let sub = p.tomar("SubAbility");
    let efeito = regra(&mut p, col)?;
    p.exigir_tudo_consumido()?;
    col.peca(format!("API:{api}"));
    let mut seq = vec![efeito];
    if let Some(nome) = sub {
        seq.push(traduzir_svar(nome, col, prof + 1)?);
    }
    Ok(achatar(seq))
}

/// Elo guardado numa SVar (`Execute$`, `SubAbility$`): tem de ser `DB$`.
pub fn traduzir_svar<'s>(nome: &str, col: &mut Coletor<'s>, prof: u8) -> Result<Effect, Recusa> {
    if prof > PROFUNDIDADE_MAXIMA {
        return Err(Recusa::new("Script:SubAbility", "cadeia de SVar funda demais (ciclo?)"));
    }
    let svar = col
        .svar(nome)
        .ok_or_else(|| Recusa::new("Script:SVar", format!("SVar '{nome}' referenciada e ausente")))?;
    let ps = pares(&svar.valor)
        .map_err(|p| Recusa::new("Script:SVar", format!("corpo malformado '{p}'")).na_linha(svar.numero))?;
    let Some(((tipo, api), resto)) = ps.split_first().map(|(a, b)| (*a, b)) else {
        return Err(Recusa::new("Script:SVar", format!("SVar '{nome}' vazia")).na_linha(svar.numero));
    };
    if tipo != "DB" {
        return Err(Recusa::new(format!("Script:{tipo}$"), "elo encadeado que não é DB$").na_linha(svar.numero));
    }
    let p = Params::new(format!("API:{api}"), resto.to_vec(), svar.numero)?;
    traduzir_efeito(api, p, col, prof)
}

/// `Sequence` sem aninhamento e sem `Nothing`; um elo só vira ele mesmo.
pub fn achatar(efeitos: Vec<Effect>) -> Effect {
    let mut plano = Vec::new();
    for e in efeitos {
        match e {
            Effect::Nothing => {}
            Effect::Sequence(v) => match achatar(v) {
                Effect::Sequence(w) => plano.extend(w),
                Effect::Nothing => {}
                outro => plano.push(outro),
            },
            outro => plano.push(outro),
        }
    }
    match plano.len() {
        0 => Effect::Nothing,
        1 => plano.pop().unwrap_or(Effect::Nothing),
        _ => Effect::Sequence(plano),
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]
    use super::*;
    use mtg_core::ir::{PlayerRef, Value};

    fn compra(n: i32) -> Effect {
        Effect::DrawCards { count: Value::Const(n), player: PlayerRef::You }
    }

    #[test]
    fn achatar_tira_nothing_e_aninhamento_sem_reordenar() {
        let e = achatar(vec![Effect::Sequence(vec![compra(1), Effect::Nothing]), compra(2)]);
        assert_eq!(e, Effect::Sequence(vec![compra(1), compra(2)]));
        assert_eq!(achatar(vec![Effect::Nothing, compra(3)]), compra(3));
        assert_eq!(achatar(vec![Effect::Nothing]), Effect::Nothing);
    }
}
