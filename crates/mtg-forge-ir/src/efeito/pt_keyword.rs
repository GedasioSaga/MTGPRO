//! Família P/T e palavra-chave: `Pump`, `PumpAll`, `Debuff`, `Protection`,
//! `Animate`/`AnimateAll` (só P/T base e palavra-chave).
//!
//! Formas medidas no `definition` do gabarito (sync de 12/10/2026):
//!
//! - "target creature gets +2/+0 until end of turn" é `ModifyPT{Target(i),
//!   Const(2), Const(0), EndOfTurn}` — bônus ausente é `Const(0)`;
//! - "~ gains flying until end of turn" é `GrantKeywords{SelfObject,
//!   [Flying], EndOfTurn}`;
//! - "gets +2/+2 and gains reach" é `Sequence[ModifyPT, GrantKeywords]`,
//!   nessa ordem e com o MESMO alvo nos dois;
//! - plural ("creatures you control get +2/+0") troca o alvo por
//!   `ObjRef::All(Selector{Battlefield, filtro, dono})`;
//! - "doesn't untap during its controller's next untap step" é `Freeze`.
//!
//! Sem `ValidTgts$` nem `Defined$`, o Forge resolve o efeito na própria carta
//! (`AbilityUtils.getDefinedCards` com `Defined` nulo é `Self`): "{B}: ~ gets
//! +1/+1" vem escrito sem `Defined$` em metade dos scripts.
use mtg_core::ir::{Duration, Effect, Keyword, ObjRef, Selector, TargetKind, Value, ZoneScope};

use crate::coletor::Coletor;
use crate::expr::{count, defined, valid};
use crate::keyword;
use crate::params::Params;
use crate::recusa::Recusa;

/// "This card doesn't untap during your next untap step." — o "your" é o
/// controlador da criatura, e o Forge tira a palavra-chave depois desse passo
/// de desvirar: é `Effect::Freeze`.
const NAO_DESVIRA: &str = "This card doesn't untap during your next untap step.";
/// "CARDNAME can't attack or block." como palavra-chave oculta de `Pump`.
const NAO_ATACA_NEM_BLOQUEIA: &str = "CARDNAME can't attack or block.";

/// Peça do `Pump` que só escolhe alvo: medida à parte de `API:Pump`, porque é
/// outro uso do mesmo nome.
pub const PECA_SO_ALVO: &str = "API:Pump[só alvo]";

/// `Pump`: bônus de P/T e/ou palavra-chave num objeto, até o fim do turno.
pub fn pump<'s>(p: &mut Params<'s>, col: &mut Coletor<'s>) -> Result<Effect, Recusa> {
    if p.tomar("KW").is_none() && p.tomar("NumAtt").is_none() && p.tomar("NumDef").is_none() {
        return so_escolher_alvo(p, col);
    }
    let alvo = objeto_do_efeito(p, col)?;
    let kw = p.tomar("KW");
    if let Some(oculta) = kw.and_then(|k| k.strip_prefix("HIDDEN ")) {
        return palavra_oculta(p, col, alvo, oculta);
    }
    let duration = duracao(p, col)?;
    bonus_e_palavras(p, col, alvo, kw, duration)
}

/// `PumpAll`: o mesmo, em todo permanente que casa `ValidCards$`.
pub fn pump_all<'s>(p: &mut Params<'s>, col: &mut Coletor<'s>) -> Result<Effect, Recusa> {
    let valid = p.exigir("ValidCards")?;
    let alvo = ObjRef::All(selecao(valid, col)?);
    let kw = p.tomar("KW");
    let duration = duracao(p, col)?;
    bonus_e_palavras(p, col, alvo, kw, duration)
}

