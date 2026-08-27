//! Família **custo** de ativação.
//!
//! O texto separa as parcelas por vírgula ("{T}, Sacrifice this creature:") e
//! cada parcela é reconhecida sozinha. Parcela desconhecida derruba o custo
//! inteiro — custo pela metade é habilidade mais barata do que a impressa, e
//! isso o motor executaria sem reclamar.
//!
//! Custo novo = uma função aqui + uma linha em `COST_RULES`.

use mtg_core::card::{Ability, AdditionalCostAbility};
use mtg_core::ir::{Cost, Filter, Value};
use mtg_core::mana::ManaSymbol;
use mtg_core::types::CounterKind;

use crate::parse::{parse_mana_cost, parse_word_number, Parsed, Unsupported};

use super::amount::{parse_card_filter, split_count};
use super::registry;
use super::selector::parse_filter_phrase;

pub(super) fn parse_cost(text: &str) -> Parsed<Cost> {
    let mut parts = Vec::new();
    for raw in text.split(", ") {
        parts.push(parse_cost_part(raw.trim())?);
    }
    match parts.len() {
        0 => Err(Unsupported::new("custo vazio")),
        1 => parts.pop().ok_or_else(|| Unsupported::new("custo vazio")),
        _ => Ok(Cost::Composite(parts)),
    }
}

fn parse_cost_part(s: &str) -> Parsed<Cost> {
    for &rule in registry::COST_RULES {
        if let Some(found) = rule(s) {
            return found;
        }
    }
    Err(Unsupported::new(format!("custo '{s}'")))
}

/// "{T}"
pub(super) fn tap(s: &str) -> Option<Parsed<Cost>> {
    (s == "{t}").then_some(Ok(Cost::Tap))
}

/// "{Q}". Desvirar como custo pede um estado que o motor não guarda, e vem
/// antes de [`mana`] porque também começa com `{`.
pub(super) fn untap_symbol(s: &str) -> Option<Parsed<Cost>> {
    (s == "{q}").then(|| Err(Unsupported::new("custo de desvirar {Q}")))
}

/// "{1}{B}"
pub(super) fn mana(s: &str) -> Option<Parsed<Cost>> {
    s.starts_with('{').then(|| parse_mana_cost(s).map(|c| Cost::Mana(c.symbols)))
}

/// "Sacrifice this creature"
pub(super) fn sacrifice_self(s: &str) -> Option<Parsed<Cost>> {
    (s == "sacrifice ~").then_some(Ok(Cost::Sacrifice(1, Filter::IsSelf)))
}

/// "Sacrifice two creatures"
pub(super) fn sacrifice_filtered(s: &str) -> Option<Parsed<Cost>> {
    let what = s.strip_prefix("sacrifice ")?;
    let (count, phrase) = split_count(what);
    Some(parse_filter_phrase(phrase).map(|f| Cost::Sacrifice(count, f.filter)))
}

/// "Discard a card"
pub(super) fn discard_a_card(s: &str) -> Option<Parsed<Cost>> {
    (s == "discard a card").then_some(Ok(Cost::Discard(1, Filter::Any)))
}

/// "Discard two cards", "Discard a creature card"
pub(super) fn discard_filtered(s: &str) -> Option<Parsed<Cost>> {
    let what = s.strip_prefix("discard ")?;
    let (count, phrase) = split_count(what);
    Some(parse_card_filter(phrase).map(|f| Cost::Discard(count, f)))
}

/// "Exile a creature card from your graveyard"
pub(super) fn exile_from_graveyard(s: &str) -> Option<Parsed<Cost>> {
    let what = s.strip_prefix("exile ")?.strip_suffix(" from your graveyard")?;
    let (count, phrase) = split_count(what);
    Some(parse_card_filter(phrase).map(|f| Cost::ExileFromGraveyard(count, f)))
}

/// "Pay 3 life"
pub(super) fn pay_life(s: &str) -> Option<Parsed<Cost>> {
    let n = s.strip_prefix("pay ").and_then(|r| r.strip_suffix(" life"))?;
    Some(match parse_word_number(n) {
        Some(amount) => Ok(Cost::PayLife(Value::Const(amount))),
        None => Err(Unsupported::new(format!("custo de vida '{s}'"))),
    })
}

/// "Remove a +1/+1 counter from this creature"
pub(super) fn remove_plus_one_counter(s: &str) -> Option<Parsed<Cost>> {
    (s == "remove a +1/+1 counter from ~")
        .then_some(Ok(Cost::RemoveCounters(1, CounterKind::PlusOnePlusOne)))
}

// ---------------------------------------------------------------------------
// Custo adicional de lançamento (CR 601.2f)
// ---------------------------------------------------------------------------

const CAST_COST_HEADER: &str = "as an additional cost to cast this spell, ";

/// "As an additional cost to cast this spell, sacrifice a creature."
///
/// É cláusula do custo total, não efeito, e vale igual em mágica e em
/// permanente — por isso é reconhecida antes do desvio por tipo de carta. O
/// parágrafo vira `Ability::AdditionalCost` e **nada mais**: gerar também um
/// `Effect::Sacrifice` faria o preço ser cobrado duas vezes.
///
/// `None` quer dizer "não é esta frase"; `Err` quer dizer que é ela e a parcela
/// não cabe no IR. Custo pela metade é a pior saída das três: a mágica sairia
/// mais barata que a impressa e o motor não teria como reclamar.
pub(super) fn additional_cast_cost(lower: &str, original: &str) -> Parsed<Option<Ability>> {
    let Some(what) = lower.strip_prefix(CAST_COST_HEADER) else {
        return Ok(None);
    };
    let what = what.trim();
    let cost = parse_cost(what)?;
    if !payable_from_stack(&cost) {
        return Err(Unsupported::new(format!("custo adicional '{what}'")));
    }
    Ok(Some(Ability::AdditionalCost(AdditionalCostAbility {
        cost,
        text: original.to_string(),
    })))
}

