//! Família **efeito com objeto**: o que acontece com um permanente ou com uma
//! mágica na pilha.
//!
//! Todos casam por verbo no começo da frase. Quem casa o verbo mas não entende
//! o resto tem duas saídas, e a escolha entre elas é a regra mais importante
//! deste arquivo: devolver `Ok(None)` deixa outro reconhecedor tentar, devolver
//! `Err` reprova a carta. Use `Err` quando o verbo já identificou a família e o
//! IR não expressa o complemento — é o caso de [`counter_spell`] e de
//! [`create_token`], que não podem cair no reconhecedor seguinte e virar outra
//! coisa.
//!
//! Efeito novo = uma função aqui + uma linha em `OBJECT_RULES`.

use mtg_core::ir::{Cost, Effect, Filter, ObjRef, PlayerRef, Selector, TokenSpec, Value, ZoneScope};
use mtg_core::types::{CardType, CounterKind, TypeLine};

use crate::parse::{parse_mana_cost, parse_word_number, Parsed, Unsupported};

use super::amount::{parse_amount, parse_pt_bonus_with_duration, signed};
use super::keyword::parse_keyword_line;
use super::registry;
use super::selector::{parse_filter_phrase, parse_object_phrase};
use super::token_body;
use super::targets::Targets;
use super::text::{capitalize, color_by_name, split_duration, trim_for_reason};

/// Frases cujo objeto é permanente ou mágica.
pub(super) fn parse_object_sentence(s: &str, t: &mut Targets) -> Parsed<Option<Effect>> {
    for &rule in registry::OBJECT_RULES {
        if let Some(effect) = rule(s, t)? {
            return Ok(Some(effect));
        }
    }
    Ok(None)
}

// ---------------------------------------------------------------------------
// Alvo contado: "up to N target ...", "N target ...", "one or two target ..."
// ---------------------------------------------------------------------------
//
// `TargetSpec` carrega `min`/`max` desde 21/08/2026 e o motor executa a faixa
// (12 testes em `crates/mtg-core/tests/interactions_target_count.rs`), mas
// nenhum reconhecedor emitia um só. Esta seção é o produtor que faltava.
//
// O acordo é o do IR: cada spec reserva `max` POSIÇÕES consecutivas em
// `ctx.targets` e `ObjRef::Target(i)` indexa posição, não spec. Um efeito que
// age em cada alvo vira uma `Effect::Sequence` com um ramo por posição; a
// posição que o jogador não escolheu guarda `TargetChoice::EMPTY`, e
// `query::resolve_objects` devolve dela um `ObjectId` que não existe no jogo.
// Conferi em `engine/resolve.rs` que os verbos ligados aqui saem sem fazer nada
// nesse caso — `destroy` testa `zone.kind == Battlefield`, `set_tapped` e
// `turn::move_object` testam `game.state.object(obj)`, e `push_continuous`
// registra uma modificação contínua sobre objeto que a camada nunca acha. Verbo
// cujo ramo vazio NÃO fosse nada (`Effect::Fight`, que chama `fight` com o
// `ObjectId` inexistente) ficou de fora de propósito.

/// Teto de posições que um alvo contado pode reservar.
///
/// Cada posição custa um slot de alvo no item de pilha, um ramo na sequência e,
/// no lançamento, uma dimensão a mais no produto cartesiano que
/// `cast::target_combinations` enumera. O oráculo não passa de quatro ("exile
/// up to four target cards"); o teto está aqui para que número vindo de texto
/// mal lido não vire sequência gigante em silêncio.
const MAX_COUNTED_SLOTS: i32 = 6;

/// A faixa de um sintagma de alvo contado e o que sobra depois de "target".
struct Counted<'a> {
    min: u8,
    max: u8,
    exclude_self: bool,
    core: &'a str,
}

/// Três formas do oráculo, uma leitura só:
///
/// - "up to two other target creatures" -> `0..=2`, `exclude_self`, "creatures"
/// - "one or two target creatures"      -> `1..=2`, "creatures"
/// - "two target creatures"             -> `2..=2`, "creatures"
///
/// Para o motor as três são a MESMA coisa — um `TargetSpec` com `min` e `max`
/// —, e só a faixa muda; separá-las em três funções repetiria o corte de
/// "other" e de "target" três vezes.
///
/// `None` quer dizer "não é alvo contado", e é assim que "x target creatures"
/// sai daqui de propósito: `TargetSpec::max` é número fixo gravado no catálogo,
/// e um X que só existe no lançamento não cabe nele. Inventar um teto para o X
/// daria outra carta; essas continuam reprovando, que é o certo.
///
/// Contagem exata de 1 também fica de fora: "target creature" já tem dono em
/// `parse_object_phrase`, e um segundo caminho para a mesma frase só criaria
/// duas respostas possíveis para ela.
fn split_counted(phrase: &str) -> Option<Counted<'_>> {
    let phrase = phrase.trim();
    let (min, max, rest) = if let Some(rest) = phrase.strip_prefix("up to ") {
        let (word, rest) = rest.split_once(' ')?;
        (0, counted_slots(word)?, rest)
    } else if let Some(rest) = phrase.strip_prefix("one or ") {
        // O oráculo escreve a faixa por extenso quando o mínimo não é zero.
        let (word, rest) = rest.split_once(' ')?;
        (1, counted_slots(word)?, rest)
    } else {
        let (word, rest) = phrase.split_once(' ')?;
        let n = counted_slots(word)?;
        if n < 2 {
            return None;
        }
        (n, n, rest)
    };
    // "other" vem antes de "target" mas quem ele qualifica é o alvo — o mesmo
    // arranjo que `parse_object_phrase` trata em "another target creature".
    let (exclude_self, rest) = match rest.strip_prefix("other ") {
        Some(r) => (true, r),
        None => (false, rest),
    };
    let core = rest.strip_prefix("target ")?;
    Some(Counted { min, max, exclude_self, core })
}

/// A palavra de contagem, se ela couber no teto de posições.
fn counted_slots(word: &str) -> Option<u8> {
    let n = parse_word_number(word)?;
    if !(1..=MAX_COUNTED_SLOTS).contains(&n) {
        return None;
    }
    u8::try_from(n).ok()
}

/// As posições de um alvo contado no campo de batalha, uma referência por
/// posição e na ordem em que o jogador as preenche.
///
/// Sintagma fora do léxico volta como "não é comigo" em vez de erro: o caminho
/// normal ainda tem a sua vez e reporta o motivo de sempre, que é o que o
/// relatório de cobertura agrega por padrão.
pub(super) fn counted_battlefield(
    phrase: &str,
    t: &mut Targets,
) -> Parsed<Option<Vec<ObjRef>>> {
    let Some(counted) = split_counted(phrase) else {
        return Ok(None);
    };
    let Ok(parsed) = parse_filter_phrase(counted.core) else {
        return Ok(None);
    };
    let filter = if counted.exclude_self {
        Filter::And(vec![Filter::IsOther, parsed.filter])
    } else {
        parsed.filter
    };
    let mut selector = Selector::battlefield(filter);
    selector.owner_scope = parsed.owner;
    // Uma posição escolhe um objeto. `max` presente é também o que marca
    // sintagma de alvo e não coleção aberta — ver `effect::merge_collections`.
    selector.max = Some(1);
    t.objects_count(counted.min, counted.max, selector, phrase).map(Some)
}

