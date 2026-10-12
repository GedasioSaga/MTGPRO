//! Quantidades: `NumDmg$ 3`, `LifeAmount$ X`, `NumCards$ 2`.
//!
//! Fase 1 só aceita número literal. Quantidade calculada (`SVar:X:Count$...`)
//! recusa com a peça `Cnt:<cabeça da expressão>`, que é o que o ranking precisa
//! para dizer qual contador vale mais escrever primeiro.
use mtg_core::ir::Value;

use crate::coletor::Coletor;
use crate::recusa::Recusa;

pub fn quantidade(v: &str, col: &mut Coletor) -> Result<Value, Recusa> {
    let t = v.trim();
    if let Ok(n) = t.parse::<i32>() {
        return Ok(Value::Const(n));
    }
    let peca = match col.svar(t) {
        Some(s) => {
            let corpo = s.valor.trim();
            let expr = corpo.strip_prefix("Count$").unwrap_or(corpo);
            let cabeca: String = expr.chars().take_while(|c| c.is_ascii_alphanumeric()).collect();
            format!("Cnt:{cabeca}")
        }
        None => format!("Cnt:{t}"),
    };
    let mut r = Recusa::sem_regra(peca);
    if r.motivo == crate::recusa::MOTIVO_SEM_REGRA {
        r.motivo = "quantidade calculada: a Fase 1 só aceita número fixo".to_string();
    }
    Err(r)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]
    use super::*;
    use crate::script::Svar;
    use std::collections::BTreeMap;

    #[test]
    fn literal_vira_const_e_svar_recusa_com_a_cabeca() {
        let mut svars = BTreeMap::new();
        svars.insert("X".to_string(), Svar { valor: "Count$xPaid".to_string(), numero: 3 });
        let mut c = Coletor::new("Q", &svars);
        assert_eq!(quantidade("3", &mut c).unwrap(), Value::Const(3));
        assert_eq!(quantidade("X", &mut c).unwrap_err().peca, "Cnt:xPaid");
        assert!(c.svar_usada("X"), "SVar lida conta como referenciada");
        assert_eq!(quantidade("Y", &mut c).unwrap_err().peca, "Cnt:Y");
    }
}
