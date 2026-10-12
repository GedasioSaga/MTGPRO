//! `Cost$ 2 R T Sac<1/CARDNAME>` → `Cost`.
//!
//! A forma imita o compilador: um custo só vira a variante direta (`Cost::Tap`,
//! `Cost::Mana`); mais de um vira `Composite` na ordem impressa, com TODOS os
//! símbolos de mana juntos num `Cost::Mana` na posição do primeiro — que é como
//! o oráculo escreve ("{2}{R}, {T}, Sacrifice ~").
use mtg_core::ir::{Cost, Filter, PlayerRef, Value};

use crate::coletor::Coletor;
use crate::expr::valid;
use crate::moldura;
use crate::recusa::Recusa;

pub fn traduzir(texto: &str, col: &mut Coletor) -> Result<Cost, Recusa> {
    let mut partes: Vec<Cost> = Vec::new();
    let mut mana = Vec::new();
    let mut pos_mana: Option<usize> = None;
    for token in tokens(texto)? {
        if let Some(s) = moldura::simbolo(token) {
            if pos_mana.is_none() {
                pos_mana = Some(partes.len());
                partes.push(Cost::Mana(Vec::new()));
            }
            mana.push(s);
            col.peca("Cost:Mana");
            continue;
        }
        let parte = match token {
            "T" => {
                col.peca("Cost:T");
                Cost::Tap
            }
            "Q" => {
                col.peca("Cost:Q");
                Cost::Untap
            }
            outro => composto(outro, col)?,
        };
        partes.push(parte);
    }
    if let Some(i) = pos_mana {
        if let Some(slot) = partes.get_mut(i) {
            *slot = Cost::Mana(mana);
        }
    }
    match partes.len() {
        0 => Err(Recusa::new("Cost:vazio", format!("custo '{texto}' sem nenhuma parte"))),
        1 => Ok(partes.pop().unwrap_or(Cost::Free)),
        _ => Ok(Cost::Composite(partes)),
    }
}

/// Quebra no espaço, mas não dentro de `<...>`: "Sac<1/Creature.Other/another
/// creature>" é um token só.
fn tokens(texto: &str) -> Result<Vec<&str>, Recusa> {
    let mut out = Vec::new();
    let mut profundidade = 0i32;
    let mut inicio: Option<usize> = None;
    for (i, c) in texto.char_indices() {
        match c {
            '<' => profundidade += 1,
            '>' => profundidade -= 1,
            _ => {}
        }
        if profundidade < 0 {
            return Err(Recusa::new("Cost:sintaxe", format!("'>' sem '<' em '{texto}'")));
        }
        if c.is_whitespace() && profundidade == 0 {
            if let Some(s) = inicio.take() {
                out.push(&texto[s..i]);
            }
        } else if inicio.is_none() {
            inicio = Some(i);
        }
    }
    if profundidade != 0 {
        return Err(Recusa::new("Cost:sintaxe", format!("'<' sem '>' em '{texto}'")));
    }
    if let Some(s) = inicio {
        out.push(&texto[s..]);
    }
    Ok(out)
}

/// `Nome<arg1/arg2/...>`.
fn composto(token: &str, col: &mut Coletor) -> Result<Cost, Recusa> {
    let (nome, args) = match token.split_once('<') {
        Some((n, resto)) => (n, resto.strip_suffix('>').unwrap_or(resto)),
        None => (token, ""),
    };
    let args: Vec<&str> = args.split('/').collect();
    let quantos = || -> Result<u8, Recusa> {
        let n = args.first().copied().unwrap_or_default();
        match n.parse::<u8>() {
            Ok(v) if v >= 1 => Ok(v),
            _ => Err(Recusa::sem_regra(format!("Cost:{nome}[{n}]"))),
        }
    };
    let custo = match nome {
        "Sac" => {
            let n = quantos()?;
            let o_que = args.get(1).copied().unwrap_or_default();
            Cost::Sacrifice(n, filtro_do_que_se_paga(o_que, col)?)
        }
        "PayLife" => Cost::PayLife(Value::Const(i32::from(quantos()?))),
        "Discard" => {
            let n = quantos()?;
            match args.get(1).copied() {
                Some("Card") => Cost::Discard(n, Filter::Any),
                outro => return Err(Recusa::sem_regra(format!("Cost:Discard[{}]", outro.unwrap_or_default()))),
            }
        }
        // Lealdade antes da quantidade: "+0" (`AddCounter<0/LOYALTY>`) é
        // habilidade de lealdade, não custo de zero marcadores.
        "SubCounter" | "AddCounter" if args.get(1).is_some_and(|t| t.eq_ignore_ascii_case("LOYALTY")) => {
            return Err(Recusa::new(
                crate::liberacao::PECA_LEALDADE,
                "habilidade de lealdade (loyalty_change) sem regra no tradutor ainda",
            ));
        }
        "SubCounter" | "AddCounter" => marcador_de_si(nome, quantos()?, &args)?,
        outro => return Err(Recusa::sem_regra(format!("Cost:{outro}"))),
    };
    col.peca(format!("Cost:{nome}"));
    Ok(custo)
}

