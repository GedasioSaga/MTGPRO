//! Família **quantidade**: tudo que o texto diz em número.
//!
//! São funções puras de `&str` para número ou `Value`, sem tabela de
//! reconhecedores: a lista de formas é pequena e fechada. Capacidade nova aqui
//! é uma linha nova dentro da função certa — nunca uma cópia dela em outro
//! módulo, senão "two" passa a valer 2 num efeito e 1 em outro.

use mtg_core::card::{Ability, StaticAbility, StaticMod};
use mtg_core::ir::{Condition, Filter, ObjRef, PlayerRef, Selector, Value, ZoneScope};

use crate::parse::{parse_word_number, Parsed, Unsupported};

use super::selector::{
    parse_filter_phrase, parse_selector_phrase, resolve_trigger_anaphora, split_genitive,
};

/// "3" / "two" / "x" / "the number of creatures you control" na posição de
/// quantidade de um efeito.
pub(super) fn parse_amount(text: &str) -> Parsed<Value> {
    let t = text.trim();
    if t == "x" {
        return Ok(Value::X);
    }
    if let Some(n) = parse_word_number(t) {
        return Ok(Value::Const(n));
    }
    parse_dynamic_amount(t).ok_or_else(|| Unsupported::new(format!("quantidade '{t}'")))?
}

/// Quantidade que só se sabe na resolução. `None` quer dizer "não é desta
/// forma"; `Some(Err)` quer dizer "é uma contagem, mas de um conjunto que o
/// seletor não descreve" — e aí a carta reprova em vez de contar outra coisa.
fn parse_dynamic_amount(t: &str) -> Option<Parsed<Value>> {
    // "1 plus the number of lands you control" e "the number of Forests you
    // control plus the number of Treefolk you control": soma de duas parcelas
    // que já são quantidade cada uma. Vem antes de tudo porque "plus" separa a
    // frase inteira, e qualquer outro reconhecedor leria só a primeira metade.
    if let Some((head, tail)) = t.split_once(" plus ") {
        return Some(sum_of(head, tail));
    }
    if let Some(rest) = t.strip_prefix("twice ") {
        let inner = parse_amount(rest);
        return Some(inner.map(|v| Value::Mul(Box::new(Value::Const(2)), Box::new(v))));
    }
    if t == "your life total" {
        return Some(Ok(Value::LifeOf(PlayerRef::You)));
    }
    if let Some(found) = characteristic_of(t) {
        return Some(Ok(found));
    }
    // "equal to" é conectivo, não quantidade: quem escreve "damage equal to the
    // number of X" quer o mesmo valor de quem escreve "the number of X".
    let counted = t
        .strip_prefix("the number of ")
        .or_else(|| t.strip_prefix("equal to the number of "))?;
    Some(count_of(counted))
}

/// "its power", "that creature's toughness", "~'s mana value" — característica
/// de um objeto que a frase já citou (CR 107.3, o "X" de valor característico).
///
/// O motor já sabe ler as três: `query::eval_value` resolve `Value::PowerOf`,
/// `ToughnessOf` e `ManaValueOf` sobre qualquer `ObjRef`. O que faltava era o
/// vocabulário — e, principalmente, **de quem** a característica é: recalcular
/// não é opção, o `ObjRef` tem de apontar para o objeto certo.
///
/// Só duas fontes de antecedente são alcançáveis daqui: a própria fonte ("~'s
/// power") e o objeto do gatilho ("whenever another creature you control
/// enters, you gain life equal to its toughness"). O terceiro caso do oráculo —
/// o ALVO escolhido na frase anterior ("destroy target artifact. you gain life
/// equal to its mana value") — precisa da lista de alvos, que não chega a este
/// arquivo; ele continua reprovando, e o ponto de costura está no relatório.
/// (24/08/2026)
fn characteristic_of(t: &str) -> Option<Value> {
    let (head, role) = split_genitive(t)?;
    let build: fn(ObjRef) -> Value = match role {
        "power" => Value::PowerOf,
        "toughness" => Value::ToughnessOf,
        "mana value" => Value::ManaValueOf,
        _ => return None,
    };
    let obj = match head {
        "~" => ObjRef::SelfObject,
        other => resolve_trigger_anaphora(other)?,
    };
    Some(build(obj))
}

