//! `T:` → `TriggeredAbility`. Fase 1: só "quando ESTA carta entra no campo".
//!
//! `T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$
//! Card.Self | Execute$ X` vira `EntersBattlefield(Selector{Battlefield,
//! IsSelf})`, a forma que o compilador escreve para "When ~ enters". `Origin$`
//! ausente é "qualquer zona" no Forge, o mesmo que `Any`. "Você pode" é
//! `OptionalDecider$ You` e vira `optional: true` — também como o compilador,
//! que não usa `Effect::May` para isso.
use mtg_core::card::{TriggerCondition, TriggeredAbility};
use mtg_core::ir::{Condition, Filter, Selector};

use crate::coletor::Coletor;
use crate::efeito;
use crate::params::Params;
use crate::recusa::Recusa;
use crate::script::pares;

pub const PECA_ETB: &str = "T:ChangesZone[Any>Battlefield]";

pub fn traduzir<'s>(valor: &'s str, linha: usize, col: &mut Coletor<'s>) -> Result<TriggeredAbility, Recusa> {
    let ps = pares(valor).map_err(|p| Recusa::new("Script:T", format!("corpo malformado '{p}'")).na_linha(linha))?;
    let Some((("Mode", modo), resto)) = ps.split_first().map(|(a, b)| (*a, b)) else {
        return Err(Recusa::new("Script:T", "gatilho sem Mode$").na_linha(linha));
    };
    if modo != "ChangesZone" {
        return Err(Recusa::sem_regra(format!("T:{modo}")).na_linha(linha));
    }
    let mut p = Params::new("T:ChangesZone", resto.to_vec(), linha)?;
    let origem = p.tomar("Origin").unwrap_or("Any");
    let destino = p.exigir("Destination")?;
    if origem != "Any" || destino != "Battlefield" {
        return Err(Recusa::sem_regra(format!("T:ChangesZone[{origem}>{destino}]")).na_linha(linha));
    }
    let valida = p.exigir("ValidCard")?;
    if valida != "Card.Self" {
        return Err(p.recusa("ValidCard", format!("só 'Card.Self' nesta fase, veio '{valida}'")));
    }
    // A carta só dispara o próprio ETB estando no campo: dizer isso de novo
    // não muda nada. Outra zona mudaria.
    match p.tomar("TriggerZones") {
        None | Some("Battlefield") => {}
        Some(z) => return Err(p.recusa("TriggerZones", format!("zona '{z}'"))),
    }
    let optional = match p.tomar("OptionalDecider") {
        None => false,
        Some("You") => true,
        Some(outro) => return Err(p.recusa("OptionalDecider", format!("quem decide é '{outro}'"))),
    };
    let execute = p.exigir("Execute")?;
    let descricao = p.tomar("TriggerDescription");
    p.exigir_tudo_consumido()?;

    let effect = efeito::traduzir_svar(execute, col, 1).map_err(|r| r.na_linha(linha))?;
    col.peca(PECA_ETB);
    col.peca("Prop:Self");
    Ok(TriggeredAbility {
        trigger: TriggerCondition::EntersBattlefield(Selector::battlefield(Filter::IsSelf)),
        intervening_if: Condition::Always,
        targets: col.fechar_habilidade(),
        effect,
        optional,
        once_per_turn: false,
        triggers_from_graveyard: false,
        text: col.texto(descricao),
    })
}
