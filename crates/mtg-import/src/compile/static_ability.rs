//! Família **habilidade estática**.
//!
//! Estática é o que vale sem gatilho e sem custo: "Creatures you control get
//! +1/+1". O despachante começa recusando parágrafo que comece com gatilho —
//! sem essa guarda, um " get " no meio de um gatilho não reconhecido faz o
//! reconhecedor de bônus engasgar e a carta reporta um motivo que não tem nada
//! a ver com o problema real, poluindo o relatório de cobertura.
//!
//! Estática nova = uma função aqui + uma linha em `STATIC_RULES`.

use mtg_core::card::{Ability, StaticAbility, StaticMod};
use mtg_core::ir::{
    Cmp, Condition, DamageKindScope, DamageMultiplier, Filter, Keyword, ObjRef, PlayerRef,
    Selector, Value, ZoneScope,
};
use mtg_core::state::CHOSEN_CREATURE_TYPE;
use mtg_core::types::{CardType, Supertype, TypeLine};

use crate::parse::{parse_word_number, Parsed, Unsupported};

use super::amount::{parse_whole_pt_bonus, signed};
use super::counters::counter_kind;
use super::keyword::parse_keyword_line;
use super::registry;
use super::selector::{
    parse_filter_phrase, parse_selector_phrase, parse_with_qualifier, qualifier_keyword,
    qualifier_power_or_toughness, subtype_of,
};
use super::text::{capitalize, color_by_name, trim_for_reason};
use super::token_body;

/// Corta o prefixo "descend {n} — " de um parágrafo, se houver.
///
/// `text::strip_ability_word` (compile/text.rs, compartilhado por toda
/// família) só reconhece a palavra de habilidade sozinha — "descend" — e o
/// oráculo real nunca imprime isso sem o número de nível ("Descend 4",
/// "Descend 8"). Consertar ali afetaria todo reconhecedor que lê parágrafo;
/// aqui dentro corta-se só o suficiente para o corpo (sempre um "as long as"
/// por extenso, CR 702.171) chegar íntegro às regras de baixo. Falha
/// devolvendo o parágrafo inteiro, nunca pânico: "descend" sem o formato
/// exato continua caindo no motivo genérico de antes.
fn strip_descend_prefix(lower: &str) -> &str {
    let Some(rest) = lower.strip_prefix("descend ") else { return lower };
    let digits_len = rest.find(|c: char| !c.is_ascii_digit()).unwrap_or(rest.len());
    if digits_len == 0 {
        return lower;
    }
    rest[digits_len..].strip_prefix(" \u{2014} ").unwrap_or(lower)
}

pub(super) fn parse_static(lower: &str, original: &str) -> Parsed<Vec<Ability>> {
    // "Descend N — ..." (Duskmourn): o dígito impresso é só decoração da
    // palavra de habilidade, o corpo já diz "four or more"/"eight or more"
    // por extenso. `text::strip_ability_word` só apaga o prefixo quando o
    // cabeçalho é EXATAMENTE "descend" — "descend 4"/"descend 8" sobra e
    // derruba o parágrafo inteiro antes de qualquer regra daqui rodar.
    let lower = strip_descend_prefix(lower);
    // Texto que começa com gatilho não é estático. Sem esta guarda, um " get "
    // no meio de um gatilho não reconhecido faz o parser estático engasgar e
    // reportar um motivo que não tem nada a ver com o problema real.
    for prefix in ["when ", "whenever ", "at the beginning "] {
        if lower.starts_with(prefix) {
            return Err(Unsupported::new(format!("gatilho '{}'", trim_for_reason(lower))));
        }
    }
    // "As long as ..." precede as regras cruas porque ela recorta a condicao e
    // devolve o resto do paragrafo para as MESMAS regras. Deixada para depois,
    // nenhuma delas casaria: o pedaco de condicao gruda no sujeito ou no bonus.
    let conditioned = as_long_as(lower, original);
    if !conditioned.is_empty() {
        return Ok(conditioned);
    }
    // "During your turn, ..." / "During turns other than yours, ..." (CR
    // 500.9) precede as regras cruas pelo MESMO motivo de `as_long_as`: são
    // outro preâmbulo fixo para a mesma `Condition::IsYourTurn`, só que sem a
    // palavra "as long as" — deixado para depois, "during your turn" sobraria
    // no sujeito e derrubaria o parágrafo em `singular_pt_bonus`/`plural_pt_bonus`.
    let por_turno = during_turn(lower, original);
    if !por_turno.is_empty() {
        return Ok(por_turno);
    }
    // Bônus proporcional a marcador ("~ gets +1/+1 for each oil counter on
    // it") precede as regras cruas pelo mesmo motivo de `as_long_as`: o
    // léxico de `parse_whole_pt_bonus` exige a frase inteira ser só "+P/+T",
    // e "+1/+1 for each oil counter on it" sobraria e derrubaria o parágrafo
    // em `singular_pt_bonus`/`plural_pt_bonus` antes de chegar aqui.
    let por_marcador = pt_bonus_per_counter(lower, original);
    if !por_marcador.is_empty() {
        return Ok(por_marcador);
    }
    // "do tipo escolhido" precede as regras cruas pelo mesmo motivo que
    // "as long as": ela recorta o sintagma e devolve o resto do parágrafo para
    // as MESMAS regras. Deixada para depois, `parse_selector_phrase` receberia
    // "creatures you control of the chosen type" e reprovaria o substantivo.
    let escolhido = do_tipo_escolhido(lower, original);
    if !escolhido.is_empty() {
        return Ok(escolhido);
    }
    let e_do_tipo = e_o_tipo_escolhido(lower, original)?;
    if !e_do_tipo.is_empty() {
        return Ok(e_do_tipo);
    }
    // Conjuncao antes da tabela: quem le " and has " tem de ganhar de
    // `singular_pt_bonus`, senao ela fica com o " gets " e devolve so o bonus.
    let conjuncao = regras_de_conjuncao(lower, original)?;
    if !conjuncao.is_empty() {
        return Ok(conjuncao);
    }
    // Multiplicador de dano (CR 614) fora de `STATIC_RULES` pelo mesmo motivo
    // de `regras_de_conjuncao`: e frase inteira, casada por igualdade exata, e
    // nao compete com nenhuma das outras regras por prefixo ou conector.
    let multiplicador = damage_multiplier(lower, original)?;
    if !multiplicador.is_empty() {
        return Ok(multiplicador);
    }
    for &rule in registry::STATIC_RULES {
        let found = rule(lower, original)?;
        if !found.is_empty() {
            return Ok(found);
        }
    }
    Ok(Vec::new())
}

/// Regras que leem CONJUNCAO, tentadas antes de `STATIC_RULES`.
///
/// Ficam fora do `registry` de proposito: aquela tabela e o ponto de encontro
/// de todas as familias, e em 21/08/2026 cinco compiladores editam o modulo em
/// paralelo — uma linha nova ali e conflito garantido. A ordem que importa e a
/// mesma dos dois jeitos, porque quem chama esta funcao ja a chama primeiro.
fn regras_de_conjuncao(lower: &str, original: &str) -> Parsed<Vec<Ability>> {
    let com_palavra_chave = pt_bonus_com_palavra_chave(lower, original)?;
    if !com_palavra_chave.is_empty() {
        return Ok(com_palavra_chave);
    }
    let com_evasao = pt_bonus_com_restricao_de_bloqueio(lower, original)?;
    if !com_evasao.is_empty() {
        return Ok(com_evasao);
    }
    pt_bonus_com_restricao_de_combate(lower, original)
}

/// Monta a estática já com a condição e o texto, que são iguais em todas.
fn build(affects: Selector, modification: StaticMod, original: &str) -> Ability {
    Ability::Static(StaticAbility {
        condition: Condition::Always,
        affects,
        modification,
        text: original.to_string(),
    })
}

/// "Creatures you control get +1/+1." / "Other Elves you control get +1/+1."
pub(super) fn plural_pt_bonus(lower: &str, original: &str) -> Parsed<Vec<Ability>> {
    let Some((subject, bonus)) = lower.split_once(" get ") else {
        return Ok(Vec::new());
    };
    let Some((p, t)) = parse_whole_pt_bonus(bonus) else {
        return Ok(Vec::new());
    };
    let affects = parse_selector_phrase(subject)?;
    let modification = StaticMod::ModifyPT(Value::Const(p), Value::Const(t));
    Ok(vec![build(affects, modification, original)])
}

/// "~ gets +1/+0."
pub(super) fn singular_pt_bonus(lower: &str, original: &str) -> Parsed<Vec<Ability>> {
    let Some((subject, bonus)) = lower.split_once(" gets ") else {
        return Ok(Vec::new());
    };
    let Some((p, t)) = parse_whole_pt_bonus(bonus) else {
        return Ok(Vec::new());
    };
    let affects = parse_selector_phrase(subject)?;
    let modification = StaticMod::ModifyPT(Value::Const(p), Value::Const(t));
    Ok(vec![build(affects, modification, original)])
}

/// "Enchanted creature gets +2/+2 and has trample." / "Insects you control get
/// +1/+1 and have deathtouch."
///
/// DUAS habilidades de um paragrafo so: `ModifyPT` e camada 7c e
/// `GrantKeywords` e camada 6, e `engine/layers.rs` as aplica em separado
/// (`StaticMod::ModifyPT` e `StaticMod::GrantKeywords` sao ramos distintos do
/// mesmo `match`) — conferi antes de emitir. Ate 21/08/2026 nao havia regra
/// nenhuma para a conjuncao: `parse_whole_pt_bonus` exige UMA palavra, entao
/// "+1/+1 and has trample" nao era bonus, `grant_keywords` tentava ler
/// "enchanted creature gets +1/+1" como sujeito, e a CARTA INTEIRA caia.
pub(super) fn pt_bonus_com_palavra_chave(lower: &str, original: &str) -> Parsed<Vec<Ability>> {
    // O oraculo concorda o verbo com o sujeito: singular "gets ... and has",
    // plural "get ... and have". Misturar os pares aceitaria texto que a carta
    // nao imprime, e nao ha carta nenhuma a ganhar com isso.
    for (verbo, conector) in [(" gets ", " and has "), (" get ", " and have ")] {
        let Some((subject, tail)) = lower.split_once(verbo) else { continue };
        let Some((bonus, granted)) = tail.split_once(conector) else { continue };
        let Some((p, t)) = parse_whole_pt_bonus(bonus) else { continue };
        // Tudo-ou-nada: palavra-chave nao reconhecida derruba o paragrafo
        // inteiro. Devolver so o bonus imprimiria outra carta — criatura com
        // +2/+2 e sem atropelar —, e teste de cobertura nenhum pega isso.
        let Some(kws) = parse_keyword_line(granted.trim()) else { continue };
        let affects = parse_selector_phrase(subject)?;
        // Ordem = ordem do texto impresso: e o que a UI e o log da partida
        // mostram.
        return Ok(vec![
            build(
                affects.clone(),
                StaticMod::ModifyPT(Value::Const(p), Value::Const(t)),
                original,
            ),
            build(affects, StaticMod::GrantKeywords(kws), original),
        ]);
    }
    Ok(Vec::new())
}

/// "Enchanted creature gets +1/+0 and can't be blocked." / "... and can't be
/// blocked except by creatures with flying." / "... and can't be blocked by
/// creatures with flying."
///
/// TERCEIRA modificação da mesma família de `pt_bonus_com_palavra_chave`:
/// `ModifyPT` (camada 7c) e `CantBeBlocked`/`CantBeBlockedExceptBy` (evasão
/// estática, CR 509.1b) são ramos distintos do `match` de
/// `engine/layers.rs::apply` — conferi antes de emitir. Reaproveita
/// `block_restriction_filter` de [`cant_be_blocked`]: mesmo léxico de "by
/// X"/"except by X" (cor, subtipo, palavra-chave do bloqueador), e duplicá-lo
/// aqui criaria duas fontes livres para divergir.
///
/// "can't be blocked by more than one creature" (Meltstrider's Resolve,
/// Wolfrider's Saddle) fica de fora de propósito: é restrição de QUANTIDADE
/// de bloqueadores, não de QUEM pode bloquear, e `CantBeBlockedExceptBy` só
/// modela a segunda — `block_restriction_filter` recusa a frase sozinho
/// ("more than one creature" não é sintagma de cor/subtipo/palavra-chave), e
/// por isso a devolução aqui é vazia, não forçada.
pub(super) fn pt_bonus_com_restricao_de_bloqueio(lower: &str, original: &str) -> Parsed<Vec<Ability>> {
    for verbo in [" gets ", " get "] {
        let Some((subject, tail)) = lower.split_once(verbo) else { continue };
        let Some((bonus, rest)) = tail.split_once(" and can't be blocked") else { continue };
        let Some((p, t)) = parse_whole_pt_bonus(bonus) else { continue };
        let evasion = if rest.is_empty() {
            StaticMod::CantBeBlocked
        } else if let Some(tail) = rest.strip_prefix(" except by ") {
            match block_restriction_filter(tail) {
                Some(f) => StaticMod::CantBeBlockedExceptBy(f),
                None => continue,
            }
        } else if let Some(tail) = rest.strip_prefix(" by ") {
            match block_restriction_filter(tail) {
                Some(f) => StaticMod::CantBeBlockedExceptBy(Filter::Not(Box::new(f))),
                None => continue,
            }
        } else {
            continue;
        };
        let affects = parse_selector_phrase(subject)?;
        return Ok(vec![
            build(affects.clone(), StaticMod::ModifyPT(Value::Const(p), Value::Const(t)), original),
            build(affects, evasion, original),
        ]);
    }
    Ok(Vec::new())
}

/// "Enchanted creature gets +2/+1 and can't block." / "Equipped creature gets
/// +2/+2 and can't attack."
///
/// QUARTA modificação da mesma família: `CantBlock`/`CantAttack` (CR
/// 508.1a/508.1b) são restrições BOOLEANAS puras, sem qualificador algum —
/// diferente de `CantBeBlockedExceptBy`, o motor não tem "can't attack except
/// X" nem "can't attack alone", então só a forma sem cauda nenhuma casa. Por
/// isso o corte é por SUFIXO exato: "can't attack alone" (Sightless Brawler)
/// ou "can't attack you or planeswalkers you control" (o ciclo Vow of ...)
/// sobram depois do sufixo e derrubam o parágrafo, em vez de imprimir uma
/// restrição mais ampla do que o oráculo promete.
pub(super) fn pt_bonus_com_restricao_de_combate(lower: &str, original: &str) -> Parsed<Vec<Ability>> {
    for verbo in [" gets ", " get "] {
        let Some((subject, tail)) = lower.split_once(verbo) else { continue };
        for (sufixo, modo) in [
            (" and can't block", StaticMod::CantBlock),
            (" and can't attack", StaticMod::CantAttack),
        ] {
            let Some(bonus) = tail.strip_suffix(sufixo) else { continue };
            let Some((p, t)) = parse_whole_pt_bonus(bonus) else { continue };
            let affects = parse_selector_phrase(subject)?;
            return Ok(vec![
                build(affects.clone(), StaticMod::ModifyPT(Value::Const(p), Value::Const(t)), original),
                build(affects, modo, original),
            ]);
        }
    }
    Ok(Vec::new())
}

/// "Creatures you control have flying."
pub(super) fn grant_keywords(lower: &str, original: &str) -> Parsed<Vec<Ability>> {
    for connector in [" have ", " has "] {
        if let Some((subject, granted)) = lower.split_once(connector) {
            // "X gets +1/+0 for each Y and has Z": o que vem antes do "has" é um
            // bônus com sujeito, não um sujeito. As regras de bônus (que leem a
            // conjunção inteira) é que decidem; ler "equipped creature gets
            // +1/+0 for each Gate you control and" como sujeito jogava fora o bônus.
            if subject.contains(" gets ") || subject.contains(" get ") {
                continue;
            }
            if let Some(kws) = parse_keyword_line(granted.trim()) {
                let affects = parse_selector_phrase(subject)?;
                return Ok(vec![build(affects, StaticMod::GrantKeywords(kws), original)]);
            }
        }
    }
    Ok(Vec::new())
}

/// "Enchanted creature has "<ability>"." / "Enchanted permanent has
/// "<ability>"." / "Enchanted land has "<ability>"." / "Equipped creature has
/// "<ability>"." (CR 613.6, rodada 17) — concede a habilidade CITADA inteira,
/// não só palavra-chave: [`grant_keywords`] (acima) cobre a citação que é
/// LISTA de palavra-chave; esta cobre a citação que é parágrafo de permanente
/// de verdade (estática, ativada, disparada, substituição). As duas nunca
/// disputam a mesma carta: `parse_keyword_line` reprova qualquer citação que
/// tenha dois-pontos ou vírgula de gatilho, e é sempre a primeira a tentar
/// (ordem em `STATIC_RULES`).
///
/// Restrita à forma EXATA "enchanted creature/permanent/land"/"equipped
/// creature" — a mesma lista fechada de sujeito que [`grant_keywords`] aceita
/// sem passar por `parse_selector_phrase` — porque é a única forma que
/// `Game::abilities_of` (engine/mod.rs) reconhece ESTRUTURALMENTE, olhando
/// `attached_to` direto, sem reentrar no avaliador geral de seletor. "Creatures
/// you control have "<ability>"" (Anthem) fica de fora de propósito: exigiria
/// avaliar seletor de verdade, e isso arrisca reentrar em `characteristics()`
/// a partir de dentro do próprio `collect_static_mods` — ver o mapa no
/// relatório da rodada 17. Citação que compila para mais de UMA habilidade
/// também fica de fora: `StaticMod::GrantAbility` carrega uma só.
pub(super) fn grant_ability_citation(lower: &str, original: &str) -> Parsed<Vec<Ability>> {
    for connector in [" has ", " have "] {
        let Some((subject, tail)) = lower.split_once(connector) else { continue };
        if !matches!(
            subject,
            "enchanted creature" | "enchanted permanent" | "enchanted land" | "equipped creature"
        ) {
            continue;
        }
        let Some(Ok(mut abilities)) = token_body::parse_granted_ability(tail) else {
            continue;
        };
        if abilities.len() != 1 {
            continue;
        }
        let ability = abilities.remove(0);
        let affects = Selector::battlefield(Filter::AttachedHost);
        return Ok(vec![build(affects, StaticMod::GrantAbility(Box::new(ability)), original)]);
    }
    Ok(Vec::new())
}

/// "~ has base power and toughness 9/10." / "Other creatures have base power
/// and toughness 2/2." / "Enchanted creature has base power and toughness
/// 9/10 and has indestructible." / "Creatures you control have base power
/// and toughness 6/6 and are Oozes in addition to their other types."
///
/// Camada 7b (CR 613.4c) — `StaticMod::SetPT` já é lido por
/// `engine/layers.rs` (ver `ModKind::SetPT` e a nota sobre timestamp menor
/// que 7a/7b vs. bônus de 7c); faltava só o parser: até 28/08/2026 nenhuma
/// regra emitia a variante, e um teste deste módulo a RECUSAVA de propósito
/// enquanto isso era verdade ("has base power and toughness 4/4" caía na
/// conjunção de bônus). A cauda pode terminar ali mesmo (P/T fixo isolado) ou
/// seguir com UMA conjunção — palavra-chave (mesmo léxico de
/// `pt_bonus_com_palavra_chave`) ou tipo/subtipo nomeado "in addition to
/// its/their other types" (generalização de [`e_o_tipo_escolhido`] para um
/// tipo que a própria frase nomeia, não o sentinela de tipo escolhido).
pub(super) fn set_pt(lower: &str, original: &str) -> Parsed<Vec<Ability>> {
    let Some((subject, tail)) = lower
        .split_once(" has base power and toughness ")
        .or_else(|| lower.split_once(" have base power and toughness "))
    else {
        return Ok(Vec::new());
    };
    // Guarda contra o mesmo risco de `pt_bonus_per_selector` com sujeito
    // sujo: um parágrafo malformado como "enchanted creature gets +1/+1 and
    // has base power and toughness 4/4" (uma conjunção de bônus com uma
    // palavra-chave que o IR não tem) também contém a frase-gatilho, e sem
    // esta guarda `subject` viraria "enchanted creature gets +1/+1 and" —
    // que `parse_selector_phrase` aceitaria por só checar o PREFIXO
    // "enchanted ", produzindo `AttachedHost` para um sujeito que não é
    // nenhum sintagma real. Sujeito de verdade nunca tem outro verbo dentro.
    if subject.contains(" gets ") || subject.contains(" get ") || subject.contains(" and ") {
        return Ok(Vec::new());
    }
    let Some((p, t, rest)) = base_pt_and_rest(tail) else { return Ok(Vec::new()) };
    let affects = parse_selector_phrase(subject)?;
    let set = build(affects.clone(), StaticMod::SetPT(Value::Const(p), Value::Const(t)), original);
    if rest.is_empty() {
        return Ok(vec![set]);
    }
    if let Some(granted) = rest.strip_prefix("and has ").or_else(|| rest.strip_prefix("and have ")) {
        // Tudo-ou-nada, mesma disciplina de `pt_bonus_com_palavra_chave`:
        // palavra-chave que o IR não tem derruba o parágrafo inteiro, em vez
        // de imprimir uma criatura fixa em P/T e sem a habilidade extra.
        return Ok(match parse_keyword_line(granted.trim()) {
            Some(kws) => vec![set, build(affects, StaticMod::GrantKeywords(kws), original)],
            None => Vec::new(),
        });
    }
    if let Some(type_phrase) = rest.strip_prefix("and are ").or_else(|| rest.strip_prefix("and is ")) {
        return Ok(match added_type_phrase(type_phrase.trim()) {
            Some(types) => vec![set, build(affects, StaticMod::AddTypes(types), original)],
            None => Vec::new(),
        });
    }
    Ok(Vec::new())
}

/// Extrai o token "P/T" no início da cauda e devolve o que sobra, já sem
/// espaço nas pontas. "9/10 and has indestructible" -> (9, 10, "and has
/// indestructible"); "0/2" -> (0, 2, "").
fn base_pt_and_rest(tail: &str) -> Option<(i32, i32, &str)> {
    let tail = tail.trim();
    let (token, rest) = tail.split_once(' ').unwrap_or((tail, ""));
    let (p, t) = token.split_once('/')?;
    Some((signed(p)?, signed(t)?, rest.trim()))
}

