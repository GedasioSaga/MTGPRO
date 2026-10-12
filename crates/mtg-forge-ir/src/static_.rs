//! `S:` → `StaticAbility`.
//!
//! A forma de saída IMITA o compilador, medida no `definition` do gabarito:
//!
//! - cada modificação é UMA estática: "gets +1/+0 and has flying" vira duas
//!   (`ModifyPT` e `GrantKeywords`), com o mesmo `affects` e a mesma condição;
//! - "equipped/enchanted creature" é `AttachedHost` sozinho, e "~" é `IsSelf`;
//! - "can't be blocked except by X" guarda X; o Forge diz o contrário (quem
//!   NÃO pode bloquear), então o filtro do Forge é negado por De Morgan, que é
//!   como o compilador escreve ("nonArtifact+nonWhite" → `Or[Artifact, White]`);
//! - custo reduzido/aumentado mora na pilha, e "que você lança" entra no filtro
//!   como `ControlledBy`, não no `owner_scope`.
//!
//! O que a estática faz além disso (`AddAbility$`, `AddType$`, `SetColor$`,
//! `AffectedZone$`...) não é lido, e por isso recusa com a peça do parâmetro.
use mtg_core::card::{Ability, StaticAbility, StaticMod};
use mtg_core::ir::{Cmp, Condition, Filter, Keyword, PlayerRef, Selector, Value, ZoneScope};
use mtg_core::types::CardType;

use crate::coletor::Coletor;
use crate::expr::carta::{self, Lugar};
use crate::expr::count;
use crate::keyword;
use crate::params::Params;
use crate::recusa::Recusa;
use crate::script::pares;

/// Uma linha `S:` vira uma ou mais habilidades: estáticas, ou a palavra-chave
/// que o compilador usa para a mesma restrição (`CanBlockOnlyFlying`).
pub fn traduzir<'s>(valor: &'s str, linha: usize, col: &mut Coletor<'s>) -> Result<Vec<Ability>, Recusa> {
    let ps = pares(valor).map_err(|p| Recusa::new("Script:S", format!("corpo malformado '{p}'")).na_linha(linha))?;
    let Some((("Mode", modo), resto)) = ps.split_first().map(|(a, b)| (*a, b)) else {
        return Err(Recusa::new("Script:S", "estática sem Mode$").na_linha(linha));
    };
    let mut p = Params::new(format!("S:{modo}"), resto.to_vec(), linha)?;
    // `Secondary$` numa estática só esconde o texto dela na carta do Forge
    // (a frase já está na estática principal); não muda regra.
    match p.tomar("Secondary") {
        None | Some("True") => {}
        Some(v) => return Err(p.recusa("Secondary", format!("valor '{v}'"))),
    }
    let saida = match modo {
        "Continuous" => Saida::Estaticas(Box::new(continua(&mut p, col)?)),
        "CantAttack" | "CantBlock" | "CantAttack,CantBlock" => Saida::Estaticas(Box::new(proibicao(modo, &mut p, col)?)),
        "CantBlockBy" => nao_bloqueavel(&mut p, col)?,
        "ReduceCost" | "RaiseCost" => Saida::Estaticas(Box::new(custo(modo, &mut p, col)?)),
        _ => return Err(Recusa::sem_regra(format!("S:{modo}")).na_linha(linha)),
    };
    let text = col.texto(p.tomar("Description"));
    p.exigir_tudo_consumido()?;
    Ok(match saida {
        Saida::Palavra(k) => vec![Ability::Keyword(k)],
        Saida::Estaticas(partes) => {
            let (affects, condition, mods) = *partes;
            mods
            .into_iter()
            .map(|modification| {
                Ability::Static(StaticAbility {
                    condition: condition.clone(),
                    affects: affects.clone(),
                    modification,
                    text: text.clone(),
                })
            })
            .collect()
        }
    })
}

type Partes = (Selector, Condition, Vec<StaticMod>);

