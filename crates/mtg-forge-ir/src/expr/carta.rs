//! `ValidCard$`/`Affected$` de gatilho e estática → `Filter` + controlador.
//!
//! A gramática é a mesma de [`super::valid`] (alternativas por `,`, cada uma
//! `Base[.prop+prop]`), mas o lugar é outro: o objeto não é um ALVO no campo de
//! batalha, é o objeto de um EVENTO (a criatura que morreu, a mágica lançada)
//! ou o grupo que uma estática afeta. Daí três diferenças, cada uma medida no
//! `definition` do gabarito:
//!
//! - a base pode ser `Card` (qualquer carta) e um subtipo (`Sliver`, `Turtle`),
//!   que vira `HasSubtype` — a forma do compilador para "Sliver spell";
//! - `Card.Self` é a própria fonte (`IsSelf`), e `EnchantedBy`/`EquippedBy`/
//!   `AttachedBy` são o objeto a que ela está presa (`AttachedHost`);
//! - na pilha, `Instant`/`Sorcery` são bases válidas.
//!
//! Propriedade que este módulo não conhece cai em [`super::valid::propriedade`],
//! e o que nenhum dos dois conhece recusa com a peça `Prop:<prop>`.
use mtg_core::ir::{Filter, PlayerRef};
use mtg_core::types::{CardType, CREATURE_TYPES};

use super::valid::{self, Prop};
use crate::coletor::Coletor;
use crate::recusa::Recusa;

/// Onde está o objeto que o filtro descreve.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lugar {
    /// No campo de batalha (entrou, morreu, ataca, é afetado por estática).
    Campo,
    /// Na pilha (mágica lançada, custo reduzido).
    Pilha,
}

/// Subtipos que não são de criatura e que aparecem como base em `ValidCard$`.
/// Lista curta e explícita: subtipo fora dela recusa (`Valid:<nome>`).
/// `Adventure` fica de fora de propósito: "Adventure spell" só existe quando a
/// carta é lançada pela face de aventura, que é carta de duas faces (peça F6);
/// sem ela, o filtro casaria com nada e o gatilho seria inerte em silêncio.
const OUTROS_SUBTIPOS: &[&str] = &[
    "Plains", "Island", "Swamp", "Mountain", "Forest", "Desert", "Gate", "Cave", "Town", "Equipment", "Vehicle",
    "Aura", "Saga", "Shrine", "Curse", "Treasure", "Food", "Clue", "Arcane", "Trap", "Lesson",
];

/// Peça de toda base que é subtipo (`Sliver`, `Turtle`, `Forest`).
pub const PECA_SUBTIPO: &str = "Valid:Subtipo";
/// Peça de toda propriedade que é subtipo (`Creature.Sliver`).
pub const PECA_PROP_SUBTIPO: &str = "Prop:Subtipo";

/// Filtro completo de um `ValidCard$`, com o controlador (quando há um só).
pub fn filtro(expr: &str, lugar: Lugar, col: &mut Coletor) -> Result<(Filter, Option<PlayerRef>), Recusa> {
    let alternativas: Vec<&str> = expr.split(',').map(str::trim).collect();
    let mut filtros = Vec::new();
    let mut dono: Option<Option<PlayerRef>> = None;
    for alt in &alternativas {
        let (f, d) = alternativa(alt, lugar, col)?;
        // Um `Selector` só tem um `owner_scope`.
        if dono.as_ref().is_some_and(|anterior| *anterior != d) {
            return Err(Recusa::new("Valid:controlador", format!("alternativas com controladores diferentes em '{expr}'")));
        }
        dono = Some(d);
        filtros.push(f);
    }
    let f = if filtros.len() == 1 { filtros.pop().unwrap_or(Filter::Any) } else { Filter::Or(filtros) };
    Ok((f, dono.flatten()))
}

/// É exatamente a própria fonte (`Card.Self`, `Creature.Self`)?
pub fn e_a_propria(expr: &str) -> bool {
    matches!(expr.trim(), "Card.Self" | "Creature.Self" | "Permanent.Self")
}

