//! Família **efeito com sujeito jogador**: comprar, ganhar vida, descartar,
//! moer, sacrificar.
//!
//! O despachante resolve o sujeito uma vez só e entrega a cada reconhecedor o
//! `PlayerRef` já pronto e o que sobrou da frase. Imperativo sem sujeito
//! ("Draw a card.") fala com o controlador, e é por isso que a lista de
//! reconhecedores aceita tanto "draws " quanto "draw ".
//!
//! Efeito novo = uma função aqui + uma linha em `PLAYER_RULES`.

use mtg_core::ir::{ColorPool, Effect, Filter, PlayerRef, Selector, Value, ZoneScope};

use crate::parse::{parse_mana_cost, Parsed};

use super::amount::{parse_amount, parse_card_count, split_count};
use super::registry;
use super::selector::{parse_filter_phrase, parse_player_phrase, parse_selector_phrase};
use super::targets::Targets;

/// Frases cujo sujeito é jogador: "you draw a card", "each opponent loses 2 life".
pub(super) fn parse_player_sentence(s: &str, t: &mut Targets) -> Parsed<Option<Effect>> {
    // Lista fechada e em fatia, não em array de tamanho fixo: sujeito novo é uma
    // linha, e o tamanho escrito à mão só servia para quebrar a compilação de
    // quem acrescentasse um.
    //
    // As formas anáforicas ("that player", "its controller") só resolvem quando
    // uma frase anterior já escolheu o antecedente; sem ele `parse_player_phrase`
    // devolve `None`, o laço segue para o próximo sujeito e a frase acaba
    // reprovando — que é o certo, porque pronome sem antecedente não aponta
    // para jogador nenhum.
    const SUBJECTS: &[&str] = &[
        "you ",
        "target player ",
        "target opponent ",
        "each opponent ",
        "each player ",
        "~'s controller ",
        "that player ",
        "its controller ",
        "its owner ",
        "that creature's controller ",
        // "defending player" nomeia o jogador do EVENTO de ataque (CR 506.4d),
        // não um alvo nem um genitivo — por isso fica fora de
        // `parse_player_phrase`, que só resolve as duas famílias, e vira
        // `PlayerRef::TriggerPlayer` direto aqui. Fora de gatilho de ataque o
        // motor resolve a variante para lista vazia (`query.rs`), então uma
        // carta que use a frase fora desse contexto só perde o efeito — não
        // troca de alvo por engano.
        "defending player ",
    ];
    let mut found: Option<(PlayerRef, &str)> = None;
    for &subject in SUBJECTS {
        if let Some(rest) = s.strip_prefix(subject) {
            let who = if subject == "defending player " {
                PlayerRef::TriggerPlayer
            } else {
                match parse_player_phrase(subject.trim(), t)? {
                    Some(p) => p,
                    None => continue,
                }
            };
            found = Some((who, rest.trim()));
            break;
        }
    }
    // Imperativo sem sujeito ("Draw a card.") fala com o controlador.
    let (player, rest) = match found {
        Some(x) => x,
        None => (PlayerRef::You, s),
    };

    // O clone existe porque `PlayerRef::ControllerOf` carrega um `Box`: cada
    // reconhecedor recebe o sujeito por valor para poder embuti-lo no `Effect`,
    // e o próximo da fila precisa do sujeito intacto.
    for &rule in registry::PLAYER_RULES {
        if let Some(effect) = rule(player.clone(), rest, t)? {
            return Ok(Some(effect));
        }
    }
    Ok(None)
}

pub(super) fn draw(player: PlayerRef, rest: &str, _t: &mut Targets) -> Parsed<Option<Effect>> {
    for verb in ["draws ", "draw "] {
        if let Some(count_text) = rest.strip_prefix(verb) {
            let count = parse_card_count(count_text)?;
            return Ok(Some(Effect::DrawCards { count, player }));
        }
    }
    Ok(None)
}

pub(super) fn gain_life(player: PlayerRef, rest: &str, _t: &mut Targets) -> Parsed<Option<Effect>> {
    for verb in ["gains ", "gain "] {
        if let Some(rest) = rest.strip_prefix(verb) {
            if let Some(amount) = parse_life_amount(rest) {
                return Ok(Some(Effect::GainLife { amount: amount?, player }));
            }
        }
    }
    Ok(None)
}

