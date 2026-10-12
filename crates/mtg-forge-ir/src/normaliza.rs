//! Forma canônica de IR para o nível N1 do portão (igualdade estrutural).
//!
//! Cada regra abaixo apaga uma diferença que NÃO muda o jogo, com o porquê ao
//! lado e um teste provando que um par realmente diferente continua diferente
//! — é aqui que um erro esconderia divergência. Proibido normalizar o que muda
//! regra: ordem de efeitos dentro de `Sequence`, alvo, duração, quantidade.
//!
//! 1. Campos de exibição (`text`, `description`, `prompt`, `label`) zerados: o
//!    motor nunca decide nada por eles.
//! 2. `Sequence` aninhada achatada, `Nothing` removido de dentro, e `Sequence`
//!    de um elo só vira o elo: o interpretador resolve os elos em ordem, e uma
//!    sequência dentro de outra resolve na mesma ordem.
//! 3. `And`/`Or` com os itens em ordem canônica, `And` aninhado achatado,
//!    `Filter::Any` tirado de dentro de `And` e `And`/`Or` de um item só virando
//!    o item: conjunção e disjunção de predicados puros comutam, `Any` é o
//!    neutro da conjunção. O próprio compilador não é consistente na ordem
//!    ("attacking creature" = [Attacking, Creature]; "nonblack creature" =
//!    [Creature, Not]) e escreve `And[Not(Land), Any]` para "nonland permanent".
//! 4. `max` do seletor DENTRO de um alvo (`TargetKind::Object`/`ObjectOrPlayer`)
//!    vira `null`: o motor o ignora nesse lugar — `engine/query.rs::push_objects`
//!    enumera por `gather` (que ignora `max`) e `object_target_ok` só chama
//!    `matches_selector`. O compilador grava 1 numa carta e null noutra para o
//!    MESMO texto (Sear × Disenchant).
//! 5. Habilidades em ordem canônica: a lista é um conjunto de habilidades da
//!    carta; o índice só identifica a habilidade para a ação de ativar.
use mtg_core::card::Ability;
use mtg_core::ir::{Effect, TargetSpec};
use serde_json::{Map, Value};

/// Campos só de exibição.
const EXIBICAO: &[&str] = &["text", "description", "prompt", "label"];

/// JSON canônico do comportamento de uma carta (o que o N1 compara).
pub fn canonica(abilities: &[Ability], spell_effect: Option<&Effect>, spell_targets: &[TargetSpec]) -> String {
    let mut habs: Vec<Value> = abilities
        .iter()
        .map(|a| normalizar(serde_json::to_value(a).unwrap_or(Value::Null)))
        .collect();
    habs.sort_by_cached_key(|v| v.to_string());
    let efeito = spell_effect.map(|e| normalizar(serde_json::to_value(e).unwrap_or(Value::Null)));
    let alvos: Vec<Value> = spell_targets
        .iter()
        .map(|t| normalizar(serde_json::to_value(t).unwrap_or(Value::Null)))
        .collect();
    let mut raiz = Map::new();
    raiz.insert("abilities".into(), Value::Array(habs));
    raiz.insert("spell_effect".into(), efeito.unwrap_or(Value::Null));
    raiz.insert("spell_targets".into(), Value::Array(alvos));
    Value::Object(raiz).to_string()
}

/// Aplica as regras 1 a 4 num valor serializado, de baixo para cima.
pub fn normalizar(v: Value) -> Value {
    match v {
        Value::Array(itens) => Value::Array(itens.into_iter().map(normalizar).collect()),
        Value::Object(campos) => normalizar_objeto(campos),
        outro => outro,
    }
}

fn normalizar_objeto(campos: Map<String, Value>) -> Value {
    let mut out = Map::new();
    for (k, v) in campos {
        let v = normalizar(v);
        let v = match k.as_str() {
            c if EXIBICAO.contains(&c) && v.is_string() => Value::String(String::new()),
            "Sequence" => return sequencia(v),
            "And" => return conjunto(v, "And"),
            "Or" => return conjunto(v, "Or"),
            "Object" => sem_max(v),
            "ObjectOrPlayer" => match v {
                Value::Array(mut par) => {
                    if let Some(sel) = par.first_mut() {
                        *sel = sem_max(std::mem::take(sel));
                    }
                    Value::Array(par)
                }
                outro => outro,
            },
            _ => v,
        };
        out.insert(k, v);
    }
    Value::Object(out)
}

