//! Família **gatilho**.
//!
//! Cada reconhecedor casa um prefixo ("when ~ dies, ") e devolve três coisas: a
//! condição, o resto da frase — que vira o efeito — e se o gatilho ainda
//! funciona com a carta no cemitério (CR 603.6c: morte e saída do campo veem o
//! objeto que já foi embora).
//!
//! Gatilho novo = uma função aqui + uma linha em `TRIGGER_RULES`. Os que falam
//! de `~` são os mais específicos e ficam no topo da tabela; os de sujeito
//! livre ("whenever another creature dies") no fim, senão engoliriam os
//! primeiros.

use std::borrow::Cow;

use mtg_core::card::{Ability, TriggeredAbility, TriggerCondition};
use mtg_core::ir::{Condition, Filter, ObjRef, PlayerRef, Selector, ZoneScope};
use mtg_core::types::{CardType, Supertype};

use crate::parse::{parse_word_number, Parsed};

use super::counters::counter_kind;
use super::effect::parse_effect_block;
use super::registry;
use super::selector::{
    parse_selector_phrase, parse_with_qualifier, push_trigger_antecedent, subtype_of,
};
use super::targets::Targets;
use super::text::color_by_name;

pub(super) fn parse_triggered(lower: &str, original: &str) -> Parsed<Vec<Ability>> {
    let (clause, intervening_if) = split_intervening_condition(lower);
    let Some((trigger, rest, from_graveyard)) = parse_trigger_condition(&clause) else {
        return Ok(Vec::new());
    };
    let mut targets = Targets::default();
    let (optional, body) = match rest.strip_prefix("you may ") {
        Some(b) => (true, b),
        None => (false, rest),
    };
    // O corpo pode retomar o objeto do evento com "it"/"that creature". O
    // antecedente vale só enquanto este corpo é compilado, e some no `Drop` —
    // pronome de mágica ou de habilidade ativada continua sem antecedente.
    let _antecedent = trigger_antecedent(&trigger, body).map(push_trigger_antecedent);
    let effect = parse_effect_block(body, &mut targets)?;
    Ok(vec![Ability::Triggered(TriggeredAbility {
        trigger,
        intervening_if,
        targets: targets.specs,
        effect,
        optional,
        once_per_turn: false,
        triggers_from_graveyard: from_graveyard,
        text: original.to_string(),
    })])
}

/// Exigência dita DENTRO da própria oração do gatilho, separada em frase
/// reescrita (sem ela) mais a condição.
///
/// "Whenever ~ and at least two other creatures attack" e "whenever ~ attacks
/// while you control a Goblin" descrevem o mesmo EVENTO de ataque com uma
/// exigência a mais. Reescrever para "whenever ~ attacks" devolve a frase ao
/// vocabulário que os reconhecedores já falam, e a exigência vai para
/// `intervening_if`, que `engine/triggers.rs` confere antes de pôr o gatilho na
/// pilha.
///
/// Diferença conhecida com a regra, e assumida: CR 603.4 trata "while" como
/// condição de DISPARO, não de intervenção, e o motor confere `intervening_if`
/// de novo na resolução (`engine/stack.rs`). A divergência só aparece se a
/// exigência deixar de valer entre o disparo e a resolução — para "atacar com
/// três criaturas" isso é a janela dentro do passo de declaração de atacantes,
/// antes de bloqueio ou remoção. Sem esta reescrita a carta não compila de jeito
/// nenhum, o que é pior. (21/08/2026)
fn split_intervening_condition(lower: &str) -> (Cow<'_, str>, Condition) {
    // Batalhão: "~ e pelo menos N outras criaturas atacam" é N+1 criaturas
    // atacando sob seu controle — inclusive a própria fonte, que também está
    // atacando neste instante.
    if let Some(rest) = lower.strip_prefix("whenever ~ and at least ") {
        if let Some((count, tail)) = rest.split_once(" other creatures attack, ") {
            if let Some(total) = parse_word_number(count).and_then(|n| u8::try_from(n + 1).ok()) {
                return (
                    Cow::Owned(format!("whenever ~ attacks, {tail}")),
                    Condition::YouControlAtLeast(total, Filter::Attacking),
                );
            }
        }
    }
    if let Some(rest) = lower.strip_prefix("whenever ~ attacks while you control ") {
        if let Some((phrase, tail)) = rest.split_once(", ") {
            if let Ok(mut sel) = parse_selector_phrase(phrase) {
                sel.owner_scope = Some(PlayerRef::You);
                return (
                    Cow::Owned(format!("whenever ~ attacks, {tail}")),
                    Condition::Exists(sel),
                );
            }
        }
    }
    (Cow::Borrowed(lower), Condition::Always)
}

