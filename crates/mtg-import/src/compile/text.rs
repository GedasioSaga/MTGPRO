//! Normalização do texto de oráculo e o léxico compartilhado por todas as
//! famílias.
//!
//! Tudo aqui roda **antes** de qualquer reconhecedor: quando um reconhecedor vê
//! a frase, o texto-lembrete já sumiu, o nome próprio já virou `~` e a palavra
//! de habilidade decorativa já foi cortada. Reconhecedor que precise olhar para
//! o texto cru está no lugar errado.

use mtg_core::ir::Duration;
use mtg_core::mana::Color;

/// Remove texto-lembrete entre parênteses. Conta aninhamento porque existe
/// lembrete dentro de lembrete.
fn strip_reminders(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut depth = 0usize;
    for c in text.chars() {
        match c {
            '(' => depth += 1,
            ')' => depth = depth.saturating_sub(1),
            _ if depth == 0 => out.push(c),
            _ => {}
        }
    }
    out
}

/// Perífrases que o oráculo moderno usa no lugar do nome próprio. Desde 2023 a
/// carta fala de si como "this creature"; sem esta troca, um terço do catálogo
/// vira texto irreconhecível.
const SELF_PHRASES: [&str; 10] = [
    "this creature",
    "this permanent",
    "this land",
    "this artifact",
    "this enchantment",
    "this planeswalker",
    "this Equipment",
    "this Vehicle",
    "this Aura",
    "this Saga",
];

/// Palavras de habilidade: prefixo puramente decorativo (CR 207.2c). Só a lista
/// fechada é removida — um travessão qualquer no começo pode ser modal, e comer
/// isso silenciosamente daria carta errada.
const ABILITY_WORDS: [&str; 24] = [
    "landfall",
    "metalcraft",
    "threshold",
    "delirium",
    "constellation",
    "revolt",
    "raid",
    "ferocious",
    "formidable",
    "morbid",
    "battalion",
    "heroic",
    "spell mastery",
    "enrage",
    "addendum",
    "adamant",
    "undergrowth",
    "magecraft",
    "alliance",
    "corrupted",
    "descend",
    "domain",
    "valiant",
    "pack tactics",
];

/// Troca o nome próprio por `~`. O oráculo usa o nome completo e também o nome
/// curto (antes da vírgula) para lendárias: "Serra, the Benevolent" fala de si
/// como "Serra".
fn substitute_name(text: &str, name: &str) -> String {
    let mut out = text.to_string();
    if !name.is_empty() {
        out = out.replace(name, "~");
        if let Some((short, _)) = name.split_once(", ") {
            if !short.is_empty() {
                out = out.replace(short, "~");
            }
        }
    }
    for phrase in SELF_PHRASES {
        out = out.replace(phrase, "~");
        out = out.replace(&capitalize(phrase), "~");
    }
    out
}

pub(super) fn capitalize(text: &str) -> String {
    let mut chars = text.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
        None => String::new(),
    }
}

/// Remove a palavra de habilidade do começo do parágrafo, se houver.
fn strip_ability_word(par: &str) -> &str {
    let Some((head, tail)) = par.split_once(" \u{2014} ") else {
        return par;
    };
    if ABILITY_WORDS.contains(&head.to_lowercase().as_str()) {
        return tail.trim();
    }
    par
}

pub(super) fn paragraphs(text: &str, name: &str) -> Vec<String> {
    substitute_name(&strip_reminders(text), name)
        .split('\n')
        .map(|p| strip_ability_word(p.trim()).trim_end_matches('.').trim().to_string())
        .filter(|p| !p.is_empty())
        .collect()
}

/// Quantas palavras do texto que falhou sobrevivem em `unsupported_reason`.
///
/// Eram 6 até 29/08/2026. Medido nesse dia: 66,7% do balde de cartas não
/// jogáveis (15.356 de 23.026, `medida_antes.db`) batia **exatamente** nesse
/// teto — ou seja, o motivo gravado no banco era um corte, não a frase
/// inteira, e motivos genuinamente diferentes colapsavam na mesma sexta
/// palavra ("objeto 'the top card of your library'" e "objeto 'the top card
/// of their library'" viravam os dois "objeto 'the top card of'"). Quem
/// consulta `unsupported_reason` direto no banco (é o fluxo do "BANCO PARA
/// AMOSTRAR" de toda rodada) via essa régua cega.
///
/// 16 foi escolhido medindo a distribuição real: entre os bloqueios que HOJE
/// guardam o trecho inteiro (`unsupported_pattern`, não truncado), a mediana
/// tem 11 palavras e o 80º percentil tem 18 — 16 cobre a maioria das frases
/// completas sem se aproximar do extremo (89 palavras no maior caso), que
/// tornaria cada carta seu próprio motivo único e destruiria o agrupamento em
/// `ImportStats::unplayable_reasons` (`crates/mtg-import/src/lib.rs`).
const REASON_WORD_CAP: usize = 16;

/// Teto de caracteres, na mesma proporção do teto de palavras (6 palavras /
/// 60 chars ⇒ ~16 palavras / ~120 chars). Continua existindo para o caso raro
/// de poucas palavras muito longas (nomes de carta compostos, por exemplo).
const REASON_CHAR_CAP: usize = 120;

