//! Família cartas da biblioteca e da mão: `Discard`, `Mill`, `Scry`,
//! `Surveil`.
//!
//! O jogador segue a regra de `getTargetPlayers` do Forge: `ValidTgts$`,
//! senão `Defined$`, senão quem ativa (`PlayerRef::You`). As quantidades têm os
//! padrões do Java: `NumCards$` de `Discard`/`Mill`, `ScryNum$` e `Amount$` de
//! `Surveil` valem 1 quando ausentes.
//!
//! Formas medidas no compilador (`compile/effect_player.rs`): "discard a card"
//! é `Discard{Const(1), You, Any, random: false}`; "discard a card at random"
//! liga `random`; "discard your hand" é `Discard{CardsInHandOf(You), You, Any,
//! false}` (`compile/amount.rs`); "mill N", "scry N" e "surveil N" são o efeito
//! de mesmo nome com `count` e `player`.
use mtg_core::ir::{Effect, Filter, PlayerRef, Value};

use super::dano_vida::jogador_do_efeito;
use crate::coletor::Coletor;
use crate::expr::count;
use crate::params::Params;
use crate::recusa::Recusa;

/// `Discard` nos três modos que o IR diz sem escolha de terceiro:
///
/// - `TgtChoose`: quem descarta escolhe (`random: false`);
/// - `Random`: ao acaso (`random: true`);
/// - `Hand`: a mão inteira, contada na resolução (`CardsInHandOf`).
///
/// `RevealYouChoose`/`LookYouChoose` (quem controla escolhe na mão revelada),
/// `RevealDiscardAll`, `Defined` (cartas definidas) e afins recusam com a peça
/// `API:Discard/Mode`. Também recusam, por não serem consumidos, `Optional$`,
/// `AnyNumber$`, `UnlessType$` e `DiscardValid$` (o filtro existe no IR, mas
/// sem regra ainda).
pub fn discard<'s>(p: &mut Params<'s>, col: &mut Coletor<'s>) -> Result<Effect, Recusa> {
    let modo = p.exigir("Mode")?;
    let random = match modo {
        "TgtChoose" => false,
        "Random" => true,
        "Hand" => return descartar_a_mao(p, col),
        outro => return Err(p.recusa("Mode", format!("modo de descarte '{outro}' sem regra no tradutor ainda"))),
    };
    let count = quantidade_ou_um(p, "NumCards", col)?;
    let player = jogador_do_efeito(p, col)?;
    Ok(Effect::Discard { count, player, filter: Filter::Any, random })
}

/// "Discard your hand" / "target player discards their hand".
///
/// `CardsInHandOf(p)` é avaliado UMA vez antes do laço por jogador
/// (`engine/resolve.rs`, braço `Discard`) e soma as mãos de todos os
/// jogadores que `p` nomeia. Para um jogador só, é exatamente a mão dele; para
/// `Each`/`Opponents` a soma passaria do tamanho de cada mão — o descarte ainda
/// esvaziaria todas, mas o número "produzido" (`ChosenNumber`, "if you do")
/// seria o do último jogador. Por isso só jogador único entra.
fn descartar_a_mao<'s>(p: &mut Params<'s>, col: &mut Coletor<'s>) -> Result<Effect, Recusa> {
    if p.tomar("NumCards").is_some() {
        return Err(p.recusa("NumCards", "quantidade junto com descartar a mão inteira"));
    }
    let player = jogador_do_efeito(p, col)?;
    if !matches!(player, PlayerRef::You | PlayerRef::Target(_)) {
        return Err(p.recusa("Mode", format!("descartar a mão de '{player:?}': só jogador único tem forma provada")));
    }
    Ok(Effect::Discard { count: Value::CardsInHandOf(player.clone()), player, filter: Filter::Any, random: false })
}

pub fn mill<'s>(p: &mut Params<'s>, col: &mut Coletor<'s>) -> Result<Effect, Recusa> {
    let count = quantidade_ou_um(p, "NumCards", col)?;
    let player = jogador_do_efeito(p, col)?;
    Ok(Effect::Mill { count, player })
}

pub fn scry<'s>(p: &mut Params<'s>, col: &mut Coletor<'s>) -> Result<Effect, Recusa> {
    let count = quantidade_ou_um(p, "ScryNum", col)?;
    let player = jogador_do_efeito(p, col)?;
    Ok(Effect::Scry { count, player })
}

pub fn surveil<'s>(p: &mut Params<'s>, col: &mut Coletor<'s>) -> Result<Effect, Recusa> {
    let count = quantidade_ou_um(p, "Amount", col)?;
    let player = jogador_do_efeito(p, col)?;
    Ok(Effect::Surveil { count, player })
}

/// Quantidade do parâmetro, ou 1 quando ele não vem (padrão do Java).
fn quantidade_ou_um<'s>(p: &mut Params<'s>, chave: &str, col: &mut Coletor<'s>) -> Result<Value, Recusa> {
    match p.tomar(chave) {
        Some(v) => count::quantidade(v, col),
        None => Ok(Value::Const(1)),
    }
}