/// Descrição do objeto que disparou o gatilho, para a anáfora do corpo, ou
/// `None` quando o pronome não pode ser resolvido com fidelidade — e aí a
/// carta continua de fora, que é o resultado certo. Carta que entra na
/// contagem e aponta para o objeto errado joga errado, e isso nenhum teste de
/// cobertura pega.
fn trigger_antecedent(cond: &TriggerCondition, body: &str) -> Option<String> {
    if names_self_before_pronoun(body) {
        return None;
    }
    let selector = event_object(cond)?;
    // "permanent" entra sempre porque todo objeto de evento de campo é um, e é
    // o substantivo que "that permanent" retoma.
    let mut description = describe_filter(&selector.filter);
    description.push_str("permanent");
    Some(description)
}

/// O seletor do objeto que o evento entrega ao gatilho, quando existe.
///
/// A lista é a mesma que o motor preenche em `TriggerContext::trigger_object`
/// (`engine/triggers.rs`), menos duas famílias tiradas de propósito:
///
/// - passo de turno e evento de jogador (ganho de vida, compra) não têm objeto
///   nenhum, e o motor manda `None`;
/// - conjuração e ativação **têm** objeto, mas ele é a mágica na pilha, e no
///   corpo dessas cartas o "it" quase sempre retoma outra coisa: em "whenever
///   you cast a noncreature spell, put a +1/+1 counter on ~. it gains flying"
///   quem ganha voar é `~`, não a mágica.
fn event_object(cond: &TriggerCondition) -> Option<&Selector> {
    use TriggerCondition as T;
    match cond {
        T::EntersBattlefield(s)
        | T::LeavesBattlefield(s)
        | T::Dies(s)
        | T::Sacrificed(s)
        | T::Exiled(s)
        | T::Attacks(s)
        | T::AttacksAlone(s)
        | T::Blocks(s)
        | T::BecomesBlocked(s)
        | T::DealsCombatDamage(s)
        | T::DealsCombatDamageToPlayer(s)
        | T::DealtDamage(s)
        | T::Taps(s)
        | T::Untaps(s)
        | T::CounterAdded(s, _) => Some(s),
        // Gatilho composto só oferece antecedente se TODAS as metades
        // trouxerem objeto: bastaria uma sem para o pronome ficar sem
        // referência justamente no disparo em que o motor não preenche nada.
        // As metades de `self_compound` são todas de `~`, então a primeira
        // descreve as demais.
        T::Any(list) => list
            .iter()
            .all(|c| event_object(c).is_some())
            .then(|| list.first().and_then(event_object))
            .flatten(),
        _ => None,
    }
}

/// Substantivos que o filtro do sujeito diz, para a anáfora com demonstrativo.
/// Filtro que não nomeia tipo nenhum (`~`, "another") sai vazio: aí só "it"
/// retoma, e "that creature" continua reprovando por falta de antecedente
/// declarado.
fn describe_filter(filter: &Filter) -> String {
    match filter {
        Filter::HasType(t) => format!("{} ", type_noun(*t)),
        Filter::HasSubtype(s) => format!("{} ", s.to_lowercase()),
        Filter::And(list) | Filter::Or(list) => list.iter().map(describe_filter).collect(),
        _ => String::new(),
    }
}

fn type_noun(t: CardType) -> &'static str {
    match t {
        CardType::Artifact => "artifact",
        CardType::Battle => "battle",
        CardType::Creature => "creature",
        CardType::Enchantment => "enchantment",
        CardType::Instant => "instant",
        CardType::Land => "land",
        CardType::Planeswalker => "planeswalker",
        CardType::Sorcery => "sorcery",
        CardType::Kindred => "kindred",
    }
}

/// A carta se nomeia antes do pronome? Então o pronome retoma ela, e não o
/// objeto do evento: em "put a +1/+1 counter on ~. it gains flying" quem voa é
/// `~`. Sem esta guarda a anáfora daria a habilidade ao objeto errado.
fn names_self_before_pronoun(body: &str) -> bool {
    let Some(pronoun) = first_pronoun(body) else { return false };
    matches!(body.find('~'), Some(name) if name < pronoun)
}

/// Posição do primeiro "it"/"its" do corpo. Palavra inteira: sem isso "with" e
/// "item" contariam como pronome.
fn first_pronoun(body: &str) -> Option<usize> {
    let mut at = 0usize;
    for word in body.split_whitespace() {
        let start = body[at..].find(word)? + at;
        if matches!(word.trim_matches(|c: char| !c.is_ascii_alphabetic()), "it" | "its") {
            return Some(start);
        }
        at = start + word.len();
    }
    None
}

/// Reconhece o gatilho e devolve também o resto da frase e se ele funciona do
/// cemitério (gatilho de morte precisa disso).
fn parse_trigger_condition(lower: &str) -> Option<(TriggerCondition, &str, bool)> {
    for &rule in registry::TRIGGER_RULES {
        if let Some(found) = rule(lower) {
            return Some(found);
        }
    }
    None
}

fn self_sel() -> Selector {
    Selector::battlefield(Filter::IsSelf)
}

fn after<'a>(lower: &'a str, prefix: &str) -> Option<&'a str> {
    lower.strip_prefix(prefix).map(str::trim)
}