/// `Box` porque `Partes` (seletor + condição + lista) é muitas vezes maior
/// que uma palavra-chave, e o enum teria sempre o tamanho do maior.
enum Saida {
    Estaticas(Box<Partes>),
    Palavra(Keyword),
}

/// `S:Mode$ Continuous`: anthem, lorde, aura/equipamento que dá P/T ou
/// palavra-chave, P/T característico.
fn continua<'s>(p: &mut Params<'s>, col: &mut Coletor<'s>) -> Result<Partes, Recusa> {
    let cda = match p.tomar("CharacteristicDefining") {
        None => false,
        Some("True") => true,
        Some(v) => return Err(p.recusa("CharacteristicDefining", format!("valor '{v}'"))),
    };
    let affects = if cda {
        // CR 604.3: P/T característico é da própria carta, em qualquer zona.
        col.peca("S:Continuous[CDA]");
        Selector::battlefield(Filter::IsSelf)
    } else {
        afetados(p, col)?
    };
    let condition = condicao(p, col)?;
    let mut mods = Vec::new();
    let (ap, at) = (p.tomar("AddPower"), p.tomar("AddToughness"));
    if ap.is_some() || at.is_some() {
        let poder = quantidade_ou_zero(ap, col)?;
        let resistencia = quantidade_ou_zero(at, col)?;
        col.peca("S:Continuous[AddPT]");
        mods.push(StaticMod::ModifyPT(poder, resistencia));
    }
    match (p.tomar("SetPower"), p.tomar("SetToughness")) {
        (None, None) => {}
        (Some(sp), Some(st)) => {
            let (poder, resistencia) = (count::quantidade(sp, col)?, count::quantidade(st, col)?);
            if cda {
                mods.push(StaticMod::CharacteristicPT(poder, resistencia));
            } else {
                col.peca("S:Continuous[SetPT]");
                mods.push(StaticMod::SetPT(poder, resistencia));
            }
        }
        _ => return Err(p.recusa("SetPower", "só um de SetPower$/SetToughness$")),
    }
    if cda && mods.len() != 1 {
        return Err(p.recusa("CharacteristicDefining", "P/T característico sem SetPower$/SetToughness$"));
    }
    if let Some(kws) = p.tomar("AddKeyword") {
        let mut lista: Vec<Keyword> = Vec::new();
        for k in kws.split(" & ") {
            lista.push(keyword::traduzir(k, col)?);
        }
        col.peca("S:Continuous[AddKeyword]");
        mods.push(StaticMod::GrantKeywords(lista));
    }
    concedidas(p, &affects, col, &mut mods)?;
    if mods.is_empty() {
        // O motivo de verdade é o parâmetro que fala da modificação e que esta
        // regra não lê (`AddAbility$`, `AddType$`...): ele vem primeiro.
        p.exigir_tudo_consumido()?;
        return Err(p.recusa("Mode", "estática contínua sem modificação"));
    }
    Ok((affects, condition, mods))
}

/// `AddAbility$`/`AddTrigger$`: "enchanted creature has "<habilidade>"" vira
/// `GrantAbility`, uma estática por habilidade citada. Só no hospede de
/// aura/equipamento: é a única forma que o motor lê (`Game::abilities_of`, por
/// `attached_to`), e o compilador só a escreve assim.
fn concedidas<'s>(
    p: &mut Params<'s>,
    affects: &Selector,
    col: &mut Coletor<'s>,
    mods: &mut Vec<StaticMod>,
) -> Result<(), Recusa> {
    for chave in ["AddAbility", "AddTrigger"] {
        let Some(nomes) = p.tomar(chave) else { continue };
        if *affects != Selector::battlefield(Filter::AttachedHost) {
            return Err(p.recusa(chave, "habilidade concedida fora do hospede de aura/equipamento"));
        }
        for nome in nomes.split(" & ").map(str::trim) {
            let svar = col
                .svar(nome)
                .ok_or_else(|| Recusa::new("Script:SVar", format!("SVar '{nome}' referenciada e ausente")))?;
            let habilidade = if chave == "AddAbility" {
                let mut uma = crate::Traducao::default();
                crate::habilidade(&svar.valor, svar.numero, false, col, &mut uma)?;
                match (uma.abilities.pop(), uma.spell_effect) {
                    (Some(h), None) if uma.abilities.is_empty() => h,
                    _ => return Err(p.recusa(chave, "habilidade concedida que não é UMA ativada")),
                }
            } else {
                Ability::Triggered(crate::trigger::traduzir(&svar.valor, svar.numero, col)?)
            };
            mods.push(StaticMod::GrantAbility(Box::new(habilidade)));
        }
        col.peca(format!("S:Continuous[{chave}]"));
    }
    Ok(())
}