fn sum_of(head: &str, tail: &str) -> Parsed<Value> {
    let a = parse_amount(head)?;
    let b = parse_amount(tail)?;
    Ok(Value::Add(Box::new(a), Box::new(b)))
}

/// "cards in your hand", "creatures you control", "creature cards in your
/// graveyard", "creatures on the battlefield".
fn count_of(phrase: &str) -> Parsed<Value> {
    // Apóstrofo tipográfico do oráculo normalizado uma vez só: sem isto,
    // "in each opponent's graveyard" casaria em metade das coleções e falharia
    // na outra metade, pela grafia do apóstrofo e por mais nada.
    let normalized = phrase.replace('\u{2019}', "'");
    let phrase = normalized.as_str();
    // Zona escrita no fim do sintagma. Sem separá-la aqui, "graveyard" chegaria
    // ao analisador de substantivo e viraria filtro de subtipo — um conjunto
    // que nunca casa, e uma carta jogável que conta sempre zero.
    //
    // Antes de 24/08/2026 só o cemitério tinha entrada aqui, e mão e biblioteca
    // caíam no analisador de substantivo com o motivo absurdo `substantivo
    // 'in'`. O motor sempre soube contar nas três: `query::zones_in_scope`
    // resolve `ZoneScope::Hand` e `Library` do mesmo jeito que `Graveyard`, e
    // `owner_scope` em zona privada testa o DONO (CR 108.4).
    for (suffix, zone, owner) in ZONE_SUFFIXES {
        let Some(head) = phrase.strip_suffix(suffix) else { continue };
        let filter = parse_card_filter(head)?;
        // "the number of cards in your hand" tem valor próprio no IR e é o que
        // o motor já emitia; manter as duas formas produzindo IR diferente para
        // o MESMO conjunto seria abrir espaço para elas divergirem.
        if *zone == ZoneScope::Hand && filter == Filter::Any {
            if let Some(who) = owner {
                return Ok(Value::CardsInHandOf(who.clone()));
            }
        }
        return Ok(Value::Count(Selector {
            zone: *zone,
            filter,
            owner_scope: owner.clone(),
            max: None,
        }));
    }
    // "on the battlefield" é a zona padrão do seletor e não restringe dono:
    // dizê-lo ou calar equivale, e o sintagma que sobra é o mesmo.
    let phrase = phrase.strip_suffix(" on the battlefield").unwrap_or(phrase);
    parse_selector_phrase(phrase).map(Value::Count)
}

/// Sufixo de zona -> zona e dono. Ordem importa só entre sufixos em que um é
/// cauda do outro; fora disso a lista é um léxico e cresce por linha.
const ZONE_SUFFIXES: &[(&str, ZoneScope, Option<PlayerRef>)] = &[
    (" in your graveyard", ZoneScope::Graveyard, Some(PlayerRef::You)),
    (" in all graveyards", ZoneScope::Graveyard, None),
    (" in each graveyard", ZoneScope::Graveyard, None),
    (" in each player's graveyard", ZoneScope::Graveyard, None),
    (" in an opponent's graveyard", ZoneScope::Graveyard, Some(PlayerRef::Opponents)),
    (" in each opponent's graveyard", ZoneScope::Graveyard, Some(PlayerRef::Opponents)),
    (" in your opponents' graveyards", ZoneScope::Graveyard, Some(PlayerRef::Opponents)),
    (" in your hand", ZoneScope::Hand, Some(PlayerRef::You)),
    (" in all hands", ZoneScope::Hand, None),
    (" in each player's hand", ZoneScope::Hand, None),
    (" in your library", ZoneScope::Library, Some(PlayerRef::You)),
    (" in all libraries", ZoneScope::Library, None),
    (" in each player's library", ZoneScope::Library, None),
    (" in exile", ZoneScope::Exile, None),
];

