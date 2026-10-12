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
//! 6. `And` que contém `Or` vira forma normal disjuntiva (distributividade), e
//!    itens repetidos dentro de `And`/`Or` somem (idempotência): é álgebra
//!    booleana sobre predicados puros, e é como o Forge e o compilador escrevem
//!    a mesma regra de dois jeitos — "attacking or blocking creature" é
//!    `Or[And[C,Atk], And[C,Blk]]` num e `And[C, Or[Atk,Blk]]` no outro (medido:
//!    11 das 25 divergências da primeira rodada do portão). Acima de
//!    [`LIMITE_DNF`] termos a expansão não é feita (fica a forma da regra 3).
//! 7. `art_key` (imagem da ficha) vira `null`: só o cliente a lê.
//! 8. Listas de palavras-chave (`keywords`, `GrantKeywords`) em ordem canônica:
//!    é um conjunto, e o oráculo e o script citam as mesmas em ordens diferentes.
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

/// As regras 1 e 7 (campos de exibição zerados, lista de palavras-chave em
/// ordem canônica), sem mexer em estrutura. É o que a bancada do N2 usa: ela
/// roda o IR DE VERDADE no motor, então não pode achatar nem reordenar efeito
/// — só tirar o texto e a imagem, que viram diferença de estado sem ser
/// diferença de jogo, e igualar a ordem de um conjunto.
pub fn zerar_exibicao(v: Value) -> Value {
    match v {
        Value::Array(itens) => Value::Array(itens.into_iter().map(zerar_exibicao).collect()),
        Value::Object(campos) => Value::Object(
            campos
                .into_iter()
                .map(|(k, v)| {
                    let v = zerar_exibicao(v);
                    let v = if EXIBICAO.contains(&k.as_str()) && v.is_string() { Value::String(String::new()) } else { v };
                    let v = exibicao_e_conjuntos(&k, v);
                    (k, v)
                })
                .collect(),
        ),
        outro => outro,
    }
}

/// Regras 7 e 8 para um campo já normalizado por dentro.
///
/// 7. `art_key` (imagem da ficha) vira `null`: só o cliente a lê, e a ficha
///    curada em Lua a traz enquanto a do Forge não tem de onde tirá-la.
/// 8. Lista de palavras-chave concedidas em ordem canônica: o conjunto é o que
///    vale ("has hexproof and haste" × `K:Haste | K:Hexproof`); a ordem em que
///    o texto as cita não muda o jogo.
fn exibicao_e_conjuntos(chave: &str, v: Value) -> Value {
    match (chave, v) {
        ("art_key", _) => Value::Null,
        ("keywords" | "GrantKeywords", Value::Array(mut itens)) => {
            itens.sort_by_cached_key(|x| x.to_string());
            Value::Array(itens)
        }
        (_, v) => v,
    }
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
            "art_key" | "keywords" | "GrantKeywords" => exibicao_e_conjuntos(&k, v),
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

/// Teto de termos da forma normal disjuntiva (regra 6).
pub const LIMITE_DNF: usize = 64;

/// `And`/`Or` já normalizados por dentro: achata o mesmo operador, tira `Any`
/// da conjunção, distribui `And` sobre `Or`, ordena, tira repetidos e
/// desembrulha o de um item.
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
    if op == "And" {
        if let Some(dnf) = distribuir(&plano) {
            return dnf;
        }
    }
    plano.sort_by_cached_key(|x| x.to_string());
    plano.dedup();
    match plano.len() {
        0 if op == "And" => Value::String("Any".into()),
        1 => plano.pop().unwrap_or(Value::Null),
        _ => objeto_unico(op, Value::Array(plano)),
    }
}

/// Itens de um `{"Or": [...]}`, se for um.
fn disjuncao(v: &Value) -> Option<&Vec<Value>> {
    match v {
        Value::Object(m) if m.len() == 1 => m.get("Or").and_then(Value::as_array),
        _ => None,
    }
}