fn quantidade_ou_zero(v: Option<&str>, col: &mut Coletor) -> Result<Value, Recusa> {
    match v {
        None => Ok(Value::Const(0)),
        Some(v) => count::quantidade(v, col),
    }
}

/// `AffectedDefined$ Self/Enchanted/Equipped` ou `Affected$ <filtro>`.
fn afetados(p: &mut Params, col: &mut Coletor) -> Result<Selector, Recusa> {
    match (p.tomar("AffectedDefined"), p.tomar("Affected")) {
        (Some(def), restricao) => {
            let filtro = match def {
                "Self" => Filter::IsSelf,
                "Enchanted" | "Equipped" => Filter::AttachedHost,
                outro => return Err(p.recusa("AffectedDefined", format!("'{outro}'"))),
            };
            // O tipo ao lado do objeto definido não restringe: a aura só
            // encanta o que pode ("Enchant land" + `Affected$ Land`), o
            // equipamento só equipa criatura, e a própria carta é o que é.
            // Restrição com propriedade (`Creature.attacking`) recusa.
            match restricao {
                None | Some("Card" | "Permanent") => {}
                Some(r) if crate::expr::valid::tipo_de_carta(r).is_some() => {}
                Some(r) => return Err(p.recusa("Affected", format!("restrição '{r}' junto de AffectedDefined$"))),
            }
            col.peca(format!("S:AffectedDefined[{def}]"));
            Ok(Selector::battlefield(filtro))
        }
        (None, Some(afetado)) => seletor_do_campo(afetado, col),
        (None, None) => Err(p.recusa("Affected", "estática sem Affected$ nem AffectedDefined$")),
    }
}

/// Objeto no campo: `Card.Self` é a própria, o hospede perde o tipo.
pub(crate) fn seletor_do_campo(valid: &str, col: &mut Coletor) -> Result<Selector, Recusa> {
    if carta::e_a_propria(valid) {
        col.peca("Prop:Self");
        return Ok(Selector::battlefield(Filter::IsSelf));
    }
    let (filtro, dono) = carta::filtro(valid, Lugar::Campo, col)?;
    let filtro = if contem_hospede(&filtro) { Filter::AttachedHost } else { filtro };
    Ok(Selector { zone: ZoneScope::Battlefield, filter: filtro, owner_scope: dono, max: None })
}

/// `Creature.EnchantedBy` = `And[Creature, AttachedHost]`: o hospede sozinho.
/// Só quando o resto do `And` é o tipo criatura; outra restrição fica e recusa
/// adiante (não é a forma do compilador).
fn contem_hospede(f: &Filter) -> bool {
    match f {
        Filter::AttachedHost => true,
        Filter::And(itens) => {
            itens.contains(&Filter::AttachedHost)
                && itens.iter().all(|i| matches!(i, Filter::AttachedHost | Filter::HasType(CardType::Creature)))
        }
        _ => false,
    }
}

