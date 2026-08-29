//! Família **efeito de substituição**.
//!
//! É a última tentativa do parágrafo de permanente, e a mais restrita: só o que
//! troca o modo como a carta ENTRA em jogo. Nunca devolve erro — parágrafo que
//! não seja substituição simplesmente não é dela, e o despachante de
//! [`super::ability`] é quem dá o motivo final.
//!
//! Substituição nova = uma função aqui + uma linha em `REPLACEMENT_RULES`.

use mtg_core::card::{Ability, ReplacementAbility, ReplacementEvent};
use mtg_core::ir::{Cmp, Condition, Cost, Effect, ObjRef, PlayerRef, Selector, Value};

use crate::parse::{parse_word_number, Parsed};

use super::amount;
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
    // "~ enters tapped and with three charge counters on it" (Sphere of the
    // Suns, Noble's Purse): DUAS substituições impressas no mesmo parágrafo.
    // Também fora de `REPLACEMENT_RULES` porque a tabela só tem espaço para uma
    // habilidade por regra (`ReplacementRule` devolve `Option<Ability>`) — ver
    // `enters_tapped_and_with_counters` para o porquê de aplicar as duas ser
    // seguro.
    if let Some(found) = enters_tapped_and_with_counters(lower, original) {
        return Ok(found);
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

    // "a +1/+1 counter on it for each other creature you control" (Squad
    // Captain, Éomer, Gatekeeper Gargoyle, Golgari Grave-Troll, ...): a
    // quantidade é `Value::Count(Selector)`, contada no instante em que o
    // permanente entra — ver `enters_with_dynamic_counters` para o motivo de
    // funcionar sem X e sem condição. Cortado ANTES do resto porque "for each"
    // sempre marca esta forma, e o pronome final ("... on it") só aparece na
    // metade fixa da frase, nunca depois de um conjunto.
    if let Some((head, set_phrase)) = with_counters.split_once(" for each ") {
        return enters_with_dynamic_counters(head, set_phrase, original);
    }

    let (count_part, tail) = counters::split_counter_phrase(with_counters, " on ")?;
    // "a +1/+1 counter on it IF you control a creature with power 4 or
    // greater" (Frontier Mastodon, Ascendant Packleader, 28/08/2026): o
    // pronome ainda fecha a metade fixa da frase, mas depois dele vem uma
    // condição, não o fim do parágrafo — ver `enters_with_counters_if` para o
    // porquê de só a forma "você controla algo" ser traduzível.
    if let Some((pronoun, condition)) = tail.split_once(" if ") {
        if !matches!(pronoun, "it" | "him" | "her") {
            return None;
        }
        return enters_with_counters_if(count_part, condition, original);
    }
    if !matches!(tail, "it" | "him" | "her") {
        return None;
    }
    let (count_word, kind_word) = count_part.rsplit_once(' ')?;
    let kind = counters::counter_kind(kind_word)?;
    // CR 107.3b — "X" agora é aceito: `engine/replacement.rs::apply_one` lê o
    // valor com que a mágica foi lançada por `Game::pending_enter_x`, escrito
    // por `stack::resolve_spell` só até a substituição de entrada consumi-lo.
    // Até 28/08/2026 esta função recusava a carta inteira aqui — devolver
    // `Value::Const` para um texto com "X" teria avaliado com X sempre 0, em
    // silêncio, porque o motor não carregava o valor até aquele ponto; a
    // recusa era a degradação segura enquanto essa metade não existia.
    // Continua sendo `Value::Const(0)` para quem entra sem ter sido lançado
    // — reanimado, copiado, criado por efeito — porque `EvalCtx::default()`
    // já zera `x` e nenhuma linha aqui precisa reescrever essa regra.
    let amount = if count_word.eq_ignore_ascii_case("x") {
        Value::X
    } else {
        Value::Const(parse_word_number(count_word)?)
    };
    Some(Ability::Replacement(ReplacementAbility {
        event: ReplacementEvent::EntersWithCounters(kind, amount),
        replacement: Effect::Nothing,
        text: original.to_string(),
    }))
}

