//! Família **efeito de substituição**.
//!
//! É a última tentativa do parágrafo de permanente, e a mais restrita: só o que
//! troca o modo como a carta ENTRA em jogo. Nunca devolve erro — parágrafo que
//! não seja substituição simplesmente não é dela, e o despachante de
//! [`super::ability`] é quem dá o motivo final.
//!
//! Substituição nova = uma função aqui + uma linha em `REPLACEMENT_RULES`.

use mtg_core::card::{Ability, ReplacementAbility, ReplacementEvent};
use mtg_core::ir::{Cmp, Condition, Cost, Effect, PlayerRef, Selector, Value};

use crate::parse::{parse_word_number, Parsed};

use super::counters;
use super::registry;
use super::selector::parse_filter_phrase;

pub(super) fn parse_replacement(lower: &str, original: &str) -> Parsed<Vec<Ability>> {
    for &rule in registry::REPLACEMENT_RULES {
        if let Some(found) = rule(lower, original) {
            return Ok(vec![found]);
        }
    }
    Ok(Vec::new())
}

pub(super) fn enters_tapped(lower: &str, original: &str) -> Option<Ability> {
    if lower != "~ enters tapped" && lower != "~ enters the battlefield tapped" {
        return None;
    }
    Some(Ability::Replacement(ReplacementAbility {
        event: ReplacementEvent::EntersTapped,
        replacement: Effect::Nothing,
        text: original.to_string(),
    }))
}

/// "~ enters tapped unless you control a Plains or an Island" — o ciclo das
/// *check lands*, das *fast lands* e das *slow lands*.
///
/// A carta impressa não tem duas habilidades: tem uma substituição de entrada
/// que só se aplica quando a pergunta ao campo de batalha dá negativo. Por isso
/// a condição entra no evento e não vira gatilho nem estática.
pub(super) fn enters_tapped_unless(lower: &str, original: &str) -> Option<Ability> {
    let rest = lower
        .strip_prefix("~ enters tapped unless ")
        .or_else(|| lower.strip_prefix("~ enters the battlefield tapped unless "))?;
    let condition = control_condition(rest)?;
    Some(Ability::Replacement(ReplacementAbility {
        event: ReplacementEvent::EntersTappedUnless(condition),
        replacement: Effect::Nothing,
        text: original.to_string(),
    }))
}

/// "you control two or more basic lands", "your opponents control eight or more
/// lands", "you control a Plains or an Island".
///
/// `None` em tudo que não seja contagem de permanente controlado. "unless a
/// player has 13 or less life" e "unless you have two or more opponents" são
/// outra pergunta — vida de um jogador qualquer, número de oponentes —, e nem o
/// `Value` nem o `Condition` de hoje as escrevem; responder por aproximação
/// daria uma carta que entra virada na hora errada.
fn control_condition(rest: &str) -> Option<Condition> {
    let (tail, owner) = [
        ("you control ", PlayerRef::You),
        ("your opponents control ", PlayerRef::Opponents),
        ("an opponent controls ", PlayerRef::Opponents),
    ]
    .into_iter()
    .find_map(|(prefix, who)| rest.strip_prefix(prefix).map(|tail| (tail, who)))?;

    let (cmp, n, phrase) = split_comparison(tail)?;
    let parsed = parse_filter_phrase(phrase).ok()?;
    let mut selector = Selector::battlefield(parsed.filter);
    // Dono escrito de novo dentro do sintagma manda: ele está mais perto do
    // substantivo que o prefixo da oração.
    selector.owner_scope = parsed.owner.or(Some(owner));
    Some(Condition::Compare(Value::Count(selector), cmp, Value::Const(n)))
}

/// "two or more basic lands" -> (`Ge`, 2, "basic lands"); "a Plains or an
/// Island" -> (`Ge`, 1, "a Plains or an Island").
///
/// O corte é pelo conectivo inteiro (" or more ", com os espaços) justamente
/// porque o sintagma também usa " or ": sem os espaços, "a Plains or an Island"
/// seria lido como comparação e a carta viraria outra.
fn split_comparison(tail: &str) -> Option<(Cmp, i32, &str)> {
    for (connective, cmp) in
        [(" or more ", Cmp::Ge), (" or greater ", Cmp::Ge), (" or fewer ", Cmp::Le)]
    {
        if let Some((count, phrase)) = tail.split_once(connective) {
            return Some((cmp, parse_word_number(count)?, phrase));
        }
    }
    // Sem conectivo de comparação o texto diz "unless you control a X", que é
    // "pelo menos um".
    Some((Cmp::Ge, 1, tail))
}