/// `Condition$ PlayerTurn` e `IsPresent$`; o resto recusa pela peça do
/// parâmetro (não consumido).
fn condicao(p: &mut Params, col: &mut Coletor) -> Result<Condition, Recusa> {
    let turno = match p.tomar("Condition") {
        None => None,
        Some("PlayerTurn") => {
            col.peca("Cond:PlayerTurn");
            Some(Condition::IsYourTurn)
        }
        // Limiar (palavra de habilidade): sete ou mais cartas no SEU cemitério,
        // na forma que o compilador escreve.
        Some("Threshold") => {
            col.peca("Cond:Threshold");
            let cemiterio = Selector { zone: ZoneScope::Graveyard, filter: Filter::Any, owner_scope: Some(PlayerRef::You), max: None };
            Some(Condition::Compare(Value::Count(cemiterio), Cmp::Ge, Value::Const(7)))
        }
        Some(c) => return Err(Recusa::sem_regra(format!("Cond:{c}")).na_linha(p.linha())),
    };
    let presente = match p.tomar("IsPresent") {
        None => None,
        Some(v) => {
            let (filtro, dono) = carta::filtro(v, Lugar::Campo, col)?;
            col.peca("Cond:IsPresent");
            Some(Condition::Exists(Selector { zone: ZoneScope::Battlefield, filter: filtro, owner_scope: dono, max: None }))
        }
    };
    match (turno, presente) {
        (None, None) => Ok(Condition::Always),
        (Some(c), None) | (None, Some(c)) => Ok(c),
        (Some(_), Some(_)) => Err(p.recusa("IsPresent", "Condition$ e IsPresent$ juntos")),
    }
}

/// "~ can't attack" / "creatures can't block".
/// `Mode$ CantAttack,CantBlock` é "can't attack or block": as duas, cada uma
/// medida pela própria peça.
fn proibicao(modo: &str, p: &mut Params, col: &mut Coletor) -> Result<Partes, Recusa> {
    let affects = seletor_do_campo(p.exigir("ValidCard")?, col)?;
    let mut mods = Vec::new();
    for m in modo.split(',') {
        mods.push(if m == "CantAttack" { StaticMod::CantAttack } else { StaticMod::CantBlock });
        col.peca(format!("S:{m}"));
    }
    Ok((affects, Condition::Always, mods))
}

/// "~ can't be blocked" / "can't be blocked except by X" / "can't be blocked
/// by X".
fn nao_bloqueavel(p: &mut Params, col: &mut Coletor) -> Result<Saida, Recusa> {
    let atacante = p.exigir("ValidAttacker")?;
    let bloqueador = p.tomar("ValidBlocker");
    // Quando a PRÓPRIA carta é a bloqueadora, a restrição é de quem ela pode
    // bloquear ("~ can block only creatures with flying"), não de quem bloqueia
    // um atacante. O compilador tem palavra-chave para um caso só.
    if bloqueador.is_some_and(|b| b.split(['.', '+', ',']).any(|x| x == "Self")) {
        if (atacante, bloqueador) == ("Creature.withoutFlying", Some("Creature.Self")) {
            col.peca("S:CantBlockBy[SoBloqueiaVoadora]");
            return Ok(Saida::Palavra(Keyword::CanBlockOnlyFlying));
        }
        return Err(p.recusa("ValidBlocker", "restrição de quem esta carta bloqueia sem forma no IR"));
    }
    let affects = seletor_do_campo(atacante, col)?;
    let m = match bloqueador {
        None => StaticMod::CantBeBlocked,
        Some(v) => {
            let (filtro, dono) = carta::filtro(v, Lugar::Campo, col)?;
            if dono.is_some() {
                return Err(p.recusa("ValidBlocker", format!("bloqueador com controlador '{v}'")));
            }
            StaticMod::CantBeBlockedExceptBy(negar(sem_criatura(filtro)))
        }
    };
    col.peca("S:CantBlockBy");
    Ok(Saida::Estaticas(Box::new((affects, Condition::Always, vec![m]))))
}

