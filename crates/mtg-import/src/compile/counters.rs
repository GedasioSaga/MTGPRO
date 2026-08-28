//! Família **marcador**: o léxico de tipos de marcador e o efeito de tirar.
//!
//! O léxico é uma lista fechada, e isso é a regra de fidelidade deste arquivo,
//! não conservadorismo. Marcador de palavra-chave (CR 122.1d) concede a
//! habilidade só por estar no permanente, e o motor não lê marcador nenhum ao
//! montar características: uma criatura que "entra com um marcador de
//! indestrutível" entraria destrutível e morreria no primeiro `Destroy`.
//! Marcador de escudo e marcador de finalidade têm a mesma armadilha do lado do
//! dano. Por isso o que passa aqui é só o que o motor sabe executar
//! (`+1/+1`, `-1/-1` nas camadas; `stun` no desvirar) mais os marcadores de
//! contabilidade pura, que em Magic também não fazem nada sozinhos.

use mtg_core::ir::{Cost, Effect, ObjRef, Value};
use mtg_core::types::CounterKind;

use crate::parse::{parse_word_number, Parsed, Unsupported};

use super::amount::parse_amount;
use super::selector::parse_object_phrase;
use super::targets::Targets;
use super::text::trim_for_reason;

/// Marcadores de contabilidade: existem para serem contados por uma habilidade
/// escrita na própria carta, e não mudam regra nenhuma por conta própria. Se a
/// habilidade que os conta não compilar, a carta continua fora de qualquer
/// forma — o marcador sozinho nunca mente.
const BOOKKEEPING: [&str; 64] = [
    "age",
    "aim",
    "arrowhead",
    "blood",
    "brick",
    "cage",
    "credit",
    "delay",
    "depletion",
    "divinity",
    "doom",
    "dream",
    "echo",
    "elixir",
    "eyeball",
    "fade",
    "fate",
    "feeding",
    "flood",
    "fungus",
    "fuse",
    "gem",
    "gold",
    "growth",
    "healing",
    "hoofprint",
    "hour",
    "hourglass",
    "ice",
    "incubation",
    "isolation",
    "javelin",
    "ki",
    // Marcador de sabedoria de Saga (CR 714): o motor não implementa a
    // habilidade de capítulo (o gatilho "I —"/"II —" com algarismo romano),
    // então nenhuma Saga de verdade fica jogável por causa disto sozinho —
    // mas cartas QUE FALAM de marcador de sabedoria sem SER uma Saga (Garnet,
    // Princess of Alexandria) continuam podendo contá-lo como qualquer outro.
    "lore",
    "mine",
    "mining",
    "mire",
    "muster",
    "net",
    "oil",
    "omen",
    "ore",
    "page",
    "pain",
    "pause",
    "polyp",
    "pressure",
    "quest",
    "rope",
    "rust",
    "scream",
    "shell",
    "sleight",
    "soul",
    "spore",
    "storage",
    "study",
    "task",
    "tide",
    "time",
    "verse",
    "vortex",
    "wage",
    "wind",
];

/// Nome do marcador tal como o oráculo escreve, já em minúsculas.
pub(super) fn counter_kind(word: &str) -> Option<CounterKind> {
    let kind = match word {
        "+1/+1" => CounterKind::PlusOnePlusOne,
        "-1/-1" => CounterKind::MinusOneMinusOne,
        "charge" => CounterKind::Charge,
        "loyalty" => CounterKind::Loyalty,
        "stun" => CounterKind::Stun,
        other if BOOKKEEPING.contains(&other) => CounterKind::Named(other.to_string()),
        _ => return None,
    };
    Some(kind)
}