/// `{"Sequence": [...]}` já normalizado por dentro: achata e tira `Nothing`.
///
/// Só é chamado com o objeto de chave única `Sequence` (variante de enum do
/// serde), então devolver o elo solto no lugar do objeto é seguro.
fn sequencia(v: Value) -> Value {
    let Value::Array(itens) = v else {
        return objeto_unico("Sequence", v);
    };
    let mut plano = Vec::new();
    for item in itens {
        match item {
            Value::String(s) if s == "Nothing" => {}
            Value::Object(ref m) if m.len() == 1 && m.contains_key("Sequence") => {
                if let Some(Value::Array(dentro)) = m.get("Sequence") {
                    plano.extend(dentro.iter().cloned());
                }
            }
            outro => plano.push(outro),
        }
    }
    match plano.len() {
        0 => Value::String("Nothing".into()),
        1 => plano.pop().unwrap_or(Value::Null),
        _ => objeto_unico("Sequence", Value::Array(plano)),
    }
}

/// `And`/`Or` já normalizados por dentro: achata o mesmo operador, tira `Any`
/// da conjunção, ordena e desembrulha o de um item.
fn conjunto(v: Value, op: &str) -> Value {
    let Value::Array(itens) = v else {
        return objeto_unico(op, v);
    };
    let mut plano: Vec<Value> = Vec::new();
    for item in itens {
        if op == "And" && item.as_str() == Some("Any") {
            continue;
        }
        match item {
            Value::Object(ref m) if m.len() == 1 && m.contains_key(op) => {
                if let Some(Value::Array(dentro)) = m.get(op) {
                    plano.extend(dentro.iter().cloned());
                }
            }
            outro => plano.push(outro),
        }
    }
    plano.sort_by_cached_key(|x| x.to_string());
    match plano.len() {
        0 if op == "And" => Value::String("Any".into()),
        1 => plano.pop().unwrap_or(Value::Null),
        _ => objeto_unico(op, Value::Array(plano)),
    }
}

fn sem_max(v: Value) -> Value {
    match v {
        Value::Object(mut sel) if sel.contains_key("zone") && sel.contains_key("filter") => {
            sel.insert("max".into(), Value::Null);
            Value::Object(sel)
        }
        outro => outro,
    }
}