/// Quem bloqueia é sempre criatura: o tipo não restringe nada.
fn sem_criatura(f: Filter) -> Filter {
    let criatura = Filter::HasType(CardType::Creature);
    match f {
        f if f == criatura => Filter::Any,
        Filter::And(itens) => {
            let mut resto: Vec<Filter> = itens.into_iter().filter(|i| *i != criatura).collect();
            match resto.len() {
                0 => Filter::Any,
                1 => resto.pop().unwrap_or(Filter::Any),
                _ => Filter::And(resto),
            }
        }
        Filter::Or(itens) => Filter::Or(itens.into_iter().map(sem_criatura).collect()),
        outro => outro,
    }
}

/// Negação por De Morgan, sem `Not(Not(x))`.
fn negar(f: Filter) -> Filter {
    match f {
        Filter::Not(x) => *x,
        Filter::And(itens) => Filter::Or(itens.into_iter().map(negar).collect()),
        Filter::Or(itens) => Filter::And(itens.into_iter().map(negar).collect()),
        outro => Filter::Not(Box::new(outro)),
    }
}

/// "Instant and sorcery spells you cast cost {1} less to cast."
fn custo(modo: &str, p: &mut Params, col: &mut Coletor) -> Result<Partes, Recusa> {
    match p.exigir("Type")? {
        "Spell" => {}
        t => return Err(p.recusa("Type", format!("custo de '{t}'"))),
    }
    let (filtro, dono) = carta::filtro(p.exigir("ValidCard")?, Lugar::Pilha, col)?;
    if dono.is_some() {
        return Err(p.recusa("ValidCard", "controlador no filtro da mágica"));
    }
    let quem = match p.tomar("Activator") {
        None => None,
        Some("You") => Some(PlayerRef::You),
        Some("Opponent") => Some(PlayerRef::Opponents),
        Some(v) => return Err(p.recusa("Activator", format!("quem lança é '{v}'"))),
    };
    let filtro = match quem {
        None => filtro,
        Some(pr) => Filter::And(vec![filtro, Filter::ControlledBy(pr)]),
    };
    let quanto = count::quantidade(p.exigir("Amount")?, col)?;
    let m = if modo == "ReduceCost" {
        StaticMod::CostReduction(quanto, filtro.clone())
    } else {
        StaticMod::CostIncrease(quanto, filtro.clone())
    };
    col.peca(format!("S:{modo}"));
    let affects = Selector { zone: ZoneScope::Stack, filter: filtro, owner_scope: None, max: None };
    Ok((affects, Condition::Always, vec![m]))
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]
    use super::*;
    use mtg_core::mana::Color;
    use std::collections::BTreeMap;

    fn habilidades(linha: &str) -> Result<Vec<Ability>, Recusa> {
        let svars = BTreeMap::new();
        let mut c = Coletor::new("Teste", &svars);
        traduzir(linha, 1, &mut c)
    }

    fn estaticas(linha: &str) -> Result<Vec<StaticAbility>, Recusa> {
        Ok(habilidades(linha)?
            .into_iter()
            .map(|a| match a {
                Ability::Static(s) => s,
                outra => panic!("não é estática: {outra:?}"),
            })
            .collect())
    }

    #[test]
    fn so_bloqueia_voadora_e_a_palavra_chave_do_compilador() {
        let v = habilidades(
            "Mode$ CantBlockBy | ValidAttacker$ Creature.withoutFlying | ValidBlocker$ Creature.Self | Description$ x",
        )
        .unwrap();
        assert_eq!(v, vec![Ability::Keyword(Keyword::CanBlockOnlyFlying)]);
        // Outra restrição de quem ESTA carta bloqueia não tem forma no IR.
        let r = habilidades("Mode$ CantBlockBy | ValidAttacker$ Creature.powerGE2 | ValidBlocker$ Creature.Self");
        assert_eq!(r.unwrap_err().peca, "S:CantBlockBy/ValidBlocker");
    }

    #[test]
    fn nao_ataca_nem_bloqueia_e_limiar() {
        let v = estaticas("Mode$ CantAttack,CantBlock | ValidCard$ Creature.EnchantedBy").unwrap();
        assert_eq!(v.len(), 2);
        assert_eq!((&v[0].modification, &v[1].modification), (&StaticMod::CantAttack, &StaticMod::CantBlock));
        assert!(v.iter().all(|s| s.affects == Selector::battlefield(Filter::AttachedHost)));
        let v = estaticas("Mode$ Continuous | AffectedDefined$ Self | AddPower$ 1 | Condition$ Threshold").unwrap();
        let cemiterio =
            Selector { zone: ZoneScope::Graveyard, filter: Filter::Any, owner_scope: Some(PlayerRef::You), max: None };
        assert_eq!(v[0].condition, Condition::Compare(Value::Count(cemiterio), Cmp::Ge, Value::Const(7)));
    }

    #[test]
    fn aura_concede_habilidade_citada_ao_hospede() {
        let mut svars = BTreeMap::new();
        svars.insert(
            "Dano".to_string(),
            crate::script::Svar { valor: "AB$ DealDamage | Cost$ T | ValidTgts$ Any | NumDmg$ 1".to_string(), numero: 4 },
        );
        let mut c = Coletor::new("Teste", &svars);
        let v = traduzir("Mode$ Continuous | AffectedDefined$ Enchanted | Affected$ Land | AddAbility$ Dano", 1, &mut c)
            .unwrap();
        let [Ability::Static(s)] = v.as_slice() else { panic!("{v:?}") };
        assert_eq!(s.affects, Selector::battlefield(Filter::AttachedHost));
        let StaticMod::GrantAbility(h) = &s.modification else { panic!("{:?}", s.modification) };
        assert!(matches!(**h, Ability::Activated(_)), "{h:?}");
        assert!(c.svar_usada("Dano"));
        // Fora do hospede o motor não lê a habilidade concedida.
        let mut c = Coletor::new("Teste", &svars);
        let r = traduzir("Mode$ Continuous | Affected$ Creature.YouCtrl | AddAbility$ Dano", 1, &mut c);
        assert_eq!(r.unwrap_err().peca, "S:Continuous/AddAbility");
    }

    #[test]
    fn anthem_de_outras_criaturas_suas() {
        let v = estaticas("Mode$ Continuous | Affected$ Creature.Other+YouCtrl | AddPower$ 1 | AddToughness$ 1").unwrap();
        assert_eq!(v.len(), 1);
        assert_eq!(v[0].affects.owner_scope, Some(PlayerRef::You));
        assert_eq!(v[0].affects.filter, Filter::And(vec![Filter::HasType(CardType::Creature), Filter::IsOther]));
        assert_eq!(v[0].modification, StaticMod::ModifyPT(Value::Const(1), Value::Const(1)));
    }

    #[test]
    fn equipamento_vira_duas_estaticas_no_hospede() {
        let v = estaticas(
            "Mode$ Continuous | AffectedDefined$ Equipped | Affected$ Creature | AddPower$ 1 | AddKeyword$ Flying & Haste",
        )
        .unwrap();
        assert_eq!(v.len(), 2);
        assert!(v.iter().all(|s| s.affects == Selector::battlefield(Filter::AttachedHost)));
        assert_eq!(v[0].modification, StaticMod::ModifyPT(Value::Const(1), Value::Const(0)));
        assert_eq!(v[1].modification, StaticMod::GrantKeywords(vec![Keyword::Flying, Keyword::Haste]));
    }

    #[test]
    fn condicoes_de_turno_e_presenca() {
        let v = estaticas("Mode$ Continuous | AffectedDefined$ Self | AddKeyword$ First Strike | Condition$ PlayerTurn")
            .unwrap();
        assert_eq!(v[0].condition, Condition::IsYourTurn);
        let v = estaticas("Mode$ Continuous | AffectedDefined$ Self | AddKeyword$ Flying | IsPresent$ Artifact.YouCtrl")
            .unwrap();
        assert_eq!(
            v[0].condition,
            Condition::Exists(Selector::battlefield(Filter::HasType(CardType::Artifact)).yours())
        );
        let r = estaticas("Mode$ Continuous | AffectedDefined$ Self | AddKeyword$ Flying | Condition$ Hellbent");
        assert_eq!(r.unwrap_err().peca, "Cond:Hellbent");
    }

    #[test]
    fn nao_bloqueavel_nega_o_bloqueador_do_forge() {
        let v = estaticas("Mode$ CantBlockBy | ValidAttacker$ Creature.Self | ValidBlocker$ Creature.nonArtifact+nonWhite")
            .unwrap();
        assert_eq!(v[0].affects, Selector::battlefield(Filter::IsSelf));
        assert_eq!(
            v[0].modification,
            StaticMod::CantBeBlockedExceptBy(Filter::Or(vec![
                Filter::HasType(CardType::Artifact),
                Filter::HasColor(Color::White)
            ]))
        );
        let v = estaticas("Mode$ CantBlockBy | ValidAttacker$ Creature.Self | ValidBlocker$ Creature.powerGE3").unwrap();
        assert_eq!(v[0].modification, StaticMod::CantBeBlockedExceptBy(Filter::Not(Box::new(Filter::PowerAtLeast(3)))));
        let v = estaticas("Mode$ CantBlockBy | ValidAttacker$ Creature.EnchantedBy").unwrap();
        assert_eq!(v[0].affects, Selector::battlefield(Filter::AttachedHost));
        assert_eq!(v[0].modification, StaticMod::CantBeBlocked);
    }

    #[test]
    fn custo_de_quem_lanca_vai_no_filtro() {
        let v = estaticas("Mode$ ReduceCost | ValidCard$ Instant,Sorcery | Type$ Spell | Activator$ You | Amount$ 1")
            .unwrap();
        let f = Filter::And(vec![
            Filter::Or(vec![Filter::HasType(CardType::Instant), Filter::HasType(CardType::Sorcery)]),
            Filter::ControlledBy(PlayerRef::You),
        ]);
        assert_eq!(v[0].affects.zone, ZoneScope::Stack);
        assert_eq!(v[0].modification, StaticMod::CostReduction(Value::Const(1), f));
        let r = estaticas("Mode$ RaiseCost | ValidCard$ Card | Type$ Ability | Amount$ 1");
        assert_eq!(r.unwrap_err().peca, "S:RaiseCost/Type");
    }

    #[test]
    fn o_que_nao_le_recusa_com_a_peca() {
        let r = estaticas("Mode$ Continuous | Affected$ Creature.YouCtrl | AddAbility$ X");
        assert_eq!(r.unwrap_err().peca, "S:Continuous/AddAbility", "o parâmetro não lido é o motivo");
        let r = estaticas("Mode$ Continuous | Affected$ Creature.YouCtrl");
        assert_eq!(r.unwrap_err().peca, "S:Continuous/Mode", "sem modificação nenhuma");
        let r = estaticas("Mode$ Continuous | Affected$ Creature.YouCtrl | AddPower$ 1 | AddAbility$ X");
        assert_eq!(r.unwrap_err().peca, "S:Continuous/AddAbility");
        let r = estaticas("Mode$ Continuous | Affected$ Card.YouCtrl | AffectedZone$ Graveyard | AddKeyword$ Flying");
        assert_eq!(r.unwrap_err().peca, "S:Continuous/AffectedZone");
        // Merge F3+F5: `Ward:1` (custo só de mana) ganhou regra na F3; a
        // palavra-chave sem regra continua sendo a de custo de outra espécie.
        let r = estaticas("Mode$ Continuous | Affected$ Creature | AddKeyword$ Ward:PayLife<2>");
        assert_eq!(r.unwrap_err().peca, "K:Ward");
        let r = estaticas("Mode$ Panharmonicon | ValidMode$ ChangesZone");
        assert_eq!(r.unwrap_err().peca, "S:Panharmonicon");
    }
}