/// Faixa de "target" SEM substantivo depois: "N targets", "up to N targets",
/// "one or two targets" — CR 115.1, qualquer alvo legal (criatura,
/// planeswalker ou jogador), não um filtro de permanente. `split_counted` não
/// serve aqui porque ele EXIGE `.strip_prefix("target ")` seguido de sintagma;
/// "targets" sozinho não tem sintagma nenhum depois — é a palavra inteira.
///
/// `None` pelo mesmo motivo de `split_counted`: "X targets" (contagem só
/// conhecida no lançamento) fica de fora porque `TargetSpec::max` é fixo no
/// catálogo.
fn split_counted_bare(phrase: &str) -> Option<(u8, u8)> {
    let phrase = phrase.trim();
    let count_phrase =
        phrase.strip_suffix(" targets").or_else(|| phrase.strip_suffix(" target"))?;
    if let Some(word) = count_phrase.strip_prefix("up to ") {
        return Some((0, counted_slots(word)?));
    }
    if let Some(word) = count_phrase.strip_prefix("one or ") {
        return Some((1, counted_slots(word)?));
    }
    let n = counted_slots(count_phrase)?;
    (n >= 2).then_some((n, n))
}

/// As posições de um "target" contado e sem substantivo — ver
/// [`split_counted_bare`]. Espelha [`counted_battlefield`] para a mesma
/// família de chamador (hoje só [`super::effect::deal_to`]: "deals 2 damage to
/// each of two targets").
pub(super) fn counted_any_target(phrase: &str, t: &mut Targets) -> Parsed<Option<Vec<ObjRef>>> {
    let Some((min, max)) = split_counted_bare(phrase) else {
        return Ok(None);
    };
    t.any_targets_count(min, max, phrase).map(Some)
}

/// O mesmo para carta de cemitério: "up to two target creature cards from your
/// graveyard", "two target creature cards from your graveyard".
///
/// "other" não entra: no cemitério ele não é frase de oráculo, e aceitá-lo aqui
/// seria inventar uma exclusão que o texto não pede.
fn counted_graveyard(
    phrase: &str,
    owner: &Option<PlayerRef>,
    t: &mut Targets,
) -> Parsed<Option<Vec<ObjRef>>> {
    let Some(counted) = split_counted(phrase) else {
        return Ok(None);
    };
    if counted.exclude_self {
        return Ok(None);
    }
    let Ok(filter) = graveyard_filter(counted.core) else {
        return Ok(None);
    };
    let selector =
        Selector { zone: ZoneScope::Graveyard, filter, owner_scope: owner.clone(), max: Some(1) };
    t.objects_count(counted.min, counted.max, selector, phrase).map(Some)
}

/// Repete o efeito uma vez por posição do alvo contado.
///
/// `None` = o sintagma não era alvo contado, e quem chamou segue no caminho de
/// sempre. Nada é empurrado no coletor nesse caso.
fn spread_counted(
    phrase: &str,
    t: &mut Targets,
    build: impl Fn(ObjRef) -> Effect,
) -> Parsed<Option<Effect>> {
    let Some(refs) = counted_battlefield(phrase, t)? else {
        return Ok(None);
    };
    Ok(Some(one_per_position(refs, build)))
}

/// Uma posição só não vira `Sequence` de um elemento: "up to one target
/// creature" tem exatamente a mesma forma de IR que "target creature" — só a
/// faixa do spec difere —, e o nó a mais só apareceria no log e na UI.
pub(super) fn one_per_position(refs: Vec<ObjRef>, build: impl Fn(ObjRef) -> Effect) -> Effect {
    let mut steps: Vec<Effect> = refs.into_iter().map(build).collect();
    match steps.len() {
        1 => steps.pop().unwrap_or(Effect::Nothing),
        _ => Effect::Sequence(steps),
    }
}

pub(super) fn destroy(s: &str, t: &mut Targets) -> Parsed<Option<Effect>> {
    let Some(rest) = s.strip_prefix("destroy ") else {
        return Ok(None);
    };
    let (phrase, no_regen) = match rest.split_once(". it can't be regenerated") {
        Some((p, _)) => (p, true),
        None => (rest, false),
    };
    if let Some(effect) =
        spread_counted(phrase, t, |target| Effect::Destroy { target, no_regeneration: no_regen })?
    {
        return Ok(Some(effect));
    }
    let target = parse_object_phrase(phrase, t)?;
    Ok(Some(Effect::Destroy { target, no_regeneration: no_regen }))
}

pub(super) fn exile(s: &str, t: &mut Targets) -> Parsed<Option<Effect>> {
    let Some(rest) = s.strip_prefix("exile ") else {
        return Ok(None);
    };
    if let Some((subject, owner, tail)) = split_graveyard_source(rest) {
        // Nada pode sobrar depois da zona: "exile target card from a graveyard.
        // create a token that's a copy of it" diz mais do que este efeito faz.
        if !tail.is_empty() {
            return Err(Unsupported::new(format!(
                "exilar do cemitério com '{}'",
                trim_for_reason(tail)
            )));
        }
        if let Some(refs) = counted_graveyard(subject, &owner, t)? {
            return Ok(Some(one_per_position(refs, |target| Effect::Exile {
                target,
                until_source_leaves: false,
            })));
        }
        let target = graveyard_target(subject, owner, t)?;
        return Ok(Some(Effect::Exile { target, until_source_leaves: false }));
    }
    if let Some(effect) =
        spread_counted(rest, t, |target| Effect::Exile { target, until_source_leaves: false })?
    {
        return Ok(Some(effect));
    }
    let target = parse_object_phrase(rest, t)?;
    Ok(Some(Effect::Exile { target, until_source_leaves: false }))
}

pub(super) fn tap(s: &str, t: &mut Targets) -> Parsed<Option<Effect>> {
    let Some(rest) = s.strip_prefix("tap ") else {
        return Ok(None);
    };
    if let Some(effect) = spread_counted(rest, t, |target| Effect::Tap { target })? {
        return Ok(Some(effect));
    }
    let target = parse_object_phrase(rest, t)?;
    Ok(Some(Effect::Tap { target }))
}

pub(super) fn untap(s: &str, t: &mut Targets) -> Parsed<Option<Effect>> {
    let Some(rest) = s.strip_prefix("untap ") else {
        return Ok(None);
    };
    if let Some(effect) = spread_counted(rest, t, |target| Effect::Untap { target })? {
        return Ok(Some(effect));
    }
    let target = parse_object_phrase(rest, t)?;
    Ok(Some(Effect::Untap { target }))
}

pub(super) fn return_to_hand(s: &str, t: &mut Targets) -> Parsed<Option<Effect>> {
    let Some(rest) = s.strip_prefix("return ") else {
        return Ok(None);
    };
    // O oráculo concorda o possessivo com o objeto, e o mesmo efeito aparece no
    // singular e no plural: "to its owner's hand" e "to their owners' hands".
    let Some(phrase) = HAND_SUFFIXES.iter().find_map(|suffix| rest.strip_suffix(suffix)) else {
        return Ok(None);
    };
    if let Some(effect) = spread_counted(phrase, t, |target| Effect::ReturnToHand { target })? {
        return Ok(Some(effect));
    }
    let target = parse_object_phrase(phrase, t)?;
    Ok(Some(Effect::ReturnToHand { target }))
}

const HAND_SUFFIXES: [&str; 4] = [
    " to its owner's hand",
    " to their owner's hand",
    " to their owners' hands",
    " to its owners' hands",
];

