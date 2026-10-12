//! Família **palavra-chave**.
//!
//! Uma palavra-chave é sempre tudo-ou-nada: [`parse_keyword_line`] devolve
//! `None` se **qualquer** item da linha não for reconhecido. Meia linha
//! reconhecida daria uma criatura com voar e sem vigilância, que é outra carta.
//!
//! Palavra-chave nova = uma função aqui + uma linha em `KEYWORD_RULES`. Se ela
//! for exata e sem parâmetro, o lugar é o `match` de [`simple`].

use mtg_core::ir::{Cost, Filter, Keyword, PlayerRef};

use crate::parse::{parse_mana_cost, parse_word_number};

use super::registry;
use super::selector::parse_filter_phrase;
use super::text::color_by_name;

/// Uma linha só de palavras-chave, separadas por vírgula ou por "and". `None`
/// quando qualquer item não é palavra-chave — meio reconhecido não serve.
pub(super) fn parse_keyword_line(lower: &str) -> Option<Vec<Keyword>> {
    if lower.is_empty() || lower.contains('\n') {
        return None;
    }
    // As restrições de combate por extenso ("~ can block only creatures with
    // flying") ocupam o parágrafo inteiro e não são lista de itens — antes de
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
///
/// Só entram aqui as restrições que `engine::combat` de fato impõe. Duas
/// frases desta mesma família ficaram de fora **de propósito**, e é para elas
/// que este comentário existe:
///
/// - `~ attacks each combat if able` (53 cartas) é OBRIGAÇÃO, não restrição:
///   impor exige que a declaração de atacantes rejeite quem omitiu a criatura,
///   e que `mtg-ai` saiba disso antes de propor — senão o bot só apanha do
///   validador.
/// - `~ can't attack unless defending player controls <filtro>` (55 cartas)
///   depende de QUEM está sendo atacado, e a elegibilidade de atacante neste
///   motor é por jogador, não por par atacante-defensor.
///
/// Reconhecer sem impor faria a carta compilar e mentir, que é pior que a
/// carta ausente. Ficam `Unsupported` até o motor aprender.
fn combat_restriction(s: &str) -> Option<Keyword> {
    match s {
        "~ can block only creatures with flying" => Some(Keyword::CanBlockOnlyFlying),
        "~ can't be blocked by more than one creature" => Some(Keyword::CantBeBlockedByMoreThanOne),
        _ => None,
    }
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
        // CR 702.90a. Sem parâmetro — ao contrário de Tóxico, que é
        // parametrizada e mora em `toxic` abaixo.
        "infect" => Keyword::Infect,
        // CR 702.100a — sem parâmetro: a comparação de poder/resistência é
        // sempre contra QUEM ENTRA, nunca um número escrito na carta.
        "evolve" => Keyword::Evolve,
        // CR 702.73a. "Changeling (This card is every creature type.)" — o
        // texto-lembrete já saiu em `text::paragraphs` antes daqui, então o
        // paragrafo chega como só "changeling".
        "changeling" => Keyword::Changeling,
        // CR 701.5c. "This spell can't be countered." é a forma de longe mais
        // comum (Carnage Tyrant, Emrakul, the Aeons Torn...); "~ can't be
        // countered" é a carta nomeando a si mesma em vez de dizer "this
        // spell" (Kevin, Questing Dragon: "Kevin can't be countered, devour
        // 2" normaliza para "~ can't be countered, devour 2", e
        // `split_items` separa as duas cláusulas antes de `parse_keyword`
        // ver cada uma — esta casa a primeira, "devour 2" continua sem
        // reconhecedor e reprova a carta pela segunda, como deve).
        "this spell can't be countered" => Keyword::CantBeCountered,
        "~ can't be countered" => Keyword::CantBeCountered,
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
    let parsed = parse_filter_phrase(what).ok()?;
    // "enchant creature you control" (Inferno Fist, Dying Wish): o dono dito na
    // frase é parte do que a aura aceita encantar. Jogá-lo fora deixava a aura
    // presa à criatura do oponente (e "an opponent controls", Betrayal, à sua).
    // `ControlledBy` é avaliado contra o controlador da aura
    // (`sba::aura_attachment_legal`); outro dono não tem forma no filtro e a
    // carta fica de fora.
    let filter = match parsed.owner {
        None => parsed.filter,
        Some(owner @ (PlayerRef::You | PlayerRef::Opponents)) => {
            Filter::And(vec![parsed.filter, Filter::ControlledBy(owner)])
        }
        Some(_) => return None,
    };
    Some(Keyword::Enchant(Box::new(filter)))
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

/// "toxic 1"
pub(super) fn toxic(s: &str) -> Option<Keyword> {
    let n = s.strip_prefix("toxic ")?;
    parse_word_number(n).and_then(|v| u8::try_from(v).ok()).map(Keyword::Toxic)
}

/// "bushido 2"
pub(super) fn bushido(s: &str) -> Option<Keyword> {
    let n = s.strip_prefix("bushido ")?;
    parse_word_number(n).and_then(|v| u8::try_from(v).ok()).map(Keyword::Bushido)
}

/// "rampage 1"
pub(super) fn rampage(s: &str) -> Option<Keyword> {
    let n = s.strip_prefix("rampage ")?;
    parse_word_number(n).and_then(|v| u8::try_from(v).ok()).map(Keyword::Rampage)
}

/// "modular 4". Casa só a forma de contagem FIXA — "modular—sunburst"
/// (Arcbound Wanderer, contagem = cores gastas para lançar) e "poison
/// modular 2" (Arcbound Mamba, marcador vai para um JOGADOR quando o alvo não
/// é criatura-artefato) não casam este prefixo e continuam `Unsupported`: o
/// IR de hoje não tem lugar para nenhuma das duas variações.
pub(super) fn modular(s: &str) -> Option<Keyword> {
    let n = s.strip_prefix("modular ")?;
    parse_word_number(n).and_then(|v| u8::try_from(v).ok()).map(Keyword::Modular)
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