pub(super) fn self_enters_battlefield(lower: &str) -> Option<(TriggerCondition, &str, bool)> {
    for prefix in ["when ~ enters the battlefield, ", "when ~ enters, "] {
        if let Some(rest) = after(lower, prefix) {
            return Some((TriggerCondition::EntersBattlefield(self_sel()), rest, false));
        }
    }
    None
}

pub(super) fn self_dies(lower: &str) -> Option<(TriggerCondition, &str, bool)> {
    let rest = after(lower, "when ~ dies, ")?;
    Some((TriggerCondition::Dies(self_sel()), rest, true))
}

pub(super) fn self_leaves_battlefield(lower: &str) -> Option<(TriggerCondition, &str, bool)> {
    let rest = after(lower, "when ~ leaves the battlefield, ")?;
    Some((TriggerCondition::LeavesBattlefield(self_sel()), rest, true))
}

pub(super) fn self_attacks(lower: &str) -> Option<(TriggerCondition, &str, bool)> {
    let rest = after(lower, "whenever ~ attacks, ")?;
    Some((TriggerCondition::Attacks(self_sel()), rest, false))
}

pub(super) fn self_blocks(lower: &str) -> Option<(TriggerCondition, &str, bool)> {
    let rest = after(lower, "whenever ~ blocks, ")?;
    Some((TriggerCondition::Blocks(self_sel()), rest, false))
}

pub(super) fn self_becomes_blocked(lower: &str) -> Option<(TriggerCondition, &str, bool)> {
    let rest = after(lower, "whenever ~ becomes blocked, ")?;
    Some((TriggerCondition::BecomesBlocked(self_sel()), rest, false))
}

pub(super) fn self_deals_combat_damage_to_player(
    lower: &str,
) -> Option<(TriggerCondition, &str, bool)> {
    let rest = after(lower, "whenever ~ deals combat damage to a player, ")?;
    Some((TriggerCondition::DealsCombatDamageToPlayer(self_sel()), rest, false))
}

pub(super) fn self_becomes_tapped(lower: &str) -> Option<(TriggerCondition, &str, bool)> {
    let rest = after(lower, "whenever ~ becomes tapped, ")?;
    Some((TriggerCondition::Taps(self_sel()), rest, false))
}

pub(super) fn beginning_of_upkeep(lower: &str) -> Option<(TriggerCondition, &str, bool)> {
    for (prefix, who) in [
        ("at the beginning of your upkeep, ", PlayerRef::You),
        ("at the beginning of each upkeep, ", PlayerRef::Each),
        ("at the beginning of each player's upkeep, ", PlayerRef::Each),
    ] {
        if let Some(rest) = after(lower, prefix) {
            return Some((TriggerCondition::BeginningOfUpkeep(who), rest, false));
        }
    }
    None
}

pub(super) fn beginning_of_your_end_step(lower: &str) -> Option<(TriggerCondition, &str, bool)> {
    let rest = after(lower, "at the beginning of your end step, ")?;
    Some((TriggerCondition::BeginningOfEndStep(PlayerRef::You), rest, false))
}

pub(super) fn beginning_of_your_combat(lower: &str) -> Option<(TriggerCondition, &str, bool)> {
    let rest = after(lower, "at the beginning of combat on your turn, ")?;
    Some((TriggerCondition::BeginningOfCombat(PlayerRef::You), rest, false))
}

pub(super) fn beginning_of_each_end_step(lower: &str) -> Option<(TriggerCondition, &str, bool)> {
    let rest = after(lower, "at the beginning of each end step, ")?;
    Some((TriggerCondition::BeginningOfEndStep(PlayerRef::Each), rest, false))
}

pub(super) fn beginning_of_your_draw_step(lower: &str) -> Option<(TriggerCondition, &str, bool)> {
    let rest = after(lower, "at the beginning of your draw step, ")?;
    Some((TriggerCondition::BeginningOfDrawStep(PlayerRef::You), rest, false))
}

pub(super) fn beginning_of_your_precombat_main(
    lower: &str,
) -> Option<(TriggerCondition, &str, bool)> {
    let rest = after(lower, "at the beginning of your precombat main phase, ")?;
    Some((TriggerCondition::BeginningOfPrecombatMain(PlayerRef::You), rest, false))
}

/// "Whenever you cast a creature spell, ..."
pub(super) fn whenever_you_cast(lower: &str) -> Option<(TriggerCondition, &str, bool)> {
    let body = lower.strip_prefix("whenever ")?;
    let (subject, rest) = body.split_once(" cast ").or(body.split_once(" casts "))?;
    if subject != "you" {
        return None;
    }
    let (what, rest) = rest.split_once(", ")?;
    let spell = what.strip_suffix(" spell")?;
    let mut sel = parse_selector_phrase(spell).ok()?;
    sel.zone = ZoneScope::Stack;
    sel.owner_scope = Some(PlayerRef::You);
    Some((TriggerCondition::SpellCast(sel), rest.trim(), false))
}