/// `SubCounter<1/CHARGE>` ("Remove a charge counter from ~") e
/// `AddCounter<1/M1M1>` ("Put a -1/-1 counter on ~") — sempre na PRÓPRIA carta,
/// como `Cost::RemoveCounters`/`AddCountersToSelf` e o compilador
/// (`compile/counters.rs::remove_counters_cost`). Marcador de outro objeto
/// ("from a creature you control") não tem forma no `Cost`; lealdade é
/// habilidade de lealdade (`loyalty_change`), não custo.
fn marcador_de_si(nome: &str, n: u8, args: &[&str]) -> Result<Cost, Recusa> {
    let tipo = args.get(1).copied().unwrap_or_default();
    if !matches!(args.get(2).copied(), None | Some("CARDNAME" | "NICKNAME")) {
        return Err(Recusa::new(format!("Cost:{nome}"), "marcador de outro objeto que não a própria carta"));
    }
    let kind = crate::efeito::ficha_marcador::tipo_de_marcador(tipo).ok_or_else(|| {
        Recusa::new(
            format!("Marcador:{}", tipo.to_ascii_uppercase()),
            "marcador fora do léxico do compilador (o motor não executa a regra dele)",
        )
    })?;
    Ok(if nome == "SubCounter" { Cost::RemoveCounters(n, kind) } else { Cost::AddCountersToSelf(n, kind) })
}

/// O que se sacrifica: a própria carta, ou um permanente SEU que casa o filtro.
fn filtro_do_que_se_paga(o_que: &str, col: &mut Coletor) -> Result<Filter, Recusa> {
    if o_que == "CARDNAME" || o_que == "Self" {
        return Ok(Filter::IsSelf);
    }
    let mut filtros = Vec::new();
    for alt in o_que.split(';') {
        let (f, dono) = valid::filtro_de_objeto(alt, col)?;
        // Custo de sacrifício é sempre de permanente próprio; um filtro que fale
        // de permanente alheio não tem leitura fiel aqui.
        if !matches!(dono, None | Some(PlayerRef::You)) {
            return Err(Recusa::new("Cost:Sac", format!("sacrifício de permanente alheio '{o_que}'")));
        }
        filtros.push(f);
    }
    Ok(if filtros.len() == 1 { filtros.pop().unwrap_or(Filter::Any) } else { Filter::Or(filtros) })
}