/// Uma alternativa: `Creature.Other+YouCtrl` → filtro e dono.
fn alternativa(expr: &str, lugar: Lugar, col: &mut Coletor) -> Result<(Filter, Option<PlayerRef>), Recusa> {
    let (base, props) = match expr.split_once('.') {
        Some((b, p)) => (b.trim(), Some(p)),
        None => (expr.trim(), None),
    };
    let mut filtros: Vec<Filter> = Vec::new();
    if let Some(f) = base_do_filtro(base, lugar)? {
        filtros.push(f);
    }
    // `Card` é a ausência de base; não vira peça (o filtro dele é vazio). Todo
    // subtipo é a MESMA regra (`HasSubtype(nome)`), então é uma peça só.
    match base {
        "Card" => {}
        b if e_subtipo(b) => col.peca(PECA_SUBTIPO),
        b => col.peca(format!("Valid:{b}")),
    }
    let mut dono: Option<PlayerRef> = None;
    for prop in props.into_iter().flat_map(|p| p.split('+')) {
        let prop = prop.trim();
        match propriedade(prop, lugar)? {
            Prop::Filtro(f) => filtros.push(f),
            Prop::Dono(d) => {
                if dono.is_some() {
                    return Err(Recusa::new(format!("Prop:{prop}"), "dois controladores na mesma alternativa"));
                }
                dono = Some(d);
            }
        }
        if e_subtipo(prop) {
            col.peca(PECA_PROP_SUBTIPO);
        } else {
            col.peca(valid::nome_da_peca(prop));
        }
    }
    let filtro = match filtros.len() {
        0 => Filter::Any,
        1 => filtros.pop().unwrap_or(Filter::Any),
        _ => Filter::And(filtros),
    };
    Ok((filtro, dono))
}

/// `None` quando a base não restringe nada (`Card`, `Permanent` no campo).
fn base_do_filtro(base: &str, lugar: Lugar) -> Result<Option<Filter>, Recusa> {
    match (base, lugar) {
        ("Card", _) | ("Permanent", Lugar::Campo) => return Ok(None),
        ("Permanent", Lugar::Pilha) => return Err(Recusa::sem_regra("Valid:Permanent")),
        _ => {}
    }
    if let Some(t) = valid::tipo_de_carta(base) {
        let cabe = match lugar {
            // Batalha não é provada pelo motor (quarentena fixa); mágica de
            // instantâneo/feitiço nunca está no campo.
            Lugar::Campo => t != CardType::Battle && !t.is_spell_only(),
            Lugar::Pilha => t != CardType::Battle,
        };
        return if cabe { Ok(Some(Filter::HasType(t))) } else { Err(Recusa::sem_regra(format!("Valid:{base}"))) };
    }
    if e_subtipo(base) {
        return Ok(Some(Filter::HasSubtype(base.to_string())));
    }
    Err(Recusa::sem_regra(format!("Valid:{base}")))
}

fn e_subtipo(nome: &str) -> bool {
    CREATURE_TYPES.contains(&nome) || OUTROS_SUBTIPOS.contains(&nome)
}