/// "a +1/+1 counter on it for each other creature you control" — a metade
/// dinâmica de [`enters_with_counters`], separada dela pela mesma razão que
/// `removed_count` separa o "all" do número fixo em `counters.rs`: a
/// quantidade não é um número na carta, é `Value::Count(Selector)`, resolvido
/// de novo a cada partida (`engine/replacement.rs::apply_one` já chama
/// `query::eval_value` sobre o `Value` do evento, então nenhuma linha do motor
/// precisa mudar). CR 614.12 manda contar o campo no instante em que ELE
/// PRÓPRIO já está na lista da zona — é por isso que "for each OTHER creature"
/// (`Filter::IsOther`) é o que impede o permanente de se contar duas vezes.
///
/// `head` é a metade fixa ("a +1/+1 counter on it"); `set_phrase` é o que vem
/// depois de "for each" ("other creature you control"). Reaproveita
/// `amount::parse_amount` com o prefixo "the number of " — o MESMO caminho que
/// já resolve "the number of creature cards in your graveyard" para uma
/// habilidade comum — em vez de montar o `Selector` à mão aqui: duas
/// construções para o mesmo conjunto ficariam livres para divergir, e é esse
/// reaproveitamento que dá de graça o sufixo de zona ("... in your graveyard")
/// que um `Selector::battlefield` sozinho não cobriria.
///
/// Só o multiplicador "a"/"an"/"one" (1 por item) ou um número fixo por item
/// ("two +1/+1 counters ... for each ...", Hamlet Vanguard) são aceitos — "x"
/// continua de fora pelo mesmo motivo do ramo fixo acima.
///
/// Sentença com DOIS "for each" na mesma frase (Ulasht, "for each ... red ...
/// and a +1/+1 counter on it for each ... green ...") cai aqui com o segundo
/// "for each" ainda dentro de `set_phrase`: `parse_amount` não reconhece esse
/// texto como um conjunto e devolve `Err`, então a carta reprova em vez de
/// contar metade da soma.
fn enters_with_dynamic_counters(head: &str, set_phrase: &str, original: &str) -> Option<Ability> {
    let (count_part, tail) = counters::split_counter_phrase(head, " on ")?;
    if !matches!(tail, "it" | "him" | "her") {
        return None;
    }
    let (count_word, kind_word) = count_part.rsplit_once(' ')?;
    let kind = counters::counter_kind(kind_word)?;
    let per_item = parse_word_number(count_word)?;
    // "for each loyalty counter on planeswalkers you control" (Bioessence
    // Hydra) não é "for each OBJETO" — é "for each MARCADOR somado sobre um
    // conjunto", e `counters_on_set` cobre exatamente essa forma antes de
    // cair no caminho comum de `amount::parse_amount`.
    let count = counters_on_set(set_phrase)
        .or_else(|| amount::parse_amount(&format!("the number of {set_phrase}")).ok())?;
    let amount = if per_item == 1 {
        count
    } else {
        Value::Mul(Box::new(Value::Const(per_item)), Box::new(count))
    };
    Some(Ability::Replacement(ReplacementAbility {
        event: ReplacementEvent::EntersWithCounters(kind, amount),
        replacement: Effect::Nothing,
        text: original.to_string(),
    }))
}

/// "loyalty counter on planeswalkers you control" — a metade "marcador somado
/// sobre um CONJUNTO" de [`enters_with_dynamic_counters`].
///
/// `amount::counters_on` (`compile/amount.rs`) já lê "charge counter on ~"/"on
/// it", mas só resolve pronome (`~`, anáfora) do outro lado de "on" — nunca um
/// sintagma de conjunto por extenso ("planeswalkers you control"), e
/// `amount.rs` não é arquivo desta sessão (ver `ficou_de_fora` do relatório).
/// Esta função lê o MESMO par marcador/alvo pela porta que já existe neste
/// arquivo para "you control X" ([`parse_filter_phrase`], a mesma que
/// [`control_condition`] usa), e aponta para o MESMO `Value::CountersOn` que a
/// camada 7c já sabe somar sobre um conjunto inteiro — `engine/query.rs::sum_over`
/// resolve `ObjRef::All` com `select` e soma o marcador por objeto, a leitura
/// que já vale para `SelfObject`/`Target` de um objeto só; nenhuma linha do
/// motor precisa aprender nada novo.
fn counters_on_set(phrase: &str) -> Option<Value> {
    let (kind_word, target_phrase) =
        phrase.split_once(" counters on ").or_else(|| phrase.split_once(" counter on "))?;
    let kind = counters::counter_kind(kind_word)?;
    let parsed = parse_filter_phrase(target_phrase).ok()?;
    let mut selector = Selector::battlefield(parsed.filter);
    selector.owner_scope = parsed.owner;
    Some(Value::CountersOn(ObjRef::All(selector), kind))
}

