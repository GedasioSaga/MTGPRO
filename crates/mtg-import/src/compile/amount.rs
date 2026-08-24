//! Família **quantidade**: tudo que o texto diz em número.
//!
//! São funções puras de `&str` para número ou `Value`, sem tabela de
//! reconhecedores: a lista de formas é pequena e fechada. Capacidade nova aqui
//! é uma linha nova dentro da função certa — nunca uma cópia dela em outro
//! módulo, senão "two" passa a valer 2 num efeito e 1 em outro.

use mtg_core::card::{Ability, StaticAbility, StaticMod};
use mtg_core::ir::{Condition, Filter, PlayerRef, Selector, Value, ZoneScope};

use crate::parse::{parse_word_number, Parsed, Unsupported};

use super::selector::{parse_filter_phrase, parse_selector_phrase};

/// "3" / "two" / "x" / "the number of creatures you control" na posição de
/// quantidade de um efeito.
pub(super) fn parse_amount(text: &str) -> Parsed<Value> {
    let t = text.trim();
    if t == "x" {
        return Ok(Value::X);
    }
    if let Some(n) = parse_word_number(t) {
        return Ok(Value::Const(n));
    }
    parse_dynamic_amount(t).ok_or_else(|| Unsupported::new(format!("quantidade '{t}'")))?
}

/// Quantidade que só se sabe na resolução. `None` quer dizer "não é desta
/// forma"; `Some(Err)` quer dizer "é uma contagem, mas de um conjunto que o
/// seletor não descreve" — e aí a carta reprova em vez de contar outra coisa.
fn parse_dynamic_amount(t: &str) -> Option<Parsed<Value>> {
    // "1 plus the number of lands you control" e "the number of Forests you
    // control plus the number of Treefolk you control": soma de duas parcelas
    // que já são quantidade cada uma. Vem antes de tudo porque "plus" separa a
    // frase inteira, e qualquer outro reconhecedor leria só a primeira metade.
    if let Some((head, tail)) = t.split_once(" plus ") {
        return Some(sum_of(head, tail));
    }
    if let Some(rest) = t.strip_prefix("twice ") {
        let inner = parse_amount(rest);
        return Some(inner.map(|v| Value::Mul(Box::new(Value::Const(2)), Box::new(v))));
    }
    if t == "your life total" {
        return Some(Ok(Value::LifeOf(PlayerRef::You)));
    }
    // "equal to" é conectivo, não quantidade: quem escreve "damage equal to the
    // number of X" quer o mesmo valor de quem escreve "the number of X".
    let counted = t
        .strip_prefix("the number of ")
        .or_else(|| t.strip_prefix("equal to the number of "))?;
    Some(count_of(counted))
}

fn sum_of(head: &str, tail: &str) -> Parsed<Value> {
    let a = parse_amount(head)?;
    let b = parse_amount(tail)?;
    Ok(Value::Add(Box::new(a), Box::new(b)))
}

/// "cards in your hand", "creatures you control", "creature cards in your
/// graveyard", "creatures on the battlefield".
fn count_of(phrase: &str) -> Parsed<Value> {
    if phrase == "cards in your hand" {
        return Ok(Value::CardsInHandOf(PlayerRef::You));
    }
    // Zona escrita no fim do sintagma. Sem separá-la aqui, "graveyard" chegaria
    // ao analisador de substantivo e viraria filtro de subtipo — um conjunto
    // que nunca casa, e uma carta jogável que conta sempre zero.
    for (suffix, owner) in
        [(" in your graveyard", Some(PlayerRef::You)), (" in all graveyards", None)]
    {
        if let Some(head) = phrase.strip_suffix(suffix) {
            return Ok(Value::Count(Selector {
                zone: ZoneScope::Graveyard,
                filter: parse_card_filter(head)?,
                owner_scope: owner,
                max: None,
            }));
        }
    }
    // "on the battlefield" é a zona padrão do seletor e não restringe dono:
    // dizê-lo ou calar equivale, e o sintagma que sobra é o mesmo.
    let phrase = phrase.strip_suffix(" on the battlefield").unwrap_or(phrase);
    parse_selector_phrase(phrase).map(Value::Count)
}