/// "Whenever another creature you control enters, ..."
pub(super) fn whenever_enters(lower: &str) -> Option<(TriggerCondition, &str, bool)> {
    let body = lower.strip_prefix("whenever ")?;
    let (subject, rest) = body.split_once(" enters, ")?;
    let sel = parse_selector_phrase(subject).ok()?;
    Some((TriggerCondition::EntersBattlefield(sel), rest.trim(), false))
}

/// "Whenever another creature you control dies, ..."
pub(super) fn whenever_dies(lower: &str) -> Option<(TriggerCondition, &str, bool)> {
    let body = lower.strip_prefix("whenever ")?;
    let (subject, rest) = body.split_once(" dies, ")?;
    let sel = parse_selector_phrase(subject).ok()?;
    Some((TriggerCondition::Dies(sel), rest.trim(), false))
}

// ---------------------------------------------------------------------------
// Sujeito livre, gatilho composto, estrutura de turno e conjuração
// ---------------------------------------------------------------------------

/// Sujeito de gatilho quando ele não é só `~`.
///
/// Aceita também "~ or another X you control": a carta só usa essa redação
/// quando ela própria satisfaz o filtro, então o conjunto descrito é exatamente
/// "X you control" — repetir `~` dentro do seletor não mudaria quem casa.
fn subject(phrase: &str) -> Option<Selector> {
    let phrase = phrase.trim();
    let phrase = phrase.strip_prefix("~ or another ").unwrap_or(phrase);
    parse_selector_phrase(phrase).ok()
}

type EventBuild = fn(Selector) -> TriggerCondition;

/// O que vem depois do sujeito, com o construtor da condição e se a forma é de
/// saída do campo. Detalhe redundante ganha linha própria em vez de recorte:
/// "blocks a creature" é o mesmo evento que "blocks", porque todo atacante é
/// criatura.
const EVENT_TAILS: &[(&str, EventBuild, bool)] = &[
    (" attacks alone, ", TriggerCondition::AttacksAlone, false),
    (" attacks, ", TriggerCondition::Attacks, false),
    (" blocks a creature, ", TriggerCondition::Blocks, false),
    (" blocks, ", TriggerCondition::Blocks, false),
    (" becomes blocked by a creature, ", TriggerCondition::BecomesBlocked, false),
    (" becomes blocked, ", TriggerCondition::BecomesBlocked, false),
    (" becomes tapped, ", TriggerCondition::Taps, false),
    (" becomes untapped, ", TriggerCondition::Untaps, false),
    (" is dealt damage, ", TriggerCondition::DealtDamage, false),
    (" deals combat damage to a player, ", TriggerCondition::DealsCombatDamageToPlayer, false),
    // Dano de combate a jogador só existe indo do atacante ao jogador defensor,
    // que é sempre oponente de quem controla a fonte (CR 506.2/510.1) — a
    // redação "an opponent" descreve exatamente o mesmo evento.
    (" deals combat damage to an opponent, ", TriggerCondition::DealsCombatDamageToPlayer, false),
    (" enters the battlefield, ", TriggerCondition::EntersBattlefield, false),
    (" enters, ", TriggerCondition::EntersBattlefield, false),
    (" dies, ", TriggerCondition::Dies, true),
    // "Ir para o cemitério vindo do campo" é o evento que o motor emite como
    // `GameEvent::Died` (`engine/turn.rs`, CR 700.4 lido do evento já
    // substituído): vale para permanente de qualquer tipo, e não só criatura.
    // "Morrer" é o nome que a variante do IR tem; o evento é este.
    (" is put into a graveyard from the battlefield, ", TriggerCondition::Dies, true),
    (" leaves the battlefield, ", TriggerCondition::LeavesBattlefield, true),
];

/// Evento de permanente com sujeito livre: "whenever a creature you control
/// attacks, ...". Fecha a tabela porque é a forma mais gulosa — só enxerga o
/// que todos os reconhecedores específicos recusaram.
pub(super) fn subject_permanent_event(lower: &str) -> Option<(TriggerCondition, &str, bool)> {
    let body = lower.strip_prefix("whenever ").or_else(|| lower.strip_prefix("when "))?;
    for &(tail, build, leaves) in EVENT_TAILS {
        let Some(cut) = body.find(tail) else { continue };
        let Some(sel) = subject(&body[..cut]) else { continue };
        // Só a própria carta segue disparando de fora do campo (CR 603.6c);
        // "whenever another creature you control dies" precisa dela viva.
        let from_graveyard = leaves && sel.filter == Filter::IsSelf;
        return Some((build(sel), body[cut + tail.len()..].trim(), from_graveyard));
    }
    None
}