/// "Bears in addition to their other types." / "an artifact in addition to
/// its other types." / "a Phyrexian creature in addition to its other
/// types." -> `TypeLine` para `StaticMod::AddTypes` (camada 4, CR 613.1d).
///
/// Generaliza [`e_o_tipo_escolhido`]: aquele só reconhece o sentinela "the
/// chosen type", este lê o tipo/subtipo que a PRÓPRIA frase nomeia. Palavra
/// fora do vocabulário fechado de `spell_card_type`/`subtype_of` recusa a
/// frase inteira — um tipo inventado imprimiria uma carta diferente da que o
/// oráculo diz.
fn added_type_phrase(phrase: &str) -> Option<TypeLine> {
    let phrase = phrase
        .strip_suffix(" in addition to its other types")
        .or_else(|| phrase.strip_suffix(" in addition to their other types"))?;
    let mut types = TypeLine::default();
    for word in phrase.split_whitespace() {
        if matches!(word, "a" | "an") {
            continue;
        }
        if let Some(t) = spell_card_type(word) {
            types.types.push(t);
            continue;
        }
        let sub = subtype_of(word)?;
        types.subtypes.push(sub);
    }
    if types.types.is_empty() && types.subtypes.is_empty() {
        return None;
    }
    Some(types)
}

pub(super) fn cant_block(lower: &str, original: &str) -> Parsed<Vec<Ability>> {
    if lower != "~ can't block" {
        return Ok(Vec::new());
    }
    let affects = Selector::battlefield(Filter::IsSelf);
    Ok(vec![build(affects, StaticMod::CantBlock, original)])
}

pub(super) fn cant_attack(lower: &str, original: &str) -> Parsed<Vec<Ability>> {
    if lower != "~ can't attack" {
        return Ok(Vec::new());
    }
    let affects = Selector::battlefield(Filter::IsSelf);
    Ok(vec![build(affects, StaticMod::CantAttack, original)])
}

/// "Enchanted creature doesn't untap during its controller's untap step." /
/// "Enchanted permanent doesn't untap during its controller's untap step." /
/// "Equipped creature doesn't untap during its controller's untap step." /
/// "~ doesn't untap during your untap step." (Grim Monolith, Mana Vault,
/// Nettle Sentinel e outros 34 — a fonte fala de SI MESMA, não de um
/// hospedeiro.)
///
/// CR 502-family, forma INCONDICIONAL e PERMANENTE, casada por SUFIXO exato —
/// duas variantes de possessivo, cada uma restrita ao sujeito onde ela é
/// FIEL ao oráculo:
///
/// - "its controller's untap step": qualquer sujeito que
///   [`parse_selector_phrase`] resolva (`~`, "enchanted creature", "equipped
///   creature", ...). "its" aqui é sempre o controlador de QUEM A HABILIDADE
///   AFETA, não importa onde a habilidade mora.
/// - "your untap step": só quando o sujeito é `~` (a própria fonte, `SELF_PHRASE`).
///   Nesse caso "your" (CR 108.6 — pronome de segunda pessoa = controlador da
///   habilidade) e "its controller's" (controlador do afetado) são o MESMO
///   jogador por construção: a habilidade mora no objeto e afeta o próprio
///   objeto, então não há dois controladores possíveis para divergir — mesmo
///   que o permanente troque de controlador no meio do jogo, a checagem em
///   `engine/turn.rs::untap_permanent` já lê `does_not_untap` do lado de quem
///   está desvirando, que É o afetado. Para "enchanted creature"/"equipped
///   creature" os dois controladores PODEM divergir (Aura/Equipment presos a
///   permanente de outro dono) — por isso a restrição ao sujeito `~` aqui é
///   dura, não estilística: aceitar "enchanted creature ... your untap step"
///   imprimiria a checagem no jogador errado sempre que a Aura mudasse de
///   controle sem o hospedeiro (nenhuma carta real escreve essa frase, mas se
///   escrevesse, seria bug de fidelidade silencioso). Não há teste de recusa
///   com este texto exato porque nenhuma carta real o escreve — a guarda é
///   travada por `does_not_untap_tests::recusa_sujeito_que_nao_e_a_propria_fonte_com_your`
///   (`parse_static` direto), não por `compile_card`.
/// - "doesn't untap ... during its controller's/your NEXT untap step" (efeito
///   de UMA vez, CR 611/603, não CR 604.3 — estática permanente) não sobra
///   depois do `strip_suffix`: o "next" fica no meio e derruba o parágrafo
///   inteiro AQUI. Isso não bloqueia a carta — é uma família **diferente**,
///   já com motor e parser completos desde antes desta rodada
///   (`effect_object::freeze`/`Effect::Freeze`/`Characteristics::frozen`, ver
///   `compile/tests.rs::next_untap_step_ja_e_efeito_de_uma_vez_executado_pelo_motor`).
/// - "doesn't untap ... if X"/"... unless X" (condicional, ex.: marcador de
///   depleção, Cocoon, Bombur) também não sobra depois do `strip_suffix` — o
///   "if ..."/"unless ..." fica no fim e derruba o parágrafo. Esta forma
///   condicional (diferente de `as_long_as`/`during_turn`, que são PREÂMBULO,
///   não sufixo) fica de fora de propósito nesta rodada: o IR não tem
///   condição à DIREITA de uma estática, só à esquerda.
///
/// `StaticMod::DoesNotUntap` só existia do lado da execução —
/// `engine/turn.rs::untap_permanent` já lê `Characteristics::does_not_untap`
/// e `engine/layers.rs::ModKind::DoesNotUntap` já converte — sem variante de
/// autoria nenhuma para o compilador emitir. Ver
/// `docs/taxonomia/metade-do-motor-ja-existe.md`.
///
/// Medido no catálogo (29/08/2026): 37 cartas com o sufixo "your untap step"
/// exato e sujeito `~`, todas sem condição — `data/catalog.db`,
/// `oracle_text LIKE '%doesn''t untap during your untap step%'` filtrado ao
/// parágrafo terminando exatamente em "~ doesn't untap during your untap
/// step.".
pub(super) fn does_not_untap(lower: &str, original: &str) -> Parsed<Vec<Ability>> {
    if let Some(subject) = lower.strip_suffix(" doesn't untap during its controller's untap step")
    {
        let affects = parse_selector_phrase(subject)?;
        return Ok(vec![build(affects, StaticMod::DoesNotUntap, original)]);
    }
    if let Some(subject) = lower.strip_suffix(" doesn't untap during your untap step") {
        // Só a própria fonte: ver o comentário acima sobre por que
        // "enchanted creature"/"equipped creature" não podem entrar aqui.
        if subject != SELF_PHRASE {
            return Ok(Vec::new());
        }
        let affects = parse_selector_phrase(subject)?;
        return Ok(vec![build(affects, StaticMod::DoesNotUntap, original)]);
    }
    Ok(Vec::new())
}

#[cfg(test)]
mod does_not_untap_tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]
    use super::*;

    fn compile(par: &str) -> StaticAbility {
        match parse_static(par, par).as_deref() {
            Ok([Ability::Static(a)]) => a.clone(),
            other => panic!("não compilou como estática única: {other:?}"),
        }
    }

    fn recusa(par: &str) {
        assert!(
            parse_static(par, par).map_or(true, |found| found.is_empty()),
            "compilou o que o motor não executa, ou compilou no jogador errado: {par}"
        );
    }

    /// A forma que o catálogo já cobria continua valendo depois da mudança:
    /// prova que a nova ramificação de "your untap step" não engoliu a de
    /// "its controller's untap step" nem mudou seu resultado.
    #[test]
    fn its_controllers_untap_step_continua_igual() {
        let a = compile("enchanted creature doesn't untap during its controller's untap step");
        assert_eq!(a.modification, StaticMod::DoesNotUntap);
        assert_eq!(a.affects, Selector::battlefield(Filter::AttachedHost));
    }

    /// A forma nova: fonte que fala de SI MESMA. "your" e "its controller's"
    /// são o mesmo jogador aqui porque não há dois objetos na frase — só a
    /// fonte, que afeta a si mesma.
    #[test]
    fn fonte_fala_de_si_mesma_com_your() {
        let a = compile("~ doesn't untap during your untap step");
        assert_eq!(a.modification, StaticMod::DoesNotUntap);
        assert_eq!(a.affects, Selector::battlefield(Filter::IsSelf));
    }

    /// A GUARDA: "enchanted creature ... your untap step" não é sintaxe real
    /// de nenhuma carta impressa (Cocoon e o resto da família escrevem "its
    /// controller's", nunca "your" com sujeito diferente de si mesma) — mas
    /// SE existisse, aceitar aqui checaria o controlador ERRADO sempre que a
    /// Aura/Equipment estivesse sob controle diferente do hospedeiro. Este
    /// teste existe para travar essa recusa contra um regressor futuro que
    /// generalize demais o sufixo "your untap step" para qualquer sujeito.
    #[test]
    fn recusa_sujeito_que_nao_e_a_propria_fonte_com_your() {
        recusa("enchanted creature doesn't untap during your untap step");
        recusa("equipped creature doesn't untap during your untap step");
    }

    /// "next untap step" (efeito de UMA vez, CR 611/603) não pode virar
    /// estática permanente — ver o endereço completo no comentário de
    /// `does_not_untap` e o teste pela porta da frente em
    /// `compile/tests.rs::next_untap_step_e_efeito_de_uma_vez_nao_estatica_permanente`.
    #[test]
    fn recusa_next_untap_step() {
        recusa("~ doesn't untap during its controller's next untap step");
        recusa("~ doesn't untap during your next untap step");
    }

    /// Condicional ("if X"/"unless X" depois do passo de desvirar) também não
    /// é esta forma — o motor não tem "if" à direita para estática, só
    /// `as_long_as`/`during_turn` como preâmbulo. Fora de escopo desta
    /// costura; documentado aqui para não regredir por acidente.
    #[test]
    fn recusa_condicional_depois_do_passo() {
        recusa("~ doesn't untap during your untap step if it has a depletion counter on it");
    }
}

/// "~ can't be blocked." / "~ can't be blocked by X." / "~ can't be blocked
/// except by X." — CR 509.1b, evasão estática impressa na própria criatura.
///
/// As duas últimas formas só mudam a polaridade do MESMO filtro: "by X" fecha
/// a porta pra quem casa com X (`Not(X)`), "except by X" abre exclusivamente
/// pra quem casa (`X` direto). O motor já lê as duas variantes de `StaticMod`
/// — ver o comentário em `card.rs` sobre por que `CantBeBlocked` (a forma
/// absoluta) não é açúcar de `CantBeBlockedExceptBy(Not(Any))`.
///
/// 24/08/2026 — medido no catálogo: motor com 20 ocorrências de
/// `CantBeBlocked` e parser com ZERO regra pra frase nenhuma da família antes
/// desta função. Bloqueio#1 de 32 cartas de uma frase.
pub(super) fn cant_be_blocked(lower: &str, original: &str) -> Parsed<Vec<Ability>> {
    let affects = Selector::battlefield(Filter::IsSelf);
    if lower == "~ can't be blocked" {
        return Ok(vec![build(affects, StaticMod::CantBeBlocked, original)]);
    }
    if let Some(tail) = lower.strip_prefix("~ can't be blocked except by ") {
        return Ok(match block_restriction_filter(tail) {
            Some(f) => vec![build(affects, StaticMod::CantBeBlockedExceptBy(f), original)],
            None => Vec::new(),
        });
    }
    if let Some(tail) = lower.strip_prefix("~ can't be blocked by ") {
        return Ok(match block_restriction_filter(tail) {
            Some(f) => vec![build(
                affects,
                StaticMod::CantBeBlockedExceptBy(Filter::Not(Box::new(f))),
                original,
            )],
            None => Vec::new(),
        });
    }
    Ok(Vec::new())
}

/// "Slivers can't be blocked except by Slivers." / "Creatures you control
/// can't be blocked except by Walls." — a mesma evasão de [`cant_be_blocked`],
/// mas dada a um GRUPO em vez de à própria fonte.
///
/// Não precisa de IR novo: `StaticMod::CantBeBlockedExceptBy` já é aplicado pelo
/// sistema de camadas a qualquer permanente que `affects` selecione, e é por
/// `affects` que o grupo entra. Só vale quando o sujeito vira um `Selector`
/// inteiro (`parse_selector_phrase` recusa o que sobra) e o sufixo é o filtro de
/// bloqueador que `block_restriction_filter` já lê; a forma absoluta ("can't be
/// blocked" sem "by") fica de fora de propósito, porque nenhuma carta do
/// catálogo a usa em grupo sem condição junto ("as long as ..."), e uma
/// condição ignorada em silêncio faria o grupo inteiro evadir sempre.
pub(super) fn group_cant_be_blocked(lower: &str, original: &str) -> Parsed<Vec<Ability>> {
    let Some((subject, tail)) = lower.split_once(" can't be blocked") else {
        return Ok(Vec::new());
    };
    if subject.starts_with('~') || subject.contains(" with ") || subject.contains("enchanted") {
        return Ok(Vec::new());
    }
    let restriction = if let Some(by) = tail.strip_prefix(" except by ") {
        block_restriction_filter(by).map(StaticMod::CantBeBlockedExceptBy)
    } else if let Some(by) = tail.strip_prefix(" by ") {
        block_restriction_filter(by).map(|f| StaticMod::CantBeBlockedExceptBy(Filter::Not(Box::new(f))))
    } else {
        None
    };
    let (Some(restriction), Ok(affects)) = (restriction, parse_selector_phrase(subject)) else {
        return Ok(Vec::new());
    };
    Ok(vec![build(affects, restriction, original)])
}

/// Sintagma depois de "by"/"except by": cor, subtipo, tipo, marcador de
/// poder, palavra-chave, ou "and/or"/" or " entre eles.
///
/// Vocabulário PRÓPRIO, não `parse_filter_phrase`: aquela família resolve
/// " with " antes de " and/or "/" or ", e "Walls and/or creatures with
/// flying" sairia como `(Wall or Creature) and Flying` — Walls que também
/// precisam de voar não existem, e a carta bloquearia MENOS do que o oráculo
/// diz (regressão silenciosa, não erro de compilação). Aqui o conectivo mais
/// externo é sempre "and/or"/" or " entre substantivos, nunca o qualificador
/// de dentro de um "with" só.
fn block_restriction_filter(tail: &str) -> Option<Filter> {
    let tail = tail.trim();
    // "creatures with flying or reach": o "or" é do qualificador de UM
    // substantivo só ("with ..."), não separa dois substantivos — por isso
    // não entra na divisão de baixo.
    if !tail.starts_with("creatures with ") {
        for sep in [" and/or ", " or "] {
            let Some((a, b)) = tail.split_once(sep) else { continue };
            let fb = block_restriction_leaf(b)?;
            // "black and/or red creatures": "black" sozinho não é sintagma —
            // empresta o substantivo "creatures" que só a segunda parcela diz.
            let fa = block_restriction_leaf(a)
                .or_else(|| block_restriction_leaf(&format!("{a} creatures")))?;
            return Some(Filter::Or(vec![fa, fb]));
        }
    }
    block_restriction_leaf(tail)
}

fn block_restriction_leaf(tail: &str) -> Option<Filter> {
    let tail = tail.trim();
    if let Some(rest) = tail.strip_prefix("creatures with ") {
        return block_creature_qualifier(rest);
    }
    if tail == "creature tokens" {
        return Some(Filter::Token);
    }
    if let Some(color_word) = tail.strip_suffix(" creatures") {
        if color_word == "artifact" {
            return Some(Filter::HasType(CardType::Artifact));
        }
        return color_by_name(color_word).map(Filter::HasColor);
    }
    subtype_of(tail).map(Filter::HasSubtype)
}

/// Cauda de "creatures with ...": poder/resistência ("power 2 or less"),
/// palavra-chave simples ("defender"), ou disjunção de palavra-chave
/// ("flying or reach"). Checa poder/resistência ANTES de dividir por " or ",
/// senão "power 2 or less" partiria em "power 2" e "less" pela própria
/// palavra "or" do qualificador de comparação.
fn block_creature_qualifier(rest: &str) -> Option<Filter> {
    if let Some(found) = qualifier_power_or_toughness(rest) {
        return found.ok();
    }
    if let Some((a, b)) = rest.split_once(" or ") {
        return Some(Filter::Or(vec![
            qualifier_keyword(a)?.ok()?,
            qualifier_keyword(b)?.ok()?,
        ]));
    }
    qualifier_keyword(rest).and_then(|r| r.ok())
}

// ---------------------------------------------------------------------------
// Prevenção total e contínua (CR 615)
// ---------------------------------------------------------------------------

/// "Prevent all damage that would be dealt to X." / "Prevent all combat
/// damage that would be dealt to X." / "Prevent all noncombat damage that
/// would be dealt to X."
///
/// Sabor "(a)" da família PREVENÇÃO DE DANO — escudo TOTAL e CONTÍNUO, o
/// único que o motor sabe executar hoje (`StaticMod::PreventAllDamage` já
/// existia, sem regra de parser nenhuma que o emitisse — zero cartas o
/// usavam; ver `engine/damage.rs::prevention_reason`). `PreventCombatDamage`
/// e `PreventNoncombatDamage` são novos, para respeitar o escopo de dano que
/// `DamageKindScope` já modela no multiplicador (CR 614) — "prevent all
/// COMBAT damage" não pode barrar dano de mágica.
///
/// Só a forma SEM fonte e SEM "this turn" cai aqui: `rest` vira o sujeito
/// inteiro que sobra depois do prefixo, e qualquer sobra depois dele (" by
/// artifact sources", " this turn") faz `parse_selector_phrase` reprovar o
/// parágrafo — o que é o comportamento certo, porque:
///   - "by <fonte>" pede um filtro de FONTE que a característica-booleana do
///     alvo não carrega (ela é lida de quem RECEBE o dano, não sabe nada de
///     quem o causou) — precisaria virar campo do `StaticMod`/`Characteristics`
///     e de checagem em `prevention_reason` contra `damage.source`/`colors`.
///   - "this turn" pede um efeito CONTÍNUO TEMPORÁRIO criado pela resolução
///     de uma mágica (a maioria destas frases é Fog/Darkness/Divine Light —
///     instante ou feitiço, não permanente com estática), e o motor hoje só
///     tem `StaticAbility` (dura enquanto o permanente durar) e
///     `game.state.continuous` para efeito TRAVADO na resolução — nenhum dos
///     dois representa "vale só até o fim deste turno, mas foi criado por uma
///     mágica, não por uma característica impressa de permanente".
///     As duas lacunas acima são o mapa exato do que falta para destravar o
///     resto da família (sabores (b)/(c) do briefing têm a mesma lacuna de
///     fonte, mais o estado que decrementa).
pub(super) fn prevent_damage(lower: &str, original: &str) -> Parsed<Vec<Ability>> {
    let (scope, rest) = if let Some(r) =
        lower.strip_prefix("prevent all combat damage that would be dealt to ")
    {
        (DamageKindScope::Combat, r)
    } else if let Some(r) =
        lower.strip_prefix("prevent all noncombat damage that would be dealt to ")
    {
        (DamageKindScope::Noncombat, r)
    } else if let Some(r) = lower.strip_prefix("prevent all damage that would be dealt to ") {
        (DamageKindScope::All, r)
    } else {
        return Ok(Vec::new());
    };
    let affects = parse_selector_phrase(rest)?;
    let modification = match scope {
        DamageKindScope::Combat => StaticMod::PreventCombatDamage,
        DamageKindScope::Noncombat => StaticMod::PreventNoncombatDamage,
        DamageKindScope::All => StaticMod::PreventAllDamage,
    };
    Ok(vec![build(affects, modification, original)])
}

// ---------------------------------------------------------------------------
// Multiplicador de dano (CR 614)
// ---------------------------------------------------------------------------

/// "If a source [you control] would deal [noncombat] damage to X, it deals
/// double/triple that damage [to X] instead" — a família inteira do CR 614
/// (Furnace of Rath, Angrath's Marauders, Fiery Emancipation, Twinflame
/// Tyrant, Solphim, Gratuitous Violence, Calamity Bearer, Fiendish Duo,
/// Goldnight Castigator, Charging Tuskodon, City on Fire, Dictate of the Twin
/// Gods).
///
/// O motor já lê `ir::DamageMultiplier` dentro do funil único de dano
/// (`engine/damage.rs::multiply`, chamado de `deal`); esta função é só o lado
/// que faltava — o parser nunca emitia a construção.
///
/// Casamento por FRASE INTEIRA e literal, uma entrada por variante conferida
/// no catálogo real (`data/catalog.db`, 24/08/2026), e não por template
/// solto: a família varia fonte, alvo E tipo de dano ao mesmo tempo — um
/// template genérico que misturasse essas três dimensões por regex de
/// pedaços erraria caladamente sempre que elas não combinassem na mesma
/// frase (ex.: ler "an opponent" de uma frase e "damage to that permanent or
/// player" de outra faria Fiendish Duo, que não fala de permanente nenhum,
/// dobrar dano em objeto).
///
/// `factor: 0`/`1` não aparece aqui porque nenhuma frase real pede isso —
/// ver o comentário de `ir::DamageMultiplier` sobre por que o motor trata
/// esses valores como neutros de qualquer forma.
pub(super) fn damage_multiplier(lower: &str, _original: &str) -> Parsed<Vec<Ability>> {
    let spec = match lower {
        // Furnace of Rath / Dictate of the Twin Gods (segunda linha): "uma
        // fonte", sem dono, dobra dano a QUALQUER permanente ou jogador.
        "if a source would deal damage to a permanent or player, it deals double that damage to that permanent or player instead" => {
            multiplier(2, Filter::Any, Some(Filter::Any), Some(PlayerRef::Each), DamageKindScope::All)
        }
        // Angrath's Marauders: só fontes do controlador.
        "if a source you control would deal damage to a permanent or player, it deals double that damage to that permanent or player instead" => {
            multiplier(2, Filter::ControlledBy(PlayerRef::You), Some(Filter::Any), Some(PlayerRef::Each), DamageKindScope::All)
        }
        // Fiery Emancipation: mesmo recorte, triplo em vez de dobro.
        "if a source you control would deal damage to a permanent or player, it deals triple that damage to that permanent or player instead" => {
            multiplier(3, Filter::ControlledBy(PlayerRef::You), Some(Filter::Any), Some(PlayerRef::Each), DamageKindScope::All)
        }
        // City on Fire: mesmo recorte de Fiery Emancipation, sem repetir "to
        // that permanent or player" no final.
        "if a source you control would deal damage to a permanent or player, it deals triple that damage instead" => {
            multiplier(3, Filter::ControlledBy(PlayerRef::You), Some(Filter::Any), Some(PlayerRef::Each), DamageKindScope::All)
        }
        // Twinflame Tyrant: só fontes do controlador, e só na direção do
        // oponente — nem o próprio controlador, nem os permanentes dele.
        "if a source you control would deal damage to an opponent or a permanent an opponent controls, it deals double that damage instead" => {
            multiplier(2, Filter::ControlledBy(PlayerRef::You), Some(Filter::ControlledBy(PlayerRef::Opponents)), Some(PlayerRef::Opponents), DamageKindScope::All)
        }
        // Solphim, Mayhem Dominus (primeira linha): igual a Twinflame Tyrant,
        // mas só dano que NÃO seja de combate — ver o doc de
        // `ir::DamageKindScope` sobre por que confundir os dois dobraria o
        // combate que a carta não dobra.
        "if a source you control would deal noncombat damage to an opponent or a permanent an opponent controls, it deals double that damage to that player or permanent instead" => {
            multiplier(2, Filter::ControlledBy(PlayerRef::You), Some(Filter::ControlledBy(PlayerRef::Opponents)), Some(PlayerRef::Opponents), DamageKindScope::Noncombat)
        }
        // Gratuitous Violence: só CRIATURAS do controlador, não qualquer
        // fonte — um artefato ou uma mágica do mesmo jogador não conta.
        "if a creature you control would deal damage to a permanent or player, it deals double that damage instead" => {
            multiplier(2, Filter::all([Filter::creature(), Filter::ControlledBy(PlayerRef::You)]), Some(Filter::Any), Some(PlayerRef::Each), DamageKindScope::All)
        }
        // Calamity Bearer: só fontes Gigante do controlador.
        "if a giant source you control would deal damage to a permanent or player, it deals double that damage to that permanent or player instead" => {
            multiplier(2, Filter::all([Filter::HasSubtype("Giant".to_string()), Filter::ControlledBy(PlayerRef::You)]), Some(Filter::Any), Some(PlayerRef::Each), DamageKindScope::All)
        }
        // Fiendish Duo: só fala de JOGADOR ("an opponent"), nenhum
        // permanente — por isso `affected_objects: None`, e não `Any`.
        "if a source would deal damage to an opponent, it deals double that damage to that player instead" => {
            multiplier(2, Filter::Any, None, Some(PlayerRef::Opponents), DamageKindScope::All)
        }
        // Goldnight Castigator, primeira linha: só o dano que vem NA DIREÇÃO
        // do próprio controlador ("to you"), nenhum permanente.
        "if a source would deal damage to you, it deals double that damage to you instead" => {
            multiplier(2, Filter::Any, None, Some(PlayerRef::You), DamageKindScope::All)
        }
        // Goldnight Castigator, segunda linha: "this creature" já virou "~"
        // na normalização — só o dano que vem para ELE MESMO, nenhum
        // jogador.
        "if a source would deal damage to ~, it deals double that damage to ~ instead" => {
            multiplier(2, Filter::Any, Some(Filter::IsSelf), None, DamageKindScope::All)
        }
        // Charging Tuskodon: a FONTE é ele mesmo ("~"), e só dano de
        // combate, contra qualquer jogador.
        "if ~ would deal combat damage to a player, it deals double that damage to that player instead" => {
            multiplier(2, Filter::IsSelf, None, Some(PlayerRef::Each), DamageKindScope::Combat)
        }
        _ => return Ok(Vec::new()),
    };
    Ok(vec![Ability::Keyword(Keyword::DamageMultiplier(Box::new(
        spec,
    )))])
}