/// "creature cards" -> criatura; "cards" -> qualquer.
///
/// O substantivo "card" não filtra nada sozinho e não é subtipo. Deixá-lo
/// chegar ao analisador de sintagma daria `HasSubtype("Card")`, filtro que
/// nunca casa — por isso ele é exigido e descartado aqui.
pub(super) fn parse_card_filter(phrase: &str) -> Parsed<Filter> {
    let p = phrase.trim();
    if matches!(p, "card" | "cards") {
        return Ok(Filter::Any);
    }
    let head = p
        .strip_suffix(" cards")
        .or_else(|| p.strip_suffix(" card"))
        .ok_or_else(|| Unsupported::new(format!("sintagma de carta '{p}'")))?;
    parse_filter_phrase(head).map(|f| f.filter)
}

/// "a card" / "two cards" / "x cards" / "a card for each creature you control"
pub(super) fn parse_card_count(text: &str) -> Parsed<Value> {
    let t = text.trim().trim_end_matches(" at random").trim();
    // "for each" multiplica a compra pelo tamanho de um conjunto; com o número
    // da frente sendo 1, a compra É o tamanho do conjunto, que é a única forma
    // que o IR expressa sem multiplicação implícita.
    if let Some((head, set)) = t.split_once(" for each ") {
        if parse_card_count(head)? != Value::Const(1) {
            return Err(Unsupported::new(format!("quantidade '{t}'")));
        }
        return count_of(set);
    }
    if let Some((head, counted)) = t.split_once(" equal to ") {
        if !matches!(head, "cards" | "card") {
            return Err(Unsupported::new(format!("quantidade '{t}'")));
        }
        return parse_amount(counted);
    }
    let head = t.strip_suffix(" cards").or_else(|| t.strip_suffix(" card")).unwrap_or(t);
    parse_amount(head)
}

/// "two creatures" -> (2, "creatures"); "a creature" -> (1, "creature").
pub(super) fn split_count(phrase: &str) -> (u8, &str) {
    match phrase.split_once(' ') {
        Some((head, rest)) => match parse_word_number(head).and_then(|n| u8::try_from(n).ok()) {
            Some(n) => (n, rest),
            None => (1, phrase),
        },
        None => (1, phrase),
    }
}

/// "+1/+1 until end of turn" -> (1, 1); "-2/-0" -> (-2, 0).
fn parse_pt_bonus(text: &str) -> Option<(i32, i32)> {
    let token = text.split_whitespace().next()?;
    let (p, t) = token.split_once('/')?;
    Some((signed(p)?, signed(t)?))
}

/// Igual a `parse_pt_bonus`, mas exige que o bônus seja a frase inteira.
///
/// "Nonartifact creatures get +2/+2 **as long as they all share a color**" tem
/// uma condição que o parser não lê; aceitar o +2/+2 sozinho seria imprimir uma
/// carta mais forte que a de verdade.
pub(super) fn parse_whole_pt_bonus(text: &str) -> Option<(i32, i32)> {
    let t = text.trim();
    if t.split_whitespace().count() != 1 {
        return None;
    }
    parse_pt_bonus(t)
}

// ---------------------------------------------------------------------------
// P/T característico (CR 208.2) — a linha de `*`
// ---------------------------------------------------------------------------

/// Números de P/T impressos na carta. `None` no lado que a carta imprime como
/// `*`: ali não existe número até o texto dizer de onde ele vem.
#[derive(Clone, Copy, Default)]
pub(super) struct PrintedPt {
    power: Option<i32>,
    toughness: Option<i32>,
}

impl PrintedPt {
    pub(super) fn read(power: Option<&str>, toughness: Option<&str>) -> PrintedPt {
        PrintedPt { power: fixed_number(power), toughness: fixed_number(toughness) }
    }
}

fn fixed_number(text: Option<&str>) -> Option<i32> {
    text.and_then(|t| t.trim().parse::<i32>().ok())
}