pub(super) fn counter_spell(s: &str, t: &mut Targets) -> Parsed<Option<Effect>> {
    let Some(rest) = s.strip_prefix("counter ") else {
        return Ok(None);
    };
    // O motivo reportado é sempre o do sintagma **inteiro**, com o preço junto:
    // é ele que o relatório de cobertura agrega, e recortá-lo aqui mexeria no
    // relatório sem destravar carta nenhuma.
    let reason = || Unsupported::new(format!("contramágica '{}'", trim_for_reason(rest)));
    let (what, unless_pays) = match rest.split_once(UNLESS_PAYS) {
        Some((head, price)) => (head, Some(payable_price(price).ok_or_else(reason)?)),
        None => (rest, None),
    };
    let filter = spell_filter(what).ok_or_else(reason)?;
    let target = t.spell(filter, what)?;
    Ok(Some(Effect::CounterSpell { target, unless_pays }))
}

/// "Copy target instant or sorcery spell." (Reverberate, Dualcaster Mage,
/// Twincast) — CR 707.10: a cópia é um objeto NOVO na pilha, não um segundo
/// lançamento. `resolve::copy_spell` (o consumidor de `Effect::CopySpell`,
/// já existente) faz essa distinção; aqui só falta o parser.
///
/// O rider "You may choose new targets for the copy." que quase sempre segue
/// esta frase é OUTRA frase para `split_sentences` (só tem ". " entre elas,
/// sem vírgula) — quem o lê é `effect::parse_effect_block`, que marca
/// `may_choose_new_targets` na `CopySpell` que já está na sequência; ver
/// `effect::NEW_TARGETS_RIDER`. Por isso esta função nasce sempre com
/// `may_choose_new_targets: false`.
///
/// Só a forma sem qualificador de controlador e sem cláusula extra. "you
/// control" ("copy target instant or sorcery spell you control") cairia em
/// `Err` porque `spell_filter` reprova sintagma com dono dito — a mesma
/// recusa que `counter_spell` já toma, e pela mesma razão (nota ali). "except
/// that the copy is red" (Fork) e "with mana value X or less" (League
/// Guildmage) não têm campo nenhum no IR: `Effect::CopySpell` só carrega
/// alvo, contagem e se pode trocar alvo — aceitar essas cláusulas imprimiria
/// uma cópia diferente da carta.
pub(super) fn copy_spell(s: &str, t: &mut Targets) -> Parsed<Option<Effect>> {
    let Some(what) = s.strip_prefix("copy ") else {
        return Ok(None);
    };
    // O motivo reportado é a frase inteira — como em `counter_spell`, é o que
    // o relatório de cobertura agrega.
    let reason = || Unsupported::new(format!("copiar mágica '{}'", trim_for_reason(what)));
    let filter = spell_filter(what).ok_or_else(reason)?;
    let target = t.spell(filter, what)?;
    Ok(Some(Effect::CopySpell { target, count: Value::Const(1), may_choose_new_targets: false }))
}

/// CR 118.5 — o controlador da mágica escolhe pagar; `resolve::counter_spell`
/// já pergunta e cobra.
const UNLESS_PAYS: &str = " unless its controller pays ";

/// Que mágica este alvo aceita. `None` = sintagma fora do vocabulário.
///
/// A cabeça do sintagma é sempre "spell", e o que qualifica vem antes dela:
/// "creature spell", "instant or sorcery spell", "artifact or enchantment
/// spell". Tirada a cabeça, o que sobra é sintagma nominal comum e quem o lê é
/// o mesmo `parse_filter_phrase` do resto do compilador — o motor casa `Filter`
/// contra objeto de pilha do mesmo jeito que contra permanente
/// (`query::legal_targets`, ramo `SpellOnStack`).
///
/// Dono dito no sintagma ("spell you control") não entra: `TargetKind::
/// SpellOnStack` carrega só o filtro, e ignorar o dono aceitaria como alvo uma
/// mágica que a carta não deixa escolher.
fn spell_filter(what: &str) -> Option<Filter> {
    let core = what.strip_prefix("target ")?;
    if core == "spell" {
        return Some(Filter::Any);
    }
    let noun = core.strip_suffix(" spell")?;
    // "noncreature spell", "blue spell": o sintagma é só adjetivo, e
    // `parse_filter_phrase` exige um substantivo para saber de que conjunto se
    // está falando. "card" é o substantivo neutro do léxico (casa com qualquer
    // objeto), então ele repõe a cabeça que "spell" ocupava sem estreitar nada.
    let parsed = parse_filter_phrase(noun)
        .or_else(|_| parse_filter_phrase(&format!("{noun} card")))
        .ok()?;
    parsed.owner.is_none().then_some(parsed.filter)
}

/// O preço de "unless its controller pays X", quando o motor sabe cobrá-lo.
///
/// **`{X}` agora ENTRA.** Não é um `{X}` novo escolhido por quem paga: CR
/// 601.2b fixa o valor de X quando a mágica que faz a pergunta (a
/// contramágica) é lançada, e esse é o MESMO valor que "Mindswipe deals X
/// damage" ou "You gain X life" leem via `Value::X` na mesma carta —
/// `engine/query.rs::eval_value` tira o número de `ctx.x`, que é o
/// `StackItem::x_value` gravado no lançamento. `resolve::counter_spell`
/// (24/08/2026) passa esse mesmo `ctx.x` para `offer_cost` em vez do `0`
/// fixo de antes — por isso cobrar por `Cost::Mana([ManaSymbol::X])` aqui não
/// é mais preço de graça. (Antes dessa correção era: `can_pay_from` recebia
/// `x = 0` do chamador, não do custo, e X sempre virava zero pips.)
///
/// Preço com contagem por dentro ("{1} for each card in your graveyard") continua
/// de fora: `Cost::Mana` guarda símbolos fixos, não uma expressão, e não há
/// `Value` nenhum a que amarrar. Preço alternativo ("{B} or {3}") também: não
/// existe `Cost::Or` no IR.
///
/// "{1} and 1 life" (Mundungu) é o único preço composto desta família — mana
/// e vida em partes separadas por " and " — e vira `Cost::Composite`, que
/// `cast::can_pay_from`/`pay_cost_from` já sabem somar (cada parte do
/// `Composite` é cobrada por si).
fn payable_price(price: &str) -> Option<Cost> {
    let price = price.trim().trim_end_matches('.');
    if let Some((first, second)) = price.split_once(" and ") {
        return Some(Cost::Composite(vec![
            payable_price_part(first)?,
            payable_price_part(second)?,
        ]));
    }
    payable_price_part(price)
}

/// Uma parcela de [`payable_price`] — mana OU vida, nunca as duas.
fn payable_price_part(price: &str) -> Option<Cost> {
    let price = price.trim();
    if let Some(life) = price.strip_suffix(" life") {
        return parse_word_number(life).map(|n| Cost::PayLife(Value::Const(n)));
    }
    let cost = parse_mana_cost(price).ok()?;
    Some(Cost::Mana(cost.symbols))
}

pub(super) fn fight(s: &str, t: &mut Targets) -> Parsed<Option<Effect>> {
    let Some(rest) = s.strip_prefix("~ fights ") else {
        return Ok(None);
    };
    let b = parse_object_phrase(rest, t)?;
    Ok(Some(Effect::Fight { a: ObjRef::SelfObject, b }))
}