/// "As ~ enters, you may pay 2 life. If you don't, it enters tapped" — o ciclo
/// das *shocklands* e o verso-terreno das modais de Zendikar Rising e adiante.
///
/// É o parágrafo de maior peso do catálogo nas listas do usuário: 26 cartas,
/// 21 delas em 9 dos 11 baralhos, 48 slots de deck.
///
/// ## Por que não é `enters_tapped_unless`
///
/// A frase parece a irmã dela, e não é. `EntersTappedUnless` faz uma pergunta
/// ao campo de batalha — ninguém decide, nada muda. Aqui o controlador
/// **decide** e o pagamento **muda o estado**: a vida sai enquanto o terreno
/// entra. Por isso o evento carrega `Cost` e não `Condition`; a diferença está
/// escrita por inteiro em `ReplacementEvent::EntersTappedUnlessPay`.
///
/// ## O que a cauda tem de dizer
///
/// A conferência de "if you don't, <isto> enters tapped" não é decorativa:
/// existe carta cujo "you may pay N life" tem outra consequência ("if you
/// don't, sacrifice it", "if you don't, draw a card"), e aceitar a cauda no
/// escuro imprimiria uma carta diferente da que está no papel. Só as três
/// formas do sujeito reflexivo passam.
///
/// ## O que fica de fora, de propósito
///
/// "As ~ enters, choose a basic land type. Then you may pay 2 life. ..." (1
/// carta) tem uma escolha a mais que ninguém guarda hoje, e
/// "you may reveal a <tipo> card from your hand" (11 cartas) pede um
/// `Cost::Reveal` que `engine/cast.rs` não sabe pagar. Emitir qualquer um dos
/// dois daria carta que conta como jogável e joga errado.
pub(super) fn enters_tapped_unless_pay(lower: &str, original: &str) -> Option<Ability> {
    let rest = lower
        .strip_prefix("as ~ enters, you may pay ")
        .or_else(|| lower.strip_prefix("as ~ enters the battlefield, you may pay "))?;
    let (amount, tail) = rest.split_once(" life. if you don't, ")?;
    if !matches!(
        tail,
        "it enters tapped" | "~ enters tapped" | "it enters the battlefield tapped"
    ) {
        return None;
    }
    // Zero e negativo saem fora: "pague 0 de vida" é custo que todo mundo paga
    // sempre, e o terreno nunca entraria virado — o contrário do que a carta faz.
    let n = parse_word_number(amount).filter(|n| *n > 0)?;
    Some(Ability::Replacement(ReplacementAbility {
        event: ReplacementEvent::EntersTappedUnlessPay(Cost::PayLife(Value::Const(n))),
        replacement: Effect::Nothing,
        text: original.to_string(),
    }))
}

pub(super) fn enters_with_counters(lower: &str, original: &str) -> Option<Ability> {
    let with_counters = lower
        .strip_prefix("~ enters with ")
        .or_else(|| lower.strip_prefix("~ enters the battlefield with "))?;
    // A frase tem de terminar no pronome. "...para cada criatura no seu
    // cemitério" e "...se você a lançou da sua mão" são valor dinâmico e
    // condição que este trecho não lê, e aceitá-los daria outra carta.
    let (count_part, tail) = counters::split_counter_phrase(with_counters, " on ")?;
    if !matches!(tail, "it" | "him" | "her") {
        return None;
    }
    let (count_word, kind_word) = count_part.rsplit_once(' ')?;
    let kind = counters::counter_kind(kind_word)?;
    // `X` sai fora: quem aplica esta substituição avalia o valor com um
    // contexto sem X, então "entra com X marcadores" entraria com zero.
    let n = parse_word_number(count_word)?;
    Some(Ability::Replacement(ReplacementAbility {
        event: ReplacementEvent::EntersWithCounters(kind, Value::Const(n)),
        replacement: Effect::Nothing,
        text: original.to_string(),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// O parágrafo chega como `text::paragraphs` o entrega: minúsculo, sem
    /// texto-lembrete, com o nome próprio já trocado por `~` e **sem o ponto
    /// final**. Reproduzir isso aqui é o que impede um teste verde sobre uma
    /// frase que o compilador nunca vê.
    fn compila(par: &str) -> Option<Ability> {
        enters_tapped_unless_pay(&par.to_lowercase(), par)
    }

    fn custo(par: &str) -> Cost {
        match compila(par) {
            Some(Ability::Replacement(r)) => match r.event {
                ReplacementEvent::EntersTappedUnlessPay(cost) => cost,
                other => panic!("evento errado: {other:?}"),
            },
            other => panic!("não compilou como substituição: {other:?}"),
        }
    }

    #[test]
    fn shockland_vira_custo_de_vida() {
        assert_eq!(
            custo("As ~ enters, you may pay 2 life. If you don't, it enters tapped"),
            Cost::PayLife(Value::Const(2))
        );
        assert_eq!(
            custo("As ~ enters, you may pay 3 life. If you don't, it enters tapped"),
            Cost::PayLife(Value::Const(3))
        );
    }

    #[test]
    fn outra_consequencia_nao_e_shockland() {
        // A cauda é o que diz o que acontece quando não se paga. Aceitar
        // qualquer uma imprimiria uma carta diferente da que está no papel.
        assert!(compila("As ~ enters, you may pay 2 life. If you don't, sacrifice it").is_none());
        assert!(compila("As ~ enters, you may pay 2 life. If you don't, draw a card").is_none());
    }

    #[test]
    fn escolha_a_mais_antes_do_pagamento_nao_passa() {
        // Multiversal Passage. A escolha do tipo básico não tem onde ser
        // guardada hoje; compilar só a metade do pagamento daria um terreno que
        // não produz o mana que a carta promete.
        assert!(compila(
            "As ~ enters, choose a basic land type. Then you may pay 2 life. \
             If you don't, it enters tapped"
        )
        .is_none());
    }

    #[test]
    fn a_familia_condicional_continua_sendo_da_outra_regra() {
        // As duas frases começam parecidas e são eventos diferentes; se esta
        // regra roubasse a *check land*, a condição viraria custo.
        assert!(compila("~ enters tapped unless you control two or more basic lands").is_none());
    }
}