/// Monta o `DamageMultiplier` a partir dos cinco campos que cada variante
/// acima precisa decidir — atalho só para não repetir os nomes dos campos em
/// cada braço do `match`.
fn multiplier(
    factor: u8,
    sources: Filter,
    affected_objects: Option<Filter>,
    affected_players: Option<PlayerRef>,
    kind: DamageKindScope,
) -> DamageMultiplier {
    DamageMultiplier {
        factor,
        sources,
        affected_objects,
        affected_players,
        kind,
    }
}

// ---------------------------------------------------------------------------
// Custo de lançamento
// ---------------------------------------------------------------------------

/// "Artifact spells you cast cost {1} less to cast." / "Noncreature spells cost
/// {1} more to cast." / "Creature spells you cast cost {1} less to cast for
/// each creature you control with a +1/+1 counter on it." / "Instant and
/// sorcery spells you cast cost {1} less to cast for each oil counter on this
/// artifact."
///
/// Só a forma que o motor sabe executar. `cast::cost_delta` varre o campo de
/// batalha à procura de estáticas, então o modificador tem de morar num
/// permanente e falar de OUTRA mágica. "This spell costs {1} less to cast" —
/// afinidade e parentes — descreve a carta enquanto ela ainda está na mão, zona
/// que aquela varredura não visita: aceitá-la daria uma carta que cobra o custo
/// cheio e mente no log.
///
/// O desconto pode variar com o estado do jogo (28/08/2026): `cost_delta` avalia
/// `eval_value` com `ctx.source` apontando para o PERMANENTE que concede o
/// desconto (a própria Hamza, o próprio Animar), nunca para a mágica na pilha —
/// por isso `ObjRef::SelfObject`/`~` do lado da quantidade sempre acerta a fonte
/// certa, mesmo que o filtro do lado da mágica fale de outro objeto inteiramente.
/// As duas metades da frase vivem em referenciais diferentes de propósito.
pub(super) fn spell_cost_modifier(lower: &str, original: &str) -> Parsed<Vec<Ability>> {
    let Some((subject, tail)) = lower.split_once(" cost {") else {
        return Ok(Vec::new());
    };
    let Some((digits, direction)) = tail.split_once("} ") else {
        return Ok(Vec::new());
    };
    // CR 601.2f — redução só corta mana genérico, e é assim que o motor aplica
    // o saldo. "{B} more to cast" pede um símbolo colorido novo, outra coisa.
    let Ok(n) = digits.parse::<i32>() else {
        return Ok(Vec::new());
    };
    let Some(filter) = spell_filter(subject) else {
        return Ok(Vec::new());
    };
    let (less, rest) = match direction.strip_prefix("less to cast") {
        Some(rest) => (true, rest),
        None => match direction.strip_prefix("more to cast") {
            Some(rest) => (false, rest),
            None => return Ok(Vec::new()),
        },
    };
    let amount = match rest.strip_prefix(" for each ") {
        // "for each X" - o mesmo bônus proporcional de `pt_bonus_per_selector`,
        // só que multiplicando o desconto em vez do P/T.
        Some(noun) => match counted_cost_value(noun) {
            Some(v) => pt_times_count(n, v),
            None => return Ok(Vec::new()),
        },
        // Sem cauda: "" é o fim exato da frase, e qualquer outra coisa
        // ("less to cast if you control...", "less to cast during your turn")
        // é condição ou restrição que este reconhecedor não lê — devolver
        // vazio deixa o motivo genérico assumir, em vez de cortar a mágica
        // pela metade.
        None if rest.is_empty() => Value::Const(n),
        None => return Ok(Vec::new()),
    };
    let modification = if less {
        StaticMod::CostReduction(amount, filter.clone())
    } else {
        StaticMod::CostIncrease(amount, filter.clone())
    };
    // `affects` não é lido no cálculo de custo — quem manda ali é o filtro de
    // dentro do `StaticMod`. Fica o conjunto honesto mesmo assim, porque é o
    // que a UI mostra.
    let affects = Selector { zone: ZoneScope::Stack, filter, owner_scope: None, max: None };
    Ok(vec![build(affects, modification, original)])
}

/// Quantidade de "for each X" do desconto: marcador na própria fonte
/// (`Value::CountersOn(SelfObject, _)`, mesmo desenho de [`pt_bonus_per_counter`])
/// ou contagem de objetos em campo/cemitério (`Value::Count`, mesmo caminho de
/// [`counted_selector`]). A fonte aqui é sempre quem concede o desconto — nunca
/// um pronome que precise de antecedente, porque nenhuma frase real do catálogo
/// usa "it" nesta posição.
fn counted_cost_value(noun: &str) -> Option<Value> {
    // O corte por " counter on " só decide o caminho quando a CABEÇA inteira é
    // um nome de marcador conhecido — "creature you control with a +1/+1
    // counter on it" também contém " counter on ", mas ali quem se conta é a
    // CRIATURA, não o marcador, e `kind_word` seria a frase toda, não um nome
    // de marcador. `counter_kind` falhando é o sinal de que a frase é de
    // seletor, não de marcador, e por isso cai para `counted_selector` embaixo
    // em vez de recusar.
    if let Some((kind_word, location)) = noun.split_once(" counter on ") {
        if let Some(kind) = counter_kind(kind_word) {
            if matches!(
                location,
                "~" | "this creature" | "this artifact" | "this equipment" | "this permanent"
                    | "this enchantment"
            ) {
                return Some(Value::CountersOn(ObjRef::SelfObject, kind));
            }
        }
    }
    counted_selector(noun).map(Value::Count)
}

/// Sujeito de modificador de custo: "white creature spells you cast".
///
/// Não passa por [`super::selector`] de propósito: o léxico de lá é de
/// substantivo de campo de batalha, e mágica tem tipo que nunca vira
/// permanente ("instant", "sorcery"). Qualquer palavra fora desta lista curta
/// devolve `None`, e a carta continua não jogável — é o que precisa acontecer
/// com "spells you cast from your graveyard", que o motor não sabe restringir.
///
/// O qualificador de " with " É emprestado de [`super::selector`]
/// (28/08/2026): "spells you cast with mana value 5 or greater" pede o mesmo
/// léxico de `QUALIFIER_RULES` que já lê "with power 2 or less" em seletor de
/// campo de batalha, e duplicá-lo aqui só criaria duas fontes livres para
/// divergir. Por isso o corte em " with " vem ANTES da detecção de quem
/// lança: no oráculo o qualificador some depois de "you cast", não antes.
fn spell_filter(subject: &str) -> Option<Filter> {
    let (head, qualifier) = match subject.split_once(" with ") {
        Some((head, tail)) => (head, Some(parse_with_qualifier(tail).ok()?)),
        None => (subject, None),
    };
    let (head, caster) = match head.strip_suffix(" you cast") {
        Some(head) => (head, Some(PlayerRef::You)),
        None => match head.strip_suffix(" your opponents cast") {
            Some(head) => (head, Some(PlayerRef::Opponents)),
            None => (head, None),
        },
    };
    // "Elemental spells and Warrior spells": duas cabeças de "spells", uma por
    // alternativa. `spell_type_filter` só sabe ler "spells" no fim da frase
    // inteira — sem esta normalização "warrior" (sem "spells" colado) passava,
    // mas "elemental spells" (com "spells" sobrando no meio) reprovava a
    // alternativa inteira, e a conjunção com ela.
    let head = head.replace(" spells and ", " and ");
    let base = spell_type_filter(head.strip_suffix("spells")?.trim())?;
    let base = match qualifier {
        Some(q) => Filter::And(vec![base, q]),
        None => base,
    };
    Some(match caster {
        Some(who) => Filter::And(vec![base, Filter::ControlledBy(who)]),
        None => base,
    })
}

/// "instant and sorcery" -> `Or`; "white creature" -> `And`; "" -> qualquer.
fn spell_type_filter(head: &str) -> Option<Filter> {
    if head.is_empty() {
        return Some(Filter::Any);
    }
    let mut alternatives = Vec::new();
    for alternative in head.split(" and ") {
        let mut parts = Vec::new();
        for word in alternative.split_whitespace() {
            parts.push(spell_word_filter(word)?);
        }
        alternatives.push(match parts.len() {
            0 => return None,
            1 => parts.pop()?,
            _ => Filter::And(parts),
        });
    }
    Some(if alternatives.len() == 1 { alternatives.pop()? } else { Filter::Or(alternatives) })
}

fn spell_word_filter(word: &str) -> Option<Filter> {
    if let Some(t) = spell_card_type(word) {
        return Some(Filter::HasType(t));
    }
    // "Legendary spells you cast cost {1} less to cast" (Kethis, the Hidden
    // Hand): supertipo, não tipo de carta — CR 601.2f não distingue os dois
    // lados da checagem de custo, e `cast::cost_delta` já resolve
    // `Filter::HasSupertype` por `query::matches_filter` (o mesmo caminho que
    // já serve o supertipo em seletor de campo de batalha).
    if word == "legendary" {
        return Some(Filter::HasSupertype(Supertype::Legendary));
    }
    if let Some(rest) = word.strip_prefix("non") {
        if let Some(t) = spell_card_type(rest) {
            return Some(Filter::Not(Box::new(Filter::HasType(t))));
        }
        return color_by_name(rest).map(|c| Filter::Not(Box::new(Filter::HasColor(c))));
    }
    if let Some(color) = color_by_name(word) {
        return Some(Filter::HasColor(color));
    }
    // "Dragon spells you cast cost {1} less to cast": o desconto olha o SUBTIPO
    // da mágica na pilha, e `cast::cost_delta` já resolve `HasSubtype` por
    // `query::matches_filter` — conferi antes de emitir. O léxico de subtipo é
    // o mesmo do seletor, fechado por lista, então "commander spells" e
    // "historic spells" continuam caindo, que é o certo enquanto não houver
    // filtro para supertipo de mágica. (21/08/2026)
    if let Some(sub) = subtype_of(word) {
        return Some(Filter::HasSubtype(sub));
    }
    match word {
        "colorless" => Some(Filter::Colorless),
        "multicolored" => Some(Filter::Multicolored),
        _ => None,
    }
}

fn spell_card_type(word: &str) -> Option<CardType> {
    let t = match word {
        "artifact" => CardType::Artifact,
        "battle" => CardType::Battle,
        "creature" => CardType::Creature,
        "enchantment" => CardType::Enchantment,
        "instant" => CardType::Instant,
        "land" => CardType::Land,
        "planeswalker" => CardType::Planeswalker,
        "sorcery" => CardType::Sorcery,
        _ => return None,
    };
    Some(t)
}

// ---------------------------------------------------------------------------
// "As long as ..." — a condição da habilidade estática (CR 613.1, camada 7)
// ---------------------------------------------------------------------------

/// "As long as you control a Forest, ~ gets +1/+1" e a forma espelhada
/// "~ gets +1/+1 as long as you control a Forest".
///
/// A condição de uma estática é **propriedade da habilidade**, não do efeito: o
/// motor a reavalia a cada consulta de camadas (`layers::collect_static_mods`
/// chama `eval_condition` antes de olhar para `affects`), então basta carimbar
/// o `Condition` no `StaticAbility` que o resto já funciona. Isso é o oposto de
/// "ganha voar até o fim do turno enquanto ...", que é duração de um efeito de
/// resolução e não passa por aqui.
///
/// Falha devolvendo `Vec` vazio, nunca `Err`: parágrafo com "as long as" que
/// esta função não entende continua caindo no motivo genérico de antes, e assim
/// nenhuma carta que já compilava muda de comportamento por causa daqui.
///
/// A condição é carimbada em TODAS as estáticas que o corpo rendeu (21/08/2026,
/// junto da virada do despachante para `Vec`): em "as long as X, ~ gets +1/+1
/// and has flying" o "as long as" governa a frase inteira, então as duas
/// habilidades nascem com a mesma condição. Carimbar só na primeira daria uma
/// carta que perde o bônus quando X sai e mantém o voar para sempre.
fn as_long_as(lower: &str, original: &str) -> Vec<Ability> {
    let Some((condition_text, body)) = split_condition(lower) else {
        return Vec::new();
    };
    let Some((condition, antecedent)) = parse_condition(&condition_text) else {
        return Vec::new();
    };
    let Some(antecedent) = antecedent else {
        return Vec::new();
    };
    let body = resolve_pronoun(&body, antecedent);
    let found = run_static_rules(&body, original);
    let mut out = Vec::with_capacity(found.len());
    for ability in found {
        // Só estática tem `Condition` no lugar certo. Qualquer outra família que
        // aparecesse aqui perderia a condição em silêncio, e a carta jogaria com
        // o efeito ligado o tempo todo — por isso o parágrafo inteiro é
        // devolvido ao motivo genérico em vez de meia habilidade.
        let Ability::Static(mut stat) = ability else {
            return Vec::new();
        };
        // O texto guardado é o parágrafo inteiro, com a condição: é o que a UI
        // mostra, e mostrar só o pedaço recortado seria imprimir outra carta.
        stat.condition = condition.clone();
        stat.text = original.to_string();
        out.push(Ability::Static(stat));
    }
    out
}

/// "During your turn, creatures you control get +2/+0." / "During turns other
/// than yours, this creature gets +0/+2." (CR 500.9 — turno de cada jogador).
///
/// Preâmbulo IRMÃO de [`as_long_as`], não variante dele: aqui a condição é
/// sempre uma das duas formas fixas de `Condition::IsYourTurn`, nunca um
/// sintagma livre, e nunca aparece atrás do corpo (nenhuma carta real do
/// catálogo escreve "~ gets +0/+2 during turns other than yours"). Por isso
/// não compartilha `split_condition`/`parse_condition` — reaproveita só
/// [`run_static_rules`], que já tenta a MESMA cadeia de conjunção, evasão,
/// P/T fixo e regras cruas que `as_long_as` usa para o corpo.
///
/// Falha devolvendo `Vec` vazio, nunca `Err` — mesma disciplina do resto do
/// módulo: parágrafo que esta função não entende cai no motivo genérico, sem
/// mudar o comportamento de carta nenhuma que já compilava.
fn during_turn(lower: &str, original: &str) -> Vec<Ability> {
    let (condition, body) = if let Some(rest) = lower.strip_prefix("during your turn, ") {
        (Condition::IsYourTurn, rest)
    } else if let Some(rest) = lower.strip_prefix("during turns other than yours, ") {
        (Condition::Not(Box::new(Condition::IsYourTurn)), rest)
    } else {
        return Vec::new();
    };
    let found = run_static_rules(body, original);
    let mut out = Vec::with_capacity(found.len());
    for ability in found {
        // Mesma guarda de `as_long_as`: só estática carrega `Condition` no
        // lugar certo, e qualquer outra família aqui perderia a condição em
        // silêncio.
        let Ability::Static(mut stat) = ability else {
            return Vec::new();
        };
        stat.condition = condition.clone();
        stat.text = original.to_string();
        out.push(Ability::Static(stat));
    }
    out
}

// ---------------------------------------------------------------------------
// Bônus proporcional a marcador (camada 7c, CR 613.4)
// ---------------------------------------------------------------------------

/// "~ gets +1/+1 for each oil counter on it." / "Equipped creature gets
/// +1/+1 for each soul counter on this Equipment."
///
/// `Value::CountersOn(ObjRef, CounterKind)` já é lido por
/// `engine/query::eval_value`, e `engine/layers.rs` já chama `eval_value`
/// para os dois lados de `StaticMod::ModifyPT` — o mesmo caminho que serve
/// `Value::Const` num bônus fixo. Não faltava motor, faltava o parser: até
/// aqui só `parse_whole_pt_bonus` lia bônus de P/T, e ele exige a frase
/// inteira ser só "+P/+T" — "+1/+1 for each oil counter on it" sobra e
/// derruba o parágrafo em `singular_pt_bonus`.
///
/// O objeto contado nem sempre é o mesmo que recebe o bônus: num Equipment,
/// "equipped creature" (o `Attached`, quem ganha +P/+T) e "this Equipment"
/// (o `SelfObject`, quem carrega o marcador) são objetos diferentes. Por
/// isso a resolução de "on <X>" é separada da resolução do sujeito, em vez
/// de assumir que os dois casam.
///
/// Falha devolvendo `Vec` vazio, nunca `Err` — mesma disciplina de
/// `as_long_as`: parágrafo que esta função não entende cai no motivo
/// genérico, sem mudar o comportamento de nenhuma carta que já compilava.
fn pt_bonus_per_counter(lower: &str, original: &str) -> Vec<Ability> {
    let Some((subject, tail)) = lower.split_once(" gets ") else { return Vec::new() };
    let Ok((tail, granted)) = split_granted_keywords(tail) else { return Vec::new() };
    let Some((bonus, rest)) = tail.split_once(" for each ") else { return Vec::new() };
    let Some((p, t)) = parse_whole_pt_bonus(bonus) else { return Vec::new() };
    let Some((subject_obj, _)) = condition_subject(subject) else { return Vec::new() };
    let Some((kind_word, location)) = rest.split_once(" counter on ") else { return Vec::new() };
    let Some(kind) = counter_kind(kind_word) else { return Vec::new() };
    let counted_on = match location {
        "it" => subject_obj,
        "~" | "this equipment" | "this aura" | "this artifact" | "this permanent"
        | "this creature" | "this enchantment" => ObjRef::SelfObject,
        _ => return Vec::new(),
    };
    let Ok(affects) = parse_selector_phrase(subject) else { return Vec::new() };
    let count = Value::CountersOn(counted_on, kind);
    let modification = StaticMod::ModifyPT(
        pt_times_count(p, count.clone()),
        pt_times_count(t, count),
    );
    with_granted_keywords(affects, modification, granted, original)
}

/// `p * CountersOn(...)`, mas sem multiplicar por 1: `Value::Const(0)` faria
/// o lado desaparecer da árvore igual, mas `Value::Const(1)` não precisa de
/// `Mul` para significar exatamente o valor contado — e um lado fica
/// enorme sem necessidade quando a carta é "+1/+1 for each" (a maioria).
fn pt_times_count(per_counter: i32, count: Value) -> Value {
    match per_counter {
        0 => Value::Const(0),
        1 => count,
        n => Value::Mul(Box::new(Value::Const(n)), Box::new(count)),
    }
}

// ---------------------------------------------------------------------------
// Bônus proporcional a QUANTIDADE DE OBJETOS (camada 7c, CR 613.4)
// ---------------------------------------------------------------------------

/// "~ gets +1/+0 for each artifact you control." / "This creature gets +1/+1
/// for each legendary creature you control." / "Equipped creature gets +1/+1
/// for each Swamp you control." / "~ gets +1/+1 for each land card in your
/// graveyard."
///
/// Irmã de [`pt_bonus_per_counter`]: lá quem varia é marcador num objeto só
/// (`Value::CountersOn`), aqui é a QUANTIDADE DE OBJETOS que casam um filtro
/// (`Value::Count(Selector)`) — caminho que `engine/query::eval_value` já
/// resolve (`Value::Count(sel) => clamp_len(gather(game, sel, ctx).len())`) e
/// que `engine/layers.rs` já lê nos dois lados de `ModifyPT`. Não faltava
/// motor, faltava reconhecer o sintagma: até 28/08/2026 só
/// `pt_bonus_per_counter` lia "for each", e só quando a cauda terminava em
/// "counter on <algo>" — "for each artifact you control" sobrava e derrubava
/// o parágrafo inteiro.
///
/// Roda DEPOIS de `pt_bonus_per_counter` na ordem de despacho — aquela função
/// é chamada antes desta tabela em `parse_static`, e intercepta primeiro — por
/// isso esta aqui não precisa excluir "counter on" explicitamente: se a cauda
/// fosse de marcador, já teria sido consumida ali.
///
/// O sintagma depois de "for each" é resolvido por [`counted_selector`], que
/// escolhe a zona; o filtro em si é o MESMO léxico de `parse_filter_phrase`
/// que já lê "you control" / "your opponents control" / disjunção / subtipo —
/// reconhecedor novo aqui seria reconhecedor duplicado. Sintagma que aquela
/// família não sabe ler ("of its colors", "attached to it", contagem de
/// valores distintos) devolve `Vec` vazio: gap de `selector`, não regressão
/// desta função.
pub(super) fn pt_bonus_per_selector(lower: &str, original: &str) -> Parsed<Vec<Ability>> {
    for verb in [" gets ", " get "] {
        let Some((subject, tail)) = lower.split_once(verb) else { continue };
        let Ok((tail, granted)) = split_granted_keywords(tail) else { continue };
        let Some((bonus, noun)) = tail.split_once(" for each ") else { continue };
        let Some((p, t)) = parse_whole_pt_bonus(bonus) else { continue };
        // Mão de jogador (28/08/2026) antes de campo de batalha/cemitério: as
        // duas nunca competem pela mesma frase — `hand_count_value` só aceita
        // "card in ...hand", e `counted_selector` nunca casa esse sufixo.
        let count = match hand_count_value(noun, subject) {
            Some(v) => v,
            None => match counted_selector(noun) {
                Some(selector) => Value::Count(selector),
                None => continue,
            },
        };
        let Ok(affects) = parse_selector_phrase(subject) else { continue };
        let modification =
            StaticMod::ModifyPT(pt_times_count(p, count.clone()), pt_times_count(t, count));
        return Ok(with_granted_keywords(affects, modification, granted, original));
    }
    Ok(Vec::new())
}