/// "create a 1/1 white Soldier creature token with flying" e "create two Treasure tokens".
///
/// Duas formas, e a diferença entre elas é de onde vem o corpo da ficha. Na
/// forma descritiva o texto da carta descreve a ficha inteira. Na forma
/// predefinida a carta diz só o nome e a quantidade — o corpo é fixado pelas
/// regras e vem de [`token_body::predefined`]; ler o corpo do texto erraria na
/// maioria das cartas, que não o descreve.
pub(super) fn create_token(s: &str, _t: &mut Targets) -> Parsed<Option<Effect>> {
    let Some(rest) = s.strip_prefix("create ") else {
        return Ok(None);
    };
    let Some((count_word, rest)) = rest.split_once(' ') else {
        return Ok(None);
    };
    let Some(count) = parse_word_number(count_word) else {
        return Ok(None);
    };
    let Some((head, tail)) = rest.split_once(" token") else {
        return Ok(None);
    };
    let tail = tail.trim_start_matches('s').trim();
    let keywords = if tail.is_empty() {
        Vec::new()
    } else if let Some(list) = tail.strip_prefix("with ") {
        match parse_keyword_line(list) {
            Some(k) => k,
            None => return Err(Unsupported::new(format!("ficha com '{}'", trim_for_reason(tail)))),
        }
    } else {
        return Err(Unsupported::new(format!("ficha '{}'", trim_for_reason(tail))));
    };

    let Some(body) = head.strip_suffix(" creature") else {
        if let Some(mut spec) = token_body::predefined(head) {
            // Palavra-chave escrita na carta soma ao corpo predefinido em vez
            // de substituí-lo — o corpo das regras continua valendo.
            spec.keywords = keywords;
            return Ok(Some(Effect::CreateToken {
                spec,
                count: Value::Const(count),
                controller: PlayerRef::You,
            }));
        }
        return Err(Unsupported::new(format!("ficha '{}'", trim_for_reason(head))));
    };
    let mut words = body.split_whitespace();
    let Some(pt) = words.next() else {
        return Err(Unsupported::new("ficha sem P/T"));
    };
    let Some((p, q)) = pt.split_once('/').and_then(|(a, b)| Some((signed(a)?, signed(b)?))) else {
        return Err(Unsupported::new(format!("P/T de ficha '{pt}'")));
    };

    let mut colors = Vec::new();
    let mut subtypes = Vec::new();
    for word in words {
        if word == "and" {
            continue;
        }
        if let Some(c) = color_by_name(word) {
            colors.push(c);
            continue;
        }
        if word == "colorless" {
            continue;
        }
        subtypes.push(capitalize(word));
    }

    let name = if subtypes.is_empty() { "Token".to_string() } else { subtypes.join(" ") };
    let type_line = TypeLine { supertypes: Vec::new(), types: vec![CardType::Creature], subtypes };
    Ok(Some(Effect::CreateToken {
        spec: TokenSpec {
            name,
            type_line,
            colors,
            power: p,
            toughness: q,
            keywords,
            ..Default::default()
        },
        count: Value::Const(count),
        controller: PlayerRef::You,
    }))
}

/// "put a +1/+1 counter on target creature"
pub(super) fn counter_placement(s: &str, t: &mut Targets) -> Parsed<Option<Effect>> {
    let Some(rest) = s.strip_prefix("put ") else {
        return Ok(None);
    };
    let Some((count_part, where_part)) = rest.split_once(" counter on ") else {
        let Some((count_part, where_part)) = rest.split_once(" counters on ") else {
            return Ok(None);
        };
        return counter_effect(count_part, where_part, t).map(Some);
    };
    counter_effect(count_part, where_part, t).map(Some)
}

fn counter_effect(count_part: &str, where_part: &str, t: &mut Targets) -> Parsed<Effect> {
    let (count_word, kind_word) = count_part
        .rsplit_once(' ')
        .ok_or_else(|| Unsupported::new(format!("marcador '{count_part}'")))?;
    let kind = match kind_word {
        "+1/+1" => CounterKind::PlusOnePlusOne,
        "-1/-1" => CounterKind::MinusOneMinusOne,
        "charge" => CounterKind::Charge,
        other => CounterKind::Named(other.to_string()),
    };
    let count = parse_amount(count_word)?;
    // "each of up to two target creatures": a mesma leitura de `deal_to` para
    // dano — "each of" só distribui, o marcador vai inteiro em cada alvo
    // escolhido. Sem o strip aqui `split_counted` nunca casa, porque a frase
    // começa com "each of ", não com "up to "/"N "/"one or ". (24/08/2026)
    let counted_phrase = where_part.strip_prefix("each of ").unwrap_or(where_part);
    if let Some(refs) = counted_battlefield(counted_phrase, t)? {
        // O marcador é posto em CADA alvo escolhido, não repartido entre eles:
        // a contagem vai inteira em todo ramo.
        return Ok(one_per_position(refs, |target| Effect::AddCounters {
            target,
            kind: kind.clone(),
            count: count.clone(),
        }));
    }
    let target = parse_object_phrase(where_part, t)?;
    Ok(Effect::AddCounters { target, kind, count })
}

/// "target creature gets +2/+2 until end of turn" e "... gains flying until end of turn".
pub(super) fn pump(s: &str, t: &mut Targets) -> Parsed<Option<Effect>> {
    let distributed = distribute_each(s);
    let s: &str = distributed.as_deref().unwrap_or(s);
    if let Some((subject, rest)) = s.split_once(" gets ") {
        let Some((power, toughness, duration)) = parse_pt_bonus_with_duration(rest).transpose()?
        else {
            return Ok(None);
        };
        if let Some(effect) = spread_counted(subject, t, |target| Effect::ModifyPT {
            target,
            power: power.clone(),
            toughness: toughness.clone(),
            duration,
        })? {
            return Ok(Some(effect));
        }
        let target = parse_object_phrase(subject, t)?;
        return Ok(Some(Effect::ModifyPT { target, power, toughness, duration }));
    }
    for verb in [" gains ", " gain "] {
        if let Some((subject, rest)) = s.split_once(verb) {
            let Some((granted, duration)) = split_duration(rest) else {
                continue;
            };
            let Some(keywords) = parse_keyword_line(granted.trim()) else {
                continue;
            };
            if let Some(effect) = spread_counted(subject, t, |target| Effect::GrantKeywords {
                target,
                keywords: keywords.clone(),
                duration,
            })? {
                return Ok(Some(effect));
            }
            let target = parse_object_phrase(subject, t)?;
            return Ok(Some(Effect::GrantKeywords { target, keywords, duration }));
        }
    }
    plural_pt_bonus(s, t)
}

/// "creatures you control get +1/+1 until end of turn" — o bônus coletivo de
/// mágica, com o verbo concordado com o sujeito plural.
///
/// Chamada no **fim** de [`pump`], depois de `" gets "` e de `" gain "`, e a
/// ordem não é estilo: `" get "` é prefixo de `" gets "`, e tentado antes
/// cortaria "gets" ao meio e leria um "s" solto no lugar do bônus.
///
/// Era o padrão de bloqueio mais frequente que este arquivo respondia — 53
/// cartas do catálogo de 21/08/2026 paravam aqui —, e o IR já existia inteiro:
/// `Effect::ModifyPT` sobre `ObjRef::All` é o que `resolve` empurra em
/// `push_continuous`, o mesmo caminho do bônus de alvo único. Faltava só quem
/// lesse a frase.
///
/// Sintagma de sujeito fora do léxico volta como "não é comigo" em vez de erro,
/// e o coletor de alvos volta ao que era: `pump` não é o último reconhecedor da
/// tabela, e reprovar aqui roubaria a frase de quem vem depois.
fn plural_pt_bonus(s: &str, t: &mut Targets) -> Parsed<Option<Effect>> {
    let Some((subject, rest)) = s.split_once(" get ") else {
        return Ok(None);
    };
    let Some((power, toughness, duration)) = parse_pt_bonus_with_duration(rest).transpose()?
    else {
        return Ok(None);
    };
    let bonus_of = |target| Effect::ModifyPT {
        target,
        power: power.clone(),
        toughness: toughness.clone(),
        duration,
    };
    if let Some(effect) = spread_counted(subject, t, bonus_of)? {
        return Ok(Some(effect));
    }
    let mark = t.specs.len();
    match parse_object_phrase(subject, t) {
        Ok(target) => Ok(Some(bonus_of(target))),
        Err(_) => {
            t.specs.truncate(mark);
            Ok(None)
        }
    }
}

