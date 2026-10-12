//! `ValidTgts$ Creature.nonBlack+YouCtrl,Planeswalker` e afins.
//!
//! Gramática que o Forge usa: alternativas separadas por `,`; cada alternativa é
//! `Base[.prop+prop...]`. A base é tipo de carta, `Permanent`, ou um dos alvos
//! especiais `Any`, `Player`, `Opponent`.
//!
//! A forma de saída IMITA o compilador (medido no `definition` do gabarito):
//! "any target" é `ObjectOrPlayer(Or[Creature, Planeswalker, Battle], Each)`; quem
//! controla vai em `owner_scope` (`YouCtrl` → You; `OppCtrl` e `YouDontCtrl` →
//! Opponents), não em `Filter::ControlledBy`. A ordem dentro de `And` não
//! importa: o portão a normaliza (o próprio compilador não é consistente nela).
use mtg_core::ir::{Filter, Keyword, PlayerRef, Selector, TargetKind, ZoneScope};
use mtg_core::mana::Color;
use mtg_core::types::{CardType, Supertype};

use crate::coletor::Coletor;
use crate::recusa::Recusa;

/// Alvo traduzido: o tipo e o texto que a UI mostra.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Escolha {
    pub kind: TargetKind,
    pub descricao: String,
}

/// `ValidTgts$` inteiro → tipo de alvo.
pub fn alvo(valid: &str, prompt: Option<&str>, col: &mut Coletor) -> Result<Escolha, Recusa> {
    let alternativas: Vec<&str> = valid.split(',').map(str::trim).collect();
    if alternativas.contains(&"Any") {
        if alternativas.len() != 1 {
            return Err(Recusa::new("Valid:Any", format!("'Any' combinado com outra base: '{valid}'")));
        }
        col.peca("Valid:Any");
        let sel = Selector::battlefield(Filter::Or(vec![
            Filter::HasType(CardType::Creature),
            Filter::HasType(CardType::Planeswalker),
            Filter::HasType(CardType::Battle),
        ]));
        let descricao = descricao(prompt, "any target");
        return Ok(Escolha { kind: TargetKind::ObjectOrPlayer(sel, PlayerRef::Each), descricao });
    }

    let mut jogador: Option<PlayerRef> = None;
    let mut filtros: Vec<Filter> = Vec::new();
    let mut dono: Option<Option<PlayerRef>> = None;
    for alt in &alternativas {
        let quem = match *alt {
            "Player" => Some(PlayerRef::Each),
            "Opponent" => Some(PlayerRef::Opponents),
            _ => None,
        };
        if let Some(pr) = quem {
            if jogador.is_some() {
                return Err(Recusa::new("Valid:Player", format!("duas bases de jogador em '{valid}'")));
            }
            col.peca(format!("Valid:{alt}"));
            jogador = Some(pr);
            continue;
        }
        let (f, d) = filtro_de_objeto(alt, col)?;
        // Um `Selector` só tem um `owner_scope`: alternativas com donos
        // diferentes não cabem num alvo só.
        if dono.as_ref().is_some_and(|anterior| *anterior != d) {
            return Err(Recusa::new("Valid:controlador", format!("alternativas com controladores diferentes em '{valid}'")));
        }
        dono = Some(d);
        filtros.push(f);
    }

    let padrao = format!("target {}", alternativas.join(" or ").to_lowercase());
    let descricao = descricao(prompt, &padrao);
    let selector = |filtros: Vec<Filter>, dono: Option<PlayerRef>| Selector {
        zone: ZoneScope::Battlefield,
        filter: if filtros.len() == 1 { filtros.into_iter().next().unwrap_or(Filter::Any) } else { Filter::Or(filtros) },
        owner_scope: dono,
        max: None,
    };
    let kind = match (jogador, filtros.is_empty()) {
        (Some(pr), true) => TargetKind::Player(pr),
        (None, false) => TargetKind::Object(selector(filtros, dono.flatten())),
        (Some(pr), false) => TargetKind::ObjectOrPlayer(selector(filtros, dono.flatten()), pr),
        (None, true) => return Err(Recusa::new("Valid:vazio", "ValidTgts$ sem base")),
    };
    Ok(Escolha { kind, descricao })
}