/// Corta o " and has/have <palavras-chave>" do fim de um bônus ("+1/+0 for each
/// Gate you control and has vigilance and menace"). `Err` quando o conector
/// aparece mas o que vem depois não é lista de palavras-chave: devolver só o
/// bônus imprimiria uma carta sem o que o texto também concede, que é como
/// essa família fingia compilar (o sujeito frouxo engolia a cláusula).
fn split_granted_keywords(tail: &str) -> Result<(&str, Option<Vec<Keyword>>), ()> {
    for conector in [" and has ", " and have "] {
        if let Some((bonus, granted)) = tail.split_once(conector) {
            let kws = parse_keyword_line(granted.trim()).ok_or(())?;
            return Ok((bonus, Some(kws)));
        }
    }
    Ok((tail, None))
}

/// A estática do bônus e, se houve, a que concede as palavras-chave (camadas 7c
/// e 6, aplicadas em separado pelo motor; ordem do texto impresso).
fn with_granted_keywords(
    affects: Selector,
    modification: StaticMod,
    granted: Option<Vec<Keyword>>,
    original: &str,
) -> Vec<Ability> {
    let mut abilities = vec![build(affects.clone(), modification, original)];
    if let Some(kws) = granted {
        abilities.push(build(affects, StaticMod::GrantKeywords(kws), original));
    }
    abilities
}

/// "~ gets +1/+1 for each card in your hand." / "... in your opponent's
/// hand." / "... in your opponents' hands." / "Enchanted creature gets +1/+1
/// for each card in its controller's hand."
///
/// `Value::CardsInHandOf` já soma cartas de TODOS os jogadores que o
/// `PlayerRef` resolve (`engine/query::eval_value`, visto em
/// `player_condition`) — "opponents' hands" no plural é a mesma variante que
/// "opponent's hand" no singular, e nenhuma das duas precisa de tratamento
/// especial de multiplayer.
///
/// "its controller" retoma o SUJEITO da frase (a criatura encantada ou
/// equipada), nunca o controlador da PRÓPRIA fonte da habilidade: a
/// Aura/Equipment pode ter dono diferente do hospedeiro (troca de controle),
/// e `condition_subject` já resolve esse pronome do mesmo jeito que
/// `as_long_as` resolve "it" numa condição. Sujeito que `condition_subject`
/// não alcança (filtro plural como "creatures you control") não tem "its"
/// que faça sentido, e por isso essa forma recusa em vez de adivinhar.
fn hand_count_value(noun: &str, subject: &str) -> Option<Value> {
    let rest = noun.trim().strip_prefix("card in ")?;
    match rest {
        "your hand" => Some(Value::CardsInHandOf(PlayerRef::You)),
        "your opponent's hand" | "your opponents' hand" | "your opponents' hands" => {
            Some(Value::CardsInHandOf(PlayerRef::Opponents))
        }
        "its controller's hand" => {
            let (obj, _) = condition_subject(subject)?;
            Some(Value::CardsInHandOf(PlayerRef::ControllerOf(Box::new(obj))))
        }
        _ => None,
    }
}

/// "permanent card(s)" dentro do CEMITÉRIO — não pode passar por
/// `parse_filter_phrase` cru.
///
/// `selector::noun_filter` traduz "permanent" para `Filter::Any` (e "card"
/// também), porque no campo de batalha a palavra não filtra nada: todo objeto
/// ali JÁ é um permanente. No cemitério isso deixa de ser verdade — instantâneo
/// e feitiço também vão parar lá — e `Any` contaria essas cartas junto,
/// fazendo "quatro ou mais permanent cards" (Descend, Limiar de permanente)
/// disparar cedo demais com uma mão cheia de mágicas não-permanentes. Os seis
/// tipos são os únicos que a CR 110.1 chama de permanente.
fn graveyard_permanent_card_filter() -> Filter {
    super::selector::permanent_card_filter()
}

/// Filtro de um sintagma "for each <X>"/"there are <X>" já reduzido à zona
/// CEMITÉRIO — compartilhado por [`counted_selector`] e [`graveyard_condition`].
/// Intercepta "permanent card(s)" ANTES de `parse_filter_phrase` pelo motivo do
/// comentário de [`graveyard_permanent_card_filter`].
fn graveyard_noun_filter(noun: &str) -> Option<Filter> {
    let singular = noun.trim().trim_end_matches('s');
    if singular == "permanent card" {
        return Some(graveyard_permanent_card_filter());
    }
    let phrase = parse_filter_phrase(noun).ok()?;
    // Dono duplicado ("creature you control in your graveyard") não é frase de
    // oráculo; se aparecer é sinal de corte errado, e a recusa é mais segura
    // que escolher um dos dois donos.
    if phrase.owner.is_some() {
        return None;
    }
    Some(phrase.filter)
}

fn filter_has_subtype(filter: &Filter) -> bool {
    match filter {
        Filter::HasSubtype(_) => true,
        Filter::And(parts) | Filter::Or(parts) => parts.iter().any(filter_has_subtype),
        _ => false,
    }
}

/// Seletor de "for each <sintagma>": campo de batalha por padrão, cemitério
/// quando a cauda diz "in your graveyard" — as duas zonas que aparecem no
/// catálogo real para este bônus.
fn counted_selector(noun: &str) -> Option<Selector> {
    if let Some(head) = noun.strip_suffix(" in your graveyard") {
        let filter = graveyard_noun_filter(head)?;
        return Some(Selector {
            zone: ZoneScope::Graveyard,
            filter,
            owner_scope: Some(PlayerRef::You),
            max: None,
        });
    }
    // "for each other Sliver on the battlefield" (Sliver Legion): o campo de
    // batalha já é a zona padrão deste contador, então o sufixo só repete o
    // padrão e não pode derrubar o sintagma.
    //
    // "other" aqui é lido pelo motor como "diferente da FONTE", e a carta quer
    // "diferente de quem recebe o bônus". Os dois coincidem só quando a fonte é
    // do mesmo grupo que recebe (a Sliver Legion conta Slivers e é Sliver), o
    // que um subtipo no sintagma garante e "other creature" puro não: uma
    // fonte que não é criatura contaria uma a mais. Por isso o sufixo só passa
    // com subtipo.
    let (noun, no_campo) = match noun.strip_suffix(" on the battlefield") {
        Some(head) => (head, true),
        None => (noun, false),
    };
    let phrase = parse_filter_phrase(noun).ok()?;
    if no_campo && noun.starts_with("other ") && !filter_has_subtype(&phrase.filter) {
        return None;
    }
    Some(Selector { zone: ZoneScope::Battlefield, filter: phrase.filter, owner_scope: phrase.owner, max: None })
}

// ---------------------------------------------------------------------------
// "do tipo escolhido" (CR 614.12)
// ---------------------------------------------------------------------------

/// Sintagma que qualifica o sujeito pelo tipo que a fonte escolheu ao entrar.
const CHOSEN_TYPE_PHRASE: &str = " of the chosen type";

/// "Creatures you control of the chosen type get +1/+1." / "All creatures of
/// the chosen type get -1/-1." / "Creatures of the chosen type have shroud."
///
/// ## Como funciona
///
/// Recorta o qualificador, devolve o resto do parágrafo para as regras estáticas
/// normais, e junta `Filter::HasSubtype(CHOSEN_CREATURE_TYPE)` ao seletor que
/// elas produziram. É o mesmo desenho de `as_long_as`, e pela mesma razão: o
/// sintagma "of the chosen type" pode grudar em qualquer sujeito, e escrever uma
/// regra por sujeito duplicaria a tabela inteira.
///
/// O sentinela é resolvido em `engine/layers.rs::bind_chosen_selector`, com o
/// tipo que a FONTE escolheu. Ver lá a lista de consumidores que ainda não o
/// resolvem — é ela que decide o que esta função pode emitir.
///
/// ## O que fica de fora, de propósito
///
/// - **Modificação cujo filtro não é `affects`.** `StaticMod::CostReduction` e
///   `CostIncrease` carregam o filtro DENTRO da modificação (é a mágica na
///   pilha que é filtrada, não um permanente no campo), e `CantBeBlockedExceptBy`
///   carrega o filtro do bloqueador. Juntar o sentinela ao `affects` daqueles
///   três daria uma carta que compila, conta como jogável e reduz o custo de
///   TODA mágica de criatura — Urza's Incubator jogando errado em silêncio.
///   `CharacteristicPT` é intrínseca e ignora `affects` (CR 613.4b), então o
///   qualificador sumiria do mesmo jeito.
/// - **Sobra de "chosen" depois do recorte.** "Spend this mana only to cast a
///   creature spell of the chosen type" e "put a charge counter for each
///   permanent you control of the chosen type" viram frases plausíveis depois do
///   recorte, e uma delas poderia casar com uma regra estática por acidente. A
///   conferência é sobre o corpo já recortado: se ainda fala de escolha, o
///   parágrafo não é desta regra.
fn do_tipo_escolhido(lower: &str, original: &str) -> Vec<Ability> {
    if !lower.contains(CHOSEN_TYPE_PHRASE) {
        return Vec::new();
    }
    let body = lower.replace(CHOSEN_TYPE_PHRASE, "");
    if body.contains("chosen") {
        return Vec::new();
    }
    let found = run_static_rules(&body, original);
    let mut out = Vec::with_capacity(found.len());
    for ability in found {
        let Ability::Static(mut stat) = ability else {
            return Vec::new();
        };
        if !filtro_mora_em_affects(&stat.modification) {
            return Vec::new();
        }
        stat.affects.filter = com_tipo_escolhido(stat.affects.filter);
        // O texto guardado é o parágrafo inteiro, com o qualificador: é o que a
        // UI mostra, e mostrar o recorte seria imprimir outra carta.
        stat.text = original.to_string();
        out.push(Ability::Static(stat));
    }
    out
}

/// A modificação é aplicada a quem `affects` seleciona?
///
/// Ver a nota de [`do_tipo_escolhido`] sobre por que as quatro recusadas não
/// podem receber o qualificador no `affects`.
fn filtro_mora_em_affects(modification: &StaticMod) -> bool {
    match modification {
        StaticMod::ModifyPT(_, _)
        | StaticMod::SetPT(_, _)
        | StaticMod::GrantKeywords(_)
        | StaticMod::LoseKeywords(_)
        | StaticMod::SetColors(_)
        | StaticMod::AddTypes(_)
        | StaticMod::CantAttack
        | StaticMod::CantBlock
        | StaticMod::CantBeBlocked
        | StaticMod::PreventAllDamage
        | StaticMod::PreventCombatDamage
        | StaticMod::PreventNoncombatDamage
        | StaticMod::DoesNotUntap => true,
        StaticMod::CharacteristicPT(_, _)
        | StaticMod::CantBeBlockedExceptBy(_)
        | StaticMod::CostReduction(_, _)
        | StaticMod::CostIncrease(_, _) => false,
        // `affects` de `GrantAbility` é sempre a forma FIXA
        // `Selector::battlefield(Filter::AttachedHost)` (ver
        // `grant_ability_citation`) — "enchanted creature of the chosen type"
        // não é frase que o oráculo escreve, e o sentinela não tem onde entrar
        // ali sem quebrar a checagem estrutural que `Game::abilities_of` faz.
        StaticMod::GrantAbility(_) => false,
    }
}

/// Junta o sentinela ao filtro sem aninhar um `And` dentro de outro.
fn com_tipo_escolhido(filter: Filter) -> Filter {
    let chosen = Filter::HasSubtype(CHOSEN_CREATURE_TYPE.to_string());
    match filter {
        Filter::And(mut fs) => {
            fs.push(chosen);
            Filter::And(fs)
        }
        other => Filter::And(vec![other, chosen]),
    }
}

/// "~ is the chosen type in addition to its other types." / "Each creature you
/// control is the chosen type in addition to its other types."
///
/// Camada 4 (CR 613.1d): acrescenta subtipo sem tirar nenhum, que é exatamente
/// o que `StaticMod::AddTypes` faz em `engine/layers.rs::apply`.
///
/// A cauda tem de ser a frase inteira. "Creatures you control are the chosen
/// type in addition to their other types. The same is true for creature spells
/// you control and creature cards you own that aren't on the battlefield"
/// (Arcane Adaptation, Conspiracy, Leyline of Transformation, Rukarumel) fala
/// de mágica na pilha e de carta na mão — zonas que a camada 4 do motor não
/// visita —, e aceitar só a primeira frase daria uma carta que muda o tipo no
/// campo e não muda na mão, que é meia carta.
fn e_o_tipo_escolhido(lower: &str, original: &str) -> Parsed<Vec<Ability>> {
    const CAUDAS: [&str; 4] = [
        "the chosen type in addition to its other types",
        "the chosen type in addition to their other types",
        "the chosen creature type in addition to its other types",
        "the chosen creature type in addition to their other types",
    ];
    for verbo in [" is ", " are "] {
        let Some((subject, tail)) = lower.split_once(verbo) else { continue };
        if !CAUDAS.contains(&tail.trim()) {
            continue;
        }
        let affects = parse_selector_phrase(subject)?;
        let types = TypeLine {
            supertypes: Vec::new(),
            types: Vec::new(),
            subtypes: vec![CHOSEN_CREATURE_TYPE.to_string()],
        };
        return Ok(vec![build(affects, StaticMod::AddTypes(types), original)]);
    }
    Ok(Vec::new())
}

/// Separa condição e corpo, nas duas ordens em que o oráculo escreve.
///
/// A forma com a condição à frente termina na primeira vírgula; a forma com a
/// condição atrás começa na ÚLTIMA ocorrência de " as long as " — assim
/// "~ gets +1/+1 as long as X as long as Y" sobra com um "as long as" no corpo
/// e é recusada pelas regras de baixo, em vez de virar meia carta.
fn split_condition(lower: &str) -> Option<(String, String)> {
    if let Some(rest) = lower.strip_prefix("as long as ") {
        let (condition, body) = rest.split_once(", ")?;
        return Some((condition.trim().to_string(), body.trim().to_string()));
    }
    let (body, condition) = lower.rsplit_once(" as long as ")?;
    let body = body.trim().trim_end_matches(',').trim();
    if body.is_empty() {
        return None;
    }
    // "it's untapped" atrás do corpo retoma o sujeito do corpo. À frente não há
    // antecedente nenhum, e por isso a troca só acontece nesta ordem.
    //
    // A troca só é segura quando o sujeito do corpo é um antecedente FIXO de
    // um objeto só (`~`/"enchanted creature", os mesmos que `condition_subject`
    // reconhece) — 29/08/2026, achado testando "Each land gets +2/+2 as long
    // as it's a creature" (Earth Surge): substituir "it" por um sujeito
    // PLURAL/quantificado ("each land") e deixar a condição virar
    // `Condition::Exists` fabricaria um gatilho GLOBAL ("um terreno qualquer
    // é criatura" liga o bônus em TODOS os terrenos) onde o oráculo pede um
    // filtro POR OBJETO ("cada terreno que FOR criatura") — o IR não tem
    // "condição por objeto dentro do afeta", só `Condition` compartilhada por
    // toda a `StaticAbility`, e forçar aqui imprimiria bônus em terreno que
    // não é criatura nenhuma. Sem a troca, "it is a creature" não casa
    // sujeito nenhum e o parágrafo cai no motivo genérico — errado por
    // ausência, não por excesso.
    let condition = match subject_of_body(body) {
        Some(subject) if subject == SELF_PHRASE || subject == ATTACHED_PHRASE => {
            replace_leading_pronoun(condition.trim(), subject)
        }
        _ => condition.trim().to_string(),
    };
    Some((condition, body.to_string()))
}

/// Sujeito do corpo: o que vem antes do verbo da modificação.
fn subject_of_body(body: &str) -> Option<&str> {
    for verb in [" gets ", " get ", " has ", " have ", " can't "] {
        if let Some((subject, _)) = body.split_once(verb) {
            let subject = subject.trim();
            if !subject.is_empty() {
                return Some(subject);
            }
        }
    }
    None
}

/// "it's untapped" -> "<sujeito> is untapped".
fn replace_leading_pronoun(condition: &str, subject: &str) -> String {
    // "it's your turn" não tem antecedente: o "it" ali é o sujeito vazio do
    // inglês, e trocá-lo por um permanente produziria condição absurda.
    if condition == "it's your turn" {
        return condition.to_string();
    }
    if let Some(rest) = condition.strip_prefix("it's ") {
        return format!("{subject} is {rest}");
    }
    for pronoun in ["it ", "he ", "she "] {
        if let Some(rest) = condition.strip_prefix(pronoun) {
            return format!("{subject} {rest}");
        }
    }
    condition.to_string()
}

/// Troca o pronome que abre o corpo pelo sintagma que a condição fixou.
///
/// "As long as enchanted creature is green, it gets +1/+1": o "it" é a criatura
/// encantada, não a aura. Sem a troca o sujeito do corpo não é sintagma nenhum
/// e a frase inteira cai.
///
/// "it's" (contração de "it is") precisa de tratamento à parte de "it ": a
/// crase engole o espaço que os outros pronomes usam para separar o verbo, e
/// "it's an artifact creature" não bate em nenhum `strip_prefix("it ")`. Sem
/// esta forma, `becomes_type` nunca via o corpo de War Balloon e Weatherlight
/// Compleated — o pronome ficava intacto e "it's an artifact creature" não é
/// sintagma de sujeito nenhum. (28/08/2026)
fn resolve_pronoun(body: &str, antecedent: &str) -> String {
    if let Some(rest) = body.strip_prefix("it's ") {
        return format!("{antecedent} is {rest}");
    }
    for pronoun in ["it ", "he ", "she "] {
        if let Some(rest) = body.strip_prefix(pronoun) {
            return format!("{antecedent} {rest}");
        }
    }
    body.to_string()
}

/// Roda o corpo pelas regras estáticas normais, sem propagar recusa.
///
/// Recusa aqui não é "o IR não expressa isto" — é "a condição eu entendi, o
/// resto não". Virar `Err` trocaria o motivo de cobertura de todas essas cartas
/// por um menos informativo sem tornar nenhuma jogável.
fn run_static_rules(body: &str, original: &str) -> Vec<Ability> {
    // Mesma precedencia do caminho sem condicao: o corpo de um "as long as" e
    // justamente onde a conjuncao mais aparece ("..., this creature gets +1/+1
    // and has flying").
    let conjuncao = regras_de_conjuncao(body, original).unwrap_or_default();
    if !conjuncao.is_empty() {
        return conjuncao;
    }
    for &rule in registry::STATIC_RULES {
        let found = rule(body, original).unwrap_or_default();
        if !found.is_empty() {
            return found;
        }
    }
    Vec::new()
}

/// Sintagma que um pronome do corpo retoma quando a condição fala do jogador ou
/// do estado do jogo, e não de um objeto.
const SELF_PHRASE: &str = "~";

/// Sintagma que `parse_selector_phrase` traduz para `Filter::AttachedHost`.
const ATTACHED_PHRASE: &str = "enchanted creature";

/// "you control a Desert or there is a Desert card in your graveyard"
/// (Solitary Camel) — condição composta por "and"/"or" de DUAS condições
/// completas, cada uma já reconhecida sozinha por [`parse_condition`].
///
/// `Condition::And`/`Condition::Or` já existem no IR e `engine/query.rs`
/// já os avalia (`eval_condition`) — não faltava motor, faltava reconhecer o
/// conector. Até 28/08/2026 nenhuma chamada deste módulo produzia as duas
/// variantes.
///
/// Corte por `split_once`, não por `?` dentro de laço: cada lado só vale se
/// os DOIS baterem como condição completa. Recorte falso não fecha — "an
/// opponent controls a black or blue creature" tenta o "or" de "black or
/// blue", mas "a black" sozinho não é condição (falta substantivo) e "blue
/// creature" não começa com nenhum prefixo que esta função reconheça; a
/// função devolve `None` e quem chamou segue para a leitura de frase única,
/// que já sabe ler a disjunção de cor DENTRO do seletor.
fn compound_condition(t: &str) -> Option<(Condition, Option<&'static str>)> {
    if let Some((left, right)) = t.split_once(" and ") {
        if let (Some((lc, la)), Some((rc, ra))) = (parse_condition(left), parse_condition(right)) {
            return Some((Condition::And(vec![lc, rc]), la.or(ra)));
        }
    }
    if let Some((left, right)) = t.split_once(" or ") {
        if let (Some((lc, la)), Some((rc, ra))) = (parse_condition(left), parse_condition(right)) {
            return Some((Condition::Or(vec![lc, rc]), la.or(ra)));
        }
    }
    None
}

