//! Família **busca na biblioteca**: "search your library for ...".
//!
//! A frase tem sempre a mesma forma — um sintagma dizendo *o que* procurar,
//! seguido de cláusulas dizendo *o que fazer* com o que foi achado. O sintagma
//! vira `Filter`; as cláusulas viram o `SearchDest`.
//!
//! O destino é a carta. Evolving Wilds põe a terra no campo **virada**, Cultivate
//! põe uma na mão e Sylvan Scrying põe no topo: compilar uma como a outra troca
//! a carta por outra parecida, que é o erro que este compilador não pode cometer.
//! Por isso cláusula desconhecida devolve `Ok(None)` (carta fica de fora) em vez
//! de virar um destino "mais ou menos".

use mtg_core::ir::{Effect, Filter, PlayerRef, SearchDest, Value};

use crate::parse::{Parsed, Unsupported};

use super::amount::split_count;
use super::selector::parse_filter_phrase;
use super::targets::Targets;
use super::text::trim_for_reason;

/// "search your library for a basic land card, put it onto the battlefield
/// tapped, then shuffle"
pub(super) fn search_library(
    player: PlayerRef,
    rest: &str,
    _t: &mut Targets,
) -> Parsed<Option<Effect>> {
    let Some(body) = rest.strip_prefix("search your library for ") else {
        return Ok(None);
    };
    // O sintagma é tudo o que vem antes da primeira cláusula reconhecida;
    // depois dela, um segmento desconhecido significa que a frase diz mais do
    // que este efeito faz, e a carta fica de fora.
    let mut what = String::new();
    let mut dest: Option<SearchDest> = None;
    let mut shuffles = false;
    let mut em_clausulas = false;
    for (sep, seg) in segmentos(body) {
        match clausula(seg) {
            Some(Clausula::SemEfeito) => em_clausulas = true,
            Some(Clausula::Embaralha) => {
                em_clausulas = true;
                shuffles = true;
            }
            Some(Clausula::Destino(d)) => {
                em_clausulas = true;
                // Dois destinos diferentes na mesma busca ("put one onto the
                // battlefield tapped and the other into your hand") repartem as
                // cartas achadas, e um `SearchDest` só sabe um destino para todas.
                if dest.is_some_and(|antigo| antigo != d) {
                    return Ok(None);
                }
                dest = Some(d);
            }
            None if em_clausulas => return Ok(None),
            None => {
                what.push_str(sep);
                what.push_str(seg);
            }
        }
    }
    let Some(dest) = dest else {
        return Ok(None);
    };
    let (count, filter) = search_subject(&what)?;
    let search = Effect::SearchLibrary { count, filter, player: player.clone(), dest };
    // O motor já embaralha ao fim da busca (CR 701.19c), mas o IR espelha o
    // texto impresso, não a conveniência do interpretador. A exceção é o topo:
    // lá o embaralhamento acontece **antes** de a carta ser posta por cima, e
    // repetí-lo depois enterraria de volta a carta que o texto manda deixar no
    // topo — o motor já faz a ordem certa dentro de `SearchDest::TopOfLibrary`.
    let redundante = dest == SearchDest::TopOfLibrary;
    Ok(Some(if shuffles && !redundante {
        Effect::Sequence(vec![search, Effect::ShuffleLibrary { player }])
    } else {
        search
    }))
}

/// O que um segmento depois do sintagma diz.
enum Clausula {
    /// Não muda estado de jogo (revelar, com a informação escondida do motor).
    SemEfeito,
    Embaralha,
    Destino(SearchDest),
}

/// Quebra o corpo em segmentos, guardando o separador que veio antes de cada um.
///
/// Vírgula e "and" separam cláusula, mas também aparecem **dentro** do sintagma
/// ("a basic island, mountain, or plains card", "basic land cards and/or gate
/// cards"), então o separador volta junto: o sintagma é remontado igual ao
/// impresso e o léxico de seletor recebe a frase que ele conhece.
fn segmentos(body: &str) -> Vec<(&'static str, &str)> {
    let mut out = Vec::new();
    for (i, apos_virgula) in body.split(", ").enumerate() {
        for (j, seg) in apos_virgula.split(" and ").enumerate() {
            let sep = if j > 0 {
                " and "
            } else if i > 0 {
                ", "
            } else {
                ""
            };
            out.push((sep, seg));
        }
    }
    out
}

