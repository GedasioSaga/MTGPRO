//! Quantidades: `NumDmg$ 3`, `LifeAmount$ X`, `NumCards$ 2`.
//!
//! Fase 1 só aceita número literal. Quantidade calculada (`SVar:X:Count$...`)
//! recusa com a peça `Cnt:<cabeça da expressão>`, que é o que o ranking precisa
//! para dizer qual contador vale mais escrever primeiro, e com o desfecho da
//! tabela (`crate::recusa::Desfecho`).
use mtg_core::ir::{TargetKind, Value};

use crate::coletor::Coletor;
use crate::expr::valid;
use crate::recusa::Recusa;

pub fn quantidade(v: &str, col: &mut Coletor) -> Result<Value, Recusa> {
    let t = v.trim();
    if let Ok(n) = t.parse::<i32>() {
        return Ok(Value::Const(n));
    }
    let peca = match col.svar(t) {
        Some(s) => {
            let corpo = s.valor.trim();
            if let Some(v) = contagem_f1(corpo, col)? {
                return Ok(v);
            }
            let expr = corpo.strip_prefix("Count$").unwrap_or(corpo);
            let cabeca: String = expr.chars().take_while(|c| c.is_ascii_alphanumeric()).collect();
            format!("Cnt:{cabeca}")
        }
        None => format!("Cnt:{t}"),
    };
    // Pelo desfecho da tabela, como toda peça: `Cnt:Valid` (no mapeamento) é
    // "sem regra no tradutor ainda", uma cabeça que o mapeamento nunca viu é
    // "desconhecida". Um motivo próprio aqui esconderia os dois no ranking.
    Err(Recusa::sem_regra(peca))
}

/// Contadores que a família F1 (dano, vida, compra, descarte) precisa:
///
/// - `Count$xPaid` → `Value::X`: o X pago ao lançar/ativar, que é o que o
///   compilador emite para "X damage", "draw X cards" (`parse_amount("x")`).
/// - `Count$Valid <seletor>` → `Value::Count(seletor)`: quantos objetos NO
///   CAMPO casam (o Forge conta `getCardsIn(Battlefield)` quando a zona não
///   vem no nome — `Count$ValidGraveyard` e afins ficam de fora). O seletor
///   passa por [`valid::alvo`], com as mesmas peças `Valid:`/`Prop:`.
///
/// Aritmética do Forge (`/Times.2`, `/Plus.1`, `/HalfUp`) não entra: o sufixo
/// muda o número, e aceitar só a cabeça daria outro valor em silêncio — por
/// isso a forma com `/` cai na recusa normal (`Cnt:<cabeça>`).
/// `Ok(None)` = não é uma destas formas; segue o caminho de recusa.
fn contagem_f1(corpo: &str, col: &mut Coletor) -> Result<Option<Value>, Recusa> {
    if corpo.contains('/') {
        return Ok(None);
    }
    if corpo == "Count$xPaid" {
        col.peca("Cnt:xPaid");
        return Ok(Some(Value::X));
    }
    if let Some(sel) = corpo.strip_prefix("Count$Valid ") {
        let e = valid::alvo(sel.trim(), None, col)?;
        let TargetKind::Object(selector) = e.kind else {
            return Err(Recusa::new("Cnt:Valid", format!("contagem de objetos esperada, veio '{sel}'")));
        };
        col.peca("Cnt:Valid");
        return Ok(Some(Value::Count(selector)));
    }
    Ok(None)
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
        // `Count$xPaid` ganhou regra (F1); a cabeça sem regra continua
        // recusando com o nome dela.
        svars.insert("X".to_string(), Svar { valor: "Count$CardPower".to_string(), numero: 3 });
        let mut c = Coletor::new("Q", &svars);
        assert_eq!(quantidade("3", &mut c).unwrap(), Value::Const(3));
        assert_eq!(quantidade("X", &mut c).unwrap_err().peca, "Cnt:CardPower");
        assert!(c.svar_usada("X"), "SVar lida conta como referenciada");
        assert_eq!(quantidade("Y", &mut c).unwrap_err().peca, "Cnt:Y");
    }

    #[test]
    fn x_pago_e_contagem_no_campo() {
        let mut svars = BTreeMap::new();
        svars.insert("X".to_string(), Svar { valor: "Count$xPaid".to_string(), numero: 1 });
        svars.insert("C".to_string(), Svar { valor: "Count$Valid Creature.YouCtrl".to_string(), numero: 2 });
        svars.insert("D".to_string(), Svar { valor: "Count$xPaid/Times.2".to_string(), numero: 3 });
        svars.insert("P".to_string(), Svar { valor: "Count$Valid Player".to_string(), numero: 4 });
        svars.insert("G".to_string(), Svar { valor: "Count$ValidGraveyard Creature.YouOwn".to_string(), numero: 5 });
        let mut c = Coletor::new("Q", &svars);
        assert_eq!(quantidade("X", &mut c).unwrap(), Value::X);
        assert_eq!(
            quantidade("C", &mut c).unwrap(),
            Value::Count(mtg_core::ir::Selector::creatures().yours()),
            "\"each creature you control\" do compilador: dono no owner_scope"
        );
        assert!(c.pecas().contains("Cnt:xPaid") && c.pecas().contains("Cnt:Valid"));
        // Aritmética do Forge muda o número: recusa em vez de ler só a cabeça.
        assert_eq!(quantidade("D", &mut c).unwrap_err().peca, "Cnt:xPaid");
        // Jogador não é objeto que se conte no campo.
        assert_eq!(quantidade("P", &mut c).unwrap_err().peca, "Cnt:Valid");
        // Outra zona é outra peça.
        assert_eq!(quantidade("G", &mut c).unwrap_err().peca, "Cnt:ValidGraveyard");
    }
}