/// Texto da condição -> [`Condition`], mais o sintagma a que um pronome
/// posterior se refere.
pub(super) fn parse_condition(text: &str) -> Option<(Condition, Option<&'static str>)> {
    let t = text.trim();
    // Composta ("X or Y" / "X and Y") ANTES de qualquer forma simples: cada
    // ramo abaixo casa por PREFIXO e `return`a assim que o prefixo bate, sem
    // recuar quando o resto não fecha ("you control " some prefix de "you
    // control a desert or there is a desert card in your graveyard", e a
    // função inteira devolveria `None` na primeira tentativa, sem chance de a
    // frase ser composta). Tentar a composta primeiro não rouba frase simples
    // nenhuma: ela só aceita quando OS DOIS LADOS, sozinhos, já são condição
    // reconhecida por esta mesma função — um recorte falso ("a black" / "blue
    // creature" de "a black or blue creature") nunca fecha dos dois lados.
    if let Some(found) = compound_condition(t) {
        return Some(found);
    }
    if t == "it's your turn" {
        return Some((Condition::IsYourTurn, Some(SELF_PHRASE)));
    }
    for (prefix, who) in [
        ("you control ", PlayerRef::You),
        ("an opponent controls ", PlayerRef::Opponents),
        ("your opponents control ", PlayerRef::Opponents),
    ] {
        if let Some(rest) = t.strip_prefix(prefix) {
            return control_condition(rest, who).map(|c| (c, Some(SELF_PHRASE)));
        }
    }
    // "no opponent controls a white or blue creature" (Kavu Runner): o "no"
    // vem ANTES do jogador, não depois do "controls" como em `control_condition`
    // — "nenhum oponente controla X" é o mesmo conjunto vazio que "you control
    // no X" tem para o seu próprio lado, só com o dono trocado, então a mesma
    // negação de existência serve, com `owned_selector` para reaproveitar o
    // fallback de nome de planeswalker.
    if let Some(rest) = t.strip_prefix("no opponent controls ") {
        let selector = owned_selector(rest, PlayerRef::Opponents)?;
        return Some((Condition::Not(Box::new(Condition::Exists(selector))), Some(SELF_PHRASE)));
    }
    if let Some(rest) = t.strip_prefix("you have ") {
        return player_condition(rest, PlayerRef::You).map(|c| (c, Some(SELF_PHRASE)));
    }
    // "an opponent has 10 or less life" / "... eight or more cards in their
    // graveyard" / "... no cards in hand" (28/08/2026): o mesmo léxico de
    // "you have ", só que sobre o OPONENTE — vida, mão e cemitério dele, não
    // do controlador. `graveyard_condition_for` entra por causa do pronome:
    // "in their graveyard" é o único jeito de o oráculo falar do cemitério de
    // outro jogador.
    if let Some(rest) = t.strip_prefix("an opponent has ") {
        let condition = player_condition(rest, PlayerRef::Opponents)
            .or_else(|| graveyard_condition_for(rest, PlayerRef::Opponents, " in their graveyard"));
        return condition.map(|c| (c, Some(SELF_PHRASE)));
    }
    if let Some(rest) = t.strip_prefix("there are ") {
        // "there are exactly three tide counters on ~" (Homarid, Tidal
        // Influence): mesma introdução impessoal de `graveyard_condition`, mas
        // sobre marcador na própria fonte, não carta no cemitério — tentado
        // primeiro porque `graveyard_condition` reprova sem custo (exige
        // sufixo " in your graveyard" que esta frase não tem).
        //
        // "there are no cards in your graveyard/library" (Gorilla Titan,
        // Living Conundrum, 29/08/2026): `graveyard_condition` só lê
        // CONTAGEM ("seven or more") — zero é EXISTÊNCIA negada, mesma forma
        // de `graveyard_existence`, só que sobre a zona inteira em vez de um
        // cartão nomeado. `zero_cards_condition` entra por último porque só
        // ela conhece a zona Library, que nenhuma das outras duas alcança.
        let condition = there_counter_condition(rest)
            .or_else(|| graveyard_condition(rest))
            .or_else(|| zero_cards_condition(rest));
        return condition.map(|c| (c, Some(SELF_PHRASE)));
    }
    // "there is a Desert card in your graveyard" / "there's a Lesson card in
    // your graveyard": a forma de EXISTÊNCIA (zero ou um) da mesma família de
    // `graveyard_condition`, que só lê contagem ("seven or more"). Sem esta
    // forma, Ramunap Hydra e First-Time Flyer caíam no motivo genérico por uma
    // frase que só troca "are ... or more" por "is a".
    if let Some(rest) = t.strip_prefix("there is ").or_else(|| t.strip_prefix("there's ")) {
        // "there is exactly one tide counter on ~" — irmã singular da mesma
        // frase impessoal de marcador, tentada antes da existência de carta no
        // cemitério pelo mesmo motivo do braço "there are " acima.
        let condition = there_counter_condition(rest).or_else(|| graveyard_existence(rest));
        return condition.map(|c| (c, Some(SELF_PHRASE)));
    }
    // "an artifact card is in your graveyard" (Windwright Mage, 28/08/2026):
    // mesma existência de `graveyard_existence`, sujeito à FRENTE em vez da
    // introdução impessoal "there is". Checada antes de `object_condition`
    // porque aquela função só resolve sujeito "~"/"enchanted X"/"equipped X" —
    // um substantivo comum como "an artifact card" nunca bate nela, e cairia
    // no motivo genérico sem esta forma.
    if let Some(subject) = t.strip_suffix(" is in your graveyard") {
        let noun = subject.strip_prefix("a ").or_else(|| subject.strip_prefix("an "));
        if let Some(condition) = noun.and_then(graveyard_existence_of) {
            return Some((condition, Some(SELF_PHRASE)));
        }
    }
    if let Some(found) = object_condition(t) {
        return Some(found);
    }
    // "an artifact creature you control is attacking" (Sanwell, catálogo
    // real): diferente de `object_condition`, o sujeito aqui não é um
    // antecedente FIXO ("~"/"enchanted X") — é um CONJUNTO quantificado, e a
    // condição certa é `Exists`, não `Matches`. Tentada por ÚLTIMO: só entra
    // depois que toda forma fixa e impessoal acima já falhou, então nunca
    // rouba frase que outro ramo já resolve.
    let (subject, rest) = t.split_once(" is ")?;
    let state = state_filter(rest.trim())?;
    let mut selector = parse_selector_phrase(subject).ok()?;
    selector.filter = Filter::And(vec![selector.filter, state]);
    Some((Condition::Exists(selector), Some(SELF_PHRASE)))
}

/// "an artifact", "three or more artifacts", "no creatures", "exactly one
/// creature", já sem o "you control" da frente.
///
/// Cada ramo de quantidade só COMMITa quando a palavra antes do marcador é
/// mesmo um número por extenso — sem isso "a creature with three or more
/// level counters on it" (Champion's Drake) lia " or more " do QUALIFICADOR
/// interno do sintagma ("with three or more X counters"), via `?` dentro do
/// laço: `parse_word_number("a creature with three")` falhava e o `?`
/// devolvia `None` da função INTEIRA, sem chance de a existência simples do
/// fim tentar `owned_selector` com o sintagma completo (que é quem sabe ler
/// qualificador). Falhar aqui agora só pula para o próximo ramo, não aborta.
fn control_condition(rest: &str, who: PlayerRef) -> Option<Condition> {
    let rest = rest.trim();
    if let Some(tail) = rest.strip_prefix("no ") {
        return Some(Condition::Not(Box::new(Condition::Exists(owned_selector(tail, who)?))));
    }
    for (marker, cmp) in [(" or more ", Cmp::Ge), (" or fewer ", Cmp::Le)] {
        if let Some((count, noun)) = rest.split_once(marker) {
            if let Some(n) = parse_word_number(count) {
                let selector = owned_selector(noun, who)?;
                return Some(Condition::Compare(Value::Count(selector), cmp, Value::Const(n)));
            }
        }
    }
    if let Some(tail) = rest.strip_prefix("exactly ") {
        if let Some((count, noun)) = tail.split_once(' ') {
            if let Some(n) = parse_word_number(count) {
                let selector = owned_selector(noun, who)?;
                return Some(Condition::Compare(Value::Count(selector), Cmp::Eq, Value::Const(n)));
            }
        }
    }
    // "you control at least three other snow permanents" (Ice-Fang Coatl),
    // "... at least three other enchantments" (Ephara, Ever-Sheltering): a
    // mesma contagem de "N or more X", só com o número NA FRENTE do
    // marcador em vez de atrás. Mesmo corte de `exactly` (primeira palavra é
    // o número por extenso) pelo mesmo motivo: nenhuma carta do catálogo
    // escreve "at least" seguido de número composto.
    if let Some(tail) = rest.strip_prefix("at least ") {
        if let Some((count, noun)) = tail.split_once(' ') {
            if let Some(n) = parse_word_number(count) {
                let selector = owned_selector(noun, who)?;
                return Some(Condition::Compare(Value::Count(selector), Cmp::Ge, Value::Const(n)));
            }
        }
    }
    Some(Condition::Exists(owned_selector(rest, who)?))
}

/// Sintagma de campo de batalha com o dono já dito pelo verbo "control".
///
/// Dono repetido dentro do sintagma ("you control a creature you control") não é
/// frase de oráculo; se aparecer, é sinal de corte errado e a condição inteira é
/// recusada em vez de escolher um dos dois.
fn owned_selector(phrase: &str, who: PlayerRef) -> Option<Selector> {
    let phrase = phrase.trim();
    match parse_selector_phrase(phrase) {
        Ok(mut selector) if selector.owner_scope.is_none() => {
            selector.owner_scope = Some(who);
            Some(selector)
        }
        Ok(_) => None,
        // "an Angrath planeswalker", "a Vivien planeswalker": subtipo de
        // planeswalker citado pelo NOME do personagem (CR 205.3j).
        // `selector::SUBTYPES` exclui nome de planeswalker de propósito (ver o
        // comentário lá sobre o risco de um sintagma comum casar por acidente),
        // então `parse_selector_phrase` reprova aqui sempre — a porta de
        // entrada tem de morar na condição, que é o único lugar do catálogo
        // onde o substantivo depois do nome NUNCA é outra coisa.
        Err(_) => Some(Selector {
            zone: ZoneScope::Battlefield,
            filter: planeswalker_name_filter(phrase)?,
            owner_scope: Some(who),
            max: None,
        }),
    }
}

/// "Angrath planeswalker" -> `HasType(Planeswalker) AND HasSubtype("Angrath")`.
///
/// Só uma palavra antes de "planeswalker": um adjetivo comum ("legendary
/// planeswalker", "another planeswalker") já é reconhecido pelo léxico geral
/// de seletor (por isso nunca chega aqui — `parse_selector_phrase` só falha
/// quando a palavra é mesmo um nome próprio), e aceitar mais de uma palavra
/// abriria a porta para frase que não é nome de personagem nenhum.
fn planeswalker_name_filter(phrase: &str) -> Option<Filter> {
    let phrase = phrase.strip_prefix("a ").or_else(|| phrase.strip_prefix("an ")).unwrap_or(phrase);
    let name = phrase.strip_suffix(" planeswalker").or_else(|| phrase.strip_suffix(" planeswalkers"))?;
    if name.is_empty() || name.contains(' ') {
        return None;
    }
    Some(Filter::And(vec![
        Filter::HasType(CardType::Planeswalker),
        Filter::HasSubtype(capitalize(name)),
    ]))
}

/// "seven or more cards in hand", "no cards in hand", "30 or more life", já
/// com o jogador (`who`) resolvido — "you have " liga aqui com `You`, "an
/// opponent has " (28/08/2026) com `Opponents`. A frase em si não diz de quem
/// é a vida ou a mão; isso é o verbo ("have"/"has") que a chamada já consumiu.
fn player_condition(rest: &str, who: PlayerRef) -> Option<Condition> {
    let rest = rest.trim();
    if rest == "no cards in hand" {
        let hand = Value::CardsInHandOf(who);
        return Some(Condition::Compare(hand, Cmp::Eq, Value::Const(0)));
    }
    for (marker, cmp) in [(" or more ", Cmp::Ge), (" or fewer ", Cmp::Le), (" or less ", Cmp::Le)]
    {
        let Some((count, what)) = rest.split_once(marker) else { continue };
        let n = parse_word_number(count)?;
        let value = match what.trim() {
            "life" => Value::LifeOf(who),
            "cards in hand" => Value::CardsInHandOf(who),
            _ => return None,
        };
        return Some(Condition::Compare(value, cmp, Value::Const(n)));
    }
    None
}

/// "seven or more cards in your graveyard" — o Limiar e parentes. `who` e
/// `suffix` resolvem de quem é o cemitério: "in your graveyard" (`You`) ou
/// "in their graveyard" (`Opponents`, 28/08/2026) — o sufixo entra por
/// parâmetro porque o pronome muda com o jogador e o corte por
/// `strip_suffix` precisa do texto exato.
///
/// "five or more mana values among cards in your graveyard" e "four or more card
/// types among cards in your graveyard" ficam de fora de propósito: as duas
/// pedem contagem de valores DISTINTOS, e `Value::Count` conta objetos.
/// Compilá-las daria um número maior que o certo em toda partida.
fn graveyard_condition_for(rest: &str, who: PlayerRef, suffix: &str) -> Option<Condition> {
    for (marker, cmp) in [(" or more ", Cmp::Ge), (" or fewer ", Cmp::Le)] {
        let Some((count, tail)) = rest.split_once(marker) else { continue };
        let n = parse_word_number(count)?;
        let noun = tail.strip_suffix(suffix)?;
        if noun.contains(" among ") {
            return None;
        }
        let filter = graveyard_noun_filter(noun)?;
        let selector = Selector { zone: ZoneScope::Graveyard, filter, owner_scope: Some(who), max: None };
        return Some(Condition::Compare(Value::Count(selector), cmp, Value::Const(n)));
    }
    None
}

/// Atalho do caso "in your graveyard" (`You`), que é o único que existia até
/// 28/08/2026 — mantido para não reescrever os dois lugares que já chamavam
/// esta função pelo nome antigo.
fn graveyard_condition(rest: &str) -> Option<Condition> {
    graveyard_condition_for(rest, PlayerRef::You, " in your graveyard")
}

/// "no cards in your graveyard" (Gorilla Titan) / "no cards in your library"
/// (Living Conundrum) — contagem ZERO de uma zona inteira, não a presença de
/// um cartão nomeado. `Not(Exists(...))` reaproveita o mesmo par
/// `Condition`/`Selector` que `control_condition`/`graveyard_existence` já
/// usam para "nenhum" — a diferença é só a ZONA, e `ZoneScope::Library` já é
/// lido por `engine/query.rs::players_in_scope`, então não falta motor.
fn zero_cards_condition(rest: &str) -> Option<Condition> {
    let body = rest.strip_prefix("no cards ")?;
    let zone = match body {
        "in your graveyard" => ZoneScope::Graveyard,
        "in your library" => ZoneScope::Library,
        _ => return None,
    };
    let selector = Selector { zone, filter: Filter::Any, owner_scope: Some(PlayerRef::You), max: None };
    Some(Condition::Not(Box::new(Condition::Exists(selector))))
}

/// "exactly one tide counter on ~" / "exactly three tide counters on ~"
/// (Homarid, Tidal Influence): a mesma contagem de marcador de
/// [`counter_condition`], só que na forma impessoal "there is/are" em vez de
/// "~ has ... on it". Só a PRÓPRIA fonte entra — "~" é o único jeito de o
/// oráculo falar de si nesta frase depois da normalização de `text.rs`, e
/// nenhuma carta real do catálogo usa "on it"/"on that creature" aqui.
fn there_counter_condition(rest: &str) -> Option<Condition> {
    let rest = rest.strip_prefix("exactly ")?;
    let (count, tail) = rest.split_once(' ')?;
    let n = parse_word_number(count)?;
    let (head, location) = tail.split_once(" on ")?;
    if location != "~" {
        return None;
    }
    let kind_word = head.strip_suffix(" counters").or_else(|| head.strip_suffix(" counter"))?;
    let kind = counter_kind(kind_word)?;
    Some(Condition::Compare(Value::CountersOn(ObjRef::SelfObject, kind), Cmp::Eq, Value::Const(n)))
}

/// "a Desert card in your graveyard" / "a Lesson card in your graveyard" — a
/// forma de EXISTÊNCIA de [`graveyard_condition`]: zero ou um já basta, e isso
/// é `Condition::Exists`, não `Compare` contra uma contagem. Só o artigo
/// singular entra: "there are Desert cards" já cai em `graveyard_condition`
/// pela forma plural com número.
fn graveyard_existence(rest: &str) -> Option<Condition> {
    let rest = rest.strip_prefix("a ").or_else(|| rest.strip_prefix("an "))?;
    let noun = rest.strip_suffix(" in your graveyard")?;
    graveyard_existence_of(noun)
}

/// Núcleo de [`graveyard_existence`], já sem o artigo — compartilhado com a
/// ordem de palavra "sujeito à frente" que [`parse_condition`] reconhece para
/// "an artifact card is in your graveyard" (mesma existência, "is" no lugar
/// de "there is").
fn graveyard_existence_of(noun: &str) -> Option<Condition> {
    let filter = graveyard_noun_filter(noun)?;
    let selector =
        Selector { zone: ZoneScope::Graveyard, filter, owner_scope: Some(PlayerRef::You), max: None };
    Some(Condition::Exists(selector))
}

/// "~ is untapped", "enchanted creature is green", "~ has seven or more quest
/// counters on it", "~ entered this turn".
fn object_condition(t: &str) -> Option<(Condition, Option<&'static str>)> {
    if let Some((subject, rest)) = t.split_once(" is ") {
        let (obj, antecedent) = condition_subject(subject)?;
        let filter = state_filter(rest.trim())?;
        return Some((Condition::Matches(obj, filter), Some(antecedent)));
    }
    if let Some((subject, rest)) = t.split_once(" has ") {
        let (obj, antecedent) = condition_subject(subject)?;
        return counter_condition(obj, rest.trim()).map(|c| (c, Some(antecedent)));
    }
    // "~ entered this turn" (Crew Captain, Thrasta, Zurgo and Ojutai) / "~
    // entered the battlefield this turn" (Shardmage's Rescue, Keldon Strike
    // Team) — sickness de invocação (CR 302.6) já é `Filter::SummoningSick`,
    // e `engine/query.rs::matches_filter` já sabe testá-lo; faltava só o
    // parser reconhecer a frase. Verbo "entered" (não "is"/"has"), por isso
    // mora fora dos dois ramos acima em vez de dentro de `state_filter`.
    for suffix in [" entered this turn", " entered the battlefield this turn"] {
        if let Some(subject) = t.strip_suffix(suffix) {
            return condition_subject(subject)
                .map(|(obj, antecedent)| (Condition::Matches(obj, Filter::SummoningSick), Some(antecedent)));
        }
    }
    None
}

/// De quem a condição fala, e como o corpo vai chamá-lo depois.
///
/// Só a própria fonte e o que ela tem anexado: são as duas referências que o
/// motor resolve sem alvo escolhido. "enchanted player" fica fora porque jogador
/// não é objeto e `ObjRef::Attached` não o alcança.
fn condition_subject(subject: &str) -> Option<(ObjRef, &'static str)> {
    let s = subject.trim();
    if s == "~" {
        return Some((ObjRef::SelfObject, SELF_PHRASE));
    }
    for prefix in ["enchanted ", "equipped "] {
        if let Some(noun) = s.strip_prefix(prefix) {
            if noun != "player" {
                return Some((ObjRef::Attached, ATTACHED_PHRASE));
            }
        }
    }
    None
}

/// O predicado depois de "is": cor, tipo, subtipo ou estado.
///
/// Cor sozinha vem antes porque o léxico de sintagma exige substantivo, e
/// "green" não tem um. Pelo mesmo motivo o adjetivo solto ("untapped",
/// "legendary", "attacking") é tentado com "permanent" reposto: é o sintagma
/// completo que o léxico sabe ler, e a reposição não abre a porta para palavra
/// desconhecida — "equipped" e "monstrous" continuam caindo, que é o certo
/// enquanto o IR não tiver esses estados.
fn state_filter(rest: &str) -> Option<Filter> {
    if let Some(color) = color_by_name(rest) {
        return Some(Filter::HasColor(color));
    }
    if let Ok(phrase) = parse_filter_phrase(rest) {
        return phrase.owner.is_none().then_some(phrase.filter);
    }
    let phrase = parse_filter_phrase(&format!("{rest} permanent")).ok()?;
    phrase.owner.is_none().then_some(phrase.filter)
}

/// "a +1/+1 counter on it", "seven or more quest counters on it".
fn counter_condition(obj: ObjRef, rest: &str) -> Option<Condition> {
    let rest = rest.strip_suffix(" on it")?;
    if let Some(kind) = rest.strip_prefix("a ").and_then(|r| r.strip_suffix(" counter")) {
        return Some(Condition::Matches(obj, Filter::HasCounter(counter_kind(kind)?)));
    }
    for (marker, cmp) in [(" or more ", Cmp::Ge), (" or fewer ", Cmp::Le)] {
        let Some((count, kind)) = rest.split_once(marker) else { continue };
        let n = parse_word_number(count)?;
        let kind = counter_kind(kind.strip_suffix(" counters")?)?;
        return Some(Condition::Compare(Value::CountersOn(obj, kind), cmp, Value::Const(n)));
    }
    None
}

#[cfg(test)]
mod as_long_as_tests {
    // `unwrap`/`expect` em teste e idiomatico: o teste PRECISA explodir quando
    // a premissa falha. O atributo e interno ao modulo de teste, e nao do
    // arquivo, para o codigo de producao acima seguir coberto pelo lint.
    #![allow(clippy::unwrap_used, clippy::expect_used)]
    use super::*;
    use mtg_core::ir::Keyword;
    use mtg_core::mana::Color;
    use mtg_core::types::CounterKind;

    /// O parágrafo já chega normalizado pelo `text.rs`: minúsculo, sem
    /// texto-lembrete, sem ponto final e com o nome próprio trocado por `~`.
    ///
    /// Exige UMA habilidade porque todo caso deste módulo é de uma só. Desde
    /// 21/08/2026 `parse_static` devolve `Vec` — a exigência de tamanho 1 aqui é
    /// deliberada: se um dia uma destas frases render duas, o teste falha e
    /// alguém tem de olhar, em vez de a segunda sumir em silêncio.
    fn compile(par: &str) -> StaticAbility {
        match parse_static(par, par).as_deref() {
            Ok([Ability::Static(a)]) => a.clone(),
            other => panic!("não compilou como estática única: {other:?}"),
        }
    }

    fn recusa(par: &str) {
        assert!(
            parse_static(par, par).map_or(true, |found| found.is_empty()),
            "compilou o que o motor não executa: {par}"
        );
    }

    /// Ordem = ordem do texto impresso. A `Condition` tem de ser carimbada nas
    /// DUAS, senão o bônus fica condicionado e a palavra-chave vale sempre.
    fn duas(par: &str) -> (StaticAbility, StaticAbility) {
        match parse_static(par, par).as_deref() {
            Ok([Ability::Static(a), Ability::Static(b)]) => (a.clone(), b.clone()),
            other => panic!("não compilou como DUAS estáticas: {other:?}"),
        }
    }

    /// `cast::cost_delta` resolve o `Filter` de dentro do `StaticMod` por
    /// `query::matches_filter`, que sabe `HasSubtype` — o desconto por subtipo
    /// é executado, não só compilado.
    #[test]
    fn desconto_por_subtipo_de_magica() {
        let a = compile("dragon spells you cast cost {1} less to cast");
        assert_eq!(
            a.modification,
            StaticMod::CostReduction(
                Value::Const(1),
                Filter::And(vec![
                    Filter::HasSubtype("Dragon".to_string()),
                    Filter::ControlledBy(PlayerRef::You),
                ])
            )
        );
        // Supertipo de mágica não tem filtro: continua caindo, que é o certo.
        recusa("historic spells you cast cost {1} less to cast");
    }

