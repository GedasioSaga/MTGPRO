//! `K:` → `Keyword`, só as formas simples nesta fase.
//!
//! A variante emitida é a MESMA que o compilador emite para o rótulo do
//! oráculo (`compile/keyword.rs` em mtg-import): sem parâmetro, com contagem
//! fixa (`Toxic:1`), andar na terra básica e proteção de UMA cor. Tudo o mais
//! (`Equip:`, `Ward:`, `Enchant:`, `etbCounter:`...) recusa com `K:<nome>`.
use mtg_core::ir::Keyword;
use mtg_core::mana::Color;

use crate::coletor::Coletor;
use crate::recusa::Recusa;

pub fn traduzir(valor: &str, col: &mut Coletor) -> Result<Keyword, Recusa> {
    let (base, param) = match valor.split_once(':') {
        Some((b, p)) => (b.trim(), Some(p.trim())),
        None => (valor.trim(), None),
    };
    let (peca, kw) = match param {
        None => sem_parametro(base).ok_or_else(|| Recusa::sem_regra(format!("K:{}", nome_da_peca(base))))?,
        Some(p) => com_parametro(base, p).ok_or_else(|| Recusa::sem_regra(format!("K:{base}")))?,
    };
    col.peca(peca);
    Ok(kw)
}

/// "Protection from red" é a peça `K:Protection`; o resto, o próprio nome.
fn nome_da_peca(base: &str) -> &str {
    if base.starts_with("Protection from ") {
        "Protection"
    } else {
        base
    }
}

fn sem_parametro(base: &str) -> Option<(String, Keyword)> {
    if let Some(cor) = base.strip_prefix("Protection from ") {
        let c = match cor {
            "white" => Color::White,
            "blue" => Color::Blue,
            "black" => Color::Black,
            "red" => Color::Red,
            "green" => Color::Green,
            _ => return None,
        };
        return Some(("K:Protection".to_string(), Keyword::Protection(c)));
    }
    let k = match base {
        "Flying" => Keyword::Flying,
        "Reach" => Keyword::Reach,
        "Trample" => Keyword::Trample,
        "First Strike" => Keyword::FirstStrike,
        "Double Strike" => Keyword::DoubleStrike,
        "Deathtouch" => Keyword::Deathtouch,
        "Lifelink" => Keyword::Lifelink,
        "Vigilance" => Keyword::Vigilance,
        "Haste" => Keyword::Haste,
        "Menace" => Keyword::Menace,
        "Defender" => Keyword::Defender,
        "Flash" => Keyword::Flash,
        "Hexproof" => Keyword::Hexproof,
        "Shroud" => Keyword::Shroud,
        "Indestructible" => Keyword::Indestructible,
        "Prowess" => Keyword::Prowess,
        "Intimidate" => Keyword::Intimidate,
        "Fear" => Keyword::Fear,
        "Skulk" => Keyword::Skulk,
        "Exalted" => Keyword::Exalted,
        "Riot" => Keyword::Riot,
        "Convoke" => Keyword::Convoke,
        "Delve" => Keyword::Delve,
        "Cascade" => Keyword::Cascade,
        "Storm" => Keyword::Storm,
        "Shadow" => Keyword::Shadow,
        "Horsemanship" => Keyword::Horsemanship,
        "Flanking" => Keyword::Flanking,
        "Infect" => Keyword::Infect,
        "Evolve" => Keyword::Evolve,
        "Changeling" => Keyword::Changeling,
        _ => return None,
    };
    Some((format!("K:{base}"), k))
}

fn com_parametro(base: &str, param: &str) -> Option<(String, Keyword)> {
    if base == "Landwalk" {
        let terra = match param {
            "Plains" | "Island" | "Swamp" | "Mountain" | "Forest" => param.to_string(),
            _ => return None,
        };
        return Some(("K:Landwalk".to_string(), Keyword::Landwalk(terra)));
    }
    let n = param.parse::<u8>().ok()?;
    let k = match base {
        "Toxic" => Keyword::Toxic(n),
        "Bushido" => Keyword::Bushido(n),
        "Rampage" => Keyword::Rampage(n),
        "Afflict" => Keyword::Afflict(n),
        "Annihilator" => Keyword::Annihilator(n),
        "Modular" => Keyword::Modular(n),
        _ => return None,
    };
    Some((format!("K:{base}"), k))
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]
    use super::*;
    use std::collections::BTreeMap;

    fn kw(v: &str) -> Result<Keyword, Recusa> {
        let svars = BTreeMap::new();
        let mut c = Coletor::new("X", &svars);
        traduzir(v, &mut c)
    }

    #[test]
    fn formas_simples() {
        assert_eq!(kw("Flying").unwrap(), Keyword::Flying);
        assert_eq!(kw("First Strike").unwrap(), Keyword::FirstStrike);
        assert_eq!(kw("Toxic:2").unwrap(), Keyword::Toxic(2));
        assert_eq!(kw("Landwalk:Forest").unwrap(), Keyword::Landwalk("Forest".into()));
        assert_eq!(kw("Protection from red").unwrap(), Keyword::Protection(Color::Red));
    }

    #[test]
    fn parametro_fora_da_forma_simples_recusa() {
        assert_eq!(kw("Equip:2").unwrap_err().peca, "K:Equip");
        assert_eq!(kw("Hexproof:Card.Black:black").unwrap_err().peca, "K:Hexproof");
        assert_eq!(kw("Landwalk:Land.Legendary").unwrap_err().peca, "K:Landwalk");
        assert_eq!(kw("Protection from artifacts").unwrap_err().peca, "K:Protection");
        assert_eq!(kw("Toxic:X").unwrap_err().peca, "K:Toxic");
        assert_eq!(kw("Crew:3").unwrap_err().peca, "K:Crew");
    }
}
