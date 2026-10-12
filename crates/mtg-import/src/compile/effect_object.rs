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

use mtg_core::ir::{
    CopyModifiers, Cost, Duration, Effect, Filter, ObjRef, PlayerRef, Selector, TokenSpec, Value,
    ZoneScope,
};
use mtg_core::types::{CardType, TypeLine};

use crate::parse::{parse_mana_cost, parse_word_number, Parsed, Unsupported};

use super::amount::{parse_amount, parse_pt_bonus_with_duration, parse_whole_pt_bonus, signed};
use super::counters::counter_kind;
use super::keyword::parse_keyword_line;
use super::registry;
use super::selector::{
    is_permanent_card_head, parse_filter_phrase, parse_object_phrase, parse_selector_phrase,
    permanent_card_filter, resolve_trigger_anaphora,
};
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

/// "When this Equipment enters, attach it to target creature you control."
/// (Maul of the Skyclaves e toda a família de Equipment com flash/"living
/// weapon", catálogo real) — CR 704.5n cobre o lado do motor (desanexa
/// sozinho quando o alvo deixa de ser legal, `sba.rs`); aqui só faltava a
/// ORDEM de anexar.
///
/// O lado do equipamento é sempre uma referência a SI MESMO — "it" (retomando
/// o objeto do próprio gatilho de entrada, `ObjRef::TriggerObject`, já
/// resolvido por `resolve_anaphora`/`resolve_trigger_anaphora` em
/// `selector.rs`) ou `~` explícito. Restringir aos dois em vez de um
/// `split_once(" to ")` genérico é o que evita que "attach up to one target
/// Equipment you control to it" (Stoneforge-like, sujeito é o EQUIPAMENTO
/// contado, não "it"/"~") caia aqui e corte a frase no " to " errado — "up
/// to" já contém " to " no meio. Essa família fica de fora de propósito,
/// reprovando pelo motivo de sempre. (28/08/2026)
pub(super) fn attach(s: &str, t: &mut Targets) -> Parsed<Option<Effect>> {
    let Some(rest) = s.strip_prefix("attach ") else {
        return Ok(None);
    };
    let (equip_word, target_phrase) = if let Some(rest) = rest.strip_prefix("it to ") {
        ("it", rest)
    } else if let Some(rest) = rest.strip_prefix("~ to ") {
        ("~", rest)
    } else {
        return Ok(None);
    };
    let equipment = parse_object_phrase(equip_word, t)?;
    // "attach it to up to one target creature you control": o alvo pode ser
    // contado (aqui sempre opcional, "up to one") — a mesma faixa que
    // `destroy`/`tap` já leem.
    if let Some(effect) = spread_counted(target_phrase, t, {
        let equipment = equipment.clone();
        move |target| Effect::AttachTo { equipment: equipment.clone(), target }
    })? {
        return Ok(Some(effect));
    }
    let target = parse_object_phrase(target_phrase, t)?;
    Ok(Some(Effect::AttachTo { equipment, target }))
}

/// "Sacrifice it." / "Sacrifice ~ unless ..." (por dentro do `main` que
/// `effect::unless_pays` recompila) — pronome de objeto na posição de
/// sacrifício.
///
/// Regra de despacho, não de família: mora aqui (não em `effect_player.rs`,
/// onde vive o resto do vocabulário de "sacrifice") e entra em
/// `registry::SENTENCE_RULES` ANTES de `effect_player::parse_player_sentence`
/// de propósito. Aquela função trata tudo depois de "sacrifice " como FILTRO
/// de escolha ("sacrifice a creature", "sacrifice two lands" — a família
/// comum, muito maior que esta) e propaga `Err` de
/// `parse_filter_phrase("it")?` assim que o sintagma é um pronome, abortando
/// a habilidade inteira antes de qualquer reconhecedor de objeto ter a chance
/// (Tar Pit Warrior, Rotting Giant — texto real, 29/08/2026).
///
/// Só desvia pronome de objeto ("it"/"him"/"her"/"he"/"she") — nunca um
/// substantivo, que continua caindo para a família comum via `Ok(None)`. CR
/// 701.20a: quem sacrifica é o CONTROLADOR DO OBJETO já identificado, nunca
/// quem controla o efeito; por isso o IR é `Effect::SacrificeObject
/// { target }`, resolvido pela MESMA anáfora (`parse_object_phrase`) que
/// "destroy it"/"exile it" já usam logo abaixo — não um `ObjRef::TriggerObject`
/// fixo, que seria infiel sempre que o gatilho não for sobre a própria fonte
/// ("Whenever a creature dies, sacrifice it" aponta para quem morreu, não
/// para a fonte).
pub(super) fn sacrifice_object(s: &str, t: &mut Targets) -> Parsed<Option<Effect>> {
    for verb in ["sacrifice ", "sacrifices "] {
        let Some(rest) = s.strip_prefix(verb) else { continue };
        if !is_sacrifice_pronoun(rest) {
            return Ok(None);
        }
        let target = parse_object_phrase(rest, t)?;
        return Ok(Some(Effect::SacrificeObject { target }));
    }
    Ok(None)
}

/// "it"/"him"/"her"/"he"/"she" — mesmo léxico de `selector::is_it_pronoun`
/// (privado àquele arquivo), duplicado aqui porque é a única checagem que
/// este arquivo precisa dele: filtra ANTES de chamar `parse_object_phrase`,
/// para não roubar "sacrifice a creature" (substantivo, não pronome) da
/// família comum em `effect_player::sacrifice`.
fn is_sacrifice_pronoun(phrase: &str) -> bool {
    matches!(phrase, "it" | "him" | "her" | "he" | "she")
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

/// Sufixo de "exile ... until this creature leaves the battlefield"
/// (Banisher Priest e toda a família — CR 610.2 é o "exílio-empréstimo"
/// clássico do bloco). Por esta altura da compilação a autorreferência já virou
/// `~` (`text::substitute_name` roda antes de qualquer reconhecedor), e é por
/// isso que o nome próprio ("until Auron leaves the battlefield") e a forma
/// genérica ("until this enchantment leaves the battlefield", "until this
/// Vehicle leaves the battlefield") chegam aqui na MESMA string: não há por
/// que reconhecer os dois separadamente.
///
/// Só a FONTE conta. "until target enchantment you control leaves the
/// battlefield" fala de outro permanente, não de quem lançou o efeito, e
/// `Effect::Exile::until_source_leaves` não tem como expressar isso — essa
/// frase precisa continuar caindo no caminho de sempre e reprovando pelo
/// motivo de sempre, em vez de mentir que virou "fonte".
const UNTIL_SOURCE_LEAVES_SUFFIX: &str = " until ~ leaves the battlefield";

/// Separa o sufixo de duração do resto da frase de exílio, se ele estiver lá.
///
/// `Effect::Exile::until_source_leaves` já existe no IR e o motor já o lê
/// (`engine/resolve.rs::resolve` trata o caso como limitação conhecida e
/// registra isso no log de partida em vez de fingir que devolveu o objeto) —
/// o compilador só precisava reconhecer quando a carta pede exatamente isto,
/// em vez de mandar a frase inteira (com o "until" e tudo) para
/// `parse_object_phrase`, que não sabe o que fazer com um sufixo de duração no
/// meio do sintagma de dono.
fn strip_until_source_leaves(phrase: &str) -> (&str, bool) {
    match phrase.strip_suffix(UNTIL_SOURCE_LEAVES_SUFFIX) {
        Some(head) => (head, true),
        None => (phrase, false),
    }
}

pub(super) fn exile(s: &str, t: &mut Targets) -> Parsed<Option<Effect>> {
    let Some(rest) = s.strip_prefix("exile ") else {
        return Ok(None);
    };
    let (rest, until_source_leaves) = strip_until_source_leaves(rest);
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
                until_source_leaves,
            })));
        }
        let target = graveyard_target(subject, owner, t)?;
        return Ok(Some(Effect::Exile { target, until_source_leaves }));
    }
    if let Some(effect) =
        spread_counted(rest, t, |target| Effect::Exile { target, until_source_leaves })?
    {
        return Ok(Some(effect));
    }
    let target = parse_object_phrase(rest, t)?;
    Ok(Some(Effect::Exile { target, until_source_leaves }))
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

/// "When enchanted creature dies, return that card to the battlefield under
/// your control[, with a KIND counter on it]." (False Demise, Minion's
/// Return, Fool's Demise, Unhallowed Pact, Unholy Indenture — a família de
/// Auras de reanimação, catálogo real, 29/08/2026).
///
/// Não passa por `split_graveyard_source`: não existe cláusula "from a/your
/// graveyard" nenhuma aqui — o sujeito já É o objeto do próprio gatilho de
/// morte. `Effect::ReturnFromGraveyardToBattlefield` (`engine/resolve.rs`) só
/// move o que ainda está no cemitério, então apontar direto para o objeto do
/// gatilho é seguro sem passar pela zona explicitamente.
///
/// "that card" não casa a anáfora genérica de `parse_object_phrase`:
/// `matches_antecedent` (selector.rs) exige que a descrição do antecedente
/// CONTENHA a palavra do sintagma, e a descrição de um gatilho de morte
/// termina sempre em "permanent" (o TIPO do que morreu, ex. "creature
/// permanent") — nunca em "card", mesmo a criatura tendo virado carta de
/// cemitério pela regra (CR 400.7). "it" não tem esse problema porque
/// `matches_antecedent` casa "it" incondicionalmente; por isso o mesmo
/// `resolve_trigger_anaphora("it")` é reaproveitado aqui só para CONFIRMAR que
/// existe um antecedente de gatilho vivo — sem inventar um objeto quando não
/// há gatilho nenhum por trás.
///
/// Só "under YOUR control" entra: o motor sempre atribui o controlador do
/// EFEITO (`ctx.controller`) a quem reanima, e não tem como devolver para o
/// DONO quando os dois divergem — a mesma exclusão deliberada que
/// `graveyard_destination` já faz para "under its owner's control" (ver nota
/// ali). É por isso que Salvation Swan, Luminous Broodmoth e toda a família
/// "under its owner's control" continuam fora: reconhecer a frase e devolver
/// para o controlador errado seria pior do que reprovar. Condicional
/// ("... if it's a Samurai card", Oathkeeper) também fica de fora:
/// `ReturnFromGraveyardToBattlefield` não tem ramo condicional.
const RETURN_UNDER_YOUR_CONTROL: &str = " to the battlefield under your control";

