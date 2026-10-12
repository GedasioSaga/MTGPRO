//! Família mana: `API$ Mana`.
//!
//! Duas formas no IR, como no compilador (`compile/activated.rs` e
//! `compile/effect_player.rs`):
//!
//! - `AB$ Mana` é **habilidade de mana** (`Ability::Mana`, CR 605.1a): não usa
//!   a pilha e é o que `engine/cast.rs::collect_sources` enxerga para pagar
//!   custo. A sub-habilidade vira a cláusula-carona (`ManaAbility::rider`),
//!   que só cabe sem alvo — com alvo a habilidade deixa de ser de mana (CR
//!   605.1a) e recusa.
//! - `SP$`/`DB$ Mana` é o **efeito** de uma mágica ou de um elo (`Dark
//!   Ritual`): `Effect::AddMana`/`AddManaAnyColor`.
//!
//! A diferença que mais engana é a de "qualquer cor": em `ManaProduction`,
//! `AnyColor(n)` são n manas de UMA cor só ("three mana of any one color",
//! Gilded Lotus — o `Produced$ Any | Amount$ 3` do Forge); em `Effect`,
//! `AddManaAnyColor{count}` escolhe a cor de cada mana por conta própria ("in
//! any combination of colors" — o `Produced$ Combo Any` do Forge). Cada forma
//! do Forge só vai para a variante de mesmo sentido; o resto recusa.
use mtg_core::card::{Ability, ManaAbility, ManaProduction};
use mtg_core::ir::{Condition, Effect, PlayerRef, Value};
use mtg_core::mana::{Color, ManaSymbol};

use crate::coletor::Coletor;
use crate::cost;
use crate::expr::count;
use crate::params::Params;
use crate::recusa::Recusa;

/// O que `Produced$` + `Amount$` produzem, antes de virar habilidade ou efeito.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Producao {
    /// Símbolos fixos, já repetidos pela quantidade: "Add {C}{C}".
    Fixos(Vec<ManaSymbol>),
    /// n manas de UMA cor escolhida (`Produced$ Any`).
    UmaCorQualquer(u8),
    /// n manas, cada uma de qualquer cor (`Produced$ Combo Any`).
    CombinacaoQualquer(u8),
    /// Uma cor entre as listadas (`Produced$ Combo W U`), uma mana.
    UmaEntre(Vec<ManaSymbol>),
    /// Um símbolo vezes uma quantidade calculada.
    Dinamica(ManaSymbol, Value),
}

/// `AB$ Mana` inteira → `Ability::Mana`. `custo_bruto` é o `Cost$` já
/// exigido por quem chama; `p` vem sem ele.
pub fn habilidade<'s>(custo_bruto: &'s str, mut p: Params<'s>, col: &mut Coletor<'s>) -> Result<Ability, Recusa> {
    let cost = cost::traduzir(custo_bruto, col).map_err(|r| r.na_linha(p.linha()))?;
    let producao = producao(&mut p, col)?;
    quem_recebe(&mut p)?;
    let production = match producao {
        Producao::Fixos(s) => ManaProduction::Fixed(s),
        Producao::UmaCorQualquer(n) => ManaProduction::AnyColor(n),
        // Uma mana de "qualquer combinação" é uma mana de qualquer cor.
        Producao::CombinacaoQualquer(1) => ManaProduction::AnyColor(1),
        Producao::CombinacaoQualquer(n) => {
            return Err(p.recusa(
                "Produced",
                format!("{n} manas em qualquer combinação de cores: ManaProduction só tem n de UMA cor"),
            ));
        }
        Producao::UmaEntre(s) => ManaProduction::OneOf(s),
        Producao::Dinamica(symbol, amount) => ManaProduction::Dynamic { symbol, amount },
    };
    let descricao = col.texto(p.tomar("SpellDescription"));
    let sub = p.tomar("SubAbility");
    p.exigir_tudo_consumido()?;
    col.peca("API:Mana");
    let rider = match sub {
        None => None,
        Some(nome) => Some(super::traduzir_svar(nome, col, 1)?),
    };
    // CR 605.1a: habilidade com alvo não é de mana. A carona com alvo
    // recusa em vez de virar ativada comum, que é outra regra.
    if !col.fechar_habilidade().is_empty() {
        return Err(Recusa::new("API:Mana/SubAbility", "carona com alvo: deixa de ser habilidade de mana (CR 605.1a)")
            .na_linha(p.linha()));
    }
    Ok(Ability::Mana(ManaAbility {
        cost,
        production,
        restriction: Condition::Always,
        rider,
        uses_per_turn: None,
        text: format!("{}: {descricao}", cost::texto(custo_bruto)),
    }))
}

