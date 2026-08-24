//! Família **marcador**: o léxico de tipos de marcador e o efeito de tirar.
//!
//! O léxico é uma lista fechada, e isso é a regra de fidelidade deste arquivo,
//! não conservadorismo. Marcador de palavra-chave (CR 122.1d) concede a
//! habilidade só por estar no permanente, e o motor não lê marcador nenhum ao
//! montar características: uma criatura que "entra com um marcador de
//! indestrutível" entraria destrutível e morreria no primeiro `Destroy`.
//! Marcador de escudo e marcador de finalidade têm a mesma armadilha do lado do
//! dano. Por isso o que passa aqui é só o que o motor sabe executar
//! (`+1/+1`, `-1/-1` nas camadas; `stun` no desvirar) mais os marcadores de
//! contabilidade pura, que em Magic também não fazem nada sozinhos.

use mtg_core::ir::Effect;
use mtg_core::types::CounterKind;

use crate::parse::{Parsed, Unsupported};

use super::amount::parse_amount;
use super::selector::parse_object_phrase;
use super::targets::Targets;
use super::text::trim_for_reason;

/// Marcadores de contabilidade: existem para serem contados por uma habilidade
/// escrita na própria carta, e não mudam regra nenhuma por conta própria. Se a
/// habilidade que os conta não compilar, a carta continua fora de qualquer
/// forma — o marcador sozinho nunca mente.
const BOOKKEEPING: [&str; 44] = [
    "age",
    "arrowhead",
    "blood",
    "brick",
    "cage",
    "credit",
    "depletion",
    "divinity",
    "doom",
    "dream",
    "echo",
    "fade",
    "fuse",
    "gem",
    "gold",
    "growth",
    "healing",
    "hoofprint",
    "hour",
    "ice",
    "incubation",
    "isolation",
    "javelin",
    "ki",
    "mining",
    "muster",
    "net",
    "oil",
    "omen",
    "ore",
    "page",
    "polyp",
    "pressure",
    "quest",
    "scream",
    "shell",
    "sleight",
    "soul",
    "spore",
    "storage",
    "study",
    "task",
    "tide",
    "verse",
];

/// Nome do marcador tal como o oráculo escreve, já em minúsculas.
pub(super) fn counter_kind(word: &str) -> Option<CounterKind> {
    let kind = match word {
        "+1/+1" => CounterKind::PlusOnePlusOne,
        "-1/-1" => CounterKind::MinusOneMinusOne,
        "charge" => CounterKind::Charge,
        "loyalty" => CounterKind::Loyalty,
        "stun" => CounterKind::Stun,
        other if BOOKKEEPING.contains(&other) => CounterKind::Named(other.to_string()),
        _ => return None,
    };
    Some(kind)
}

/// "remove a +1/+1 counter from ~" / "remove two charge counters from ~"
///
/// Só o efeito. A mesma frase na posição de custo ("Remove a charge counter:
/// ...") já foi separada pelo despachante de habilidade ativada e chega em
/// [`super::cost`], não aqui.
pub(super) fn remove_counters(s: &str, t: &mut Targets) -> Parsed<Option<Effect>> {
    let Some(rest) = s.strip_prefix("remove ") else {
        return Ok(None);
    };
    let Some((count_part, where_part)) = split_counter_phrase(rest, " from ") else {
        return Ok(None);
    };
    let (count_word, kind_word) = count_part
        .rsplit_once(' ')
        .ok_or_else(|| Unsupported::new(format!("marcador '{}'", trim_for_reason(count_part))))?;
    let kind = counter_kind(kind_word)
        .ok_or_else(|| Unsupported::new(format!("marcador '{kind_word}'")))?;
    let count = parse_amount(count_word)?;
    let target = parse_object_phrase(where_part, t)?;
    Ok(Some(Effect::RemoveCounters { target, kind, count }))
}

/// Parte "N tipo" da parte que vem depois de "counter(s) `sep`".
pub(super) fn split_counter_phrase<'a>(rest: &'a str, sep: &str) -> Option<(&'a str, &'a str)> {
    let plural = format!(" counters{sep}");
    let singular = format!(" counter{sep}");
    rest.split_once(plural.as_str()).or_else(|| rest.split_once(singular.as_str()))
}