pub(super) fn lose_life(player: PlayerRef, rest: &str, _t: &mut Targets) -> Parsed<Option<Effect>> {
    for verb in ["loses ", "lose "] {
        if let Some(rest) = rest.strip_prefix(verb) {
            if let Some(amount) = parse_life_amount(rest) {
                return Ok(Some(Effect::LoseLife { amount: amount?, player }));
            }
        }
    }
    Ok(None)
}

/// Quantidade de vida escrita depois do verbo, nas três formas que o oráculo
/// usa: "2 life", "life equal to <quantidade>" e "N life for each <conjunto>".
///
/// `None` quer dizer "não é frase de vida", e é o que mantém "gain control of
/// target creature" seguindo para o próximo reconhecedor — ela entra aqui pelo
/// mesmo verbo "gain ". `Some(Err)` quer dizer que é frase de vida e a
/// quantidade não cabe no IR, e aí a carta reprova em vez de ganhar outro
/// número.
fn parse_life_amount(rest: &str) -> Option<Parsed<Value>> {
    if let Some(counted) = rest.strip_prefix("life equal to ") {
        return Some(parse_amount(counted));
    }
    if let Some((each, set)) = rest.split_once(" life for each ") {
        return Some(life_for_each(each, set));
    }
    let n = rest.strip_suffix(" life")?;
    Some(parse_amount(n))
}

/// "2 life for each artifact you control" — o número da frente multiplica o
/// tamanho do conjunto.
///
/// A contagem sai de `parse_amount` pelo prefixo canônico "the number of ":
/// quem conta conjunto é `amount`, e reescrever a contagem aqui daria duas
/// gramáticas para o mesmo sintagma — é assim que "creatures you control" passa
/// a valer uma coisa na vida e outra na compra.
fn life_for_each(each: &str, set: &str) -> Parsed<Value> {
    let count = parse_amount(&format!("the number of {set}"))?;
    match parse_amount(each)? {
        Value::Const(1) => Ok(count),
        other => Ok(Value::Mul(Box::new(other), Box::new(count))),
    }
}

/// "Add {R}{R}." e "Add one mana of any color." — mana que vai para a reserva
/// do jogador na resolução.
///
/// Habilidade de mana ("{T}: Add {G}") **não** passa por aqui:
/// `parse_mana_ability` vem antes em `ABILITY_RULES` e a captura como
/// `Ability::Mana`, que é a única forma que o motor enxerga como fonte para
/// pagar custo. O que sobra para este reconhecedor é mana de mágica ("Seismic
/// Spike") e de habilidade disparada ("When this creature enters, add one mana
/// of any color").
///
/// As formas aceitas são um subconjunto exato das que `parse_mana_production`
/// aceita, e isso é de propósito: forma que só este lado lesse viraria
/// habilidade ativada com mana na pilha mesmo quando a de mana daria conta.
///
/// Fica de fora "add two mana of any one color": `AddManaAnyColor` escolhe a cor
/// de cada mana separadamente, e as duas do texto são obrigatoriamente da mesma.
pub(super) fn add_mana(player: PlayerRef, rest: &str, _t: &mut Targets) -> Parsed<Option<Effect>> {
    let Some(what) = rest.strip_prefix("add ") else {
        return Ok(None);
    };
    let what = what.trim();
    if what == "one mana of any color" {
        return Ok(Some(Effect::AddManaAnyColor { count: Value::c(1), player }));
    }
    if let Some(effect) = restricted_pool_mana(what, &player) {
        return Ok(Some(effect));
    }
    // Erro aqui é "não é esta frase", não reprovação: "add {r} for each goblin
    // on the battlefield" tem símbolo no começo e contagem no fim, e o IR ainda
    // não tem símbolo com quantidade — deixar a carta de fora é o certo.
    let Ok(cost) = parse_mana_cost(what) else {
        return Ok(None);
    };
    if cost.symbols.is_empty() {
        return Ok(None);
    }
    Ok(Some(Effect::AddMana { symbols: cost.symbols, player }))
}

