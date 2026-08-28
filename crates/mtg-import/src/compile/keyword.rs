//! Família **palavra-chave**.
//!
//! Uma palavra-chave é sempre tudo-ou-nada: [`parse_keyword_line`] devolve
//! `None` se **qualquer** item da linha não for reconhecido. Meia linha
//! reconhecida daria uma criatura com voar e sem vigilância, que é outra carta.
//!
//! Palavra-chave nova = uma função aqui + uma linha em `KEYWORD_RULES`. Se ela
//! for exata e sem parâmetro, o lugar é o `match` de [`simple`].

use mtg_core::ir::{Cost, Filter, Keyword};
use mtg_core::types::{CardType, Supertype};

use crate::parse::{parse_mana_cost, parse_word_number};

use super::registry;
use super::selector::parse_filter_phrase;
use super::text::{capitalize, color_by_name};

/// Uma linha só de palavras-chave, separadas por vírgula ou por "and". `None`
/// quando qualquer item não é palavra-chave — meio reconhecido não serve.
pub(super) fn parse_keyword_line(lower: &str) -> Option<Vec<Keyword>> {
    if lower.is_empty() || lower.contains('\n') {
        return None;
    }
    // As restrições de combate por extenso ("~ attacks each combat if able")
    // ocupam o parágrafo inteiro e não são lista de itens — tentadas antes de
    // qualquer quebra pelo mesmo motivo da linha de baixo: quebrar primeiro
    // faria a frase virar pedaços que não são palavra-chave nenhuma.
    if let Some(restriction) = combat_restriction(lower.trim()) {
        return Some(vec![restriction]);
    }
    // A linha inteira é tentada ANTES de qualquer quebra, porque palavra-chave
    // parametrizada carrega o conectivo dentro de si: "protection from white
    // and from blue" é uma só, e quebrar primeiro transformaria uma
    // reconhecível em duas que não são.
    if let Some(single) = parse_keyword(lower.trim()) {
        return Some(vec![single]);
    }
    let mut out = Vec::new();
    for part in split_items(lower) {
        out.push(parse_keyword(part.trim())?);
    }
    Some(out)
}

/// Quebra a linha nos separadores que o oráculo usa de verdade.
///
/// "Equipped creature has haste and shroud" travava 241 cartas por causa do
/// "and": a divisão só olhava a vírgula, então a linha inteira caía como uma
/// palavra-chave desconhecida. O ";" entrou depois: "Vigilance; horsemanship"
/// é a pontuação que o oráculo usa quando as duas palavras-chave vêm de
/// fontes diferentes da moldura (uma impressa, uma de habilidade nomeada) —
/// sem o separador a linha inteira caía como uma palavra-chave desconhecida
/// só por causa do "; ".
fn split_items(lower: &str) -> impl Iterator<Item = &str> {
    lower
        .split(", and ")
        .flat_map(|p| p.split(", "))
        .flat_map(|p| p.split("; "))
        .flat_map(|p| p.split(" and "))
}

/// Restrições de combate escritas por extenso, uma frase por palavra-chave.
///
/// Diferem das palavras-chave de [`simple`] porque o oráculo não as imprime
/// como rótulo isolado ("Flying") — são sempre a frase inteira que a regra
/// descreve, e por isso cada uma ocupa o parágrafo sozinha.
fn combat_restriction(s: &str) -> Option<Keyword> {
    if let Some(tail) = s.strip_prefix("~ can't attack unless defending player controls ") {
        return defender_control_filter(tail).map(|f| Keyword::CantAttackUnlessDefenderControls(Box::new(f)));
    }
    match s {
        "~ can block only creatures with flying" => Some(Keyword::CanBlockOnlyFlying),
        "~ can't be blocked by more than one creature" => Some(Keyword::CantBeBlockedByMoreThanOne),
        "~ attacks each combat if able" => Some(Keyword::AttacksEachCombatIfAble),
        _ => None,
    }
}