fn propriedade(prop: &str, lugar: Lugar) -> Result<Prop, Recusa> {
    let f = match prop {
        "Self" => Filter::IsSelf,
        "EnchantedBy" | "EquippedBy" | "AttachedBy" if lugar == Lugar::Campo => Filter::AttachedHost,
        // Dono e controlador só coincidem fora do campo; no campo, "que você
        // possui" e "que você controla" são conjuntos diferentes.
        "YouOwn" if lugar == Lugar::Pilha => return Ok(Prop::Dono(PlayerRef::You)),
        "OppOwn" if lugar == Lugar::Pilha => return Ok(Prop::Dono(PlayerRef::Opponents)),
        outra => {
            if let Some(t) = valid::tipo_de_carta(outra) {
                Filter::HasType(t)
            } else if e_subtipo(outra) {
                Filter::HasSubtype(outra.to_string())
            } else {
                return valid::propriedade(outra);
            }
        }
    };
    Ok(Prop::Filtro(f))
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]
    use super::*;
    use mtg_core::mana::Color;
    use std::collections::BTreeMap;

    fn traduz(expr: &str, lugar: Lugar) -> Result<(Filter, Option<PlayerRef>), Recusa> {
        let svars = BTreeMap::new();
        let mut c = Coletor::new("X", &svars);
        filtro(expr, lugar, &mut c)
    }

    #[test]
    fn base_card_e_subtipo() {
        assert_eq!(traduz("Card", Lugar::Pilha).unwrap(), (Filter::Any, None));
        assert_eq!(traduz("Turtle", Lugar::Pilha).unwrap(), (Filter::HasSubtype("Turtle".into()), None));
        assert_eq!(
            traduz("Creature.Sliver+YouCtrl", Lugar::Campo).unwrap(),
            (Filter::And(vec![Filter::HasType(CardType::Creature), Filter::HasSubtype("Sliver".into())]), Some(PlayerRef::You))
        );
        assert_eq!(
            traduz("Instant,Sorcery", Lugar::Pilha).unwrap().0,
            Filter::Or(vec![Filter::HasType(CardType::Instant), Filter::HasType(CardType::Sorcery)])
        );
        assert!(traduz("Instant", Lugar::Campo).is_err(), "instantâneo nunca está no campo");
        assert!(traduz("Permanent", Lugar::Pilha).is_err());
    }

    #[test]
    fn propria_fonte_e_objeto_preso() {
        assert_eq!(traduz("Card.Self", Lugar::Campo).unwrap(), (Filter::IsSelf, None));
        assert_eq!(traduz("Creature.EquippedBy", Lugar::Campo).unwrap().0, Filter::And(vec![
            Filter::HasType(CardType::Creature),
            Filter::AttachedHost
        ]));
        assert!(e_a_propria("Card.Self") && !e_a_propria("Card.Self+kicked"));
    }

    #[test]
    fn dono_so_vale_fora_do_campo() {
        assert_eq!(traduz("Card.OppOwn", Lugar::Pilha).unwrap(), (Filter::Any, Some(PlayerRef::Opponents)));
        assert_eq!(traduz("Card.YouOwn", Lugar::Campo).unwrap_err().peca, "Prop:YouOwn");
    }

    #[test]
    fn propriedade_comum_cai_no_valid_e_desconhecida_recusa() {
        assert_eq!(
            traduz("Card.nonCreature", Lugar::Pilha).unwrap().0,
            Filter::Not(Box::new(Filter::HasType(CardType::Creature)))
        );
        assert_eq!(traduz("Card.Red", Lugar::Pilha).unwrap().0, Filter::HasColor(Color::Red));
        assert_eq!(traduz("Creature.kicked", Lugar::Campo).unwrap_err().peca, "Prop:kicked");
        assert_eq!(traduz("Emblem", Lugar::Campo).unwrap_err().peca, "Valid:Emblem");
        // Merge F2+F5: a propriedade cai em `valid::propriedade`, que a F2
        // ensinou a ler subtipo. "Adventure" continua recusando (casaria com
        // nada sem a face de aventura); "não é subtipo" (`nonWall`, F2) passa.
        assert_eq!(traduz("Card.Adventure", Lugar::Pilha).unwrap_err().peca, "Prop:Adventure");
        assert_eq!(traduz("Instant.Adventure,Sorcery.Adventure", Lugar::Pilha).unwrap_err().peca, "Prop:Adventure");
        assert_eq!(
            traduz("Creature.nonWall", Lugar::Campo).unwrap().0,
            Filter::And(vec![Filter::HasType(CardType::Creature), Filter::Not(Box::new(Filter::HasSubtype("Wall".into())))])
        );
        assert!(traduz("Creature.YouCtrl,Creature.OppCtrl", Lugar::Campo).is_err());
    }
}