/// "Add one mana of any color that a land you control could produce." e "Add
/// one mana of any color among legendary creatures and planeswalkers you
/// control." — cardápio de [`ColorPool`] em vez das cinco cores.
///
/// Fellwar Stone, Exotic Orchard, Reflecting Pool, Star Compass, Mox Amber: no
/// oráculo estas são habilidades DE MANA (CR 605.1a) — mas `ManaProduction`
/// ainda não tem a variante restrita para carregar o cardápio (item de peso
/// 22 do plano desta rodada, fora deste escopo: exige mexer no solucionador
/// de mana que as ~8.500 cartas jogáveis usam). `parse_mana_ability`
/// (`activated.rs`) já reprova essas frases e a habilidade cai para
/// `parse_activated`, que normalmente recusaria por CR 605.1a (mana sem alvo
/// não pode ir para a pilha) — a exceção que deixa passar está lá, ao lado
/// desta função, e a compila como ativada comum. Pior regra (usa a pilha, o
/// bot não soma como fonte para pagar custo) mas ainda produz o mana certo
/// quando o jogador ativa — melhor que a carta não fazer nada.
///
/// `None` para a forma anafórica — "that land could produce" (Benthic
/// Explorers), "the sacrificed land could produce" (Squandered Resources) —
/// que aponta para um objeto ESPECÍFICO escolhido no custo de ativação, não
/// para um conjunto do tabuleiro. `parse_pool_selector` já recusa essas por
/// não terem dono explícito na frase; compilar "that land" como "qualquer
/// terreno de qualquer lado da mesa" daria cor a mais do que a carta produz.
fn restricted_pool_mana(what: &str, player: &PlayerRef) -> Option<Effect> {
    for prefix in ["one mana of any color ", "one mana of any type "] {
        let Some(tail) = what.strip_prefix(prefix) else { continue };
        let pool = if let Some(phrase) = tail.strip_suffix(" could produce") {
            let phrase = phrase.strip_prefix("that ")?;
            ColorPool::CouldProduce(parse_pool_selector(phrase)?)
        } else if let Some(phrase) = tail.strip_prefix("among ") {
            ColorPool::ColorsOf(parse_pool_selector(phrase)?)
        } else {
            continue;
        };
        return Some(Effect::AddManaRestricted { count: Value::c(1), player: player.clone(), pool });
    }
    None
}

/// Seletor do cardápio: campo de batalha por padrão ("a land you control"),
/// cemitério quando a frase termina em "in your graveyard" ("legendary
/// creature cards in your graveyard", The Grey Havens).
///
/// Exige DONO explícito (`owner_scope` preenchido) de propósito — ver o motivo
/// em [`restricted_pool_mana`]. Toda carta do catálogo com cardápio de verdade
/// diz "you control"/"an opponent controls"/"in your graveyard"; quem não diz
/// é a forma anafórica que este seletor precisa recusar.
fn parse_pool_selector(phrase: &str) -> Option<Selector> {
    let selector = match phrase.strip_suffix(" in your graveyard") {
        Some(head) => Selector {
            zone: ZoneScope::Graveyard,
            filter: parse_filter_phrase(head).ok()?.filter,
            owner_scope: Some(PlayerRef::You),
            max: None,
        },
        None => parse_selector_phrase(phrase).ok()?,
    };
    selector.owner_scope.is_some().then_some(selector)
}

pub(super) fn discard(player: PlayerRef, rest: &str, _t: &mut Targets) -> Parsed<Option<Effect>> {
    for verb in ["discards ", "discard "] {
        if let Some(rest) = rest.strip_prefix(verb) {
            let count = parse_card_count(rest)?;
            return Ok(Some(Effect::Discard {
                count,
                player,
                filter: Filter::Any,
                random: rest.ends_with("at random"),
            }));
        }
    }
    Ok(None)
}

pub(super) fn mill(player: PlayerRef, rest: &str, _t: &mut Targets) -> Parsed<Option<Effect>> {
    for verb in ["mills ", "mill "] {
        if let Some(rest) = rest.strip_prefix(verb) {
            let count = parse_card_count(rest)?;
            return Ok(Some(Effect::Mill { count, player }));
        }
    }
    Ok(None)
}

pub(super) fn scry(player: PlayerRef, rest: &str, _t: &mut Targets) -> Parsed<Option<Effect>> {
    let Some(n) = rest.strip_prefix("scry ") else {
        return Ok(None);
    };
    Ok(Some(Effect::Scry { count: parse_amount(n)?, player }))
}

pub(super) fn surveil(player: PlayerRef, rest: &str, _t: &mut Targets) -> Parsed<Option<Effect>> {
    let Some(n) = rest.strip_prefix("surveil ") else {
        return Ok(None);
    };
    Ok(Some(Effect::Surveil { count: parse_amount(n)?, player }))
}