/// "creature cards" -> criatura; "cards" -> qualquer.
///
/// O substantivo "card" não filtra nada sozinho e não é subtipo. Deixá-lo
/// chegar ao analisador de sintagma daria `HasSubtype("Card")`, filtro que
/// nunca casa — por isso ele é exigido e descartado aqui.
pub(super) fn parse_card_filter(phrase: &str) -> Parsed<Filter> {
    let p = phrase.trim();
    if matches!(p, "card" | "cards") {
        return Ok(Filter::Any);
    }
    let head = p
        .strip_suffix(" cards")
        .or_else(|| p.strip_suffix(" card"))
        .ok_or_else(|| Unsupported::new(format!("sintagma de carta '{p}'")))?;
    if let Ok(found) = parse_filter_phrase(head) {
        return Ok(found.filter);
    }
    // Sintagma só de adjetivo — "historic cards", "nonland cards". Tirado o
    // substantivo "card", o que sobra não descreve conjunto sozinho e
    // `parse_noun_group` reprova de propósito: é essa reprovação que faz
    // "attacking or blocking creature" repor o substantivo compartilhado. Aqui
    // o substantivo existe, foi só descartado acima, então repô-lo é o
    // conserto certo — e "card" é `Filter::Any`, então nada é acrescentado ao
    // conjunto. (24/08/2026)
    parse_filter_phrase(&format!("{head} card")).map(|f| f.filter)
}

/// "a card" / "two cards" / "x cards" / "a card for each creature you control"
pub(super) fn parse_card_count(text: &str) -> Parsed<Value> {
    let t = text.trim().trim_end_matches(" at random").trim();
    // "discard your hand" (CR 701.8) não diz número: a quantidade é o tamanho
    // da mão no momento da resolução, que é exatamente `CardsInHandOf`. Fixar
    // um número aqui descartaria cartas a menos — ou a mais — dependendo do
    // turno. (24/08/2026)
    if t == "your hand" {
        return Ok(Value::CardsInHandOf(PlayerRef::You));
    }
    // "for each" multiplica a compra pelo tamanho de um conjunto; com o número
    // da frente sendo 1, a compra É o tamanho do conjunto, que é a única forma
    // que o IR expressa sem multiplicação implícita.
    if let Some((head, set)) = t.split_once(" for each ") {
        if parse_card_count(head)? != Value::Const(1) {
            return Err(Unsupported::new(format!("quantidade '{t}'")));
        }
        return count_of(set);
    }
    if let Some((head, counted)) = t.split_once(" equal to ") {
        if !matches!(head, "cards" | "card") {
            return Err(Unsupported::new(format!("quantidade '{t}'")));
        }
        return parse_amount(counted);
    }
    let head = t.strip_suffix(" cards").or_else(|| t.strip_suffix(" card")).unwrap_or(t);
    parse_amount(head)
}

/// "two creatures" -> (2, "creatures"); "a creature" -> (1, "creature").
pub(super) fn split_count(phrase: &str) -> (u8, &str) {
    match phrase.split_once(' ') {
        Some((head, rest)) => match parse_word_number(head).and_then(|n| u8::try_from(n).ok()) {
            Some(n) => (n, rest),
            None => (1, phrase),
        },
        None => (1, phrase),
    }
}

/// "+1/+1 until end of turn" -> (1, 1); "-2/-0" -> (-2, 0).
fn parse_pt_bonus(text: &str) -> Option<(i32, i32)> {
    let token = text.split_whitespace().next()?;
    let (p, t) = token.split_once('/')?;
    Some((signed(p)?, signed(t)?))
}

/// Igual a `parse_pt_bonus`, mas exige que o bônus seja a frase inteira.
///
/// "Nonartifact creatures get +2/+2 **as long as they all share a color**" tem
/// uma condição que o parser não lê; aceitar o +2/+2 sozinho seria imprimir uma
/// carta mais forte que a de verdade.
pub(super) fn parse_whole_pt_bonus(text: &str) -> Option<(i32, i32)> {
    let t = text.trim();
    if t.split_whitespace().count() != 1 {
        return None;
    }
    parse_pt_bonus(t)
}

// ---------------------------------------------------------------------------
// P/T característico (CR 208.2) — a linha de `*`
// ---------------------------------------------------------------------------

/// Números de P/T impressos na carta. `None` no lado que a carta imprime como
/// `*`: ali não existe número até o texto dizer de onde ele vem.
#[derive(Clone, Copy, Default)]
pub(super) struct PrintedPt {
    power: Option<i32>,
    toughness: Option<i32>,
}

impl PrintedPt {
    pub(super) fn read(power: Option<&str>, toughness: Option<&str>) -> PrintedPt {
        PrintedPt { power: fixed_number(power), toughness: fixed_number(toughness) }
    }
}