/// "remove a +1/+1 counter from ~" / "remove two charge counters from ~"
///
/// Só o efeito. A mesma frase na posição de custo ("Remove a charge counter:
/// ...") já foi separada pelo despachante de habilidade ativada e chega em
/// [`super::cost`], não aqui.
pub(super) fn remove_counters(s: &str, t: &mut Targets) -> Parsed<Option<Effect>> {
    let Some(rest) = s.strip_prefix("remove ") else {
        return Ok(None);
    };
    let Some((count_part, where_part)) = split_counter_phrase(rest, " from ") else {
        return Ok(None);
    };
    let (count_word, kind_word) = count_part
        .rsplit_once(' ')
        .ok_or_else(|| Unsupported::new(format!("marcador '{}'", trim_for_reason(count_part))))?;
    let kind = counter_kind(kind_word)
        .ok_or_else(|| Unsupported::new(format!("marcador '{kind_word}'")))?;
    // O alvo entra ANTES da quantidade porque "remove all" precisa saber DE
    // QUEM ela está falando: ver `removed_count`.
    let target = parse_object_phrase(where_part, t)?;
    let count = removed_count(count_word, &target, &kind)?;
    Ok(Some(Effect::RemoveCounters { target, kind, count }))
}

/// "remove a +1/+1 counter" (fixo) ou "remove all pain counters" (tudo o que
/// tem).
///
/// A segunda forma não escreve número nenhum — a quantidade É o que o alvo
/// carrega, lido na hora (`Value::CountersOn`, o mesmo valor que
/// `engine/query::eval_value` já resolve para o bônus de P/T por marcador em
/// `static_ability::pt_bonus_per_counter`). Só fecha quando `target` é UM
/// objeto: `engine/resolve.rs::Effect::RemoveCounters` calcula a quantidade
/// UMA VEZ e aplica o mesmo número a cada objeto do alvo, então "remove all
/// rust counters from all permanents" com `ObjRef::All` somaria o marcador do
/// campo inteiro e tiraria essa soma de CADA permanente — mais do que ele tem.
/// Reprovar aqui é o comportamento certo; a carta continua fora, não errada.
fn removed_count(count_word: &str, target: &ObjRef, kind: &CounterKind) -> Parsed<Value> {
    if count_word == "all" {
        return match target {
            ObjRef::All(_) => {
                Err(Unsupported::new("quantidade 'all' com alvo de mais de um objeto"))
            }
            single => Ok(Value::CountersOn(single.clone(), kind.clone())),
        };
    }
    parse_amount(count_word)
}

/// Parte "N tipo" da parte que vem depois de "counter(s) `sep`".
pub(super) fn split_counter_phrase<'a>(rest: &'a str, sep: &str) -> Option<(&'a str, &'a str)> {
    let plural = format!(" counters{sep}");
    let singular = format!(" counter{sep}");
    rest.split_once(plural.as_str()).or_else(|| rest.split_once(singular.as_str()))
}

/// "remove a +1/+1 counter from ~", "remove four charge counters from ~" —
/// parcela de CUSTO de ativação (CR 118.2) que remove marcador contável do
/// PRÓPRIO permanente. `super::cost::remove_plus_one_counter` só reconhecia
/// +1/+1; as outras famílias de marcador de contagem (carga, óleo, javelina,
/// ...) caíam na parcela desconhecida e derrubavam o custo inteiro. Medido em
/// 24/08/2026: 117 cartas travadas nesta forma de custo no catálogo, das quais
/// esta função cobre a fatia de contagem FIXA.
///
/// Só a forma FIXA. "remove any number of storage counters" e "remove x
/// storage counters" pedem custo variável que `Cost::RemoveCounters(u8, _)`
/// não representa — `parse_word_number` já devolve `None` para "any number of"
/// e "x", então a recusa é automática, não uma checagem à parte.
///
/// PONTO DE COSTURA (fora deste arquivo, não mexi): `compile/cost.rs` só
/// registra `remove_plus_one_counter` (fixo em +1/+1) em `COST_RULES`
/// (`compile/registry.rs`). Para ligar esta função: adicionar uma regra em
/// `cost.rs` que chame `super::counters::remove_counters_cost` e registrá-la
/// em `COST_RULES` — antes ou depois de `remove_plus_one_counter` tanto faz,
/// porque o caso de +1/+1 também casa aqui e devolveria o mesmo `Cost`. Sem
/// essa linha, esta função fica pronta e desconectada, a mesma armadilha que
/// o HANDOFF já descreveu para `Effect::UnlessPays`.
///
/// `allow(dead_code)`: sem chamador ainda, porque o chamador mora em
/// `cost.rs` (fora do escopo desta sessão). Remover este atributo junto da
/// primeira chamada, para o compilador voltar a vigiar.
#[allow(dead_code)]
pub(super) fn remove_counters_cost(s: &str) -> Option<Cost> {
    let rest = s.strip_prefix("remove ")?;
    let (count_part, where_part) = split_counter_phrase(rest, " from ~")?;
    if !where_part.is_empty() {
        return None;
    }
    let (count_word, kind_word) = count_part.rsplit_once(' ')?;
    let kind = counter_kind(kind_word)?;
    let n = parse_word_number(count_word)?;
    let n = u8::try_from(n).ok()?;
    Some(Cost::RemoveCounters(n, kind))
}