/// Custo na grafia do oráculo, para o texto exibido: "2 R T" → "{2}{R}, {T}".
pub fn texto(custo: &str) -> String {
    let mut partes: Vec<String> = Vec::new();
    let mut mana = String::new();
    for token in tokens(custo).unwrap_or_default() {
        if moldura::simbolo(token).is_some() {
            mana.push_str(&format!("{{{token}}}"));
            continue;
        }
        if !mana.is_empty() {
            partes.push(std::mem::take(&mut mana));
        }
        partes.push(match token {
            "T" => "{T}".to_string(),
            "Q" => "{Q}".to_string(),
            outro => outro.to_string(),
        });
    }
    if !mana.is_empty() {
        partes.push(mana);
    }
    partes.join(", ")
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]
    use super::*;
    use mtg_core::mana::{Color, ManaSymbol};
    use mtg_core::types::CardType;
    use std::collections::BTreeMap;

    fn custo(t: &str) -> Result<Cost, Recusa> {
        let svars = BTreeMap::new();
        let mut c = Coletor::new("X", &svars);
        traduzir(t, &mut c)
    }

    #[test]
    fn formas_que_o_compilador_escreve() {
        assert_eq!(custo("T").unwrap(), Cost::Tap);
        assert_eq!(
            custo("1 B T").unwrap(),
            Cost::Composite(vec![
                Cost::Mana(vec![ManaSymbol::Generic(1), ManaSymbol::Colored(Color::Black)]),
                Cost::Tap
            ])
        );
        assert_eq!(
            custo("T Sac<1/CARDNAME>").unwrap(),
            Cost::Composite(vec![Cost::Tap, Cost::Sacrifice(1, Filter::IsSelf)])
        );
        assert_eq!(
            custo("2 Sac<1/Creature>").unwrap(),
            Cost::Composite(vec![
                Cost::Mana(vec![ManaSymbol::Generic(2)]),
                Cost::Sacrifice(1, Filter::HasType(CardType::Creature))
            ])
        );
        assert_eq!(
            custo("T Discard<1/Card>").unwrap(),
            Cost::Composite(vec![Cost::Tap, Cost::Discard(1, Filter::Any)])
        );
        assert_eq!(custo("PayLife<2>").unwrap(), Cost::PayLife(Value::Const(2)));
    }

    #[test]
    fn sacrificio_com_descricao_com_espaco_e_um_token() {
        assert_eq!(
            custo("Sac<1/Creature.Other/another creature>").unwrap(),
            Cost::Sacrifice(1, Filter::And(vec![Filter::HasType(CardType::Creature), Filter::IsOther]))
        );
    }

    #[test]
    fn o_que_nao_conhece_recusa() {
        assert_eq!(custo("PayEnergy<2>").unwrap_err().peca, "Cost:PayEnergy");
        assert_eq!(custo("Sac<X/Creature>").unwrap_err().peca, "Cost:Sac[X]");
        assert_eq!(custo("Discard<1/Hand>").unwrap_err().peca, "Cost:Discard[Hand]");
        assert!(custo("Sac<1/Creature").is_err(), "'<' sem fechar");
        assert!(custo("").is_err());
    }

    #[test]
    fn marcador_da_propria_carta_como_custo() {
        use mtg_core::types::CounterKind;
        assert_eq!(
            custo("2 T SubCounter<1/CHARGE>").unwrap(),
            Cost::Composite(vec![
                Cost::Mana(vec![ManaSymbol::Generic(2)]),
                Cost::Tap,
                Cost::RemoveCounters(1, CounterKind::Charge)
            ]),
            "a forma do compilador para os Trigons"
        );
        assert_eq!(custo("SubCounter<1/P1P1/NICKNAME>").unwrap(), Cost::RemoveCounters(1, CounterKind::PlusOnePlusOne));
        assert_eq!(custo("AddCounter<1/M1M1>").unwrap(), Cost::AddCountersToSelf(1, CounterKind::MinusOneMinusOne));
        assert_eq!(custo("AddCounter<1/LOYALTY>").unwrap_err().peca, crate::liberacao::PECA_LEALDADE);
        assert_eq!(custo("AddCounter<0/LOYALTY>").unwrap_err().peca, crate::liberacao::PECA_LEALDADE, "+0 é lealdade");
        assert_eq!(custo("SubCounter<X/LOYALTY>").unwrap_err().peca, crate::liberacao::PECA_LEALDADE);
        assert_eq!(custo("SubCounter<1/P1P1/Creature.YouCtrl/a creature you control>").unwrap_err().peca, "Cost:SubCounter");
        assert_eq!(custo("SubCounter<X/STORAGE>").unwrap_err().peca, "Cost:SubCounter[X]");
        assert_eq!(custo("SubCounter<1/ENERGY>").unwrap_err().peca, "Marcador:ENERGY");
        assert!(custo("SubCounter<1>").is_err(), "sem tipo de marcador");
    }

    #[test]
    fn texto_na_grafia_do_oraculo() {
        assert_eq!(texto("2 R T"), "{2}{R}, {T}");
        assert_eq!(texto("T Sac<1/CARDNAME>"), "{T}, Sac<1/CARDNAME>");
    }
}
