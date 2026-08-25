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

/// Trecho curto e estável do texto que não compilou. Serve para agrupar
/// motivos; texto inteiro faria um bucket por carta e não agregaria nada.
pub(super) fn trim_for_reason(text: &str) -> String {
    let mut out: String = text.split_whitespace().take(6).collect::<Vec<_>>().join(" ");
    if out.len() > 60 {
        out.truncate(60);
    }
    out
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