/// "Whenever one or more +1/+1 counters are put on ~, ..." — o motor emite
/// `GameEvent::CountersAdded` com a quantidade, então "um ou mais" casa com um
/// disparo só, que é o que a carta manda.
///
/// Tem linha própria em `registry::TRIGGER_RULES`, imediatamente antes de
/// `subject_permanent_event`: o sujeito vem DEPOIS do verbo e por isso não cabe
/// em `EVENT_TAILS`, mas a forma é gulosa do mesmo jeito e precisa ser tentada
/// antes dela. (21/08/2026)
///
/// A redação "whenever you put ... on" fica de fora de propósito: ela exige que
/// tenha sido VOCÊ a pôr o marcador, e o evento do motor não guarda quem pôs —
/// compilá-la daria uma carta que dispara também com marcador do oponente.
pub(super) fn counters_put_on(lower: &str) -> Option<(TriggerCondition, &str, bool)> {
    let body = lower.strip_prefix("whenever ")?;
    let body = body
        .strip_prefix("one or more ")
        .or_else(|| body.strip_prefix("a "))
        .or_else(|| body.strip_prefix("an "))?;
    let (kind_word, tail) = body
        .split_once(" counters are put on ")
        .or_else(|| body.split_once(" counter is put on "))?;
    let kind = counter_kind(kind_word)?;
    let (who, rest) = tail.split_once(", ")?;
    let sel = subject(who)?;
    Some((TriggerCondition::CounterAdded(sel, kind), rest.trim(), false))
}

/// Um evento simples de `~`, para montar gatilho composto.
fn self_event(word: &str) -> Option<TriggerCondition> {
    let c = match word {
        "enters" | "enters the battlefield" => TriggerCondition::EntersBattlefield(self_sel()),
        "attacks" => TriggerCondition::Attacks(self_sel()),
        "blocks" => TriggerCondition::Blocks(self_sel()),
        "becomes blocked" => TriggerCondition::BecomesBlocked(self_sel()),
        "becomes tapped" => TriggerCondition::Taps(self_sel()),
        "becomes untapped" => TriggerCondition::Untaps(self_sel()),
        "dies" | "is put into a graveyard from the battlefield" => {
            TriggerCondition::Dies(self_sel())
        }
        "leaves the battlefield" => TriggerCondition::LeavesBattlefield(self_sel()),
        _ => return None,
    };
    Some(c)
}

/// Corta o detalhe redundante do evento: todo bloqueador e todo atacante é
/// criatura.
fn trim_event(word: &str) -> &str {
    let w = word.trim();
    for suffix in [" by a creature", " a creature"] {
        if let Some(head) = w.strip_suffix(suffix) {
            return head;
        }
    }
    w
}

/// "Whenever ~ enters or attacks, ..." — duas condições numa frase só, que o IR
/// representa com `Any`. Exige que TODAS as metades sejam evento conhecido:
/// aceitar metade viraria gatilho que dispara menos do que a carta manda.
pub(super) fn self_compound(lower: &str) -> Option<(TriggerCondition, &str, bool)> {
    let body = lower.strip_prefix("whenever ~ ").or_else(|| lower.strip_prefix("when ~ "))?;
    let (clause, rest) = body.split_once(", ")?;
    if !clause.contains(" or ") {
        return None;
    }
    let mut parts = Vec::new();
    for word in clause.split(" or ") {
        parts.push(self_event(trim_event(word))?);
    }
    let from_graveyard = parts
        .iter()
        .any(|c| matches!(c, TriggerCondition::Dies(_) | TriggerCondition::LeavesBattlefield(_)));
    Some((TriggerCondition::Any(parts), rest.trim(), from_graveyard))
}

/// Passos e fases além dos que já têm reconhecedor próprio. O sintagma é
/// comparado inteiro: "the end step of enchanted creature's controller" fala do
/// turno de outro jogador e tem de continuar não reconhecido.
pub(super) fn beginning_of_step(lower: &str) -> Option<(TriggerCondition, &str, bool)> {
    use PlayerRef::{Each, Opponents, You};
    let (clause, rest) = lower.strip_prefix("at the beginning of ")?.split_once(", ")?;
    // "at the beginning of the upkeep of enchanted creature's controller": o
    // passo é o de sempre; quem muda é o dono do turno. `ControllerOf(Attached)`
    // é a mesma leitura de `attached_to` que `engine/query.rs` faz para a
    // estática da aura, e `step_ctx` já compara o jogador ativo com ela.
    if let Some(cond) = step_of_attached(clause) {
        return Some((cond, rest.trim(), false));
    }
    let cond = match clause {
        "each opponent's upkeep" => TriggerCondition::BeginningOfUpkeep(Opponents),
        "each opponent's draw step" | "each other player's draw step" => {
            TriggerCondition::BeginningOfDrawStep(Opponents)
        }
        "each opponent's end step" => TriggerCondition::BeginningOfEndStep(Opponents),
        "each player's draw step" | "each draw step" => {
            TriggerCondition::BeginningOfDrawStep(Each)
        }
        "each player's end step" | "the end step" => TriggerCondition::BeginningOfEndStep(Each),
        "each player's first main phase" | "each player's precombat main phase" => {
            TriggerCondition::BeginningOfPrecombatMain(Each)
        }
        "your first main phase" => TriggerCondition::BeginningOfPrecombatMain(You),
        "each combat" | "combat on each player's turn" => TriggerCondition::BeginningOfCombat(Each),
        "combat on each opponent's turn" => TriggerCondition::BeginningOfCombat(Opponents),
        "your combat step" => TriggerCondition::BeginningOfCombat(You),
        "the end of combat step" => TriggerCondition::EndOfCombat(Each),
        _ => return None,
    };
    Some((cond, rest.trim(), false))
}