    #[test]
    fn conjuncao_de_bonus_e_palavra_chave() {
        let (pt, kw) = duas("enchanted creature gets +2/+2 and has trample");
        assert_eq!(pt.affects, Selector::battlefield(Filter::AttachedHost));
        assert_eq!(pt.modification, StaticMod::ModifyPT(Value::Const(2), Value::Const(2)));
        assert_eq!(kw.affects, Selector::battlefield(Filter::AttachedHost));
        assert_eq!(kw.modification, StaticMod::GrantKeywords(vec![Keyword::Trample]));
        assert_eq!(pt.condition, Condition::Always);
        assert_eq!(kw.condition, Condition::Always);
    }

    #[test]
    fn conjuncao_no_plural_concorda_o_verbo() {
        let (pt, kw) = duas("creatures you control get +1/+1 and have flying");
        let alvo = Selector::battlefield(Filter::HasType(CardType::Creature)).yours();
        assert_eq!(pt.affects, alvo);
        assert_eq!(pt.modification, StaticMod::ModifyPT(Value::Const(1), Value::Const(1)));
        assert_eq!(kw.modification, StaticMod::GrantKeywords(vec![Keyword::Flying]));
    }

    #[test]
    fn conjuncao_com_duas_palavras_chave() {
        let (_, kw) = duas("equipped creature gets +1/+0 and has first strike and vigilance");
        assert_eq!(
            kw.modification,
            StaticMod::GrantKeywords(vec![Keyword::FirstStrike, Keyword::Vigilance])
        );
    }

    /// A condição vale para as DUAS metades. Carimbá-la só na primeira daria uma
    /// criatura que voa o tempo todo e só recebe o bônus com o artefato em jogo.
    #[test]
    fn conjuncao_dentro_de_as_long_as() {
        let par = "as long as you control an artifact, ~ gets +2/+0 and has flying";
        let (pt, kw) = duas(par);
        let esperada =
            Condition::Exists(Selector::battlefield(Filter::HasType(CardType::Artifact)).yours());
        assert_eq!(pt.condition, esperada);
        assert_eq!(kw.condition, esperada);
        assert_eq!(pt.modification, StaticMod::ModifyPT(Value::Const(2), Value::Const(0)));
        assert_eq!(kw.modification, StaticMod::GrantKeywords(vec![Keyword::Flying]));
    }

    /// Tudo-ou-nada: palavra-chave que o IR não tem derruba o parágrafo inteiro.
    /// Emitir só o bônus imprimiria outra carta, e nenhum teste de cobertura
    /// pegaria isso.
    ///
    /// Usa "fading 3" como exemplo de palavra-chave parametrizada ainda
    /// desconhecida — "bushido 2" cumpria esse papel até a rodada 17, quando
    /// `Keyword::Bushido` entrou no IR e passou a compilar de verdade,
    /// invalidando a premissa do teste (a frase parou de ser rejeitada).
    #[test]
    fn palavra_chave_desconhecida_derruba_o_paragrafo_inteiro() {
        recusa("enchanted creature gets +1/+1 and has fading 3");
        recusa("enchanted creature gets +1/+1 and has base power and toughness 4/4");
    }

    #[test]
    fn condicao_a_frente() {
        // Floresta é SUBTIPO, não tipo: "you control a Forest" liga com a
        // Floresta Nevada e com a Ilha-Floresta, e não liga com um terreno
        // qualquer. Trocar por `HasType(Land)` mudaria a carta.
        let a = compile("as long as you control a forest, ~ gets +1/+1");
        assert_eq!(
            a.condition,
            Condition::Exists(
                Selector::battlefield(Filter::HasSubtype("Forest".to_string())).yours()
            )
        );
        assert_eq!(a.modification, StaticMod::ModifyPT(Value::Const(1), Value::Const(1)));
        let a = compile("as long as you control an artifact, ~ has menace");
        assert_eq!(
            a.condition,
            Condition::Exists(
                Selector::battlefield(Filter::HasType(CardType::Artifact)).yours()
            )
        );
    }

    #[test]
    fn condicao_atras() {
        let a = compile("~ gets +1/+2 as long as you control an artifact");
        assert_eq!(
            a.condition,
            Condition::Exists(Selector::battlefield(Filter::HasType(CardType::Artifact)).yours())
        );
        assert_eq!(a.affects, Selector::battlefield(Filter::IsSelf));
    }

    /// Ruthless Cullblade / Jace's Phantasm / Bloodghast: "as long as an
    /// opponent has <vida ou mão ou cemitério>" — o mesmo léxico de "you
    /// have ", nunca lido antes sobre o OPONENTE.
    #[test]
    fn condicao_sobre_vida_e_mao_do_oponente() {
        let a = compile("~ gets +2/+1 as long as an opponent has 10 or less life");
        assert_eq!(
            a.condition,
            Condition::Compare(Value::LifeOf(PlayerRef::Opponents), Cmp::Le, Value::Const(10))
        );
        let a = compile("~ gets +3/+3 as long as an opponent has ten or more cards in their graveyard");
        assert_eq!(
            a.condition,
            Condition::Compare(
                Value::Count(Selector {
                    zone: ZoneScope::Graveyard,
                    filter: Filter::Any,
                    owner_scope: Some(PlayerRef::Opponents),
                    max: None,
                }),
                Cmp::Ge,
                Value::Const(10)
            )
        );
        let a = compile("~ gets +3/+3 as long as an opponent has no cards in hand");
        assert_eq!(
            a.condition,
            Condition::Compare(Value::CardsInHandOf(PlayerRef::Opponents), Cmp::Eq, Value::Const(0))
        );
    }

    /// Ice-Fang Coatl: "at least N X" é a MESMA contagem de "N or more X", só
    /// com o número na frente do marcador. Sem este ramo o parágrafo inteiro
    /// caía no motivo genérico, porque `owned_selector` recebia a frase toda
    /// ("at least three other snow permanents") como se fosse um sintagma
    /// nominal, e "at"/"least" não são palavra de seletor nenhuma.
    #[test]
    fn condicao_com_pelo_menos_na_frente() {
        let a = compile("~ has deathtouch as long as you control at least three other snow permanents");
        assert_eq!(
            a.condition,
            Condition::Compare(
                Value::Count(Selector {
                    zone: ZoneScope::Battlefield,
                    filter: Filter::And(vec![
                        Filter::IsOther,
                        Filter::HasSupertype(Supertype::Snow),
                        Filter::Any,
                    ]),
                    owner_scope: Some(PlayerRef::You),
                    max: None,
                }),
                Cmp::Ge,
                Value::Const(3)
            )
        );
        assert_eq!(a.modification, StaticMod::GrantKeywords(vec![Keyword::Deathtouch]));
    }

    /// Ephara, Ever-Sheltering: a mesma forma de "at least", mas com DUAS
    /// palavras-chave concedidas juntas ("has lifelink and indestructible")
    /// — prova que a condição nova não interfere na conjunção de
    /// `parse_keyword_line` que já lê "X and Y".
    #[test]
    fn condicao_com_pelo_menos_e_duas_palavras_chave() {
        let a = compile(
            "~ has lifelink and indestructible as long as you control at least three other enchantments",
        );
        assert_eq!(
            a.condition,
            Condition::Compare(
                Value::Count(Selector {
                    zone: ZoneScope::Battlefield,
                    filter: Filter::And(vec![Filter::IsOther, Filter::HasType(CardType::Enchantment)]),
                    owner_scope: Some(PlayerRef::You),
                    max: None,
                }),
                Cmp::Ge,
                Value::Const(3)
            )
        );
        assert_eq!(
            a.modification,
            StaticMod::GrantKeywords(vec![Keyword::Lifelink, Keyword::Indestructible])
        );
    }

    /// "at least" sem número por extenso ("at least a few") não é sintagma
    /// nominal nenhum — a recusa tem de continuar sendo silenciosa (motivo
    /// genérico), nunca virar uma condição que sempre é verdadeira.
    #[test]
    fn pelo_menos_sem_numero_nao_forca_condicao() {
        recusa("~ has deathtouch as long as you control at least a few snow permanents");
    }

    /// Solitary Camel: "~ has lifelink as long as you control a Desert or
    /// there is a Desert card in your graveyard." Duas condições completas
    /// já reconhecidas sozinhas, ligadas por "or" — `Condition::Or` já existe
    /// no IR e `engine/query::eval_condition` já o avalia; faltava o
    /// reconhecedor do conector, não motor.
    #[test]
    fn condicao_composta_com_or() {
        let par = "~ has lifelink as long as you control a desert or there is a desert card in your graveyard";
        let a = compile(par);
        let no_campo =
            Condition::Exists(Selector::battlefield(Filter::HasSubtype("Desert".to_string())).yours());
        // "desert card": o substantivo "card" não filtra nada sozinho
        // (`selector::noun_filter`) e por isso entra como `Filter::Any` em
        // conjunção com o subtipo — o mesmo que "a Desert card" significa em
        // qualquer outro seletor do compilador.
        let no_cemiterio = Condition::Exists(Selector {
            zone: ZoneScope::Graveyard,
            filter: Filter::And(vec![Filter::HasSubtype("Desert".to_string()), Filter::Any]),
            owner_scope: Some(PlayerRef::You),
            max: None,
        });
        assert_eq!(a.condition, Condition::Or(vec![no_campo, no_cemiterio]));
        assert_eq!(a.modification, StaticMod::GrantKeywords(vec![Keyword::Lifelink]));
    }

    /// Recorte falso não fecha: "a black" sozinho não é condição (falta
    /// substantivo) e "blue creature" não começa com nenhum prefixo que
    /// `parse_condition` reconheça — a disjunção de cor continua resolvida
    /// DENTRO do seletor, não pela condição composta nova.
    #[test]
    fn or_dentro_do_seletor_nao_vira_condicao_composta() {
        let a = compile("as long as an opponent controls a black or blue creature, ~ gets +1/+1");
        // A disjunção de cor é distribuída pelo léxico de seletor ANTES de
        // `parse_condition` ver a frase — a condição chega inteira, nunca
        // partida em duas por `compound_condition`. Comparar contra a árvore
        // exata (em vez de só checar que não é `Condition::Or` no topo) prova
        // que o recorte falso de "or" não aconteceu em lugar nenhum da frase.
        let esperado = Condition::Exists(Selector {
            zone: ZoneScope::Battlefield,
            filter: Filter::Or(vec![
                Filter::And(vec![Filter::HasColor(Color::Black), Filter::HasType(CardType::Creature)]),
                Filter::And(vec![Filter::HasColor(Color::Blue), Filter::HasType(CardType::Creature)]),
            ]),
            owner_scope: Some(PlayerRef::Opponents),
            max: None,
        });
        assert_eq!(a.condition, esperado);
    }

    #[test]
    fn contagem_de_permanentes() {
        let a = compile("as long as you control three or more artifacts, ~ gets +2/+2");
        let esperado = Selector::battlefield(Filter::HasType(CardType::Artifact)).yours();
        assert_eq!(
            a.condition,
            Condition::Compare(Value::Count(esperado), Cmp::Ge, Value::Const(3))
        );
    }

    #[test]
    fn oponente_sem_criaturas() {
        let a = compile("as long as your opponents control no creatures, ~ has indestructible");
        assert_eq!(
            a.condition,
            Condition::Not(Box::new(Condition::Exists(Selector::creatures().opponents())))
        );
    }

    #[test]
    fn encantada_e_o_pronome_dela() {
        // "it" retoma a criatura encantada, não a aura: sem a troca o sujeito do
        // corpo não é sintagma nenhum e o parágrafo inteiro cairia.
        let a = compile("as long as enchanted creature is white, it gets +1/+2");
        assert_eq!(a.condition, Condition::Matches(ObjRef::Attached, Filter::HasColor(Color::White)));
        assert_eq!(a.affects, Selector::battlefield(Filter::AttachedHost));
        assert_eq!(a.modification, StaticMod::ModifyPT(Value::Const(1), Value::Const(2)));
    }

    #[test]
    fn equipada_com_subtipo() {
        let a = compile("as long as equipped creature is a human, it has lifelink");
        assert_eq!(
            a.condition,
            Condition::Matches(ObjRef::Attached, Filter::HasSubtype("Human".to_string()))
        );
        assert_eq!(a.modification, StaticMod::GrantKeywords(vec![Keyword::Lifelink]));
    }

    #[test]
    fn limiar_conta_cemiterio() {
        let a = compile("as long as there are seven or more cards in your graveyard, ~ gets +7/+7");
        let cemiterio = Selector {
            zone: ZoneScope::Graveyard,
            filter: Filter::Any,
            owner_scope: Some(PlayerRef::You),
            max: None,
        };
        assert_eq!(
            a.condition,
            Condition::Compare(Value::Count(cemiterio), Cmp::Ge, Value::Const(7))
        );
    }

    #[test]
    fn vida_e_mao() {
        let a = compile("~ gets +4/+4 as long as you have 25 or more life");
        assert_eq!(
            a.condition,
            Condition::Compare(Value::LifeOf(PlayerRef::You), Cmp::Ge, Value::Const(25))
        );
        let a = compile("as long as you have one or fewer cards in hand, minotaurs you control get +2/+0");
        assert_eq!(
            a.condition,
            Condition::Compare(Value::CardsInHandOf(PlayerRef::You), Cmp::Le, Value::Const(1))
        );
    }

    #[test]
    fn marcadores_na_propria_fonte() {
        let a = compile("as long as ~ has four or more +1/+1 counters on it, it has flying and vigilance");
        assert_eq!(
            a.condition,
            Condition::Compare(
                Value::CountersOn(ObjRef::SelfObject, CounterKind::PlusOnePlusOne),
                Cmp::Ge,
                Value::Const(4)
            )
        );
        assert_eq!(
            a.modification,
            StaticMod::GrantKeywords(vec![Keyword::Flying, Keyword::Vigilance])
        );
    }

    #[test]
    fn pronome_dentro_da_condicao_atras() {
        // "it's attacking" retoma o sujeito do corpo, que aqui é a própria fonte.
        let a = compile("~ has first strike as long as it's attacking");
        assert_eq!(
            a.condition,
            Condition::Matches(ObjRef::SelfObject, Filter::And(vec![Filter::Attacking, Filter::Any]))
        );
    }

    #[test]
    fn texto_guardado_e_o_paragrafo_inteiro() {
        let par = "as long as you control a forest, ~ gets +1/+1";
        assert_eq!(compile(par).text, par);
    }

    #[test]
    fn recusa_o_que_o_ir_nao_expressa() {
        // Não há `Filter` para "tem algo anexado" nem para "é monstruosa", e
        // contagem de valores DISTINTOS não é `Value::Count`. Compilar qualquer
        // uma das três daria carta jogável que mente em partida.
        recusa("as long as ~ is equipped, ~ gets +1/+1");
        recusa("as long as ~ is monstrous, ~ has trample");
        recusa("as long as there are five or more mana values among cards in your graveyard, ~ gets +2/+2");
        // Duração de efeito de resolução, não condição de estática (CR 611.2).
        recusa("as long as ~ remains on the battlefield, ~ gets +1/+1");
    }

    /// Reescrito em 21/08/2026: a premissa expirou, não regrediu.
    ///
    /// O teste afirmava que "+1/+0 e toque mortal" tinha de ser RECUSADO, porque
    /// o despachante só sabia devolver UMA habilidade por parágrafo. Desde que
    /// `parse_static` devolve `Vec<Ability>`, as duas modificações cabem, e
    /// `pt_bonus_com_palavra_chave` as emite em separado — que é como
    /// `engine/layers.rs` as aplica de qualquer jeito (camada 7c e camada 6).
    ///
    /// O que continua valendo é a metade DE VERDADE da premissa antiga: meia
    /// conjunção é pior que nenhuma. Por isso o que se exige agora é que a
    /// palavra-chave desconhecida derrube o parágrafo inteiro em vez de deixar
    /// passar só o bônus.
    #[test]
    fn modificacao_dupla_vira_duas_habilidades() {
        let (pt, kw) = duas("as long as you control an artifact, ~ gets +1/+0 and has deathtouch");
        assert_eq!(pt.modification, StaticMod::ModifyPT(Value::Const(1), Value::Const(0)));
        assert_eq!(kw.modification, StaticMod::GrantKeywords(vec![Keyword::Deathtouch]));
        assert_eq!(pt.condition, kw.condition, "a condição vale para as duas metades");

        // "bushido 2" cumpria este papel até a rodada 17 — ver o comentário
        // de `palavra_chave_desconhecida_derruba_o_paragrafo_inteiro`.
        recusa("as long as you control an artifact, ~ gets +1/+0 and has fading 3");
    }

    /// Trawler Drake (catálogo real, medido em 24/08/2026): texto normalizado
    /// por `text.rs` troca "this creature" por "~" antes de chegar aqui — é
    /// esse o formato que `compile` recebe, igual aos demais testes do módulo.
    #[test]
    fn oleo_da_propria_fonte_vira_bonus_por_marcador() {
        let a = compile("~ gets +1/+1 for each oil counter on it");
        assert_eq!(
            a.modification,
            StaticMod::ModifyPT(
                Value::CountersOn(ObjRef::SelfObject, CounterKind::Named("oil".to_string())),
                Value::CountersOn(ObjRef::SelfObject, CounterKind::Named("oil".to_string())),
            )
        );
        assert_eq!(a.affects, Selector::battlefield(Filter::IsSelf));
    }

    /// Sigil of Distinction (catálogo real): o objeto que ganha o bônus
    /// (criatura equipada) e o objeto que carrega o marcador (o próprio
    /// Equipment) são diferentes — por isso `counted_on` não pode assumir
    /// `subject_obj`, tem de resolver "this equipment" à parte.
    #[test]
    fn marcador_no_equipamento_conta_separado_de_quem_recebe_o_bonus() {
        let a = compile("equipped creature gets +1/+1 for each charge counter on this equipment");
        assert_eq!(
            a.modification,
            StaticMod::ModifyPT(
                Value::CountersOn(ObjRef::SelfObject, CounterKind::Charge),
                Value::CountersOn(ObjRef::SelfObject, CounterKind::Charge),
            )
        );
        assert_eq!(a.affects, Selector::battlefield(Filter::AttachedHost));
    }

    /// Fator diferente de 1 não pode desaparecer da árvore: "+2/+2 for each"
    /// tem de multiplicar, não só repetir a contagem.
    #[test]
    fn fator_maior_que_um_multiplica_a_contagem() {
        let a = compile("~ gets +2/+2 for each +1/+1 counter on it");
        let contagem = Value::CountersOn(ObjRef::SelfObject, CounterKind::PlusOnePlusOne);
        assert_eq!(
            a.modification,
            StaticMod::ModifyPT(
                Value::Mul(Box::new(Value::Const(2)), Box::new(contagem.clone())),
                Value::Mul(Box::new(Value::Const(2)), Box::new(contagem)),
            )
        );
    }
}