/// "~ enters with a +1/+1 counter on it if you control a creature with power
/// 4 or greater" (Frontier Mastodon, Ascendant Packleader) — o marcador entra
/// só quando uma pergunta ao campo de batalha dá positivo no instante da
/// entrada (CR 614.12), a mesma família de [`enters_tapped_unless`] — só que
/// aqui a substituição muda a QUANTIDADE de marcador, não se o permanente vira.
///
/// Sem vocabulário novo: "1 marcador se a condição vale, 0 se não vale" é
/// exatamente `Value::Min(Const(N), Count(seletor))` quando a condição é "você
/// controla PELO MENOS UM X" — `Min` satura em N assim que há um ou mais
/// objetos que casam (nunca ultrapassa N, mesmo com dez cópias do filtro no
/// campo) e cai para 0 quando não há nenhum. `control_condition` é reaproveitado
/// por inteiro — o MESMO parser de "you control "/"your opponents control "
/// que já resolve a *check land* — para não duplicar léxico, e por isso só a
/// forma que ele devolve como `Cmp::Ge` contra `1` entra aqui: é a única em
/// que "existe um" e "não existe nenhum" mapeiam para exatamente N ou 0.
///
/// O que fica de fora, de propósito — e é a maioria esmagadora das cartas reais
/// desta forma: Raid ("se você atacou neste turno"), Revolt ("se um permanente
/// saiu do campo sob seu controle neste turno"), Morbid ("se uma criatura
/// morreu neste turno") perguntam sobre HISTÓRICO DE TURNO, que nenhum
/// `Value`/`Selector`/`Condition` de hoje lê — o motor não guarda "atacou este
/// turno" em lugar nenhum fora do combate em andamento (`CombatState` some
/// quando a fase de combate termina). `control_condition` já devolve `None`
/// para essas frases, porque não começam com um dos três prefixos de controle
/// — a recusa é automática, não uma checagem extra aqui.
fn enters_with_counters_if(count_part: &str, condition: &str, original: &str) -> Option<Ability> {
    let (count_word, kind_word) = count_part.rsplit_once(' ')?;
    let kind = counters::counter_kind(kind_word)?;
    let n = parse_word_number(count_word)?;
    let Condition::Compare(Value::Count(selector), Cmp::Ge, Value::Const(1)) =
        control_condition(condition)?
    else {
        return None;
    };
    Some(Ability::Replacement(ReplacementAbility {
        event: ReplacementEvent::EntersWithCounters(
            kind,
            Value::Min(Box::new(Value::Const(n)), Box::new(Value::Count(selector))),
        ),
        replacement: Effect::Nothing,
        text: original.to_string(),
    }))
}

/// "~ enters with a number of <marcador> counters on it equal to <quantidade>"
/// (Undergrowth Scavenger, Boss's Chauffeur, Personal Decoy, Rhizome Lurcher,
/// Centaur Vinecrasher, ...) — a mesma substituição de [`enters_with_counters`],
/// só que o número não está escrito na carta: é uma expressão de quantidade
/// (CR 107.3) resolvida no instante em que o permanente entra.
///
/// Reaproveita `amount::parse_amount` — o MESMO caminho que
/// [`enters_with_dynamic_counters`] já usa para o "for each" — em vez de
/// duplicar léxico de quantidade aqui: qualquer forma que ele já resolve ("1
/// plus the number of ...", "the number of ... in all graveyards", "your life
/// total") chega de graça, e as duas famílias nunca podem divergir sobre o
/// que "a quantidade de X" significa.
///
/// O que fica de fora, de propósito: a maioria das cartas reais desta forma
/// pede uma contagem que NENHUM `Value` de hoje representa — "the greatest
/// number of creatures a player controls" (máximo por jogador, Investigator's
/// Journal), "the amount of mana spent to cast it" (cor de mana gasta, Gyrus,
/// Marath), "the total of those [dice] results" (rolagem de dado, Hydradoodle,
/// Neverwinter Hydra). `amount::parse_amount` já reprova essas sozinho — esta
/// função só embrulha o resultado dele, nunca aproxima uma contagem que ele
/// recusou.
pub(super) fn enters_with_amount_counters(lower: &str, original: &str) -> Option<Ability> {
    let rest = lower
        .strip_prefix("~ enters with a number of ")
        .or_else(|| lower.strip_prefix("~ enters the battlefield with a number of "))?;
    // "a number of ADDITIONAL +1/+1 counters" (Opal Palace): "additional" não
    // muda a contagem, só diz que ela soma a marcadores que já viriam de outro
    // lugar — o mesmo advérbio que `amount::parse_amount` já descarta do lado
    // de "draw an additional card".
    let rest = rest.strip_prefix("additional ").unwrap_or(rest);
    let (head, amount_phrase) = rest.split_once(" equal to ")?;
    let (kind_word, tail) = counters::split_counter_phrase(head, " on ")?;
    if !matches!(tail, "it" | "him" | "her") {
        return None;
    }
    let kind = counters::counter_kind(kind_word)?;
    let amount = amount::parse_amount(amount_phrase).ok()?;
    Some(Ability::Replacement(ReplacementAbility {
        event: ReplacementEvent::EntersWithCounters(kind, amount),
        replacement: Effect::Nothing,
        text: original.to_string(),
    }))
}