/// O que vem depois de "defending player controls ": sempre um sintagma
/// indefinido ("a"/"an" + substantivo), nunca uma lista — por isso não
/// reaproveita [`parse_filter_phrase`], que existe para o objeto de um efeito
/// e aceita sintagmas que esta frase nunca produz (plural, "target", etc.).
fn defender_control_filter(tail: &str) -> Option<Filter> {
    let noun = tail.strip_prefix("a ").or_else(|| tail.strip_prefix("an "))?;
    if let Some(kw_word) = noun.strip_prefix("creature with ") {
        let kw = simple(kw_word)?;
        return Some(Filter::And(vec![Filter::HasType(CardType::Creature), Filter::HasKeyword(kw)]));
    }
    if let Some(color_word) = noun.strip_suffix(" permanent") {
        return color_by_name(color_word).map(Filter::HasColor);
    }
    if noun == "snow land" {
        return Some(Filter::And(vec![
            Filter::HasType(CardType::Land),
            Filter::HasSupertype(Supertype::Snow),
        ]));
    }
    // Terreno básico nomeado. `HasSubtype` sozinho basta: os cinco nomes são
    // subtipos exclusivos de terreno, nenhum outro tipo de carta os usa.
    ["plains", "island", "swamp", "mountain", "forest", "wastes"]
        .contains(&noun)
        .then(|| Filter::HasSubtype(capitalize(noun)))
}

pub(super) fn parse_keyword(s: &str) -> Option<Keyword> {
    for &rule in registry::KEYWORD_RULES {
        if let Some(found) = rule(s) {
            return Some(found);
        }
    }
    None
}

/// As palavras-chave sem parâmetro, casadas por igualdade exata.
pub(super) fn simple(s: &str) -> Option<Keyword> {
    let found = match s {
        "flying" => Keyword::Flying,
        "reach" => Keyword::Reach,
        "trample" => Keyword::Trample,
        "first strike" => Keyword::FirstStrike,
        "double strike" => Keyword::DoubleStrike,
        "deathtouch" => Keyword::Deathtouch,
        "lifelink" => Keyword::Lifelink,
        "vigilance" => Keyword::Vigilance,
        "haste" => Keyword::Haste,
        "menace" => Keyword::Menace,
        "defender" => Keyword::Defender,
        "flash" => Keyword::Flash,
        "hexproof" => Keyword::Hexproof,
        "shroud" => Keyword::Shroud,
        "indestructible" => Keyword::Indestructible,
        "prowess" => Keyword::Prowess,
        "intimidate" => Keyword::Intimidate,
        "fear" => Keyword::Fear,
        "skulk" => Keyword::Skulk,
        "exalted" => Keyword::Exalted,
        "riot" => Keyword::Riot,
        "convoke" => Keyword::Convoke,
        "delve" => Keyword::Delve,
        "cascade" => Keyword::Cascade,
        "storm" => Keyword::Storm,
        "shadow" => Keyword::Shadow,
        "horsemanship" => Keyword::Horsemanship,
        "flanking" => Keyword::Flanking,
        _ => return None,
    };
    Some(found)
}

/// "protection from red"
pub(super) fn protection(s: &str) -> Option<Keyword> {
    let color = s.strip_prefix("protection from ")?;
    color_by_name(color).map(Keyword::Protection)
}

/// As que levam um custo entre chaves: "ward {2}", "flashback {3}{R}".
pub(super) fn cost_parametric(s: &str) -> Option<Keyword> {
    for (prefix, build) in [
        ("ward ", &(Keyword::Ward) as &dyn Fn(Box<Cost>) -> Keyword),
        ("flashback ", &Keyword::Flashback),
        ("kicker ", &Keyword::Kicker),
        ("cycling ", &Keyword::Cycling),
        ("equip ", &Keyword::Equip),
    ] {
        if let Some(cost) = s.strip_prefix(prefix) {
            return parse_mana_cost(cost).ok().map(|c| build(Box::new(Cost::Mana(c.symbols))));
        }
    }
    None
}

/// "enchant creature"
pub(super) fn enchant(s: &str) -> Option<Keyword> {
    let what = s.strip_prefix("enchant ")?;
    parse_filter_phrase(what).ok().map(|f| Keyword::Enchant(Box::new(f.filter)))
}

/// "annihilator 2"
pub(super) fn annihilator(s: &str) -> Option<Keyword> {
    let n = s.strip_prefix("annihilator ")?;
    parse_word_number(n).and_then(|v| u8::try_from(v).ok()).map(Keyword::Annihilator)
}

/// "afflict 3"
pub(super) fn afflict(s: &str) -> Option<Keyword> {
    let n = s.strip_prefix("afflict ")?;
    parse_word_number(n).and_then(|v| u8::try_from(v).ok()).map(Keyword::Afflict)
}

/// "forestwalk" e as outras quatro.
pub(super) fn landwalk(s: &str) -> Option<Keyword> {
    for (land, walk) in [
        ("plains", "Plains"),
        ("island", "Island"),
        ("swamp", "Swamp"),
        ("mountain", "Mountain"),
        ("forest", "Forest"),
    ] {
        if s == format!("{land}walk") {
            return Some(Keyword::Landwalk(walk.to_string()));
        }
    }
    None
}