// `_t`: a assinatura de `SentenceRule` exige o coletor de alvos, mas esta regra
// nao empurra alvo nenhum — o objeto vem de `ObjRef::TriggerObject`, a criatura
// que a Aura encantava e que acabou de morrer.
pub(super) fn return_dies_to_battlefield(s: &str, _t: &mut Targets) -> Parsed<Option<Effect>> {
    let Some(rest) = s.strip_prefix("return ") else {
        return Ok(None);
    };
    let Some((subject, tail)) = rest.split_once(RETURN_UNDER_YOUR_CONTROL) else {
        return Ok(None);
    };
    if subject != "it" && subject != "that card" {
        return Ok(None);
    }
    let Some(target) = resolve_trigger_anaphora("it") else {
        return Ok(None);
    };
    let restore = Effect::ReturnFromGraveyardToBattlefield { target: target.clone() };
    if tail.is_empty() {
        return Ok(Some(restore));
    }
    // "with a +1/+1 counter on it" — o único rider que a amostra real mostrou
    // junto desta frase. Qualquer outra cauda reprova pelo motivo de sempre em
    // vez de mentir que a carta não tem rider nenhum.
    let counter_word = tail
        .strip_prefix(" with a ")
        .or_else(|| tail.strip_prefix(" with an "))
        .and_then(|r| r.strip_suffix(" counter on it"));
    let Some(kind_word) = counter_word else {
        return Err(Unsupported::new(format!(
            "volta ao campo com '{}'",
            trim_for_reason(tail)
        )));
    };
    let kind = counter_kind(kind_word)
        .ok_or_else(|| Unsupported::new(format!("marcador '{kind_word}'")))?;
    Ok(Some(Effect::Sequence(vec![
        restore,
        Effect::AddCounters { target, kind, count: Value::Const(1) },
    ])))
}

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
    // `keywords` cobre "with flying and vigilance" (lista de palavras-chave);
    // `granted_abilities` cobre "with "<habilidade citada>"" e "with flying
    // and "<habilidade citada>"" (as duas somadas na mesma cauda) — `TokenSpec`
    // tem os dois campos e o resto da função não precisa saber qual forma o
    // texto usou.
    let (keywords, granted_abilities) = if tail.is_empty() {
        (Vec::new(), Vec::new())
    } else if let Some(list) = tail.strip_prefix("with ") {
        if let Some(parsed) = token_body::parse_quoted_ability(list) {
            let abilities = parsed
                .map_err(|_| Unsupported::new(format!("ficha com '{}'", trim_for_reason(tail))))?;
            (Vec::new(), abilities)
        } else if let Some(k) = parse_keyword_line(list) {
            (k, Vec::new())
        } else if let Some((k, parsed)) = token_body::parse_keyword_and_quoted_ability(list) {
            let abilities = parsed
                .map_err(|_| Unsupported::new(format!("ficha com '{}'", trim_for_reason(tail))))?;
            (k, abilities)
        } else {
            return Err(Unsupported::new(format!("ficha com '{}'", trim_for_reason(tail))));
        }
    } else {
        return Err(Unsupported::new(format!("ficha '{}'", trim_for_reason(tail))));
    };

    let Some(body) = head.strip_suffix(" creature") else {
        if let Some(mut spec) = token_body::predefined(head) {
            // Palavra-chave/habilidade escrita na carta SOMA ao corpo
            // predefinido em vez de substituí-lo — o corpo das regras
            // continua valendo (Treasure sacrificável continua podendo
            // ganhar, por exemplo, uma habilidade extra impressa na carta que
            // o criou).
            spec.keywords = keywords;
            spec.abilities.extend(granted_abilities);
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
    let mut types = Vec::new();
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
        // "Thopter artifact creature token": "artifact" é TIPO de carta, não
        // subtipo. Tratá-lo como subtipo gravava a ficha como Creature "Thopter
        // Artifact", e na mesa ela não era artefato (nada de Affinity, metalcraft,
        // destruir artefato). A ordem do oráculo é a do tipo composto; "creature"
        // já saiu da cabeça e entra por último.
        if let Some(t) = token_card_type(word) {
            types.push(t);
            continue;
        }
        // "assembly-worker" é o subtipo "Assembly-Worker": cada lado do hífen
        // leva maiúscula, senão a ficha nasce com um subtipo que não existe.
        subtypes.push(word.split('-').map(capitalize).collect::<Vec<_>>().join("-"));
    }
    types.push(CardType::Creature);

    let name = if subtypes.is_empty() { "Token".to_string() } else { subtypes.join(" ") };
    let type_line = TypeLine { supertypes: Vec::new(), types, subtypes };
    Ok(Some(Effect::CreateToken {
        spec: TokenSpec {
            name,
            type_line,
            colors,
            power: p,
            toughness: q,
            keywords,
            abilities: granted_abilities,
            ..Default::default()
        },
        count: Value::Const(count),
        controller: PlayerRef::You,
    }))
}

/// Tipos de carta que o oráculo escreve ANTES de "creature" na ficha
/// ("artifact creature", "enchantment creature", "land creature").
fn token_card_type(word: &str) -> Option<CardType> {
    match word {
        "artifact" => Some(CardType::Artifact),
        "enchantment" => Some(CardType::Enchantment),
        "land" => Some(CardType::Land),
        _ => None,
    }
}

/// "create a token that's a copy of ~/target creature you control/it/that
/// creature/...[, except <mods>]" (CR 707.2).
///
/// O sintagma de origem é OBJETO de efeito como qualquer outro — o mesmo
/// `spread_counted`/`parse_object_phrase` que `destroy`/`exile`/`tap` usam.
/// É esse compartilhamento, não vocabulário novo, que já cobre "target
/// creature you control", "another target X", "up to one target X", a
/// anáfora inteira ("it"/"that creature"/"that card"/"that permanent" —
/// `resolve_anaphora`/`matches_antecedent` em `selector.rs`), "~"/"this
/// creature" (fonte) e "enchanted creature" (`ObjRef::Attached`): são a MESMA
/// posição sintática de sempre, só que como origem de cópia em vez de vítima
/// de destruição.
///
/// `, except ...` é a única parte nova de vocabulário, e é deliberadamente
/// uma gramática FECHADA — ver [`parse_copy_modifiers`] para o que cabe.
/// Combinação fora dela (renomear a ficha, herdar lealdade inicial, colar
/// habilidade nova por texto livre, "with menace" solto, lista de três
/// cláusulas por vírgula) reprova com motivo específico em vez de cair no
/// genérico "frase não reconhecida": a carta já foi identificada como desta
/// família, só a exceção que não coube.
pub(super) fn create_token_copy(s: &str, t: &mut Targets) -> Parsed<Option<Effect>> {
    // "you create a token that's a copy of ..." (Supplant Form, Elminster's
    // Simulacrum) tem sujeito explícito onde a maioria das cartas desta
    // família não tem — e "você" é o único sujeito que este reconhecedor
    // aceita: `effect_player::parse_player_sentence` já resolve "you " para
    // `PlayerRef::You` e tenta `PLAYER_RULES` primeiro, mas nenhuma entrada
    // de lá casa "create" (comentário em `effect_player.rs`, junto do mesmo
    // desvio para "create"/"creates"), então a frase chega aqui intacta, COM
    // o "you " ainda colado — sem tirar esse prefixo também a frase reprova
    // pelo motivo genérico mesmo sendo, em tudo mais, exatamente esta forma.
    let rest = s
        .strip_prefix("create a token that's a copy of ")
        .or_else(|| s.strip_prefix("you create a token that's a copy of "));
    let Some(rest) = rest else {
        return Ok(None);
    };
    let (source_phrase, modifiers) = match rest.split_once(", except ") {
        Some((head, tail)) => {
            let mods = parse_copy_modifiers(tail).ok_or_else(|| {
                Unsupported::new(format!("cópia 'exceto {}'", trim_for_reason(tail)))
            })?;
            (head, mods)
        }
        None => (rest, CopyModifiers::default()),
    };
    if let Some(effect) = spread_counted(source_phrase, t, |target| Effect::CreateTokenCopy {
        source: target,
        controller: PlayerRef::You,
        modifiers: modifiers.clone(),
    })? {
        return Ok(Some(effect));
    }
    let source = parse_object_phrase(source_phrase, t)?;
    Ok(Some(Effect::CreateTokenCopy { source, controller: PlayerRef::You, modifiers }))
}

/// A gramática de "except ..." que [`create_token_copy`] aceita.
///
/// Sozinha ou em combinação de EXATAMENTE DUAS cláusulas por um único
/// `split_once(" and ")` — o catálogo real só combina "não é lendária" com
/// "vira tipo/subtipo novo" (Ember Island Production, Shaun, Loki, Ratadrabik
/// of Urborg, Nightmare Shepherd, The Cloning of Shredder — texto real,
/// 30/08/2026), nunca três. Uma vírgula dentro da cláusula (lista de três:
/// Haunting Imitation, Soul Separator) ou um "and" a mais escondido dentro de
/// texto de habilidade nova entre aspas (Progenitor Mimic, Hofri Ghostforge,
/// Kindle the Inner Flame) não casam UM ÚNICO padrão de
/// [`parse_single_copy_clause`] e por isso reprovam inteiras — de propósito:
/// aceitar a metade que coube imprimiria uma ficha mais fraca do que a carta
/// promete, e regra 2 deste time proíbe exatamente isso.
fn parse_copy_modifiers(clause: &str) -> Option<CopyModifiers> {
    let clause = clause.trim();
    if let Some(m) = parse_single_copy_clause(clause) {
        return Some(m);
    }
    let (first, second) = clause.split_once(" and ")?;
    let mut merged = parse_single_copy_clause(first.trim())?;
    let second = parse_single_copy_clause(second.trim())?;
    merge_copy_modifiers(&mut merged, second);
    Some(merged)
}

/// Combina duas cláusulas já reconhecidas. Nenhuma carta real repete o mesmo
/// campo nas duas metades — em colisão a segunda cláusula vence, que é a
/// ordem de leitura do oráculo.
fn merge_copy_modifiers(into: &mut CopyModifiers, from: CopyModifiers) {
    into.not_legendary |= from.not_legendary;
    into.add_types.types.extend(from.add_types.types);
    into.add_types.subtypes.extend(from.add_types.subtypes);
    if from.set_pt.is_some() {
        into.set_pt = from.set_pt;
    }
    if from.set_colors.is_some() {
        into.set_colors = from.set_colors;
    }
    into.add_keywords.extend(from.add_keywords);
}

/// Grafias de "não é lendária" que o catálogo real usa — CR 707.2a: sem esta
/// exceção uma cópia herda o supertipo Lendário do original igual a qualquer
/// outra característica copiável, e boa parte destas cartas conta com o
/// contrário para não perder a nova para a regra de lendária (CR 704.5j).
const NOT_LEGENDARY_CLAUSES: [&str; 5] = [
    "it isn't legendary",
    "it's not legendary",
    "it is not legendary",
    "the token isn't legendary",
    "the copy isn't legendary",
];

/// Uma cláusula de "except" isolada (sem "and"). Ver [`parse_copy_modifiers`]
/// para como duas se combinam.
fn parse_single_copy_clause(clause: &str) -> Option<CopyModifiers> {
    if NOT_LEGENDARY_CLAUSES.contains(&clause) {
        return Some(CopyModifiers { not_legendary: true, ..Default::default() });
    }
    for prefix in ["it has ", "it gains "] {
        if let Some(rest) = clause.strip_prefix(prefix) {
            let keywords = parse_keyword_line(rest)?;
            return Some(CopyModifiers { add_keywords: keywords, ..Default::default() });
        }
    }
    if let Some(descriptor) = strip_copy_descriptor_clause(clause) {
        return parse_copy_descriptor(descriptor);
    }
    // "it's 1/1" sozinho — só depois do ramo acima, que já capturou toda
    // forma com "a"/"an" e sufixo "in addition to its other types". Sem essa
    // ordem "it's a 1/1 green frog" (sem "in addition", reprovado de
    // propósito — ver o comentário de `strip_copy_descriptor_clause`) cairia
    // aqui e o "a 1" quebraria o `split_once('/')` em lixo, não em recusa.
    let pt = clause.strip_prefix("it's ")?;
    let (p, q) = pt.split_once('/').and_then(|(a, b)| Some((signed(a)?, signed(b)?)))?;
    Some(CopyModifiers { set_pt: Some((p, q)), ..Default::default() })
}

/// Prefixo+sufixo de "it's a/an <descritor> in addition to its other
/// [colors and ]types" — a única forma de "vira tipo/subtipo" que soma em vez
/// de substituir (CR 613.1 camada 4), e por isso a única aceita: sem "in
/// addition" o oráculo está te dizendo que o tipo INTEIRO troca (Croaking
/// Counterpart, Preston, Sauron, The Scarab God — texto real, 30/08/2026), o
/// que este IR não expressa, e reprovar é mais correto que uma ficha que
/// promete "além dos outros tipos" e na verdade os substitui.
const DESCRIPTOR_PREFIXES: [&str; 4] = ["it's a ", "it's an ", "is a ", "is an "];
const DESCRIPTOR_SUFFIXES: [&str; 2] =
    [" in addition to its other types", " in addition to its other colors and types"];

fn strip_copy_descriptor_clause(clause: &str) -> Option<&str> {
    let body = DESCRIPTOR_PREFIXES.iter().find_map(|p| clause.strip_prefix(p))?;
    DESCRIPTOR_SUFFIXES.iter().find_map(|suf| body.strip_suffix(suf))
}