/// Testes das duas capacidades de 28/08/2026: P/T que soma a QUANTIDADE de
/// objetos que casam um filtro (`pt_bonus_per_selector`), e desconto de
/// lançamento com o mesmo desenho (`spell_cost_modifier` estendida). Módulo
/// próprio, e não dentro de `as_long_as_tests`, pelo mesmo motivo de
/// `quantidade_tests` em `amount.rs`: sessão que edita `parse_static` em
/// paralelo não pode colidir num `mod` que já existia antes dela chegar.
#[cfg(test)]
mod pt_e_custo_por_contagem_tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]
    use super::*;
    use mtg_core::types::CardType;

    fn estatica(par: &str) -> StaticAbility {
        match parse_static(par, par).as_deref() {
            Ok([Ability::Static(a)]) => a.clone(),
            other => panic!("não compilou como estática única: {other:?}"),
        }
    }

    fn recusa(par: &str) {
        assert!(
            parse_static(par, par).map_or(true, |found| found.is_empty()),
            "compilou o que o motor não executa: {par}"
        );
    }

    /// Nim Lasher, Salvage Slasher, Mephitic Ooze e Nim Shrieker (catálogo
    /// real, 28/08/2026): o mesmo texto exato, uma criatura Phyrexian que
    /// cresce com o total de artefatos do controlador. `engine/query::eval_value`
    /// já sabe contar `Value::Count`; faltava o parser ler "for each <X> you
    /// control" fora do caso de marcador.
    #[test]
    fn bonus_por_quantidade_de_objetos_no_campo() {
        let a = estatica("~ gets +1/+0 for each artifact you control");
        let esperado = Selector::battlefield(Filter::HasType(CardType::Artifact)).yours();
        assert_eq!(
            a.modification,
            StaticMod::ModifyPT(Value::Count(esperado.clone()), Value::Const(0))
        );
        assert_eq!(a.affects, Selector::battlefield(Filter::IsSelf));
    }

    /// Borderland Behemoth: "other Giant" exclui a própria fonte do controle —
    /// sem `Filter::IsOther` a criatura contaria a si mesma, e o bônus real
    /// seria sempre um a menos do que o texto promete.
    #[test]
    fn bonus_exclui_a_propria_fonte_com_other() {
        let a = estatica("~ gets +4/+4 for each other giant you control");
        let esperado = Selector::battlefield(Filter::And(vec![
            Filter::IsOther,
            Filter::HasSubtype("Giant".to_string()),
        ]))
        .yours();
        let contagem = Value::Count(esperado);
        assert_eq!(
            a.modification,
            StaticMod::ModifyPT(
                Value::Mul(Box::new(Value::Const(4)), Box::new(contagem.clone())),
                Value::Mul(Box::new(Value::Const(4)), Box::new(contagem)),
            )
        );
    }

    /// Knight of the Reliquary: a zona muda para cemitério quando a cauda diz
    /// "in your graveyard" — mesma disciplina de `graveyard_condition`, só que
    /// para produzir `Value`, não `Condition`.
    #[test]
    fn bonus_conta_no_cemiterio() {
        let a = estatica("~ gets +1/+1 for each land card in your graveyard");
        let esperado = Selector {
            zone: ZoneScope::Graveyard,
            filter: Filter::And(vec![Filter::HasType(CardType::Land), Filter::Any]),
            owner_scope: Some(PlayerRef::You),
            max: None,
        };
        assert_eq!(a.modification, StaticMod::ModifyPT(Value::Count(esperado.clone()), Value::Count(esperado)));
    }

    /// Sintagma que a família `selector` não sabe ler continua derrubando o
    /// parágrafo, não imprimindo uma criatura que não cresce do jeito certo.
    #[test]
    fn recusa_o_que_o_seletor_nao_expressa() {
        // Contagem de CORES do objeto, não de objetos que casam filtro.
        recusa("~ gets +1/+1 for each of its colors");
        // "attached to it" não é filtro que `parse_filter_phrase` resolve —
        // não existe `Filter` para "objetos anexados a X" na direção reversa
        // de `AttachedHost`.
        recusa("equipped creature gets +1/+1 for each equipment attached to it");
    }

    /// Brighthearth Banneret / Ballyrush Banneret / Stonybrook Banneret
    /// (catálogo real): duas cabeças de "spells", uma por alternativa. Sem a
    /// normalização em `spell_filter`, "elemental spells and warrior" sobrava
    /// com o "spells" da primeira parcela e a alternativa inteira reprovava.
    #[test]
    fn desconto_com_duas_cabecas_de_spells() {
        let a = estatica("elemental spells and warrior spells you cast cost {1} less to cast");
        assert_eq!(
            a.modification,
            StaticMod::CostReduction(
                Value::Const(1),
                Filter::And(vec![
                    Filter::Or(vec![
                        Filter::HasSubtype("Elemental".to_string()),
                        Filter::HasSubtype("Warrior".to_string()),
                    ]),
                    Filter::ControlledBy(PlayerRef::You),
                ])
            )
        );
    }

    /// Spectacle Mage e parentes: qualificador de mana value depois de "you
    /// cast", emprestado do mesmo léxico de `QUALIFIER_RULES` que já resolve
    /// "with power 2 or less" em seletor de campo de batalha.
    #[test]
    fn desconto_com_qualificador_de_mana_value() {
        let a = estatica("spells you cast with mana value 5 or greater cost {1} less to cast");
        assert_eq!(
            a.modification,
            StaticMod::CostReduction(
                Value::Const(1),
                Filter::And(vec![
                    Filter::And(vec![Filter::Any, Filter::ManaValueAtLeast(5)]),
                    Filter::ControlledBy(PlayerRef::You),
                ])
            )
        );
    }

    /// Hamza, Guardian of Arashin: o desconto varia com a QUANTIDADE de
    /// criaturas com +1/+1 — mesmo léxico de seletor de
    /// `pt_bonus_per_selector`, só que multiplicando o desconto em vez do P/T.
    #[test]
    fn desconto_varia_com_quantidade_de_criaturas() {
        let a = estatica(
            "creature spells you cast cost {1} less to cast for each creature you control with a +1/+1 counter on it",
        );
        let selector = Selector {
            zone: ZoneScope::Battlefield,
            filter: Filter::And(vec![
                Filter::HasType(CardType::Creature),
                Filter::HasCounter(mtg_core::types::CounterKind::PlusOnePlusOne),
            ]),
            owner_scope: Some(PlayerRef::You),
            max: None,
        };
        assert_eq!(
            a.modification,
            StaticMod::CostReduction(
                Value::Count(selector),
                Filter::And(vec![Filter::HasType(CardType::Creature), Filter::ControlledBy(PlayerRef::You)])
            )
        );
    }

    /// Animar, Soul of Elements / Mindsplice Apparatus: o desconto varia com
    /// marcador na PRÓPRIA fonte da habilidade — `ObjRef::SelfObject` aqui é o
    /// permanente que concede o desconto, nunca a mágica que está sendo paga,
    /// porque `cast::cost_delta` avalia `eval_value` com `ctx.source` = o
    /// permanente, não o objeto na pilha.
    #[test]
    fn desconto_varia_com_marcador_na_propria_fonte() {
        let a = estatica(
            "instant and sorcery spells you cast cost {1} less to cast for each oil counter on this artifact",
        );
        assert_eq!(
            a.modification,
            StaticMod::CostReduction(
                Value::CountersOn(ObjRef::SelfObject, mtg_core::types::CounterKind::Named("oil".to_string())),
                Filter::And(vec![
                    Filter::Or(vec![Filter::HasType(CardType::Instant), Filter::HasType(CardType::Sorcery)]),
                    Filter::ControlledBy(PlayerRef::You),
                ])
            )
        );
    }

    /// Kethis, the Hidden Hand (catálogo real): supertipo, não tipo de carta —
    /// `spell_card_type` nunca reconheceria "legendary" porque `CardType` não
    /// tem essa variante (CR 205.4a a separa em `Supertype`).
    #[test]
    fn desconto_por_supertipo_lendario() {
        let a = estatica("legendary spells you cast cost {1} less to cast");
        assert_eq!(
            a.modification,
            StaticMod::CostReduction(
                Value::Const(1),
                Filter::And(vec![
                    Filter::HasSupertype(mtg_core::types::Supertype::Legendary),
                    Filter::ControlledBy(PlayerRef::You),
                ])
            )
        );
    }

    /// "This spell costs {N} less to cast" continua fora, mesmo depois da
    /// extensão: `cast::cost_delta` só varre permanentes no campo de batalha, e
    /// a mágica que dá o próprio desconto nunca é um permanente enquanto está
    /// sendo paga. Compilar isto imprimiria uma carta que cobra o preço cheio e
    /// mente no log — texto normalizado NÃO troca "this spell" por "~"
    /// (`SELF_PHRASES` em `text.rs` não inclui "spell"), então nem chega a
    /// competir com o resto da família.
    #[test]
    fn recusa_desconto_autorreferente_da_propria_magica() {
        recusa("this spell costs {1} less to cast for each artifact you control");
    }

    /// Basking Capybara (catálogo real, Duskmourn): "Descend 4 — " é palavra
    /// de habilidade com nível impresso, e `text::strip_ability_word` só
    /// reconhece "descend" sozinho — "descend 4" sobrava e derrubava a carta
    /// inteira antes de qualquer regra de `as_long_as` rodar.
    #[test]
    fn descend_com_nivel_perde_o_prefixo_e_compila_a_condicao() {
        let par = "descend 4 \u{2014} ~ gets +3/+0 as long as there are four or more permanent cards in your graveyard";
        let a = estatica(par);
        assert_eq!(a.modification, StaticMod::ModifyPT(Value::Const(3), Value::Const(0)));
        let cemiterio = Selector {
            zone: ZoneScope::Graveyard,
            // "permanent cards" não pode virar `Filter::Any`: o cemitério tem
            // instantâneo e feitiço também, e nenhum dos dois é permanente
            // (CR 110.1). `graveyard_noun_filter` expande para os seis tipos.
            filter: graveyard_permanent_card_filter(),
            owner_scope: Some(PlayerRef::You),
            max: None,
        };
        assert_eq!(a.condition, Condition::Compare(Value::Count(cemiterio), Cmp::Ge, Value::Const(4)));
        // O texto guardado é o parágrafo inteiro impresso, "Descend 4" incluso:
        // é o que a UI mostra, e cortar o prefixo do texto seria imprimir carta
        // diferente da que o jogador tem na mão.
        assert_eq!(a.text, par);
    }

    /// Angrath's Ambusher (catálogo real): `selector::SUBTYPES` exclui nome de
    /// planeswalker de propósito, então "an Angrath planeswalker" reprovava em
    /// `parse_selector_phrase` e a condição inteira caía. O fallback só entra
    /// quando o léxico normal falha — subtipo COMUM continua pelo caminho de
    /// sempre, provado pelo segundo `compile` da mesma função.
    #[test]
    fn planeswalker_pelo_nome_do_personagem() {
        let a = estatica("~ gets +2/+0 as long as you control an angrath planeswalker");
        let esperado = Selector {
            zone: ZoneScope::Battlefield,
            filter: Filter::And(vec![
                Filter::HasType(CardType::Planeswalker),
                Filter::HasSubtype("Angrath".to_string()),
            ]),
            owner_scope: Some(PlayerRef::You),
            max: None,
        };
        assert_eq!(a.condition, Condition::Exists(esperado));
        assert_eq!(a.modification, StaticMod::ModifyPT(Value::Const(2), Value::Const(0)));

        // Subtipo comum continua pelo léxico normal de seletor, sem passar
        // pelo fallback — "elf" está em `selector::SUBTYPES`.
        let b = estatica("~ gets +1/+1 as long as you control an elf");
        assert_eq!(
            b.condition,
            Condition::Exists(Selector::battlefield(Filter::HasSubtype("Elf".to_string())).yours())
        );
    }

    /// Frase com mais de uma palavra antes de "planeswalker" não é nome de
    /// personagem — recusar é mais seguro que adivinhar qual palavra é o nome.
    #[test]
    fn planeswalker_com_frase_composta_nao_e_nome() {
        recusa("~ gets +1/+1 as long as you control a legendary planeswalker with loyalty 5");
    }

    /// Ramunap Hydra (catálogo real): "there is a X in your graveyard" é a
    /// forma de EXISTÊNCIA (zero ou um) que `graveyard_condition` não cobria —
    /// aquela função só lê contagem ("seven or more"). "Desert" está na lista
    /// fechada de subtipo de `selector::SUBTYPES`.
    #[test]
    fn existencia_de_carta_no_cemiterio() {
        let a = estatica("~ gets +1/+1 as long as there is a desert card in your graveyard");
        let esperado = Selector {
            zone: ZoneScope::Graveyard,
            filter: Filter::And(vec![Filter::HasSubtype("Desert".to_string()), Filter::Any]),
            owner_scope: Some(PlayerRef::You),
            max: None,
        };
        assert_eq!(a.condition, Condition::Exists(esperado));

        // "there's" (contração) é a mesma condição, forma abreviada.
        let b = estatica("~ gets +1/+1 as long as there's a desert card in your graveyard");
        assert_eq!(a.condition, b.condition);
    }

    /// Homarid / Tidal Influence (catálogo real): "there is exactly one/there
    /// are exactly three ... counter(s) on ~" é a MESMA contagem de marcador
    /// de `counter_condition`, só que sem sujeito — a introdução impessoal
    /// "there is/are" no lugar de "~ has".
    #[test]
    fn contagem_impessoal_de_marcador_na_propria_fonte() {
        let a = estatica("as long as there is exactly one tide counter on ~, it gets -1/-1");
        assert_eq!(
            a.condition,
            Condition::Compare(
                Value::CountersOn(ObjRef::SelfObject, mtg_core::types::CounterKind::Named("tide".to_string())),
                Cmp::Eq,
                Value::Const(1)
            )
        );
        assert_eq!(a.modification, StaticMod::ModifyPT(Value::Const(-1), Value::Const(-1)));

        let b = estatica("as long as there are exactly three tide counters on ~, it gets +1/+1");
        assert_eq!(
            b.condition,
            Condition::Compare(
                Value::CountersOn(ObjRef::SelfObject, mtg_core::types::CounterKind::Named("tide".to_string())),
                Cmp::Eq,
                Value::Const(3)
            )
        );
    }

    /// "Lesson" não está na lista fechada de subtipo (`selector::SUBTYPES`
    /// exclui palavra vista em menos de oito cartas) — a condição tem de
    /// continuar reprovando, não adivinhar um filtro mais largo do que o
    /// texto pede.
    #[test]
    fn existencia_com_subtipo_desconhecido_nao_compila() {
        recusa("~ gets +1/+1 as long as there's a lesson card in your graveyard");
    }

    /// "descend" sem nível não é frase real de nenhuma carta impressa — a
    /// função tem de devolver o parágrafo intacto em vez de cortar algo que
    /// não é o prefixo esperado, senão uma frase que por acaso começa com
    /// "descend " perderia texto por engano.
    #[test]
    fn descend_sem_travessao_nao_e_cortado() {
        recusa("descend into the depths");
    }
}

/// Testes das três capacidades de 28/08/2026: P/T fixo de camada 7b
/// (`set_pt`, `StaticMod::SetPT`), a mesma existência de cemitério com o
/// sujeito à frente ("X is in your graveyard" em vez de "there is X"), e a
/// negação "no opponent controls X". Módulo próprio pelo mesmo motivo de
/// `pt_e_custo_por_contagem_tests`: sessão que edita `parse_static` em
/// paralelo não pode colidir num `mod` que já existia antes dela chegar.
#[cfg(test)]
mod pt_fixo_e_condicao_tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]
    use super::*;

    fn compile(par: &str) -> StaticAbility {
        match parse_static(par, par).as_deref() {
            Ok([Ability::Static(a)]) => a.clone(),
            other => panic!("não compilou como estática única: {other:?}"),
        }
    }

    fn duas(par: &str) -> (StaticAbility, StaticAbility) {
        match parse_static(par, par).as_deref() {
            Ok([Ability::Static(a), Ability::Static(b)]) => (a.clone(), b.clone()),
            other => panic!("não compilou como DUAS estáticas: {other:?}"),
        }
    }

    fn recusa(par: &str) {
        assert!(
            parse_static(par, par).map_or(true, |found| found.is_empty()),
            "compilou o que o motor não executa: {par}"
        );
    }

    /// Reduce in Stature / Illusory Wrappings (catálogo real): P/T fixo
    /// isolado, sem conjunção nenhuma. `StaticMod::SetPT` já é lido pela
    /// camada 7b em `engine/layers.rs` — só faltava o parser emiti-lo.
    #[test]
    fn pt_fixo_isolado() {
        let a = compile("enchanted creature has base power and toughness 0/2");
        assert_eq!(a.modification, StaticMod::SetPT(Value::Const(0), Value::Const(2)));
        assert_eq!(a.affects, Selector::battlefield(Filter::AttachedHost));
    }

    /// Almost Perfect (catálogo real): P/T fixo e palavra-chave no mesmo
    /// parágrafo viram DUAS habilidades, mesma disciplina de
    /// `pt_bonus_com_palavra_chave` — camadas diferentes (7b e 6), aplicadas
    /// em separado por `engine/layers.rs`.
    #[test]
    fn pt_fixo_com_palavra_chave() {
        let (pt, kw) = duas("enchanted creature has base power and toughness 9/10 and has indestructible");
        assert_eq!(pt.modification, StaticMod::SetPT(Value::Const(9), Value::Const(10)));
        assert_eq!(kw.modification, StaticMod::GrantKeywords(vec![Keyword::Indestructible]));
        assert_eq!(pt.affects, Selector::battlefield(Filter::AttachedHost));
    }

    /// Kudo, King Among Bears (catálogo real): P/T fixo e tipo NOMEADO (não o
    /// sentinela "chosen type" de `e_o_tipo_escolhido`) no mesmo parágrafo.
    #[test]
    fn pt_fixo_com_tipo_nomeado() {
        let (pt, ty) =
            duas("other creatures have base power and toughness 2/2 and are bears in addition to their other types");
        let esperado = Selector::battlefield(Filter::And(vec![Filter::IsOther, Filter::HasType(CardType::Creature)]));
        assert_eq!(pt.affects, esperado);
        assert_eq!(pt.modification, StaticMod::SetPT(Value::Const(2), Value::Const(2)));
        assert_eq!(
            ty.modification,
            StaticMod::AddTypes(TypeLine {
                supertypes: Vec::new(),
                types: Vec::new(),
                subtypes: vec!["Bear".to_string()],
            })
        );
    }

    /// Palavra-chave que o IR não tem (não existe `Keyword::Wither`) derruba
    /// o parágrafo inteiro — tudo-ou-nada, mesma disciplina de
    /// `pt_bonus_com_palavra_chave`. Emitir só o P/T imprimiria uma criatura
    /// fixa e sem a habilidade extra, carta diferente da impressa.
    #[test]
    fn pt_fixo_com_palavra_chave_desconhecida_derruba_o_paragrafo() {
        recusa("~ has base power and toughness 1/1 and has wither");
    }

    /// Tipo fora do vocabulário fechado (`spell_card_type`/`subtype_of`)
    /// também derruba o parágrafo inteiro, pelo mesmo motivo.
    #[test]
    fn pt_fixo_com_tipo_desconhecido_derruba_o_paragrafo() {
        recusa("~ have base power and toughness 1/1 and are widgets in addition to their other types");
    }

    /// Doc Ock, Sinister Scientist (catálogo real): P/T fixo dentro de "as
    /// long as" — a condição já era suportada (contagem de cemitério), só
    /// faltava o corpo aceitar `set_pt` além de bônus e palavra-chave.
    #[test]
    fn pt_fixo_dentro_de_as_long_as() {
        let a = compile("as long as there are eight or more cards in your graveyard, ~ has base power and toughness 8/8");
        assert_eq!(a.modification, StaticMod::SetPT(Value::Const(8), Value::Const(8)));
        let cemiterio = Selector {
            zone: ZoneScope::Graveyard,
            filter: Filter::Any,
            owner_scope: Some(PlayerRef::You),
            max: None,
        };
        assert_eq!(a.condition, Condition::Compare(Value::Count(cemiterio), Cmp::Ge, Value::Const(8)));
    }

    /// Windwright Mage (catálogo real): a mesma existência de cemitério de
    /// `graveyard_existence`, com o sujeito à FRENTE ("X is in your
    /// graveyard") em vez da introdução impessoal "there is X in your
    /// graveyard" — `object_condition` nunca alcançava esta forma porque
    /// `condition_subject` só resolve "~"/"enchanted X"/"equipped X", e "an
    /// artifact card" não é nenhum dos três.
    #[test]
    fn existencia_de_cemiterio_com_sujeito_a_frente() {
        let a = compile("~ has flying as long as an artifact card is in your graveyard");
        let esperado = Selector {
            zone: ZoneScope::Graveyard,
            filter: Filter::And(vec![Filter::HasType(CardType::Artifact), Filter::Any]),
            owner_scope: Some(PlayerRef::You),
            max: None,
        };
        assert_eq!(a.condition, Condition::Exists(esperado));
        assert_eq!(a.modification, StaticMod::GrantKeywords(vec![Keyword::Flying]));
    }

    /// Kavu Runner (catálogo real): "no opponent controls X" tem o "no" ANTES
    /// do jogador, ao contrário de "you control no X" — `control_condition`
    /// só lê o segundo formato, por isso este precisa de um prefixo próprio.
    #[test]
    fn nenhum_oponente_controla() {
        let a = compile("~ has haste as long as no opponent controls a white or blue creature");
        let esperado = Selector {
            zone: ZoneScope::Battlefield,
            filter: Filter::Or(vec![
                Filter::And(vec![Filter::HasColor(mtg_core::mana::Color::White), Filter::HasType(CardType::Creature)]),
                Filter::And(vec![Filter::HasColor(mtg_core::mana::Color::Blue), Filter::HasType(CardType::Creature)]),
            ]),
            owner_scope: Some(PlayerRef::Opponents),
            max: None,
        };
        assert_eq!(a.condition, Condition::Not(Box::new(Condition::Exists(esperado))));
    }
}

/// Testes de 28/08/2026 (rodada 3): P/T que soma cartas na MÃO de um
/// jogador, não objetos em campo — `pt_bonus_per_selector` estendida com
/// `hand_count_value`. Módulo próprio pelo mesmo motivo dos anteriores: sessão
/// que edita `parse_static` em paralelo não pode colidir num `mod` que já
/// existia antes dela chegar.
#[cfg(test)]
mod pt_por_mao_tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]
    use super::*;

    fn estatica(par: &str) -> StaticAbility {
        match parse_static(par, par).as_deref() {
            Ok([Ability::Static(a)]) => a.clone(),
            other => panic!("não compilou como estática única: {other:?}"),
        }
    }

    fn recusa(par: &str) {
        assert!(
            parse_static(par, par).map_or(true, |found| found.is_empty()),
            "compilou o que o motor não executa: {par}"
        );
    }

    /// Empyrial Plate / Empyrial Armor (catálogo real): a mesma frase, uma em
    /// Equipment e outra em Aura — `Value::CardsInHandOf(PlayerRef::You)` já é
    /// lido por `engine/query::eval_value`, faltava só o parser reconhecer
    /// "card in your hand" como quantidade e não como seletor de campo.
    #[test]
    fn bonus_por_cartas_na_propria_mao() {
        let a = estatica("equipped creature gets +1/+1 for each card in your hand");
        assert_eq!(
            a.modification,
            StaticMod::ModifyPT(
                Value::CardsInHandOf(PlayerRef::You),
                Value::CardsInHandOf(PlayerRef::You)
            )
        );
        assert_eq!(a.affects, Selector::battlefield(Filter::AttachedHost));

        let b = estatica("enchanted creature gets +1/+1 for each card in your hand");
        assert_eq!(b.modification, a.modification);
    }

    /// Dread Slag / Grim Strider (catálogo real): a própria fonte, com sinal
    /// negativo — o fator diferente de 1 continua multiplicando a contagem,
    /// mesma disciplina de `fator_maior_que_um_multiplica_a_contagem`.
    #[test]
    fn bonus_negativo_por_cartas_na_mao_com_fator() {
        let a = estatica("~ gets -4/-4 for each card in your hand");
        let mao = Value::CardsInHandOf(PlayerRef::You);
        assert_eq!(
            a.modification,
            StaticMod::ModifyPT(
                Value::Mul(Box::new(Value::Const(-4)), Box::new(mao.clone())),
                Value::Mul(Box::new(Value::Const(-4)), Box::new(mao)),
            )
        );
        assert_eq!(a.affects, Selector::battlefield(Filter::IsSelf));
    }

    /// Enemy of Enlightenment (catálogo real): "opponents' hands", plural —
    /// `PlayerRef::Opponents` já soma TODOS os oponentes dentro de
    /// `eval_value`, então multiplayer não precisa de variante nova.
    #[test]
    fn bonus_por_cartas_na_mao_dos_oponentes() {
        // Fator -1 continua passando por `Mul`, mesma disciplina de
        // `bonus_negativo_por_cartas_na_mao_com_fator`: só 0 e 1 escapam dela.
        let a = estatica("~ gets -1/-1 for each card in your opponents' hands");
        let mao = Value::CardsInHandOf(PlayerRef::Opponents);
        assert_eq!(
            a.modification,
            StaticMod::ModifyPT(
                Value::Mul(Box::new(Value::Const(-1)), Box::new(mao.clone())),
                Value::Mul(Box::new(Value::Const(-1)), Box::new(mao)),
            )
        );

        // Singular e a forma "opponent's" (mesa de dois) são a mesma variante.
        let b = estatica("~ gets -1/-1 for each card in your opponent's hand");
        assert_eq!(a.modification, b.modification);
    }

    /// Righteous Authority (catálogo real): "its controller's hand" retoma a
    /// criatura ENCANTADA, não o controlador da Aura — `condition_subject`
    /// resolve "enchanted creature" para `ObjRef::Attached`, e
    /// `PlayerRef::ControllerOf` around ele é quem `resolve_players` já sabe
    /// ler (`engine/query.rs`).
    #[test]
    fn bonus_por_cartas_na_mao_do_controlador_do_hospedeiro() {
        let a = estatica("enchanted creature gets +1/+1 for each card in its controller's hand");
        assert_eq!(
            a.modification,
            StaticMod::ModifyPT(
                Value::CardsInHandOf(PlayerRef::ControllerOf(Box::new(ObjRef::Attached))),
                Value::CardsInHandOf(PlayerRef::ControllerOf(Box::new(ObjRef::Attached))),
            )
        );
    }

    /// Nyxathid (catálogo real): "the chosen player's hand" não tem
    /// `PlayerRef` nenhum que resolva "o jogador escolhido" — recusar é mais
    /// seguro que confundir com "its controller" ou com "you".
    ///
    /// Sujeito plural também recusa a forma "its": "creatures you control"
    /// não é UM objeto, e `condition_subject` corretamente não resolve pronome
    /// nenhum para um filtro coletivo.
    #[test]
    fn recusa_pronome_sem_antecedente_resolvivel() {
        recusa("~ gets -1/-1 for each card in the chosen player's hand");
        recusa("creatures you control get +1/+1 for each card in its controller's hand");
    }
}