fn descricao(prompt: Option<&str>, padrao: &str) -> String {
    match prompt.map(str::trim) {
        Some(p) if !p.is_empty() => {
            let p = p.strip_prefix("Select ").unwrap_or(p);
            p.to_string()
        }
        _ => padrao.to_string(),
    }
}

/// Uma alternativa de objeto: `Creature.nonBlack+YouCtrl` → filtro e dono.
pub fn filtro_de_objeto(expr: &str, col: &mut Coletor) -> Result<(Filter, Option<PlayerRef>), Recusa> {
    let (base, props) = match expr.split_once('.') {
        Some((b, p)) => (b.trim(), Some(p)),
        None => (expr.trim(), None),
    };
    let mut filtros: Vec<Filter> = Vec::new();
    let mut peca_base = format!("Valid:{base}");
    match base {
        "Permanent" => {}
        b => match tipo_de_carta(b) {
            Some(t) if t != CardType::Battle && !t.is_spell_only() => filtros.push(Filter::HasType(t)),
            // Subtipo como base ("Destroy all Forests", "Sacrifice a Goblin"):
            // `HasSubtype`, a forma do compilador; uma peça para todos (F2).
            None if subtipo(b) => {
                filtros.push(Filter::HasSubtype(b.to_string()));
                peca_base = PECA_SUBTIPO_BASE.to_string();
            }
            _ => return Err(Recusa::sem_regra(format!("Valid:{b}"))),
        },
    }
    col.peca(peca_base);
    let mut dono: Option<PlayerRef> = None;
    for prop in props.into_iter().flat_map(|p| p.split('+')) {
        let prop = prop.trim();
        match propriedade(prop)? {
            Prop::Filtro(f) => filtros.push(f),
            Prop::Dono(d) => {
                if dono.is_some() {
                    return Err(Recusa::new(format!("Prop:{prop}"), "dois controladores na mesma alternativa"));
                }
                dono = Some(d);
            }
        }
        col.peca(nome_da_peca(prop));
    }
    let filtro = match filtros.len() {
        0 => Filter::Any,
        1 => filtros.into_iter().next().unwrap_or(Filter::Any),
        _ => Filter::And(filtros),
    };
    Ok((filtro, dono))
}

pub(crate) enum Prop {
    Filtro(Filter),
    Dono(PlayerRef),
}

/// Nome da peça no vocabulário do mapeamento: comparações viram `<cmp>N`;
/// subtipo e tipo como propriedade viram uma peça só cada (F2). Visível no
/// crate porque `expr::carta` (F5) cai aqui para a propriedade que não conhece.
pub(crate) fn nome_da_peca(prop: &str) -> String {
    for campo in ["power", "toughness", "cmc"] {
        if let Some(resto) = prop.strip_prefix(campo) {
            if comparacao(resto).is_some() {
                return format!("Prop:{campo}<cmp>N");
            }
        }
    }
    if let Some(peca) = peca_de_tipo_ou_subtipo(prop) {
        return peca.to_string();
    }
    format!("Prop:{prop}")
}

pub(crate) fn propriedade(prop: &str) -> Result<Prop, Recusa> {
    let f = match prop {
        "YouCtrl" => return Ok(Prop::Dono(PlayerRef::You)),
        "OppCtrl" | "YouDontCtrl" => return Ok(Prop::Dono(PlayerRef::Opponents)),
        "Other" => Filter::IsOther,
        "attacking" => Filter::Attacking,
        "blocking" => Filter::Blocking,
        "tapped" => Filter::Tapped,
        "untapped" => Filter::Untapped,
        "token" => Filter::Token,
        "nonToken" | "!token" => Filter::NonToken,
        "Basic" => Filter::HasSupertype(Supertype::Basic),
        "nonBasic" => Filter::Not(Box::new(Filter::HasSupertype(Supertype::Basic))),
        "Legendary" => Filter::HasSupertype(Supertype::Legendary),
        "nonLegendary" => Filter::Not(Box::new(Filter::HasSupertype(Supertype::Legendary))),
        "Colorless" => Filter::Colorless,
        "MultiColor" => Filter::Multicolored,
        outra => return outra_propriedade(outra),
    };
    Ok(Prop::Filtro(f))
}