/// Trecho curto e estável do texto que não compilou. Serve para agrupar
/// motivos; texto inteiro faria um bucket por carta e não agregaria nada.
///
/// Corta em caractere, não em byte: truncar um `String` no meio de um
/// caractere multi-byte (aspa curva, travessão) faz `String::truncate`
/// entrar em pânico, e texto de oráculo tem os dois.
pub(super) fn trim_for_reason(text: &str) -> String {
    let short: String = text.split_whitespace().take(REASON_WORD_CAP).collect::<Vec<_>>().join(" ");
    if short.chars().count() > REASON_CHAR_CAP {
        short.chars().take(REASON_CHAR_CAP).collect()
    } else {
        short
    }
}

pub(super) fn split_sentences(text: &str) -> Vec<String> {
    text.split(". ")
        .map(|s| s.trim().trim_end_matches('.').trim().to_string())
        .filter(|s| !s.is_empty())
        .collect()
}

pub(super) fn split_duration(text: &str) -> Option<(&str, Duration)> {
    if let Some(head) = text.strip_suffix(" until end of turn") {
        return Some((head, Duration::EndOfTurn));
    }
    None
}

/// "until end of turn, target creature gets +3/+3" -> "target creature gets
/// +3/+3 until end of turn".
///
/// O oráculo abre a frase pela cláusula de duração quando ela vale para a
/// frase inteira (CR 118.9 não tem preferência de ordem), mas todo
/// reconhecedor de bônus daqui pra frente só sabe achar a duração no FIM da
/// frase, via [`split_duration`]. Sem esta troca a frase inteira caía no
/// motivo genérico "frase não reconhecida" — o sujeito de `" gets "` virava
/// "until end of turn, target creature", que não é sintagma de objeto
/// nenhum.
///
/// Só a forma com vírgula depois de "until end of turn" é reescrita: sem a
/// vírgula a frase não tem essa forma (é outra coisa, ou já erro de
/// reconhecimento mais adiante) e reescrever daria falso positivo.
pub(super) fn move_leading_until_end_of_turn(s: &str) -> Option<String> {
    let rest = s.strip_prefix("until end of turn, ")?;
    Some(format!("{rest} until end of turn"))
}

pub(super) fn color_by_name(name: &str) -> Option<Color> {
    match name.trim() {
        "white" => Some(Color::White),
        "blue" => Some(Color::Blue),
        "black" => Some(Color::Black),
        "red" => Some(Color::Red),
        "green" => Some(Color::Green),
        _ => None,
    }
}

/// Parágrafos cujo efeito inteiro já vive em **outro campo** do `CardDef`, e
/// que por isso não devem produzir habilidade nenhuma.
///
/// Devoid diz "esta carta não tem cor". A cor já chega do Scryfall em `colors`
/// e vira `color_override` sempre que diverge do custo de mana — que é
/// exatamente o caso do Devoid, e o único caso, como o comentário em
/// `compile::mod` já dizia antes desta função existir.
///
/// `color_override` é melhor que uma habilidade estática de cor: vale em toda
/// zona, e não só no campo de batalha. Devoid funciona com a mágica na pilha
/// (CR 702.114a), e uma estática de campo perderia isso.
///
/// Recusar o parágrafo deixava 130 cartas não jogáveis por um texto sem efeito
/// residual — o compilador travava na palavra, não na regra.
pub(super) fn sem_efeito_residual(lower: &str) -> bool {
    matches!(lower.trim(), "devoid")
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]
    use super::*;

    #[test]
    fn trim_for_reason_keeps_short_phrases_whole() {
        assert_eq!(trim_for_reason("it"), "it");
        assert_eq!(trim_for_reason("that player"), "that player");
    }

    #[test]
    fn trim_for_reason_cuts_at_sixteen_words() {
        let long = "one two three four five six seven eight nine ten eleven \
                     twelve thirteen fourteen fifteen sixteen seventeen eighteen";
        assert_eq!(
            trim_for_reason(long),
            "one two three four five six seven eight nine ten eleven twelve \
             thirteen fourteen fifteen sixteen"
        );
    }

    #[test]
    fn trim_for_reason_does_not_collapse_what_a_six_word_cap_would_have() {
        // O caso concreto que motivou a mudança: duas frases que só divergem
        // depois da sexta palavra não podem virar o mesmo motivo.
        let a = trim_for_reason("the top card of your library is exiled");
        let b = trim_for_reason("the top card of their library is exiled");
        assert_ne!(a, b, "motivos diferentes não podem colapsar no mesmo texto");
    }

    #[test]
    fn trim_for_reason_char_cap_does_not_panic_on_multibyte_boundary() {
        // Aspa curva (U+2019, 3 bytes em UTF-8) posicionada para cair bem em
        // cima do limite de caractere se o corte fosse feito em byte.
        let word = "a’b’c’d’e’f’g’h’i’j’k’l’m’n’o’p’q’r’s’t’u’v’w’x’y’z’aa’bb’cc";
        let text = format!("{word} extra tail words that push past the cap");
        // Não deve entrar em pânico, e o resultado tem de ser UTF-8 válido —
        // o próprio tipo `String` já garante isso, então só a ausência de
        // pânico é o que se está provando aqui.
        let out = trim_for_reason(&text);
        assert!(out.chars().count() <= REASON_CHAR_CAP);
    }

    #[test]
    fn trim_for_reason_respects_char_cap_on_few_long_words() {
        // Poucas palavras, mas cada uma enorme: o teto de palavras não
        // protege sozinho, precisa do teto de caracteres.
        let text = format!("{} {}", "a".repeat(200), "b".repeat(200));
        let out = trim_for_reason(&text);
        assert_eq!(out.chars().count(), REASON_CHAR_CAP);
    }
}