/// Passo dito no turno do controlador do que esta aura/equipamento prende.
fn step_of_attached(clause: &str) -> Option<TriggerCondition> {
    let (step, whose) = clause.split_once(" of ")?;
    let who = attached_controller(whose)?;
    let cond = match step {
        "the upkeep" => TriggerCondition::BeginningOfUpkeep(who),
        "the draw step" => TriggerCondition::BeginningOfDrawStep(who),
        "the end step" => TriggerCondition::BeginningOfEndStep(who),
        "the first main phase" | "the precombat main phase" => {
            TriggerCondition::BeginningOfPrecombatMain(who)
        }
        _ => return None,
    };
    Some(cond)
}

/// "enchanted creature's controller" / "equipped creature's controller".
///
/// O substantivo depois do adjetivo é descartado pelo mesmo motivo que em
/// `parse_selector_phrase`: a aura só é legal presa ao que ela pode encantar, e
/// guardar o tipo aqui daria duas fontes para a mesma regra.
fn attached_controller(phrase: &str) -> Option<PlayerRef> {
    let core = phrase.strip_suffix("'s controller")?;
    let anexado = core.starts_with("enchanted ") || core.starts_with("equipped ");
    anexado.then(|| PlayerRef::ControllerOf(Box::new(ObjRef::Attached)))
}

/// Eventos que acontecem com o jogador, não com um permanente. Comparação do
/// sintagma inteiro: "whenever you gain life for the first time each turn" tem
/// contagem que o IR não guarda e precisa continuar de fora.
pub(super) fn player_event(lower: &str) -> Option<(TriggerCondition, &str, bool)> {
    use PlayerRef::{Each, Opponents, You};
    let (clause, rest) = lower.strip_prefix("whenever ")?.split_once(", ")?;
    // Sacrificar é ação do jogador, e o motor emite `GameEvent::Sacrificed`
    // tanto no pagamento de custo (`engine/cast.rs`) quanto no efeito
    // (`engine/resolve.rs`). Só se sacrifica o que se controla (CR 701.17a),
    // então o dono do seletor é sempre `You`.
    if let Some(phrase) = clause.strip_prefix("you sacrifice ") {
        if let Some(mut sel) = subject(phrase) {
            sel.owner_scope = Some(PlayerRef::You);
            // Mesma regra de `subject_permanent_event`: só a própria carta
            // segue disparando de fora do campo (CR 603.6c). Deixar `true` para
            // um seletor livre faria a habilidade disparar para sempre do
            // cemitério, porque `zone_allows` libera a zona inteira.
            let from_graveyard = sel.filter == Filter::IsSelf;
            return Some((TriggerCondition::Sacrificed(sel), rest.trim(), from_graveyard));
        }
    }
    let cond = match clause {
        "you gain life" => TriggerCondition::LifeGained(You),
        "an opponent gains life" => TriggerCondition::LifeGained(Opponents),
        "a player gains life" => TriggerCondition::LifeGained(Each),
        "you lose life" => TriggerCondition::LifeLost(You),
        "an opponent loses life" => TriggerCondition::LifeLost(Opponents),
        "a player loses life" => TriggerCondition::LifeLost(Each),
        "you draw a card" => TriggerCondition::CardDrawn(You),
        "an opponent draws a card" => TriggerCondition::CardDrawn(Opponents),
        "a player draws a card" => TriggerCondition::CardDrawn(Each),
        "you discard a card" => TriggerCondition::CardDiscarded(You),
        "an opponent discards a card" => TriggerCondition::CardDiscarded(Opponents),
        "a player discards a card" => TriggerCondition::CardDiscarded(Each),
        "you play a land" => TriggerCondition::LandPlayed(You),
        "an opponent plays a land" => TriggerCondition::LandPlayed(Opponents),
        "a player plays a land" => TriggerCondition::LandPlayed(Each),
        _ => return None,
    };
    Some((cond, rest.trim(), false))
}