#[cfg(test)]
mod remove_counters_cost_tests {
    // `unwrap`/`expect` em teste e idiomatico: o teste PRECISA explodir quando
    // a premissa falha. O atributo e interno ao modulo de teste, e nao do
    // arquivo, para o codigo de producao acima seguir coberto pelo lint.
    #![allow(clippy::unwrap_used, clippy::expect_used)]
    use super::*;

    /// Forma dominante da família de óleo: Bladed Ambassador, Rustvine
    /// Cultivator — custo de UM marcador nomeado.
    #[test]
    fn um_marcador_nomeado_passa() {
        assert_eq!(
            remove_counters_cost("remove an oil counter from ~"),
            Some(Cost::RemoveCounters(1, CounterKind::Named("oil".to_string())))
        );
    }

    /// Vat of Rebirth: contagem por extenso maior que um.
    #[test]
    fn contagem_por_extenso_passa() {
        assert_eq!(
            remove_counters_cost("remove four oil counters from ~"),
            Some(Cost::RemoveCounters(4, CounterKind::Named("oil".to_string())))
        );
    }

    /// +1/+1 continua funcionando por esta função — não é regressão, é o
    /// mesmo caso que `remove_plus_one_counter` já cobria.
    #[test]
    fn mais_um_mais_um_passa() {
        assert_eq!(
            remove_counters_cost("remove a +1/+1 counter from ~"),
            Some(Cost::RemoveCounters(1, CounterKind::PlusOnePlusOne))
        );
    }

    /// Fountain of Cho / Mage-Ring Network: contagem variável. Sem `Value` no
    /// `Cost::RemoveCounters`, aceitar daria custo errado sem o motor
    /// reclamar — por isso a recusa, não um valor arbitrário.
    #[test]
    fn quantidade_variavel_e_recusada() {
        assert_eq!(remove_counters_cost("remove any number of storage counters from ~"), None);
        assert_eq!(remove_counters_cost("remove x storage counters from ~"), None);
    }

    /// Power Conduit / Fain: o alvo não é o PRÓPRIO permanente ("~"), é
    /// escolhido entre outros. Fora do escopo desta função — o custo pede
    /// alvo, que `Cost::RemoveCounters` não carrega.
    #[test]
    fn alvo_que_nao_e_o_proprio_e_recusado() {
        assert_eq!(remove_counters_cost("remove a counter from a permanent you control"), None);
        assert_eq!(remove_counters_cost("remove a counter from a creature you control"), None);
    }

    /// Marcador fora do léxico fechado de `counter_kind`: continua caindo.
    #[test]
    fn marcador_desconhecido_e_recusado() {
        assert_eq!(remove_counters_cost("remove a shield counter from ~"), None);
    }
}

