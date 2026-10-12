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
use mtg_core::card::{Ability, ReplacementAbility, ReplacementEvent};
use mtg_core::ir::{Cost, Effect, Filter, Keyword};
use mtg_core::mana::Color;
use mtg_core::types::CounterKind;

use crate::coletor::Coletor;
use crate::expr::{count, valid};
use crate::moldura;
use crate::recusa::Recusa;

pub fn traduzir(valor: &str, col: &mut Coletor) -> Result<Keyword, Recusa> {
    let (base, param) = match valor.split_once(':') {
        Some((b, p)) => (b.trim(), Some(p.trim())),
        None => (valor.trim(), None),
    };
    if base == "Enchant" {
        return encantar(param.unwrap_or_default(), col);
    }
    let (peca, kw) = match param {
        None => sem_parametro(base).ok_or_else(|| Recusa::sem_regra(format!("K:{}", nome_da_peca(base))))?,
        Some(p) => com_parametro(base, p).ok_or_else(|| Recusa::sem_regra(format!("K:{base}")))?,
    };
    col.peca(peca);
    Ok(kw)
}

/// Linha `K:` inteira.
///
/// - `None` é palavra-chave cujo efeito já vive em OUTRO campo do `CardDef` e
///   que por isso não vira habilidade: `Devoid` diz "esta carta não tem cor",
///   e a cor já chega do Scryfall (o compilador faz o mesmo,
///   `compile/text.rs::sem_efeito_residual`). A moldura do script ainda é
///   conferida contra a do Scryfall por quem chama.
/// - `etbCounter` ("~ enters with N +1/+1 counters") não é palavra-chave no
///   IR: é a substituição `EntersWithCounters`, como o compilador escreve.
pub fn traduzir_linha(valor: &str, col: &mut Coletor) -> Result<Option<Ability>, Recusa> {
    let valor = valor.trim();
    if valor == "Devoid" {
        col.peca("K:Devoid");
        return Ok(None);
    }
    if let Some(param) = valor.strip_prefix("etbCounter:") {
        return entra_com_marcadores(param, col).map(|r| Some(Ability::Replacement(r)));
    }
    traduzir(valor, col).map(|k| Some(Ability::Keyword(k)))
}

/// `etbCounter:P1P1:2`, `etbCounter:M1M1:X`, `etbCounter:CHARGE:3:no
/// Condition:<texto>`. O terceiro campo é condição: só "no Condition" (ou
/// ausente) tem forma aqui; `CheckSVar$ WasKicked` é "se foi reforçada", que
/// recusa.
fn entra_com_marcadores(param: &str, col: &mut Coletor) -> Result<ReplacementAbility, Recusa> {
    let peca = "K:etbCounter";
    let mut campos = param.splitn(4, ':');
    let tipo = campos.next().unwrap_or_default();
    let quantos = campos.next().unwrap_or_default();
    let condicao = campos.next();
    let texto = campos.next();
    if !matches!(condicao, None | Some("no Condition")) {
        return Err(Recusa::new(peca, format!("marcador ao entrar com condição '{}'", condicao.unwrap_or_default())));
    }
    let Some(kind) = marcador(tipo) else {
        return Err(Recusa::new(peca, format!("marcador '{tipo}' sem forma no IR")));
    };
    let amount = count::quantidade(quantos, col)?;
    col.peca(peca);
    let text = match texto {
        Some(t) => col.texto(Some(t)),
        None => format!("{} enters with {quantos} {tipo} counters on it", col.nome),
    };
    Ok(ReplacementAbility { event: ReplacementEvent::EntersWithCounters(kind, amount), replacement: Effect::Nothing, text })
}

/// Marcador do Forge → `CounterKind`, na forma do compilador
/// (`compile/counters.rs::counter_kind`): os de variante própria, e os "de
/// contagem" (sem regra própria, só lidos pelas habilidades da carta) como
/// `Named` em minúsculas. Escudo, lealdade e os de P/T parcial (`P1P0`) ficam
/// de fora: o compilador não os lê, e um nome solto viraria `Named` sem o
/// efeito que a regra dá a eles.
fn marcador(tipo: &str) -> Option<CounterKind> {
    match tipo {
        "P1P1" => Some(CounterKind::PlusOnePlusOne),
        "M1M1" => Some(CounterKind::MinusOneMinusOne),
        "CHARGE" => Some(CounterKind::Charge),
        "STUN" => Some(CounterKind::Stun),
        outro if MARCADORES_DE_CONTAGEM.contains(&outro) => Some(CounterKind::Named(outro.to_ascii_lowercase())),
        _ => None,
    }
}