fn outra_propriedade(prop: &str) -> Result<Prop, Recusa> {
    if let Some(c) = cor(prop) {
        return Ok(Prop::Filtro(Filter::HasColor(c)));
    }
    if let Some(resto) = prop.strip_prefix("non") {
        if let Some(c) = cor(resto) {
            return Ok(Prop::Filtro(Filter::Not(Box::new(Filter::HasColor(c)))));
        }
        if let Some(t) = tipo_de_carta(resto) {
            return Ok(Prop::Filtro(Filter::Not(Box::new(Filter::HasType(t)))));
        }
    }
    if let Some(resto) = prop.strip_prefix("without") {
        if let Some(k) = palavra_chave(resto) {
            return Ok(Prop::Filtro(Filter::Not(Box::new(Filter::HasKeyword(k)))));
        }
    } else if let Some(resto) = prop.strip_prefix("with") {
        if let Some(k) = palavra_chave(resto) {
            return Ok(Prop::Filtro(Filter::HasKeyword(k)));
        }
    }
    if let Some(f) = comparacao_de_campo(prop)? {
        return Ok(Prop::Filtro(f));
    }
    if let Some(f) = tipo_ou_subtipo_como_propriedade(prop) {
        return Ok(Prop::Filtro(f));
    }
    Err(Recusa::sem_regra(format!("Prop:{prop}")))
}

/// `powerGE4`, `toughnessLE2`, `cmcEQ3`. `None` quando não é comparação.
fn comparacao_de_campo(prop: &str) -> Result<Option<Filter>, Recusa> {
    let recusa = || Recusa::new(nome_da_peca(prop), format!("comparação '{prop}' sem forma no IR"));
    if let Some(resto) = prop.strip_prefix("power") {
        let Some((op, n)) = comparacao(resto) else { return Ok(None) };
        return pt_filtro(op, n, Filter::PowerAtLeast, Filter::PowerAtMost).map(Some).ok_or_else(recusa);
    }
    if let Some(resto) = prop.strip_prefix("toughness") {
        let Some((op, n)) = comparacao(resto) else { return Ok(None) };
        return pt_filtro(op, n, Filter::ToughnessAtLeast, Filter::ToughnessAtMost).map(Some).ok_or_else(recusa);
    }
    if let Some(resto) = prop.strip_prefix("cmc") {
        let Some((op, n)) = comparacao(resto) else { return Ok(None) };
        let n = u32::try_from(n).map_err(|_| recusa())?;
        let f = match op {
            "GE" => Filter::ManaValueAtLeast(n),
            "LE" => Filter::ManaValueAtMost(n),
            "EQ" => Filter::ManaValueExactly(n),
            "GT" => Filter::ManaValueAtLeast(n.checked_add(1).ok_or_else(recusa)?),
            "LT" => Filter::ManaValueAtMost(n.checked_sub(1).ok_or_else(recusa)?),
            _ => return Err(recusa()),
        };
        return Ok(Some(f));
    }
    Ok(None)
}

fn pt_filtro(op: &str, n: i32, pelo_menos: fn(i32) -> Filter, no_maximo: fn(i32) -> Filter) -> Option<Filter> {
    match op {
        "GE" => Some(pelo_menos(n)),
        "LE" => Some(no_maximo(n)),
        "GT" => n.checked_add(1).map(pelo_menos),
        "LT" => n.checked_sub(1).map(no_maximo),
        // P/T exato não tem filtro próprio no IR; recusar é mais honesto que
        // montar um And que o compilador nunca escreve.
        _ => None,
    }
}

/// "GE4" → ("GE", 4). Só número literal: `GEX` (variável) não é comparação fixa.
fn comparacao(resto: &str) -> Option<(&str, i32)> {
    let op = resto.get(..2)?;
    if !matches!(op, "GE" | "LE" | "GT" | "LT" | "EQ") {
        return None;
    }
    resto.get(2..)?.parse::<i32>().ok().map(|n| (op, n))
}