fn fixed_number(text: Option<&str>) -> Option<i32> {
    text.and_then(|t| t.trim().parse::<i32>().ok())
}

/// `*`, `1+*`, `*+1` — poder ou resistência que a carta não imprime como
/// número. `*²`, `∞` e `?` ficam de fora: não são soma de dígitos, e nenhuma
/// habilidade característica do catálogo os define.
pub(super) fn is_variable_pt(text: &str) -> bool {
    let t = text.trim();
    t.contains('*') && t.chars().all(|c| c == '*' || c == '+' || c.is_ascii_digit())
}

pub(super) fn defines_characteristic_pt(ability: &Ability) -> bool {
    matches!(ability, Ability::Static(s) if matches!(s.modification, StaticMod::CharacteristicPT(_, _)))
}

/// "~'s power and toughness are each equal to the number of creatures you
/// control" — a habilidade que dá valor ao `*` da linha de P/T (CR 208.2).
///
/// Ela não é efeito nem gatilho: é característica, e por isso é reconhecida
/// antes do desvio entre mágica e permanente. `None` quer dizer "não é esta
/// frase"; `Err` quer dizer que é ela e a contagem não cabe no IR — e aí a
/// carta fica de fora, porque um `*` sem definição entraria como 0/0 e morreria
/// na primeira checagem de estado.
pub(super) fn characteristic_pt(
    lower: &str,
    original: &str,
    printed: PrintedPt,
) -> Parsed<Option<Ability>> {
    let Some(rest) = lower.strip_prefix("~'s ").or_else(|| lower.strip_prefix("~\u{2019}s "))
    else {
        return Ok(None);
    };
    let sides = if let Some(a) = rest.strip_prefix("power and toughness are each equal to ") {
        both_sides(a)
    } else if let Some(a) = rest.strip_prefix("power is equal to ") {
        power_side(a, printed)
    } else if let Some(a) = rest.strip_prefix("toughness is equal to ") {
        toughness_side(a, printed)
    } else {
        return Ok(None);
    };
    let (power, toughness) = sides?;
    Ok(Some(Ability::Static(StaticAbility {
        condition: Condition::Always,
        // A camada 7a lê esta habilidade do próprio objeto e ignora `affects`
        // (CR 604.3): a característica é intrínseca, não um efeito que alcança
        // outros permanentes. O seletor está aqui só porque o tipo exige um.
        affects: Selector::battlefield(Filter::IsSelf),
        modification: StaticMod::CharacteristicPT(power, toughness),
        text: original.to_string(),
    })))
}

fn both_sides(amount: &str) -> Parsed<(Value, Value)> {
    let v = parse_amount(amount)?;
    Ok((v.clone(), v))
}

fn power_side(amount: &str, printed: PrintedPt) -> Parsed<(Value, Value)> {
    // "…and its toughness is equal to that number plus 1": a resistência é a
    // MESMA contagem somada de um, não uma contagem própria. Lida como duas
    // contagens independentes, um Tarmogoyf com o cemitério mudando entre as
    // duas leituras teria resistência incoerente com o poder.
    if let Some((head, plus)) = amount.split_once(" and its toughness is equal to that number plus ")
    {
        let v = parse_amount(head)?;
        let n = parse_word_number(plus)
            .ok_or_else(|| Unsupported::new(format!("quantidade '{plus}'")))?;
        return Ok((v.clone(), Value::Add(Box::new(v), Box::new(Value::Const(n)))));
    }
    let v = parse_amount(amount)?;
    let toughness = printed
        .toughness
        .ok_or_else(|| Unsupported::new("resistência sem número impresso nem definição"))?;
    Ok((v, Value::Const(toughness)))
}

fn toughness_side(amount: &str, printed: PrintedPt) -> Parsed<(Value, Value)> {
    let v = parse_amount(amount)?;
    let power = printed
        .power
        .ok_or_else(|| Unsupported::new("poder sem número impresso nem definição"))?;
    Ok((Value::Const(power), v))
}

pub(super) fn signed(text: &str) -> Option<i32> {
    let t = text.trim();
    let (sign, digits) = match t.strip_prefix('+') {
        Some(d) => (1, d),
        None => match t.strip_prefix('-') {
            Some(d) => (-1, d),
            None => (1, t),
        },
    };
    digits.parse::<i32>().ok().map(|n| n * sign)
}

