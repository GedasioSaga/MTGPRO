//! `Defined$ You`, `Defined$ Targeted`... → `PlayerRef` / `ObjRef`.
//!
//! `Targeted` aponta para o alvo MAIS RECENTE da cadeia — o do elo pai, que é
//! como o Forge resolve uma sub-habilidade sem `ValidTgts$` própria. É o ponto
//! mais provável de erro do tradutor inteiro (plano, §5.3), e por isso só vale
//! quando o alcance do último alvo bate com o que o efeito pede: jogador para
//! `PlayerRef`, objeto para `ObjRef`.
use mtg_core::ir::{ObjRef, PlayerRef};

use crate::coletor::{Alcance, Coletor, RefGatilho};
use crate::recusa::Recusa;

/// O que um `Defined$` nomeia, sem ainda decidir a forma no IR.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lado {
    Jogador,
    Objeto,
}

/// Classifica o `Defined$` para efeitos que aceitam jogador OU objeto (dano).
/// `None` quando o tradutor não conhece a forma.
pub fn lado(def: &str, col: &Coletor) -> Option<Lado> {
    if let Some(r) = col.lado_do_gatilho(def) {
        return Some(match r {
            RefGatilho::Jogador(_) => Lado::Jogador,
            RefGatilho::Objeto(_) => Lado::Objeto,
        });
    }
    match def {
        "You" | "Player" | "Opponent" | "Player.Opponent" | "TargetedController" | "TargetedPlayer" => Some(Lado::Jogador),
        "Self" => Some(Lado::Objeto),
        "Targeted" => match col.ultimo_alvo()?.1 {
            Alcance::Jogador => Some(Lado::Jogador),
            Alcance::Objeto | Alcance::ObjetoOuJogador => Some(Lado::Objeto),
        },
        _ => None,
    }
}

pub fn jogador(def: &str, col: &mut Coletor) -> Result<PlayerRef, Recusa> {
    if def.starts_with("Triggered") {
        return match col.ref_do_gatilho(def)? {
            RefGatilho::Jogador(pr) => Ok(pr),
            RefGatilho::Objeto(_) => Err(Recusa::new(format!("Def:{def}"), "referente do gatilho é objeto, não jogador")),
        };
    }
    let (peca, pr) = match def {
        "You" => ("Def:You", PlayerRef::You),
        "Player" => ("Def:Player", PlayerRef::Each),
        "Opponent" | "Player.Opponent" => ("Def:Opponent", PlayerRef::Opponents),
        "Targeted" | "TargetedPlayer" => match col.ultimo_alvo() {
            Some((i, Alcance::Jogador)) => ("Def:Targeted", PlayerRef::Target(i)),
            _ => return Err(Recusa::new("Def:Targeted", "não há alvo de jogador antes na cadeia")),
        },
        "TargetedController" => match col.ultimo_alvo() {
            Some((i, Alcance::Objeto)) => {
                ("Def:TargetedController", PlayerRef::ControllerOf(Box::new(ObjRef::Target(i))))
            }
            _ => return Err(Recusa::new("Def:TargetedController", "não há alvo de objeto antes na cadeia")),
        },
        outro => return Err(Recusa::sem_regra(format!("Def:{outro}"))),
    };
    col.peca(peca);
    Ok(pr)
}

pub fn objeto(def: &str, col: &mut Coletor) -> Result<ObjRef, Recusa> {
    if def.starts_with("Triggered") {
        return match col.ref_do_gatilho(def)? {
            RefGatilho::Objeto(r) => Ok(r),
            RefGatilho::Jogador(_) => Err(Recusa::new(format!("Def:{def}"), "referente do gatilho é jogador, não objeto")),
        };
    }
    let (peca, r) = match def {
        "Self" => ("Def:Self", ObjRef::SelfObject),
        "Targeted" => match col.ultimo_alvo() {
            Some((i, Alcance::Objeto | Alcance::ObjetoOuJogador)) => ("Def:Targeted", ObjRef::Target(i)),
            _ => return Err(Recusa::new("Def:Targeted", "não há alvo de objeto antes na cadeia")),
        },
        outro => return Err(Recusa::sem_regra(format!("Def:{outro}"))),
    };
    col.peca(peca);
    Ok(r)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]
    use super::*;
    use mtg_core::ir::{Selector, TargetKind};
    use std::collections::BTreeMap;

    #[test]
    fn targeted_segue_o_alcance_do_ultimo_alvo() {
        let svars = BTreeMap::new();
        let mut c = Coletor::new("X", &svars);
        assert!(jogador("Targeted", &mut c).is_err(), "sem alvo antes não há a quem apontar");
        c.novo_alvo(TargetKind::Player(PlayerRef::Each), "p".into()).unwrap();
        assert_eq!(jogador("Targeted", &mut c).unwrap(), PlayerRef::Target(0));
        assert!(objeto("Targeted", &mut c).is_err(), "alvo de jogador não é objeto");
        c.novo_alvo(TargetKind::Object(Selector::creatures()), "c".into()).unwrap();
        assert_eq!(objeto("Targeted", &mut c).unwrap(), ObjRef::Target(1));
        assert_eq!(
            jogador("TargetedController", &mut c).unwrap(),
            PlayerRef::ControllerOf(Box::new(ObjRef::Target(1)))
        );
    }

    #[test]
    fn formas_fixas_e_desconhecidas() {
        let svars = BTreeMap::new();
        let mut c = Coletor::new("X", &svars);
        assert_eq!(jogador("Player.Opponent", &mut c).unwrap(), PlayerRef::Opponents);
        assert_eq!(jogador("Player", &mut c).unwrap(), PlayerRef::Each);
        assert_eq!(objeto("Self", &mut c).unwrap(), ObjRef::SelfObject);
        assert_eq!(jogador("Remembered", &mut c).unwrap_err().peca, "Def:Remembered");
        assert!(c.pecas().contains("Def:Opponent"));
    }
}