#[cfg(test)]
mod remove_counters_tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]
    use super::*;
    use mtg_core::ir::{Filter, Selector};

    fn efeito(par: &str) -> Option<Effect> {
        let mut t = Targets::default();
        remove_counters(par, &mut t).expect("não deveria reprovar")
    }

    /// A forma fixa de sempre continua igual — não é regressão, é a base
    /// sobre a qual `removed_count` decide "fixo ou tudo o que tem".
    #[test]
    fn quantidade_fixa_continua_igual() {
        let mut t = Targets::default();
        let out = remove_counters("remove a +1/+1 counter from target creature", &mut t)
            .expect("não deveria reprovar");
        assert_eq!(
            out,
            Some(Effect::RemoveCounters {
                target: ObjRef::Target(0),
                kind: CounterKind::PlusOnePlusOne,
                count: Value::Const(1),
            })
        );
    }

    /// Ammit Eternal: "remove all -1/-1 counters from it" — o motivo real
    /// gravado no catálogo antes desta regra era `quantidade 'all'`, porque
    /// `parse_amount` não lê "all" (não é número nenhum, é "o que tiver").
    /// A quantidade certa é `CountersOn` do PRÓPRIO alvo, lida na resolução —
    /// nunca um número fixo, porque não há um: a contagem muda de partida
    /// para partida.
    #[test]
    fn remove_all_no_proprio_permanente_conta_o_que_ele_tem() {
        assert_eq!(
            efeito("remove all -1/-1 counters from ~"),
            Some(Effect::RemoveCounters {
                target: ObjRef::SelfObject,
                kind: CounterKind::MinusOneMinusOne,
                count: Value::CountersOn(ObjRef::SelfObject, CounterKind::MinusOneMinusOne),
            })
        );
    }

    /// "remove all pain counters from target creature": o alvo é ESCOLHIDO,
    /// mas ainda é UM objeto só — `Value::CountersOn(Target(0), ..)` lê o
    /// marcador do MESMO creature que `target` aponta, porque os dois vêm da
    /// mesma resolução de `parse_object_phrase` e nunca divergem.
    #[test]
    fn remove_all_em_alvo_escolhido_conta_o_alvo() {
        assert_eq!(
            efeito("remove all pain counters from target creature"),
            Some(Effect::RemoveCounters {
                target: ObjRef::Target(0),
                kind: CounterKind::Named("pain".to_string()),
                count: Value::CountersOn(ObjRef::Target(0), CounterKind::Named("pain".to_string())),
            })
        );
    }

    /// "remove all fate counters from all permanents" (Oblivion Stone): o
    /// alvo é um CONJUNTO, e `Value::CountersOn(All(..), ..)` somaria o
    /// marcador do campo inteiro — a mesma soma tirada de CADA permanente
    /// tiraria mais do que cada um tem. Reprova, não aproxima.
    #[test]
    fn remove_all_em_conjunto_reprova_em_vez_de_somar() {
        let mut t = Targets::default();
        let erro = remove_counters("remove all fate counters from all permanents", &mut t)
            .expect_err("alvo de mais de um objeto não pode virar CountersOn somado");
        assert_eq!(erro.reason, "quantidade 'all' com alvo de mais de um objeto");
    }

    /// "remove all counters from it" — SEM tipo de marcador — continua de
    /// fora: `CounterKind` só sabe UM tipo por vez, e "todo marcador, de
    /// qualquer tipo" (Aether Snap, Blitz Leech, Honest Work) não tem como
    /// virar um `RemoveCounters` só.
    #[test]
    fn remove_all_sem_tipo_de_marcador_continua_fora() {
        let mut t = Targets::default();
        assert!(remove_counters("remove all counters from it", &mut t).is_err());
    }

    /// Confere que o seletor por trás de `Target(0)` é mesmo "target
    /// creature" — não um acidente de índice.
    #[test]
    fn alvo_escolhido_e_mesmo_criatura() {
        use mtg_core::ir::TargetKind;
        let mut t = Targets::default();
        remove_counters("remove all pain counters from target creature", &mut t)
            .expect("não deveria reprovar");
        assert_eq!(t.specs.len(), 1);
        let mut esperado = Selector::battlefield(Filter::HasType(mtg_core::types::CardType::Creature));
        esperado.max = Some(1);
        assert_eq!(t.specs[0].kind, TargetKind::Object(esperado));
    }
}