/// Os marcadores de `etbCounter` do Forge que o compilador lê como `Named`
/// (estão no `BOOKKEEPING` de `compile/counters.rs`, que diz por que cada um
/// é só contagem). Lista fechada de propósito: marcador novo entra quando o
/// compilador o aceitar.
const MARCADORES_DE_CONTAGEM: &[&str] = &[
    "AGE", "ARROWHEAD", "BRICK", "CREDIT", "CRYSTAL", "DIVINITY", "DOOM", "DREAM", "ECHO", "FADE", "FILM", "FIRE", "GEM",
    "GROWTH", "HEALING", "HOPE", "HOUR", "ICE", "INTERVENTION", "ISOLATION", "JAVELIN", "MINING", "NET", "OIL", "OMEN", "ORE",
    "PAGE", "POLYP", "REVIVAL", "SCREAM", "SHELL", "SLEIGHT", "SOUL", "STUDY", "TASK", "TIDE", "TIME", "VOID", "WISH",
];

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

/// As palavras-chave que levam custo. `Equip:3:Creature.Legendary:...` (equipar
/// só certas criaturas) e `Equip:3:::ReduceCost$...` têm campos depois do
/// custo e recusam em [`custo_de_mana`].
fn com_custo(base: &str) -> Option<fn(Box<Cost>) -> Keyword> {
    match base {
        "Ward" => Some(Keyword::Ward),
        "Cycling" => Some(Keyword::Cycling),
        "Flashback" => Some(Keyword::Flashback),
        "Kicker" => Some(Keyword::Kicker),
        "Equip" => Some(Keyword::Equip),
        _ => None,
    }
}