fn cor(nome: &str) -> Option<Color> {
    match nome {
        "White" => Some(Color::White),
        "Blue" => Some(Color::Blue),
        "Black" => Some(Color::Black),
        "Red" => Some(Color::Red),
        "Green" => Some(Color::Green),
        _ => None,
    }
}

pub(crate) fn tipo_de_carta(nome: &str) -> Option<CardType> {
    match nome {
        "Artifact" => Some(CardType::Artifact),
        "Battle" => Some(CardType::Battle),
        "Creature" => Some(CardType::Creature),
        "Enchantment" => Some(CardType::Enchantment),
        "Instant" => Some(CardType::Instant),
        "Land" => Some(CardType::Land),
        "Planeswalker" => Some(CardType::Planeswalker),
        "Sorcery" => Some(CardType::Sorcery),
        _ => None,
    }
}

/// Palavras-chave sem parâmetro que aparecem em `with<X>`/`without<X>`.
fn palavra_chave(nome: &str) -> Option<Keyword> {
    let k = match nome {
        "Flying" => Keyword::Flying,
        "Reach" => Keyword::Reach,
        "Trample" => Keyword::Trample,
        "Defender" => Keyword::Defender,
        "Haste" => Keyword::Haste,
        "Vigilance" => Keyword::Vigilance,
        "Deathtouch" => Keyword::Deathtouch,
        "Lifelink" => Keyword::Lifelink,
        "Menace" => Keyword::Menace,
        "Flash" => Keyword::Flash,
        "Hexproof" => Keyword::Hexproof,
        "Shroud" => Keyword::Shroud,
        "Indestructible" => Keyword::Indestructible,
        "Fear" => Keyword::Fear,
        "Intimidate" => Keyword::Intimidate,
        "Shadow" => Keyword::Shadow,
        "Horsemanship" => Keyword::Horsemanship,
        _ => return None,
    };
    Some(k)
}

/// Filtro de CARTA fora do campo (mão): `DiscardValid$ Card.nonCreature+nonLand`.
///
/// Mesma gramática de [`filtro_de_objeto`], com duas diferenças que a zona
/// impõe: a base `Card` é "qualquer carta" (sem filtro de tipo, sem peça
/// `Valid:` própria — não há regra a medir num filtro vazio) e mágica
/// (`Instant`/`Sorcery`) é tipo válido. Controlador não existe fora do campo,
/// então `YouCtrl`/`OppCtrl` recusam, e `Permanent` também (o compilador não
/// tem forma para "permanent card"). Alternativas por `,` viram `Or`.
/// Acréscimo da família F1 (descarte com escolha na mão revelada).
pub fn filtro_de_carta(expr: &str, col: &mut Coletor) -> Result<Filter, Recusa> {
    let mut alternativas = Vec::new();
    for alt in expr.split(',').map(str::trim) {
        let (base, props) = match alt.split_once('.') {
            Some((b, p)) => (b.trim(), Some(p)),
            None => (alt, None),
        };
        let mut filtros: Vec<Filter> = Vec::new();
        if base != "Card" {
            match tipo_de_carta(base) {
                Some(t) => filtros.push(Filter::HasType(t)),
                None => return Err(Recusa::sem_regra(format!("Valid:{base}"))),
            }
            col.peca(format!("Valid:{base}"));
        }
        for prop in props.into_iter().flat_map(|p| p.split('+')).map(str::trim) {
            match propriedade(prop)? {
                Prop::Filtro(f) => filtros.push(f),
                Prop::Dono(_) => {
                    return Err(Recusa::new(format!("Prop:{prop}"), "controlador de carta fora do campo"));
                }
            }
            col.peca(nome_da_peca(prop));
        }
        alternativas.push(match filtros.len() {
            0 => Filter::Any,
            1 => filtros.into_iter().next().unwrap_or(Filter::Any),
            _ => Filter::And(filtros),
        });
    }
    Ok(match alternativas.len() {
        1 => alternativas.into_iter().next().unwrap_or(Filter::Any),
        _ => Filter::Or(alternativas),
    })
}