fn objeto_unico(chave: &str, v: Value) -> Value {
    let mut m = Map::new();
    m.insert(chave.to_string(), v);
    Value::Object(m)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]
    use super::*;
    use mtg_core::card::{ActivatedAbility, TriggerCondition, TriggeredAbility};
    use mtg_core::ir::{
        Condition, Cost, Filter, Keyword, ObjRef, PlayerRef, Selector, TargetKind, TimingRestriction, Value as V,
    };
    use mtg_core::types::CardType;

    fn compra(n: i32) -> Effect {
        Effect::DrawCards { count: V::Const(n), player: PlayerRef::You }
    }

    fn ativada(effect: Effect, text: &str) -> Ability {
        Ability::Activated(ActivatedAbility {
            cost: Cost::Tap,
            targets: vec![],
            effect,
            timing: TimingRestriction::Instant,
            restriction: Condition::Always,
            uses_per_turn: None,
            loyalty_change: None,
            text: text.into(),
        })
    }

    fn so_efeito(e: &Effect) -> String {
        canonica(&[], Some(e), &[])
    }

    fn alvo(filter: Filter, max: Option<u8>) -> TargetSpec {
        TargetSpec::single(
            TargetKind::Object(Selector { zone: mtg_core::ir::ZoneScope::Battlefield, filter, owner_scope: None, max }),
            "qualquer coisa",
        )
    }

    #[test]
    fn regra1_texto_zerado_mas_efeito_conta() {
        assert_eq!(canonica(&[ativada(compra(1), "a")], None, &[]), canonica(&[ativada(compra(1), "b")], None, &[]));
        assert_ne!(canonica(&[ativada(compra(1), "a")], None, &[]), canonica(&[ativada(compra(2), "a")], None, &[]));
    }

    #[test]
    fn regra2_sequencia_achatada_sem_trocar_ordem() {
        let aninhada = Effect::Sequence(vec![Effect::Sequence(vec![compra(1), compra(2)]), compra(3)]);
        let plana = Effect::Sequence(vec![compra(1), compra(2), compra(3)]);
        assert_eq!(so_efeito(&aninhada), so_efeito(&plana));
        assert_eq!(so_efeito(&Effect::Sequence(vec![compra(1), Effect::Nothing])), so_efeito(&compra(1)));
        // Ordem de efeitos é regra: trocar continua diferente.
        let trocada = Effect::Sequence(vec![compra(2), compra(1), compra(3)]);
        assert_ne!(so_efeito(&plana), so_efeito(&trocada));
        assert_ne!(so_efeito(&Effect::Nothing), so_efeito(&compra(1)));
    }

    #[test]
    fn regra3_conjuntos_comutam_mas_operador_e_item_contam() {
        let criatura = Filter::HasType(CardType::Creature);
        let ab = Filter::And(vec![Filter::Attacking, criatura.clone()]);
        let ba = Filter::And(vec![criatura.clone(), Filter::Attacking]);
        assert_eq!(canonica(&[], None, &[alvo(ab.clone(), None)]), canonica(&[], None, &[alvo(ba, None)]));
        let com_any = Filter::And(vec![Filter::Not(Box::new(Filter::HasType(CardType::Land))), Filter::Any]);
        let sem_any = Filter::Not(Box::new(Filter::HasType(CardType::Land)));
        assert_eq!(canonica(&[], None, &[alvo(com_any, None)]), canonica(&[], None, &[alvo(sem_any.clone(), None)]));
        // Operador diferente e item a menos continuam diferentes.
        let ou = Filter::Or(vec![Filter::Attacking, criatura.clone()]);
        assert_ne!(canonica(&[], None, &[alvo(ab.clone(), None)]), canonica(&[], None, &[alvo(ou, None)]));
        assert_ne!(canonica(&[], None, &[alvo(ab, None)]), canonica(&[], None, &[alvo(criatura, None)]));
        // `Any` sozinho NÃO some fora de `And`.
        assert_ne!(canonica(&[], None, &[alvo(Filter::Any, None)]), canonica(&[], None, &[alvo(sem_any, None)]));
    }

    #[test]
    fn regra4_max_so_some_dentro_de_alvo() {
        let c = Filter::HasType(CardType::Creature);
        assert_eq!(canonica(&[], None, &[alvo(c.clone(), Some(1))]), canonica(&[], None, &[alvo(c.clone(), None)]));
        assert_ne!(
            canonica(&[], None, &[alvo(c.clone(), None)]),
            canonica(&[], None, &[alvo(Filter::HasType(CardType::Artifact), None)])
        );
        // Fora de alvo, `max` é quantidade de efeito (`select` trunca): conta.
        let destruir = |max| Effect::ForEach {
            over: Selector { zone: mtg_core::ir::ZoneScope::Battlefield, filter: c.clone(), owner_scope: None, max },
            do_: Box::new(Effect::Destroy { target: ObjRef::Selected, no_regeneration: false }),
        };
        assert_ne!(so_efeito(&destruir(Some(1))), so_efeito(&destruir(None)));
    }

    #[test]
    fn regra5_habilidades_em_qualquer_ordem_mas_sem_perder_repeticao() {
        let voar = Ability::Keyword(Keyword::Flying);
        let vigiar = Ability::Keyword(Keyword::Vigilance);
        assert_eq!(canonica(&[voar.clone(), vigiar.clone()], None, &[]), canonica(&[vigiar, voar.clone()], None, &[]));
        assert_ne!(canonica(std::slice::from_ref(&voar), None, &[]), canonica(&[voar.clone(), voar], None, &[]));
    }

    #[test]
    fn gatilho_com_texto_diferente_e_igual() {
        let g = |t: &str| {
            Ability::Triggered(TriggeredAbility {
                trigger: TriggerCondition::EntersBattlefield(Selector::battlefield(Filter::IsSelf)),
                intervening_if: Condition::Always,
                targets: vec![],
                effect: compra(1),
                optional: false,
                once_per_turn: false,
                triggers_from_graveyard: false,
                text: t.into(),
            })
        };
        assert_eq!(canonica(&[g("When ~ enters")], None, &[]), canonica(&[g("When X enters, draw")], None, &[]));
    }
}
