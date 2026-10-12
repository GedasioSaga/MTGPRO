//! `K:` → `Keyword`.
//!
//! A variante emitida é a MESMA que o compilador emite para o rótulo do
//! oráculo (`compile/keyword.rs` em mtg-import): sem parâmetro, com contagem
//! fixa (`Toxic:1`), andar na terra básica, proteção de UMA cor e as que
//! levam custo SÓ de mana (`Ward:2`, `Cycling:1 U`, `Flashback:3 R`,
//! `Kicker:1 G`) — o compilador só lê custo entre chaves para essas, e um
//! custo de outra espécie (`Ward:PayLife<2>`) recusa. Tudo o mais (`Equip:`,
//! `Enchant:`, `etbCounter:`...) recusa com `K:<nome>`.
//!
//! O mesmo vocabulário serve o `KW$` de `Pump`/`PumpAll` ([`lista`]): é a
//! mesma grafia do Forge, então é a mesma peça.
use mtg_core::ir::{Cost, Keyword};
use mtg_core::mana::Color;

use crate::coletor::Coletor;
use crate::moldura;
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

/// Linha `K:` inteira. `None` é palavra-chave cujo efeito já vive em OUTRO
/// campo do `CardDef` e que por isso não vira habilidade: `Devoid` diz "esta
/// carta não tem cor", e a cor já chega do Scryfall (o compilador faz o mesmo,
/// `compile/text.rs::sem_efeito_residual`). A moldura do script ainda é
/// conferida contra a do Scryfall por quem chama.
pub fn traduzir_linha(valor: &str, col: &mut Coletor) -> Result<Option<Keyword>, Recusa> {
    if valor.trim() == "Devoid" {
        col.peca("K:Devoid");
        return Ok(None);
    }
    traduzir(valor, col).map(Some)
}

/// `KW$ Flying & First Strike` (de `Pump`/`PumpAll`) e `Keywords$` (de
/// `Debuff`/`Animate`): o Forge separa por `" & "`. Uma palavra-chave que não
/// traduz recusa a lista inteira — meia lista daria outra carta.
pub fn lista(valor: &str, col: &mut Coletor) -> Result<Vec<Keyword>, Recusa> {
    valor.split(" & ").map(|k| traduzir(k, col)).collect()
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
    if let Some(montar) = com_custo(base) {
        return custo_de_mana(param).map(|c| (format!("K:{base}"), montar(Box::new(c))));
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

/// As palavras-chave que levam custo. `Equip` fica de fora de propósito: o
/// equipamento só faz algo pela estática "equipped creature gets..." (`S:`),
/// que esta família não traduz; sem ela a peça teria suporte 0 no portão.
fn com_custo(base: &str) -> Option<fn(Box<Cost>) -> Keyword> {
    match base {
        "Ward" => Some(Keyword::Ward),
        "Cycling" => Some(Keyword::Cycling),
        "Flashback" => Some(Keyword::Flashback),
        "Kicker" => Some(Keyword::Kicker),
        _ => None,
    }
}

/// "1 U" → `Cost::Mana([Generic(1), Colored(Blue)])`, na ordem impressa. Só
/// mana: qualquer outro token (`PayLife<2>`, `Sac<1/Land>`) e o segundo custo
/// de `Kicker:1 U:B` ("kicker {1}{U} and/or {B}") recusam.
fn custo_de_mana(param: &str) -> Option<Cost> {
    let simbolos = param.split_whitespace().map(moldura::simbolo).collect::<Option<Vec<_>>>()?;
    if simbolos.is_empty() {
        return None;
    }
    Some(Cost::Mana(simbolos))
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

    #[test]
    fn custo_so_de_mana_na_ordem_impressa() {
        use mtg_core::mana::ManaSymbol;
        let mana = |s: Vec<ManaSymbol>| Box::new(Cost::Mana(s));
        assert_eq!(kw("Ward:2").unwrap(), Keyword::Ward(mana(vec![ManaSymbol::Generic(2)])));
        assert_eq!(
            kw("Cycling:1 U").unwrap(),
            Keyword::Cycling(mana(vec![ManaSymbol::Generic(1), ManaSymbol::Colored(Color::Blue)]))
        );
        assert_eq!(kw("Flashback:R").unwrap(), Keyword::Flashback(mana(vec![ManaSymbol::Colored(Color::Red)])));
        assert_eq!(kw("Kicker:2 G").unwrap(), Keyword::Kicker(mana(vec![ManaSymbol::Generic(2), ManaSymbol::Colored(Color::Green)])));
        // Custo que não é só mana, e o segundo custo de kicker, recusam.
        assert_eq!(kw("Ward:PayLife<2>").unwrap_err().peca, "K:Ward");
        assert_eq!(kw("Kicker:1 U:B").unwrap_err().peca, "K:Kicker");
        assert_eq!(kw("Cycling:").unwrap_err().peca, "K:Cycling");
        assert_eq!(kw("Equip:2").unwrap_err().peca, "K:Equip");
    }

    #[test]
    fn devoid_nao_vira_habilidade_e_lista_separa_por_e_comercial() {
        let svars = BTreeMap::new();
        let mut c = Coletor::new("X", &svars);
        assert_eq!(traduzir_linha("Devoid", &mut c).unwrap(), None);
        assert!(c.pecas().contains("K:Devoid"));
        assert_eq!(traduzir_linha("Flying", &mut c).unwrap(), Some(Keyword::Flying));
        assert_eq!(lista("Flying & First Strike", &mut c).unwrap(), vec![Keyword::Flying, Keyword::FirstStrike]);
        assert_eq!(lista("Flying & Banding", &mut c).unwrap_err().peca, "K:Banding");
        // Devoid só existe como linha K:, não como palavra concedida.
        assert_eq!(lista("Devoid", &mut c).unwrap_err().peca, "K:Devoid");
    }
}
