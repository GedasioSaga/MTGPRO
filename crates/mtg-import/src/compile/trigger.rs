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
use mtg_core::ir::{Condition, Effect, Filter, ModalOption, ObjRef, PlayerRef, Selector, Value, ZoneScope};
use mtg_core::types::{CardType, Supertype};

use crate::parse::{parse_word_number, Parsed};

use super::counters::counter_kind;
use super::effect::parse_effect_block;
use super::registry;
use super::selector::{
    parse_selector_phrase, parse_with_qualifier, push_player_count_antecedent,
    push_trigger_antecedent, subtype_of,
};
use super::targets::Targets;
use super::text::color_by_name;

pub(super) fn parse_triggered(lower: &str, original: &str) -> Parsed<Vec<Ability>> {
    let normalized = normalize_self_subject(lower);
    // "This ability triggers only once each turn." impresso como FRASE À
    // PARTE no fim do parágrafo (CR 603.3), e não como cláusula dentro da
    // oração do gatilho — por isso sai ANTES de tudo, e não dentro de
    // `strip_once_per_turn`, que só olha a oração. Sem tirar esta frase daqui,
    // `parse_effect_block` a recebia como se fosse mais um EFEITO: nenhum
    // `SENTENCE_RULE` entende "this ability triggers only once each turn"
    // como algo que se executa em partida, porque não é efeito — é RESTRIÇÃO
    // de disparo, o mesmo campo `once_per_turn` que a habilidade já carrega.
    // Medido sobre o catálogo: 125 cartas usam esta frase, e nenhuma delas era
    // jogável antes desta regra. (28/08/2026)
    let (normalized, once_per_turn_suffix) = strip_once_per_turn_suffix(normalized);
    // "Um ou mais X fizeram evento" com o teto acima é observacionalmente
    // idêntico a "X fez evento" (singular) com o MESMO teto: o motor dispara
    // por objeto, não por lote, mas o teto barra a segunda ativação da mesma
    // vez (e de qualquer vez seguinte no turno) — não importa se um objeto
    // satisfez o evento ou cinco ao mesmo tempo, o resultado em partida é o
    // mesmo, uma vez só. SEM o teto isto seria falso (um lote simultâneo
    // dispararia o efeito uma vez por objeto, e não uma vez pelo lote), e por
    // isso a reescrita só roda quando `once_per_turn_suffix` já confirmou o
    // teto. (28/08/2026)
    let normalized =
        if once_per_turn_suffix { singularize_one_or_more(normalized) } else { normalized };
    let (clause, intervening_if) = split_intervening_condition(&normalized);
    let (clause, once_per_turn_clause) = strip_once_per_turn(clause);
    let once_per_turn = once_per_turn_suffix || once_per_turn_clause;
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
    // "That player" sem alvo declarado só tem referente DENTRO de corpo de
    // gatilho, onde o jogador do evento existe (`PlayerRef::TriggerPlayer`).
    // Numa mágica solta não existe, e sem este sinal `targets.rs` não tem como
    // distinguir os dois: já foi tentado sem ele e revertido, porque fazia
    // "that player discards a card" compilar e não fazer NADA em partida.
    // Cada habilidade tem sua própria `Targets`, então o sinal não vaza.
    targets.mark_trigger_body();
    // "They"/"their"/"that player" como DONO de um conjunto contado ou de um
    // filtro de alvo ("destroy target artifact **that player** controls",
    // "the number of cards in **their** hand") apontam, por padrão, para quem
    // disparou — o mesmo `PlayerRef::TriggerPlayer` que a vítima de "that
    // player" já lê duas linhas acima. `effect_player::parse_player_sentence`
    // troca este antecedente por um mais específico quando a PRÓPRIA frase
    // escolhe sujeito ("target player loses 1 life for each artifact they
    // control"); aqui é só o padrão para quando nada mais escolheu. Sinal vale
    // só enquanto ESTE corpo é compilado, como todos os outros desta função.
    let _count_antecedent = push_player_count_antecedent(&PlayerRef::TriggerPlayer);
    // "That much"/"that many" sem passo anterior nesta resolução só pode
    // significar a magnitude do EVENTO que disparou o gatilho (Boros
    // Reckoner) quando a própria condição de disparo carrega essa magnitude —
    // ver `trigger_carries_magnitude` e `amount::that_quantity`. Como
    // `_antecedent` acima, o sinal vale só enquanto o corpo desta habilidade
    // está sendo compilado.
    let _trigger_amount =
        trigger_carries_magnitude(&trigger).then(super::amount::allow_trigger_amount);
    let effect = parse_effect_block(body, &mut targets)?;
    // "That creature"/"it" em certas famílias de gatilho nomeia um objeto
    // DIFERENTE da fonte, mesmo que `selector.rs` só saiba resolver antecedente
    // como `ObjRef::TriggerObject` (o único caminho que atende toda a família
    // de gatilhos, inclusive "it" apontando para a própria fonte em "whenever
    // ~ enters, ... it gains flying"). A troca certa depende da CONDIÇÃO de
    // disparo, não do texto, e por isso mora aqui, depois que o efeito já foi
    // compilado pelo caminho normal — ver `self_combat_condition`,
    // `combat_damage_condition` e `becomes_target_condition`.
    //
    // Bloqueio e dano de combate exigem a guarda textual "that creature":
    // nessas duas famílias "it" às vezes legitimamente continua sendo a fonte
    // (Jungle Wurm: "it gets -1/-1 ... for each creature blocking it"), e
    // trocar sem olhar o texto quebraria esse caso. `becomes_target_condition`
    // não tem essa guarda: ali `TriggerObject` é o ITEM DE PILHA que alvejou,
    // nunca a fonte, e nenhuma leitura legítima do pronome fica nele.
    let precisa_trocar_para_vitima = (self_combat_condition(&trigger)
        || combat_damage_condition(&trigger))
        && body.contains("that creature");
    let effect = if precisa_trocar_para_vitima || becomes_target_condition(&trigger) {
        retarget_to_trigger_source(effect)
    } else {
        effect
    };
    Ok(vec![Ability::Triggered(TriggeredAbility {
        trigger,
        intervening_if,
        targets: targets.specs,
        effect,
        optional,
        once_per_turn,
        triggers_from_graveyard: from_graveyard,
        text: original.to_string(),
    })])
}

/// "... pela primeira vez cada turno" não é condição de DISPARO — é limite de
/// quantas vezes ele soa, e o motor já guarda isso como `once_per_turn`
/// (`engine/triggers.rs`, zerado no começo do turno pelo teste
/// `once_per_turn_zera_no_comeco_do_turno`). Tirar a frase da cláusula do
/// gatilho devolve o resto ao vocabulário que os reconhecedores já falam —
/// sem isto "whenever ~ becomes the target of a spell or ability you control
/// for the first time each turn" nunca bateria com nenhum reconhecedor,
/// porque a frase não termina onde eles esperam.
///
/// A marca precisa fechar a PRÓPRIA oração do gatilho: vírgula antes dela
/// seria ela falando de outra coisa dentro do corpo, e aí a frase segue
/// intocada. (24/08/2026)
fn strip_once_per_turn(clause: Cow<'_, str>) -> (Cow<'_, str>, bool) {
    const MARKER: &str = " for the first time each turn";
    let Some(cut) = clause.find(MARKER) else { return (clause, false) };
    if clause[..cut].contains(", ") {
        return (clause, false);
    }
    let mut owned = clause.into_owned();
    owned.replace_range(cut..cut + MARKER.len(), "");
    (Cow::Owned(owned), true)
}

/// "Whenever X, EFEITO. This ability triggers only once each turn." — a
/// mesma trava de `strip_once_per_turn`, só que impressa como frase própria
/// no fim do parágrafo em vez de cláusula dentro da oração do gatilho (CR
/// 603.3 permite as duas formas). `text::paragraphs` já cortou o ponto final
/// do parágrafo inteiro antes daqui, então a frase, quando existe, é
/// literalmente o SUFIXO do texto — não precisa achar vírgula nem checar o
/// que sobra depois dela.
fn strip_once_per_turn_suffix(lower: Cow<'_, str>) -> (Cow<'_, str>, bool) {
    const SUFFIX: &str = ". this ability triggers only once each turn";
    match lower {
        Cow::Borrowed(s) => match s.strip_suffix(SUFFIX) {
            Some(rest) => (Cow::Owned(rest.to_string()), true),
            None => (Cow::Borrowed(s), false),
        },
        Cow::Owned(mut s) => {
            if s.ends_with(SUFFIX) {
                s.truncate(s.len() - SUFFIX.len());
                (Cow::Owned(s), true)
            } else {
                (Cow::Owned(s), false)
            }
        }
    }
}

/// Tira "one or more " do sujeito e devolve o verbo ao singular — a MESMA
/// forma que os reconhecedores de sujeito livre já falam ("another creature
/// **dies**", não "creatures **die**"). Só o verbo no INÍCIO da oração conta:
/// "whenever you discard one or more cards" tem a marca depois do verbo,
/// modificando o OBJETO de "discard", não o sujeito do gatilho — esse caso
/// pede reescrita própria e fica de fora desta rodada (ver `ficou_de_fora`).
/// Chamada só quando `strip_once_per_turn_suffix` já confirmou o teto de uma
/// vez por turno, que é o que torna a troca de lote por objeto único segura.
fn singularize_one_or_more(lower: Cow<'_, str>) -> Cow<'_, str> {
    const MARKERS: &[(&str, &str)] = &[
        (" enter the battlefield, ", " enters the battlefield, "),
        (" enter, ", " enters, "),
        (" die, ", " dies, "),
        (" attack, ", " attacks, "),
        (" block, ", " blocks, "),
        (" leave the battlefield, ", " leaves the battlefield, "),
    ];
    for prefix in ["whenever ", "when "] {
        let Some(rest) = lower.strip_prefix(prefix) else { continue };
        let Some(rest) = rest.strip_prefix("one or more ") else { continue };
        for (plural, singular) in MARKERS {
            let Some(cut) = rest.find(plural) else { continue };
            let mut out = String::with_capacity(lower.len());
            out.push_str(prefix);
            out.push_str(&rest[..cut]);
            out.push_str(singular);
            out.push_str(&rest[cut + plural.len()..]);
            return Cow::Owned(out);
        }
        break;
    }
    lower
}

/// Substantivos com que a carta fala de SI MESMA e que `compile::text` ainda
/// não troca por `~`.
///
/// CR 109.2: "this Class"/"this Case"/"this Siege" só pode se referir ao objeto
/// que tem o texto — não existe outra leitura. A lista mora aqui, e não em
/// `text::SELF_PHRASES`, porque `text.rs` é lido por todas as famílias e nesta
/// rodada cinco compiladores editam o módulo em paralelo; a troca feita aqui
/// vale só para a oração do gatilho, que é onde o bloqueio medido está. O lugar
/// definitivo é `SELF_PHRASES` — está no `pedidoDeIr`. (24/08/2026)
const SELF_NOUNS: &[&str] =
    &["spacecraft", "class", "case", "siege", "attraction", "battle"];

/// Verbo no plural que a carta de nome duplo usa: "Whenever Don & Raph attack".
/// O EVENTO é o mesmo do singular — plural aqui é concordância com um sujeito
/// que por acaso tem dois nomes —, então basta devolver a frase ao vocabulário
/// que os reconhecedores já falam.
const PLURAL_VERBS: &[(&str, &str)] = &[
    ("enter", "enters"),
    ("attack", "attacks"),
    ("block", "blocks"),
    ("die", "dies"),
    ("leave", "leaves"),
];

/// Reescreve o sujeito do gatilho para `~` no singular, quando a frase fala da
/// própria carta por perífrase ou com verbo plural.
fn normalize_self_subject(lower: &str) -> Cow<'_, str> {
    for prefix in ["whenever ", "when "] {
        let Some(rest) = lower.strip_prefix(prefix) else { continue };
        if let Some((noun, after)) = rest.strip_prefix("this ").and_then(|t| t.split_once(' ')) {
            if SELF_NOUNS.contains(&noun) {
                return Cow::Owned(format!("{prefix}~ {}", singularize_clause(after)));
            }
        }
        if let Some(after) = rest.strip_prefix("~ ") {
            if let Cow::Owned(fixed) = singularize_clause(after) {
                return Cow::Owned(format!("{prefix}~ {fixed}"));
            }
        }
        break;
    }
    Cow::Borrowed(lower)
}