/// `Enchant:Creature`, `Enchant:Artifact,Creature:artifact or creature` (o
/// último campo é só texto): o que a Aura pode encantar, que é também o alvo
/// da mágica de Aura. O efeito da Aura em si vem das estáticas (`S:`).
///
/// Controlador no filtro (`Creature.YouCtrl`) recusa: `Keyword::Enchant` só
/// leva `Filter`, e o compilador escreve "enchant creature you control" SEM o
/// controlador — imitar perderia a restrição, e pôr `ControlledBy` daria uma
/// forma que o portão não tem como medir. Encantar jogador também recusa: o
/// filtro é de objeto.
fn encantar(param: &str, col: &mut Coletor) -> Result<Keyword, Recusa> {
    const PECA: &str = "K:Enchant";
    let valid = param.split(':').next().unwrap_or_default().trim();
    let mut filtros = Vec::new();
    for alt in valid.split(',').map(str::trim) {
        if matches!(alt, "Player" | "Opponent") || alt.starts_with("Player.") {
            return Err(Recusa::new(PECA, "encantar jogador: o filtro de Enchant é de objeto"));
        }
        let (f, dono) = valid::filtro_de_objeto(alt, col)?;
        if dono.is_some() {
            return Err(Recusa::new(PECA, format!("encantar com controlador '{valid}'")));
        }
        filtros.push(f);
    }
    let filtro = match filtros.len() {
        0 => return Err(Recusa::new(PECA, "Enchant sem o que encantar")),
        1 => filtros.pop().unwrap_or(Filter::Any),
        _ => Filter::Or(filtros),
    };
    col.peca(PECA);
    Ok(Keyword::Enchant(Box::new(filtro)))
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
        assert_eq!(kw("Equip:3:Creature.Legendary+YouCtrl:legendary creature").unwrap_err().peca, "K:Equip");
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
        assert_eq!(kw("Equip:2").unwrap(), Keyword::Equip(mana(vec![ManaSymbol::Generic(2)])));
    }

    #[test]
    fn encantar_objeto_sem_controlador() {
        use mtg_core::types::CardType;
        assert_eq!(kw("Enchant:Creature").unwrap(), Keyword::Enchant(Box::new(Filter::HasType(CardType::Creature))));
        assert_eq!(kw("Enchant:Permanent").unwrap(), Keyword::Enchant(Box::new(Filter::Any)));
        assert_eq!(
            kw("Enchant:Artifact,Creature:artifact or creature").unwrap(),
            Keyword::Enchant(Box::new(Filter::Or(vec![
                Filter::HasType(CardType::Artifact),
                Filter::HasType(CardType::Creature)
            ])))
        );
        assert_eq!(
            kw("Enchant:Permanent.nonLand:nonland permanent").unwrap(),
            Keyword::Enchant(Box::new(Filter::Not(Box::new(Filter::HasType(CardType::Land)))))
        );
        // Controlador, jogador e base desconhecida recusam.
        assert_eq!(kw("Enchant:Creature.YouCtrl:creature you control").unwrap_err().peca, "K:Enchant");
        assert_eq!(kw("Enchant:Player").unwrap_err().peca, "K:Enchant");
        // Merge F2+F3: subtipo como base ganhou regra na F2 (`HasSubtype`,
        // peça `Valid:<subtipo>`), então "creature or Vehicle" traduz; a base
        // que não é tipo nem subtipo segue recusando com a peça dela.
        assert_eq!(
            kw("Enchant:Creature,Vehicle:creature or Vehicle").unwrap(),
            Keyword::Enchant(Box::new(Filter::Or(vec![Filter::HasType(CardType::Creature), Filter::HasSubtype("Vehicle".into())])))
        );
        assert_eq!(kw("Enchant:Creature,Inventado:creature or Inventado").unwrap_err().peca, "Valid:Inventado");
        assert!(kw("Enchant:").is_err());
    }

    #[test]
    fn marcador_ao_entrar_e_substituicao() {
        use mtg_core::ir::Value;
        let svars = BTreeMap::new();
        let mut c = Coletor::new("Espantalho", &svars);
        let Some(Ability::Replacement(r)) = traduzir_linha("etbCounter:M1M1:2", &mut c).unwrap() else {
            panic!("esperava substituição")
        };
        assert_eq!(r.event, ReplacementEvent::EntersWithCounters(CounterKind::MinusOneMinusOne, Value::Const(2)));
        assert_eq!(r.replacement, Effect::Nothing);
        assert!(c.pecas().contains("K:etbCounter"));
        let Some(Ability::Replacement(r)) =
            traduzir_linha("etbCounter:P1P1:1:no Condition:CARDNAME enters with a +1/+1 counter on it.", &mut c).unwrap()
        else {
            panic!("esperava substituição")
        };
        assert_eq!(r.event, ReplacementEvent::EntersWithCounters(CounterKind::PlusOnePlusOne, Value::Const(1)));
        assert_eq!(r.text, "Espantalho enters with a +1/+1 counter on it.");
        // Condição (reforço), marcador sem forma e quantidade calculada recusam.
        assert_eq!(traduzir_linha("etbCounter:P1P1:2:CheckSVar$ WasKicked:x", &mut c).unwrap_err().peca, "K:etbCounter");
        assert_eq!(traduzir_linha("etbCounter:SHIELD:1", &mut c).unwrap_err().peca, "K:etbCounter");
        assert_eq!(traduzir_linha("etbCounter:P1P0:1", &mut c).unwrap_err().peca, "K:etbCounter");
        let Some(Ability::Replacement(r)) = traduzir_linha("etbCounter:OIL:3", &mut c).unwrap() else {
            panic!("esperava substituição")
        };
        assert_eq!(r.event, ReplacementEvent::EntersWithCounters(CounterKind::Named("oil".into()), Value::Const(3)));
        assert_eq!(traduzir_linha("etbCounter:P1P1:X", &mut c).unwrap_err().peca, "Cnt:X");
        assert!(traduzir_linha("etbCounter:", &mut c).is_err());
    }

    #[test]
    fn devoid_nao_vira_habilidade_e_lista_separa_por_e_comercial() {
        let svars = BTreeMap::new();
        let mut c = Coletor::new("X", &svars);
        assert_eq!(traduzir_linha("Devoid", &mut c).unwrap(), None);
        assert!(c.pecas().contains("K:Devoid"));
        assert_eq!(traduzir_linha("Flying", &mut c).unwrap(), Some(Ability::Keyword(Keyword::Flying)));
        assert_eq!(lista("Flying & First Strike", &mut c).unwrap(), vec![Keyword::Flying, Keyword::FirstStrike]);
        assert_eq!(lista("Flying & Banding", &mut c).unwrap_err().peca, "K:Banding");
        // Devoid só existe como linha K:, não como palavra concedida.
        assert_eq!(lista("Devoid", &mut c).unwrap_err().peca, "K:Devoid");
    }
}