/// Uma palavra do sintagma que descreve a mágica conjurada. Vocabulário
/// fechado: palavra desconhecida derruba o reconhecimento inteiro em vez de
/// virar filtro frouxo, que faria o gatilho disparar com a mágica errada.
fn spell_word(word: &str) -> Option<Filter> {
    let by_type = |t: CardType| Some(Filter::HasType(t));
    match word {
        "creature" => by_type(CardType::Creature),
        "artifact" => by_type(CardType::Artifact),
        "enchantment" => by_type(CardType::Enchantment),
        "instant" => by_type(CardType::Instant),
        "sorcery" => by_type(CardType::Sorcery),
        "planeswalker" => by_type(CardType::Planeswalker),
        "battle" => by_type(CardType::Battle),
        "legendary" => Some(Filter::HasSupertype(Supertype::Legendary)),
        "multicolored" => Some(Filter::Multicolored),
        "colorless" => Some(Filter::Colorless),
        "noncreature" => Some(Filter::Not(Box::new(Filter::HasType(CardType::Creature)))),
        "nonartifact" => Some(Filter::Not(Box::new(Filter::HasType(CardType::Artifact)))),
        _ => {
            if let Some(color) = word.strip_prefix("non").and_then(color_by_name) {
                return Some(Filter::Not(Box::new(Filter::HasColor(color))));
            }
            if let Some(color) = color_by_name(word) {
                return Some(Filter::HasColor(color));
            }
            // Subtipo de mágica: "whenever you cast a Spirit or Arcane spell".
            // Continua vocabulário fechado — quem fecha é a lista de subtipos
            // de `selector`, e palavra fora dela derruba o reconhecimento
            // inteiro como antes.
            subtype_of(word).map(Filter::HasSubtype)
        }
    }
}

fn spell_word_group(phrase: &str) -> Option<Filter> {
    let mut parts = Vec::new();
    for word in phrase.split_whitespace() {
        if matches!(word, "a" | "an" | "the") {
            continue;
        }
        parts.push(spell_word(word)?);
    }
    Some(match parts.len() {
        0 => Filter::Any,
        1 => parts.remove(0),
        _ => Filter::And(parts),
    })
}

/// Sintagma inteiro da mágica conjurada, com o substantivo "spell" e o
/// qualificador de " with " / " without ".
///
/// O qualificador é separado ANTES de tirar "spell" porque em "a spell with
/// mana value 4 or greater" o substantivo está no meio da frase, fora do
/// alcance de `strip_suffix`. Quem reconhece a cauda é `compile::selector`, o
/// mesmo léxico do sintagma de permanente — vocabulário duplicado aqui poderia
/// divergir dele. (21/08/2026)
fn cast_spell_filter(phrase: &str) -> Option<Filter> {
    for (separator, negated) in [(" without ", true), (" with ", false)] {
        if let Some((head, tail)) = phrase.split_once(separator) {
            let base = cast_spell_filter(head)?;
            let qualifier = parse_with_qualifier(tail).ok()?;
            let qualifier =
                if negated { Filter::Not(Box::new(qualifier)) } else { qualifier };
            return Some(Filter::And(vec![base, qualifier]));
        }
    }
    spell_filter(phrase.strip_suffix(" spell")?)
}

/// "an instant or sorcery" — disjunção de sintagmas simples.
fn spell_filter(phrase: &str) -> Option<Filter> {
    if !phrase.contains(" or ") {
        return spell_word_group(phrase);
    }
    let mut alts = Vec::new();
    for part in phrase.split(" or ") {
        alts.push(spell_word_group(part)?);
    }
    Some(Filter::Or(alts))
}

/// "Whenever a player casts a noncreature spell, ..." — quem conjura e o quê.
/// Sem sintagma de dono o gatilho vale para qualquer jogador, que é justamente
/// o que "a player" diz.
pub(super) fn casts_spell(lower: &str) -> Option<(TriggerCondition, &str, bool)> {
    let body = lower.strip_prefix("whenever ")?;
    let (who, rest) = body.split_once(" casts ").or_else(|| body.split_once(" cast "))?;
    let owner_scope = match who {
        "you" => Some(PlayerRef::You),
        "an opponent" => Some(PlayerRef::Opponents),
        "a player" => None,
        _ => return None,
    };
    let (what, rest) = rest.split_once(", ")?;
    let filter = cast_spell_filter(what)?;
    let sel = Selector { zone: ZoneScope::Stack, filter, owner_scope, max: None };
    Some((TriggerCondition::SpellCast(sel), rest.trim(), false))
}

// ---------------------------------------------------------------------------
// Testes do léxico
// ---------------------------------------------------------------------------

#[cfg(test)]
mod lexico_tests {
    use super::*;
    use mtg_core::types::CounterKind;

    fn gatilho(text: &str) -> TriggeredAbility {
        match parse_triggered(text, text).expect("gatilho reprovou").into_iter().next() {
            Some(Ability::Triggered(t)) => t,
            _ => panic!("frase não virou habilidade disparada: {text}"),
        }
    }

    fn nao_reconhecido(text: &str) -> bool {
        parse_triggered(text, text).map(|a| a.is_empty()).unwrap_or(false)
    }