/// Singulariza o verbo só DENTRO da oração do gatilho, do começo até a primeira
/// vírgula, e só quando a oração inteira é VERBO (ou dois ligados por "or").
///
/// A exigência de a oração ser só verbo não é zelo: "whenever ~ and at least
/// two other creatures attack" tem sujeito composto, e ali o plural é
/// gramaticalmente correto — trocar por "attacks" quebra o batalhão, que lê a
/// frase inteira. E o corpo fica intocado porque lá "attack" é ordem dada a
/// outra criatura ("target creature must attack"), não o evento desta carta.
fn singularize_clause(after: &str) -> Cow<'_, str> {
    let cut = after.find(", ").unwrap_or(after.len());
    let (clause, tail) = after.split_at(cut);
    let plural = |w: &str| PLURAL_VERBS.iter().find(|(p, _)| *p == w).map(|(_, s)| *s);
    if !clause.split(' ').all(|w| w == "or" || plural(w).is_some()) {
        return Cow::Borrowed(after);
    }
    if !clause.split(' ').any(|w| plural(w).is_some()) {
        return Cow::Borrowed(after);
    }
    let fixed: Vec<&str> = clause.split(' ').map(|w| plural(w).unwrap_or(w)).collect();
    Cow::Owned(format!("{}{tail}", fixed.join(" ")))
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
    // Batalhão: "~ e pelo menos N outra(s) X atacam/ataca" é N+1 atacantes sob
    // seu controle — inclusive a própria fonte, que também está atacando
    // neste instante.
    if let Some(rest) = lower.strip_prefix("whenever ~ and at least ") {
        if let Some((count, noun_and_tail)) = rest.split_once(" other ") {
            if let Some((noun, tail)) = noun_and_tail.split_once(" attack, ") {
                let filter = battalion_noun_filter(noun);
                let total = parse_word_number(count).and_then(|n| u8::try_from(n + 1).ok());
                if let (Some(filter), Some(total)) = (filter, total) {
                    return (
                        Cow::Owned(format!("whenever ~ attacks, {tail}")),
                        Condition::YouControlAtLeast(total, filter),
                    );
                }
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
    if let Some(found) = turn_restriction(lower) {
        return found;
    }
    if let Some(cond) = damage_target_is_creature(lower) {
        return (Cow::Borrowed(lower), cond);
    }
    if let Some(found) = blocks_a_creature_qualified(lower) {
        return found;
    }
    if let Some(found) = blocks_or_becomes_blocked_qualified(lower) {
        return found;
    }
    if let Some(found) = blocks_qualified(lower) {
        return found;
    }
    (Cow::Borrowed(lower), Condition::Always)
}

/// O substantivo do batalhão: genérico ("creature"/"creatures", qualquer
/// atacante) ou um subtipo ("Warrior"/"Warriors", Paired Tactician — carta
/// real do catálogo). A fonte sempre satisfaz o subtipo citado — senão a
/// carta não teria escrito o próprio subtipo dela na cláusula —, então o
/// filtro vale tanto para ela quanto para as outras que a frase conta.
fn battalion_noun_filter(noun: &str) -> Option<Filter> {
    match noun {
        "creature" | "creatures" => Some(Filter::Attacking),
        word => {
            let subtype = subtype_of(word)?;
            Some(Filter::And(vec![Filter::Attacking, Filter::HasSubtype(subtype)]))
        }
    }
}

/// "Whenever ~ blocks a creature with flying, ..." (Frostweb Spider,
/// High-Rise Sawjack e mais seis cartas reais do catálogo) — o qualificador
/// mira a criatura ATACANTE, e não é campo de `TriggerCondition::Blocks`:
/// aquele `Selector` filtra quem `~` é (sempre a própria fonte, aqui), nunca
/// quem ela bloqueia. Quem ela bloqueia é o `trigger_source` que o motor já
/// preenche (`engine/triggers.rs`: `trigger_source: Some(*attacker)`) — a
/// mesma técnica de [`damage_target_is_creature`]. Sem ambiguidade nenhuma:
/// um bloqueio tem exatamente UM atacante por evento (`GameEvent::Blocked
/// { attacker, blockers }` é por atacante, CR 509.1h), diferente do lado
/// "becomes blocked", onde o motor só guarda o PRIMEIRO bloqueador — por
/// isso só esta direção entra. A frase é reescrita sem o qualificador porque
/// o resto do reconhecimento cai em `self_blocks`, que já sabe montar
/// `TriggerCondition::Blocks` sozinho. (28/08/2026)
fn blocks_a_creature_qualified(lower: &str) -> Option<(Cow<'_, str>, Condition)> {
    let rest = lower.strip_prefix("whenever ~ blocks a creature ")?;
    let (negated, tail) = match rest.strip_prefix("with ") {
        Some(t) => (false, t),
        None => (true, rest.strip_prefix("without ")?),
    };
    let (qualifier_text, body) = tail.split_once(", ")?;
    let filter = parse_with_qualifier(qualifier_text).ok()?;
    let filter = if negated { Filter::Not(Box::new(filter)) } else { filter };
    let rewritten = format!("whenever ~ blocks, {body}");
    Some((Cow::Owned(rewritten), Condition::Matches(ObjRef::TriggerSource, filter)))
}

/// "Whenever ~ blocks or becomes blocked by <qualificador>, ..." — Deathgazer,
/// Ghost Hounds, Abomination, Serra Inquisitors, Rock Basilisk, Dwarven
/// Soldier, Amphibious Kavu, Cockatrice, Thicket Basilisk, Dread Specter,
/// Gorgon Recluse (cartas reais do catálogo): o mesmo molde de
/// [`blocks_a_creature_qualified`], estendido ao par bloqueia/é bloqueada que
/// [`self_compound`] já sabe montar como `Any`. O qualificador nunca descreve
/// `~` — descreve a OUTRA criatura do combate, que é `ObjRef::TriggerSource`
/// nas duas pernas do evento (mesma leitura de `damage_target_is_creature`
/// para dano, e a mesma aproximação de "primeiro bloqueador" que
/// `self_combat_condition`/`retarget_to_trigger_source` já aceitam para "that
/// creature" no corpo — não é aproximação nova, é a mesma, só aplicada à
/// condição em vez de ao pronome).
///
/// "A "/"an "/"one or more " somem antes do sintagma normal por dois motivos:
/// não mudam o CONJUNTO descrito, só a redação, e sem tirar "an " daqui "an
/// equipped creature" nunca bateria com o caso especial de
/// `parse_selector_phrase` (que exige o sintagma começar literalmente em
/// "equipped "). Fica de fora de propósito quando o qualificador é só
/// "creature": não há nada para filtrar ali (todo atacante e todo bloqueador
/// já É criatura), e a frase sem esta função continua caindo em
/// `self_compound`/`trim_event`, que já sabe cortar esse sufixo — tocar nela
/// aqui só trocaria `Condition::Always` por um `Matches` sempre verdadeiro,
/// sem mudar carta nenhuma.
fn blocks_or_becomes_blocked_qualified(lower: &str) -> Option<(Cow<'_, str>, Condition)> {
    let rest = lower.strip_prefix("whenever ~ blocks or becomes blocked by ")?;
    let (qualifier, body) = rest.split_once(", ")?;
    let filter = qualifier_creature_filter(qualifier)?;
    let rewritten = format!("whenever ~ blocks or becomes blocked, {body}");
    Some((Cow::Owned(rewritten), Condition::Matches(ObjRef::TriggerSource, filter)))
}

/// Sintagma nominal "a/an/one or more <qualificador> creature(s)" na posição
/// de quem ~ bloqueia ou é bloqueada por — fatorado de
/// [`blocks_or_becomes_blocked_qualified`] porque [`blocks_qualified`] (mais
/// abaixo) precisa exatamente da mesma leitura para a direção "blocks"
/// sozinha. `None` quando não há nada para filtrar ("a creature" puro, o
/// próprio evento já garante isso) ou quando o sintagma nomeia um DONO
/// explícito ("a creature an opponent controls"): dono não é campo de
/// `Filter`, só de `Selector.owner_scope`, e `Condition::Matches` só aceita
/// `Filter`. (29/08/2026)
fn qualifier_creature_filter(qualifier: &str) -> Option<Filter> {
    let bare = qualifier
        .strip_prefix("a ")
        .or_else(|| qualifier.strip_prefix("an "))
        .or_else(|| qualifier.strip_prefix("one or more "))
        .unwrap_or(qualifier);
    if bare == "creature" || bare == "creatures" {
        return None;
    }
    let selector = parse_selector_phrase(bare).ok()?;
    if selector.owner_scope.is_some() {
        return None;
    }
    Some(selector.filter)
}

/// "Whenever ~ blocks <qualificador>, ..." quando o qualificador descreve o
/// ATACANTE por adjetivo/tipo/cor direto, não por "with X"/"without X" (essa
/// forma já é [`blocks_a_creature_qualified`]). Rashka the Slayer (carta real
/// do catálogo): "blocks one or more black creatures". Só a direção "blocks"
/// entra aqui — o atacante de um evento `Blocked` é sempre UM só (CR 509.1h),
/// então `ObjRef::TriggerSource` é exato, sem a ambiguidade de "primeiro
/// bloqueador" que barra a direção oposta (ver o teste
/// `bloqueia_criatura_com_qualificador_vira_condicao_de_intervencao`, que
/// prova que "becomes blocked by <qualificador>" sozinho — sem o "blocks or"
/// que soma as duas metades — continua, e deve continuar, sem reconhecedor).
/// (29/08/2026)
fn blocks_qualified(lower: &str) -> Option<(Cow<'_, str>, Condition)> {
    let rest = lower.strip_prefix("whenever ~ blocks ")?;
    let (qualifier, body) = rest.split_once(", ")?;
    let filter = qualifier_creature_filter(qualifier)?;
    let rewritten = format!("whenever ~ blocks, {body}");
    Some((Cow::Owned(rewritten), Condition::Matches(ObjRef::TriggerSource, filter)))
}

/// "Whenever ~ deals combat damage to a creature, ..." — o TIPO do alvo não é
/// campo de `TriggerCondition::DealsCombatDamage`: o `Selector` ali filtra
/// quem CAUSA o dano (a fonte, sempre), não quem recebe. O motor guarda quem
/// recebeu em `TriggerContext::trigger_source` (`engine/triggers.rs`, o
/// "objeto secundário do evento" — aqui, o alvo), e é dali que
/// `Condition::Matches` lê. Mesma técnica de `turn_restriction`, para uma
/// exigência que o evento por si não filtra: sem isto a habilidade dispararia
/// também contra planeswalker e batalha, porque o motor emite o mesmo
/// `GameEvent::DamageDealt` para os três tipos de alvo que não são jogador.
/// (28/08/2026)
fn damage_target_is_creature(lower: &str) -> Option<Condition> {
    const MARKER: &str = " deals combat damage to a creature, ";
    lower.contains(MARKER).then_some(Condition::Matches(
        ObjRef::TriggerSource,
        Filter::HasType(CardType::Creature),
    ))
}

/// "Whenever you cast a spell **during an opponent's turn**, ..." — o mesmo
/// evento de conjuração, com uma exigência sobre quem é o jogador ativo.
///
/// Vira `intervening_if` pelo mesmo motivo do batalhão acima, e aqui a
/// divergência com CR 603.4 anotada lá **não existe na prática**: o jogador
/// ativo não muda entre o disparo e a resolução, então conferir duas vezes dá o
/// mesmo resultado. `Condition::IsYourTurn` compara o jogador ativo com o
/// CONTROLADOR da habilidade (`engine/query.rs:544`), que é exatamente o "your"
/// da frase. (24/08/2026)
fn turn_restriction(lower: &str) -> Option<(Cow<'_, str>, Condition)> {
    if !lower.starts_with("when") {
        return None;
    }
    for (marker, cond) in [
        (" during an opponent's turn, ", Condition::Not(Box::new(Condition::IsYourTurn))),
        (" during your turn, ", Condition::IsYourTurn),
    ] {
        let Some(cut) = lower.find(marker) else { continue };
        // A marca tem de fechar a PRÓPRIA oração do gatilho: vírgula antes dela
        // significa que ela está no corpo, falando de outra coisa.
        if lower[..cut].contains(", ") {
            continue;
        }
        let tail = &lower[cut + marker.len()..];
        return Some((Cow::Owned(format!("{}, {tail}", &lower[..cut])), cond));
    }
    None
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
    if self_combat_condition(cond) {
        // Bloqueio só acontece entre criaturas (CR 509.1h, 510.1c): o lado que
        // "that creature" nomeia aqui é sempre uma, mesmo o filtro do sujeito
        // sendo `IsSelf` — que não diz tipo nenhum por si, e por isso cairia
        // no ramo de baixo como "permanent" e nunca bateria contra "that
        // creature". Qual OBJETO o pronome aponta (a fonte ou a outra
        // criatura) quem decide é `parse_triggered`, depois que o efeito já
        // saiu daqui — ver `self_combat_condition`.
        return Some("creature ".to_string());
    }
    if combat_damage_condition(cond) {
        // "Deals combat damage TO A CREATURE" já introduz o substantivo da
        // vítima na própria condição de disparo — ver `combat_damage_condition`.
        return Some("creature ".to_string());
    }
    if becomes_target_condition(cond) {
        // Heroico/Valiant só existem em criatura (CR 702.33a/702.111a) — ver
        // `becomes_target_condition`.
        return Some("creature ".to_string());
    }
    let selector = event_object(cond)?;
    // "permanent" entra sempre porque todo objeto de evento de campo é um, e é
    // o substantivo que "that permanent" retoma.
    let mut description = describe_filter(&selector.filter);
    description.push_str("permanent");
    Some(description)
}

/// A condição é exatamente "bloqueia"/"é bloqueada" pela PRÓPRIA fonte —
/// sozinha ou composta com "or" (`self_compound`, "whenever ~ blocks or
/// becomes blocked..."). É o único caso em que `TriggerObject` (sempre a
/// fonte, nestes dois eventos — `engine/triggers.rs::match_condition`) e o
/// que "that creature" nomeia (a OUTRA criatura do combate) são coisas
/// diferentes. Forma com sujeito livre ("a creature you control becomes
/// blocked") já descreve "creature" pelo filtro normal e já aponta para a
/// criatura certa — fica fora daqui de propósito, e por isso o `Selector`
/// precisa ser exatamente `self_sel()`, não qualquer seletor de criatura.
fn self_combat_condition(cond: &TriggerCondition) -> bool {
    fn leg(c: &TriggerCondition) -> bool {
        matches!(c, TriggerCondition::Blocks(s) | TriggerCondition::BecomesBlocked(s) if *s == self_sel())
    }
    match cond {
        TriggerCondition::Any(list) => !list.is_empty() && list.iter().all(leg),
        other => leg(other),
    }
}

/// A condição é "causa dano de combate a uma criatura"
/// (`TriggerCondition::DealsCombatDamage`) — **sem** a restrição a `~` que
/// [`self_combat_condition`] exige. `TriggerContext::trigger_source` é sempre
/// a VÍTIMA (`engine/triggers.rs::match_condition`), e `trigger_object` é
/// sempre quem causou o dano — a mesma inversão de Bloqueio, mas aqui ela não
/// depende do sujeito ser `~`: "to a creature" já introduz um substantivo
/// PRÓPRIO (a vítima), distinto do sujeito, então "that creature" nunca pode
/// ser lido como o sujeito, seja ele `~` (Voracious Cobra, Mephitic Ooze,
/// Stinkweed Imp) ou livre ("a Sliver deals combat damage to a creature",
/// Toxin Sliver — catálogo real, ~13 cartas). Restringir a `self_sel()` como
/// em Bloqueio deixaria Toxin Sliver de fora sem motivo: a ambiguidade que
/// aquela restrição evita ali não existe aqui. (29/08/2026)
fn combat_damage_condition(cond: &TriggerCondition) -> bool {
    fn leg(c: &TriggerCondition) -> bool {
        matches!(c, TriggerCondition::DealsCombatDamage(_))
    }
    match cond {
        TriggerCondition::Any(list) => !list.is_empty() && list.iter().all(leg),
        other => leg(other),
    }
}

/// A condição é "torna-se alvo" com o alvo sendo a PRÓPRIA fonte
/// (`TriggerCondition::BecomesTarget { targeted: self_sel(), .. }`) — o padrão
/// Heroico/Valiant ("Whenever you cast a spell that targets this creature,
/// put a +1/+1 counter on it", CR 702.33a) e a mesma condição que Ward usa.
///
/// Aqui a inversão é mais extrema que em combate: `trigger_object`
/// (`engine/triggers.rs::match_condition`) é o ITEM DE PILHA que alvejou —
/// nunca a criatura —, porque é dele que Ward precisa falar para anular.
/// `trigger_source` é o objeto alvejado, que aqui é sempre `~` (a própria
/// fonte). "It"/"that creature" no corpo desta família NUNCA nomeia o item de
/// pilha — ao contrário de Bloqueio/dano de combate, onde "it" às vezes
/// legitimamente continua sendo a fonte (Jungle Wurm), aqui não existe leitura
/// nenhuma em que o pronome deveria ficar em `TriggerObject`. Por isso a troca
/// abaixo (`parse_triggered`) não precisa da guarda textual "that creature":
/// toda vez que esta condição bate, qualquer antecedente resolvido é
/// `TriggerSource`. (29/08/2026)
fn becomes_target_condition(cond: &TriggerCondition) -> bool {
    matches!(cond, TriggerCondition::BecomesTarget { targeted, .. } if *targeted == self_sel())
}

/// A condição de disparo grava, em `TriggerContext::amount`
/// (`engine/triggers.rs::match_condition`), um número que é de fato a
/// MAGNITUDE do evento — não uma presença fixa. Só cinco famílias: dano
/// causado/recebido, marcador colocado, vida ganha/perdida.
///
/// `CardDrawn`/`CardDiscarded`/`LandPlayed` também preenchem `amount`, mas com
/// `1` fixo (`triggers.rs::player_ctx`, chamado com `1` literal) — ligar o
/// sinal ali deixaria "that many" compilar para um valor que NUNCA varia
/// disfarçado de dinâmico, e a carta pareceria fiel sem ser: "whenever you
/// draw a card, ... that many ..." sempre seria 1, o que é só outro jeito de
/// escrever `Const(1)` e nenhuma carta real do catálogo lê assim.
///
/// `Any` (gatilho composto) só libera o sinal se TODAS as metades carregarem
/// magnitude — mesma exigência de [`event_object`]: uma metade sem magnitude
/// dispararia com `amount` zerado e "that much" mentiria zero em silêncio.
fn trigger_carries_magnitude(cond: &TriggerCondition) -> bool {
    fn leg(c: &TriggerCondition) -> bool {
        matches!(
            c,
            TriggerCondition::DealsCombatDamage(_)
                | TriggerCondition::DealsCombatDamageToPlayer(_)
                | TriggerCondition::DealtDamage(_)
                | TriggerCondition::CounterAdded(_, _)
                | TriggerCondition::LifeGained(_)
                | TriggerCondition::LifeLost(_)
        )
    }
    match cond {
        TriggerCondition::Any(list) => !list.is_empty() && list.iter().all(leg),
        other => leg(other),
    }
}

/// Troca `ObjRef::TriggerObject` por `ObjRef::TriggerSource` em toda a árvore
/// de um efeito já compilado.
///
/// Só é chamada quando `self_combat_condition` já confirmou que o gatilho é
/// "bloqueia"/"é bloqueada" pela própria fonte E o corpo nomeia "that
/// creature" de verdade (`parse_triggered`) — as duas guardas juntas
/// garantem que todo `TriggerObject` que sobrevive até aqui veio da
/// resolução desse pronome (`selector::resolve_trigger_anaphora`, que só
/// conhece `TriggerObject`) contra a descrição "creature " que
/// `trigger_antecedent` empurrou para ele, nunca de um "it" solto — corpo com
/// "it" e sem "that creature" nenhuma não entra aqui, e continua apontando
/// para a fonte como sempre apontou (Jungle Wurm: "it gets -1/-1 ... for each
/// creature blocking it", onde "it" é a própria fonte).
///
/// O `match` é exaustivo de propósito: se `mtg-core` ganhar uma variante nova
/// de `Effect` que carregue `ObjRef`, este arquivo para de compilar até
/// alguém decidir o que fazer com ela, em vez de silenciosamente deixar a
/// troca pela metade.
fn retarget_to_trigger_source(effect: Effect) -> Effect {
    use Effect::*;
    match effect {
        Nothing => Nothing,
        Sequence(list) => Sequence(list.into_iter().map(retarget_to_trigger_source).collect()),
        DealDamage { amount, target } => {
            DealDamage { amount: retarget_value(amount), target: retarget_obj(target) }
        }
        DealDamageToPlayer { amount, player } => {
            DealDamageToPlayer { amount: retarget_value(amount), player: retarget_player(player) }
        }
        DivideDamage { total, targets } => DivideDamage { total: retarget_value(total), targets },
        GainLife { amount, player } => {
            GainLife { amount: retarget_value(amount), player: retarget_player(player) }
        }
        LoseLife { amount, player } => {
            LoseLife { amount: retarget_value(amount), player: retarget_player(player) }
        }
        SetLife { amount, player } => {
            SetLife { amount: retarget_value(amount), player: retarget_player(player) }
        }
        AddPoisonCounters { amount, player } => {
            AddPoisonCounters { amount: retarget_value(amount), player: retarget_player(player) }
        }
        DrawCards { count, player } => {
            DrawCards { count: retarget_value(count), player: retarget_player(player) }
        }
        Discard { count, player, filter, random } => Discard {
            count: retarget_value(count),
            player: retarget_player(player),
            filter: retarget_filter(filter),
            random,
        },
        Mill { count, player } => Mill { count: retarget_value(count), player: retarget_player(player) },
        // As tres que chegaram junto com "revelar" (28/08/2026). Nenhuma delas
        // aponta para a criatura do combate por si so, mas todas carregam algo
        // que a troca alcanca — e deixar qualquer uma de fora seria a "troca
        // pela metade" que o `match` exaustivo existe para impedir.
        DiscardObject { target } => DiscardObject { target: retarget_obj(target) },
        Reveal { source } => Reveal { source: retarget_selector(source) },
        ChooseFromZone { source, chooser } => ChooseFromZone {
            source: retarget_selector(source),
            chooser: retarget_player(chooser),
        },
        // Par da família "reveal the top N" (28/08/2026): nenhum dos dois
        // carrega `ObjRef`, então nenhum é candidato a "that creature" —
        // `RevealTopOfLibrary` só tem quantidade e jogador, `SortRevealed`
        // só filtro e destino já resolvido. `RevealDest` passa direto porque
        // não guarda referência nenhuma para trocar.
        RevealTopOfLibrary { count, player } => {
            RevealTopOfLibrary { count: retarget_value(count), player: retarget_player(player) }
        }
        SortRevealed { matches, matched, rest } => {
            SortRevealed { matches: retarget_filter(matches), matched, rest }
        }
        // Par da família "reveal ... until ..." (29/08/2026): nenhum dos dois
        // carrega `ObjRef` — `RevealUntil` só tem filtro, quantidade e
        // jogador, `SortLastRevealed` só os dois destinos já resolvidos —
        // mesmo motivo do par `RevealTopOfLibrary`/`SortRevealed` logo acima.
        RevealUntil { filter, count, player } => RevealUntil {
            filter: retarget_filter(filter),
            count: retarget_value(count),
            player: retarget_player(player),
        },
        SortLastRevealed { matched, rest } => SortLastRevealed { matched, rest },
        Scry { count, player } => Scry { count: retarget_value(count), player: retarget_player(player) },
        Surveil { count, player } => {
            Surveil { count: retarget_value(count), player: retarget_player(player) }
        }
        SearchLibrary { count, filter, player, dest } => SearchLibrary {
            count: retarget_value(count),
            filter: retarget_filter(filter),
            player: retarget_player(player),
            dest,
        },
        ShuffleLibrary { player } => ShuffleLibrary { player: retarget_player(player) },
        PutOnTopOfLibrary { target } => PutOnTopOfLibrary { target: retarget_obj(target) },
        PutOnBottomOfLibrary { target } => PutOnBottomOfLibrary { target: retarget_obj(target) },
        ReturnToHand { target } => ReturnToHand { target: retarget_obj(target) },
        ReturnFromGraveyardToBattlefield { target } => {
            ReturnFromGraveyardToBattlefield { target: retarget_obj(target) }
        }
        Destroy { target, no_regeneration } => {
            Destroy { target: retarget_obj(target), no_regeneration }
        }
        Exile { target, until_source_leaves } => {
            Exile { target: retarget_obj(target), until_source_leaves }
        }
        Sacrifice { player, count, filter } => Sacrifice {
            player: retarget_player(player),
            count: retarget_value(count),
            filter: retarget_filter(filter),
        },
        // Mesmo motivo de `DiscardObject` acima: carrega um `ObjRef` livre, e
        // o `match` exaustivo não deixaria passar sem decidir o que fazer com
        // ele. (29/08/2026)
        SacrificeObject { target } => SacrificeObject { target: retarget_obj(target) },
        Tap { target } => Tap { target: retarget_obj(target) },
        Untap { target } => Untap { target: retarget_obj(target) },
        Freeze { target } => Freeze { target: retarget_obj(target) },
        GainControl { target, player, duration } => GainControl {
            target: retarget_obj(target),
            player: retarget_player(player),
            duration,
        },
        AttachTo { equipment, target } => {
            AttachTo { equipment: retarget_obj(equipment), target: retarget_obj(target) }
        }
        Unattach { equipment } => Unattach { equipment: retarget_obj(equipment) },
        Transform { target } => Transform { target: retarget_obj(target) },
        CreateToken { spec, count, controller } => {
            CreateToken { spec, count: retarget_value(count), controller: retarget_player(controller) }
        }
        CreateTokenCopy { source, controller, modifiers } => CreateTokenCopy {
            source: retarget_obj(source),
            controller: retarget_player(controller),
            modifiers,
        },
        RegenerationShield { target } => RegenerationShield { target: retarget_obj(target) },
        ModifyPT { target, power, toughness, duration } => ModifyPT {
            target: retarget_obj(target),
            power: retarget_value(power),
            toughness: retarget_value(toughness),
            duration,
        },
        SetPT { target, power, toughness, duration } => SetPT {
            target: retarget_obj(target),
            power: retarget_value(power),
            toughness: retarget_value(toughness),
            duration,
        },
        GrantKeywords { target, keywords, duration } => {
            GrantKeywords { target: retarget_obj(target), keywords, duration }
        }
        GrantAbility { target, ability, duration } => {
            GrantAbility { target: retarget_obj(target), ability, duration }
        }
        LoseKeywords { target, keywords, duration } => {
            LoseKeywords { target: retarget_obj(target), keywords, duration }
        }
        AddCounters { target, kind, count } => {
            AddCounters { target: retarget_obj(target), kind, count: retarget_value(count) }
        }
        RemoveCounters { target, kind, count } => {
            RemoveCounters { target: retarget_obj(target), kind, count: retarget_value(count) }
        }
        CantBeBlocked { target, duration } => {
            CantBeBlocked { target: retarget_obj(target), duration }
        }
        CantAttackOrBlock { target, duration } => {
            CantAttackOrBlock { target: retarget_obj(target), duration }
        }
        CounterSpell { target, unless_pays } => {
            CounterSpell { target: retarget_obj(target), unless_pays }
        }
        CopySpell { target, count, may_choose_new_targets } => CopySpell {
            target: retarget_obj(target),
            count: retarget_value(count),
            may_choose_new_targets,
        },
        AddMana { symbols, player } => AddMana { symbols, player: retarget_player(player) },
        AddManaAnyColor { count, player } => {
            AddManaAnyColor { count: retarget_value(count), player: retarget_player(player) }
        }
        AddManaRestricted { count, player, pool } => {
            AddManaRestricted { count: retarget_value(count), player: retarget_player(player), pool }
        }
        Fight { a, b } => Fight { a: retarget_obj(a), b: retarget_obj(b) },
        PutOntoBattlefieldAttacking { spec, controller } => {
            PutOntoBattlefieldAttacking { spec, controller: retarget_player(controller) }
        }
        ExtraCombatPhase { player } => ExtraCombatPhase { player: retarget_player(player) },
        ExtraTurn { player } => ExtraTurn { player: retarget_player(player) },
        Conditional { cond, then_do, else_do } => Conditional {
            cond: retarget_condition(cond),
            then_do: Box::new(retarget_to_trigger_source(*then_do)),
            else_do: else_do.map(|e| Box::new(retarget_to_trigger_source(*e))),
        },
        ForEach { over, do_ } => {
            ForEach { over: retarget_selector(over), do_: Box::new(retarget_to_trigger_source(*do_)) }
        }
        Repeat { times, do_ } => {
            Repeat { times: retarget_value(times), do_: Box::new(retarget_to_trigger_source(*do_)) }
        }
        May { do_, prompt } => May { do_: Box::new(retarget_to_trigger_source(*do_)), prompt },
        UnlessPays { who, cost, otherwise } => UnlessPays {
            who: retarget_player(who),
            cost,
            otherwise: Box::new(retarget_to_trigger_source(*otherwise)),
        },
        Modal { choose, options } => Modal {
            choose,
            options: options
                .into_iter()
                .map(|(label, e)| (label, retarget_to_trigger_source(e)))
                .collect(),
        },
        ModalTargeted { choose, options } => ModalTargeted {
            choose,
            options: options
                .into_iter()
                .map(|o| ModalOption {
                    label: o.label,
                    targets: o.targets,
                    effect: retarget_to_trigger_source(o.effect),
                })
                .collect(),
        },
        WinGame { player } => WinGame { player: retarget_player(player) },
        LoseGame { player } => LoseGame { player: retarget_player(player) },
    }
}

fn retarget_obj(r: ObjRef) -> ObjRef {
    match r {
        ObjRef::TriggerObject => ObjRef::TriggerSource,
        ObjRef::All(sel) => ObjRef::All(retarget_selector(sel)),
        other => other,
    }
}

fn retarget_selector(sel: Selector) -> Selector {
    let Selector { zone, filter, owner_scope, max } = sel;
    Selector { zone, filter: retarget_filter(filter), owner_scope: owner_scope.map(retarget_player), max }
}

fn retarget_filter(filter: Filter) -> Filter {
    match filter {
        Filter::And(list) => Filter::And(list.into_iter().map(retarget_filter).collect()),
        Filter::Or(list) => Filter::Or(list.into_iter().map(retarget_filter).collect()),
        Filter::Not(f) => Filter::Not(Box::new(retarget_filter(*f))),
        Filter::ControlledBy(p) => Filter::ControlledBy(retarget_player(p)),
        Filter::OwnedBy(p) => Filter::OwnedBy(retarget_player(p)),
        other => other,
    }
}

fn retarget_player(p: PlayerRef) -> PlayerRef {
    match p {
        PlayerRef::ControllerOf(r) => PlayerRef::ControllerOf(Box::new(retarget_obj(*r))),
        PlayerRef::OwnerOf(r) => PlayerRef::OwnerOf(Box::new(retarget_obj(*r))),
        other => other,
    }
}

fn retarget_value(value: Value) -> Value {
    match value {
        Value::PowerOf(r) => Value::PowerOf(retarget_obj(r)),
        Value::ToughnessOf(r) => Value::ToughnessOf(retarget_obj(r)),
        Value::ManaValueOf(r) => Value::ManaValueOf(retarget_obj(r)),
        Value::CountersOn(r, k) => Value::CountersOn(retarget_obj(r), k),
        Value::LifeOf(p) => Value::LifeOf(retarget_player(p)),
        Value::CardsInHandOf(p) => Value::CardsInHandOf(retarget_player(p)),
        Value::Count(sel) => Value::Count(retarget_selector(sel)),
        Value::Add(a, b) => Value::Add(Box::new(retarget_value(*a)), Box::new(retarget_value(*b))),
        Value::Sub(a, b) => Value::Sub(Box::new(retarget_value(*a)), Box::new(retarget_value(*b))),
        Value::Mul(a, b) => Value::Mul(Box::new(retarget_value(*a)), Box::new(retarget_value(*b))),
        Value::Neg(a) => Value::Neg(Box::new(retarget_value(*a))),
        Value::Max(a, b) => Value::Max(Box::new(retarget_value(*a)), Box::new(retarget_value(*b))),
        Value::Min(a, b) => Value::Min(Box::new(retarget_value(*a)), Box::new(retarget_value(*b))),
        other @ (Value::Const(_) | Value::X | Value::ChosenNumber | Value::TriggerAmount) => other,
    }
}

fn retarget_condition(cond: Condition) -> Condition {
    match cond {
        Condition::Compare(a, cmp, b) => {
            Condition::Compare(retarget_value(a), cmp, retarget_value(b))
        }
        Condition::Exists(sel) => Condition::Exists(retarget_selector(sel)),
        Condition::Matches(r, f) => Condition::Matches(retarget_obj(r), retarget_filter(f)),
        Condition::YouControlAtLeast(n, f) => Condition::YouControlAtLeast(n, retarget_filter(f)),
        Condition::And(list) => Condition::And(list.into_iter().map(retarget_condition).collect()),
        Condition::Or(list) => Condition::Or(list.into_iter().map(retarget_condition).collect()),
        Condition::Not(c) => Condition::Not(Box::new(retarget_condition(*c))),
        other @ (Condition::Always
        | Condition::Never
        | Condition::IsYourTurn
        | Condition::IsMainPhase
        // Não carrega `ObjRef`/`Selector`/`Value` nenhum — é leitura de
        // `EvalCtx::last_action_happened`, que não tem referência a
        // retargetar (ver o comentário da variante em `ir.rs`).
        | Condition::LastActionHappened) => other,
    }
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
        // Faltava — "Whenever ~ becomes the target of a spell or ability,
        // sacrifice it." (Tar Pit Warrior, Phantom Beast, Illusionary
        // Servant — texto real, 29/08/2026) reprovava com `objeto 'it'`
        // mesmo depois de `effect_object::sacrifice_object` saber ler o
        // pronome: o antecedente nunca chegava a ser empurrado porque este
        // `match` não conhecia `BecomesTarget`. Mesmo acordo dos irmãos
        // acima — `targeted` é o objeto do evento (CR 115.7), sempre `~`
        // nesta forma (`self_becomes_target`).
        T::BecomesTarget { targeted, .. } => Some(targeted),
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
    // Regras desta rodada ficam FORA de `registry::TRIGGER_RULES` de propósito:
    // aquela tabela é o ponto de encontro de todas as famílias e em 24/08/2026
    // cinco compiladores editam o módulo em paralelo — uma linha nova ali é
    // conflito garantido. `static_ability::regras_de_conjuncao` já abriu esse
    // precedente. A ordem que importa continua a mesma: estas são mais
    // específicas que qualquer linha da tabela, e por isso vêm antes.
    for rule in [
        ability_activated,
        casts_spell_targeting,
        self_becomes_target,
        enters_and_beginning_of_step,
        enters_and_second_event,
        upkeep_and_second_event,
    ] {
        if let Some(found) = rule(lower) {
            return Some(found);
        }
    }
    for &rule in registry::TRIGGER_RULES {
        if let Some(found) = rule(lower) {
            return Some(found);
        }
    }
    None
}

/// "Whenever you activate an ability of an artifact, ..." (CR 602).
///
/// A ressalva impressa "that isn't a mana ability" é cortada porque aqui ela é
/// redundante, não porque foi ignorada: o motor só emite
/// `GameEvent::AbilityActivated` no caminho que usa a pilha
/// (`engine/cast.rs:2199`), e habilidade de mana tem caminho próprio —
/// `activate_mana_ability` produz o mana e volta sem emitir evento nenhum. O
/// gatilho já nasce sem habilidade de mana.
pub(super) fn ability_activated(lower: &str) -> Option<(TriggerCondition, &str, bool)> {
    let body = lower.strip_prefix("whenever ").or_else(|| lower.strip_prefix("when "))?;
    let (who, rest) = body
        .split_once(" activates an ability")
        .or_else(|| body.split_once(" activate an ability"))?;
    let owner_scope = match who {
        "you" => Some(PlayerRef::You),
        "an opponent" => Some(PlayerRef::Opponents),
        "a player" => None,
        _ => return None,
    };
    let (clause, tail) = rest.split_once(", ")?;
    let clause = clause.strip_suffix(" that isn't a mana ability").unwrap_or(clause);
    let mut sel = match clause.strip_prefix(" of ") {
        Some(phrase) => parse_selector_phrase(phrase).ok()?,
        None if clause.is_empty() => Selector::battlefield(Filter::Any),
        None => return None,
    };
    // Só o controlador do permanente ativa a habilidade dele (CR 602.1a), então
    // quem a frase nomeia como sujeito é também quem controla o objeto. Sem
    // isto, "whenever an opponent activates" dispararia também com a sua.
    if sel.owner_scope.is_none() {
        sel.owner_scope = owner_scope;
    }
    Some((TriggerCondition::AbilityActivated(sel), tail.trim(), false))
}

fn self_sel() -> Selector {
    Selector::battlefield(Filter::IsSelf)
}

/// "Whenever you cast a spell that targets ~, ..." — heroísmo (CR 702.33) e
/// as variantes que miram outro objeto ("a creature you control"). Também
/// cobre "whenever a player/an opponent casts a spell that targets ~": quem
/// CONJURA vira `by`, e o alvo continua no mesmo léxico de `subject`. A
/// conjugação muda com o sujeito ("you cast" vs "a player casts"), por isso
/// são duas colas de prefixo em vez de uma. (28/08/2026)
///
/// `spells_only` é sempre `true` porque o evento aqui é de CONJURAÇÃO (CR
/// 601): habilidade ativada não entra nesta frase, só na de
/// `self_becomes_target`. Consome `TriggerCondition::BecomesTarget`, que já
/// existe para ward (`engine/derived.rs:138`) — a rodada anterior escreveu o
/// consumidor, e esta é a primeira frase do compilador a alimentá-lo com
/// `spells_only: true`. (24/08/2026)
pub(super) fn casts_spell_targeting(lower: &str) -> Option<(TriggerCondition, &str, bool)> {
    let body = lower.strip_prefix("whenever ")?;
    let (caster, body) = body
        .split_once(" cast a spell that targets ")
        .or_else(|| body.split_once(" casts a spell that targets "))?;
    let by = match caster {
        "you" => PlayerRef::You,
        "an opponent" => PlayerRef::Opponents,
        "a player" => PlayerRef::Each,
        _ => return None,
    };
    let (who, rest) = body.split_once(", ")?;
    let targeted = subject(who)?;
    Some((TriggerCondition::BecomesTarget { targeted, by, spells_only: true }, rest.trim(), false))
}

/// Quem controla a mágica/habilidade que alveja `~`, e o resto da frase depois
/// da exigência de dono. Sem exigência nenhuma o disparo vale para qualquer
/// controlador — é o que "a spell or ability" sozinho, sem mais nada, diz.
fn target_owner_clause(body: &str) -> Option<(PlayerRef, &str)> {
    if let Some(rest) = body.strip_prefix(" you control, ") {
        return Some((PlayerRef::You, rest));
    }
    if let Some(rest) = body.strip_prefix(" an opponent controls, ") {
        return Some((PlayerRef::Opponents, rest));
    }
    if let Some(rest) = body.strip_prefix(", ") {
        return Some((PlayerRef::Each, rest));
    }
    None
}

/// "Whenever ~ becomes the target of a spell or ability, ..." (CR 115.7).
///
/// "An ability that targets only it" (Agrus Kos) e "an aura spell" ficam de
/// fora de propósito: o primeiro é sobre COMO a habilidade escolhe alvo, e o
/// segundo restringe o TIPO da mágica que alveja — nenhum dos dois cabe nos
/// três campos de `TriggerCondition::BecomesTarget`, que só sabe falar do
/// alvo e de quem CONTROLA quem alveja, não do que foi conjurado. Compilar
/// pela metade daria carta que dispara mais do que o oráculo manda. (24/08/2026)
pub(super) fn self_becomes_target(lower: &str) -> Option<(TriggerCondition, &str, bool)> {
    let body = lower
        .strip_prefix("whenever ~ becomes the target of ")
        .or_else(|| lower.strip_prefix("when ~ becomes the target of "))?;
    let (spells_only, body) = if let Some(rest) = body.strip_prefix("a spell or ability") {
        (false, rest)
    } else {
        let rest = body.strip_prefix("a spell")?;
        (true, rest)
    };
    let (by, rest) = target_owner_clause(body)?;
    let cond = TriggerCondition::BecomesTarget { targeted: self_sel(), by, spells_only };
    Some((cond, rest.trim(), false))
}

/// "When ~ enters and at the beginning of your upkeep, ..." — duas condições
/// somadas com `TriggerCondition::Any`, o mesmo combinador que `self_compound`
/// usa para "ou". Aqui o "e" da frase não é E lógico (não precisa das duas
/// coisas acontecerem juntas): é a MESMA habilidade disparando em dois
/// eventos diferentes, que é exatamente o que `Any` expressa (CR 603.2, "an
/// ability may have more than one triggering event"). Restrito às fases mais
/// comuns porque variantes como "the first upkeep in a game where it's your
/// commander" carregam condição extra que o IR não guarda — compilar só a
/// metade daria gatilho que dispara mais cedo do que a carta manda. (24/08/2026)
pub(super) fn enters_and_beginning_of_step(lower: &str) -> Option<(TriggerCondition, &str, bool)> {
    let body = lower
        .strip_prefix("when ~ enters and at the beginning of ")
        .or_else(|| lower.strip_prefix("whenever ~ enters and at the beginning of "))?;
    let (clause, rest) = body.split_once(", ")?;
    use PlayerRef::{Each, You};
    let step = match clause {
        "your upkeep" => TriggerCondition::BeginningOfUpkeep(You),
        "each upkeep" | "each player's upkeep" => TriggerCondition::BeginningOfUpkeep(Each),
        "your end step" => TriggerCondition::BeginningOfEndStep(You),
        "each end step" => TriggerCondition::BeginningOfEndStep(Each),
        "your draw step" => TriggerCondition::BeginningOfDrawStep(You),
        "your first main phase" => TriggerCondition::BeginningOfPrecombatMain(You),
        "combat on your turn" => TriggerCondition::BeginningOfCombat(You),
        _ => return None,
    };
    Some((
        TriggerCondition::Any(vec![TriggerCondition::EntersBattlefield(self_sel()), step]),
        rest.trim(),
        false,
    ))
}

/// "When ~ enters and whenever you cast a spell with mana value 5 or
/// greater, draw a card." (Up the Beanstalk, Brinelin, the Moon Kraken,
/// Flaring Cinder — cartas reais do catálogo) — a mesma leitura de
/// `Any` que `enters_and_beginning_of_step` usa, mas com a SEGUNDA metade
/// sendo um evento de conjuração ou de jogador, não um passo de turno.
///
/// A segunda metade é DELEGADA a `casts_spell`/`player_event` em vez de
/// reescrever o léxico deles aqui: os dois já sabem separar a cláusula do
/// corpo, e duplicar a lista de eventos (mana value, cor, "you gain life", ...)
/// seria uma segunda fonte da mesma regra, livre para divergir. Se a segunda
/// metade não é um desses dois, a carta continua de fora — aceitar só a
/// entrada dispararia MENOS do que a carta manda, e "menos" é tão errado
/// quanto "mais" (CR 603.2, a habilidade tem as duas condições de disparo).
/// (28/08/2026)
pub(super) fn enters_and_second_event(lower: &str) -> Option<(TriggerCondition, &str, bool)> {
    let body = lower
        .strip_prefix("when ~ enters and ")
        .or_else(|| lower.strip_prefix("whenever ~ enters and "))?;
    let (second, rest, _) = casts_spell(body).or_else(|| player_event(body))?;
    Some((TriggerCondition::Any(vec![TriggerCondition::EntersBattlefield(self_sel()), second]), rest, false))
}

/// "At the beginning of your upkeep and whenever you cast a [cor] spell, put
/// a charge counter on this artifact." (o ciclo dos Shrine — cartas reais do
/// catálogo) — mesmo combinador de `enters_and_second_event`, trocando a
/// primeira metade por upkeep. As duas funções não se fundem porque a
/// primeira metade de cada uma é um evento DIFERENTE (`EntersBattlefield` vs
/// `BeginningOfUpkeep`), e o combinador só sabe compor o que já reconheceu.
/// (28/08/2026)
pub(super) fn upkeep_and_second_event(lower: &str) -> Option<(TriggerCondition, &str, bool)> {
    let body = lower.strip_prefix("at the beginning of your upkeep and ")?;
    let (second, rest, _) = casts_spell(body).or_else(|| player_event(body))?;
    Some((
        TriggerCondition::Any(vec![TriggerCondition::BeginningOfUpkeep(PlayerRef::You), second]),
        rest,
        false,
    ))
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
///
/// O sujeito passa por [`subject`], não por `parse_selector_phrase` direto:
/// The Dogronmaster e Grovetender Druids (cartas reais do catálogo) escrevem
/// "~ or another Dragon or Dog enters"/"~ or another Ally you control
/// enters" — a mesma forma composta que `subject_permanent_event` já sabe
/// ler para "attacks"/"dies" de sujeito livre, só que estas duas funções
/// chamavam `parse_selector_phrase` sem passar por ele. Antes só funcionava
/// por acaso quando a frase não usava "~ or another " — que é exatamente
/// a redação destas cartas. (28/08/2026)
pub(super) fn whenever_enters(lower: &str) -> Option<(TriggerCondition, &str, bool)> {
    let body = lower.strip_prefix("whenever ")?;
    let (phrase, rest) = body.split_once(" enters, ")?;
    let sel = subject(phrase)?;
    Some((TriggerCondition::EntersBattlefield(sel), rest.trim(), false))
}

/// "Whenever another creature you control dies, ..." — mesma correção de
/// [`whenever_enters`], pela mesma carta real (Shadow the Hedgehog: "~ or
/// another creature you control with flash or haste dies, ...").
pub(super) fn whenever_dies(lower: &str) -> Option<(TriggerCondition, &str, bool)> {
    let body = lower.strip_prefix("whenever ")?;
    let (phrase, rest) = body.split_once(" dies, ")?;
    let sel = subject(phrase)?;
    Some((TriggerCondition::Dies(sel), rest.trim(), false))
}

/// "Whenever a nontoken creature is put into your graveyard from the
/// battlefield, ..." — Bridge from Below, Purgatory, Jinxed Ring, Prowess of
/// the Fair (cartas reais do catálogo).
///
/// "Your" aqui não é sobre CONTROLE — é sobre DONO do cemitério (CR 400.2:
/// toda carta vai para o cemitério do seu dono, não do controlador). Por
/// isso vira `Filter::OwnedBy(You)` amarrado ao filtro do sujeito, e não
/// `owner_scope`: um permanente roubado ainda vai para o cemitério de quem o
/// possui, não de quem o controlava quando morreu. Só "from the
/// battlefield" entra, pela mesma razão de `self_dies`: "from anywhere"
/// (Bone Rattler) e "from your library" (Creeping Chill) descrevem
/// transições de zona que `Dies` (CR 700.4, campo → cemitério) não cobre —
/// aceitá-las faria a carta perder o gatilho quando a carta vem de outro
/// lugar. (28/08/2026)
pub(super) fn dies_into_your_graveyard(lower: &str) -> Option<(TriggerCondition, &str, bool)> {
    let body = lower.strip_prefix("whenever ").or_else(|| lower.strip_prefix("when "))?;
    let (phrase, rest) = body.split_once(" is put into your graveyard from the battlefield, ")?;
    let mut sel = subject(phrase)?;
    let from_graveyard = sel.filter == Filter::IsSelf;
    sel.filter = Filter::And(vec![sel.filter, Filter::OwnedBy(PlayerRef::You)]);
    Some((TriggerCondition::Dies(sel), rest.trim(), from_graveyard))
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
    // Dois eventos de um sujeito só ("enchanted creature attacks or blocks"):
    // antes das formas simples, porque `find` acha " blocks, " DENTRO de "attacks
    // or blocks, " e cortaria o sujeito em "enchanted creature attacks or" —
    // que a leitura frouxa de "enchanted ..." engolia, e o gatilho disparava
    // só no bloqueio (Contaminated Bond, Primal Cocoon).
    (" attacks or blocks, ", attacks_or_blocks, false),
    (" blocks or becomes blocked, ", blocks_or_becomes_blocked, false),
    (" becomes tapped or is dealt damage, ", taps_or_dealt_damage, false),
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
    // "Defending player" é só outro nome do jogador que "a player"/"an
    // opponent" já descrevem aqui: dano de combate só alcança o jogador
    // DEFENSOR (CR 506.2/510.1), então a redação não muda o `TriggerCondition`.
    (" deals combat damage to defending player, ", TriggerCondition::DealsCombatDamageToPlayer, false),
    // "To a creature" filtra o TIPO do alvo, e `DealsCombatDamage` não tem
    // esse campo (o `Selector` ali filtra quem CAUSA o dano, não quem
    // recebe) — por isso o filtro vem de fora, em `split_intervening_condition`
    // (`damage_target_is_creature`), como `intervening_if` sobre
    // `ObjRef::TriggerSource`. A entrada abaixo só cuida de reconhecer a
    // CONDIÇÃO base; a exigência de tipo é responsabilidade de outra função,
    // e as duas juntas é que ficam fiéis à carta. (28/08/2026)
    (" deals combat damage to a creature, ", TriggerCondition::DealsCombatDamage, false),
    // Sem "to a player"/"to a creature": o dano pode ir para QUALQUER coisa —
    // jogador, criatura bloqueadora ou planeswalker/batalha atacado sem
    // bloqueio —, e o motor não emite o mesmo evento para as duas famílias de
    // alvo: dano a jogador vira `GameEvent::DamageDealtToPlayer`
    // (`DealsCombatDamageToPlayer`), dano a permanente vira
    // `GameEvent::DamageDealt` (`DealsCombatDamage`, `engine/combat.rs:
    // push_defender_damage`/`collect_attacker_damage`). `deals_combat_damage_any`
    // junta os dois com `Any`: cada instância de dano dispara só UM dos dois,
    // então a soma não faz o gatilho disparar mais vezes do que a carta manda,
    // só alcança o alvo que o evento realmente teve. Vem DEPOIS das formas "to
    // a player"/"to an opponent"/"to a creature"/"to defending player" só por
    // convenção de ordem — `find` por substring nunca deixaria esta roubar
    // aquelas, porque a vírgula que fecha esta tem de vir logo depois de
    // "damage", sem "to ..." no meio.
    (" deals combat damage, ", deals_combat_damage_any, false),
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

fn attacks_or_blocks(sel: Selector) -> TriggerCondition {
    TriggerCondition::Any(vec![TriggerCondition::Attacks(sel.clone()), TriggerCondition::Blocks(sel)])
}

fn blocks_or_becomes_blocked(sel: Selector) -> TriggerCondition {
    TriggerCondition::Any(vec![TriggerCondition::Blocks(sel.clone()), TriggerCondition::BecomesBlocked(sel)])
}

fn taps_or_dealt_damage(sel: Selector) -> TriggerCondition {
    TriggerCondition::Any(vec![TriggerCondition::Taps(sel.clone()), TriggerCondition::DealtDamage(sel)])
}

/// "Deals combat damage" sem dizer a quem: soma os dois eventos de dano de
/// combate que o motor distingue por TIPO de alvo, não por texto de carta —
/// ver o comentário da entrada em [`EVENT_TAILS`].
fn deals_combat_damage_any(sel: Selector) -> TriggerCondition {
    TriggerCondition::Any(vec![
        TriggerCondition::DealsCombatDamage(sel.clone()),
        TriggerCondition::DealsCombatDamageToPlayer(sel),
    ])
}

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

/// "Whenever ~ or equipped creature ataca/bloqueia/causa dano, ..." —
/// Reconfigure (CR 702.151j): anexado, `~` deixa de ser criatura, e quem
/// ataca/bloqueia/causa dano é a criatura que ele equipa; solto, é `~`
/// mesmo. As duas metades nunca valem ao mesmo tempo para o mesmo objeto —
/// `~` não pode ser as duas coisas no mesmo evento —, então `Any` soma as
/// duas sem duplicar disparo. Acquisition Octopus, Tanuki Transplanter e
/// Simian Sling (cartas reais do catálogo) usam esta forma; nenhuma delas
/// fala de "dies"/"leaves the battlefield" (não faria sentido para
/// equipamento reconfigurável), então `from_graveyard` fica sempre falso —
/// aceitar `true` sem carta real para provar seria supor comportamento que
/// ninguém verificou. Reaproveita a mesma [`EVENT_TAILS`] do sujeito livre
/// para não duplicar o léxico de eventos. (28/08/2026)
pub(super) fn self_or_equipped_event(lower: &str) -> Option<(TriggerCondition, &str, bool)> {
    let body = lower
        .strip_prefix("whenever ~ or equipped creature ")
        .or_else(|| lower.strip_prefix("when ~ or equipped creature "))?;
    for &(tail, build, _leaves) in EVENT_TAILS {
        let Some(verb) = tail.strip_prefix(' ') else { continue };
        let Some(rest) = body.strip_prefix(verb) else { continue };
        let host = Selector::battlefield(Filter::AttachedHost);
        let cond = TriggerCondition::Any(vec![build(self_sel()), build(host)]);
        return Some((cond, rest.trim(), false));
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

/// "Whenever one or more creatures you control deal combat damage to a
/// player, ..." — o motor já dispara `DealsCombatDamageToPlayer` por objeto
/// (`engine/triggers.rs`), então "um ou mais" não muda quantas vezes a
/// habilidade soa: é a MESMA condição de sujeito livre que
/// `subject_permanent_event` reconhece no singular ("a creature you control
/// deals combat damage to a player"). Só não cabe em [`EVENT_TAILS`] porque o
/// verbo aqui concorda no plural ("deal", não "deals") — mesmo motivo de
/// `counters_put_on`, por isso mora do lado dela, também antes de
/// `subject_permanent_event` na tabela.
///
/// Cartas reais do catálogo: Ongoing Investigation, Grim Hireling, Nature's
/// Will, Descendants' Fury. "One of them" no corpo (Kaito, Dancing Shadow)
/// continua de fora de propósito — o antecedente de gatilho aponta para UM
/// objeto (`ObjRef::TriggerObject`), e "um deles" pede escolher dentro de um
/// CONJUNTO que a habilidade disparada não guarda.
pub(super) fn one_or_more_creatures_deal_combat_damage(
    lower: &str,
) -> Option<(TriggerCondition, &str, bool)> {
    let body = lower.strip_prefix("whenever one or more ")?;
    let (subject_phrase, rest) = body
        .split_once(" deal combat damage to a player, ")
        .or_else(|| body.split_once(" deal combat damage to an opponent, "))?;
    let sel = subject(subject_phrase)?;
    Some((TriggerCondition::DealsCombatDamageToPlayer(sel), rest.trim(), false))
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
    // então quem sacrifica é sempre o dono do seletor — "you"/"an
    // opponent"/"a player" mudam QUEM, nunca a regra em si. Mayhem Devil e
    // Carmen, Cruel Skymarcher (cartas reais do catálogo) usam a forma "a
    // player sacrifices", que antes ficava de fora porque só "you sacrifice"
    // tinha reconhecedor. (28/08/2026)
    for (prefix, who) in [
        ("you sacrifice ", PlayerRef::You),
        ("an opponent sacrifices ", PlayerRef::Opponents),
        ("a player sacrifices ", PlayerRef::Each),
    ] {
        let Some(phrase) = clause.strip_prefix(prefix) else { continue };
        if let Some(mut sel) = subject(phrase) {
            sel.owner_scope = Some(who);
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
        // CR 702.29a — ciclar é "descarte esta carta" com um verbo próprio, e
        // o motor emite o MESMO `GameEvent::CardDiscarded` pelos dois
        // caminhos (`engine/cast.rs:2407` ciclando, `engine/turn.rs:1181`
        // descartando). "Cycle or discard" escreve os dois nomes só para
        // deixar claro ao jogador que ciclar conta — o evento por trás é um
        // só, então basta o mesmo `CardDiscarded` que já serve "discards a
        // card" sozinho.
        //
        // Sem o "or discard" a leitura muda: "whenever you cycle a card"
        // (sozinho, sem a frase toda) fica de fora de propósito — ali só
        // CICLAR deveria disparar, e `CardDiscarded` também dispararia com
        // descarte comum, fazendo a carta disparar mais do que ela manda.
        // (28/08/2026)
        "you cycle or discard a card" | "you cycle or discard another card" => {
            TriggerCondition::CardDiscarded(You)
        }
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
        // CR 205.4c e o lembrete impresso: histórico é artefato, lendário ou
        // Saga. Não é tipo nem supertipo — é a disjunção dos três.
        "historic" => Some(Filter::Or(vec![
            Filter::HasType(CardType::Artifact),
            Filter::HasSupertype(Supertype::Legendary),
            Filter::HasSubtype("Saga".to_string()),
        ])),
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
    // "a spell that's both red and white" — os mímicos de Shadowmoor. "Both"
    // é conjunção de CORES, não de tipos, e por isso tem léxico próprio: o
    // vocabulário geral leria "red and white" como duas palavras soltas.
    if let Some((head, tail)) = phrase.split_once(" that's both ") {
        let mut parts = vec![cast_spell_filter(head)?];
        for word in tail.split(" and ") {
            parts.push(Filter::HasColor(color_by_name(word.trim())?));
        }
        return Some(Filter::And(parts));
    }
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
///
/// A lista de três ou mais usa vírgula no lugar do primeiro "ou" ("an instant,
/// sorcery, or Wizard"). A vírgula ali é o MESMO conectivo, então a frase é
/// achatada para a forma com "or" antes de separar — o léxico continua um só.
fn spell_filter(phrase: &str) -> Option<Filter> {
    let flattened;
    let phrase = if phrase.contains(", ") {
        flattened = phrase.replace(", or ", " or ").replace(", ", " or ");
        flattened.as_str()
    } else {
        phrase
    };
    if !phrase.contains(" or ") {
        return spell_word_group(phrase);
    }
    let mut alts = Vec::new();
    for part in phrase.split(" or ") {
        alts.push(spell_word_group(part)?);
    }
    Some(Filter::Or(alts))
}

/// Separa o sintagma da mágica conjurada do corpo do gatilho.
///
/// A vírgula que fecha o sintagma NÃO é necessariamente a primeira: em "an
/// instant, sorcery, or Wizard spell, draw a card" há duas vírgulas dentro do
/// próprio sintagma. Cada vírgula é tentada da esquerda para a direita e vale a
/// primeira cujo sintagma INTEIRO é reconhecido — quem decide é o vocabulário
/// fechado de `cast_spell_filter`, e por ser fechado o corte mais curto que
/// passa é o certo. (24/08/2026)
fn split_spell_phrase(rest: &str) -> Option<(Filter, &str)> {
    let mut at = 0usize;
    while let Some(found) = rest[at..].find(", ") {
        let cut = at + found;
        if let Some(filter) = cast_spell_filter(&rest[..cut]) {
            return Some((filter, rest[cut + 2..].trim()));
        }
        at = cut + 2;
    }
    None
}

/// "Whenever a player casts a noncreature spell, ..." — quem conjura e o quê.
/// Sem sintagma de dono o gatilho vale para qualquer jogador, que é justamente
/// o que "a player" diz.
///
/// "When" e "whenever" descrevem o MESMO gatilho (CR 603.1) — a diferença é
/// editorial, e o oráculo usa "when" quando o evento tende a acontecer uma vez.
/// "When you cast this spell" não entra por aqui e continua de fora: aquilo é
/// gatilho de conjuração, que resolve ANTES da própria mágica, e o sintagma
/// "this spell" não passa pelo léxico fechado. (24/08/2026)
pub(super) fn casts_spell(lower: &str) -> Option<(TriggerCondition, &str, bool)> {
    let body = lower.strip_prefix("whenever ").or_else(|| lower.strip_prefix("when "))?;
    let (who, rest) = body.split_once(" casts ").or_else(|| body.split_once(" cast "))?;
    let owner_scope = match who {
        "you" => Some(PlayerRef::You),
        "an opponent" => Some(PlayerRef::Opponents),
        "a player" => None,
        _ => return None,
    };
    let (filter, rest) = split_spell_phrase(rest)?;
    let sel = Selector { zone: ZoneScope::Stack, filter, owner_scope, max: None };
    Some((TriggerCondition::SpellCast(sel), rest, false))
}

// ---------------------------------------------------------------------------
// Testes do léxico
// ---------------------------------------------------------------------------

#[cfg(test)]
mod lexico_tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]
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

    /// "This Class"/"This Spacecraft" é a própria carta (CR 109.2), e o verbo no
    /// plural das cartas de nome duplo descreve o mesmo evento do singular.
    #[test]
    fn perifrase_e_plural_viram_a_propria_carta() {
        for texto in [
            "when this spacecraft enters, draw a card",
            "when this class enters, draw a card",
            "when this case enters, draw a card",
            "when this siege enters, draw a card",
            "when ~ enter, draw a card",
        ] {
            assert_eq!(
                gatilho(texto).trigger,
                TriggerCondition::EntersBattlefield(self_sel()),
                "{texto}"
            );
        }
        assert_eq!(
            gatilho("whenever ~ attack, draw a card").trigger,
            TriggerCondition::Attacks(self_sel())
        );
        assert_eq!(
            gatilho("whenever ~ enter or attack, draw a card").trigger,
            TriggerCondition::Any(vec![
                TriggerCondition::EntersBattlefield(self_sel()),
                TriggerCondition::Attacks(self_sel()),
            ])
        );
        // "This card" não está na lista: ela também nomeia carta na mão e no
        // cemitério, e trocar por `~` daria gatilho de zona errada.
        assert!(nao_reconhecido("when this card enters, draw a card"));
        // Sujeito COMPOSTO mantém o plural: ali ele está gramaticalmente
        // correto, e singularizar quebraria o batalhão, que lê a frase inteira.
        assert_eq!(
            gatilho("whenever ~ and at least two other creatures attack, draw a card")
                .intervening_if,
            Condition::YouControlAtLeast(3, Filter::Attacking)
        );
    }

    /// "Durante o turno de um oponente" é exigência sobre o jogador ativo, e o
    /// evento continua sendo o de conjuração.
    #[test]
    fn restricao_de_turno_vira_condicao_de_intervencao() {
        let alheio = gatilho("whenever you cast a spell during an opponent's turn, draw a card");
        let TriggerCondition::SpellCast(sel) = alheio.trigger.clone() else {
            panic!("não virou conjuração")
        };
        assert_eq!(sel.owner_scope, Some(PlayerRef::You));
        assert_eq!(
            alheio.intervening_if,
            Condition::Not(Box::new(Condition::IsYourTurn))
        );

        let seu = gatilho("whenever you cast a spell during your turn, draw a card");
        assert_eq!(seu.intervening_if, Condition::IsYourTurn);
    }

    /// Lista de três com vírgula é o mesmo "ou" — e a vírgula que fecha o
    /// sintagma é a ÚLTIMA dele, não a primeira da frase.
    #[test]
    fn lista_de_tipos_com_virgula() {
        let t = gatilho("whenever you cast an instant, sorcery, or wizard spell, draw a card");
        let TriggerCondition::SpellCast(sel) = t.trigger else { panic!("não virou conjuração") };
        assert_eq!(
            sel.filter,
            Filter::Or(vec![
                Filter::HasType(CardType::Instant),
                Filter::HasType(CardType::Sorcery),
                Filter::HasSubtype("Wizard".to_string()),
            ])
        );
    }

    /// Histórico é artefato, lendário ou Saga (CR 205.4c) — disjunção, não tipo.
    #[test]
    fn magica_historica() {
        let t = gatilho("whenever you cast a historic spell, draw a card");
        let TriggerCondition::SpellCast(sel) = t.trigger else { panic!("não virou conjuração") };
        assert_eq!(
            sel.filter,
            Filter::Or(vec![
                Filter::HasType(CardType::Artifact),
                Filter::HasSupertype(Supertype::Legendary),
                Filter::HasSubtype("Saga".to_string()),
            ])
        );
    }

    /// "When" e "whenever" são o mesmo gatilho (CR 603.1); "this spell" continua
    /// de fora porque gatilho de conjuração resolve antes da mágica.
    #[test]
    fn when_conjura_igual_a_whenever() {
        let t = gatilho("when an opponent casts a creature spell, draw a card");
        let TriggerCondition::SpellCast(sel) = t.trigger else { panic!("não virou conjuração") };
        assert_eq!(sel.owner_scope, Some(PlayerRef::Opponents));
        assert_eq!(sel.filter, Filter::HasType(CardType::Creature));
        assert!(nao_reconhecido("when you cast this spell, draw a card"));
    }

    /// Habilidade de mana não passa pela pilha e não emite
    /// `GameEvent::AbilityActivated`, então a ressalva impressa é redundante.
    #[test]
    fn ativacao_de_habilidade() {
        let t = gatilho("whenever you activate an ability of an artifact, draw a card");
        let TriggerCondition::AbilityActivated(sel) = t.trigger else {
            panic!("não virou ativação")
        };
        assert_eq!(sel.owner_scope, Some(PlayerRef::You));
        assert_eq!(sel.filter, Filter::HasType(CardType::Artifact));

        let alheio = gatilho(
            "whenever an opponent activates an ability of a creature that isn't a mana ability, draw a card",
        );
        let TriggerCondition::AbilityActivated(sel) = alheio.trigger else {
            panic!("não virou ativação")
        };
        assert_eq!(sel.owner_scope, Some(PlayerRef::Opponents));
        assert_eq!(sel.filter, Filter::HasType(CardType::Creature));

        let solto = gatilho("whenever a player activates an ability, draw a card");
        assert_eq!(
            solto.trigger,
            TriggerCondition::AbilityActivated(Selector::battlefield(Filter::Any))
        );
    }

    /// Heroísmo: "targets ~" e "targets a creature you control" viram o mesmo
    /// `BecomesTarget` que ward já alimenta em `engine/derived.rs`, com
    /// `spells_only: true` porque o evento é de conjuração.
    #[test]
    fn heroismo_vira_becomes_target_por_conjuracao() {
        let t = gatilho("whenever you cast a spell that targets ~, put a +1/+1 counter on ~");
        let TriggerCondition::BecomesTarget { targeted, by, spells_only } = t.trigger else {
            panic!("não virou BecomesTarget")
        };
        assert_eq!(targeted, self_sel());
        assert_eq!(by, PlayerRef::You);
        assert!(spells_only);

        let outro = gatilho(
            "whenever you cast a spell that targets a creature you control, put a +1/+1 counter on ~",
        );
        let TriggerCondition::BecomesTarget { targeted, .. } = outro.trigger else {
            panic!("não virou BecomesTarget")
        };
        assert_eq!(targeted.owner_scope, Some(PlayerRef::You));
        assert_eq!(targeted.filter, Filter::HasType(CardType::Creature));
    }

    /// CR 115.7: "becomes the target of" nas três variantes de dono de quem
    /// alveja, com "a spell" restringindo a mágica e "a spell or ability" não
    /// restringindo nada.
    #[test]
    fn torna_se_alvo_com_dono_de_quem_alveja() {
        let solto = gatilho("whenever ~ becomes the target of a spell or ability, draw a card");
        let TriggerCondition::BecomesTarget { by, spells_only, .. } = solto.trigger else {
            panic!("não virou BecomesTarget")
        };
        assert_eq!(by, PlayerRef::Each);
        assert!(!spells_only);

        let so_magica = gatilho("when ~ becomes the target of a spell, draw a card");
        let TriggerCondition::BecomesTarget { by, spells_only, .. } = so_magica.trigger else {
            panic!("não virou BecomesTarget")
        };
        assert_eq!(by, PlayerRef::Each);
        assert!(spells_only);

        let do_oponente = gatilho(
            "whenever ~ becomes the target of a spell or ability an opponent controls, create a 1/1 green elf warrior creature token",
        );
        let TriggerCondition::BecomesTarget { by, .. } = do_oponente.trigger else {
            panic!("não virou BecomesTarget")
        };
        assert_eq!(by, PlayerRef::Opponents);
    }

    /// "Pela primeira vez cada turno" sai da frase e vira `once_per_turn` — a
    /// habilidade continua reconhecida com a mesma condição de disparo.
    #[test]
    fn pela_primeira_vez_cada_turno_vira_once_per_turn() {
        let t = gatilho(
            "whenever ~ becomes the target of a spell or ability you control for the first time each turn, draw a card",
        );
        assert!(t.once_per_turn);
        let TriggerCondition::BecomesTarget { by, .. } = t.trigger else {
            panic!("não virou BecomesTarget")
        };
        assert_eq!(by, PlayerRef::You);
    }

    /// A marca só sai quando fecha a PRÓPRIA cláusula do gatilho: vírgula
    /// antes dela é ela falando de outra coisa, dentro do corpo.
    #[test]
    fn marca_dentro_do_corpo_nao_e_tirada_da_clausula() {
        let (clause, once) =
            strip_once_per_turn(Cow::Borrowed("when ~ dies, draw a card for the first time each turn"));
        assert!(!once);
        assert_eq!(clause, "when ~ dies, draw a card for the first time each turn");

        let (clause, once) = strip_once_per_turn(Cow::Borrowed(
            "whenever ~ becomes the target of a spell or ability for the first time each turn, draw a card",
        ));
        assert!(once);
        assert_eq!(
            clause,
            "whenever ~ becomes the target of a spell or ability, draw a card"
        );
    }

    /// "Both" liga CORES, e o mímico só quer as duas juntas.
    #[test]
    fn magica_de_duas_cores_exatas() {
        let t = gatilho("whenever you cast a spell that's both red and white, draw a card");
        let TriggerCondition::SpellCast(sel) = t.trigger else { panic!("não virou conjuração") };
        assert_eq!(
            sel.filter,
            Filter::And(vec![
                Filter::Any,
                Filter::HasColor(mtg_core::mana::Color::Red),
                Filter::HasColor(mtg_core::mana::Color::White),
            ])
        );
    }

    /// Old Rutstein (carta real do catálogo): "When ~ enters and at the
    /// beginning of your upkeep, mill a card." Antes desta regra o texto
    /// ficava com `unsupported_reason = "gatilho 'when ~ enters and at the'"`
    /// e a carta inteira não compilava — não é um "and" lógico (as duas coisas
    /// não precisam acontecer juntas), é a mesma habilidade valendo para dois
    /// eventos, o que `TriggerCondition::Any` já expressa. (24/08/2026)
    #[test]
    fn entra_e_upkeep_vira_any_por_carta_real() {
        let t = gatilho("when ~ enters and at the beginning of your upkeep, mill a card");
        let TriggerCondition::Any(partes) = t.trigger else { panic!("não virou Any") };
        assert_eq!(
            partes,
            vec![
                TriggerCondition::EntersBattlefield(self_sel()),
                TriggerCondition::BeginningOfUpkeep(PlayerRef::You),
            ]
        );

        // Passo raro sem reconhecedor: metade não compila, então a frase
        // inteira tem de continuar de fora — compilar só o ETB dispararia
        // menos do que a carta manda.
        assert!(nao_reconhecido(
            "when ~ enters and at the beginning of the first upkeep in a game where it's your commander, mill a card"
        ));
    }

    /// Shrieking Specter (carta real do catálogo, `data/catalog.db`):
    /// "Whenever this creature attacks, defending player discards a card."
    /// Antes de "defending player" entrar em `SUBJECTS`
    /// (`compile/effect_player.rs`) o `unsupported_reason` gravado era
    /// literalmente `"frase 'defending player discards a card'"`, e a carta
    /// inteira reprovava — o gatilho de ataque já compilava, só o corpo não.
    /// `PlayerRef::TriggerPlayer` (e não `Opponents`) é o que faz o descarte
    /// cair só no jogador que a criatura atacou, inclusive em mesa de quatro.
    /// (24/08/2026)
    #[test]
    fn jogador_defensor_descarta_carta_real() {
        let t = gatilho("whenever ~ attacks, defending player discards a card");
        assert_eq!(t.trigger, TriggerCondition::Attacks(self_sel()));
        assert_eq!(
            t.effect,
            mtg_core::ir::Effect::Discard {
                count: mtg_core::ir::Value::Const(1),
                player: PlayerRef::TriggerPlayer,
                filter: Filter::Any,
                random: false,
            }
        );
    }

    /// Curator of Mysteries (carta real do catálogo): "Whenever you cycle or
    /// discard another card, scry 1." Ciclar É descartar (CR 702.29a) — os
    /// dois caminhos do motor emitem o mesmo `GameEvent::CardDiscarded`
    /// (`engine/cast.rs:2407` e `engine/turn.rs:1181`) — então a frase dupla
    /// cai no mesmo `CardDiscarded` que já serve "discards a card" sozinho.
    #[test]
    fn ciclar_ou_descartar_e_o_mesmo_evento_de_descarte() {
        let t = gatilho("whenever you cycle or discard another card, scry 1");
        assert_eq!(t.trigger, TriggerCondition::CardDiscarded(PlayerRef::You));

        let sem_outra = gatilho("whenever you cycle or discard a card, scry 1");
        assert_eq!(sem_outra.trigger, TriggerCondition::CardDiscarded(PlayerRef::You));

        // Sem o "or discard" a frase pede só o evento de CICLAR, que o motor
        // não distingue do descarte comum — compilar aqui faria a carta
        // disparar também com descarte que não veio de ciclagem nenhuma.
        assert!(nao_reconhecido("whenever a player cycles a card, scry 1"));
    }

    /// Up the Beanstalk e Brinelin, the Moon Kraken (cartas reais do
    /// catálogo): "When ~ enters and whenever you cast a spell with mana
    /// value 5 or greater, draw a card." A segunda metade é delegada a
    /// `casts_spell`, que já sabe separar filtro de mana value — aceitar só a
    /// entrada dispararia menos do que a carta manda.
    #[test]
    fn entra_e_conjuracao_com_valor_de_mana_vira_any() {
        let t = gatilho(
            "when ~ enters and whenever you cast a spell with mana value 5 or greater, draw a card",
        );
        let TriggerCondition::Any(partes) = t.trigger else { panic!("não virou Any") };
        assert_eq!(partes[0], TriggerCondition::EntersBattlefield(self_sel()));
        let TriggerCondition::SpellCast(sel) = &partes[1] else {
            panic!("segunda metade não virou conjuração: {:?}", partes[1])
        };
        assert_eq!(sel.filter, Filter::And(vec![Filter::Any, Filter::ManaValueAtLeast(5)]));

        // Rendmaw, Creaking Nest (carta real): a segunda metade é "play a
        // card with two or more card types", que nenhum reconhecedor de
        // conjuração ou de evento de jogador entende. Aceitar só o ETB
        // dispararia menos do que a carta manda, então a carta inteira
        // continua de fora.
        assert!(nao_reconhecido(
            "when ~ enters and whenever you play a card with two or more card types, draw a card"
        ));
    }

    /// O ciclo dos Shrine (cartas reais do catálogo, ex.: Shrine of Burning
    /// Rage): "At the beginning of your upkeep and whenever you cast a red
    /// spell, put a charge counter on this artifact."
    #[test]
    fn upkeep_e_conjuracao_de_cor_vira_any() {
        let t = gatilho(
            "at the beginning of your upkeep and whenever you cast a red spell, put a charge counter on ~",
        );
        let TriggerCondition::Any(partes) = t.trigger else { panic!("não virou Any") };
        assert_eq!(partes[0], TriggerCondition::BeginningOfUpkeep(PlayerRef::You));
        let TriggerCondition::SpellCast(sel) = &partes[1] else {
            panic!("segunda metade não virou conjuração: {:?}", partes[1])
        };
        assert_eq!(sel.filter, Filter::HasColor(mtg_core::mana::Color::Red));
    }

    /// Speedball, New Warrior (carta real do catálogo): "Whenever a player
    /// casts a spell that targets ~, he gets +2/+2 until end of turn." Mesmo
    /// `BecomesTarget` de heroísmo, com `by` variando pelo sujeito que
    /// conjura em vez de travado em `You`.
    #[test]
    fn conjuracao_que_alveja_aceita_sujeito_qualquer_jogador() {
        let t = gatilho("whenever a player casts a spell that targets ~, ~ gets +2/+2 until end of turn");
        let TriggerCondition::BecomesTarget { targeted, by, spells_only } = t.trigger else {
            panic!("não virou BecomesTarget")
        };
        assert_eq!(targeted, self_sel());
        assert_eq!(by, PlayerRef::Each);
        assert!(spells_only);

        let do_oponente =
            gatilho("whenever an opponent casts a spell that targets ~, ~ gets +2/+2 until end of turn");
        let TriggerCondition::BecomesTarget { by, .. } = do_oponente.trigger else {
            panic!("não virou BecomesTarget")
        };
        assert_eq!(by, PlayerRef::Opponents);
    }

    /// Drinker of Sorrow e Umezawa's Jitte (cartas reais do catálogo): "deals
    /// combat damage" sozinho, sem "to a player" nem "to an opponent" — o dano
    /// pode ir a jogador OU a permanente, e são dois eventos diferentes no
    /// motor (`GameEvent::DamageDealtToPlayer` / `GameEvent::DamageDealt`),
    /// por isso `Any` dos dois. "Equipped creature" é sujeito livre (não
    /// `~`), então passa por `subject_permanent_event`, o mesmo caminho de
    /// "becomes tapped" e companhia.
    #[test]
    fn dano_de_combate_sem_alvo_dito() {
        let proprio = gatilho("whenever ~ deals combat damage, sacrifice a permanent");
        assert_eq!(
            proprio.trigger,
            TriggerCondition::Any(vec![
                TriggerCondition::DealsCombatDamage(self_sel()),
                TriggerCondition::DealsCombatDamageToPlayer(self_sel()),
            ])
        );

        let equipada = gatilho(
            "whenever equipped creature deals combat damage, put two charge counters on ~",
        );
        let sel_equipada = Selector::battlefield(Filter::AttachedHost);
        assert_eq!(
            equipada.trigger,
            TriggerCondition::Any(vec![
                TriggerCondition::DealsCombatDamage(sel_equipada.clone()),
                TriggerCondition::DealsCombatDamageToPlayer(sel_equipada),
            ])
        );

        // A forma "to a player"/"to an opponent" continua caindo no
        // reconhecedor mais específico, e não neste: aquele já é o evento
        // exato, sem precisar somar os dois.
        let a_jogador = gatilho("whenever ~ deals combat damage to a player, draw a card");
        assert_eq!(a_jogador.trigger, TriggerCondition::DealsCombatDamageToPlayer(self_sel()));
    }

    /// Mary Jane Watson e Elrond, Moon-Reader (cartas reais do catálogo): a
    /// frase "This ability triggers only once each turn." aparece separada
    /// do resto por ponto final, não dentro da oração do gatilho — por isso
    /// precisa de um corte próprio, feito ANTES de qualquer reconhecedor
    /// rodar. Sem ele as duas reprovavam com `frase 'this ability triggers
    /// only once each'`, porque `parse_effect_block` recebia a frase de
    /// restrição como se fosse mais um efeito.
    #[test]
    fn frase_de_restricao_no_fim_do_paragrafo_vira_once_per_turn() {
        let t = gatilho("whenever a spider you control enters, draw a card. this ability triggers only once each turn");
        let mut esperado = Selector::battlefield(Filter::HasSubtype("Spider".to_string()));
        esperado.owner_scope = Some(PlayerRef::You);
        assert_eq!(t.trigger, TriggerCondition::EntersBattlefield(esperado));
        assert!(t.once_per_turn);
        assert_eq!(
            t.effect,
            mtg_core::ir::Effect::DrawCards { count: mtg_core::ir::Value::Const(1), player: PlayerRef::You }
        );

        let ativacao = gatilho(
            "whenever you activate an ability of a creature, draw a card. this ability triggers only once each turn",
        );
        assert!(ativacao.once_per_turn);
        assert!(matches!(ativacao.trigger, TriggerCondition::AbilityActivated(_)));

        // A frase só sai quando fecha o PARÁGRAFO inteiro: sobrar texto
        // depois dela (não deveria acontecer, mas a guarda é a mesma cautela
        // de `strip_once_per_turn`) faz o corte não rodar — a frase de
        // restrição segue no meio do corpo e derruba a compilação do EFEITO,
        // não do gatilho (que aqui é reconhecido normalmente). O resultado
        // continua sendo carta reprovada, só que por outro motivo: melhor que
        // cortar a frase errada e mentir que ela é a restrição.
        let sobrou_texto = parse_triggered(
            "whenever ~ enters, this ability triggers only once each turn. draw a card",
            "x",
        );
        assert!(sobrou_texto.is_err(), "{sobrou_texto:?}");
    }

    /// Storrev e Bilbo ficam de fora de propósito ("a player or planeswalker",
    /// "a player or battle"): `DealsCombatDamage` só filtra quem CAUSA o dano,
    /// não quem recebe, e o motor emite o MESMO evento para dano a criatura,
    /// planeswalker e batalha — somar `DealsCombatDamageToPlayer` a ele para
    /// cobrir planeswalker faria a habilidade disparar também contra
    /// bloqueadora, coisa que a carta não manda (visto com trample). "A
    /// creature" sozinho não tem essa ambiguidade: o alvo do dano é o único
    /// participante que falta filtrar, e `Condition::Matches` sobre
    /// `ObjRef::TriggerSource` (o "objeto secundário do evento", que aqui é o
    /// alvo) resolve isso com fidelidade — é o mesmo objeto que
    /// `engine/triggers.rs` já guarda para este evento.
    #[test]
    fn dano_de_combate_a_criatura_filtra_pelo_tipo_do_alvo() {
        // Mirri the Cursed (carta real do catálogo).
        let t = gatilho("whenever ~ deals combat damage to a creature, put a +1/+1 counter on ~");
        assert_eq!(t.trigger, TriggerCondition::DealsCombatDamage(self_sel()));
        assert_eq!(
            t.intervening_if,
            Condition::Matches(ObjRef::TriggerSource, Filter::HasType(CardType::Creature))
        );

        // "To a player or planeswalker" continua sem reconhecedor: o IR não
        // distingue o tipo do alvo dentro de `DealsCombatDamage`.
        assert!(nao_reconhecido(
            "whenever ~ deals combat damage to a player or planeswalker, draw a card"
        ));
    }

    /// Electryte (carta real do catálogo): "defending player" é só outro
    /// nome para o mesmo jogador que "a player"/"an opponent" já descrevem
    /// neste evento — dano de combate só vai ao jogador DEFENSOR (CR
    /// 506.2/510.1), então não muda o `TriggerCondition`, só a redação. O
    /// corpo real de Electryte ("it deals damage equal to its power to each
    /// blocking creature") continua fora por um motivo À PARTE, de outra
    /// família (nenhum `SENTENCE_RULE` de `effect.rs` entende "to each
    /// blocking creature" como seletor de alvo) — por isso o corpo aqui usa
    /// o mesmo efeito de "defending player" já provado em
    /// `jogador_defensor_descarta_carta_real`, só para isolar o que É desta
    /// família: o reconhecimento do próprio gatilho.
    #[test]
    fn dano_de_combate_ao_jogador_defensor() {
        let t = gatilho(
            "whenever ~ deals combat damage to defending player, defending player discards a card",
        );
        assert_eq!(t.trigger, TriggerCondition::DealsCombatDamageToPlayer(self_sel()));
    }

    /// Frostweb Spider, High-Rise Sawjack e Crimson Roc (cartas reais do
    /// catálogo): o qualificador da criatura atacante vira `intervening_if`
    /// sobre `ObjRef::TriggerSource`, e o gatilho em si continua sendo
    /// `Blocks(~)` puro — a mesma leitura de `damage_target_is_creature`.
    #[test]
    fn bloqueia_criatura_com_qualificador_vira_condicao_de_intervencao() {
        let com_voar = gatilho("whenever ~ blocks a creature with flying, ~ gets +2/+0 until end of turn");
        assert_eq!(com_voar.trigger, TriggerCondition::Blocks(self_sel()));
        assert_eq!(
            com_voar.intervening_if,
            Condition::Matches(ObjRef::TriggerSource, Filter::HasKeyword(mtg_core::ir::Keyword::Flying))
        );

        let sem_voar = gatilho(
            "whenever ~ blocks a creature without flying, ~ gets +1/+0 and gains first strike until end of turn",
        );
        assert_eq!(sem_voar.trigger, TriggerCondition::Blocks(self_sel()));
        assert_eq!(
            sem_voar.intervening_if,
            Condition::Matches(
                ObjRef::TriggerSource,
                Filter::Not(Box::new(Filter::HasKeyword(mtg_core::ir::Keyword::Flying)))
            )
        );

        // A direção OPOSTA continua de fora: `trigger_source` de
        // `BecomesBlocked` é só o PRIMEIRO bloqueador, e com dois ou mais o
        // motor não sabe se o qualificador vale para algum deles.
        assert!(nao_reconhecido(
            "whenever ~ becomes blocked by a creature with flying, ~ gets +2/+0 until end of turn"
        ));
    }

    /// The Dogronmaster e Blood Artist (cartas reais do catálogo): "~ or
    /// another X enters/dies" é a mesma forma composta que
    /// `subject_permanent_event` já lê para "attacks", só que
    /// `whenever_enters`/`whenever_dies` chamavam `parse_selector_phrase`
    /// direto, sem passar pelo `subject` que descasca o "~ or another ". O
    /// gatilho de entrada usa a cláusula simplificada (sem "the battlefield
    /// under your control", que The Dogronmaster também tem impresso): essa
    /// cauda continua sem reconhecedor, é gap separado desta correção.
    #[test]
    fn self_ou_outra_criatura_vira_sujeito_composto_em_entra_e_morre() {
        let entra = gatilho("whenever ~ or another dragon or dog enters, draw a card");
        let TriggerCondition::EntersBattlefield(sel) = entra.trigger else {
            panic!("não virou entrada")
        };
        assert_eq!(
            sel.filter,
            Filter::Or(vec![
                Filter::HasSubtype("Dragon".to_string()),
                Filter::HasSubtype("Dog".to_string()),
            ])
        );

        let morre = gatilho("whenever ~ or another creature dies, draw a card");
        assert_eq!(
            morre.trigger,
            TriggerCondition::Dies(Selector::battlefield(Filter::HasType(CardType::Creature)))
        );

        // "with flash or haste" continua de fora: nenhum `QUALIFIER_RULE`
        // sabe ligar dois qualificadores com "or" (Shadow the Hedgehog,
        // carta real do catálogo, fica sem compilar por este motivo, não
        // pela correção desta rodada).
        assert!(nao_reconhecido(
            "whenever ~ or another creature you control with flash or haste dies, draw a card"
        ));
    }

    /// Jinxed Ring (carta real do catálogo, corpo simplificado para
    /// "~ deals 1 damage to you" — o original é idêntico): "your" no destino
    /// é DONO do cemitério (CR 400.2), não controle, e por isso vira
    /// `Filter::OwnedBy(You)` amarrado ao sujeito livre. "From anywhere"
    /// (Bone Rattler) e "from your library" (Creeping Chill), ambas cartas
    /// reais, continuam de fora — são outra transição de zona.
    #[test]
    fn morre_no_cemiterio_do_dono_exige_ownedby() {
        let base = subject("a nontoken permanent").expect("sintagma válido");
        let t = gatilho(
            "whenever a nontoken permanent is put into your graveyard from the battlefield, ~ deals 1 damage to you",
        );
        let TriggerCondition::Dies(sel) = t.trigger else { panic!("não virou morte") };
        assert_eq!(sel.filter, Filter::And(vec![base.filter, Filter::OwnedBy(PlayerRef::You)]));
        assert!(!t.triggers_from_graveyard, "sujeito livre não segue disparando do cemitério");

        assert!(nao_reconhecido(
            "whenever a nontoken creature is put into your graveyard from anywhere, exile it"
        ));
        assert!(nao_reconhecido(
            "when ~ is put into your graveyard from your library, you may exile it"
        ));
    }

    /// Simian Sling e Acquisition Octopus (cartas reais do catálogo, CR
    /// 702.151j Reconfigure): anexado, `~` deixa de ser criatura, e quem
    /// participa do combate é a criatura equipada — as duas metades nunca
    /// valem ao mesmo tempo, por isso `Any` sem risco de disparo duplicado.
    /// Corpo simplificado para "draw a card": o corpo real de Simian Sling
    /// ("it deals 1 damage to defending player") continua de fora por um
    /// motivo À PARTE, de outra família (nenhum `SENTENCE_RULE` de
    /// `effect.rs` entende "it" como sujeito de dano) — isolar o corpo
    /// prova só o que É desta família: o reconhecimento do gatilho.
    #[test]
    fn self_ou_criatura_equipada_vira_any_de_reconfigure() {
        let bloqueada =
            gatilho("whenever ~ or equipped creature becomes blocked, draw a card");
        assert_eq!(
            bloqueada.trigger,
            TriggerCondition::Any(vec![
                TriggerCondition::BecomesBlocked(self_sel()),
                TriggerCondition::BecomesBlocked(Selector::battlefield(Filter::AttachedHost)),
            ])
        );
        assert!(!bloqueada.triggers_from_graveyard);

        let ataca = gatilho("whenever ~ or equipped creature attacks, draw a card");
        assert_eq!(
            ataca.trigger,
            TriggerCondition::Any(vec![
                TriggerCondition::Attacks(self_sel()),
                TriggerCondition::Attacks(Selector::battlefield(Filter::AttachedHost)),
            ])
        );
    }

    /// Mayhem Devil (carta real do catálogo): "a player sacrifices" é o
    /// mesmo evento de "you sacrifice", só que quem sacrifica pode ser
    /// qualquer jogador — CR 701.17a garante que é sempre o PRÓPRIO
    /// permanente de quem sacrifica, então o dono do seletor segue quem a
    /// frase nomeia.
    #[test]
    fn sacrificio_de_qualquer_jogador_vira_evento_de_sacrificio() {
        let t = gatilho("whenever a player sacrifices a permanent, ~ deals 1 damage to any target");
        let TriggerCondition::Sacrificed(sel) = t.trigger else {
            panic!("não virou evento de sacrifício")
        };
        assert_eq!(sel.owner_scope, Some(PlayerRef::Each));
        assert!(!t.triggers_from_graveyard);

        let do_oponente = gatilho("whenever an opponent sacrifices a creature, draw a card");
        let TriggerCondition::Sacrificed(sel) = do_oponente.trigger else {
            panic!("não virou evento de sacrifício")
        };
        assert_eq!(sel.owner_scope, Some(PlayerRef::Opponents));
    }

    // -----------------------------------------------------------------
    // "That creature" em bloqueio nomeia a OUTRA criatura (28/08/2026)
    // -----------------------------------------------------------------

    /// Sylvan Basilisk (carta real do catálogo): quem bloqueou `~` é quem
    /// morre, não `~`. O motor amarra `trigger_object` à PRÓPRIA fonte neste
    /// evento (`engine/triggers.rs::match_condition`, braço `BecomesBlocked`)
    /// — é `trigger_source` que guarda o bloqueador. Antes desta regra a
    /// carta reprovava com "objeto 'that creature'": a descrição do
    /// antecedente saía vazia (`IsSelf` não diz "creature" por si) e o pronome
    /// nunca batia contra nada.
    #[test]
    fn becomes_blocked_destroys_the_other_creature() {
        let t = gatilho("whenever ~ becomes blocked by a creature, destroy that creature");
        assert_eq!(t.trigger, TriggerCondition::BecomesBlocked(self_sel()));
        assert_eq!(
            t.effect,
            Effect::Destroy { target: ObjRef::TriggerSource, no_regeneration: false }
        );
    }

    /// Engulfing Slagwurm (carta real do catálogo): a forma composta
    /// "blocks or becomes blocked" precisa da mesma troca — `self_compound`
    /// já reconhecia a condição, só o corpo reprovava.
    #[test]
    fn blocks_or_becomes_blocked_destroys_the_other_creature() {
        let t = gatilho("whenever ~ blocks or becomes blocked by a creature, destroy that creature");
        assert_eq!(
            t.trigger,
            TriggerCondition::Any(vec![
                TriggerCondition::Blocks(self_sel()),
                TriggerCondition::BecomesBlocked(self_sel()),
            ])
        );
        assert_eq!(
            t.effect,
            Effect::Destroy { target: ObjRef::TriggerSource, no_regeneration: false }
        );
    }

    /// Sem "that creature" no corpo, "it" continua sendo a PRÓPRIA fonte —
    /// exatamente o comportamento de antes desta regra (Jungle Wurm, Battle-
    /// Scarred Goblin: cartas reais que usam "it" para falar de si mesma
    /// depois de "becomes blocked"). A troca só liga quando o corpo nomeia
    /// "that creature" de verdade (`self_combat_condition` +
    /// `body.contains("that creature")` em `parse_triggered`); sem essa
    /// segunda condição este teste quebraria.
    #[test]
    fn becomes_blocked_without_that_creature_keeps_it_as_the_source() {
        let t = gatilho("whenever ~ becomes blocked, it gets +1/+1 until end of turn");
        assert_eq!(t.trigger, TriggerCondition::BecomesBlocked(self_sel()));
        assert_eq!(
            t.effect,
            Effect::ModifyPT {
                target: ObjRef::TriggerObject,
                power: Value::Const(1),
                toughness: Value::Const(1),
                duration: mtg_core::ir::Duration::EndOfTurn,
            }
        );
    }

    // -----------------------------------------------------------------
    // "That creature" em dano de combate nomeia a VÍTIMA, não a fonte
    // (29/08/2026)
    // -----------------------------------------------------------------

    /// Voracious Cobra, Mephitic Ooze, Stinkweed Imp (catálogo real): quem
    /// morre é a criatura que RECEBEU o dano, não `~`. O motor amarra
    /// `trigger_object` a quem CAUSOU o dano neste evento
    /// (`engine/triggers.rs::match_condition`, braço `DealsCombatDamage`) —
    /// é `trigger_source` que guarda a vítima. Antes desta regra a carta
    /// reprovava com "objeto 'that creature'": a descrição do antecedente
    /// saía como "permanent" (`IsSelf` não diz "creature" por si) e "that
    /// creature" nunca batia contra ela.
    #[test]
    fn combat_damage_destroys_the_victim_not_the_source() {
        let t = gatilho("whenever ~ deals combat damage to a creature, destroy that creature");
        assert_eq!(t.trigger, TriggerCondition::DealsCombatDamage(self_sel()));
        assert_eq!(
            t.effect,
            Effect::Destroy { target: ObjRef::TriggerSource, no_regeneration: false }
        );
    }

    /// Toxin Sliver (catálogo real): sujeito LIVRE ("a Sliver"), não `~`. A
    /// troca não pode depender do sujeito ser a própria fonte — diferente de
    /// Bloqueio, "to a creature" já introduz um substantivo próprio (a
    /// vítima) que não pode ser confundido com o sujeito de jeito nenhum,
    /// então `combat_damage_condition` não exige `self_sel()`.
    #[test]
    fn combat_damage_free_subject_also_destroys_the_victim() {
        let t = gatilho("whenever a sliver deals combat damage to a creature, destroy that creature");
        let TriggerCondition::DealsCombatDamage(sel) = t.trigger else {
            panic!("não virou evento de dano de combate: {:?}", t.trigger)
        };
        assert_eq!(sel.filter, Filter::HasSubtype("Sliver".to_string()));
        assert_eq!(
            t.effect,
            Effect::Destroy { target: ObjRef::TriggerSource, no_regeneration: false }
        );
    }

    // -----------------------------------------------------------------
    // "It" em Heroico/Valiant nomeia a própria fonte, nunca a mágica que a
    // alveja (29/08/2026)
    // -----------------------------------------------------------------

    /// O padrão Heroico (CR 702.33a): o item de pilha que virou o gatilho é a
    /// MÁGICA que alvejou `~` (`engine/triggers.rs::match_condition`, braço
    /// `BecomesTarget` — é ele que Ward precisa anular), nunca a criatura.
    /// "It" aqui sempre nomeia quem foi alvejado (`trigger_source`, que
    /// coincide com a própria fonte quando `targeted == self_sel()`), e
    /// nunca a mágica — ao contrário de Bloqueio/dano de combate, não existe
    /// leitura em que o pronome deveria ficar em `TriggerObject` nesta
    /// família, por isso `becomes_target_condition` não precisa da guarda de
    /// "that creature" no corpo.
    #[test]
    fn heroic_pattern_targets_the_creature_not_the_spell() {
        let t = gatilho("whenever you cast a spell that targets ~, put a +1/+1 counter on it");
        assert_eq!(
            t.trigger,
            TriggerCondition::BecomesTarget {
                targeted: self_sel(),
                by: PlayerRef::You,
                spells_only: true,
            }
        );
        assert_eq!(
            t.effect,
            Effect::AddCounters {
                target: ObjRef::TriggerSource,
                kind: CounterKind::PlusOnePlusOne,
                count: Value::Const(1),
            }
        );
    }

    // -----------------------------------------------------------------
    // "One or more creatures you control deal combat damage" (28/08/2026)
    // -----------------------------------------------------------------

    /// Ongoing Investigation, Grim Hireling, Nature's Will (cartas reais do
    /// catálogo): "um ou mais" é ênfase, não contagem — o motor dispara por
    /// objeto (`engine/triggers.rs`), e a condição é a MESMA de "a creature
    /// you control deals combat damage to a player" no singular.
    #[test]
    fn one_or_more_creatures_you_control_deal_combat_damage() {
        let t = gatilho(
            "whenever one or more creatures you control deal combat damage to a player, investigate",
        );
        let TriggerCondition::DealsCombatDamageToPlayer(sel) = t.trigger else {
            panic!("não virou evento de dano de combate a jogador: {:?}", t.trigger)
        };
        assert_eq!(sel.filter, Filter::HasType(CardType::Creature));
        assert_eq!(sel.owner_scope, Some(PlayerRef::You));
        assert!(!t.triggers_from_graveyard);
    }

    /// "Attack" (sem dano) não é a cauda que esta regra reconhece — sem este
    /// teste, um recorte apressado de `split_once` poderia aceitar a frase
    /// inteira como sujeito e devolver um seletor sem sentido nenhum em vez de
    /// simplesmente recusar.
    #[test]
    fn one_or_more_creatures_attack_is_not_claimed_by_the_damage_rule() {
        assert!(nao_reconhecido("whenever one or more creatures you control attack, draw a card"));
    }

    // -----------------------------------------------------------------
    // "Blocks or becomes blocked by <qualificador>" (29/08/2026)
    // -----------------------------------------------------------------

    /// Ghost Hounds (carta real do catálogo): o qualificador da OUTRA
    /// criatura do combate vira `intervening_if` sobre `TriggerSource`, e a
    /// condição de disparo continua sendo o `Any` puro que `self_compound`
    /// já montava. Sem esta regra a carta reprovava com o motivo "gatilho
    /// 'whenever ~ blocks or becomes blocked'": `self_compound` via "by a
    /// white creature" e não achava evento conhecido para essa metade.
    #[test]
    fn blocks_or_becomes_blocked_by_creature_com_cor_vira_condicao() {
        let t = gatilho(
            "whenever ~ blocks or becomes blocked by a white creature, ~ gains first strike until end of turn",
        );
        assert_eq!(
            t.trigger,
            TriggerCondition::Any(vec![
                TriggerCondition::Blocks(self_sel()),
                TriggerCondition::BecomesBlocked(self_sel()),
            ])
        );
        // `parse_selector_phrase` lê "white creature" inteiro (adjetivo de cor
        // + substantivo), diferente de `blocks_a_creature_qualified`, que só
        // recebe o que vem depois de "with " — por isso o filtro aqui carrega
        // os dois lados, não a cor sozinha.
        assert_eq!(
            t.intervening_if,
            Condition::Matches(
                ObjRef::TriggerSource,
                Filter::And(vec![
                    Filter::HasColor(mtg_core::mana::Color::White),
                    Filter::HasType(CardType::Creature),
                ])
            )
        );
    }

    /// Dwarven Soldier e Amphibious Kavu (cartas reais do catálogo): "one or
    /// more X" e "X and/or Y" no qualificador não mudam o CONJUNTO, só a
    /// redação — o "one or more" some antes do sintagma normal, e "and/or"
    /// já é `Filter::Or` de sempre.
    #[test]
    fn blocks_or_becomes_blocked_com_um_ou_mais_e_disjuncao() {
        let subtipo = gatilho(
            "whenever ~ blocks or becomes blocked by one or more orcs, ~ gets +0/+2 until end of turn",
        );
        assert_eq!(
            subtipo.intervening_if,
            Condition::Matches(ObjRef::TriggerSource, Filter::HasSubtype("Orc".to_string()))
        );

        let cores = gatilho(
            "whenever ~ blocks or becomes blocked by one or more blue and/or black creatures, ~ gets +3/+3 until end of turn",
        );
        let Condition::Matches(ObjRef::TriggerSource, Filter::Or(alts)) = cores.intervening_if
        else {
            panic!("qualificador com and/or não virou disjunção: {:?}", cores.intervening_if)
        };
        assert_eq!(alts.len(), 2);
    }

    /// "By a creature" sem qualificador nenhum continua pelo caminho de
    /// sempre (`self_compound`/`trim_event`): nada a filtrar além do que o
    /// próprio evento já garante, então `intervening_if` fica `Always`, não
    /// um `Matches` redundante.
    #[test]
    fn blocks_or_becomes_blocked_sem_qualificador_continua_sem_condicao() {
        let t = gatilho("whenever ~ blocks or becomes blocked by a creature, draw a card");
        assert_eq!(t.intervening_if, Condition::Always);
    }
}
