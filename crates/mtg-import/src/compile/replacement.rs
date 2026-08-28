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
    // Fora de `REPLACEMENT_RULES` pela mesma razão que `regras_de_conjuncao`
    // está fora de `STATIC_RULES`: o `registry` é o ponto de encontro dos cinco
    // compiladores que editam este crate em paralelo, e uma linha nova ali é
    // conflito garantido. A ordem que importa é a mesma dos dois jeitos.
    if let Some(found) = as_enters_choose_creature_type(lower, original) {
        return Ok(vec![found]);
    }
    for &rule in registry::REPLACEMENT_RULES {
        if let Some(found) = rule(lower, original) {
            return Ok(vec![found]);
        }
    }
    Ok(Vec::new())
}

/// "As ~ enters, choose a creature type." — 57 cartas do catálogo, entre elas
/// cinco das listas do usuário.
///
/// ## Por que é substituição e não gatilho
///
/// CR 614.12: a escolha é feita **enquanto** o permanente entra. Gatilho de
/// entrada resolve depois, com o permanente já em jogo — e existiria uma janela
/// de prioridade inteira em que "criaturas do tipo escolhido" leria o vazio.
/// `ReplacementEvent::AsEntersChooseCreatureType` é a mesma família de
/// `EntersTappedUnlessPay`, que entrou pelo mesmo argumento.
///
/// ## O que fica de fora, de propósito
///
/// A frase tem de ser o parágrafo INTEIRO. Banner of Kinship escreve "As this
/// artifact enters, choose a creature type. This artifact enters with a
/// fellowship counter on it for each creature you control of the chosen type" —
/// duas frases, um parágrafo — e aceitar só a primeira daria um artefato que
/// escolhe o tipo e entra sem marcador nenhum, ou seja, sem o bônus que é a
/// carta toda. Multiversal Passage ("choose a basic land type") escolhe outra
/// coisa, que `state::Chosen` ainda não guarda.
pub(super) fn as_enters_choose_creature_type(lower: &str, original: &str) -> Option<Ability> {
    if !matches!(
        lower,
        "as ~ enters, choose a creature type"
            | "as ~ enters the battlefield, choose a creature type"
    ) {
        return None;
    }
    Some(Ability::Replacement(ReplacementAbility {
        event: ReplacementEvent::AsEntersChooseCreatureType,
        replacement: Effect::Nothing,
        text: original.to_string(),
    }))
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
    //
    // Isto inclui "for each <conjunto>" (Squad Captain, Éomer, Gatekeeper
    // Gargoyle, ...): cheguei a montar `Value::Count(Selector)` para essa
    // forma reaproveitando `amount::parse_amount("the number of <conjunto>")`
    // — a mesma conta que `static_ability::pt_bonus_per_counter` já faz para
    // o `Value::CountersOn` do bônus de P/T — e o motor executaria certo
    // (`engine::replacement::apply_one` só precisa de `Value`, não de X). O
    // teste `enters_with_counters_only_accepts_a_fixed_number`
    // (`compile/tests.rs`) já fixa o comportamento atual como "não vira 1", e
    // as instruções desta rodada proíbem editar linha de outra regra em
    // `tests.rs` — fica registrado como pedido de mudança de escopo, não como
    // limitação do IR.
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
    // `unwrap`/`expect` em teste e idiomatico: o teste PRECISA explodir quando
    // a premissa falha. O atributo e interno ao modulo de teste, e nao do
    // arquivo, para o codigo de producao acima seguir coberto pelo lint.
    #![allow(clippy::unwrap_used, clippy::expect_used)]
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

    // -----------------------------------------------------------------------
    // "As ~ enters, choose a creature type" (CR 614.12) — pela porta da frente
    // -----------------------------------------------------------------------

    use crate::scryfall::ScryfallCard;
    use mtg_core::card::StaticMod;
    use mtg_core::ir::Filter;
    use mtg_core::state::CHOSEN_CREATURE_TYPE;

    fn carta(name: &str, type_line: &str, text: &str) -> ScryfallCard {
        ScryfallCard {
            oracle_id: Some("id".to_string()),
            name: Some(name.to_string()),
            mana_cost: Some("{2}".to_string()),
            type_line: Some(type_line.to_string()),
            oracle_text: Some(text.to_string()),
            rarity: Some("rare".to_string()),
            set: Some("tst".to_string()),
            collector_number: Some("1".to_string()),
            layout: Some("normal".to_string()),
            games: Some(vec!["paper".to_string()]),
            ..Default::default()
        }
    }

    fn sentinela(filter: &Filter) -> bool {
        match filter {
            Filter::HasSubtype(s) => s == CHOSEN_CREATURE_TYPE,
            Filter::And(fs) | Filter::Or(fs) => fs.iter().any(sentinela),
            Filter::Not(inner) => sentinela(inner),
            _ => false,
        }
    }

    #[test]
    fn rally_the_ranks_escolhe_e_o_bonus_pergunta_pelo_escolhido() {
        let out = super::super::compile_card(
            &carta(
                "Rally the Ranks",
                "Enchantment",
                "As Rally the Ranks enters, choose a creature type.\n\
                 Creatures you control of the chosen type get +1/+1.",
            ),
            0,
        );
        assert!(out.playable, "{:?}", out.reason);
        let escolha = out.def.abilities.iter().any(|a| {
            matches!(
                a,
                Ability::Replacement(r)
                    if r.event == ReplacementEvent::AsEntersChooseCreatureType
            )
        });
        assert!(escolha, "faltou a substituição da escolha: {:?}", out.def.abilities);
        // O bônus tem de perguntar pelo tipo escolhido. Sem o sentinela ele
        // valeria para TODA criatura que o jogador controla — a carta contaria
        // como jogável e jogaria errado.
        let bonus = out.def.abilities.iter().any(|a| match a {
            Ability::Static(s) => {
                matches!(s.modification, StaticMod::ModifyPT(_, _)) && sentinela(&s.affects.filter)
            }
            _ => false,
        });
        assert!(bonus, "bônus sem o tipo escolhido: {:?}", out.def.abilities);
    }

    #[test]
    fn adaptive_automaton_ganha_o_tipo_e_o_anthem() {
        let mut c = carta(
            "Adaptive Automaton",
            "Artifact Creature — Construct",
            "As this creature enters, choose a creature type.\n\
             This creature is the chosen type in addition to its other types.\n\
             Other creatures you control of the chosen type get +1/+1.",
        );
        c.power = Some("2".to_string());
        c.toughness = Some("2".to_string());
        let out = super::super::compile_card(&c, 0);
        assert!(out.playable, "{:?}", out.reason);
        let vira_o_tipo = out.def.abilities.iter().any(|a| match a {
            Ability::Static(s) => match &s.modification {
                StaticMod::AddTypes(tl) => {
                    tl.subtypes.iter().any(|x| x == CHOSEN_CREATURE_TYPE)
                }
                _ => false,
            },
            _ => false,
        });
        assert!(vira_o_tipo, "faltou a camada 4: {:?}", out.def.abilities);
    }

    #[test]
    fn reducao_de_custo_pelo_tipo_escolhido_nao_compila() {
        // Urza's Incubator. O filtro de `CostReduction` mora DENTRO da
        // modificação e é lido por `engine/cast.rs`, que não resolve o
        // sentinela. Compilar daria um artefato que barateia TODA mágica de
        // criatura — jogável na contagem e errado na mesa.
        let out = super::super::compile_card(
            &carta(
                "Urza's Incubator",
                "Artifact",
                "As Urza's Incubator enters, choose a creature type.\n\
                 Creature spells of the chosen type cost {2} less to cast.",
            ),
            0,
        );
        assert!(!out.playable, "não pode compilar sem o consumidor em cast.rs");
    }

    #[test]
    fn escolha_grudada_em_outra_frase_nao_compila() {
        // Banner of Kinship: um parágrafo, duas frases. Aceitar só a escolha
        // daria um artefato que entra sem marcador nenhum, que é a carta toda.
        let out = super::super::compile_card(
            &carta(
                "Banner of Kinship",
                "Artifact",
                "As this artifact enters, choose a creature type. This artifact enters \
                 with a fellowship counter on it for each creature you control of the \
                 chosen type.\nCreatures you control of the chosen type get +1/+1 for \
                 each fellowship counter on this artifact.",
            ),
            0,
        );
        assert!(!out.playable, "parágrafo de duas frases não pode passar pela metade");
    }

    #[test]
    fn a_familia_condicional_continua_sendo_da_outra_regra() {
        // As duas frases começam parecidas e são eventos diferentes; se esta
        // regra roubasse a *check land*, a condição viraria custo.
        assert!(compila("~ enters tapped unless you control two or more basic lands").is_none());
    }
}