    /// "Ir para o cemitério vindo do campo" é o mesmo evento que "morrer" —
    /// `engine/turn.rs` emite `GameEvent::Died` para permanente de qualquer
    /// tipo, e é por isso que a redação longa pode usar a mesma variante.
    #[test]
    fn cemiterio_vindo_do_campo_e_o_evento_de_morte() {
        let proprio = gatilho("when ~ is put into a graveyard from the battlefield, draw a card");
        assert_eq!(proprio.trigger, TriggerCondition::Dies(self_sel()));
        assert!(
            proprio.triggers_from_graveyard,
            "a própria carta precisa disparar já do cemitério (CR 603.6c)"
        );

        let alheio =
            gatilho("whenever an artifact is put into a graveyard from the battlefield, draw a card");
        assert_eq!(
            alheio.trigger,
            TriggerCondition::Dies(Selector::battlefield(Filter::HasType(CardType::Artifact)))
        );
        assert!(
            !alheio.triggers_from_graveyard,
            "gatilho de sujeito livre exige a fonte no campo, senão dispararia para sempre do cemitério"
        );

        let composto =
            gatilho("when ~ enters or is put into a graveyard from the battlefield, draw a card");
        assert_eq!(
            composto.trigger,
            TriggerCondition::Any(vec![
                TriggerCondition::EntersBattlefield(self_sel()),
                TriggerCondition::Dies(self_sel()),
            ])
        );
    }

    /// Sacrificar exige controlar (CR 701.17a), então o seletor sai com dono
    /// `You` mesmo quando a frase não o diz.
    #[test]
    fn sacrificio_do_jogador_vira_evento_de_sacrificio() {
        let t = gatilho("whenever you sacrifice another permanent, draw a card");
        let TriggerCondition::Sacrificed(sel) = t.trigger else {
            panic!("não virou evento de sacrifício")
        };
        assert_eq!(sel.owner_scope, Some(PlayerRef::You));
        assert_eq!(sel.filter, Filter::And(vec![Filter::IsOther, Filter::Any]));
        assert!(!t.triggers_from_graveyard);
    }

    /// O motor emite `CountersAdded` com a quantidade, então "um ou mais" casa
    /// com um disparo só. Já "whenever YOU put" exige saber quem pôs, coisa que
    /// o evento não guarda — e por isso continua de fora.
    #[test]
    fn marcadores_postos_no_permanente() {
        let t = gatilho("whenever one or more +1/+1 counters are put on ~, draw a card");
        assert_eq!(
            t.trigger,
            TriggerCondition::CounterAdded(self_sel(), CounterKind::PlusOnePlusOne)
        );
        assert!(nao_reconhecido(
            "whenever you put one or more +1/+1 counters on a creature you control, draw a card"
        ));
    }

    /// O qualificador vem depois do substantivo "spell", fora do alcance de
    /// `strip_suffix` — era isto que derrubava a família inteira.
    #[test]
    fn qualificador_da_magica_conjurada() {
        let t = gatilho("whenever you cast a spell with mana value 4 or greater, draw a card");
        let TriggerCondition::SpellCast(sel) = t.trigger else { panic!("não virou conjuração") };
        assert_eq!(sel.owner_scope, Some(PlayerRef::You));
        assert_eq!(
            sel.filter,
            Filter::And(vec![Filter::Any, Filter::ManaValueAtLeast(4)])
        );

        let tipado =
            gatilho("whenever you cast a creature spell with mana value 5 or greater, draw a card");
        let TriggerCondition::SpellCast(sel) = tipado.trigger else { panic!("não virou conjuração") };
        assert_eq!(
            sel.filter,
            Filter::And(vec![
                Filter::HasType(CardType::Creature),
                Filter::ManaValueAtLeast(5),
            ])
        );
    }

    /// Batalhão: `~` mais duas outras é três criaturas atacando sob seu
    /// controle, e a exigência vai para `intervening_if`.
    #[test]
    fn batalhao_vira_evento_de_ataque_com_condicao() {
        let t = gatilho("whenever ~ and at least two other creatures attack, draw a card");
        assert_eq!(t.trigger, TriggerCondition::Attacks(self_sel()));
        assert_eq!(
            t.intervening_if,
            Condition::YouControlAtLeast(3, Filter::Attacking)
        );

        let enquanto = gatilho("whenever ~ attacks while you control a goblin, draw a card");
        assert_eq!(enquanto.trigger, TriggerCondition::Attacks(self_sel()));
        let Condition::Exists(sel) = enquanto.intervening_if else {
            panic!("a exigência não virou condição de existência")
        };
        assert_eq!(sel.owner_scope, Some(PlayerRef::You));
        assert_eq!(sel.filter, Filter::HasSubtype("Goblin".to_string()));
    }

    /// A aura marca o passo no turno de quem controla o que ela encanta.
    #[test]
    fn passo_no_turno_do_controlador_do_encantado() {
        let t = gatilho("at the beginning of the upkeep of enchanted creature's controller, draw a card");
        assert_eq!(
            t.trigger,
            TriggerCondition::BeginningOfUpkeep(PlayerRef::ControllerOf(Box::new(
                ObjRef::Attached
            )))
        );
    }

    /// Dano de combate a jogador só vai do atacante ao jogador defensor, que é
    /// sempre oponente — as duas redações descrevem o mesmo evento.
    #[test]
    fn dano_de_combate_a_oponente() {
        let t = gatilho("whenever ~ deals combat damage to an opponent, draw a card");
        assert_eq!(t.trigger, TriggerCondition::DealsCombatDamageToPlayer(self_sel()));
    }
}