/// "up to two target creatures each get +2/+2" -> "up to two target creatures
/// gets +2/+2".
///
/// O "each" de sujeito plural só diz que o bônus vale para cada um em vez de
/// somado — e é isso que a sequência com um ramo por posição já faz. Trocar o
/// verbo pelo singular deixa o resto da regra intacto; um caminho paralelo
/// duplicaria o reconhecimento de bônus, de palavra-chave e de duração.
///
/// `None` = a frase não tem a forma distributiva, e nada é reescrito.
fn distribute_each(s: &str) -> Option<String> {
    for (distributive, singular) in [(" each get ", " gets "), (" each gain ", " gains ")] {
        if let Some((subject, rest)) = s.split_once(distributive) {
            return Some(format!("{subject}{singular}{rest}"));
        }
    }
    None
}

// ---------------------------------------------------------------------------
// Cemitério
// ---------------------------------------------------------------------------

/// Separa o sintagma do objeto da zona de onde ele sai, e devolve também o que
/// vem depois da zona (o destino).
///
/// "target creature card from your graveyard to your hand" vira
/// `("target creature card", Some(You), "to your hand")`.
fn split_graveyard_source(phrase: &str) -> Option<(&str, Option<PlayerRef>, &str)> {
    for (marker, owner) in
        [(" from your graveyard", Some(PlayerRef::You)), (" from a graveyard", None)]
    {
        if let Some((head, tail)) = phrase.split_once(marker) {
            return Some((head.trim(), owner, tail.trim()));
        }
    }
    None
}

/// Alvo que mora no cemitério.
///
/// O seletor é montado aqui em vez de sair de `parse_object_phrase` porque
/// aquele parser fixa `ZoneScope::Battlefield`: esta é a única posição do
/// compilador em que o alvo não está no campo.
fn graveyard_target(phrase: &str, owner: Option<PlayerRef>, t: &mut Targets) -> Parsed<ObjRef> {
    if phrase == "this card" || phrase == "~" {
        return Ok(ObjRef::SelfObject);
    }
    let Some(rest) = phrase.strip_prefix("target ") else {
        return Err(Unsupported::new(format!(
            "carta de cemitério '{}'",
            trim_for_reason(phrase)
        )));
    };
    let selector = Selector {
        zone: ZoneScope::Graveyard,
        filter: graveyard_filter(rest)?,
        owner_scope: owner,
        max: Some(1),
    };
    t.object(selector, phrase)
}

/// Filtro de um sintagma de cemitério: "creature card", "card",
/// "creature card with mana value 3 or less".
fn graveyard_filter(phrase: &str) -> Parsed<Filter> {
    let (head, qualifier) = match phrase.split_once(" with ") {
        Some((h, q)) => (h.trim(), Some(q.trim())),
        None => (phrase.trim(), None),
    };
    // Fora do campo o oráculo diz "card" onde o léxico de sintagma só conhece
    // nome de tipo; "permanent" é o substantivo que já significa `Filter::Any`.
    let noun = match head {
        "card" | "cards" => "permanent",
        other => other
            .strip_suffix(" cards")
            .or_else(|| other.strip_suffix(" card"))
            .ok_or_else(|| {
                Unsupported::new(format!("carta de cemitério '{}'", trim_for_reason(phrase)))
            })?,
    };
    let text = match qualifier {
        Some(q) => format!("{noun} with {q}"),
        None => noun.to_string(),
    };
    let parsed = parse_filter_phrase(&text)?;
    // "creature card you control" não existe no cemitério: quem restringe dono
    // ali é a própria zona, e um `owner` aqui seria sinal de frase mal lida.
    if parsed.owner.is_some() {
        return Err(Unsupported::new(format!(
            "carta de cemitério '{}'",
            trim_for_reason(phrase)
        )));
    }
    Ok(parsed.filter)
}

/// Para onde a carta de cemitério vai.
///
/// `owner_is_you` é o que separa "the battlefield" de "the battlefield under
/// your control": o motor sempre entrega o permanente a quem resolveu o efeito,
/// então destino sem dono explícito só é fiel quando o cemitério já era o seu.
fn graveyard_destination(target: ObjRef, owner_is_you: bool, dest: &str) -> Parsed<Effect> {
    if let Some(effect) = your_library_destination(&target, owner_is_you, dest) {
        return Ok(effect);
    }
    let effect = match dest {
        "your hand" if owner_is_you => Effect::ReturnToHand { target },
        "its owner's hand" | "their owner's hand" => Effect::ReturnToHand { target },
        "the battlefield" | "onto the battlefield" if owner_is_you => {
            Effect::ReturnFromGraveyardToBattlefield { target }
        }
        "onto the battlefield under your control" => {
            Effect::ReturnFromGraveyardToBattlefield { target }
        }
        "on the bottom of its owner's library" | "on the bottom of their owner's library" => {
            Effect::PutOnBottomOfLibrary { target }
        }
        "on top of its owner's library" => Effect::PutOnTopOfLibrary { target },
        other => {
            return Err(Unsupported::new(format!(
                "do cemitério para '{}'",
                trim_for_reason(other)
            )))
        }
    };
    Ok(effect)
}

/// O destino de cemitério aplicado a **cada** posição de um alvo contado.
///
/// O destino é lido uma vez por posição de propósito: é a mesma função e o
/// mesmo `dest`, então ou todas passam ou a primeira já reprova a frase — não
/// existe caminho em que metade das posições compile.
fn graveyard_positions(refs: Vec<ObjRef>, owner_is_you: bool, dest: &str) -> Parsed<Effect> {
    let mut steps = Vec::with_capacity(refs.len());
    for target in refs {
        steps.push(graveyard_destination(target, owner_is_you, dest)?);
    }
    match steps.len() {
        1 => steps.pop().ok_or_else(|| Unsupported::new("cemitério sem posição")),
        _ => Ok(Effect::Sequence(steps)),
    }
}

/// Destino escrito com "your library" em vez de "its owner's library".
///
/// Só vale quando o cemitério de origem já era o **seu**: aí a sua biblioteca e
/// a biblioteca do dono da carta são a mesma zona, e `PutOnTopOfLibrary` — que
/// move para a biblioteca do dono — é fiel. Sem essa guarda o texto estaria
/// falando de mover carta de outro jogador para a sua biblioteca, e nenhum
/// efeito do IR faz isso.
///
/// É a mesma distinção que `graveyard_destination` já fazia entre "the
/// battlefield" e "the battlefield under your control", agora do lado da
/// biblioteca. (21/08/2026)
fn your_library_destination(target: &ObjRef, owner_is_you: bool, dest: &str) -> Option<Effect> {
    if !owner_is_you {
        return None;
    }
    let effect = match dest {
        "on top of your library" => Effect::PutOnTopOfLibrary { target: target.clone() },
        "on the bottom of your library" => Effect::PutOnBottomOfLibrary { target: target.clone() },
        _ => return None,
    };
    Some(effect)
}

/// "return target creature card from your graveyard to your hand" e
/// "return this card from your graveyard to the battlefield".
pub(super) fn return_from_graveyard(s: &str, t: &mut Targets) -> Parsed<Option<Effect>> {
    let Some(rest) = s.strip_prefix("return ") else {
        return Ok(None);
    };
    let Some((subject, owner, tail)) = split_graveyard_source(rest) else {
        return Ok(None);
    };
    let Some(dest) = tail.strip_prefix("to ") else {
        return Err(Unsupported::new(format!(
            "do cemitério para '{}'",
            trim_for_reason(tail)
        )));
    };
    let owner_is_you = owner.is_some();
    if let Some(refs) = counted_graveyard(subject, &owner, t)? {
        return graveyard_positions(refs, owner_is_you, dest).map(Some);
    }
    let target = graveyard_target(subject, owner, t)?;
    graveyard_destination(target, owner_is_you, dest).map(Some)
}