// ---------------------------------------------------------------------------
// Fora do campo de batalha (família zona, F2): carta no cemitério, na
// biblioteca, no exílio, e mágica na pilha.
// ---------------------------------------------------------------------------

/// `ValidTgts$` de objeto numa zona que não é o campo: "target creature card
/// from your graveyard" é `Object(Selector{Graveyard, Creature, You})`, a forma
/// do compilador. Jogador não entra (não há "jogador no cemitério").
pub fn alvo_em_zona(valid: &str, prompt: Option<&str>, zona: ZoneScope, col: &mut Coletor) -> Result<Escolha, Recusa> {
    let selector = selecao_em_zona(valid, zona, col)?;
    let padrao = format!("target {} card", valid.split(',').map(str::trim).collect::<Vec<_>>().join(" or ").to_lowercase());
    Ok(Escolha { kind: TargetKind::Object(selector), descricao: descricao(prompt, &padrao) })
}

/// Conjunto de cartas de uma zona fora do campo (`ChangeType$`, `ValidTgts$`):
/// alternativas por `,` viram `Or`, e o dono vai em `owner_scope`.
pub fn selecao_em_zona(valid: &str, zona: ZoneScope, col: &mut Coletor) -> Result<Selector, Recusa> {
    if zona == ZoneScope::Battlefield {
        return Err(Recusa::new("Valid:zona", "seleção fora do campo pedida para o campo"));
    }
    let mut filtros = Vec::new();
    let mut dono: Option<Option<PlayerRef>> = None;
    for alt in valid.split(',').map(str::trim) {
        let (f, d) = alternativa_de_carta(alt, col)?;
        if dono.as_ref().is_some_and(|anterior| *anterior != d) {
            return Err(Recusa::new("Valid:controlador", format!("alternativas com donos diferentes em '{valid}'")));
        }
        dono = Some(d);
        filtros.push(f);
    }
    let filter = match filtros.len() {
        0 => return Err(Recusa::new("Valid:vazio", "seleção sem base")),
        1 => filtros.pop().unwrap_or(Filter::Any),
        _ => Filter::Or(filtros),
    };
    Ok(Selector { zone: zona, filter, owner_scope: dono.flatten(), max: None })
}

/// Filtro de mágica na pilha (`TargetType$ Spell | ValidTgts$ Card.nonCreature`)
/// → o `Filter` de `TargetKind::SpellOnStack`. `SpellOnStack` não tem lugar
/// para "de quem": filtro com controlador recusa.
pub fn filtro_de_magica(valid: &str, col: &mut Coletor) -> Result<Filter, Recusa> {
    let mut filtros = Vec::new();
    for alt in valid.split(',').map(str::trim) {
        let (f, dono) = alternativa_de_carta(alt, col)?;
        if dono.is_some() {
            return Err(Recusa::new("Valid:controlador", format!("mágica-alvo com controlador em '{valid}'")));
        }
        filtros.push(f);
    }
    Ok(match filtros.len() {
        0 => return Err(Recusa::new("Valid:vazio", "alvo sem base")),
        1 => filtros.pop().unwrap_or(Filter::Any),
        _ => Filter::Or(filtros),
    })
}

/// Peça de `Permanent` fora do campo: separada da `Valid:Permanent` do campo
/// porque a forma é outra (lá é "qualquer permanente", aqui é "carta de tipo
/// de permanente") e o portão tem de medir as duas à parte.
pub const PECA_PERMANENTE_CARTA: &str = "Valid:Permanent[carta]";
/// Peça de subtipo usado como base (`Aura`, `Forest`) ou propriedade
/// (`Card.Goblin`): uma peça para todos, senão cada subtipo seria uma regra
/// com suporte pequeno demais para o portão medir.
pub const PECA_SUBTIPO_BASE: &str = "Valid:<subtipo>";
pub const PECA_SUBTIPO_PROP: &str = "Prop:<subtipo>";
/// Peça de tipo de carta usado como propriedade (`Card.Creature`).
pub const PECA_TIPO_PROP: &str = "Prop:<tipo>";