pub(super) fn sacrifice(player: PlayerRef, rest: &str, _t: &mut Targets) -> Parsed<Option<Effect>> {
    for verb in ["sacrifices ", "sacrifice "] {
        if let Some(rest) = rest.strip_prefix(verb) {
            let (count, phrase) = split_count(rest);
            let filter = parse_filter_phrase(phrase)?;
            return Ok(Some(Effect::Sacrifice {
                player,
                count: Value::Const(count as i32),
                filter: filter.filter,
            }));
        }
    }
    Ok(None)
}

pub(super) fn win_game(player: PlayerRef, rest: &str, _t: &mut Targets) -> Parsed<Option<Effect>> {
    if rest != "wins the game" && rest != "win the game" {
        return Ok(None);
    }
    Ok(Some(Effect::WinGame { player }))
}

pub(super) fn lose_game(player: PlayerRef, rest: &str, _t: &mut Targets) -> Parsed<Option<Effect>> {
    if rest != "loses the game" && rest != "lose the game" {
        return Ok(None);
    }
    Ok(Some(Effect::LoseGame { player }))
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]
    //! `parse_player_sentence` é a porta da frente da família inteira — os
    //! testes entram por ela, não pelos reconhecedores, pela mesma razão de
    //! `compile::tests`: o que tem de continuar valendo é a frase, não o
    //! caminho interno que a reconhece.
    use super::*;

    fn efeito(s: &str) -> Effect {
        let mut t = Targets::default();
        parse_player_sentence(s, &mut t)
            .expect("frase reprovou")
            .unwrap_or_else(|| panic!("frase não virou efeito: {s}"))
    }

    /// "defending player discards a card" — recorte de Shrieking Specter
    /// (`data/catalog.db`, `unsupported_reason` era literalmente esta frase
    /// antes da entrada em `SUBJECTS`). O sujeito precisa virar
    /// `PlayerRef::TriggerPlayer`, não `Opponents`: numa mesa de quatro,
    /// `Opponents` cobraria dos três, e só um deles é quem defendeu o ataque.
    #[test]
    fn jogador_defensor_vira_trigger_player() {
        assert_eq!(
            efeito("defending player discards a card"),
            Effect::Discard {
                count: Value::Const(1),
                player: PlayerRef::TriggerPlayer,
                filter: Filter::Any,
                random: false,
            }
        );
    }

    /// Mesmo sujeito, outro verbo da família — recorte de Silent Skimmer.
    /// Prova que a entrada em `SUBJECTS` alimenta `PLAYER_RULES` inteiro, não
    /// só o reconhecedor testado acima.
    #[test]
    fn jogador_defensor_perde_vida() {
        assert_eq!(
            efeito("defending player loses 2 life"),
            Effect::LoseLife { amount: Value::Const(2), player: PlayerRef::TriggerPlayer }
        );
    }

    /// Recorte de Thraximundar: sacrifício com contagem e filtro, para provar
    /// que o sujeito novo não colide com o resto da frase.
    #[test]
    fn jogador_defensor_sacrifica_com_filtro() {
        assert_eq!(
            efeito("defending player sacrifices a creature of their choice"),
            Effect::Sacrifice {
                player: PlayerRef::TriggerPlayer,
                count: Value::Const(1),
                filter: Filter::HasType(mtg_core::types::CardType::Creature),
            }
        );
    }

    /// Recorte de Run Afoul e Clip Wings: "of their choice" também aparece no
    /// MEIO do sintagma, com um qualificador depois dela ("with flying") — não
    /// só no fim, que era o único caso que `parse_filter_phrase` já cortava.
    /// Antes de 24/08/2026 a frase inteira reprovava com o motivo absurdo
    /// `substantivo 'of'`.
    #[test]
    fn escolha_no_meio_do_sintagma_com_qualificador_depois() {
        assert_eq!(
            efeito("defending player sacrifices a creature of their choice with flying"),
            Effect::Sacrifice {
                player: PlayerRef::TriggerPlayer,
                count: Value::Const(1),
                filter: Filter::And(vec![
                    Filter::HasType(mtg_core::types::CardType::Creature),
                    Filter::HasKeyword(mtg_core::ir::Keyword::Flying),
                ]),
            }
        );
    }
}
