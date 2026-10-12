//! Moldura da carta no Forge: custo, linha de tipo, P/T, lealdade e cores.
//!
//! Nada daqui vai para o IR — nome, custo, tipo e P/T continuam vindo do
//! Scryfall. A moldura existe para a **conferência**: quem chama compara com o
//! que leu do Scryfall, e qualquer diferença recusa a carta. É o que pega o
//! script de uma errata diferente da que o catálogo tem.
use mtg_core::mana::{Color, ColorSet, ManaCost, ManaSymbol};
use mtg_core::types::{CardType, Supertype, TypeLine};

use crate::recusa::Recusa;
use crate::script::FaceForge;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MolduraForge {
    pub nome: String,
    pub custo: ManaCost,
    pub tipo: TypeLine,
    /// P/T impresso; `None` quando a face não tem `PT:`.
    pub poder: Option<i32>,
    pub resistencia: Option<i32>,
    pub lealdade: Option<i32>,
    /// Cores da face: `Colors:` quando existe, senão as do custo.
    pub cores: ColorSet,
}

pub fn moldura(face: &FaceForge) -> Result<MolduraForge, Recusa> {
    let nome = face.nome.clone().ok_or_else(|| Recusa::new("Script:Name", "face sem Name"))?;
    let custo = match face.custo.as_deref() {
        Some(c) => custo(c)?,
        None => ManaCost::FREE,
    };
    let tipo = tipo(face.tipos.as_deref().ok_or_else(|| Recusa::new("Script:Types", "face sem Types"))?)?;
    let (poder, resistencia) = match face.pt.as_deref() {
        Some(t) => {
            let (p, r) = pt(t)?;
            (Some(p), Some(r))
        }
        None => (None, None),
    };
    let lealdade = match face.lealdade.as_deref() {
        Some(t) => Some(numero_impresso(t, "Script:Loyalty")?),
        None => None,
    };
    let cores = match face.cores.as_deref() {
        Some(c) => cores(c)?,
        // Devoid (CR 702.114a) define a característica: a carta não tem cor,
        // qualquer que seja o custo. O Forge a aplica pela palavra-chave, sem
        // linha `Colors:`, e o Scryfall já grava a carta sem cor.
        None if tem_devoid(face) => ColorSet::COLORLESS,
        None => custo.colors(),
    };
    Ok(MolduraForge { nome, custo, tipo, poder, resistencia, lealdade, cores })
}

fn tem_devoid(face: &FaceForge) -> bool {
    face.linhas.iter().any(|l| matches!(l.tipo, crate::script::TipoLinha::K) && l.valor.trim() == "Devoid")
}

/// "1 B B", "X R", "WU" (híbrido), "2R" (mono-híbrido), "BP" (phyrexiano), "no cost".
pub fn custo(texto: &str) -> Result<ManaCost, Recusa> {
    let t = texto.trim();
    if t.is_empty() || t.eq_ignore_ascii_case("no cost") {
        return Ok(ManaCost::FREE);
    }
    let mut symbols = Vec::new();
    for token in t.split_whitespace() {
        symbols.push(simbolo(token).ok_or_else(|| Recusa::new("Script:ManaCost", format!("símbolo de mana '{token}'")))?);
    }
    Ok(ManaCost { symbols })
}

/// Um símbolo de mana na grafia do Forge. `None` quando não há equivalente.
pub fn simbolo(token: &str) -> Option<ManaSymbol> {
    if !token.is_empty() && token.chars().all(|c| c.is_ascii_digit()) {
        return token.parse::<u8>().ok().map(ManaSymbol::Generic);
    }
    let cs: Vec<char> = token.chars().collect();
    match cs.as_slice() {
        ['X'] => Some(ManaSymbol::X),
        ['C'] => Some(ManaSymbol::Colorless),
        ['S'] => Some(ManaSymbol::Snow),
        [c] => Color::from_letter(*c).map(ManaSymbol::Colored),
        ['2', c] => Color::from_letter(*c).map(ManaSymbol::MonoHybrid),
        [c, 'P'] => Color::from_letter(*c).map(ManaSymbol::Phyrexian),
        // "GWP" — híbrido phyrexiano (Ajani, Sleeper Agent: "1 G GWP W").
        [a, b, 'P'] => match (Color::from_letter(*a), Color::from_letter(*b)) {
            (Some(x), Some(y)) if x != y => Some(ManaSymbol::HybridPhyrexian(x, y)),
            _ => None,
        },
        [a, b] => match (Color::from_letter(*a), Color::from_letter(*b)) {
            (Some(x), Some(y)) if x != y => Some(ManaSymbol::Hybrid(x, y)),
            _ => None,
        },
        _ => None,
    }
}

/// "Legendary Creature Elf Warrior": supertipos, tipos, e o resto é subtipo.
pub fn tipo(texto: &str) -> Result<TypeLine, Recusa> {
    let mut linha = TypeLine::default();
    for palavra in texto.split_whitespace() {
        if let Some(s) = supertipo(palavra) {
            if !linha.types.is_empty() || !linha.subtypes.is_empty() {
                return Err(Recusa::new("Script:Types", format!("supertipo '{palavra}' fora de ordem")));
            }
            linha.supertypes.push(s);
        } else if let Some(t) = tipo_de_carta(palavra) {
            if !linha.subtypes.is_empty() {
                return Err(Recusa::new("Script:Types", format!("tipo '{palavra}' depois de subtipo")));
            }
            linha.types.push(t);
        } else {
            linha.subtypes.push(palavra.to_string());
        }
    }
    if linha.types.is_empty() {
        return Err(Recusa::new("Script:Types", format!("linha de tipo '{texto}' sem tipo de carta")));
    }
    Ok(linha)
}