/// `And[x, Or[a, b]]` → `Or[And[x, a], And[x, b]]`. `None` quando não há `Or`
/// dentro ou quando a expansão passaria de [`LIMITE_DNF`] termos.
fn distribuir(itens: &[Value]) -> Option<Value> {
    if !itens.iter().any(|i| disjuncao(i).is_some()) {
        return None;
    }
    let fatores: Vec<Vec<Value>> = itens
        .iter()
        .map(|i| disjuncao(i).cloned().unwrap_or_else(|| vec![i.clone()]))
        .collect();
    let total = fatores.iter().try_fold(1usize, |acc, f| acc.checked_mul(f.len()))?;
    if total > LIMITE_DNF {
        return None;
    }
    let mut termos: Vec<Vec<Value>> = vec![Vec::new()];
    for fator in &fatores {
        termos = termos
            .iter()
            .flat_map(|t| {
                fator.iter().map(move |x| {
                    let mut novo = t.clone();
                    novo.push(x.clone());
                    novo
                })
            })
            .collect();
    }
    let ands: Vec<Value> = termos.into_iter().map(|t| conjunto(Value::Array(t), "And")).collect();
    Some(conjunto(Value::Array(ands), "Or"))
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
    fn zerar_exibicao_so_tira_texto_e_mantem_estrutura() {
        let json = |a: &Ability| serde_json::to_value(a).unwrap();
        let aninhada = ativada(Effect::Sequence(vec![Effect::Sequence(vec![compra(1)]), Effect::Nothing]), "texto");
        let zerada: Ability = serde_json::from_value(zerar_exibicao(json(&aninhada))).unwrap();
        assert_eq!(zerada, ativada(Effect::Sequence(vec![Effect::Sequence(vec![compra(1)]), Effect::Nothing]), ""));
        // Par diferente continua diferente.
        assert_ne!(zerar_exibicao(json(&ativada(compra(1), "a"))), zerar_exibicao(json(&ativada(compra(2), "a"))));
    }

    #[test]
    fn regras_7_e_8_imagem_some_e_palavras_chave_sao_conjunto() {
        use mtg_core::ir::{Duration, TokenSpec};
        let ficha = |art: Option<&str>, k: Vec<Keyword>| Effect::CreateToken {
            spec: TokenSpec { name: "Servo".into(), keywords: k, art_key: art.map(str::to_string), ..Default::default() },
            count: V::Const(1),
            controller: PlayerRef::You,
        };
        let voa_e_vigia = vec![Keyword::Flying, Keyword::Vigilance];
        let vigia_e_voa = vec![Keyword::Vigilance, Keyword::Flying];
        assert_eq!(
            so_efeito(&ficha(Some("Servo"), voa_e_vigia.clone())),
            so_efeito(&ficha(None, vigia_e_voa.clone()))
        );
        let conceder = |k: Vec<Keyword>| Effect::GrantKeywords {
            target: ObjRef::SelfObject,
            keywords: k,
            duration: Duration::EndOfTurn,
        };
        assert_eq!(so_efeito(&conceder(voa_e_vigia.clone())), so_efeito(&conceder(vigia_e_voa)));
        // Conjunto diferente (uma palavra a menos) continua diferente.
        assert_ne!(so_efeito(&conceder(voa_e_vigia)), so_efeito(&conceder(vec![Keyword::Flying])));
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
    fn regra6_forma_normal_disjuntiva_iguala_so_o_equivalente() {
        let c = || Filter::HasType(CardType::Creature);
        let a = || Filter::HasType(CardType::Artifact);
        let e = || Filter::HasType(CardType::Enchantment);
        let voa = || Filter::HasKeyword(Keyword::Flying);
        let alvos = |f: Filter| canonica(&[], None, &[alvo(f, None)]);
        // "attacking or blocking creature": as duas escritas são a mesma regra.
        let fatorada = Filter::And(vec![c(), Filter::Or(vec![Filter::Attacking, Filter::Blocking])]);
        let expandida = Filter::Or(vec![
            Filter::And(vec![Filter::Attacking, c()]),
            Filter::And(vec![Filter::Blocking, c()]),
        ]);
        assert_eq!(alvos(fatorada), alvos(expandida));
        // Duas disjunções: "creature or planeswalker that's green or white".
        let pw = || Filter::HasType(CardType::Planeswalker);
        let verde = || Filter::HasColor(mtg_core::mana::Color::Green);
        let branco = || Filter::HasColor(mtg_core::mana::Color::White);
        let produto = Filter::And(vec![Filter::Or(vec![verde(), branco()]), Filter::Or(vec![c(), pw()])]);
        let soma = Filter::Or(vec![
            Filter::And(vec![verde(), c()]),
            Filter::And(vec![verde(), pw()]),
            Filter::And(vec![branco(), c()]),
            Filter::And(vec![branco(), pw()]),
        ]);
        assert_eq!(alvos(produto), alvos(soma));
        // "artifact, enchantment, or creature with flying" NÃO é "(artifact,
        // enchantment or creature) with flying": tem de continuar diferente.
        let certa = Filter::Or(vec![Filter::And(vec![voa(), c()]), a(), e()]);
        let errada = Filter::And(vec![voa(), Filter::Or(vec![a(), c(), e()])]);
        assert_ne!(alvos(certa), alvos(errada));
        // Repetido some; item diferente não.
        assert_eq!(alvos(Filter::Or(vec![c(), c()])), alvos(c()));
        assert_ne!(alvos(Filter::Or(vec![c(), a()])), alvos(c()));
    }

    #[test]
    fn regra6_respeita_o_teto_de_termos() {
        // 2^7 = 128 termos > LIMITE_DNF: fica na forma da regra 3, sem explodir.
        let par = |i: i32| Filter::Or(vec![Filter::PowerAtLeast(i), Filter::ToughnessAtLeast(i)]);
        let grande = Filter::And((0..7).map(par).collect());
        let s = canonica(&[], None, &[alvo(grande, None)]);
        assert!(s.contains("\"And\""), "sem expansão a conjunção continua de pé");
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