/// O que sobra depois de tirar prefixo e sufixo de
/// [`strip_copy_descriptor_clause`]: "[<P>/<T>] [<cor>...]
/// <subtipo|artifact|creature>..." — "4/4 hero", "synth artifact creature",
/// "0/0 fractal creature", "2/2 black zombie", "artifact", "spirit".
///
/// Cor SUBSTITUI (nunca soma) mesmo dentro do "in addition to its other
/// TYPES": o oráculo fala de cor como característica do resultado ("black
/// Zombie"), não como bônus por cima — a mesma leitura que já vale para
/// `set_pt`.
fn parse_copy_descriptor(body: &str) -> Option<CopyModifiers> {
    let mut words = body.split_whitespace().peekable();
    let mut pt = None;
    if let Some(&first) = words.peek() {
        if let Some(parsed) =
            first.split_once('/').and_then(|(a, b)| Some((signed(a)?, signed(b)?)))
        {
            pt = Some(parsed);
            words.next();
        }
    }
    let mut colors = Vec::new();
    let mut types = Vec::new();
    let mut subtypes = Vec::new();
    for word in words {
        if let Some(c) = color_by_name(word) {
            colors.push(c);
            continue;
        }
        match word {
            "creature" => {}
            "artifact" => types.push(CardType::Artifact),
            "enchantment" => types.push(CardType::Enchantment),
            "land" => types.push(CardType::Land),
            "planeswalker" => types.push(CardType::Planeswalker),
            "battle" => types.push(CardType::Battle),
            _ => subtypes.push(capitalize(word)),
        }
    }
    if pt.is_none() && colors.is_empty() && types.is_empty() && subtypes.is_empty() {
        return None;
    }
    Some(CopyModifiers {
        add_types: TypeLine { supertypes: Vec::new(), types, subtypes },
        set_pt: pt,
        set_colors: (!colors.is_empty()).then_some(colors),
        ..Default::default()
    })
}