fn supertipo(p: &str) -> Option<Supertype> {
    match p {
        "Basic" => Some(Supertype::Basic),
        "Legendary" => Some(Supertype::Legendary),
        "Snow" => Some(Supertype::Snow),
        "World" => Some(Supertype::World),
        _ => None,
    }
}

fn tipo_de_carta(p: &str) -> Option<CardType> {
    match p {
        "Artifact" => Some(CardType::Artifact),
        "Battle" => Some(CardType::Battle),
        "Creature" => Some(CardType::Creature),
        "Enchantment" => Some(CardType::Enchantment),
        "Instant" => Some(CardType::Instant),
        "Land" => Some(CardType::Land),
        "Planeswalker" => Some(CardType::Planeswalker),
        "Sorcery" => Some(CardType::Sorcery),
        "Kindred" | "Tribal" => Some(CardType::Kindred),
        _ => None,
    }
}

/// "2/3". Valor variável (`*`, `1+*`, `X`) recusa: o IR não guarda P/T variável
/// impresso, e só o texto que o define poderia dar valor a ele.
pub fn pt(texto: &str) -> Result<(i32, i32), Recusa> {
    let (p, r) = texto
        .split_once('/')
        .ok_or_else(|| Recusa::new("Script:PT", format!("P/T '{texto}' sem barra")))?;
    Ok((numero_impresso(p, "Script:PT")?, numero_impresso(r, "Script:PT")?))
}

fn numero_impresso(texto: &str, peca: &str) -> Result<i32, Recusa> {
    texto
        .trim()
        .parse::<i32>()
        .map_err(|_| Recusa::new(peca, format!("valor variável '{}'", texto.trim())))
}

/// "red,green", "colorless".
pub fn cores(texto: &str) -> Result<ColorSet, Recusa> {
    let mut set = ColorSet::COLORLESS;
    for nome in texto.split(',') {
        let cor = match nome.trim().to_ascii_lowercase().as_str() {
            "colorless" => continue,
            "white" => Color::White,
            "blue" => Color::Blue,
            "black" => Color::Black,
            "red" => Color::Red,
            "green" => Color::Green,
            outra => return Err(Recusa::new("Script:Colors", format!("cor '{outra}'"))),
        };
        set.insert(cor);
    }
    Ok(set)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]
    use super::*;

    #[test]
    fn custo_cobre_as_grafias_do_forge() {
        let c = custo("2 W/U").unwrap_err();
        assert!(c.motivo.contains("W/U"), "barra não é grafia do Forge: {c}");
        let c = custo("1 B B").unwrap();
        assert_eq!(
            c.symbols,
            vec![ManaSymbol::Generic(1), ManaSymbol::Colored(Color::Black), ManaSymbol::Colored(Color::Black)]
        );
        assert_eq!(custo("no cost").unwrap(), ManaCost::FREE);
        assert_eq!(custo("WU").unwrap().symbols, vec![ManaSymbol::Hybrid(Color::White, Color::Blue)]);
        assert_eq!(custo("2R").unwrap().symbols, vec![ManaSymbol::MonoHybrid(Color::Red)]);
        assert_eq!(custo("BP").unwrap().symbols, vec![ManaSymbol::Phyrexian(Color::Black)]);
        assert_eq!(
            custo("1 G GWP W").unwrap().symbols[2],
            ManaSymbol::HybridPhyrexian(Color::Green, Color::White),
            "híbrido phyrexiano do Ajani, Sleeper Agent"
        );
        assert!(custo("GGP").is_err(), "híbrido phyrexiano de uma cor só não existe");
        assert_eq!(custo("X C S").unwrap().symbols, vec![ManaSymbol::X, ManaSymbol::Colorless, ManaSymbol::Snow]);
        assert!(custo("WW").is_err(), "híbrido da mesma cor não existe");
        assert!(custo("300").is_err(), "genérico fora de u8 recusa em vez de truncar");
    }

    #[test]
    fn devoid_deixa_a_carta_sem_cor() {
        let face = |extra: &str| {
            let s = crate::script::parse_script(&format!("Name:Drone\nManaCost:1 B\nTypes:Creature Eldrazi\nPT:1/1\n{extra}"));
            moldura(&s.faces[0]).unwrap().cores
        };
        assert!(face("K:Devoid\n").is_colorless());
        assert!(!face("K:Flying\n").is_colorless(), "sem Devoid a cor vem do custo");
        assert!(!face("").is_colorless());
    }

    #[test]
    fn tipo_separa_supertipo_tipo_e_subtipo() {
        let t = tipo("Legendary Artifact Creature Golem Wizard").unwrap();
        assert_eq!(t.supertypes, vec![Supertype::Legendary]);
        assert_eq!(t.types, vec![CardType::Artifact, CardType::Creature]);
        assert_eq!(t.subtypes, vec!["Golem".to_string(), "Wizard".to_string()]);
        assert!(tipo("Goblin Creature").is_err(), "tipo depois de subtipo é linha fora de ordem");
        assert!(tipo("Conspiracy").is_err(), "sem tipo de carta conhecido");
    }

    #[test]
    fn pt_variavel_recusa() {
        assert_eq!(pt("2/3").unwrap(), (2, 3));
        assert_eq!(pt("0/1").unwrap(), (0, 1));
        assert!(pt("*/*").is_err());
        assert!(pt("1+*/2").is_err());
        assert!(pt("3").is_err());
    }

    #[test]
    fn cores_do_indicador() {
        let c = cores("red,green").unwrap();
        assert!(c.contains(Color::Red) && c.contains(Color::Green) && c.count() == 2);
        assert!(cores("colorless").unwrap().is_colorless());
        assert!(cores("roxo").is_err());
    }
}