/// Subtipos que não são de criatura e que o Forge usa em `ValidTgts$`/
/// `ChangeType$` (terreno, artefato, encantamento, mágica). Os de criatura vêm
/// de [`mtg_core::types::is_creature_type`]. Lista explícita: palavra fora
/// dela (`TargetedCard`, `Emblem`) não pode virar subtipo por engano.
///
/// Merge F5: `Adventure` saiu, pelo mesmo motivo que a F5 a tirou de
/// `expr::carta`: o subtipo só existe na face de aventura lançada (CR 715.4,
/// peça F6), e sem ela `HasSubtype("Adventure")` casa com nada. Com a F5
/// caindo em [`propriedade`] para a propriedade que não conhece, a palavra
/// aqui fazia `ValidCard$ Card.Adventure` (Storyteller Pixie) passar com
/// peças já liberadas e um gatilho inerte em silêncio.
const SUBTIPOS_NAO_CRIATURA: &[&str] = &[
    "Plains", "Island", "Swamp", "Mountain", "Forest", "Desert", "Gate", "Lair", "Locus", "Mine", "Power-Plant", "Tower",
    "Cave", "Sphere", "Town", "Equipment", "Vehicle", "Spacecraft", "Food", "Clue", "Treasure", "Blood", "Gold", "Fortification",
    "Contraption", "Map", "Powerstone", "Incubator", "Junk", "Aura", "Saga", "Shrine", "Curse", "Cartouche", "Class",
    "Room", "Rune", "Background", "Case", "Role", "Shard", "Arcane", "Trap", "Lesson",
];

/// Peça de "não é <subtipo>" como propriedade (`Creature.nonWall`).
pub const PECA_SUBTIPO_NAO: &str = "Prop:non<subtipo>";

fn subtipo(nome: &str) -> bool {
    mtg_core::types::is_creature_type(nome) || SUBTIPOS_NAO_CRIATURA.contains(&nome)
}

/// Tipo (`Card.Creature`), subtipo (`Card.Goblin`) ou "não subtipo"
/// (`Creature.nonWall`) usado como propriedade.
fn tipo_ou_subtipo_como_propriedade(prop: &str) -> Option<Filter> {
    if let Some(t) = tipo_de_carta(prop).filter(|t| *t != CardType::Battle) {
        return Some(Filter::HasType(t));
    }
    if subtipo(prop) {
        return Some(Filter::HasSubtype(prop.to_string()));
    }
    let resto = prop.strip_prefix("non")?;
    subtipo(resto).then(|| Filter::Not(Box::new(Filter::HasSubtype(resto.to_string()))))
}

/// A peça agregada de [`tipo_ou_subtipo_como_propriedade`], se for o caso.
fn peca_de_tipo_ou_subtipo(prop: &str) -> Option<&'static str> {
    if tipo_de_carta(prop).is_some_and(|t| t != CardType::Battle) {
        return Some(PECA_TIPO_PROP);
    }
    if subtipo(prop) {
        return Some(PECA_SUBTIPO_PROP);
    }
    let resto = prop.strip_prefix("non")?;
    subtipo(resto).then_some(PECA_SUBTIPO_NAO)
}

/// "permanent card": carta de tipo de permanente. Instantâneo e feitiço
/// (inclusive tribal) são os únicos tipos de carta que não são de permanente
/// no que o motor modela (CR 110.4).
fn filtro_permanente_carta() -> Filter {
    Filter::Not(Box::new(Filter::Or(vec![Filter::HasType(CardType::Instant), Filter::HasType(CardType::Sorcery)])))
}