/// "put target creature card from a graveyard onto the battlefield under your
/// control" e "put target card from a graveyard on the bottom of its owner's
/// library".
pub(super) fn put_from_graveyard(s: &str, t: &mut Targets) -> Parsed<Option<Effect>> {
    let Some(rest) = s.strip_prefix("put ") else {
        return Ok(None);
    };
    let Some((subject, owner, dest)) = split_graveyard_source(rest) else {
        return Ok(None);
    };
    let owner_is_you = owner.is_some();
    if let Some(refs) = counted_graveyard(subject, &owner, t)? {
        return graveyard_positions(refs, owner_is_you, dest).map(Some);
    }
    let target = graveyard_target(subject, owner, t)?;
    graveyard_destination(target, owner_is_you, dest).map(Some)
}

/// "It doesn't untap during its controller's next untap step" — a segunda frase
/// de "Tap target creature. ...".
///
/// "It" é o alvo escolhido pela frase anterior, e por isso o reconhecedor exige
/// que a habilidade tenha exatamente um alvo até aqui: sem essa guarda o índice
/// apontaria para um alvo que não existe.
/// "Regenerate ~", "Regenerate target creature", "Regenerate enchanted creature".
///
/// O escudo **é** o efeito inteiro: quem o gasta é a destruição (CR 701.15a) e a
/// SBA de dano letal, não esta frase. Por isso não há prevenção de dano nem
/// virar/remover do combate aqui — fazer isso agora aplicaria em cima da criatura
/// viva o que só deve acontecer quando ela fosse morrer.
pub(super) fn regenerate(s: &str, t: &mut Targets) -> Parsed<Option<Effect>> {
    let Some(phrase) = s.strip_prefix("regenerate ") else {
        return Ok(None);
    };
    // Aura e equipamento regeneram o hospedeiro (CR 301.5c), e o sintagma
    // "enchanted/equipped ..." não é seleção de campo de batalha: o objeto já
    // está determinado pelo anexo, então `parse_object_phrase` não serve.
    let target = if phrase.starts_with("enchanted ") || phrase.starts_with("equipped ") {
        ObjRef::Attached
    } else {
        parse_object_phrase(phrase, t)?
    };
    Ok(Some(Effect::RegenerationShield { target }))
}

pub(super) fn freeze(s: &str, t: &mut Targets) -> Parsed<Option<Effect>> {
    const PHRASES: [&str; 2] = [
        "it doesn't untap during its controller's next untap step",
        "that creature doesn't untap during its controller's next untap step",
    ];
    if !PHRASES.contains(&s) {
        return Ok(None);
    }
    if t.specs.len() != 1 {
        return Err(Unsupported::new("\"doesn't untap\" sem alvo anterior único"));
    }
    Ok(Some(Effect::Freeze { target: ObjRef::Target(0) }))
}

// ---------------------------------------------------------------------------
// Testes
// ---------------------------------------------------------------------------

/// Testes inline pelo mesmo motivo do módulo `effect`: a rodada que os escreveu
/// tinha quatro sessões editando o compilador em arquivos disjuntos, e duas
/// delas anexando no fim do mesmo `tests.rs` de 80 KB é conflito garantido para
/// quem integra. A porta continua sendo `compile_card`. (21/08/2026)
#[cfg(test)]
mod tests {
    // `unwrap`/`expect` em teste e idiomatico: o teste PRECISA explodir quando
    // a premissa falha. O atributo e interno ao modulo de teste, e nao do
    // arquivo, para o codigo de producao acima seguir coberto pelo lint.
    #![allow(clippy::unwrap_used, clippy::expect_used)]
    use mtg_core::ir::{Cost, Effect, Filter, ObjRef, TargetKind, Value};
    use mtg_core::mana::ManaSymbol;
    use mtg_core::types::CardType;

    use crate::scryfall::ScryfallCard;

    fn instant(name: &str, text: &str) -> ScryfallCard {
        instant_costed(name, "{1}{U}", text)
    }

    /// Como [`instant`], mas com custo de mana escolhido — necessário para
    /// "Counter target spell unless its controller pays {X}." (Clash of
    /// Wills, Mindswipe...): o `{X}` do preço só é pagável porque a MÁGICA
    /// tem `{X}` no próprio custo (CR 601.2b), e `instant`'s "{1}{U}" fixo
    /// não teria X nenhum a fixar.
    fn instant_costed(name: &str, mana_cost: &str, text: &str) -> ScryfallCard {
        ScryfallCard {
            oracle_id: Some("id".to_string()),
            name: Some(name.to_string()),
            mana_cost: Some(mana_cost.to_string()),
            type_line: Some("Instant".to_string()),
            oracle_text: Some(text.to_string()),
            rarity: Some("common".to_string()),
            set: Some("tst".to_string()),
            collector_number: Some("1".to_string()),
            layout: Some("normal".to_string()),
            games: Some(vec!["paper".to_string()]),
            ..Default::default()
        }
    }

    /// CR 118.5 — o preço vira `unless_pays`, que `resolve::counter_spell` já
    /// sabe oferecer ao controlador da mágica.
    #[test]
    fn counter_unless_pays_becomes_a_cost() {
        let out = super::super::compile_card(
            &instant("Runeboggle", "Counter target spell unless its controller pays {1}."),
            0,
        );
        assert!(out.playable, "{:?}", out.reason);
        assert_eq!(
            out.def.spell_effect,
            Some(Effect::CounterSpell {
                target: ObjRef::Target(0),
                unless_pays: Some(Cost::Mana(vec![ManaSymbol::Generic(1)])),
            })
        );
    }

    /// Clash of Wills de verdade: "{X}{U}", "Counter target spell unless its
    /// controller pays {X}." — a carta inteira, pelo compilador da porta da
    /// frente, não só `payable_price` isolada. Prova que o `{X}` do preço
    /// entra no catálogo como jogável e não é mais desviado para a segunda
    /// passada de `mtg-oracle`.
    #[test]
    fn counter_unless_pays_x_becomes_a_cost() {
        let out = super::super::compile_card(
            &instant_costed(
                "Clash of Wills",
                "{X}{U}",
                "Counter target spell unless its controller pays {X}.",
            ),
            0,
        );
        assert!(out.playable, "{:?}", out.reason);
        assert!(!out.second_pass, "a família {{X}} é da PRIMEIRA passada agora");
        assert_eq!(
            out.def.spell_effect,
            Some(Effect::CounterSpell {
                target: ObjRef::Target(0),
                unless_pays: Some(Cost::Mana(vec![ManaSymbol::X])),
            })
        );
    }

    /// `{X}` agora é aceito — `resolve::counter_spell` cobra com `ctx.x`, o
    /// mesmo X do lançamento da contramágica (24/08/2026, ver o comentário de
    /// `payable_price`). O que continua de fora é preço com contagem por
    /// dentro (nenhum `Value` a que amarrar) e preço alternativo ("A or B",
    /// sem `Cost::Or` no IR).
    #[test]
    fn counter_unless_pays_x_is_accepted() {
        assert_eq!(super::payable_price("{x}"), Some(Cost::Mana(vec![ManaSymbol::X])));
        assert_eq!(super::payable_price("{1} for each card in your graveyard"), None);
        assert_eq!(super::payable_price("{B} or {3}"), None);
        assert_eq!(
            super::payable_price("{2}"),
            Some(Cost::Mana(vec![ManaSymbol::Generic(2)]))
        );
    }

