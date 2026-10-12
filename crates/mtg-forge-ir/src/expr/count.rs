//! Quantidades: `NumDmg$ 3`, `LifeAmount$ X`, `NumCards$ 2`.
//!
//! Fase 1 só aceita número literal. Quantidade calculada (`SVar:X:Count$...`)
//! recusa com a peça `Cnt:<cabeça da expressão>`, que é o que o ranking precisa
//! para dizer qual contador vale mais escrever primeiro, e com o desfecho da
//! tabela (`crate::recusa::Desfecho`).
use mtg_core::ir::{Filter, ObjRef, PlayerRef, Selector, TargetKind, Value, ZoneScope};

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
    if let Some(sel) = corpo.strip_prefix("Count$ValidGraveyard ") {
        let selector = cartas_no_cemiterio(sel.trim())?;
        col.peca("Cnt:ValidGraveyard");
        return Ok(Some(Value::Count(selector)));
    }
    // A própria carta e o seu total de vida: `Count$CardPower` é o poder da
    // carta que tem a habilidade (o `~` do oráculo), não de um alvo.
    let (peca, v) = match corpo {
        "Count$CardPower" => ("Cnt:CardPower", Value::PowerOf(ObjRef::SelfObject)),
        "Count$CardToughness" => ("Cnt:CardToughness", Value::ToughnessOf(ObjRef::SelfObject)),
        "Count$YourLifeTotal" => ("Cnt:YourLifeTotal", Value::LifeOf(PlayerRef::You)),
        _ => return Ok(None),
    };
    col.peca(peca);
    Ok(Some(v))
}

/// `Count$ValidGraveyard Creature.YouOwn` → "creature cards in your
/// graveyard": `Count(Selector{Graveyard, filtro, dono})`, a forma de
/// `compile/amount.rs` (`ZONE_SUFFIXES`). No cemitério quem "controla" é o
/// dono (CR 108.4), então `YouOwn` e `YouCtrl` dizem o mesmo.
///
/// Só tipo de carta (com `,` como "ou") e dono: qualquer outra propriedade
/// recusa com `Cnt:ValidGraveyard`, porque o filtro de propriedade de
/// [`valid`] foi escrito para o campo de batalha.
fn cartas_no_cemiterio(expr: &str) -> Result<Selector, Recusa> {
    let recusa = |m: String| Recusa::new("Cnt:ValidGraveyard", m);
    let mut dono: Option<Option<PlayerRef>> = None;
    let mut tipos: Vec<Filter> = Vec::new();
    for alt in expr.split(',').map(str::trim) {
        let (base, props) = alt.split_once('.').unwrap_or((alt, ""));
        let mut quem: Option<PlayerRef> = None;
        for prop in props.split('+').filter(|p| !p.is_empty()) {
            let p = match prop {
                "YouOwn" | "YouCtrl" => PlayerRef::You,
                "OppOwn" | "OppCtrl" => PlayerRef::Opponents,
                outra => return Err(recusa(format!("propriedade '{outra}' no cemitério sem regra"))),
            };
            if quem.replace(p).is_some() {
                return Err(recusa(format!("dois donos em '{alt}'")));
            }
        }
        if dono.as_ref().is_some_and(|d| *d != quem) {
            return Err(recusa(format!("alternativas com donos diferentes em '{expr}'")));
        }
        dono = Some(quem);
        match base {
            "Card" => tipos.push(Filter::Any),
            b => match valid::tipo_de_carta(b) {
                Some(t) => tipos.push(Filter::HasType(t)),
                None => return Err(recusa(format!("base '{b}' no cemitério sem regra"))),
            },
        }
    }
    let filter = if tipos.contains(&Filter::Any) {
        Filter::Any
    } else if tipos.len() == 1 {
        tipos.pop().unwrap_or(Filter::Any)
    } else {
        Filter::Or(tipos)
    };
    Ok(Selector { zone: ZoneScope::Graveyard, filter, owner_scope: dono.flatten(), max: None })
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
        svars.insert("X".to_string(), Svar { valor: "Count$Domain".to_string(), numero: 3 });
        let mut c = Coletor::new("Q", &svars);
        assert_eq!(quantidade("3", &mut c).unwrap(), Value::Const(3));
        assert_eq!(quantidade("X", &mut c).unwrap_err().peca, "Cnt:Domain");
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
        svars.insert("G".to_string(), Svar { valor: "Count$ValidExile Creature.YouOwn".to_string(), numero: 5 });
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
        // Outra zona é outra peça, sem regra.
        assert_eq!(quantidade("G", &mut c).unwrap_err().peca, "Cnt:ValidExile");
    }

    #[test]
    fn cemiterio_carta_propria_e_vida() {
        use mtg_core::types::CardType;
        let mut svars = BTreeMap::new();
        for (k, v) in [
            ("A", "Count$ValidGraveyard Creature.YouOwn"),
            ("B", "Count$ValidGraveyard Instant.YouCtrl,Sorcery.YouCtrl"),
            ("C", "Count$ValidGraveyard Card"),
            ("D", "Count$ValidGraveyard Creature.YouOwn,Land.OppOwn"),
            ("E", "Count$ValidGraveyard Creature.nonToken"),
            ("F", "Count$CardPower"),
            ("V", "Count$YourLifeTotal"),
        ] {
            svars.insert(k.to_string(), Svar { valor: v.to_string(), numero: 1 });
        }
        let mut c = Coletor::new("Q", &svars);
        let cem = |filter, owner_scope| Value::Count(Selector { zone: ZoneScope::Graveyard, filter, owner_scope, max: None });
        assert_eq!(quantidade("A", &mut c).unwrap(), cem(Filter::HasType(CardType::Creature), Some(PlayerRef::You)));
        assert_eq!(
            quantidade("B", &mut c).unwrap(),
            cem(Filter::Or(vec![Filter::HasType(CardType::Instant), Filter::HasType(CardType::Sorcery)]), Some(PlayerRef::You))
        );
        assert_eq!(quantidade("C", &mut c).unwrap(), cem(Filter::Any, None), "sem dono: todos os cemitérios");
        assert!(quantidade("D", &mut c).is_err(), "donos diferentes não cabem num seletor");
        assert_eq!(quantidade("E", &mut c).unwrap_err().peca, "Cnt:ValidGraveyard");
        assert_eq!(quantidade("F", &mut c).unwrap(), Value::PowerOf(ObjRef::SelfObject));
        assert_eq!(quantidade("V", &mut c).unwrap(), Value::LifeOf(PlayerRef::You));
    }
}