/// Testes de 28/08/2026 (rodada 3): P/T combinado com evasão estática
/// (`pt_bonus_com_restricao_de_bloqueio`) — terceira modificação da mesma
/// família de `pt_bonus_com_palavra_chave`. Módulo próprio pelo mesmo motivo
/// dos anteriores.
#[cfg(test)]
mod pt_e_evasao_tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]
    use super::*;

    fn duas(par: &str) -> (StaticAbility, StaticAbility) {
        match parse_static(par, par).as_deref() {
            Ok([Ability::Static(a), Ability::Static(b)]) => (a.clone(), b.clone()),
            other => panic!("não compilou como DUAS estáticas: {other:?}"),
        }
    }

    fn recusa(par: &str) {
        assert!(
            parse_static(par, par).map_or(true, |found| found.is_empty()),
            "compilou o que o motor não executa: {par}"
        );
    }

    /// Aether Tunnel / Cryptic Coat (catálogo real): a forma sem cauda
    /// nenhuma — evasão total, mesmo `StaticMod` de [`cant_be_blocked`].
    #[test]
    fn bonus_e_evasao_total() {
        let (pt, ev) = duas("enchanted creature gets +1/+0 and can't be blocked");
        assert_eq!(pt.modification, StaticMod::ModifyPT(Value::Const(1), Value::Const(0)));
        assert_eq!(ev.modification, StaticMod::CantBeBlocked);
        assert_eq!(pt.affects, Selector::battlefield(Filter::AttachedHost));
        assert_eq!(ev.affects, pt.affects);

        // "equipped" e verbo no plural também passam pelo mesmo caminho.
        let (pt2, _) = duas("spiders you control get +1/+1 and can't be blocked by creatures with defender");
        assert_eq!(pt2.modification, StaticMod::ModifyPT(Value::Const(1), Value::Const(1)));
    }

    /// Dust Corona / Skyblinder Staff (catálogo real): "by X" fecha a porta
    /// para quem casa com X — mesma polaridade de `cant_be_blocked`.
    #[test]
    fn bonus_e_evasao_por_tipo_de_bloqueador() {
        let (_, ev) = duas("enchanted creature gets +2/+0 and can't be blocked by creatures with flying");
        assert_eq!(
            ev.modification,
            StaticMod::CantBeBlockedExceptBy(Filter::Not(Box::new(Filter::HasKeyword(Keyword::Flying))))
        );
    }

    /// Treetop Bracers / Saddle of the Cavalier (catálogo real): "except by
    /// X" abre exclusivamente para quem casa — inclui o qualificador de
    /// poder/resistência que `block_creature_qualifier` já resolve.
    #[test]
    fn bonus_e_evasao_except_by() {
        let (_, ev) = duas("equipped creature gets +3/+3 and can't be blocked by creatures with power 3 or less");
        assert_eq!(
            ev.modification,
            StaticMod::CantBeBlockedExceptBy(Filter::Not(Box::new(Filter::PowerAtMost(3))))
        );

        let (_, ev2) =
            duas("enchanted creature gets +1/+1 and can't be blocked except by creatures with flying");
        assert_eq!(
            ev2.modification,
            StaticMod::CantBeBlockedExceptBy(Filter::HasKeyword(Keyword::Flying))
        );
    }

    /// A condição do "as long as" vale para as DUAS metades, mesma disciplina
    /// de `conjuncao_dentro_de_as_long_as` — o corpo desta família passa pelo
    /// mesmo `run_static_rules` que tenta `regras_de_conjuncao` primeiro.
    /// Vortex Runner / Jace's Sentinel / Ichor Synthesizer (catálogo real).
    #[test]
    fn bonus_e_evasao_dentro_de_as_long_as() {
        let par = "as long as you control eight or more lands, ~ gets +1/+0 and can't be blocked";
        let (pt, ev) = duas(par);
        let esperada = Condition::Compare(
            Value::Count(Selector::battlefield(Filter::HasType(CardType::Land)).yours()),
            Cmp::Ge,
            Value::Const(8),
        );
        assert_eq!(pt.condition, esperada);
        assert_eq!(ev.condition, esperada);
        assert_eq!(ev.modification, StaticMod::CantBeBlocked);
    }

    /// "by more than one creature" não é restrição de QUEM bloqueia — é
    /// restrição de QUANTIDADE, que `CantBeBlockedExceptBy` não modela.
    /// Compilar só o P/T e descartar a evasão imprimiria uma criatura maior
    /// e sem a proteção que o oráculo promete — tudo-ou-nada, mesma
    /// disciplina do resto do módulo.
    #[test]
    fn recusa_restricao_de_quantidade_de_bloqueadores() {
        recusa("equipped creature gets +1/+1 and can't be blocked by more than one creature");
        // Cauda que não é nem "by" nem "except by" também recusa, em vez de
        // imprimir uma criatura maior sem a condição de bloqueio prometida.
        recusa("enchanted creature gets +2/+2 and can't be blocked unless it's attacking its owner");
    }
}

/// Testes de 28/08/2026 (rodada 3): condição de turno (CR 500.9) escrita como
/// preâmbulo fixo ("during your turn, ..." / "during turns other than
/// yours, ...") em vez de "as long as" — `during_turn`. Módulo próprio pelo
/// mesmo motivo dos anteriores.
#[cfg(test)]
mod durante_o_turno_tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]
    use super::*;

    fn compile(par: &str) -> StaticAbility {
        match parse_static(par, par).as_deref() {
            Ok([Ability::Static(a)]) => a.clone(),
            other => panic!("não compilou como estática única: {other:?}"),
        }
    }

    fn recusa(par: &str) {
        assert!(
            parse_static(par, par).map_or(true, |found| found.is_empty()),
            "compilou o que o motor não executa: {par}"
        );
    }

    /// Mesa Lynx (catálogo real): "this creature" já virou "~" na
    /// normalização, mesmo formato que os demais testes do módulo recebem.
    #[test]
    fn bonus_fora_do_proprio_turno() {
        let a = compile("during turns other than yours, ~ gets +0/+2");
        assert_eq!(a.modification, StaticMod::ModifyPT(Value::Const(0), Value::Const(2)));
        assert_eq!(a.condition, Condition::Not(Box::new(Condition::IsYourTurn)));
    }

    /// Glory of Warfare (catálogo real): a MESMA condição no sentido
    /// positivo, sujeito plural.
    #[test]
    fn bonus_no_proprio_turno() {
        let a = compile("during your turn, creatures you control get +2/+0");
        assert_eq!(a.modification, StaticMod::ModifyPT(Value::Const(2), Value::Const(0)));
        assert_eq!(a.condition, Condition::IsYourTurn);
        assert_eq!(a.affects, Selector::battlefield(Filter::HasType(CardType::Creature)).yours());
    }

    /// Naiad of Hidden Coves (catálogo real): o corpo passa pelas MESMAS
    /// regras cruas de `as_long_as` — aqui é `spell_cost_modifier`, não
    /// bônus de P/T, provando que `during_turn` não duplica vocabulário.
    #[test]
    fn desconto_de_custo_fora_do_proprio_turno() {
        let a = compile("during turns other than yours, spells you cast cost {1} less to cast");
        assert_eq!(
            a.modification,
            StaticMod::CostReduction(
                Value::Const(1),
                Filter::And(vec![Filter::Any, Filter::ControlledBy(PlayerRef::You)])
            ),
        );
        assert_eq!(a.condition, Condition::Not(Box::new(Condition::IsYourTurn)));
    }

    /// "During turns other than yours" sem corpo reconhecido continua caindo
    /// no motivo genérico — o preâmbulo por si só não é habilidade nenhuma.
    #[test]
    fn recusa_corpo_nao_reconhecido() {
        recusa("during your turn, this artifact is a 2/3 gargoyle artifact creature with flying");
    }
}

/// Testes de 28/08/2026 (rodada 3): P/T combinado com restrição de combate
/// booleana (`pt_bonus_com_restricao_de_combate`) — quarta modificação da
/// mesma família de `pt_bonus_com_palavra_chave`. Módulo próprio pelo mesmo
/// motivo dos anteriores.
#[cfg(test)]
mod pt_e_restricao_de_combate_tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]
    use super::*;

    fn duas(par: &str) -> (StaticAbility, StaticAbility) {
        match parse_static(par, par).as_deref() {
            Ok([Ability::Static(a), Ability::Static(b)]) => (a.clone(), b.clone()),
            other => panic!("não compilou como DUAS estáticas: {other:?}"),
        }
    }

    fn recusa(par: &str) {
        assert!(
            parse_static(par, par).map_or(true, |found| found.is_empty()),
            "compilou o que o motor não executa: {par}"
        );
    }

    /// Gnarled Scarhide / Copper Carapace (catálogo real): a mesma frase, uma
    /// em Aura e outra em Equipment.
    #[test]
    fn bonus_e_nao_pode_bloquear() {
        let (pt, cb) = duas("enchanted creature gets +2/+1 and can't block");
        assert_eq!(pt.modification, StaticMod::ModifyPT(Value::Const(2), Value::Const(1)));
        assert_eq!(cb.modification, StaticMod::CantBlock);
        assert_eq!(pt.affects, Selector::battlefield(Filter::AttachedHost));
        assert_eq!(cb.affects, pt.affects);
    }

    /// Cagemail (catálogo real): a mesma família, restrição de ataque em vez
    /// de bloqueio.
    #[test]
    fn bonus_e_nao_pode_atacar() {
        let (pt, ca) = duas("enchanted creature gets +2/+2 and can't attack");
        assert_eq!(pt.modification, StaticMod::ModifyPT(Value::Const(2), Value::Const(2)));
        assert_eq!(ca.modification, StaticMod::CantAttack);
    }

    /// Childhood Horror / Putrid Imp (catálogo real): a condição do "as long
    /// as" vale para as DUAS metades, mesma disciplina de
    /// `bonus_e_evasao_dentro_de_as_long_as`.
    #[test]
    fn bonus_e_restricao_dentro_de_as_long_as() {
        let par = "as long as there are seven or more cards in your graveyard, ~ gets +2/+2 and can't block";
        let (pt, cb) = duas(par);
        let cemiterio = Selector {
            zone: ZoneScope::Graveyard,
            filter: Filter::Any,
            owner_scope: Some(PlayerRef::You),
            max: None,
        };
        let esperada = Condition::Compare(Value::Count(cemiterio), Cmp::Ge, Value::Const(7));
        assert_eq!(pt.condition, esperada);
        assert_eq!(cb.condition, esperada);
        assert_eq!(cb.modification, StaticMod::CantBlock);
    }

    /// Sightless Brawler / o ciclo Vow of ... (catálogo real): "alone" e "you
    /// or planeswalkers you control" não são a restrição BOOLEANA que
    /// `CantAttack` modela — o motor não tem "can't attack except X", e
    /// compilar como restrição total imprimiria uma criatura mais fraca do
    /// que a carta promete (ela ainda pode atacar, só não sozinha/não certos
    /// alvos).
    #[test]
    fn recusa_restricao_de_combate_qualificada() {
        recusa("enchanted creature gets +3/+2 and can't attack alone");
        recusa("enchanted creature gets +2/+2 and can't attack you or planeswalkers you control");
    }
}

/// Testes de 29/08/2026 (rodada de "during"/"as long as"): condição "~
/// entered this turn" — CR 302.6, sickness de invocação já modelada por
/// `Filter::SummoningSick` no motor. `object_condition` faltava só reconhecer
/// o VERBO "entered" — os outros dois ramos da mesma função só leem "is"/
/// "has".
#[cfg(test)]
mod entrou_neste_turno_tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]
    use super::*;

    fn compile(par: &str) -> StaticAbility {
        match parse_static(par, par).as_deref() {
            Ok([Ability::Static(a)]) => a.clone(),
            other => panic!("não compilou como estática única: {other:?}"),
        }
    }

    fn recusa(par: &str) {
        assert!(
            parse_static(par, par).map_or(true, |found| found.is_empty()),
            "compilou o que o motor não executa: {par}"
        );
    }

    /// Crew Captain (catálogo real): forma SUFIXO — "it" retoma "this
    /// creature", já virado "~" pelo corpo antes do "as long as".
    #[test]
    fn indestrutivel_se_entrou_neste_turno() {
        let a = compile("~ has indestructible as long as it entered this turn");
        assert_eq!(a.modification, StaticMod::GrantKeywords(vec![Keyword::Indestructible]));
        assert_eq!(a.condition, Condition::Matches(ObjRef::SelfObject, Filter::SummoningSick));
    }

    /// Thrasta, Tempest's Roar / Zurgo and Ojutai (catálogo real): mesma
    /// forma, outra palavra-chave — prova que a condição não está amarrada a
    /// "indestructible".
    #[test]
    fn hexproof_se_entrou_neste_turno() {
        let a = compile("~ has hexproof as long as it entered this turn");
        assert_eq!(a.modification, StaticMod::GrantKeywords(vec![Keyword::Hexproof]));
        assert_eq!(a.condition, Condition::Matches(ObjRef::SelfObject, Filter::SummoningSick));
    }

    /// Shardmage's Rescue (catálogo real): forma PREFIXO, e o corpo fala de
    /// OUTRO objeto (`enchanted creature`, o `Attached`) — a condição é sobre
    /// a própria Aura, o efeito é sobre quem ela encanta. As duas metades não
    /// precisam do mesmo antecedente.
    #[test]
    fn aura_concede_hexproof_se_ela_mesma_entrou_neste_turno() {
        let a = compile("as long as ~ entered this turn, enchanted creature has hexproof");
        assert_eq!(a.affects, Selector::battlefield(Filter::AttachedHost));
        assert_eq!(a.modification, StaticMod::GrantKeywords(vec![Keyword::Hexproof]));
        assert_eq!(a.condition, Condition::Matches(ObjRef::SelfObject, Filter::SummoningSick));
    }

    /// Keldon Strike Team (catálogo real): "entered the battlefield this
    /// turn" por extenso, não a forma curta "entered this turn" — sufixo
    /// diferente, mesmo `Filter`.
    #[test]
    fn keyword_plural_se_entrou_no_campo_neste_turno() {
        let a = compile("as long as ~ entered the battlefield this turn, creatures you control have haste");
        assert_eq!(a.affects, Selector::battlefield(Filter::HasType(CardType::Creature)).yours());
        assert_eq!(a.modification, StaticMod::GrantKeywords(vec![Keyword::Haste]));
        assert_eq!(a.condition, Condition::Matches(ObjRef::SelfObject, Filter::SummoningSick));
    }

    /// "it attacked this turn" / "it hasn't dealt damage yet" continuam sem
    /// `Filter` correspondente no IR — recusar é o certo, não aproximar para
    /// `SummoningSick`, que descreveria uma condição diferente da impressa.
    #[test]
    fn nao_confunde_com_outros_estados_de_turno() {
        recusa("~ has indestructible as long as it attacked this turn");
        recusa("~ has hexproof as long as it hasn't dealt damage yet");
    }
}

/// Testes de 29/08/2026 (rodada de "during"/"as long as"): condição
/// EXISTENCIAL sobre um CONJUNTO ("a Foo you control is BAR"), distinta de
/// `object_condition` — aquela só resolve antecedente FIXO ("~"/"enchanted
/// X"). `Condition::Exists` e `Filter::Attacking`/`Filter::Untapped` já
/// existiam nos dois lados (parser teria de reconhecer, motor já executa);
/// faltava a frase.
#[cfg(test)]
mod existe_um_no_estado_tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]
    use super::*;

    fn compile(par: &str) -> StaticAbility {
        match parse_static(par, par).as_deref() {
            Ok([Ability::Static(a)]) => a.clone(),
            other => panic!("não compilou como estática única: {other:?}"),
        }
    }

    fn recusa(par: &str) {
        assert!(
            parse_static(par, par).map_or(true, |found| found.is_empty()),
            "compilou o que o motor não executa: {par}"
        );
    }

    /// Sanwell, Avenger Ace (catálogo real): "an artifact creature you
    /// control is attacking" não é UM objeto fixo — é "existe algum". Errar
    /// isso para `Matches` nem compilaria (`condition_subject` não conhece
    /// sujeito comum nenhum), então o risco aqui é o oposto: não reconhecer.
    #[test]
    fn previne_dano_enquanto_existe_artefato_atacando() {
        let a = compile(
            "as long as an artifact creature you control is attacking, prevent all damage that would be dealt to ~",
        );
        let esperado = Selector::battlefield(Filter::And(vec![
            Filter::And(vec![Filter::HasType(CardType::Artifact), Filter::HasType(CardType::Creature)]),
            // `state_filter` sempre repõe "permanent" para o adjetivo solo
            // ("attacking" -> "attacking permanent") — o mesmo caminho que já
            // produz `Filter::And([Attacking, Any])` no teste de
            // `object_condition` para "it's attacking" (ver `Filter::Any`
            // sobrando dali). Documentado aqui em vez de reescrito porque
            // simplificar essa reposição é mudar `state_filter` para todo
            // chamador, fora do escopo desta rodada.
            Filter::And(vec![Filter::Attacking, Filter::Any]),
        ]))
        .yours();
        assert_eq!(a.condition, Condition::Exists(esperado));
        assert_eq!(a.modification, StaticMod::PreventAllDamage);
    }

    /// Guarda contra rouba-frase: sujeito comum sem dono explícito não pode
    /// virar seletor de jogador nenhum por acaso — "a creature is attacking"
    /// (sem "you control") ainda tem de reconhecer, mas SEM travar o dono, e
    /// isto prova que a ausência de "you control" não quebra a função nem
    /// produz `owner_scope` inventado.
    #[test]
    fn sem_dono_explicito_nao_inventa_controlador() {
        let a = compile("~ has hexproof as long as a creature is untapped");
        let esperado = Selector::battlefield(Filter::And(vec![
            Filter::HasType(CardType::Creature),
            Filter::And(vec![Filter::Untapped, Filter::Any]),
        ]));
        assert_eq!(a.condition, Condition::Exists(esperado));
    }

    /// Antecedente fixo continua indo por `object_condition`/`Matches`, não
    /// por esta forma nova: garante que a ordem de tentativa (`object_condition`
    /// primeiro) não regrediu nenhum dos testes antigos da família.
    #[test]
    fn antecedente_fixo_continua_sendo_matches_nao_exists() {
        let a = compile("~ gets +4/+8 as long as ~ is untapped");
        assert_eq!(
            a.condition,
            Condition::Matches(ObjRef::SelfObject, Filter::And(vec![Filter::Untapped, Filter::Any]))
        );
    }

    /// Predicado que `state_filter` não reconhece continua reprovando — o
    /// vocabulário fechado de `parse_condition` não vira mais permissivo por
    /// causa desta forma nova.
    #[test]
    fn predicado_desconhecido_continua_recusando() {
        recusa("~ gets +1/+1 as long as a creature you control is monstrous");
    }

    /// Earth Surge (catálogo real, achado medindo o ganho desta rodada):
    /// "Each land gets +2/+2 as long as it's a creature" — o "it" retoma
    /// "each land", o MESMO conjunto que recebe o bônus, não um conjunto
    /// alheio como o de Sanwell acima. Virar `Exists` global imprimiria
    /// bônus em terreno NENHUM-criatura só porque outro terreno em algum
    /// canto do campo é criatura — `split_condition` recusa a troca de
    /// pronome para sujeito plural/quantificado de propósito (ver o
    /// comentário lá), e o parágrafo tem de continuar reprovando.
    #[test]
    fn nao_vira_existencial_global_quando_pronome_retoma_o_proprio_afeta() {
        recusa("each land gets +2/+2 as long as it's a creature");
    }
}

/// Testes de 29/08/2026 (rodada de "during"/"as long as"): "there are no
/// cards in your <zona>" — contagem ZERO de graveyard/library, distinta de
/// `graveyard_condition` (que só lê "seven or more"/"three or fewer").
#[cfg(test)]
mod zero_cartas_na_zona_tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]
    use super::*;

    fn compile(par: &str) -> StaticAbility {
        match parse_static(par, par).as_deref() {
            Ok([Ability::Static(a)]) => a.clone(),
            other => panic!("não compilou como estática única: {other:?}"),
        }
    }

    fn duas(par: &str) -> (StaticAbility, StaticAbility) {
        match parse_static(par, par).as_deref() {
            Ok([Ability::Static(a), Ability::Static(b)]) => (a.clone(), b.clone()),
            other => panic!("não compilou como DUAS estáticas: {other:?}"),
        }
    }

    fn recusa(par: &str) {
        assert!(
            parse_static(par, par).map_or(true, |found| found.is_empty()),
            "compilou o que o motor não executa: {par}"
        );
    }

    /// Gorilla Titan (catálogo real): a carta inteira vira jogável com esta
    /// regra — o único outro parágrafo é "Trample", palavra-chave sozinha.
    #[test]
    fn bonus_sem_cartas_no_cemiterio() {
        let a = compile("~ gets +4/+4 as long as there are no cards in your graveyard");
        assert_eq!(a.modification, StaticMod::ModifyPT(Value::Const(4), Value::Const(4)));
        let cemiterio =
            Selector { zone: ZoneScope::Graveyard, filter: Filter::Any, owner_scope: Some(PlayerRef::You), max: None };
        assert_eq!(a.condition, Condition::Not(Box::new(Condition::Exists(cemiterio))));
    }

    /// Living Conundrum (catálogo real): a mesma contagem zero, agora sobre a
    /// LIBRARY — zona que `graveyard_condition`/`graveyard_existence` nunca
    /// alcançam, e corpo em conjunção (P/T fixo + duas palavras-chave).
    #[test]
    fn pt_fixo_e_palavras_chave_sem_cartas_na_biblioteca() {
        let par =
            "as long as there are no cards in your library, ~ has base power and toughness 10/10 and has flying and vigilance";
        let (pt, kw) = duas(par);
        let biblioteca =
            Selector { zone: ZoneScope::Library, filter: Filter::Any, owner_scope: Some(PlayerRef::You), max: None };
        let esperada = Condition::Not(Box::new(Condition::Exists(biblioteca)));
        assert_eq!(pt.modification, StaticMod::SetPT(Value::Const(10), Value::Const(10)));
        assert_eq!(kw.modification, StaticMod::GrantKeywords(vec![Keyword::Flying, Keyword::Vigilance]));
        assert_eq!(pt.condition, esperada);
        assert_eq!(kw.condition, esperada);
    }

    /// Zona fora do vocabulário fechado ("hand"/"exile") continua recusando —
    /// `zero_cards_condition` não generaliza para qualquer palavra depois de
    /// "in your ".
    #[test]
    fn zona_desconhecida_continua_recusando() {
        recusa("~ gets +1/+1 as long as there are no cards in your hand");
        recusa("~ gets +1/+1 as long as there are no cards in your exile");
    }
}