/// `Debuff`: "target creature loses flying until end of turn".
///
/// Perder "Protection from <cor>" o Forge trata à parte (desfaz também a
/// proteção das Auras "Ward" e a de "each color"); o IR não tem essa costura,
/// então proteção na lista recusa.
pub fn debuff<'s>(p: &mut Params<'s>, col: &mut Coletor<'s>) -> Result<Effect, Recusa> {
    let alvo = objeto_do_efeito(p, col)?;
    let lista = p.exigir("Keywords")?;
    let keywords = keyword::lista(lista, col).map_err(|r| r.na_linha(p.linha()))?;
    if keywords.iter().any(|k| matches!(k, Keyword::Protection(_))) {
        return Err(p.recusa("Keywords", "perder proteção de cor: o Forge desfaz também proteções derivadas"));
    }
    let duration = duracao(p, col)?;
    Ok(Effect::LoseKeywords { target: alvo, keywords, duration })
}

/// `Protection` com cores fixas (`Gains$ red` ou `Gains$ black,red`): ganhar
/// proteção é ganhar a palavra-chave. A escolha (`Gains$ Choice`, a forma de
/// longe mais comum) não tem forma no IR e recusa.
pub fn protection<'s>(p: &mut Params<'s>, col: &mut Coletor<'s>) -> Result<Effect, Recusa> {
    let alvo = objeto_do_efeito(p, col)?;
    let ganhos = p.exigir("Gains")?;
    let mut keywords = Vec::new();
    for cor in ganhos.split(',') {
        let k = keyword::traduzir(&format!("Protection from {}", cor.trim()), col)
            .map_err(|_| p.recusa("Gains", format!("proteção de '{cor}' sem forma no IR")))?;
        keywords.push(k);
    }
    let duration = duracao(p, col)?;
    Ok(Effect::GrantKeywords { target: alvo, keywords, duration })
}

/// `Pump` sem bônus nem palavra-chave: o Forge o usa como suporte de um elo
/// seguinte — escolhe o alvo (objeto OU jogador) que o `SubAbility$` lê por
/// `Defined$ Targeted`, ou só pendura o elo seguinte num custo. O Forge não
/// faz nada nele (`applyPump` sem bônus e sem palavra-chave não muda a
/// carta), então o efeito é `Nothing` e o alvo continua na lista da
/// habilidade. Sem elo seguinte não há o que suportar: recusa.
fn so_escolher_alvo<'s>(p: &mut Params<'s>, col: &mut Coletor<'s>) -> Result<Effect, Recusa> {
    let valid = p.tomar("ValidTgts");
    if p.tomar("SubAbility").is_none() {
        return Err(sem_efeito(p, "NumAtt", "sem bônus de P/T nem palavra-chave, e sem elo seguinte"));
    }
    if let Some(v) = valid {
        let e = valid::alvo(v, p.tomar("TgtPrompt"), col)?;
        col.novo_alvo(e.kind, e.descricao)?;
    }
    // `Defined$` sem efeito fica sem consumir e recusa no despacho: não há
    // uso conhecido que precise dele.
    col.peca(PECA_SO_ALVO);
    Ok(Effect::Nothing)
}

/// O objeto do efeito: alvo (`ValidTgts$`), `Defined$`, ou a própria carta.
fn objeto_do_efeito<'s>(p: &mut Params<'s>, col: &mut Coletor<'s>) -> Result<ObjRef, Recusa> {
    match (p.tomar("ValidTgts"), p.tomar("Defined")) {
        (Some(_), Some(_)) => Err(p.recusa("Defined", "ValidTgts$ e Defined$ no mesmo elo")),
        (Some(v), None) => {
            let e = valid::alvo(v, p.tomar("TgtPrompt"), col)?;
            if !matches!(e.kind, TargetKind::Object(_)) {
                // `SP$ Pump | ValidTgts$ Player` é o truque do Forge para só
                // escolher um jogador que o elo seguinte usa (Donate).
                return Err(p.recusa("ValidTgts", format!("alvo de objeto esperado, veio '{v}'")));
            }
            Ok(ObjRef::Target(col.novo_alvo(e.kind, e.descricao)?))
        }
        (None, Some(d)) => defined::objeto(d, col).map_err(|r| r.na_linha(p.linha())),
        (None, None) => {
            col.peca("Def:Self");
            Ok(ObjRef::SelfObject)
        }
    }
}

