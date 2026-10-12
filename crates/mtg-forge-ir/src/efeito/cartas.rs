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
use mtg_core::ir::{Effect, Filter, ObjRef, PlayerRef, Selector, TargetKind, TargetSpec, Value, ZoneScope};

use super::dano_vida::jogador_do_efeito;
use crate::coletor::Coletor;
use crate::expr::{count, valid};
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
        "RevealYouChoose" => return revelar_e_voce_escolhe(p, col),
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

/// "Target opponent reveals their hand. You choose a [nonland] card from it.
/// That player discards that card." (Duress, Coercion, Brainbite).
///
/// A forma do compilador (`compile/effect_player.rs`, família Thoughtseize):
/// `Reveal` da mão do jogador, `ChooseFromZone` (quem controla escolhe, e a
/// escolha vai para `ctx.remembered`) e `DiscardObject{Remembered(0)}`.
///
/// Só um jogador-ALVO: com `Each`/`Opponents` o `ChooseFromZone` escolheria UMA
/// carta entre todas as mãos, não uma por jogador. Só uma carta (`NumCards$`
/// ausente ou 1): "choose two cards" seria outra forma. O índice 0 de
/// `Remembered` só vale se nada antes, na mesma resolução, lembrar algo — quem
/// garante é [`conferir_lembranca`], chamado sobre a face inteira.
fn revelar_e_voce_escolhe<'s>(p: &mut Params<'s>, col: &mut Coletor<'s>) -> Result<Effect, Recusa> {
    match p.tomar("NumCards") {
        None | Some("1") => {}
        Some(v) => return Err(p.recusa("NumCards", format!("escolher '{v}' cartas da mão revelada: sem forma no IR"))),
    }
    let filtro = match p.tomar("DiscardValid") {
        None => Filter::Any,
        Some(v) => valid::filtro_de_carta(v, col).map_err(|r| r.na_linha(p.linha()))?,
    };
    let player = jogador_do_efeito(p, col)?;
    if !matches!(player, PlayerRef::Target(_)) {
        return Err(p.recusa("Mode", format!("revelar a mão de '{player:?}': só jogador-alvo tem forma provada")));
    }
    let mao = |filter| Selector { zone: ZoneScope::Hand, filter, owner_scope: Some(player.clone()), max: None };
    Ok(Effect::Sequence(vec![
        Effect::Reveal { source: mao(Filter::Any) },
        Effect::ChooseFromZone { source: mao(filtro), chooser: PlayerRef::You },
        Effect::DiscardObject { target: ObjRef::Remembered(0) },
    ]))
}

/// Efeitos que mexem em `ctx.remembered` (`engine/resolve.rs`): empilham
/// (`CreateToken`, `CreateTokenCopy`, `ChooseFromZone`, `RevealTopOfLibrary`,
/// `RevealUntil`) ou consomem (`SortRevealed`, `SortLastRevealed`).
const MEXEM_NA_LEMBRANCA: &[&str] = &[
    "CreateToken",
    "CreateTokenCopy",
    "ChooseFromZone",
    "RevealTopOfLibrary",
    "RevealUntil",
    "SortRevealed",
    "SortLastRevealed",
];

/// `DiscardObject{Remembered(0)}` só aponta para a carta escolhida se o
/// `ChooseFromZone` dela for o ÚNICO efeito da habilidade que mexe em
/// `ctx.remembered`. Uma ficha criada antes ("create a token, then ...")
/// ocuparia a posição 0, e o descarte cairia na ficha — que não está na mão —
/// sem erro nenhum. Conservador de propósito: qualquer outro efeito da lista em
/// qualquer lugar da habilidade (antes, depois, dentro de `May`/`Conditional`)
/// recusa a face.
pub fn conferir_lembranca(efeito: &Effect) -> Result<(), Recusa> {
    let json = serde_json::to_value(efeito)
        .map_err(|e| Recusa::new("Tradutor:lembrança", format!("efeito não serializa: {e}")))?;
    let mut contagem = std::collections::BTreeMap::<&str, usize>::new();
    contar_chaves(&json, &mut contagem);
    if contagem.get("DiscardObject").copied().unwrap_or(0) == 0 {
        return Ok(());
    }
    let mexem: usize = MEXEM_NA_LEMBRANCA.iter().map(|k| contagem.get(k).copied().unwrap_or(0)).sum();
    if mexem != 1 || contagem.get("DiscardObject").copied().unwrap_or(0) != 1 {
        return Err(Recusa::new(
            "API:Discard/Mode",
            "descarte da carta escolhida junto de outro efeito que lembra cartas: Remembered(0) ambíguo",
        ));
    }
    Ok(())
}

/// "Target player" no script, "target opponent" no oráculo: o Forge guarda
/// scripts com a redação anterior à errata (Corpse Traders e Pilfering Imp
/// dizem `ValidTgts$ Player` com `SpellDescription$ Target player ...`, e a
/// linha `Oracle:` do próprio script já diz "target opponent"). A tradução
/// seria fiel ao script e deixaria a carta mirar em você mesmo.
///
/// A regra é de leitura, não de heurística: um alvo `Player(Each)` só existe
/// quando o texto diz "target player" (inclusive "up to one target player",
/// "target players"); se o oráculo do script não diz, o script está mais largo
/// que a carta. Sem linha `Oracle:` a conferência não roda — o sync recusa
/// essa carta por outro caminho (`Conferência:oráculo`).
pub fn conferir_jogador_alvo<'a>(
    oraculo: Option<&str>,
    alvos: impl IntoIterator<Item = &'a TargetSpec>,
) -> Result<(), Recusa> {
    let Some(texto) = oraculo else { return Ok(()) };
    if texto.to_lowercase().contains("target player") {
        return Ok(());
    }
    if alvos.into_iter().any(|a| a.kind == TargetKind::Player(PlayerRef::Each)) {
        return Err(Recusa::new(
            "Conferência:alvo de jogador",
            "script mira 'target player' e o oráculo do script não diz 'target player'",
        ));
    }
    Ok(())
}

fn contar_chaves<'j>(v: &'j serde_json::Value, contagem: &mut std::collections::BTreeMap<&'j str, usize>) {
    match v {
        serde_json::Value::Object(m) => {
            for (k, filho) in m {
                *contagem.entry(k.as_str()).or_insert(0) += 1;
                contar_chaves(filho, contagem);
            }
        }
        serde_json::Value::Array(a) => a.iter().for_each(|filho| contar_chaves(filho, contagem)),
        _ => {}
    }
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