/// Parcela que uma mágica consegue pagar de onde ela está.
///
/// Virar, desvirar e mexer em marcador agem sobre a FONTE, e a fonte de um
/// custo adicional está na pilha quando o custo é pago (CR 601.2a) — não no
/// campo de batalha. O motor aplicaria essas parcelas ao objeto errado, ou a
/// nenhum, sem erro nenhum aparecer.
fn payable_from_stack(cost: &Cost) -> bool {
    match cost {
        Cost::Tap | Cost::Untap => false,
        Cost::RemoveCounters(_, _) | Cost::AddCountersToSelf(_, _) => false,
        Cost::Composite(parts) => parts.iter().all(payable_from_stack),
        _ => true,
    }
}

// ---------------------------------------------------------------------------
// Custo de "a menos que ... pague" (CR 118.5)
// ---------------------------------------------------------------------------

/// Preço de "a menos que \<jogador\> pague \<custo\>", cobrado **na resolução**.
///
/// Consumidor: quem compilar `Effect::UnlessPays`. Não é `parse_cost` direto
/// porque custo de ativação e custo de "a menos que" são cobrados em momentos
/// diferentes do jogo, e duas parcelas que valem num não valem no outro:
///
/// 1. **X não existe aqui.** Numa habilidade disparada ninguém anunciou X, e o
///    interpretador chega com `x = 0`. "A menos que pague {X}" viraria "a menos
///    que pague nada": a carta entraria jogável e daria o efeito de graça toda
///    partida, sem erro nenhum aparecer. É a pior forma de inflar a contagem —
///    a carta funciona, só que errada.
/// 2. **Marcador de si e {Q} agem sobre a fonte de um jeito que o pagador pode
///    não ter.** `Cost::AddCountersToSelf` só confere `source.is_some()`, então
///    passaria mesmo com o pagador sem fonte nenhuma.
///
/// {T} e "remova um marcador de ~" ficam de FORA desta lista, e isso é
/// deliberado: `resolve::offer_cost` passa a fonte real para
/// `cast::can_pay_from`, que confere desvirada/marcadores/controlador antes de
/// oferecer. Foi essa mudança de 21/08/2026 que os tornou honestos; com o
/// antigo `cast::can_pay` (fonte `None`) eles sairiam de graça e teriam de ser
/// recusados aqui.
/// Chamador desde 21/08/2026: [`super::effect::unless_pays`]. O `allow(dead_code)`
/// que guardava esta função enquanto ela não tinha ninguém foi embora junto com
/// a primeira chamada, para o compilador voltar a vigiar.
pub(super) fn parse_unless_cost(text: &str) -> Parsed<Cost> {
    let cost = parse_cost(text)?;
    if !payable_on_resolution(&cost) {
        return Err(Unsupported::new(format!("custo de 'a menos que' '{text}'")));
    }
    Ok(cost)
}

/// Parcela cujo preço o motor consegue conferir **e** cobrar durante uma
/// resolução, sem X anunciado.
fn payable_on_resolution(cost: &Cost) -> bool {
    match cost {
        // {X} de mana: sem anúncio, X vale 0 e o custo some.
        Cost::Mana(symbols) => !symbols.contains(&ManaSymbol::X),
        // Vida por valor calculado cai na mesma armadilha do X.
        Cost::PayLife(v) => matches!(v, Value::Const(_)),
        Cost::Untap | Cost::AddCountersToSelf(_, _) => false,
        Cost::Composite(parts) => parts.iter().all(payable_on_resolution),
        _ => true,
    }
}

#[cfg(test)]
mod tests {
    // `unwrap`/`expect` em teste e idiomatico: o teste PRECISA explodir quando
    // a premissa falha. O atributo e interno ao modulo de teste, e nao do
    // arquivo, para o codigo de producao acima seguir coberto pelo lint.
    #![allow(clippy::unwrap_used, clippy::expect_used)]
    use super::*;

    /// A forma dominante da família: "sacrifique ~ a menos que você pague {2}".
    #[test]
    fn mana_fixo_passa() {
        assert_eq!(
            parse_unless_cost("{2}"),
            Ok(Cost::Mana(vec![ManaSymbol::Generic(2)]))
        );
    }

    #[test]
    fn descarte_passa() {
        assert_eq!(parse_unless_cost("discard a card"), Ok(Cost::Discard(1, Filter::Any)));
    }

    /// Trava a recusa: X sem anúncio é custo zero na resolução, e a carta
    /// entraria jogável dando o efeito de graça.
    #[test]
    fn mana_com_x_e_recusado() {
        assert!(parse_unless_cost("{x}").is_err());
        assert!(parse_unless_cost("{1}{x}").is_err());
    }

    /// A recusa tem de sobreviver ao custo composto: uma parcela ruim derruba o
    /// conjunto, senão o preço sai pela metade.
    #[test]
    fn composto_com_parcela_ruim_e_recusado() {
        assert!(parse_unless_cost("{1}, {q}").is_err());
        assert!(parse_unless_cost("{2}, {x}").is_err());
    }

    /// {T} e marcador NÃO são recusados: `resolve::offer_cost` passa a fonte
    /// real para `can_pay_from`, que confere estado antes de oferecer.
    #[test]
    fn tap_e_marcador_da_fonte_passam() {
        assert_eq!(parse_unless_cost("{t}"), Ok(Cost::Tap));
        assert_eq!(
            parse_unless_cost("remove a +1/+1 counter from ~"),
            Ok(Cost::RemoveCounters(1, CounterKind::PlusOnePlusOne))
        );
    }
}