/// `Animate` sem mudar tipo: P/T BASE (`Power$`/`Toughness$`, camada 7b, é
/// `SetPT`) e/ou palavra-chave (`Keywords$`, `GrantKeywords`). Virar criatura
/// (`Types$`), cor, habilidade citada e "perde todas as habilidades" não têm
/// efeito de uma vez no IR e recusam pelo parâmetro.
pub fn animate<'s>(p: &mut Params<'s>, col: &mut Coletor<'s>) -> Result<Effect, Recusa> {
    let alvo = objeto_do_efeito(p, col)?;
    pt_base_e_palavras(p, col, alvo)
}

/// `AnimateAll`: o mesmo em todo permanente que casa `ValidCards$`.
pub fn animate_all<'s>(p: &mut Params<'s>, col: &mut Coletor<'s>) -> Result<Effect, Recusa> {
    let valid = p.exigir("ValidCards")?;
    let alvo = ObjRef::All(selecao(valid, col)?);
    pt_base_e_palavras(p, col, alvo)
}

fn pt_base_e_palavras<'s>(p: &mut Params<'s>, col: &mut Coletor<'s>, alvo: ObjRef) -> Result<Effect, Recusa> {
    // Sem isto, um Animate que só muda o tipo cairia em "sem P/T nem
    // palavra-chave" e o ranking perderia a peça certa (`Types`).
    if p.tomar("Types").is_some() {
        return Err(p.recusa("Types", crate::params::MOTIVO_PARAMETRO));
    }
    let duration = duracao(p, col)?;
    let mut efeitos = Vec::new();
    match (p.tomar("Power"), p.tomar("Toughness")) {
        (None, None) => {}
        (Some(forca), Some(resistencia)) => {
            let power = count::quantidade(forca, col)?;
            let toughness = count::quantidade(resistencia, col)?;
            efeitos.push(Effect::SetPT { target: alvo.clone(), power, toughness, duration });
        }
        // O Forge muda só um dos dois; `SetPT` muda os dois juntos.
        _ => return Err(p.recusa("Power", "P/T base de um lado só")),
    }
    if let Some(k) = p.tomar("Keywords") {
        let keywords = keyword::lista(k, col).map_err(|r| r.na_linha(p.linha()))?;
        efeitos.push(Effect::GrantKeywords { target: alvo, keywords, duration });
    }
    match efeitos.len() {
        0 => Err(sem_efeito(p, "Power", "sem P/T base nem palavra-chave")),
        1 => Ok(efeitos.pop().unwrap_or(Effect::Nothing)),
        _ => Ok(Effect::Sequence(efeitos)),
    }
}

/// Recusa de um elo que não produziu efeito: se sobrou parâmetro sem ler, é
/// ELE o motivo (`Triggers$`, `Abilities$`, `Colors$`...), e não a falta de
/// bônus — assim o ranking aponta a peça que de fato falta.
fn sem_efeito(p: &Params, sufixo: &str, motivo: &str) -> Recusa {
    match p.exigir_tudo_consumido() {
        Err(r) => r,
        Ok(()) => p.recusa(sufixo, motivo),
    }
}

/// `Duration$`: ausente é até o fim do turno. As outras são peça própria
/// (`Dur:<nome>`): o gabarito quase não as tem, e assim cada uma é medida e
/// liberada separada da API que a usa.
fn duracao(p: &mut Params, col: &mut Coletor) -> Result<Duration, Recusa> {
    let (peca, d) = match p.tomar("Duration") {
        None => return Ok(Duration::EndOfTurn),
        Some("UntilYourNextTurn") => ("Dur:UntilYourNextTurn", Duration::YourNextTurn),
        Some("Permanent") => ("Dur:Permanent", Duration::Permanent),
        Some(v) => return Err(p.recusa("Duration", format!("duração '{v}'"))),
    };
    col.peca(peca);
    Ok(d)
}