    /// Mundungu: "unless its controller pays {1} and 1 life" — mana e vida em
    /// partes separadas, `Cost::Composite` das duas.
    #[test]
    fn counter_unless_pays_mana_and_life() {
        assert_eq!(
            super::payable_price("{1} and 1 life"),
            Some(Cost::Composite(vec![
                Cost::Mana(vec![ManaSymbol::Generic(1)]),
                Cost::PayLife(Value::Const(1)),
            ]))
        );
    }

    /// O sintagma de mágica passa pelo léxico comum, e o motor casa o `Filter`
    /// contra objeto de pilha do mesmo jeito que contra permanente.
    #[test]
    fn counter_reads_the_spell_noun_group() {
        let out = super::super::compile_card(
            &instant("Annul", "Counter target artifact or enchantment spell."),
            0,
        );
        assert!(out.playable, "{:?}", out.reason);
        let expected = Filter::Or(vec![
            Filter::HasType(CardType::Artifact),
            Filter::HasType(CardType::Enchantment),
        ]);
        assert_eq!(out.def.spell_targets.len(), 1);
        assert_eq!(out.def.spell_targets[0].kind, TargetKind::SpellOnStack(expected));
    }

    /// "noncreature" é só adjetivo: sem a cabeça reposta o sintagma não tem
    /// substantivo e a forma que já compilava antes desta rodada regrediria.
    #[test]
    fn adjective_only_spell_phrase_still_compiles() {
        let out = super::super::compile_card(
            &instant("Izzet Charm", "Counter target noncreature spell."),
            0,
        );
        assert!(out.playable, "{:?}", out.reason);
        let TargetKind::SpellOnStack(filter) = &out.def.spell_targets[0].kind else {
            panic!("alvo deveria ser mágica na pilha");
        };
        assert!(
            format!("{filter:?}").contains("Creature"),
            "o filtro tem de negar criatura: {filter:?}"
        );
    }

    /// "up to two target creatures" reserva DUAS posições e o efeito referencia
    /// as duas. A posição que o jogador não escolher guarda
    /// `TargetChoice::EMPTY`, e `set_tapped` sai sem fazer nada nela.
    #[test]
    fn up_to_two_reserva_duas_posicoes() {
        let out = super::super::compile_card(
            &instant("Rede Dupla", "Tap up to two target creatures."),
            0,
        );
        assert!(out.playable, "{:?}", out.reason);
        assert_eq!(
            out.def.spell_effect,
            Some(Effect::Sequence(vec![
                Effect::Tap { target: ObjRef::Target(0) },
                Effect::Tap { target: ObjRef::Target(1) },
            ]))
        );
        assert_eq!(out.def.spell_targets.len(), 1, "é UM spec de duas posições");
        assert_eq!(out.def.spell_targets[0].min, 0);
        assert_eq!(out.def.spell_targets[0].max, 2);
    }

    /// "up to one" tem a mesma forma de IR de "target", só que opcional: uma
    /// posição, um efeito, sem `Sequence` de um elemento.
    #[test]
    fn up_to_one_e_alvo_opcional_sem_sequencia() {
        let out = super::super::compile_card(
            &instant("Toque Leve", "Destroy up to one target artifact."),
            0,
        );
        assert!(out.playable, "{:?}", out.reason);
        assert_eq!(
            out.def.spell_effect,
            Some(Effect::Destroy { target: ObjRef::Target(0), no_regeneration: false })
        );
        assert_eq!(out.def.spell_targets[0].min, 0);
        assert_eq!(out.def.spell_targets[0].max, 1);
    }

    /// A aritmética de posição é o que quebra em silêncio: o alvo da frase
    /// seguinte tem de pular as DUAS posições do "up to", não uma.
    #[test]
    fn alvo_seguinte_pula_as_posicoes_do_up_to() {
        let out = super::super::compile_card(
            &instant(
                "Recuo e Trava",
                "Return up to two target creatures to their owners' hands. Tap target land.",
            ),
            0,
        );
        assert!(out.playable, "{:?}", out.reason);
        // A sequência das POSIÇÕES fica aninhada dentro da sequência das
        // FRASES, e é assim mesmo: `resolve` desce em `Sequence` recursivo, e
        // achatar aqui misturaria dois níveis que dizem coisas diferentes.
        assert_eq!(
            out.def.spell_effect,
            Some(Effect::Sequence(vec![
                Effect::Sequence(vec![
                    Effect::ReturnToHand { target: ObjRef::Target(0) },
                    Effect::ReturnToHand { target: ObjRef::Target(1) },
                ]),
                Effect::Tap { target: ObjRef::Target(2) },
            ]))
        );
        assert_eq!(out.def.spell_targets.len(), 2);
    }

    /// "each get" distribui o bônus, não o soma — que é o que a sequência com
    /// um ramo por posição faz.
    #[test]
    fn each_get_distribui_o_bonus_por_posicao() {
        let out = super::super::compile_card(
            &instant("Fôlego Duplo", "Up to two target creatures each get +2/+2 until end of turn."),
            0,
        );
        assert!(out.playable, "{:?}", out.reason);
        let Some(Effect::Sequence(steps)) = &out.def.spell_effect else {
            panic!("esperava sequência: {:?}", out.def.spell_effect);
        };
        assert_eq!(steps.len(), 2);
        assert_eq!(out.def.spell_targets[0].max, 2);
    }

/// As três formas de faixa e as duas que têm de continuar reprovando.
    ///
    /// Asserção direta na função porque a faixa não aparece inteira pela porta
    /// da frente: quando `compile_card` reprova, `mod::oracle_second_pass`
    /// chama o compilador de `mtg-oracle`, e o teste mediria a decisão dele.
    #[test]
    fn faixa_de_alvo_contado_le_as_tres_formas() {
        let faixa = |p| super::split_counted(p).map(|c| (c.min, c.max, c.exclude_self, c.core));
        assert_eq!(faixa("up to two other target creatures"), Some((0, 2, true, "creatures")));
        assert_eq!(faixa("one or two target creatures"), Some((1, 2, false, "creatures")));
        assert_eq!(faixa("two target creatures"), Some((2, 2, false, "creatures")));
        // `TargetSpec::max` é número fixo gravado no catálogo: um X que só
        // existe no lançamento não cabe nele.
        assert_eq!(faixa("up to x target creatures"), None);
        assert_eq!(faixa("x target creatures"), None);
        assert_eq!(faixa("up to two creatures"), None, "sem 'target' não é alvo");
        // "target creature" tem dono em `parse_object_phrase`; um segundo
        // caminho para a mesma frase daria duas respostas possíveis para ela.
        assert_eq!(faixa("one target creature"), None);
    }

    /// "two target creatures" é faixa exata: o lançamento exige os dois.
    #[test]
    fn contagem_exata_exige_os_dois_alvos() {
        let out = super::super::compile_card(
            &instant("Poda Dupla", "Destroy two target creatures."),
            0,
        );
        assert!(out.playable, "{:?}", out.reason);
        assert_eq!(out.def.spell_targets.len(), 1);
        assert_eq!(out.def.spell_targets[0].min, 2);
        assert_eq!(out.def.spell_targets[0].max, 2);
        assert_eq!(
            out.def.spell_effect,
            Some(Effect::Sequence(vec![
                Effect::Destroy { target: ObjRef::Target(0), no_regeneration: false },
                Effect::Destroy { target: ObjRef::Target(1), no_regeneration: false },
            ]))
        );
    }

