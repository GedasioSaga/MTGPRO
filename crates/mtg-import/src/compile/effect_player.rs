//! Família **efeito com sujeito jogador**: comprar, ganhar vida, descartar,
//! moer, sacrificar.
//!
//! O despachante resolve o sujeito uma vez só e entrega a cada reconhecedor o
//! `PlayerRef` já pronto e o que sobrou da frase. Imperativo sem sujeito
//! ("Draw a card.") fala com o controlador, e é por isso que a lista de
//! reconhecedores aceita tanto "draws " quanto "draw ".
//!
//! Efeito novo = uma função aqui + uma linha em `PLAYER_RULES`.

use mtg_core::ir::{Effect, Filter, PlayerRef, Value};

use crate::parse::{parse_mana_cost, Parsed};

use super::amount::{parse_amount, parse_card_count, split_count};
use super::registry;
use super::selector::{parse_filter_phrase, parse_player_phrase};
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
    ];
    let mut found: Option<(PlayerRef, &str)> = None;
    for &subject in SUBJECTS {
        if let Some(rest) = s.strip_prefix(subject) {
            let who = match parse_player_phrase(subject.trim(), t)? {
                Some(p) => p,
                None => continue,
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