/// `ModifyPT` e/ou `GrantKeywords` no mesmo objeto, na ordem do compilador.
fn bonus_e_palavras<'s>(
    p: &mut Params<'s>,
    col: &mut Coletor<'s>,
    alvo: ObjRef,
    kw: Option<&'s str>,
    duration: Duration,
) -> Result<Effect, Recusa> {
    let (forca, resistencia) = (p.tomar("NumAtt"), p.tomar("NumDef"));
    let mut efeitos = Vec::new();
    if forca.is_some() || resistencia.is_some() {
        let power = bonus(forca, col)?;
        let toughness = bonus(resistencia, col)?;
        // O mesmo objeto aparece nos dois efeitos: o IR guarda cada um por
        // valor, então a referência é copiada de propósito (como no compilador).
        efeitos.push(Effect::ModifyPT { target: alvo.clone(), power, toughness, duration });
    }
    if let Some(k) = kw {
        let keywords = keyword::lista(k, col).map_err(|r| r.na_linha(p.linha()))?;
        efeitos.push(Effect::GrantKeywords { target: alvo, keywords, duration });
    }
    match efeitos.len() {
        0 => Err(sem_efeito(p, "NumAtt", "sem bônus de P/T nem palavra-chave")),
        1 => Ok(efeitos.pop().unwrap_or(Effect::Nothing)),
        _ => Ok(Effect::Sequence(efeitos)),
    }
}

/// `NumAtt$ +2`, `NumDef$ -1`, `NumAtt$ +X`, `NumAtt$ -X`. Ausente é zero.
fn bonus(v: Option<&str>, col: &mut Coletor) -> Result<Value, Recusa> {
    let Some(v) = v.map(str::trim) else {
        return Ok(Value::Const(0));
    };
    if let Ok(n) = v.parse::<i32>() {
        return Ok(Value::Const(n));
    }
    // "-X/-X" é `Neg(X)` no compilador (`amount.rs`, sinal de menos do bônus
    // simbólico); "+X" e "X" são o próprio X.
    match v.strip_prefix('-') {
        Some(resto) => Ok(Value::Neg(Box::new(count::quantidade(resto, col)?))),
        None => count::quantidade(v.strip_prefix('+').unwrap_or(v), col),
    }
}

/// `KW$ HIDDEN ...` sozinho: a palavra-chave oculta do Forge é uma restrição
/// que o IR diz com efeito próprio.
fn palavra_oculta<'s>(p: &mut Params<'s>, col: &mut Coletor<'s>, alvo: ObjRef, oculta: &str) -> Result<Effect, Recusa> {
    if p.tomar("NumAtt").is_some() || p.tomar("NumDef").is_some() {
        return Err(p.recusa("KW", "palavra-chave oculta junto de bônus de P/T"));
    }
    match oculta {
        // Sem `Duration$ Permanent` o Forge tira a palavra-chave no fim do
        // turno, ANTES do próximo desvirar da criatura alheia — outra regra.
        NAO_DESVIRA => match p.tomar("Duration") {
            Some("Permanent") => {
                col.peca(format!("K:HIDDEN {NAO_DESVIRA}"));
                Ok(Effect::Freeze { target: alvo })
            }
            outra => Err(p.recusa("Duration", format!("não desvirar com duração '{}'", outra.unwrap_or("fim do turno")))),
        },
        NAO_ATACA_NEM_BLOQUEIA => {
            let duration = duracao(p, col)?;
            col.peca(format!("K:HIDDEN {NAO_ATACA_NEM_BLOQUEIA}"));
            Ok(Effect::CantAttackOrBlock { target: alvo, duration })
        }
        outra => Err(Recusa::sem_regra(format!("K:HIDDEN {outra}")).na_linha(p.linha())),
    }
}