/// `*`, `1+*`, `*+1` — poder ou resistência que a carta não imprime como
/// número. `*²`, `∞` e `?` ficam de fora: não são soma de dígitos, e nenhuma
/// habilidade característica do catálogo os define.
pub(super) fn is_variable_pt(text: &str) -> bool {
    let t = text.trim();
    t.contains('*') && t.chars().all(|c| c == '*' || c == '+' || c.is_ascii_digit())
}

pub(super) fn defines_characteristic_pt(ability: &Ability) -> bool {
    matches!(ability, Ability::Static(s) if matches!(s.modification, StaticMod::CharacteristicPT(_, _)))
}

/// "~'s power and toughness are each equal to the number of creatures you
/// control" — a habilidade que dá valor ao `*` da linha de P/T (CR 208.2).
///
/// Ela não é efeito nem gatilho: é característica, e por isso é reconhecida
/// antes do desvio entre mágica e permanente. `None` quer dizer "não é esta
/// frase"; `Err` quer dizer que é ela e a contagem não cabe no IR — e aí a
/// carta fica de fora, porque um `*` sem definição entraria como 0/0 e morreria
/// na primeira checagem de estado.
pub(super) fn characteristic_pt(
    lower: &str,
    original: &str,
    printed: PrintedPt,
) -> Parsed<Option<Ability>> {
    let Some(rest) = lower.strip_prefix("~'s ").or_else(|| lower.strip_prefix("~\u{2019}s "))
    else {
        return Ok(None);
    };
    let sides = if let Some(a) = rest.strip_prefix("power and toughness are each equal to ") {
        both_sides(a)
    } else if let Some(a) = rest.strip_prefix("power is equal to ") {
        power_side(a, printed)
    } else if let Some(a) = rest.strip_prefix("toughness is equal to ") {
        toughness_side(a, printed)
    } else {
        return Ok(None);
    };
    let (power, toughness) = sides?;
    Ok(Some(Ability::Static(StaticAbility {
        condition: Condition::Always,
        // A camada 7a lê esta habilidade do próprio objeto e ignora `affects`
        // (CR 604.3): a característica é intrínseca, não um efeito que alcança
        // outros permanentes. O seletor está aqui só porque o tipo exige um.
        affects: Selector::battlefield(Filter::IsSelf),
        modification: StaticMod::CharacteristicPT(power, toughness),
        text: original.to_string(),
    })))
}

fn both_sides(amount: &str) -> Parsed<(Value, Value)> {
    let v = parse_amount(amount)?;
    Ok((v.clone(), v))
}

fn power_side(amount: &str, printed: PrintedPt) -> Parsed<(Value, Value)> {
    // "…and its toughness is equal to that number plus 1": a resistência é a
    // MESMA contagem somada de um, não uma contagem própria. Lida como duas
    // contagens independentes, um Tarmogoyf com o cemitério mudando entre as
    // duas leituras teria resistência incoerente com o poder.
    if let Some((head, plus)) = amount.split_once(" and its toughness is equal to that number plus ")
    {
        let v = parse_amount(head)?;
        let n = parse_word_number(plus)
            .ok_or_else(|| Unsupported::new(format!("quantidade '{plus}'")))?;
        return Ok((v.clone(), Value::Add(Box::new(v), Box::new(Value::Const(n)))));
    }
    let v = parse_amount(amount)?;
    let toughness = printed
        .toughness
        .ok_or_else(|| Unsupported::new("resistência sem número impresso nem definição"))?;
    Ok((v, Value::Const(toughness)))
}

fn toughness_side(amount: &str, printed: PrintedPt) -> Parsed<(Value, Value)> {
    let v = parse_amount(amount)?;
    let power = printed
        .power
        .ok_or_else(|| Unsupported::new("poder sem número impresso nem definição"))?;
    Ok((Value::Const(power), v))
}

pub(super) fn signed(text: &str) -> Option<i32> {
    let t = text.trim();
    let (sign, digits) = match t.strip_prefix('+') {
        Some(d) => (1, d),
        None => match t.strip_prefix('-') {
            Some(d) => (-1, d),
            None => (1, t),
        },
    };
    digits.parse::<i32>().ok().map(|n| n * sign)
}