/// "Investigate." (CR 701.42) — sempre um Clue, corpo fixado pelas regras.
///
/// Vive aqui e não em `token_body` porque o verbo não tem sintagma de objeto
/// nenhum para descascar — é a mesma família de `create_token`, só que sem
/// "create a ... token" na frase; o corpo continua vindo de
/// [`token_body::predefined`], a mesma fonte que "create a Clue token" usa,
/// então as duas formas nunca podem divergir no que o Clue faz.
///
/// Só as formas de CONTAGEM FIXA fecham: "investigate that many times"
/// (Piper Wright) e "investigate once for each ..." (Sophina) contam algo que
/// só o EVENTO do gatilho sabe (dano causado, criaturas atacando), e nenhum
/// `Value` do IR alcança isso fora de uma resolução anterior na mesma
/// habilidade — ficam de fora por `Ok(None)`, reprovando pelo motivo comum de
/// frase não reconhecida.
pub(super) fn investigate(s: &str, _t: &mut Targets) -> Parsed<Option<Effect>> {
    let count = if s == "investigate" {
        Value::Const(1)
    } else if s == "investigate twice" {
        Value::Const(2)
    } else if s == "investigate x times" {
        Value::X
    } else if let Some(word) = s.strip_prefix("investigate ").and_then(|r| r.strip_suffix(" times"))
    {
        match parse_word_number(word) {
            Some(n) => Value::Const(n),
            None => return Ok(None),
        }
    } else {
        return Ok(None);
    };
    let Some(spec) = token_body::predefined("clue") else {
        return Ok(None);
    };
    Ok(Some(Effect::CreateToken { spec, count, controller: PlayerRef::You }))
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
    // `counters::counter_kind` é o léxico CURADO — só marcador que o motor
    // executa (+1/+1, -1/-1, stun) mais os de contabilidade pura, que não
    // mudam regra nenhuma sozinhos. O `other => Named(other)` que vivia aqui
    // era um salvo-conduto: "stun" e "shield" caíam nele e viravam
    // `Named("stun")`/`Named("shield")` — nomes que `engine/turn.rs` (o
    // desvirar, que só testa `CounterKind::Stun`) e o resto do motor NUNCA
    // leem. A carta compilava jogável e o marcador não fazia nada na mesa —
    // Cryogen Relic, Procrastinate, Fractal Mascot e Stall Out, catálogo real,
    // já estavam assim ANTES desta correção. Marcador de palavra-chave
    // (Solphim, Mayhem Dominus: "indestructible counter") é a mesma armadilha
    // do lado do dano e fica de fora pelo mesmo motivo — reprovar aqui é
    // honesto; o motor nunca soube conceder indestrutível por marcador.
    let kind = counter_kind(kind_word)
        .ok_or_else(|| Unsupported::new(format!("marcador '{kind_word}'")))?;
    let mut count = parse_amount(count_word)?;
    // "put a +1/+1 counter on this creature for each permanent destroyed
    // this way" (Bane of Progress, Whiptongue Hydra) e "... on ~ for each
    // other Squirrel and/or Food you control" (Honored Dreyleader): a
    // cláusula de contagem gruda no ALVO do marcador, não no número da
    // frente — a mesma composição de `effect::damage` (ver
    // `amount::strip_trailing_for_each`), só que aqui a vítima é quem RECEBE
    // o marcador em vez de quem recebe o dano. Sem isto "this creature for
    // each permanent destroyed this way" ia inteiro para `parse_object_phrase`
    // como sintagma de alvo, e reprovava tentando ler "for each..." como
    // parte do objeto. (29/08/2026)
    let mut where_part = where_part;
    if let Some((head, extra)) = super::amount::strip_trailing_for_each(where_part) {
        let extra = extra?;
        count = match count {
            Value::Const(1) => extra,
            other => Value::Mul(Box::new(other), Box::new(extra)),
        };
        where_part = head;
    } else if let Some((head, phrase)) = super::amount::strip_trailing_where_x_is(where_part) {
        // Mesmo par de `effect::damage`: só substitui quando o número da
        // frente era EXATAMENTE "x" sozinho.
        if count != Value::X {
            return Err(Unsupported::new(format!("quantidade '{count_word}'")));
        }
        count = parse_amount(phrase)?;
        where_part = head;
    }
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

/// "target creature gets +2/+0 and gains intimidate until end of turn" e a
/// forma de MASSA "creatures you control get +1/+1 and gain vigilance until
/// end of turn" — o oráculo escreve a duração UMA vez só, no fim da frase
/// inteira, e ela vale para as duas cláusulas. 303 cartas do catálogo de
/// 28/08/2026 têm a forma singular; `pump` sozinho não serve porque `" gets "`
/// casa primeiro e `parse_pt_bonus_with_duration` reprova a cauda "e ganha X"
/// que sobra depois do bônus — a frase inteira caía como `Ok(None)` sem chegar
/// a tentar o ramo de palavra-chave.
///
/// A forma no PLURAL ("get"/"gain") tinha um bloqueio pior que `Ok(None)`: sem
/// reconhecedor próprio, ela caía no laço de `" gains "`/`" gain "` de `pump`,
/// que cortava a frase no primeiro "gain" e sobrava "creatures you control get
/// +1/+1 and" como sujeito — `parse_object_phrase` reprovava esse lixo com
/// `?`, e o `?` propagava o erro pra fora de `pump` inteiro. A carta reprovava
/// com o motivo "objeto '...'", como se o sujeito fosse a frase mal cortada, e
/// nunca chegava a `plural_pt_bonus` no fim da função. (28/08/2026)
///
/// Vem ANTES de `pump` na tabela: a forma composta é mais específica, e
/// tentá-la primeiro evita que `pump` consuma o `" gets "`/`" get "` e devolva
/// `Ok(None)` (ou pior, o corte errado acima) antes de esta função ser
/// chamada.
pub(super) fn pump_and_keyword(s: &str, t: &mut Targets) -> Parsed<Option<Effect>> {
    // "gets"/"gains" concordam com sujeito singular; "get"/"gain" com plural.
    // As duas grafias nunca aparecem na mesma frase — "gets " não é substring
    // de "get " nem o contrário, porque o "s" faz os dois marcadores terem
    // larguras diferentes — então tentar a plural depois da singular nunca
    // rouba a forma que já funcionava.
    let Some((subject, rest)) =
        s.split_once(" gets ").or_else(|| s.split_once(" get "))
    else {
        return Ok(None);
    };
    let Some(rest) = rest.strip_suffix(" until end of turn") else {
        return Ok(None);
    };
    let Some((pt_part, keyword_part)) =
        rest.split_once(" and gains ").or_else(|| rest.split_once(" and gain "))
    else {
        return Ok(None);
    };
    // Só o bônus NUMÉRICO inteiro ("+2/+0"): o símbolo ("+x/+x") tem forma
    // própria em `parse_pt_bonus_with_duration` que este parser não repete, e
    // sem duração colada ao número não há como reaproveitá-la aqui.
    let Some((power, toughness)) = parse_whole_pt_bonus(pt_part) else {
        return Ok(None);
    };
    let Some(keywords) = parse_keyword_line(keyword_part) else {
        return Ok(None);
    };
    let duration = Duration::EndOfTurn;
    let build = move |target: ObjRef| {
        Effect::Sequence(vec![
            Effect::ModifyPT {
                target: target.clone(),
                power: Value::Const(power),
                toughness: Value::Const(toughness),
                duration,
            },
            Effect::GrantKeywords { target, keywords: keywords.clone(), duration },
        ])
    };
    // `build` captura `keywords` (um `Vec`, não `Copy`) por movimento, então o
    // fechamento em si só é `Clone` — passar por valor a `spread_counted`
    // moveria a única cópia e impediria a chamada de baixo. `.clone()` aqui é
    // o fechamento inteiro, não o vetor.
    if let Some(effect) = spread_counted(subject, t, build.clone())? {
        return Ok(Some(effect));
    }
    // Erro original preservado: se nem `parse_object_phrase` nem o fallback de
    // massa com dono explícito (ver `mass_control_phrase`) resolvem o sujeito,
    // a carta reprova pelo motivo de sempre — "and gain(s)" já identificou a
    // família, então `Ok(None)` aqui deixaria outro reconhecedor tentar de
    // novo o que já sabemos não ser dele.
    let target = match parse_object_phrase(subject, t) {
        Ok(target) => target,
        Err(err) => mass_control_phrase(subject).ok_or(err)?,
    };
    Ok(Some(build(target)))
}

/// Sujeito de massa com dono explícito diferente de "you" — "creatures your
/// opponents control", "creatures target player controls" — que o guard de
/// `parse_object_phrase` (selector.rs) não alcança: ele só reconhece coleção
/// plural terminada em `'s'` ou a forma exata "...s you control" (a mesma
/// função, linha ~105). "control"/"controls" no fim da frase sem esse "s"
/// escapa das duas condições, mesmo `parse_filter_phrase` já resolvendo o
/// dono certo para "your opponents control"/"an opponent controls" — é o
/// mesmo léxico que `spell_filter` e `graveyard_filter` já reaproveitam aqui.
/// Não dá para tocar `selector.rs` nesta rodada (fora da lista de arquivos), e
/// por isso o fallback mora neste módulo: só entra DEPOIS que
/// `parse_object_phrase` já tentou e falhou, então nunca rouba uma forma que a
/// função de lá já cobre. (28/08/2026)
fn mass_control_phrase(phrase: &str) -> Option<ObjRef> {
    if !(phrase.ends_with("control") || phrase.ends_with("controls")) {
        return None;
    }
    let parsed = parse_filter_phrase(phrase).ok()?;
    let mut selector = Selector::battlefield(parsed.filter);
    selector.owner_scope = parsed.owner;
    Some(ObjRef::All(selector))
}

/// "it gets +1/+1 until end of turn for each other attacking Kithkin"
/// (Cenn's Heir, Kavu Mauler, Dire Fleet Captain, Sparring Golem, catálogo
/// real, 28/08/2026) — bônus de combate escalado por um CONJUNTO, não pelo X
/// do lançamento.
///
/// `amount::parse_pt_bonus_with_duration` (que `pump` chama) só aceita "+N/+N
/// until end of turn" sozinho ou o símbolo "+x/+x ... where x is ..." — nunca
/// um número FIXO seguido de "for each" sem "where". Como `amount.rs` não
/// está na lista de arquivos desta rodada, o corte da cláusula "for each" mora
/// aqui: separa a contagem ANTES de chegar em `parse_whole_pt_bonus`, e conta o
/// conjunto com o mesmo léxico de sujeito de estática
/// (`selector::parse_selector_phrase`) que já entende "attacking"/"other"/
/// subtipo — o mesmo léxico que `mass_control_phrase` já reaproveita acima.
///
/// O gatilho de ataque/bloqueio ("whenever ~ attacks") já empresta o
/// antecedente de "it" via `trigger::event_object`; esta função só cuida do
/// bônus, e devolve a resolução do sujeito para `parse_object_phrase` de
/// sempre.
///
/// `Ok(None)` quando não há "for each" na frase: `pump` continua sendo quem
/// trata "+N/+N until end of turn" sozinho, e as duas nunca disputam a mesma
/// frase.
pub(super) fn pump_scaling(s: &str, t: &mut Targets) -> Parsed<Option<Effect>> {
    let Some((subject, rest)) = s.split_once(" gets ").or_else(|| s.split_once(" get ")) else {
        return Ok(None);
    };
    let Some((pt_part, set_phrase)) = rest.split_once(" until end of turn for each ") else {
        return Ok(None);
    };
    let Some((power, toughness)) = parse_whole_pt_bonus(pt_part) else {
        return Ok(None);
    };
    // Sintagma de contagem fora do léxico de sujeito (ex.: fala de zona que
    // `parse_selector_phrase` não conhece) volta como "não é comigo": outro
    // reconhecedor pode ainda tentar a frase inteira.
    let Ok(selector) = parse_selector_phrase(set_phrase) else {
        return Ok(None);
    };
    let count = Value::Count(selector);
    // "+1/+1" é o caso comum, e `Mul(Const(1), _)` seria ruído no IR gravado
    // sem mudar o valor calculado — os outros dois sinais cobrem o resto do
    // vocabulário sem precisar de um `Mul` para cada carta.
    let scale = |n: i32| match n {
        0 => Value::Const(0),
        1 => count.clone(),
        -1 => Value::Neg(Box::new(count.clone())),
        n => Value::Mul(Box::new(Value::Const(n)), Box::new(count.clone())),
    };
    let (power, toughness) = (scale(power), scale(toughness));
    let duration = Duration::EndOfTurn;
    let build = move |target: ObjRef| Effect::ModifyPT {
        target,
        power: power.clone(),
        toughness: toughness.clone(),
        duration,
    };
    if let Some(effect) = spread_counted(subject, t, build.clone())? {
        return Ok(Some(effect));
    }
    let target = parse_object_phrase(subject, t)?;
    Ok(Some(build(target)))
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
            let granted = granted.trim();
            if let Some(keywords) = parse_keyword_line(granted) {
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
            // "target creature gains "<ability>" until end of turn" (CR
            // 613.6, rodada 17) — a citação é parágrafo de permanente de
            // verdade, não lista de palavra-chave. Mesma disciplina de
            // tudo-ou-nada: citação que compila para mais de UMA habilidade
            // cai no `continue` de baixo e a frase segue para
            // `plural_pt_bonus`/motivo genérico, porque `Effect::GrantAbility`
            // carrega uma só.
            if let Some(Ok(mut abilities)) = token_body::parse_granted_ability(granted) {
                if abilities.len() == 1 {
                    let ability = abilities.remove(0);
                    if let Some(effect) = spread_counted(subject, t, |target| Effect::GrantAbility {
                        target,
                        ability: Box::new(ability.clone()),
                        duration,
                    })? {
                        return Ok(Some(effect));
                    }
                    let target = parse_object_phrase(subject, t)?;
                    return Ok(Some(Effect::GrantAbility { target, ability: Box::new(ability), duration }));
                }
            }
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
            // Fallback de massa com dono explícito — ver `mass_control_phrase`
            // — antes de desistir: "creatures your opponents control" não tem
            // "target" nem cai no heurístico de `parse_object_phrase`, mas
            // continua sendo o mesmo bônus coletivo, só que sobre a coleção do
            // oponente em vez da sua.
            Ok(mass_control_phrase(subject).map(bonus_of))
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
// Restrição de combate: não pode ser bloqueada, não pode atacar nem bloquear
// ---------------------------------------------------------------------------
//
// `parse_object_phrase` já devolve `ObjRef::All(_)` para sujeito plural sem
// "target" ("creatures you control", "all Goblins"), então as duas funções
// abaixo cobrem de graça tanto "target creature can't be blocked this turn"
// quanto "creatures you control can't be blocked this turn" — a mesma frase,
// só que em massa.

/// "target creature can't be blocked this turn" — CR 702.111 (evasão
/// temporária). Só a forma que termina EXATAMENTE em "this turn" fecha:
/// "... except by creatures with haste" ou "... except by Vehicles" mudam o
/// que o motor tem de aplicar, e `Effect::CantBeBlocked` não carrega exceção
/// nenhuma — cortar o sufixo perderia a exceção em silêncio, então essas
/// continuam reprovando.
pub(super) fn cant_be_blocked(s: &str, t: &mut Targets) -> Parsed<Option<Effect>> {
    let Some(subject) = s.strip_suffix(" can't be blocked this turn") else {
        return Ok(None);
    };
    let duration = Duration::EndOfTurn;
    if let Some(effect) =
        spread_counted(subject, t, |target| Effect::CantBeBlocked { target, duration })?
    {
        return Ok(Some(effect));
    }
    let target = parse_object_phrase(subject, t)?;
    Ok(Some(Effect::CantBeBlocked { target, duration }))
}

/// "target creature can't attack or block this turn" e "... until your next
/// turn" — CR 702.111 nas duas metades ao mesmo tempo. As formas com
/// "unless ..." (Hazoret, Sab-Sunen) são habilidade ESTÁTICA do próprio
/// permanente, não efeito de outra carta; ficam para `static_ability`, que já
/// as trata por outro caminho.
pub(super) fn cant_attack_or_block(s: &str, t: &mut Targets) -> Parsed<Option<Effect>> {
    let (subject, duration) = if let Some(subject) = s.strip_suffix(" can't attack or block this turn")
    {
        (subject, Duration::EndOfTurn)
    } else if let Some(subject) = s.strip_suffix(" can't attack or block until your next turn") {
        (subject, Duration::YourNextTurn)
    } else {
        return Ok(None);
    };
    if let Some(effect) =
        spread_counted(subject, t, |target| Effect::CantAttackOrBlock { target, duration })?
    {
        return Ok(Some(effect));
    }
    let target = parse_object_phrase(subject, t)?;
    Ok(Some(Effect::CantAttackOrBlock { target, duration }))
}

/// "(you may) tap or untap target permanent" — CR 700.4 não dá nome a este
/// modo, mas as duas opções lêem o MESMO alvo, resolvido uma vez só. Por isso
/// é `Effect::Modal` (que reaproveita o `ObjRef::Target` já escolhido) e não
/// `Effect::ModalTargeted` (que dá um alvo NOVO a cada opção): duplicar o
/// alvo pediria ao jogador para escolher duas vezes o mesmo permanente.
///
/// Entra ANTES de `tap`/`untap` na tabela: "tap " é prefixo textual de "tap or
/// untap ", e tentado depois `tap` já teria consumido a frase e devolvido
/// `Err` sobre o resto "or untap target ...".
pub(super) fn tap_or_untap(s: &str, t: &mut Targets) -> Parsed<Option<Effect>> {
    let Some(rest) = s.strip_prefix("tap or untap ") else {
        return Ok(None);
    };
    let build = |target: ObjRef| Effect::Modal {
        choose: 1,
        options: vec![
            ("Tap it.".to_string(), Effect::Tap { target: target.clone() }),
            ("Untap it.".to_string(), Effect::Untap { target }),
        ],
    };
    if let Some(effect) = spread_counted(rest, t, build)? {
        return Ok(Some(effect));
    }
    let target = parse_object_phrase(rest, t)?;
    Ok(Some(build(target)))
}

// ---------------------------------------------------------------------------
// Controle
// ---------------------------------------------------------------------------

/// "You gain control of target creature.", "Target opponent gains control of
/// ~ until end of turn." — CR 723 (efeito de controle criado por resolução).
///
/// Entra em `PLAYER_RULES`, não em `OBJECT_RULES`: o sujeito da frase é
/// jogador ("you", "target opponent", ...) e `effect_player::parse_player_
/// sentence` já resolve esse sujeito antes de tentar cada regra da tabela.
/// Mora aqui e não em `effect_player` porque o CAMPO que muda é do objeto —
/// `spread_counted`/`parse_object_phrase` são desta família, e duplicá-los lá
/// só para este verbo divergiria em silêncio do resto do compilador.
pub(super) fn gain_control(player: PlayerRef, rest: &str, t: &mut Targets) -> Parsed<Option<Effect>> {
    for verb in ["gains control of ", "gain control of "] {
        let Some(rest) = rest.strip_prefix(verb) else { continue };
        let (phrase, duration) = match rest.strip_suffix(" until end of turn") {
            Some(head) => (head, Duration::EndOfTurn),
            None => (rest, Duration::Permanent),
        };
        let build = {
            let player = player.clone();
            move |target: ObjRef| Effect::GainControl { target, player: player.clone(), duration }
        };
        if let Some(effect) = spread_counted(phrase, t, build)? {
            return Ok(Some(effect));
        }
        let target = parse_object_phrase(phrase, t)?;
        return Ok(Some(Effect::GainControl { target, player, duration }));
    }
    Ok(None)
}

// ---------------------------------------------------------------------------
// Cemitério
// ---------------------------------------------------------------------------

/// Separa o sintagma do objeto da zona de onde ele sai, e devolve também o que
/// vem depois da zona (o destino).
///
/// "target creature card from your graveyard to your hand" vira
/// `("target creature card", Some(You), "to your hand")`.
///
/// "from an opponent's graveyard" (28/08/2026) é o `owner_scope` que faltava
/// para "return N target cards from an opponent's graveyard to their hand"
/// (Spurnmage Advocate, Pulsemage Advocate): sem ele a frase caía no motivo
/// genérico de sintagma não reconhecido, porque nenhum marcador casava
/// "opponent's" no meio do caminho.
fn split_graveyard_source(phrase: &str) -> Option<(&str, Option<PlayerRef>, &str)> {
    for (marker, owner) in [
        (" from your graveyard", Some(PlayerRef::You)),
        (" from an opponent's graveyard", Some(PlayerRef::Opponents)),
        (" from a graveyard", None),
    ] {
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
    // "permanent card" no cemitério não é `Any`: instantâneo e feitiço também
    // estão lá (ver `selector::permanent_card_filter`).
    if is_permanent_card_head(head) {
        return Ok(Filter::And(vec![parsed.filter, permanent_card_filter()]));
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
        // "their hand" (Spurnmage Advocate: "from an opponent's graveyard to
        // their hand") é o mesmo caso de "their owner's hand" — a carta volta
        // para quem já era dona dela, não para você — só que sem o genitivo
        // "owner's" escrito por extenso.
        "its owner's hand" | "their owner's hand" | "their hand" => Effect::ReturnToHand { target },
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

/// Sujeito de MASSA no cemitério: "all enchantment cards", "all artifact and
/// enchantment cards", "all creature cards with mana value 2 or less" —
/// Replenish, Brilliant Restoration, Raise the Past (catálogo real,
/// 28/08/2026). Sem "target" nenhum, então não reserva posição no coletor de
/// alvos — o mesmo contraste que já existe no campo de batalha entre "target
/// creature" e "all creatures". `graveyard_filter` é o mesmo léxico que
/// `graveyard_target` (abaixo) já usa para o singular, incluindo o mapeamento
/// de "card"/"cards" para o substantivo neutro "permanent" (== `Filter::Any`)
/// — por isso "all cards" (Praetor's Counsel) também entra por aqui, sem
/// vocabulário novo.
///
/// `max: None` é o que diferencia esta seleção de `counted_graveyard`: aquela
/// reserva um número FIXO de posições escolhidas pelo jogador; esta pega TODA
/// carta do cemitério que bater o filtro, de uma vez.
///
/// `None` = o sujeito não começa em "all ", e quem chamou continua tentando o
/// caminho de "target"/"this card" de sempre.
fn graveyard_mass_target(subject: &str, owner: &Option<PlayerRef>) -> Parsed<Option<ObjRef>> {
    let Some(rest) = subject.strip_prefix("all ") else {
        return Ok(None);
    };
    let filter = graveyard_filter(rest)?;
    Ok(Some(ObjRef::All(Selector {
        zone: ZoneScope::Graveyard,
        filter,
        owner_scope: owner.clone(),
        max: None,
    })))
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
    // `owner.is_some()` bastava enquanto a única origem marcada era "your
    // graveyard" — desde que "from an opponent's graveyard" também virou
    // `Some(_)` (28/08/2026), só o dono EXPLICITAMENTE você conta como "seu".
    let owner_is_you = matches!(owner, Some(PlayerRef::You));
    if let Some(refs) = counted_graveyard(subject, &owner, t)? {
        return graveyard_positions(refs, owner_is_you, dest).map(Some);
    }
    if let Some(target) = graveyard_mass_target(subject, &owner)? {
        return graveyard_destination(target, owner_is_you, dest).map(Some);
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
    // `owner.is_some()` bastava enquanto a única origem marcada era "your
    // graveyard" — desde que "from an opponent's graveyard" também virou
    // `Some(_)` (28/08/2026), só o dono EXPLICITAMENTE você conta como "seu".
    let owner_is_you = matches!(owner, Some(PlayerRef::You));
    if let Some(refs) = counted_graveyard(subject, &owner, t)? {
        return graveyard_positions(refs, owner_is_you, dest).map(Some);
    }
    let target = graveyard_target(subject, owner, t)?;
    graveyard_destination(target, owner_is_you, dest).map(Some)
}

/// "Put target creature on top of its owner's library." (Griptide, Repel,
/// Time Ebb, Excommunicate, catálogo real) e "Put all creatures on the bottom
/// of their owners' libraries." (Terminus, Hallowed Burial).
///
/// Diferente de [`put_from_graveyard`]: aqui o objeto sai do CAMPO DE
/// BATALHA, não do cemitério — mas o efeito de destino é o MESMO
/// `Effect::PutOnTopOfLibrary`/`PutOnBottomOfLibrary` que
/// `graveyard_destination` já usa. Confirmado em `engine/resolve.rs`: os dois
/// braços só olham o DONO do objeto e movem para a biblioteca dele —
/// `move_object_top`/`move_object` não fazem pergunta nenhuma sobre a zona de
/// onde ele estava. Por isso não é pedido de IR nem fiação nova no motor, só
/// o sufixo que faltava reconhecer aqui.
///
/// As quatro grafias do possessivo espelham `HAND_SUFFIXES`: sujeito no
/// singular concorda com "its owner's", sujeito no plural (ou "each of") com
/// "their owners'". (28/08/2026)
pub(super) fn put_on_library(s: &str, t: &mut Targets) -> Parsed<Option<Effect>> {
    let Some(rest) = s.strip_prefix("put ") else {
        return Ok(None);
    };
    if let Some(subject) = TOP_LIBRARY_SUFFIXES.iter().find_map(|suf| rest.strip_suffix(suf)) {
        if let Some(effect) =
            spread_counted(subject, t, |target| Effect::PutOnTopOfLibrary { target })?
        {
            return Ok(Some(effect));
        }
        let target = parse_object_phrase(subject, t)?;
        return Ok(Some(Effect::PutOnTopOfLibrary { target }));
    }
    if let Some(subject) = BOTTOM_LIBRARY_SUFFIXES.iter().find_map(|suf| rest.strip_suffix(suf)) {
        if let Some(effect) =
            spread_counted(subject, t, |target| Effect::PutOnBottomOfLibrary { target })?
        {
            return Ok(Some(effect));
        }
        let target = parse_object_phrase(subject, t)?;
        return Ok(Some(Effect::PutOnBottomOfLibrary { target }));
    }
    Ok(None)
}

const TOP_LIBRARY_SUFFIXES: [&str; 3] = [
    " on top of its owner's library",
    " on top of their owner's library",
    " on top of their owners' libraries",
];

const BOTTOM_LIBRARY_SUFFIXES: [&str; 3] = [
    " on the bottom of its owner's library",
    " on the bottom of their owner's library",
    " on the bottom of their owners' libraries",
];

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

/// Forma de MASSA da mesma frase: "Tap up to two target creatures. Those
/// creatures don't untap during their controller's next untap step." (Snow
/// Day, Frost Breath, Decision Paralysis, Chilling Grasp, Will of the Naga,
/// Frostveil Ambush, Adverse Conditions, catálogo real, 28/08/2026). O oráculo
/// varia o possessivo ("controller's"/"controllers'") e o número
/// ("step"/"steps") conforme quantos jogadores controlam os alvos escolhidos,
/// mas o efeito por objeto é sempre o mesmo `Effect::Freeze` — por isso as
/// quatro grafias caem na mesma tabela em vez de quatro reconhecedores.
const FREEZE_PLURAL: [&str; 4] = [
    "those creatures don't untap during their controller's next untap step",
    "those creatures don't untap during their controllers' next untap step",
    "those creatures don't untap during their controller's next untap steps",
    "those creatures don't untap during their controllers' next untap steps",
];

/// Sufixo fixo da forma singular — o sujeito ("it"/"that creature") é
/// resolvido à parte, pela MESMA anáfora de qualquer outro efeito de objeto.
const FREEZE_SINGULAR_SUFFIX: &str = " doesn't untap during its controller's next untap step";

pub(super) fn freeze(s: &str, t: &mut Targets) -> Parsed<Option<Effect>> {
    if let Some(subject) = s.strip_suffix(FREEZE_SINGULAR_SUFFIX) {
        // Vocabulário fechado, igual ao de antes da correção: só os dois
        // pronomes que o oráculo desta família usa. Abrir para qualquer
        // sujeito que `parse_object_phrase` aceite alargaria o escopo desta
        // função além do que foi auditado.
        if matches!(subject, "it" | "that creature") {
            // 29/08/2026 — a versão anterior desta função ignorava o SUJEITO
            // e assumia sempre `ObjRef::Target(0)`, com uma guarda
            // `t.specs.len() != 1` para não adivinhar em ambiguidade. Isso
            // reprovava toda frase em que "that creature"/"it" retomam o
            // ANTECEDENTE DE GATILHO em vez de um alvo explícito — "Whenever
            // ~ deals combat damage to a creature, tap that creature and it
            // doesn't untap during its controller's next untap step."
            // (Kashi-Tribe Warriors e o resto do ciclo Kamigawa/Historiadora,
            // catálogo real) nunca cria `TargetSpec` nenhum, então
            // `t.specs.len()` é 0 e a carta caía com "sem alvo anterior
            // único" mesmo o pronome tendo antecedente perfeitamente
            // claro. `parse_object_phrase` já resolve os dois casos com o
            // MESMO código que `tap`/`untap` usam para "it" — alvo explícito
            // (`t.last_it_antecedent`) OU antecedente de gatilho
            // (`resolve_trigger_anaphora`) — por isso delegar a ela em vez de
            // reimplementar a escolha aqui.
            let target = parse_object_phrase(subject, t)?;
            return Ok(Some(Effect::Freeze { target }));
        }
        return Ok(None);
    }
    if FREEZE_PLURAL.contains(&s) {
        // "those creatures" retoma TODAS as posições que a frase de TAP
        // anterior reservou — "up to two target creatures" é UM spec só, com
        // DUAS posições (`slots()`), e ler só `Target(0)` (o caminho do
        // singular) congelaria a primeira e deixaria a segunda desvirar
        // normal, o que é metade do efeito escrito na carta.
        let Some(last) = t.specs.last() else {
            return Err(Unsupported::new("\"don't untap\" sem alvo anterior"));
        };
        let slots = last.slots();
        let base: usize = t.specs[..t.specs.len() - 1].iter().map(|spec| spec.slots()).sum();
        let refs: Vec<ObjRef> = (0..slots)
            .map(|k| {
                u8::try_from(base + k)
                    .map(ObjRef::Target)
                    .map_err(|_| Unsupported::new("habilidade com alvos demais"))
            })
            .collect::<Parsed<Vec<_>>>()?;
        return Ok(Some(one_per_position(refs, |target| Effect::Freeze { target })));
    }
    Ok(None)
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
    use mtg_core::card::Ability;
    use mtg_core::ir::{Cost, Effect, Filter, ObjRef, PlayerRef, TargetKind, Value};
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

    /// Como [`instant`], mas Sorcery — várias cartas desta rodada (Donate,
    /// Hard Evidence, Enter the Enigma) só existem impressas como feitiço.
    fn sorcery(name: &str, text: &str) -> ScryfallCard {
        ScryfallCard {
            oracle_id: Some("id".to_string()),
            name: Some(name.to_string()),
            mana_cost: Some("{1}{U}".to_string()),
            type_line: Some("Sorcery".to_string()),
            oracle_text: Some(text.to_string()),
            rarity: Some("common".to_string()),
            set: Some("tst".to_string()),
            collector_number: Some("1".to_string()),
            layout: Some("normal".to_string()),
            games: Some(vec!["paper".to_string()]),
            ..Default::default()
        }
    }

    /// Um permanente qualquer (Equipment, neste arquivo): sem tipo de mágica,
    /// o texto vira habilidade de permanente, não efeito de feitiço.
    fn permanent(name: &str, type_line: &str, text: &str) -> ScryfallCard {
        ScryfallCard {
            oracle_id: Some("id".to_string()),
            name: Some(name.to_string()),
            mana_cost: Some("{2}".to_string()),
            type_line: Some(type_line.to_string()),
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

    // -----------------------------------------------------------------
    // Rodada de 28/08/2026: bloco de efeitos com objeto
    // -----------------------------------------------------------------

    /// Enter the Enigma (catálogo real): "Target creature can't be blocked
    /// this turn. Draw a card." — a proibição vale o turno inteiro, e o
    /// `Duration::EndOfTurn` é literal, não aproximação.
    #[test]
    fn cant_be_blocked_this_turn() {
        let out = super::super::compile_card(
            &sorcery("Enter the Enigma", "Target creature can't be blocked this turn.\nDraw a card."),
            0,
        );
        assert!(out.playable, "{:?}", out.reason);
        assert_eq!(
            out.def.spell_effect,
            Some(Effect::Sequence(vec![
                Effect::CantBeBlocked {
                    target: ObjRef::Target(0),
                    duration: mtg_core::ir::Duration::EndOfTurn,
                },
                Effect::DrawCards { count: Value::Const(1), player: PlayerRef::You },
            ]))
        );
    }

    /// "except by ..." muda o que o motor teria de aplicar e o efeito não
    /// carrega exceção nenhuma — cortar o sufixo perderia a exceção em
    /// silêncio, então a carta continua reprovando (Gingerbrute, catálogo
    /// real).
    #[test]
    fn cant_be_blocked_except_by_keeps_failing() {
        let out = super::super::compile_card(
            &instant(
                "Falso Furtivo",
                "This creature can't be blocked this turn except by creatures with haste.",
            ),
            0,
        );
        assert!(!out.playable, "{:?}", out.def.spell_effect);
    }

    /// Mass — "creatures you control can't be blocked this turn" (Jace,
    /// Arcane Strategist, catálogo real) usa o MESMO reconhecedor: o sujeito
    /// plural sem "target" já vira `ObjRef::All` dentro de
    /// `parse_object_phrase`, então nenhuma regra nova precisa saber de
    /// coleção.
    #[test]
    fn cant_be_blocked_mass_form() {
        let out = super::super::compile_card(
            &instant("Muralha Sombria", "Creatures you control can't be blocked this turn."),
            0,
        );
        assert!(out.playable, "{:?}", out.reason);
        let Some(Effect::CantBeBlocked { target, duration }) = &out.def.spell_effect else {
            panic!("esperava CantBeBlocked em massa: {:?}", out.def.spell_effect);
        };
        assert!(matches!(target, ObjRef::All(_)), "o alvo é a coleção: {target:?}");
        assert_eq!(*duration, mtg_core::ir::Duration::EndOfTurn);
        assert!(out.def.spell_targets.is_empty(), "coleção não é alvo");
    }

    /// Spara's Adjudicators (catálogo real, corpo do gatilho): "target
    /// creature an opponent controls can't attack or block until your next
    /// turn" — a segunda duração que `Effect::CantAttackOrBlock` aceita.
    #[test]
    fn cant_attack_or_block_until_your_next_turn() {
        let out = super::super::compile_card(
            &instant(
                "Julgamento Adiado",
                "Target creature an opponent controls can't attack or block until your next turn.",
            ),
            0,
        );
        assert!(out.playable, "{:?}", out.reason);
        assert_eq!(
            out.def.spell_effect,
            Some(Effect::CantAttackOrBlock {
                target: ObjRef::Target(0),
                duration: mtg_core::ir::Duration::YourNextTurn,
            })
        );
    }

    /// Twiddle (catálogo real): as duas opções leem o MESMO alvo — por isso
    /// `Effect::Modal` (que reaproveita `ObjRef::Target(0)`) e não
    /// `ModalTargeted` (que pediria o alvo de novo por opção).
    #[test]
    fn tap_or_untap_shares_one_target() {
        let out = super::super::compile_card(
            &instant("Twiddle", "You may tap or untap target artifact or creature."),
            0,
        );
        assert!(out.playable, "{:?}", out.reason);
        let Some(Effect::May { do_, .. }) = &out.def.spell_effect else {
            panic!("esperava May envolvendo o modal: {:?}", out.def.spell_effect);
        };
        assert_eq!(
            **do_,
            Effect::Modal {
                choose: 1,
                options: vec![
                    ("Tap it.".to_string(), Effect::Tap { target: ObjRef::Target(0) }),
                    ("Untap it.".to_string(), Effect::Untap { target: ObjRef::Target(0) }),
                ],
            }
        );
        assert_eq!(out.def.spell_targets.len(), 1, "um alvo só, compartilhado pelos dois modos");
    }

    /// Mizzium Skin (catálogo real): bônus e palavra-chave na MESMA frase,
    /// com uma duração só valendo para os dois.
    #[test]
    fn pump_and_grant_keyword_share_one_duration() {
        let out = super::super::compile_card(
            &instant(
                "Mizzium Skin",
                "Target creature you control gets +0/+1 and gains hexproof until end of turn.",
            ),
            0,
        );
        assert!(out.playable, "{:?}", out.reason);
        assert_eq!(
            out.def.spell_effect,
            Some(Effect::Sequence(vec![
                Effect::ModifyPT {
                    target: ObjRef::Target(0),
                    power: Value::Const(0),
                    toughness: Value::Const(1),
                    duration: mtg_core::ir::Duration::EndOfTurn,
                },
                Effect::GrantKeywords {
                    target: ObjRef::Target(0),
                    keywords: vec![mtg_core::ir::Keyword::Hexproof],
                    duration: mtg_core::ir::Duration::EndOfTurn,
                },
            ]))
        );
    }

    /// Duas palavras-chave na mesma cauda: "gains first strike and trample
    /// until end of turn" (Colossal Growth, catálogo real, ramo do kicker).
    #[test]
    fn pump_and_grant_two_keywords() {
        let out = super::super::compile_card(
            &instant(
                "Crescimento Duplo",
                "Target creature gets +4/+4 and gains trample and haste until end of turn.",
            ),
            0,
        );
        assert!(out.playable, "{:?}", out.reason);
        let Some(Effect::Sequence(steps)) = &out.def.spell_effect else {
            panic!("esperava sequência: {:?}", out.def.spell_effect);
        };
        let Effect::GrantKeywords { keywords, .. } = &steps[1] else {
            panic!("segundo passo deveria ser GrantKeywords: {:?}", steps[1]);
        };
        assert_eq!(keywords.len(), 2);
    }

    /// Donate (catálogo real): sujeito jogador, mas o campo que muda é do
    /// OBJETO — por isso o reconhecedor mora em `effect_object` e entra em
    /// `PLAYER_RULES`.
    #[test]
    fn gain_control_of_a_permanent() {
        let out = super::super::compile_card(
            &sorcery("Donate", "Target player gains control of target permanent you control."),
            0,
        );
        assert!(out.playable, "{:?}", out.reason);
        assert_eq!(
            out.def.spell_effect,
            Some(Effect::GainControl {
                target: ObjRef::Target(1),
                player: PlayerRef::Target(0),
                duration: mtg_core::ir::Duration::Permanent,
            })
        );
        assert_eq!(out.def.spell_targets.len(), 2);
    }

    /// "You gain control of ..." não pode continuar reprovando: é o mesmo
    /// verbo "gain " de ganho de vida, e o teste de regressão em `tests.rs`
    /// (`ganhar_controle_nao_e_ganhar_vida`) só provava o que NÃO virava —
    /// este prova o que vira.
    #[test]
    fn you_gain_control_becomes_gain_control_effect() {
        let out = super::super::compile_card(
            &instant("Domínio Simples", "You gain control of target creature."),
            0,
        );
        assert!(out.playable, "{:?}", out.reason);
        assert_eq!(
            out.def.spell_effect,
            Some(Effect::GainControl {
                target: ObjRef::Target(0),
                player: PlayerRef::You,
                duration: mtg_core::ir::Duration::Permanent,
            })
        );
    }

    /// Domineering Will (catálogo real, recortado): controle só até o fim do
    /// turno.
    #[test]
    fn gain_control_until_end_of_turn() {
        let out = super::super::compile_card(
            &sorcery(
                "Vontade Recortada",
                "Target player gains control of target creature until end of turn.",
            ),
            0,
        );
        assert!(out.playable, "{:?}", out.reason);
        let Some(Effect::GainControl { duration, .. }) = &out.def.spell_effect else {
            panic!("esperava GainControl: {:?}", out.def.spell_effect);
        };
        assert_eq!(*duration, mtg_core::ir::Duration::EndOfTurn);
    }

    /// Hard Evidence (catálogo real): "Investigate." sozinho, depois de criar
    /// uma ficha descritiva — prova que o verbo sem sintagma de objeto entra
    /// na mesma tabela de `create_token`.
    #[test]
    fn investigate_creates_one_clue() {
        let out = super::super::compile_card(
            &sorcery("Hard Evidence", "Create a 0/3 blue Crab creature token.\nInvestigate."),
            0,
        );
        assert!(out.playable, "{:?}", out.reason);
        let Some(Effect::Sequence(steps)) = &out.def.spell_effect else {
            panic!("esperava sequência: {:?}", out.def.spell_effect);
        };
        let Effect::CreateToken { spec, count, controller } = &steps[1] else {
            panic!("segundo passo deveria criar o Clue: {:?}", steps[1]);
        };
        assert_eq!(spec.name, "Clue");
        assert_eq!(*count, Value::Const(1));
        assert_eq!(*controller, PlayerRef::You);
    }

    /// Confirm Suspicions (catálogo real): "Investigate three times." — a
    /// palavra por extenso vira contagem fixa, não um Clue só.
    #[test]
    fn investigate_three_times() {
        let out = super::super::compile_card(
            &instant("Confirm Suspicions", "Counter target spell.\nInvestigate three times."),
            0,
        );
        assert!(out.playable, "{:?}", out.reason);
        let Some(Effect::Sequence(steps)) = &out.def.spell_effect else {
            panic!("esperava sequência: {:?}", out.def.spell_effect);
        };
        assert_eq!(steps[1], Effect::CreateToken {
            spec: super::token_body::predefined("clue").expect("clue predefinido"),
            count: Value::Const(3),
            controller: PlayerRef::You,
        });
    }

    /// "Investigate X times." — o X do lançamento, sem cláusula local
    /// nenhuma para redefini-lo.
    #[test]
    fn investigate_x_times() {
        let out =
            super::super::compile_card(&instant("Investigador Variável", "Investigate x times."), 0);
        assert!(out.playable, "{:?}", out.reason);
        let Some(Effect::CreateToken { count, .. }) = &out.def.spell_effect else {
            panic!("esperava CreateToken: {:?}", out.def.spell_effect);
        };
        assert_eq!(*count, Value::X);
    }

    /// "Investigate that many times" conta o EVENTO do gatilho (dano
    /// causado), que nenhum `Value` alcança fora de uma resolução anterior —
    /// continua reprovando de propósito.
    #[test]
    fn investigate_that_many_times_stays_unsupported() {
        let out = super::super::compile_card(
            &instant("Contagem Alheia", "Investigate that many times."),
            0,
        );
        assert!(!out.playable);
    }

    /// Spurnmage Advocate (catálogo real, recortado): "from an opponent's
    /// graveyard" precisa do próprio `owner_scope`, e o destino "their hand"
    /// (sem "owner's") tem de continuar apontando para o DONO da carta, não
    /// para você.
    #[test]
    fn return_from_an_opponents_graveyard_to_their_hand() {
        let out = super::super::compile_card(
            &instant(
                "Emissário Bisbilhoteiro",
                "Return two target cards from an opponent's graveyard to their hand.",
            ),
            0,
        );
        assert!(out.playable, "{:?}", out.reason);
        assert_eq!(
            out.def.spell_effect,
            Some(Effect::Sequence(vec![
                Effect::ReturnToHand { target: ObjRef::Target(0) },
                Effect::ReturnToHand { target: ObjRef::Target(1) },
            ]))
        );
        let TargetKind::Object(selector) = &out.def.spell_targets[0].kind else {
            panic!("alvo deveria ser objeto de cemitério");
        };
        assert_eq!(selector.zone, mtg_core::ir::ZoneScope::Graveyard);
        assert_eq!(selector.owner_scope, Some(PlayerRef::Opponents));
    }

    /// "from an opponent's graveyard ... to your hand" continua de fora: o
    /// motor sempre entrega ao controlador do efeito, e "your hand" só é fiel
    /// quando o cemitério de origem já era o seu — mover carta alheia "para a
    /// sua mão" imprimiria um efeito de roubo que a carta não tem.
    #[test]
    fn opponents_graveyard_to_your_hand_stays_unsupported() {
        let out = super::super::compile_card(
            &instant(
                "Furto Impossível",
                "Return target card from an opponent's graveyard to your hand.",
            ),
            0,
        );
        assert!(!out.playable);
    }

    // -----------------------------------------------------------------
    // Bônus/keyword de massa no PLURAL — "get"/"gain" concordando com
    // sujeito coletivo, e o dono explícito que `parse_object_phrase` não
    // alcança (28/08/2026)
    // -----------------------------------------------------------------

    /// Marshaling Cry (catálogo real): P/T e palavra-chave na MESMA frase, mas
    /// com o verbo no PLURAL — antes desta rodada só a forma singular
    /// ("gets"/"gains") tinha reconhecedor.
    #[test]
    fn plural_pump_and_keyword_together() {
        let out = super::super::compile_card(
            &instant("Marshaling Cry", "Creatures you control get +1/+1 and gain vigilance until end of turn."),
            0,
        );
        assert!(out.playable, "{:?}", out.reason);
        let Some(Effect::Sequence(steps)) = &out.def.spell_effect else {
            panic!("esperava sequência: {:?}", out.def.spell_effect);
        };
        let Effect::ModifyPT { target, power, toughness, duration } = &steps[0] else {
            panic!("primeiro passo deveria ser o bônus: {:?}", steps[0]);
        };
        assert!(matches!(target, ObjRef::All(_)), "o alvo é a coleção: {target:?}");
        assert_eq!(*power, Value::Const(1));
        assert_eq!(*toughness, Value::Const(1));
        assert_eq!(*duration, mtg_core::ir::Duration::EndOfTurn);
        let Effect::GrantKeywords { keywords, .. } = &steps[1] else {
            panic!("segundo passo deveria ser a palavra-chave: {:?}", steps[1]);
        };
        assert_eq!(keywords, &vec![mtg_core::ir::Keyword::Vigilance]);
    }

    /// Antes desta rodada esta frase reprovava com o motivo "objeto '...'":
    /// `pump` cortava no primeiro " gain " da frase, sobrando "creatures you
    /// control get +1/+0 and" como sujeito, e o `?` de `parse_object_phrase`
    /// propagava esse lixo como erro da função inteira — sem chegar a tentar
    /// `plural_pt_bonus`. Regressão direta do bug descrito no comentário de
    /// `pump_and_keyword`.
    #[test]
    fn plural_form_no_longer_leaks_as_object_error() {
        let out = super::super::compile_card(
            &instant("Grito de Marcha", "Creatures you control get +1/+0 and gain haste until end of turn."),
            0,
        );
        assert!(out.playable, "{:?}", out.reason);
    }

    /// Make Obsolete (catálogo real): bônus coletivo NEGATIVO sobre a coleção
    /// do OPONENTE — "creatures your opponents control" não termina em "s" nem
    /// bate a forma exata "...s you control" que `parse_object_phrase`
    /// reconhece, mas é o mesmo `ModifyPT` sobre `ObjRef::All`, só com o dono
    /// trocado.
    #[test]
    fn mass_debuff_on_opponents_collection() {
        let out = super::super::compile_card(
            &instant("Make Obsolete", "Creatures your opponents control get -1/-1 until end of turn."),
            0,
        );
        assert!(out.playable, "{:?}", out.reason);
        let Some(Effect::ModifyPT { target, power, toughness, duration }) = &out.def.spell_effect
        else {
            panic!("esperava bônus coletivo: {:?}", out.def.spell_effect);
        };
        let ObjRef::All(selector) = target else {
            panic!("o alvo é a coleção: {target:?}");
        };
        assert_eq!(selector.owner_scope, Some(PlayerRef::Opponents));
        assert_eq!(*power, Value::Const(-1));
        assert_eq!(*toughness, Value::Const(-1));
        assert_eq!(*duration, mtg_core::ir::Duration::EndOfTurn);
    }

    /// `mass_control_phrase` só reconhece sujeito que TERMINA falando de
    /// controle — sem isso ele não pode inventar um dono onde a frase não diz
    /// nada sobre posse.
    #[test]
    fn mass_control_phrase_ignores_non_control_subject() {
        assert_eq!(super::mass_control_phrase("creatures"), None);
        assert_eq!(super::mass_control_phrase("creatures with flying"), None);
    }

    // -----------------------------------------------------------------
    // "put ... on top/bottom of ... library" a partir do CAMPO (28/08/2026)
    // -----------------------------------------------------------------

    /// Griptide (catálogo real): o efeito de "bounce pro topo" mais comum do
    /// oráculo, sem reconhecedor até esta rodada.
    #[test]
    fn put_target_creature_on_top_of_its_owners_library() {
        let out = super::super::compile_card(
            &instant("Griptide", "Put target creature on top of its owner's library."),
            0,
        );
        assert!(out.playable, "{:?}", out.reason);
        assert_eq!(
            out.def.spell_effect,
            Some(Effect::PutOnTopOfLibrary { target: ObjRef::Target(0) })
        );
    }

    /// Terminus (catálogo real): sujeito de MASSA sem "target" nenhum — "all
    /// creatures" — e a grafia plural do possessivo, "their owners'
    /// libraries".
    #[test]
    fn put_all_creatures_on_the_bottom_mass_form() {
        let out = super::super::compile_card(
            &sorcery(
                "Terminus",
                "Put all creatures on the bottom of their owners' libraries.",
            ),
            0,
        );
        assert!(out.playable, "{:?}", out.reason);
        let Some(Effect::PutOnBottomOfLibrary { target }) = &out.def.spell_effect else {
            panic!("esperava PutOnBottomOfLibrary: {:?}", out.def.spell_effect);
        };
        assert!(matches!(target, ObjRef::All(_)), "o alvo é a coleção: {target:?}");
        assert!(out.def.spell_targets.is_empty(), "coleção não é alvo");
    }

    /// Plow Under (catálogo real): alvo contado (dois) com a MESMA grafia
    /// plural do possessivo — a aritmética de posição de `spread_counted` vale
    /// aqui igual a `destroy`/`tap`.
    #[test]
    fn put_two_target_lands_on_top_counted() {
        let out = super::super::compile_card(
            &sorcery("Plow Under", "Put two target lands on top of their owners' libraries."),
            0,
        );
        assert!(out.playable, "{:?}", out.reason);
        assert_eq!(
            out.def.spell_effect,
            Some(Effect::Sequence(vec![
                Effect::PutOnTopOfLibrary { target: ObjRef::Target(0) },
                Effect::PutOnTopOfLibrary { target: ObjRef::Target(1) },
            ]))
        );
        assert_eq!(out.def.spell_targets[0].min, 2);
        assert_eq!(out.def.spell_targets[0].max, 2);
    }

    /// Oust (catálogo real): "second from the top" não é nem topo nem fundo —
    /// `Effect` não tem posição arbitrária de biblioteca, e a carta continua
    /// reprovando de propósito.
    #[test]
    fn put_into_library_second_from_top_stays_unsupported() {
        let out = super::super::compile_card(
            &instant(
                "Despejo Provisório",
                "Put target creature into its owner's library second from the top.",
            ),
            0,
        );
        assert!(!out.playable);
    }

    // -----------------------------------------------------------------
    // Anexar (Equipment com ETB, 28/08/2026)
    // -----------------------------------------------------------------

    /// Maul of the Skyclaves (catálogo real): "it" retoma o objeto do próprio
    /// gatilho de entrada — `ObjRef::TriggerObject`, o mesmo caminho que
    /// `engine/derived.rs` já usa para "living weapon".
    #[test]
    fn attach_equipment_to_target_on_etb() {
        let out = super::super::compile_card(
            &permanent(
                "Maul of the Skyclaves",
                "Artifact — Equipment",
                "When this Equipment enters, attach it to target creature you control.\nEquip {2}",
            ),
            0,
        );
        assert!(out.playable, "{:?}", out.reason);
        let Some(Ability::Triggered(trig)) = out.def.abilities.first() else {
            panic!("esperava gatilho: {:?}", out.def.abilities);
        };
        assert_eq!(
            trig.effect,
            Effect::AttachTo { equipment: ObjRef::TriggerObject, target: ObjRef::Target(0) }
        );
    }

    /// Horned Helm (catálogo real): a mesma função numa habilidade ATIVADA —
    /// "Attach this Equipment to target creature you control" — em vez de
    /// gatilho de entrada. "~" resolve para si mesmo sem depender de
    /// antecedente nenhum (`parse_object_phrase` trata "~" antes de qualquer
    /// anáfora), então nenhuma ambiguidade de pronome entra em jogo aqui.
    #[test]
    fn attach_self_named_activated_ability() {
        let out = super::super::compile_card(
            &permanent(
                "Horned Helm",
                "Artifact — Equipment",
                "Equipped creature gets +1/+1 and has trample.\n{G}{G}: Attach this Equipment to target creature you control.\nEquip {1}",
            ),
            0,
        );
        assert!(out.playable, "{:?}", out.reason);
        let Some(Ability::Activated(act)) =
            out.def.abilities.iter().find(|a| matches!(a, Ability::Activated(_)))
        else {
            panic!("esperava habilidade ativada: {:?}", out.def.abilities);
        };
        assert_eq!(
            act.effect,
            Effect::AttachTo { equipment: ObjRef::SelfObject, target: ObjRef::Target(0) }
        );
    }

    /// "attach up to one target Equipment you control to it" (Stoneforge-like:
    /// o EQUIPAMENTO é o sujeito contado, não "it"/"~") fica de fora de
    /// propósito — o " to " de "up to" não pode ser confundido com o " to "
    /// que separa equipamento de alvo.
    #[test]
    fn attach_with_counted_equipment_subject_stays_unsupported() {
        let out = super::super::compile_card(
            &permanent(
                "Forjador Improvável",
                "Artifact",
                "Whenever you cast a spell, you may attach up to one target Equipment you control to it.",
            ),
            0,
        );
        assert!(!out.playable);
    }

    // -----------------------------------------------------------------
    // Bônus de combate escalado por "for each" (28/08/2026)
    // -----------------------------------------------------------------

    /// Cenn's Heir (catálogo real): "it" retoma a criatura do próprio gatilho
    /// de ataque, e o bônus escala pelo número de outros Kithkin atacando —
    /// não pelo X do lançamento, que esta mágica nem tem.
    #[test]
    fn combat_pump_scales_by_a_counted_set() {
        let out = super::super::compile_card(
            &permanent(
                "Cenn's Heir",
                "Creature — Kithkin Warrior",
                "Whenever this creature attacks, it gets +1/+1 until end of turn for each other attacking Kithkin.",
            ),
            0,
        );
        assert!(out.playable, "{:?}", out.reason);
        let Some(Ability::Triggered(trig)) = out.def.abilities.first() else {
            panic!("esperava gatilho: {:?}", out.def.abilities);
        };
        let selector = mtg_core::ir::Selector::battlefield(mtg_core::ir::Filter::And(vec![
            mtg_core::ir::Filter::IsOther,
            mtg_core::ir::Filter::Attacking,
            mtg_core::ir::Filter::HasSubtype("Kithkin".to_string()),
        ]));
        assert_eq!(
            trig.effect,
            Effect::ModifyPT {
                target: ObjRef::TriggerObject,
                power: Value::Count(selector.clone()),
                toughness: Value::Count(selector),
                duration: mtg_core::ir::Duration::EndOfTurn,
            }
        );
    }

    // -----------------------------------------------------------------
    // "Sacrifice it." — pronome de objeto em posição de sacrifício (29/08/2026)
    // -----------------------------------------------------------------

    /// Tar Pit Warrior (catálogo real): "it" retoma a própria fonte, via o
    /// antecedente que o gatilho de "torna-se alvo" empurra. Antes desta
    /// rodada a carta reprovava com `substantivo 'it'` — `parse_filter_phrase`
    /// tratando o pronome como se fosse o substantivo de um filtro de escolha.
    ///
    /// **`TriggerSource`, não `TriggerObject`**, e a diferença é a carta
    /// inteira. Em `BecomesTarget`, `engine/triggers.rs::match_condition` grava
    /// `trigger_object` = o ITEM DE PILHA que alvejou (é o que Ward precisa
    /// anular) e `trigger_source` = o objeto alvejado, o `~`. Um item de pilha
    /// nunca está no campo, então `resolve::sacrifice_object` cairia no guard
    /// de zona e devolveria `false`: a criatura não seria sacrificada em 100%
    /// das vezes, com a carta marcada como jogável. Quem corrige é
    /// `trigger::retarget_to_trigger_source`, e este assert é o que impede a
    /// correção de ser desfeita sem alguém perceber. (29/08/2026)
    #[test]
    fn sacrifice_it_retoma_a_propria_fonte_via_gatilho() {
        let out = super::super::compile_card(
            &permanent(
                "Tar Pit Warrior",
                "Creature — Elemental Warrior",
                "When this creature becomes the target of a spell or ability, sacrifice it.",
            ),
            0,
        );
        assert!(out.playable, "{:?}", out.reason);
        let Some(Ability::Triggered(trig)) = out.def.abilities.first() else {
            panic!("esperava gatilho: {:?}", out.def.abilities);
        };
        assert_eq!(trig.effect, Effect::SacrificeObject { target: ObjRef::TriggerSource });
    }

    /// Rotting Giant (catálogo real): "sacrifice it unless you exile a card
    /// from your graveyard" — o pronome chega até aqui de dentro do `main`
    /// que `effect::unless_pays` recompila, então prova as DUAS metades da
    /// costura ao mesmo tempo: a recursão de `unless_pays` continua achando
    /// "sacrifice it" (não só "sacrifice ~") como preço pagável, e o gatilho
    /// composto "attacks or blocks" ainda empurra antecedente (`T::Any` em
    /// `event_object`, que já existia).
    #[test]
    fn sacrifice_it_unless_recompila_por_dentro_do_unless_pays() {
        let out = super::super::compile_card(
            &permanent(
                "Rotting Giant",
                "Creature — Zombie Giant",
                "Whenever this creature attacks or blocks, sacrifice it unless you exile a card from your graveyard.",
            ),
            0,
        );
        assert!(out.playable, "{:?}", out.reason);
        let Some(Ability::Triggered(trig)) = out.def.abilities.first() else {
            panic!("esperava gatilho: {:?}", out.def.abilities);
        };
        assert_eq!(
            trig.effect,
            Effect::UnlessPays {
                who: PlayerRef::You,
                cost: Cost::ExileFromGraveyard(1, Filter::Any),
                otherwise: Box::new(Effect::SacrificeObject { target: ObjRef::TriggerObject }),
            }
        );
    }

    /// Guarda de regressão: `sacrifice_object` só desvia PRONOME
    /// ("it"/"him"/"her"/"he"/"she"). Um substantivo continua caindo para a
    /// família comum (`effect_player::sacrifice`), que é FILTRO de escolha —
    /// a ordem nova em `registry::SENTENCE_RULES` não pode roubar esta forma,
    /// muito mais comum que a de pronome.
    #[test]
    fn sacrifice_por_filtro_continua_intacto() {
        let out = super::super::compile_card(
            &permanent(
                "Sacrifício de Prova",
                "Artifact",
                "{1}, Sacrifice a creature: Draw a card.",
            ),
            0,
        );
        assert!(out.playable, "{:?}", out.reason);
        let Some(Ability::Activated(act)) = out.def.abilities.first() else {
            panic!("esperava ativada: {:?}", out.def.abilities);
        };
        assert_eq!(
            act.cost,
            Cost::Composite(vec![
                Cost::Mana(vec![ManaSymbol::Generic(1)]),
                Cost::Sacrifice(1, Filter::HasType(CardType::Creature)),
            ])
        );
    }

    // -----------------------------------------------------------------
    // Léxico de marcador curado em `counter_effect` (28/08/2026)
    // -----------------------------------------------------------------

    /// Stall Out (catálogo real): "put a stun counter on target creature" tem
    /// de virar `CounterKind::Stun`, não `Named("stun")` — só o primeiro é o
    /// que `engine/turn.rs` testa no desvirar.
    #[test]
    fn put_a_stun_counter_uses_the_real_kind() {
        let out = super::super::compile_card(
            &instant("Stall Out", "Put a stun counter on target creature."),
            0,
        );
        assert!(out.playable, "{:?}", out.reason);
        assert_eq!(
            out.def.spell_effect,
            Some(Effect::AddCounters {
                target: ObjRef::Target(0),
                kind: mtg_core::types::CounterKind::Stun,
                count: Value::Const(1),
            })
        );
    }

    /// Solphim, Mayhem Dominus (catálogo real, já JOGÁVEL antes desta
    /// correção): "put an indestructible counter on ~" compilava como
    /// `Named("indestructible")`, um nome que nenhuma linha do motor lê — o
    /// marcador entrava na mesa e não fazia nada. Marcador de palavra-chave é
    /// a mesma armadilha que os de contabilidade evitam de propósito
    /// (`counters::counter_kind`), e reprovar aqui é o comportamento honesto:
    /// a carta nunca teve indestrutível de verdade neste motor.
    #[test]
    fn put_a_keyword_counter_is_rejected_not_faked() {
        let out = super::super::compile_card(
            &permanent(
                "Solphim, Mayhem Dominus",
                "Legendary Creature — Phyrexian Horror",
                "{1}, Discard two cards: Put an indestructible counter on ~.",
            ),
            0,
        );
        assert!(!out.playable, "{:?}", out.def.abilities);
    }

    // -----------------------------------------------------------------
    // Retorno de MASSA a partir do cemitério, sem "target" (28/08/2026)
    // -----------------------------------------------------------------

    /// Replenish (catálogo real): "all enchantment cards", sem alvo nenhum —
    /// o cemitério inteiro que bater o filtro volta de uma vez.
    #[test]
    fn mass_return_all_enchantment_cards_from_graveyard() {
        let out = super::super::compile_card(
            &sorcery(
                "Replenish",
                "Return all enchantment cards from your graveyard to the battlefield.",
            ),
            0,
        );
        assert!(out.playable, "{:?}", out.reason);
        let Some(Effect::ReturnFromGraveyardToBattlefield { target }) = &out.def.spell_effect
        else {
            panic!("esperava retorno de massa: {:?}", out.def.spell_effect);
        };
        let ObjRef::All(selector) = target else {
            panic!("o alvo é a coleção: {target:?}");
        };
        assert_eq!(selector.zone, mtg_core::ir::ZoneScope::Graveyard);
        assert_eq!(selector.owner_scope, Some(PlayerRef::You));
        assert_eq!(selector.filter, Filter::HasType(CardType::Enchantment));
        assert_eq!(selector.max, None, "sem teto — é TODA carta que bater o filtro");
        assert!(out.def.spell_targets.is_empty(), "coleção não é alvo");
    }

    /// Brilliant Restoration (catálogo real): "and" entre dois tipos de carta
    /// de MASSA lê como união (Or), o mesmo léxico que "artifact or
    /// enchantment spell" já usa em `counter_spell`.
    #[test]
    fn mass_return_reads_and_as_union_of_types() {
        let out = super::super::compile_card(
            &sorcery(
                "Brilliant Restoration",
                "Return all artifact and enchantment cards from your graveyard to the battlefield.",
            ),
            0,
        );
        assert!(out.playable, "{:?}", out.reason);
        let Some(Effect::ReturnFromGraveyardToBattlefield { target: ObjRef::All(selector) }) =
            &out.def.spell_effect
        else {
            panic!("esperava retorno de massa: {:?}", out.def.spell_effect);
        };
        assert_eq!(
            selector.filter,
            Filter::Or(vec![Filter::HasType(CardType::Artifact), Filter::HasType(CardType::Enchantment)])
        );
    }

    /// Raise the Past (catálogo real): qualificador de mana value dentro do
    /// sujeito de massa, o mesmo léxico de `graveyard_filter` que o singular
    /// já usa via " with ".
    #[test]
    fn mass_return_with_mana_value_qualifier() {
        let out = super::super::compile_card(
            &sorcery(
                "Raise the Past",
                "Return all creature cards with mana value 2 or less from your graveyard to the battlefield.",
            ),
            0,
        );
        assert!(out.playable, "{:?}", out.reason);
        assert!(matches!(out.def.spell_effect, Some(Effect::ReturnFromGraveyardToBattlefield { .. })));
    }

    /// "return all creature cards from your graveyard to your hand" — o
    /// mesmo caminho de massa, só que o destino é a mão, não o campo.
    #[test]
    fn mass_return_to_hand() {
        let out = super::super::compile_card(
            &sorcery(
                "Retorno em Bando",
                "Return all creature cards from your graveyard to your hand.",
            ),
            0,
        );
        assert!(out.playable, "{:?}", out.reason);
        assert!(matches!(out.def.spell_effect, Some(Effect::ReturnToHand { target: ObjRef::All(_) })));
    }

    /// De um cemitério qualquer (sem "your"), o destino "the battlefield" sem
    /// dono explícito continua reprovando — a mesma guarda de
    /// `owner_is_you` que o singular já respeita, agora também para massa.
    #[test]
    fn mass_return_from_any_graveyard_to_battlefield_stays_unsupported() {
        let out = super::super::compile_card(
            &sorcery(
                "Reanimação Alheia",
                "Return all creature cards from a graveyard to the battlefield.",
            ),
            0,
        );
        assert!(!out.playable);
    }

    // -----------------------------------------------------------------
    // "Those creatures don't untap" — forma de massa do freeze (28/08/2026)
    // -----------------------------------------------------------------

    /// Snow Day (catálogo real): "up to two" reserva DUAS posições num spec
    /// só, e as duas têm de congelar — não só a primeira, que era o que
    /// `Target(0)` sozinho (o caminho do singular) faria.
    #[test]
    fn freeze_mass_form_covers_every_reserved_position() {
        let out = super::super::compile_card(
            &instant(
                "Snow Day",
                "Tap up to two target creatures. Those creatures don't untap during their controller's next untap step.",
            ),
            0,
        );
        assert!(out.playable, "{:?}", out.reason);
        assert_eq!(
            out.def.spell_effect,
            Some(Effect::Sequence(vec![
                Effect::Sequence(vec![
                    Effect::Tap { target: ObjRef::Target(0) },
                    Effect::Tap { target: ObjRef::Target(1) },
                ]),
                Effect::Sequence(vec![
                    Effect::Freeze { target: ObjRef::Target(0) },
                    Effect::Freeze { target: ObjRef::Target(1) },
                ]),
            ]))
        );
    }

    /// Sudden Storm (catálogo real): a mesma frase, só que com o possessivo no
    /// plural ("controllers'") — os dois alvos podem ter controladores
    /// diferentes, mas o IR gravado é idêntico ao de "controller's" no
    /// singular.
    #[test]
    fn freeze_mass_form_accepts_plural_controllers_possessive() {
        let out = super::super::compile_card(
            &instant(
                "Sudden Storm",
                "Tap up to two target creatures. Those creatures don't untap during their controllers' next untap steps.",
            ),
            0,
        );
        assert!(out.playable, "{:?}", out.reason);
    }

    /// A forma singular ("It doesn't untap...") não pode ser roubada pela
    /// tabela plural nova — continuam sendo frases diferentes.
    #[test]
    fn freeze_singular_form_is_unaffected_by_the_plural_addition() {
        let out = super::super::compile_card(
            &instant(
                "Ojutai's Breath",
                "Tap target creature. It doesn't untap during its controller's next untap step.",
            ),
            0,
        );
        assert!(out.playable, "{:?}", out.reason);
        assert_eq!(
            out.def.spell_effect,
            Some(Effect::Sequence(vec![
                Effect::Tap { target: ObjRef::Target(0) },
                Effect::Freeze { target: ObjRef::Target(0) },
            ]))
        );
    }

    /// Sem alvo nenhum antes, "those creatures" não tem antecedente — a carta
    /// tem de continuar reprovando, não inventar posição nenhuma.
    #[test]
    fn freeze_mass_form_without_prior_target_stays_unsupported() {
        let out = super::super::compile_card(
            &instant(
                "Frio Sem Alvo",
                "Those creatures don't untap during their controller's next untap step.",
            ),
            0,
        );
        assert!(!out.playable);
    }

    /// Sem "for each" a frase continua sendo território de `pump`: as duas
    /// funções não podem disputar a mesma forma comum.
    #[test]
    fn plain_pump_until_end_of_turn_is_not_stolen_by_scaling() {
        let out = super::super::compile_card(
            &instant("Fortalecimento", "Target creature gets +1/+1 until end of turn."),
            0,
        );
        assert!(out.playable, "{:?}", out.reason);
        assert_eq!(
            out.def.spell_effect,
            Some(Effect::ModifyPT {
                target: ObjRef::Target(0),
                power: Value::Const(1),
                toughness: Value::Const(1),
                duration: mtg_core::ir::Duration::EndOfTurn,
            })
        );
    }
}