/// `ValidCards$ Creature.YouCtrl,Planeswalker.YouCtrl` → um seletor do campo.
/// Mesma gramática do alvo ([`valid::filtro_de_objeto`]); um seletor só tem um
/// dono, então alternativas com donos diferentes recusam.
fn selecao(valid: &str, col: &mut Coletor) -> Result<Selector, Recusa> {
    let mut filtros = Vec::new();
    let mut dono = None;
    for (i, alt) in valid.split(',').map(str::trim).enumerate() {
        let (f, d) = valid::filtro_de_objeto(alt, col)?;
        if i > 0 && d != dono {
            return Err(Recusa::new("Valid:controlador", format!("alternativas com controladores diferentes em '{valid}'")));
        }
        dono = d;
        filtros.push(f);
    }
    let filter = match filtros.len() {
        1 => filtros.pop().unwrap_or(mtg_core::ir::Filter::Any),
        _ => mtg_core::ir::Filter::Or(filtros),
    };
    Ok(Selector { zone: ZoneScope::Battlefield, filter, owner_scope: dono, max: None })
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]
    use super::*;
    use crate::efeito::traduzir_efeito;
    use crate::script::pares;
    use mtg_core::ir::{Filter, PlayerRef};
    use mtg_core::mana::Color;
    use mtg_core::types::CardType;
    use std::collections::BTreeMap;

    /// Traduz um elo isolado e devolve o efeito, os alvos e as peças.
    fn elo(corpo: &str) -> Result<(Effect, usize, Vec<String>), crate::recusa::Recusa> {
        elo_com(corpo, &[])
    }

    /// Como [`elo`], com SVars (`nome`, corpo) para a cadeia de `SubAbility$`.
    fn elo_com(corpo: &str, svs: &[(&str, &str)]) -> Result<(Effect, usize, Vec<String>), crate::recusa::Recusa> {
        let svars: BTreeMap<String, crate::script::Svar> = svs
            .iter()
            .map(|(n, v)| (n.to_string(), crate::script::Svar { valor: v.to_string(), numero: 2 }))
            .collect();
        let mut col = Coletor::new("Teste", &svars);
        let ps = pares(corpo).unwrap();
        let ((_, api), resto) = ps.split_first().map(|(a, b)| (*a, b)).unwrap();
        let p = Params::new(format!("API:{api}"), resto.to_vec(), 1)?;
        let e = traduzir_efeito(api, p, &mut col, 0)?;
        let alvos = col.fechar_habilidade().len();
        Ok((e, alvos, col.into_pecas().into_iter().collect()))
    }

    fn pt(target: ObjRef, p: i32, t: i32) -> Effect {
        Effect::ModifyPT { target, power: Value::Const(p), toughness: Value::Const(t), duration: Duration::EndOfTurn }
    }

    #[test]
    fn bonus_em_alvo_com_resistencia_ausente_zero() {
        let (e, alvos, pecas) = elo("SP$ Pump | ValidTgts$ Creature | NumAtt$ +2").unwrap();
        assert_eq!(e, pt(ObjRef::Target(0), 2, 0));
        assert_eq!(alvos, 1);
        assert!(pecas.contains(&"API:Pump".to_string()));
        let (e, _, _) = elo("SP$ Pump | ValidTgts$ Creature | NumAtt$ -4 | NumDef$ -4 | IsCurse$ True").unwrap();
        assert_eq!(e, pt(ObjRef::Target(0), -4, -4));
    }

    #[test]
    fn sem_alvo_nem_defined_e_a_propria_carta() {
        let (e, alvos, pecas) = elo("AB$ Pump | NumAtt$ +1 | NumDef$ +1").unwrap();
        assert_eq!(e, pt(ObjRef::SelfObject, 1, 1));
        assert_eq!(alvos, 0);
        assert!(pecas.contains(&"Def:Self".to_string()));
        let (e, _, _) = elo("AB$ Pump | Defined$ Self | KW$ First Strike").unwrap();
        assert_eq!(
            e,
            Effect::GrantKeywords {
                target: ObjRef::SelfObject,
                keywords: vec![Keyword::FirstStrike],
                duration: Duration::EndOfTurn
            }
        );
    }

    #[test]
    fn bonus_e_palavra_chave_na_ordem_do_compilador() {
        let (e, _, pecas) = elo("SP$ Pump | ValidTgts$ Creature | NumAtt$ +2 | NumDef$ +2 | KW$ Reach & Trample").unwrap();
        assert_eq!(
            e,
            Effect::Sequence(vec![
                pt(ObjRef::Target(0), 2, 2),
                Effect::GrantKeywords {
                    target: ObjRef::Target(0),
                    keywords: vec![Keyword::Reach, Keyword::Trample],
                    duration: Duration::EndOfTurn
                },
            ])
        );
        assert!(pecas.contains(&"K:Reach".to_string()) && pecas.contains(&"K:Trample".to_string()));
    }

    #[test]
    fn pump_all_vira_todos_do_seletor() {
        let (e, alvos, _) = elo("SP$ PumpAll | ValidCards$ Creature.YouCtrl | NumAtt$ +2").unwrap();
        let sel = Selector::creatures().yours();
        assert_eq!(e, pt(ObjRef::All(sel), 2, 0));
        assert_eq!(alvos, 0);
        let (e, _, _) = elo("SP$ PumpAll | ValidCards$ Creature.blocking | KW$ First Strike").unwrap();
        let Effect::GrantKeywords { target: ObjRef::All(sel), .. } = e else { panic!("forma errada") };
        assert_eq!(sel.filter, Filter::And(vec![Filter::HasType(CardType::Creature), Filter::Blocking]));
        assert_eq!(sel.owner_scope, None);
    }

    #[test]
    fn oculta_nao_desvira_so_com_duracao_permanente() {
        let (e, _, pecas) =
            elo("AB$ Pump | ValidTgts$ Creature | KW$ HIDDEN This card doesn't untap during your next untap step. | Duration$ Permanent")
                .unwrap();
        assert_eq!(e, Effect::Freeze { target: ObjRef::Target(0) });
        assert!(pecas.iter().any(|p| p.starts_with("K:HIDDEN This card")));
        let r = elo("AB$ Pump | ValidTgts$ Creature | KW$ HIDDEN This card doesn't untap during your next untap step.")
            .unwrap_err();
        assert_eq!(r.peca, "API:Pump/Duration");
        let (e, _, _) = elo("SP$ Pump | ValidTgts$ Creature | KW$ HIDDEN CARDNAME can't attack or block.").unwrap();
        assert_eq!(e, Effect::CantAttackOrBlock { target: ObjRef::Target(0), duration: Duration::EndOfTurn });
        assert_eq!(elo("SP$ Pump | ValidTgts$ Creature | KW$ HIDDEN CARDNAME can't block.").unwrap_err().peca, "K:HIDDEN CARDNAME can't block.");
    }

    #[test]
    fn duracao_e_bonus_variavel() {
        let (e, _, pecas) = elo("SP$ Pump | ValidTgts$ Creature | NumAtt$ +1 | Duration$ UntilYourNextTurn").unwrap();
        let Effect::ModifyPT { duration, .. } = e else { panic!("forma errada") };
        assert_eq!(duration, Duration::YourNextTurn);
        assert!(pecas.contains(&"Dur:UntilYourNextTurn".to_string()));
        assert_eq!(elo("SP$ Pump | ValidTgts$ Creature | NumAtt$ +1 | Duration$ Perpetual").unwrap_err().peca, "API:Pump/Duration");
        // Quantidade calculada recusa pela peça de contagem, com o sinal fora.
        assert_eq!(elo("SP$ Pump | ValidTgts$ Creature | NumAtt$ -X").unwrap_err().peca, "Cnt:X");
        assert_eq!(elo("SP$ Pump | ValidTgts$ Creature | NumAtt$ Double").unwrap_err().peca, "Cnt:Double");
    }

    #[test]
    fn pump_vazio_so_escolhe_o_alvo_do_elo_seguinte() {
        let svs = [("DBPerde", "DB$ LoseLife | Defined$ Targeted | LifeAmount$ 2")];
        let (e, alvos, pecas) = elo_com("SP$ Pump | ValidTgts$ Player | SubAbility$ DBPerde", &svs).unwrap();
        assert_eq!(e, Effect::LoseLife { amount: Value::Const(2), player: PlayerRef::Target(0) });
        assert_eq!(alvos, 1, "o alvo escolhido pelo Pump continua na habilidade");
        assert!(pecas.contains(&PECA_SO_ALVO.to_string()));
        let svs = [("DBDestroi", "DB$ Destroy | Defined$ Targeted")];
        let (e, alvos, _) = elo_com("SP$ Pump | ValidTgts$ Creature | SubAbility$ DBDestroi", &svs).unwrap();
        assert_eq!(e, Effect::Destroy { target: ObjRef::Target(0), no_regeneration: false });
        assert_eq!(alvos, 1);
        // Sem alvo nenhum: só pendura o elo seguinte no custo.
        let svs = [("DBCompra", "DB$ Draw")];
        let (e, alvos, _) = elo_com("AB$ Pump | SubAbility$ DBCompra", &svs).unwrap();
        assert_eq!(e, Effect::DrawCards { count: Value::Const(1), player: PlayerRef::You });
        assert_eq!(alvos, 0);
        // `Defined$` num Pump vazio não tem uso conhecido: fica sem consumir.
        assert_eq!(elo_com("AB$ Pump | Defined$ Self | SubAbility$ DBCompra", &svs).unwrap_err().peca, "API:Pump/Defined");
    }

    #[test]
    fn o_que_nao_e_pump_fiel_recusa() {
        // Pump vazio sem elo seguinte não suporta nada; parâmetro que sobrou é
        // o motivo de verdade.
        assert_eq!(elo("SP$ Pump | ValidTgts$ Player").unwrap_err().peca, "API:Pump/NumAtt");
        assert_eq!(elo("SP$ Pump | ValidTgts$ Creature").unwrap_err().peca, "API:Pump/NumAtt");
        assert_eq!(elo("SP$ Pump | ValidTgts$ Creature | CanBlockAmount$ 1").unwrap_err().peca, "API:Pump/CanBlockAmount");
        // Com efeito, o alvo tem de ser objeto.
        assert_eq!(elo("SP$ Pump | ValidTgts$ Player | NumAtt$ +1").unwrap_err().peca, "API:Pump/ValidTgts");
        assert_eq!(elo("SP$ Pump | ValidTgts$ Creature | NumAtt$ +1 | TargetMax$ 2").unwrap_err().peca, "API:Pump/TargetMax");
        assert_eq!(elo("SP$ Pump | ValidTgts$ Creature | KW$ Flying & Banding").unwrap_err().peca, "K:Banding");
        assert_eq!(elo("SP$ PumpAll | ValidCards$ Creature | NumAtt$ +1 | ValidTgts$ Player").unwrap_err().peca, "API:PumpAll/ValidTgts");
        assert!(elo("SP$ PumpAll | NumAtt$ +1").is_err(), "PumpAll sem ValidCards$");
    }

    #[test]
    fn debuff_e_protecao_de_cor_fixa() {
        let (e, _, _) = elo("AB$ Debuff | ValidTgts$ Creature | Keywords$ Flying").unwrap();
        assert_eq!(
            e,
            Effect::LoseKeywords { target: ObjRef::Target(0), keywords: vec![Keyword::Flying], duration: Duration::EndOfTurn }
        );
        assert_eq!(elo("AB$ Debuff | ValidTgts$ Creature | Keywords$ Protection from black").unwrap_err().peca, "API:Debuff/Keywords");
        let (e, _, _) = elo("SP$ Protection | ValidTgts$ Creature | Gains$ black,red").unwrap();
        assert_eq!(
            e,
            Effect::GrantKeywords {
                target: ObjRef::Target(0),
                keywords: vec![Keyword::Protection(Color::Black), Keyword::Protection(Color::Red)],
                duration: Duration::EndOfTurn
            }
        );
        assert_eq!(elo("SP$ Protection | ValidTgts$ Creature | Gains$ Choice | Choices$ AnyColor").unwrap_err().peca, "API:Protection/Gains");
        assert_eq!(elo("SP$ Protection | ValidTgts$ Creature | Gains$ Artifact").unwrap_err().peca, "API:Protection/Gains");
    }

    #[test]
    fn animate_so_pt_base_e_palavra_chave() {
        let (e, alvos, _) = elo("AB$ Animate | Defined$ Self | Power$ 5 | Toughness$ 5").unwrap();
        assert_eq!(
            e,
            Effect::SetPT {
                target: ObjRef::SelfObject,
                power: Value::Const(5),
                toughness: Value::Const(5),
                duration: Duration::EndOfTurn
            }
        );
        assert_eq!(alvos, 0);
        let (e, _, pecas) =
            elo("AB$ Animate | ValidTgts$ Creature | Power$ 4 | Toughness$ 2 | Keywords$ First Strike | Duration$ Permanent")
                .unwrap();
        let Effect::Sequence(passos) = e else { panic!("esperava sequência") };
        assert!(matches!(passos[0], Effect::SetPT { duration: Duration::Permanent, .. }));
        assert!(matches!(&passos[1], Effect::GrantKeywords { keywords, .. } if *keywords == vec![Keyword::FirstStrike]));
        assert!(pecas.contains(&"Dur:Permanent".to_string()));
        let (e, _, _) = elo("SP$ AnimateAll | ValidCards$ Creature.YouCtrl | Power$ 1 | Toughness$ 1").unwrap();
        assert!(matches!(e, Effect::SetPT { target: ObjRef::All(_), .. }));
        // Virar criatura, um lado só e nada útil recusam.
        assert_eq!(elo("AB$ Animate | Defined$ Self | Power$ 3 | Toughness$ 3 | Types$ Creature").unwrap_err().peca, "API:Animate/Types");
        assert_eq!(elo("AB$ Animate | Defined$ Self | Power$ 3").unwrap_err().peca, "API:Animate/Power");
        assert_eq!(elo("AB$ Animate | Defined$ Self | Colors$ Red").unwrap_err().peca, "API:Animate/Colors", "a peça que falta");
        assert_eq!(elo("AB$ Animate | Defined$ Self").unwrap_err().peca, "API:Animate/Power");
        assert_eq!(elo("AB$ Animate | Defined$ Self | Keywords$ Haste | Triggers$ T").unwrap_err().peca, "API:Animate/Triggers");
    }

    #[test]
    fn selecao_com_donos_diferentes_recusa() {
        let r = elo("SP$ PumpAll | ValidCards$ Creature.YouCtrl,Creature.OppCtrl | NumAtt$ +1").unwrap_err();
        assert_eq!(r.peca, "Valid:controlador");
        let (e, _, _) = elo("SP$ PumpAll | ValidCards$ Artifact.YouCtrl,Creature.YouCtrl | NumAtt$ +1").unwrap();
        let Effect::ModifyPT { target: ObjRef::All(sel), .. } = e else { panic!("forma errada") };
        assert_eq!(sel.owner_scope, Some(PlayerRef::You));
    }
}