/// Uma alternativa de carta fora do campo: `Card.YouOwn`, `Instant`,
/// `Creature.nonBlack`, `Card.Goblin`, `Aura`. Diferenças para
/// [`filtro_de_objeto`]: a base `Card` é "qualquer carta" e instantâneo/
/// feitiço valem (no cemitério e na pilha existem); `Permanent` é "carta de
/// tipo de permanente" (peça própria); subtipo vale como base e como
/// propriedade, e tipo de carta como propriedade, na forma do compilador
/// (`HasSubtype`, `HasType`); e `YouOwn`/`OppOwn` valem como dono (no
/// cemitério dono e controlador são o mesmo, CR 108.4).
///
/// Merge F1+F2: a F2 chamava esta função de `filtro_de_carta`, nome que a F1
/// já usava para o descarte (mão). Não são a mesma regra: esta registra a
/// peça `Valid:Card`, aceita `Permanent` como carta de permanente e aceita
/// dono, e a da F1 não; cada uma foi medida pelo portão no seu contexto
/// (`liberadas.txt`). Fundir as duas mudaria em silêncio o que a F1 mediu,
/// então esta foi renomeada; unificar só depois de o portão medir a forma
/// única nos dois contextos.
pub fn alternativa_de_carta(expr: &str, col: &mut Coletor) -> Result<(Filter, Option<PlayerRef>), Recusa> {
    let (base, props) = match expr.split_once('.') {
        Some((b, p)) => (b.trim(), Some(p)),
        None => (expr.trim(), None),
    };
    let mut filtros: Vec<Filter> = Vec::new();
    let peca_base = match base {
        "Card" => format!("Valid:{base}"),
        "Permanent" => {
            filtros.push(filtro_permanente_carta());
            PECA_PERMANENTE_CARTA.to_string()
        }
        b => match tipo_de_carta(b) {
            Some(t) if t != CardType::Battle => {
                filtros.push(Filter::HasType(t));
                format!("Valid:{b}")
            }
            _ if subtipo(b) => {
                filtros.push(Filter::HasSubtype(b.to_string()));
                PECA_SUBTIPO_BASE.to_string()
            }
            _ => return Err(Recusa::sem_regra(format!("Valid:{b}"))),
        },
    };
    col.peca(peca_base);
    let mut dono: Option<PlayerRef> = None;
    for prop in props.into_iter().flat_map(|p| p.split('+')) {
        let prop = prop.trim();
        let p = match prop {
            "YouOwn" => Prop::Dono(PlayerRef::You),
            "OppOwn" => Prop::Dono(PlayerRef::Opponents),
            outra => propriedade(outra)?,
        };
        let peca = nome_da_peca(prop);
        match p {
            Prop::Filtro(f) => filtros.push(f),
            Prop::Dono(d) => {
                if dono.is_some() {
                    return Err(Recusa::new(format!("Prop:{prop}"), "dois donos na mesma alternativa"));
                }
                dono = Some(d);
            }
        }
        col.peca(peca);
    }
    let filtro = match filtros.len() {
        0 => Filter::Any,
        1 => filtros.pop().unwrap_or(Filter::Any),
        _ => Filter::And(filtros),
    };
    Ok((filtro, dono))
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]
    use super::*;
    use std::collections::BTreeMap;

    #[test]
    fn filtro_de_carta_na_mao() {
        let svars = BTreeMap::new();
        let mut c = Coletor::new("X", &svars);
        assert_eq!(filtro_de_carta("Card", &mut c).unwrap(), Filter::Any);
        assert_eq!(
            filtro_de_carta("Card.nonCreature+nonLand", &mut c).unwrap(),
            Filter::And(vec![
                Filter::Not(Box::new(Filter::HasType(CardType::Creature))),
                Filter::Not(Box::new(Filter::HasType(CardType::Land))),
            ])
        );
        assert_eq!(
            filtro_de_carta("Instant,Sorcery", &mut c).unwrap(),
            Filter::Or(vec![Filter::HasType(CardType::Instant), Filter::HasType(CardType::Sorcery)])
        );
        assert!(filtro_de_carta("Card.YouCtrl", &mut c).is_err(), "controlador não existe na mão");
        assert_eq!(filtro_de_carta("Permanent.nonLand", &mut c).unwrap_err().peca, "Valid:Permanent");
        assert_eq!(filtro_de_carta("Card.ChosenColor", &mut c).unwrap_err().peca, "Prop:ChosenColor");
        assert!(!c.pecas().contains("Valid:Card"), "base Card não é regra a medir");
    }

    fn traduz(valid: &str) -> Result<TargetKind, Recusa> {
        let svars = BTreeMap::new();
        let mut c = Coletor::new("X", &svars);
        alvo(valid, None, &mut c).map(|e| e.kind)
    }

    fn obj(filter: Filter, owner: Option<PlayerRef>) -> TargetKind {
        TargetKind::Object(Selector { zone: ZoneScope::Battlefield, filter, owner_scope: owner, max: None })
    }

    #[test]
    fn any_target_imita_o_compilador() {
        let k = traduz("Any").unwrap();
        let TargetKind::ObjectOrPlayer(sel, PlayerRef::Each) = k else { panic!("forma errada: {k:?}") };
        // "Any target" é criatura, planeswalker, batalha ou jogador (CR 115.4).
        assert_eq!(
            sel.filter,
            Filter::Or(vec![
                Filter::HasType(CardType::Creature),
                Filter::HasType(CardType::Planeswalker),
                Filter::HasType(CardType::Battle),
            ])
        );
        assert!(traduz("Any,Creature").is_err());
    }

    #[test]
    fn jogador_e_planeswalker() {
        let k = traduz("Player,Planeswalker").unwrap();
        assert_eq!(
            k,
            TargetKind::ObjectOrPlayer(Selector::battlefield(Filter::HasType(CardType::Planeswalker)), PlayerRef::Each)
        );
        assert_eq!(traduz("Opponent").unwrap(), TargetKind::Player(PlayerRef::Opponents));
        assert!(traduz("Player,Opponent").is_err());
    }

    #[test]
    fn propriedades_e_controlador() {
        assert_eq!(
            traduz("Creature.nonBlack").unwrap(),
            obj(
                Filter::And(vec![
                    Filter::HasType(CardType::Creature),
                    Filter::Not(Box::new(Filter::HasColor(Color::Black)))
                ]),
                None
            )
        );
        assert_eq!(traduz("Creature.OppCtrl").unwrap(), obj(Filter::HasType(CardType::Creature), Some(PlayerRef::Opponents)));
        assert_eq!(
            traduz("Creature.powerGE4").unwrap(),
            obj(Filter::And(vec![Filter::HasType(CardType::Creature), Filter::PowerAtLeast(4)]), None)
        );
        assert_eq!(traduz("Permanent.nonLand").unwrap(), obj(Filter::Not(Box::new(Filter::HasType(CardType::Land))), None));
        assert_eq!(
            traduz("Artifact,Enchantment").unwrap(),
            obj(Filter::Or(vec![Filter::HasType(CardType::Artifact), Filter::HasType(CardType::Enchantment)]), None)
        );
        assert_eq!(
            traduz("Creature.cmcLT1").unwrap(),
            obj(Filter::And(vec![Filter::HasType(CardType::Creature), Filter::ManaValueAtMost(0)]), None)
        );
    }

    #[test]
    fn o_que_nao_conhece_recusa_com_a_peca() {
        assert_eq!(traduz("Creature.IsRemembered").unwrap_err().peca, "Prop:IsRemembered");
        // Subtipo é base válida desde a F2 ("target Wall" é `HasSubtype`);
        // palavra que não é tipo nem subtipo segue recusando com a peça.
        assert_eq!(traduz("Wall").unwrap(), obj(Filter::HasSubtype("Wall".into()), None));
        assert_eq!(traduz("Inventado").unwrap_err().peca, "Valid:Inventado");
        assert_eq!(traduz("Creature.Inventado").unwrap_err().peca, "Prop:Inventado");
        assert_eq!(traduz("Creature.powerEQ2").unwrap_err().peca, "Prop:power<cmp>N");
        assert_eq!(traduz("Creature.cmcLT0").unwrap_err().peca, "Prop:cmc<cmp>N", "LT 0 não existe em u32");
        assert!(traduz("Creature.YouCtrl,Planeswalker.OppCtrl").is_err(), "dono diferente por alternativa");
        assert!(traduz("Instant").is_err(), "alvo na pilha não é desta fase");
    }
}