/// `SP$`/`DB$ Mana` → efeito de adicionar mana a você.
pub fn efeito<'s>(p: &mut Params<'s>, col: &mut Coletor<'s>) -> Result<Effect, Recusa> {
    let producao = producao(p, col)?;
    quem_recebe(p)?;
    let player = PlayerRef::You;
    match producao {
        Producao::Fixos(symbols) => Ok(Effect::AddMana { symbols, player }),
        Producao::CombinacaoQualquer(n) => Ok(Effect::AddManaAnyColor { count: Value::Const(i32::from(n)), player }),
        // Uma mana de UMA cor é uma mana de qualquer cor.
        Producao::UmaCorQualquer(1) => Ok(Effect::AddManaAnyColor { count: Value::Const(1), player }),
        Producao::UmaCorQualquer(n) => Err(p.recusa(
            "Produced",
            format!("{n} manas de UMA cor como efeito: AddManaAnyColor escolhe a cor de cada uma"),
        )),
        Producao::UmaEntre(_) => Err(p.recusa("Produced", "uma cor entre várias como efeito: sem forma no IR")),
        Producao::Dinamica(..) => Err(p.recusa("Amount", "quantidade calculada de mana como efeito: sem regra ainda")),
    }
}

/// `Defined$` de quem recebe a mana: só você (o padrão) tem forma.
fn quem_recebe(p: &mut Params) -> Result<(), Recusa> {
    match p.tomar("Defined") {
        None | Some("You") => Ok(()),
        Some(v) => Err(p.recusa("Defined", format!("mana para '{v}': só você tem forma"))),
    }
}

fn producao<'s>(p: &mut Params<'s>, col: &mut Coletor<'s>) -> Result<Producao, Recusa> {
    let produzido = p.exigir("Produced")?;
    let quantidade = match p.tomar("Amount") {
        None => Value::Const(1),
        Some(v) => count::quantidade(v, col)?,
    };
    let tokens: Vec<&str> = produzido.split_whitespace().collect();
    let n = match &quantidade {
        Value::Const(n) => Some(u8::try_from(*n).ok().filter(|n| *n > 0).ok_or_else(|| {
            p.recusa("Amount", format!("quantidade de mana '{n}' fora de 1..=255"))
        })?),
        _ => None,
    };
    match tokens.as_slice() {
        ["Any"] => n.map(Producao::UmaCorQualquer).ok_or_else(|| p.recusa("Amount", "mana de uma cor qualquer em quantidade calculada")),
        ["Combo", "Any"] => {
            n.map(Producao::CombinacaoQualquer).ok_or_else(|| p.recusa("Amount", "combinação de cores em quantidade calculada"))
        }
        ["Combo", resto @ ..] => {
            let simbolos = resto.iter().map(|t| simbolo(t)).collect::<Option<Vec<_>>>();
            match (simbolos, n) {
                (Some(s), Some(1)) if s.len() >= 2 => Ok(Producao::UmaEntre(s)),
                _ => Err(p.recusa("Produced", format!("combinação '{produzido}' sem forma no IR"))),
            }
        }
        _ => {
            let simbolos = tokens
                .iter()
                .map(|t| simbolo(t))
                .collect::<Option<Vec<_>>>()
                .filter(|s| !s.is_empty())
                .ok_or_else(|| p.recusa("Produced", format!("mana produzida '{produzido}' sem regra no tradutor ainda")))?;
            match (n, simbolos.as_slice()) {
                (Some(1), _) => Ok(Producao::Fixos(simbolos)),
                // "Add {C}{C}" é `Produced$ C | Amount$ 2`: o símbolo repetido.
                (Some(k), [s]) => Ok(Producao::Fixos(vec![*s; usize::from(k)])),
                (None, [s]) => Ok(Producao::Dinamica(*s, quantidade)),
                _ => Err(p.recusa("Amount", format!("quantidade sobre vários símbolos '{produzido}'"))),
            }
        }
    }
}

/// Símbolo que uma habilidade de mana produz: cor ou incolor. Genérico, X e
/// neve não são mana que se produza.
fn simbolo(t: &str) -> Option<ManaSymbol> {
    match t {
        "C" => Some(ManaSymbol::Colorless),
        "W" => Some(ManaSymbol::Colored(Color::White)),
        "U" => Some(ManaSymbol::Colored(Color::Blue)),
        "B" => Some(ManaSymbol::Colored(Color::Black)),
        "R" => Some(ManaSymbol::Colored(Color::Red)),
        "G" => Some(ManaSymbol::Colored(Color::Green)),
        _ => None,
    }
}