/// "~ enters tapped and with three charge counters on it" (Sphere of the
/// Suns, Noble's Purse) — duas substituições de entrada impressas no mesmo
/// parágrafo, e a mesma carta física.
///
/// Sozinha, `enters_tapped` reprovaria por causa do "and with ..." que sobra
/// depois de "tapped", e `enters_with_counters` reprovaria por causa do
/// "tapped and " que sobra antes de "with" — cada reconhecedor só lê metade da
/// frase que a outra metade completa. Separar aqui e devolver as DUAS
/// habilidades é seguro porque `engine/replacement.rs::candidates` já varre
/// TODAS as `Ability::Replacement` do objeto que entra e aplica cada uma pelo
/// seu próprio índice (CR 614.5 — nunca duas vezes a mesma); a nota de módulo
/// ali mesmo documenta que "tapped" e "counters" mexem em campos disjuntos do
/// evento, então a ordem entre as duas nunca muda o resultado.
fn enters_tapped_and_with_counters(lower: &str, original: &str) -> Option<Vec<Ability>> {
    let rest = lower
        .strip_prefix("~ enters tapped and with ")
        .or_else(|| lower.strip_prefix("~ enters the battlefield tapped and with "))?;
    let (count_part, tail) = counters::split_counter_phrase(rest, " on ")?;
    if !matches!(tail, "it" | "him" | "her") {
        return None;
    }
    let (count_word, kind_word) = count_part.rsplit_once(' ')?;
    let kind = counters::counter_kind(kind_word)?;
    let n = parse_word_number(count_word)?;
    Some(vec![
        Ability::Replacement(ReplacementAbility {
            event: ReplacementEvent::EntersTapped,
            replacement: Effect::Nothing,
            text: original.to_string(),
        }),
        Ability::Replacement(ReplacementAbility {
            event: ReplacementEvent::EntersWithCounters(kind, Value::Const(n)),
            replacement: Effect::Nothing,
            text: original.to_string(),
        }),
    ])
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

    // -----------------------------------------------------------------------
    // "~ enters with a +1/+1 counter on it for each <conjunto>" — quantidade
    // dinâmica (28/08/2026)
    // -----------------------------------------------------------------------

    use mtg_core::ir::ZoneScope;
    use mtg_core::types::{CardType, CounterKind};

    fn evento_dinamico(par: &str) -> ReplacementEvent {
        match enters_with_counters(&par.to_lowercase(), par) {
            Some(Ability::Replacement(r)) => r.event,
            other => panic!("não compilou como substituição: {other:?}"),
        }
    }

    // -----------------------------------------------------------------------
    // "~ enters with X counters on it" — a forma FIXA aceita X (29/08/2026)
    // -----------------------------------------------------------------------

    /// Benevolent Hydra / Apocalypse Hydra. Até 28/08/2026 esta função
    /// recusava a carta inteira aqui — ver o comentário em
    /// `enters_with_counters` sobre por que a recusa era a degradação segura
    /// enquanto `engine/replacement.rs::apply_one` não carregava X até a
    /// substituição de entrada (`Game::pending_enter_x`). Ligado o motor, o
    /// IR passa a carregar `Value::X` em vez de recusar.
    #[test]
    fn x_na_forma_fixa_vira_value_x() {
        assert_eq!(
            evento_dinamico("~ enters the battlefield with x +1/+1 counters on it"),
            ReplacementEvent::EntersWithCounters(CounterKind::PlusOnePlusOne, Value::X)
        );
    }

    /// Número por extenso continua `Const` — X não muda o caminho de quem não
    /// usa X, e as duas formas continuam produzindo `Value` diferentes.
    #[test]
    fn numero_por_extenso_continua_const() {
        assert_eq!(
            evento_dinamico("~ enters with three +1/+1 counters on it"),
            ReplacementEvent::EntersWithCounters(CounterKind::PlusOnePlusOne, Value::Const(3))
        );
    }

    /// Squad Captain: a forma mais simples do padrão — um marcador por
    /// criatura do conjunto, recontado a cada partida.
    #[test]
    fn um_marcador_por_item_do_conjunto() {
        assert_eq!(
            evento_dinamico("~ enters with a +1/+1 counter on it for each other creature you control"),
            ReplacementEvent::EntersWithCounters(
                CounterKind::PlusOnePlusOne,
                Value::Count(Selector {
                    zone: ZoneScope::Battlefield,
                    filter: Filter::And(vec![Filter::IsOther, Filter::HasType(CardType::Creature)]),
                    owner_scope: Some(PlayerRef::You),
                    max: None,
                })
            )
        );
    }

    /// Golgari Grave-Troll: o conjunto está no cemitério, não no campo — o
    /// sufixo de zona tem de sobreviver ao reaproveitamento de
    /// `amount::parse_amount`.
    #[test]
    fn conjunto_em_outra_zona() {
        assert_eq!(
            evento_dinamico(
                "~ enters with a +1/+1 counter on it for each creature card in your graveyard"
            ),
            ReplacementEvent::EntersWithCounters(
                CounterKind::PlusOnePlusOne,
                Value::Count(Selector {
                    zone: ZoneScope::Graveyard,
                    filter: Filter::HasType(CardType::Creature),
                    owner_scope: Some(PlayerRef::You),
                    max: None,
                })
            )
        );
    }

    /// Hamlet Vanguard: "two counters ... for each" multiplica a contagem —
    /// não é um marcador por item, são dois.
    #[test]
    fn multiplicador_por_item_do_conjunto() {
        assert_eq!(
            evento_dinamico(
                "~ enters with two +1/+1 counters on it for each other nontoken human you control"
            ),
            ReplacementEvent::EntersWithCounters(
                CounterKind::PlusOnePlusOne,
                Value::Mul(
                    Box::new(Value::Const(2)),
                    Box::new(Value::Count(Selector {
                        zone: ZoneScope::Battlefield,
                        filter: Filter::And(vec![
                            Filter::IsOther,
                            Filter::NonToken,
                            Filter::HasSubtype("Human".to_string()),
                        ]),
                        owner_scope: Some(PlayerRef::You),
                        max: None,
                    }))
                )
            )
        );
    }

    /// Avatar of the Resolute: o conjunto carrega um qualificador de
    /// marcador — prova que `enters_with_dynamic_counters` alcança o mesmo
    /// vocabulário de `QUALIFIER_RULES`, não uma cópia dele.
    #[test]
    fn conjunto_com_qualificador_de_marcador() {
        assert_eq!(
            evento_dinamico(
                "~ enters with a +1/+1 counter on it for each other creature you control with a \
                 +1/+1 counter on it"
            ),
            ReplacementEvent::EntersWithCounters(
                CounterKind::PlusOnePlusOne,
                // Aninhado porque o qualificador " with " (`selector::parse_filter_phrase`)
                // sempre envolve o sintagma de novo (`combine`) em vez de
                // achatar a lista — o mesmo `Filter::And` que qualquer outra
                // família que já usa " with " já produz.
                Value::Count(Selector {
                    zone: ZoneScope::Battlefield,
                    filter: Filter::And(vec![
                        Filter::And(vec![Filter::IsOther, Filter::HasType(CardType::Creature)]),
                        Filter::HasCounter(CounterKind::PlusOnePlusOne),
                    ]),
                    owner_scope: Some(PlayerRef::You),
                    max: None,
                })
            )
        );
    }

    /// "for each color of mana spent to cast it" (Chamber Sentry, Glinting
    /// Creeper, Arcbound Wanderer, o Sunburst por extenso): não é seletor de
    /// permanente nem de zona — é cor de mana gasta, que este arquivo não lê.
    /// Continua fora, e cai aqui como o motivo genérico do sintagma, não como
    /// uma contagem aproximada.
    #[test]
    fn conjunto_que_nao_e_selecionavel_continua_fora() {
        assert!(enters_with_counters(
            &"~ enters with a +1/+1 counter on it for each color of mana spent to cast it"
                .to_lowercase(),
            "~ enters with a +1/+1 counter on it for each color of mana spent to cast it"
        )
        .is_none());
    }

    /// Ulasht, the Hate Seed: dois "for each" na mesma frase somando dois
    /// conjuntos. `split_once` corta só no primeiro, e o segundo "for each"
    /// fica dentro do `set_phrase` do primeiro — que então não descreve
    /// conjunto nenhum. Reprovar aqui é reprovar por inteiro, nunca contar só
    /// metade da soma.
    #[test]
    fn dois_for_each_na_mesma_frase_nao_soma_pela_metade() {
        assert!(enters_with_counters(
            &"~ enters with a +1/+1 counter on it for each other red creature you control and a \
              +1/+1 counter on it for each other green creature you control"
                .to_lowercase(),
            "irrelevante",
        )
        .is_none());
    }

    /// "X +1/+1 counters ... for each time it was kicked" (Skitter of
    /// Lizards, Quag Vampires): o multiplicador "x" continua de fora pelo
    /// MESMO motivo do ramo fixo — o contexto que aplica esta substituição
    /// não carrega o X pago no lançamento (ver o comentário de
    /// `enters_with_counters`), e aqui a forma nem chega a "for each" com
    /// selecionável: "time it was kicked" também não é conjunto de objeto.
    #[test]
    fn x_continua_fora_mesmo_na_forma_dinamica() {
        assert!(enters_with_counters(
            &"~ enters with x +1/+1 counters on it for each time it was kicked".to_lowercase(),
            "irrelevante",
        )
        .is_none());
    }

    // -----------------------------------------------------------------------
    // "~ enters with a +1/+1 counter on it if <condição>" — quantidade
    // condicional por controle de campo, não "for each" (28/08/2026)
    // -----------------------------------------------------------------------

    /// Frontier Mastodon: "if you control a creature with power 4 or
    /// greater" é `Cmp::Ge` contra `1` — a mesma leitura de "pelo menos um"
    /// que `control_condition` já faz para a *check land* — e vira
    /// `Min(1, Count(seletor))`, que satura em 1 assim que existe uma
    /// criatura poderosa o bastante e cai para 0 sem ela.
    #[test]
    fn condicao_de_controle_vira_min_um_e_contagem() {
        let evento = evento_dinamico(
            "~ enters with a +1/+1 counter on it if you control a creature with power 4 or greater",
        );
        assert_eq!(
            evento,
            ReplacementEvent::EntersWithCounters(
                CounterKind::PlusOnePlusOne,
                Value::Min(
                    Box::new(Value::Const(1)),
                    Box::new(Value::Count(Selector {
                        zone: ZoneScope::Battlefield,
                        filter: Filter::And(vec![
                            Filter::HasType(CardType::Creature),
                            Filter::PowerAtLeast(4),
                        ]),
                        owner_scope: Some(PlayerRef::You),
                        max: None,
                    }))
                )
            )
        );
    }

    /// Ascendant Packleader: a mesma forma, com "permanent" e valor de mana em
    /// vez de poder — prova que a regra não presume criatura nem `power`.
    #[test]
    fn condicao_de_controle_com_outro_filtro() {
        let evento = evento_dinamico(
            "~ enters with a +1/+1 counter on it if you control a permanent with mana value 4 or greater",
        );
        assert_eq!(
            evento,
            ReplacementEvent::EntersWithCounters(
                CounterKind::PlusOnePlusOne,
                Value::Min(
                    Box::new(Value::Const(1)),
                    Box::new(Value::Count(Selector {
                        zone: ZoneScope::Battlefield,
                        // "permanent" sozinho não é tipo — `parse_noun_group`
                        // devolve `Filter::Any`, e `combine` sempre envolve o
                        // qualificador de novo em vez de achatar, mesmo com a
                        // base neutra.
                        filter: Filter::And(vec![Filter::Any, Filter::ManaValueAtLeast(4)]),
                        owner_scope: Some(PlayerRef::You),
                        max: None,
                    }))
                )
            )
        );
    }

    /// Raid: "if you attacked this turn" não é condição de controle — é
    /// histórico de turno, que nenhum `Value`/`Condition` de hoje lê.
    /// `control_condition` devolve `None` porque a frase não começa com
    /// nenhum dos três prefixos de controle, e a recusa se propaga sem
    /// aproximação nenhuma.
    #[test]
    fn condicao_de_historico_de_turno_continua_fora() {
        assert!(enters_with_counters(
            &"~ enters with a +1/+1 counter on it if you attacked this turn".to_lowercase(),
            "irrelevante",
        )
        .is_none());
    }

    /// Morbid: "if a creature died this turn" é outro histórico de turno, com
    /// sujeito diferente ("a creature", não "you") — confirma que a recusa não
    /// depende de quem é o sujeito, só de o predicado não ser controle.
    #[test]
    fn morbid_tambem_continua_fora() {
        assert!(enters_with_counters(
            &"~ enters with two +1/+1 counters on it if a creature died this turn".to_lowercase(),
            "irrelevante",
        )
        .is_none());
    }

    // -----------------------------------------------------------------------
    // "~ enters with a number of <marcador> counters on it equal to
    // <quantidade>" — quantidade por expressão, não "for each" (28/08/2026)
    // -----------------------------------------------------------------------

    fn evento_por_quantidade(par: &str) -> ReplacementEvent {
        match enters_with_amount_counters(&par.to_lowercase(), par) {
            Some(Ability::Replacement(r)) => r.event,
            other => panic!("não compilou como substituição: {other:?}"),
        }
    }

    /// Undergrowth Scavenger: a quantidade é uma contagem em OUTRA zona (todos
    /// os cemitérios), o mesmo sufixo de zona que `amount::parse_amount` já
    /// resolve para habilidade comum — prova que esta função não duplica
    /// léxico de quantidade, só embrulha o resultado dele.
    #[test]
    fn quantidade_por_contagem_em_zona() {
        assert_eq!(
            evento_por_quantidade(
                "~ enters with a number of +1/+1 counters on it equal to the number of \
                 creature cards in all graveyards"
            ),
            ReplacementEvent::EntersWithCounters(
                CounterKind::PlusOnePlusOne,
                Value::Count(Selector {
                    zone: ZoneScope::Graveyard,
                    filter: Filter::HasType(CardType::Creature),
                    owner_scope: None,
                    max: None,
                })
            )
        );
    }

    /// Boss's Chauffeur: "one plus a contagem" — soma de uma constante com um
    /// seletor, via `amount::parse_amount`'s "plus". Sem isto a carta perderia
    /// o "+1" e entraria com um marcador a menos do que a impressa.
    #[test]
    fn quantidade_por_soma_com_constante() {
        assert_eq!(
            evento_por_quantidade(
                "~ enters with a number of +1/+1 counters on it equal to one plus the \
                 number of other creatures you control"
            ),
            ReplacementEvent::EntersWithCounters(
                CounterKind::PlusOnePlusOne,
                Value::Add(
                    Box::new(Value::Const(1)),
                    Box::new(Value::Count(Selector {
                        zone: ZoneScope::Battlefield,
                        filter: Filter::And(vec![Filter::IsOther, Filter::HasType(CardType::Creature)]),
                        owner_scope: Some(PlayerRef::You),
                        max: None,
                    }))
                )
            )
        );
    }

    /// Personal Decoy: o marcador é de LEALDADE, não +1/+1, e a quantidade é
    /// `Value::LifeOf` — prova que a função não presume +1/+1 em lugar
    /// nenhum, nem trata vida como caso especial.
    #[test]
    fn quantidade_por_vida_e_marcador_de_lealdade() {
        assert_eq!(
            evento_por_quantidade(
                "~ enters with a number of loyalty counters on it equal to your life total"
            ),
            ReplacementEvent::EntersWithCounters(CounterKind::Loyalty, Value::LifeOf(PlayerRef::You))
        );
    }

    /// Investigator's Journal: "the GREATEST number of creatures a player
    /// controls" pede um máximo por jogador que nenhum `Value` de hoje
    /// representa. `amount::parse_amount` já reprova sozinho — confirma que
    /// esta função não aproxima a contagem, deixa a carta de fora.
    #[test]
    fn quantidade_sem_value_correspondente_continua_fora() {
        assert!(enters_with_amount_counters(
            &"~ enters with a number of suspect counters on it equal to the greatest \
              number of creatures a player controls"
                .to_lowercase(),
            "irrelevante",
        )
        .is_none());
    }

    /// Gyrus, Waker of Corpses: "the amount of mana spent to cast it" não é
    /// contagem de conjunto nenhuma — o motor não guarda cor de mana gasta em
    /// lugar que `Value` alcance. Continua fora pelo mesmo motivo de Sunburst.
    #[test]
    fn quantidade_de_mana_gasto_continua_fora() {
        assert!(enters_with_amount_counters(
            &"~ enters with a number of +1/+1 counters on it equal to the amount of \
              mana spent to cast it"
                .to_lowercase(),
            "irrelevante",
        )
        .is_none());
    }

    /// Marcador fora do léxico fechado (marcador de escudo, a mesma armadilha
    /// do topo de `counters.rs`): mesmo com uma quantidade que o `Value`
    /// alcançaria, a carta continua fora porque o motor nunca aplicou este
    /// marcador a nada.
    #[test]
    fn marcador_fora_do_lexico_continua_fora() {
        assert!(enters_with_amount_counters(
            &"~ enters with a number of shield counters on it equal to your life total"
                .to_lowercase(),
            "irrelevante",
        )
        .is_none());
    }

    // -----------------------------------------------------------------------
    // "~ enters tapped and with N <marcador> counter(s) on it" — duas
    // substituições, um parágrafo (28/08/2026)
    // -----------------------------------------------------------------------

    /// Sphere of the Suns, pela porta da frente (`compile_card`): confirma que
    /// o fio chega inteiro da tabela até o `CardDef`, com as DUAS habilidades —
    /// não só que a função crua reconhece a frase.
    #[test]
    fn sphere_of_the_suns_entra_virada_e_com_marcadores() {
        let out = super::super::compile_card(
            &carta(
                "Sphere of the Suns",
                "Artifact",
                "This artifact enters tapped and with three charge counters on it.\n\
                 {T}, Remove a charge counter from this artifact: Add one mana of any color.",
            ),
            0,
        );
        assert!(out.playable, "{:?}", out.reason);
        let vira = out
            .def
            .abilities
            .iter()
            .any(|a| matches!(a, Ability::Replacement(r) if r.event == ReplacementEvent::EntersTapped));
        assert!(vira, "faltou a substituição de virar: {:?}", out.def.abilities);
        let marca = out.def.abilities.iter().any(|a| {
            matches!(
                a,
                Ability::Replacement(r)
                    if r.event == ReplacementEvent::EntersWithCounters(CounterKind::Charge, Value::Const(3))
            )
        });
        assert!(marca, "faltou a substituição de marcadores: {:?}", out.def.abilities);
    }

    /// "tapped unless" continua sendo a OUTRA regra: começa parecido ("enters
    /// tapped"), mas "unless" não é "and with", e aceitar aqui trocaria uma
    /// condição por uma substituição incondicional de marcadores.
    #[test]
    fn tapped_unless_nao_e_tapped_and_with() {
        assert!(enters_tapped_and_with_counters(
            &"~ enters tapped unless you control a plains".to_lowercase(),
            "irrelevante",
        )
        .is_none());
    }

    // -----------------------------------------------------------------------
    // As duas cartas de "if <condição de controle>" pela porta da frente
    // (28/08/2026) — não só que a função crua reconhece a frase solta.
    // -----------------------------------------------------------------------

    /// Frontier Mastodon: o parágrafo inteiro da carta é só esta frase — sem
    /// `enters_with_counters_if`, ela reprovava sozinha, e reprovava a carta
    /// inteira com ela.
    #[test]
    fn frontier_mastodon_compila_pela_porta_da_frente() {
        let mut c = carta(
            "Frontier Mastodon",
            "Creature — Rhino",
            "Ferocious — This creature enters with a +1/+1 counter on it if you control a \
             creature with power 4 or greater.",
        );
        c.power = Some("3".to_string());
        c.toughness = Some("3".to_string());
        let out = super::super::compile_card(&c, 0);
        assert!(out.playable, "motivo: {:?}", out.reason);
        let entra = out.def.abilities.iter().any(|a| {
            matches!(
                a,
                Ability::Replacement(r)
                    if matches!(
                        &r.event,
                        ReplacementEvent::EntersWithCounters(CounterKind::PlusOnePlusOne, Value::Min(..))
                    )
            )
        });
        assert!(entra, "faltou a substituição condicional: {:?}", out.def.abilities);
    }

    /// Ascendant Packleader: DUAS habilidades no mesmo `CardDef` — a
    /// substituição condicional de entrada e um gatilho comum
    /// (`trigger::whenever_you_cast`, de outro arquivo desta sessão) — prova
    /// que a regra nova não atrapalha o resto do parágrafo seguinte.
    #[test]
    fn ascendant_packleader_compila_com_o_gatilho_junto() {
        let mut c = carta(
            "Ascendant Packleader",
            "Creature — Wolf",
            "This creature enters with a +1/+1 counter on it if you control a permanent with \
             mana value 4 or greater.\n\
             Whenever you cast a spell with mana value 4 or greater, put a +1/+1 counter on \
             this creature.",
        );
        c.power = Some("2".to_string());
        c.toughness = Some("2".to_string());
        let out = super::super::compile_card(&c, 0);
        assert!(out.playable, "motivo: {:?}", out.reason);
        let entra = out.def.abilities.iter().any(|a| {
            matches!(
                a,
                Ability::Replacement(r)
                    if matches!(
                        &r.event,
                        ReplacementEvent::EntersWithCounters(CounterKind::PlusOnePlusOne, Value::Min(..))
                    )
            )
        });
        assert!(entra, "faltou a substituição condicional: {:?}", out.def.abilities);
        let gatilho = out.def.abilities.iter().any(|a| matches!(a, Ability::Triggered(_)));
        assert!(gatilho, "faltou o gatilho de conjurar: {:?}", out.def.abilities);
    }
}