/// Cláusula que vem depois do sintagma da busca; `None` é "isto ainda é sintagma".
///
/// A comparação é por igualdade da frase inteira, de propósito: "put one onto
/// the battlefield tapped and the other into your hand" tem "onto the
/// battlefield tapped" dentro, e casar por contém daria a essa carta o destino
/// errado para metade das cartas achadas.
fn clausula(part: &str) -> Option<Clausula> {
    // "reveal it, and put it into your hand" — a última cláusula da lista vem
    // com o "and" colado. "and/or" não tem o espaço e passa batido, que é o
    // certo: ali o "and" é do sintagma, não da lista de cláusulas.
    let part = part.strip_prefix("and ").unwrap_or(part);
    match part {
        "reveal it" | "reveal them" | "reveal that card" | "reveal those cards" => {
            return Some(Clausula::SemEfeito);
        }
        "then shuffle" | "shuffle" => return Some(Clausula::Embaralha),
        _ => {}
    }
    // "put it into your hand" — o pronome é a carta achada, e o oráculo alterna
    // entre quatro formas para a mesma coisa.
    const PRONOMES: [&str; 4] = ["it", "them", "that card", "those cards"];
    let resto = part.strip_prefix("put ")?;
    let resto = PRONOMES
        .iter()
        .find_map(|p| resto.strip_prefix(p).and_then(|r| r.strip_prefix(' ')))?;
    let dest = match resto {
        "into your hand" => SearchDest::Hand,
        "into your graveyard" => SearchDest::Graveyard,
        "onto the battlefield" => SearchDest::Battlefield { tapped: false },
        "onto the battlefield tapped" => SearchDest::Battlefield { tapped: true },
        "on top" | "on top in any order" | "on top of your library" => SearchDest::TopOfLibrary,
        _ => return None,
    };
    Some(Clausula::Destino(dest))
}

/// "a basic land card" -> (1, terreno básico); "up to two creature cards" -> (2, criatura).
fn search_subject(phrase: &str) -> Parsed<(Value, Filter)> {
    let trimmed = phrase.trim();
    let (count, rest) = split_count(trimmed.strip_prefix("up to ").unwrap_or(trimmed));
    // Artigo não filtra nada: "a card" é uma carta qualquer.
    let rest = rest.trim_start_matches("an ").trim_start_matches("a ").trim();
    let (head, qualifier) = match rest.split_once(" with ") {
        Some((h, q)) => (h.trim(), Some(q.trim())),
        None => (rest, None),
    };
    // Na biblioteca o oráculo diz "card" onde o léxico de sintagma só conhece
    // nome de tipo; "permanent" é o substantivo que já significa `Filter::Any`.
    let noun = match head {
        "card" | "cards" => "permanent",
        other => other
            .strip_suffix(" cards")
            .or_else(|| other.strip_suffix(" card"))
            .ok_or_else(|| Unsupported::new(format!("busca por '{}'", trim_for_reason(rest))))?,
    };
    let noun = distribuir_basico(noun);
    let text = match qualifier {
        Some(q) => format!("{noun} with {q}"),
        None => noun.clone(),
    };
    let parsed = parse_filter_phrase(&text)?;
    if parsed.owner.is_some() {
        return Err(Unsupported::new(format!("busca por '{}'", trim_for_reason(rest))));
    }
    Ok((Value::Const(i32::from(count)), parsed.filter))
}

/// "basic island, mountain, or plains" -> "basic island, basic mountain, basic plains".
///
/// O oráculo escreve o supertipo uma vez só, mas ele qualifica **cada**
/// alternativa. Sem distribuir, o "ou" da lista prenderia `basic` só na primeira
/// parcela e a busca aceitaria uma Montanha não-básica — carta melhor que a
/// impressa, que é o erro que este compilador não pode cometer.
fn distribuir_basico(noun: &str) -> String {
    let Some(lista) = noun.strip_prefix("basic ") else {
        return noun.to_string();
    };
    if !lista.contains(", ") && !lista.contains(" or ") {
        return noun.to_string();
    }
    let mut out = String::with_capacity(noun.len() * 2);
    for (i, parcela) in lista.split(", ").enumerate() {
        if i > 0 {
            out.push_str(", ");
        }
        for (j, alternativa) in parcela.split(" or ").enumerate() {
            if j > 0 {
                out.push_str(" or ");
            }
            out.push_str("basic ");
            out.push_str(alternativa.strip_prefix("or ").unwrap_or(alternativa));
        }
    }
    out
}