// ---------------------------------------------------------------------------
// Testes
// ---------------------------------------------------------------------------

/// Ficam aqui, e não em `super::tests`, pelo mesmo motivo que os de `effect`:
/// com várias sessões editando o compilador ao mesmo tempo, duas anexando no
/// fim do mesmo `tests.rs` de 80 KB é conflito garantido. (24/08/2026)
#[cfg(test)]
mod quantidade_tests {
    use super::*;
    use mtg_core::types::CardType;

    fn valor(text: &str) -> Value {
        parse_amount(text).expect("quantidade não reconhecida")
    }

    /// Mão, biblioteca e cemitério são a MESMA construção para o motor
    /// (`query::zones_in_scope`), e antes de 24/08/2026 só o cemitério tinha
    /// entrada no léxico: "cards in your library" caía no analisador de
    /// substantivo e reprovava com o motivo absurdo `substantivo 'in'`.
    #[test]
    fn contagem_por_zona_cobre_mao_biblioteca_e_cemiterio() {
        assert_eq!(
            valor("the number of cards in your library"),
            Value::Count(Selector {
                zone: ZoneScope::Library,
                filter: Filter::Any,
                owner_scope: Some(PlayerRef::You),
                max: None,
            })
        );
        assert_eq!(
            valor("the number of creature cards in your graveyard"),
            Value::Count(Selector {
                zone: ZoneScope::Graveyard,
                filter: Filter::HasType(CardType::Creature),
                owner_scope: Some(PlayerRef::You),
                max: None,
            })
        );
    }

    /// A mão continua com valor próprio no IR: duas construções para o mesmo
    /// conjunto ficariam livres para divergir, e é o `CardsInHandOf` que o
    /// motor já emitia.
    #[test]
    fn mao_sem_filtro_continua_sendo_cards_in_hand_of() {
        assert_eq!(valor("the number of cards in your hand"), Value::CardsInHandOf(PlayerRef::You));
        assert_eq!(parse_card_count("your hand").expect("mão"), Value::CardsInHandOf(PlayerRef::You));
    }

    /// "its power" sem antecedente não é aproximável: sem saber de quem é o
    /// poder, qualquer `ObjRef` é chute. Reprovar é a resposta certa.
    #[test]
    fn caracteristica_sem_antecedente_reprova() {
        assert!(parse_amount("its power").is_err());
        assert!(parse_amount("that creature's toughness").is_err());
    }

    /// Com o antecedente do gatilho ligado, "its toughness" e "that creature's
    /// toughness" apontam para o MESMO objeto — o do evento. É o que faz
    /// "whenever another creature you control enters, you gain life equal to
    /// its toughness" ler a criatura que entrou, e não a fonte.
    #[test]
    fn caracteristica_com_antecedente_de_gatilho() {
        let _guard = super::super::selector::push_trigger_antecedent("creature permanent".into());
        assert_eq!(valor("its toughness"), Value::ToughnessOf(ObjRef::TriggerObject));
        assert_eq!(valor("that creature's toughness"), Value::ToughnessOf(ObjRef::TriggerObject));
        assert_eq!(valor("its power"), Value::PowerOf(ObjRef::TriggerObject));
        assert_eq!(valor("its mana value"), Value::ManaValueOf(ObjRef::TriggerObject));
        // "~'s power" não depende de antecedente nenhum: a fonte é ela mesma.
        assert_eq!(valor("~'s power"), Value::PowerOf(ObjRef::SelfObject));
    }

    /// "historic" e outros adjetivos sozinhos passam a descrever conjunto de
    /// CARTA porque o substantivo "card" foi descartado uma linha acima — não
    /// porque `parse_noun_group` tenha afrouxado (ele não pode: é a reprovação
    /// dele que repõe o substantivo compartilhado de "attacking or blocking
    /// creature").
    #[test]
    fn sintagma_de_carta_so_com_adjetivo() {
        assert_eq!(
            parse_card_filter("historic cards").expect("sintagma"),
            Filter::And(vec![
                Filter::Or(vec![
                    Filter::HasType(CardType::Artifact),
                    Filter::HasSupertype(mtg_core::types::Supertype::Legendary),
                    Filter::HasSubtype("Saga".to_string()),
                ]),
                Filter::Any,
            ])
        );
    }
}