    /// "creatures you control get +1/+1 until end of turn": o bônus coletivo de
    /// mágica, que até 21/08/2026 não tinha reconhecedor nenhum apesar de o IR
    /// e o motor já executarem a forma.
    #[test]
    fn bonus_coletivo_com_verbo_no_plural() {
        let out = super::super::compile_card(
            &instant("Grito de Guerra", "Creatures you control get +2/+2 until end of turn."),
            0,
        );
        assert!(out.playable, "{:?}", out.reason);
        let Some(Effect::ModifyPT { target, power, toughness, duration }) = &out.def.spell_effect
        else {
            panic!("esperava bônus coletivo: {:?}", out.def.spell_effect);
        };
        assert!(matches!(target, ObjRef::All(_)), "o alvo é a coleção: {target:?}");
        assert_eq!(*power, Value::Const(2));
        assert_eq!(*toughness, Value::Const(2));
        assert_eq!(*duration, mtg_core::ir::Duration::EndOfTurn);
        assert!(out.def.spell_targets.is_empty(), "coleção não é alvo");
    }

    /// O bônus coletivo não pode roubar frase que não é bônus: sem duração e
    /// sem P/T, "you get {e}{e}" continua sendo de outro reconhecedor.
    #[test]
    fn get_sem_bonus_nao_e_roubado_pelo_plural() {
        let out = super::super::compile_card(&instant("Energia", "You get {E}{E}."), 0);
        assert!(!out.playable);
        assert!(
            !format!("{:?}", out.reason).contains("objeto"),
            "a frase não pode ser reprovada como sintagma de objeto: {:?}",
            out.reason
        );
    }

    /// "on top of your library" só é fiel quando o cemitério de origem já era o
    /// seu — aí a sua biblioteca e a do dono da carta são a mesma zona.
    #[test]
    fn topo_da_sua_biblioteca_vem_do_seu_cemiterio() {
        let out = super::super::compile_card(
            &instant(
                "Falso Luto",
                "Put target card from your graveyard on top of your library.",
            ),
            0,
        );
        assert!(out.playable, "{:?}", out.reason);
        assert_eq!(
            out.def.spell_effect,
            Some(Effect::PutOnTopOfLibrary { target: ObjRef::Target(0) })
        );

        // De um cemitério qualquer o destino "your library" moveria a carta de
        // outro jogador para a SUA biblioteca, e nenhum efeito do IR faz isso.
        let alheio = super::super::compile_card(
            &instant("Roubo", "Put target card from a graveyard on top of your library."),
            0,
        );
        assert!(!alheio.playable, "{:?}", alheio.def.spell_effect);
    }

    /// Alvo contado no cemitério: a zona é a do sintagma, não a do campo.
    #[test]
    fn up_to_no_cemiterio_usa_a_zona_certa() {
        let out = super::super::compile_card(
            &instant("Varredura", "Exile up to two target cards from a graveyard."),
            0,
        );
        assert!(out.playable, "{:?}", out.reason);
        assert_eq!(out.def.spell_targets.len(), 1);
        assert_eq!(out.def.spell_targets[0].max, 2);
        let TargetKind::Object(selector) = &out.def.spell_targets[0].kind else {
            panic!("alvo deveria ser objeto");
        };
        assert_eq!(selector.zone, mtg_core::ir::ZoneScope::Graveyard);
    }

    /// Preço em vida também é pagável pelo motor (`cast::can_pay_part`). A
    /// asserção direta vem junto porque a porta da frente sozinha não distingue
    /// esta função do compilador de `mtg-oracle` que a segunda passada chama.
    #[test]
    fn counter_unless_pays_life() {
        assert_eq!(super::payable_price("3 life"), Some(Cost::PayLife(Value::Const(3))));
        let out = super::super::compile_card(
            &instant("Teste de Vida", "Counter target spell unless its controller pays 3 life."),
            0,
        );
        assert!(out.playable, "{:?}", out.reason);
        assert_eq!(
            out.def.spell_effect,
            Some(Effect::CounterSpell {
                target: ObjRef::Target(0),
                unless_pays: Some(Cost::PayLife(Value::Const(3))),
            })
        );
    }

    /// Reverberate (catálogo real, medido em 24/08/2026): "Copy target instant
    /// or sorcery spell. You may choose new targets for the copy." — as duas
    /// frases têm de virar UMA `Effect::CopySpell` com o rider marcado, não
    /// duas efeitos em sequência. `resolve::copy_spell` (motor já existente)
    /// é quem executa; aqui só se prova que o parser entrega o IR certo.
    #[test]
    fn copiar_magica_com_rider_de_novo_alvo() {
        let out = super::super::compile_card(
            &instant(
                "Reverberate",
                "Copy target instant or sorcery spell. You may choose new targets for the copy.",
            ),
            0,
        );
        assert!(out.playable, "{:?}", out.reason);
        assert_eq!(
            out.def.spell_effect,
            Some(Effect::CopySpell {
                target: ObjRef::Target(0),
                count: Value::Const(1),
                may_choose_new_targets: true,
            })
        );
    }

    /// Gavony Silversmith, Reap What Is Sown, Thrive, Nissa's Judgment: o
    /// marcador (`AddCounters`) nunca tirava "each of" antes de chamar
    /// `counted_battlefield`, ao contrário de `effect::deal_to` — a mesma
    /// frase que já funcionava para dano ficava sem produtor aqui.
    /// `split_counted` só casa "up to "/"N "/"one or "; a frase inteira
    /// começa com "each of ", e sem o strip em `counter_effect` nunca
    /// alcançava essas três formas. (24/08/2026)
    #[test]
    fn each_of_up_to_n_target_creatures_puts_a_counter_on_every_chosen_one() {
        let out = super::super::compile_card(
            &instant(
                "Reap What Is Sown",
                "Put a +1/+1 counter on each of up to three target creatures.",
            ),
            0,
        );
        assert!(out.playable, "{:?}", out.reason);
        assert_eq!(out.def.spell_targets.len(), 1);
        assert_eq!(out.def.spell_targets[0].min, 0);
        assert_eq!(out.def.spell_targets[0].max, 3);
        assert_eq!(
            out.def.spell_effect,
            Some(Effect::Sequence(vec![
                Effect::AddCounters {
                    target: ObjRef::Target(0),
                    kind: mtg_core::types::CounterKind::PlusOnePlusOne,
                    count: Value::Const(1),
                },
                Effect::AddCounters {
                    target: ObjRef::Target(1),
                    kind: mtg_core::types::CounterKind::PlusOnePlusOne,
                    count: Value::Const(1),
                },
                Effect::AddCounters {
                    target: ObjRef::Target(2),
                    kind: mtg_core::types::CounterKind::PlusOnePlusOne,
                    count: Value::Const(1),
                },
            ]))
        );
    }

    /// "target creature" sozinho (sem "each of") não pode virar `Sequence` de
    /// um elemento — continua sendo o `AddCounters` direto de sempre. Prova
    /// que o strip de "each of " não muda a forma comum, que não tem o
    /// prefixo.
    #[test]
    fn single_target_counter_placement_is_unaffected() {
        let out = super::super::compile_card(
            &instant("Bear's Companion", "Put a +1/+1 counter on target creature."),
            0,
        );
        assert!(out.playable, "{:?}", out.reason);
        assert_eq!(
            out.def.spell_effect,
            Some(Effect::AddCounters {
                target: ObjRef::Target(0),
                kind: mtg_core::types::CounterKind::PlusOnePlusOne,
                count: Value::Const(1),
            })
        );
    }
}
