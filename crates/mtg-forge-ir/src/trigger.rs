//! `T:` → `TriggeredAbility`.
//!
//! Cada `Mode$` tem uma função que lê os parâmetros do EVENTO e devolve a
//! condição de disparo; os parâmetros comuns (zona, "você pode", limite por
//! turno, `Execute$`) são lidos uma vez só, em [`traduzir`]. A forma de saída
//! IMITA o compilador, medida no `definition` do gabarito:
//!
//! | Forge | IR |
//! |---|---|
//! | `ChangesZone` Any→Battlefield | `EntersBattlefield(sel)` |
//! | `ChangesZone` Battlefield→Graveyard | `Dies(sel)`, do cemitério se for a própria |
//! | `ChangesZone` Battlefield→Any/ausente | `LeavesBattlefield(sel)`, idem |
//! | `ChangesZone` Battlefield→Exile | `Exiled(sel)`, idem |
//! | `Phase` | `BeginningOfUpkeep(quem)` e afins, por `Phase$` |
//! | `Attacks` / `Alone$` | `Attacks(sel)` / `AttacksAlone(sel)` |
//! | `Blocks` / `AttackerBlocked` | `Blocks(sel)` / `BecomesBlocked(sel)` |
//! | `DamageDone` combate a jogador | `DealsCombatDamageToPlayer(sel)` |
//! | `DamageDoneOnce` à própria | `DealtDamage(própria)` |
//! | `SpellCast` | `SpellCast(sel na pilha, dono = quem lançou)` |
//! | `Drawn`, `Discarded`, `LandPlayed` | `CardDrawn`/`CardDiscarded`/`LandPlayed(quem)` |
//! | `LifeGained`, `LifeLost` | idem, por `ValidPlayer$` |
//! | `Taps`, `Untaps`, `Sacrificed` | `Taps`/`Untaps`/`Sacrificed(sel)` |
//!
//! "Você pode" é `OptionalDecider$ You` e vira `optional: true`, como no
//! compilador (que não usa `Effect::May` para isso). Condição de disparo extra
//! (`IsPresent$`, `CheckSVar$`, `Secondary$`...) não é lida, e por isso recusa.
use mtg_core::card::{TriggerCondition, TriggeredAbility};
use mtg_core::ir::{Condition, Effect, Filter, ObjRef, PlayerRef, Selector, ZoneScope};
use mtg_core::types::CardType;

use crate::coletor::{Coletor, RefGatilho};
use crate::efeito;
use crate::expr::carta::{self, Lugar};
use crate::params::Params;
use crate::recusa::Recusa;
use crate::script::pares;

pub const PECA_ETB: &str = "T:ChangesZone[Any>Battlefield]";

/// O que o modo do gatilho decidiu sobre o evento.
struct Disparo {
    condicao: TriggerCondition,
    /// CR 603.6c/603.10a: gatilho de saída do campo da PRÓPRIA carta olha
    /// para trás e dispara com ela já fora do campo.
    do_cemiterio: bool,
    /// `Defined$ Triggered...` que o corpo pode usar, e o que cada um é.
    refs: Vec<(&'static str, RefGatilho)>,
    /// Peças do modo (`T:Phase[Upkeep]`, `T:Jogador[You]`); as do filtro já
    /// foram marcadas.
    pecas: Vec<String>,
}

/// Gatilho de UMA linha `T:`, com o que a junção de "X ou Y" precisa saber.
#[derive(Debug)]
pub struct Gatilho {
    pub habilidade: TriggeredAbility,
    /// Nome da SVar do `Execute$`: as duas metades de "X ou Y" apontam para a
    /// mesma.
    pub execute: String,
    /// `Secondary$ True`: metade que só existe junto da principal.
    pub secundario: bool,
}

/// Gatilho solto (habilidade concedida por estática): sem metade secundária,
/// porque não há outra linha com quem juntar.
pub fn traduzir<'s>(valor: &'s str, linha: usize, col: &mut Coletor<'s>) -> Result<TriggeredAbility, Recusa> {
    let g = traduzir_linha(valor, linha, col)?;
    if g.secundario {
        return Err(Recusa::new("T:Secondary", "metade secundária fora de uma face").na_linha(linha));
    }
    Ok(g.habilidade)
}

pub fn traduzir_linha<'s>(valor: &'s str, linha: usize, col: &mut Coletor<'s>) -> Result<Gatilho, Recusa> {
    let ps = pares(valor).map_err(|p| Recusa::new("Script:T", format!("corpo malformado '{p}'")).na_linha(linha))?;
    let Some((("Mode", modo), resto)) = ps.split_first().map(|(a, b)| (*a, b)) else {
        return Err(Recusa::new("Script:T", "gatilho sem Mode$").na_linha(linha));
    };
    let mut p = Params::new(format!("T:{modo}"), resto.to_vec(), linha)?;
    let (disparo, primeira_vez) = match modo {
        "BecomesTarget" => vira_alvo(&mut p, col)?,
        _ => (disparo_do_modo(modo, &mut p, col)?, false),
    };
    match p.tomar("TriggerZones") {
        None | Some("Battlefield") => {}
        Some(z) => return Err(p.recusa("TriggerZones", format!("dispara de '{z}'"))),
    }
    let optional = match p.tomar("OptionalDecider") {
        None => false,
        Some("You") => true,
        Some(outro) => return Err(p.recusa("OptionalDecider", format!("quem decide é '{outro}'"))),
    };
    // "This ability triggers only once each turn." (CR 603.3)
    let limite = match p.tomar("ActivationLimit") {
        None => false,
        Some("1") => true,
        Some(n) => return Err(p.recusa("ActivationLimit", format!("limite {n} por turno"))),
    };
    let secundario = bandeira(&mut p, "Secondary")?;
    let presente = se_presente(&mut p, col)?;
    let execute = p.exigir("Execute")?;
    let descricao = p.tomar("TriggerDescription");
    p.exigir_tudo_consumido()?;

    col.entrar_no_gatilho(disparo.refs);
    let effect = efeito::traduzir_svar(execute, col, 1).map_err(|r| r.na_linha(linha));
    col.sair_do_gatilho();
    let mut effect = effect?;
    let mut optional = optional;
    if let Some(cond) = presente {
        // "..., if you control X, [you may] Y": o compilador põe a condição no
        // EFEITO (`Conditional`), checada na resolução, e o "você pode" vira
        // `May` dentro dela — não `optional` do gatilho.
        let corpo = if optional { Effect::May { do_: Box::new(effect), prompt: String::new() } } else { effect };
        optional = false;
        effect = Effect::Conditional { cond, then_do: Box::new(corpo), else_do: None };
        col.peca("T:IsPresent");
    }
    for peca in disparo.pecas {
        col.peca(peca);
    }
    let habilidade = TriggeredAbility {
        trigger: disparo.condicao,
        intervening_if: Condition::Always,
        targets: col.fechar_habilidade(),
        effect,
        optional,
        once_per_turn: limite || primeira_vez,
        triggers_from_graveyard: disparo.do_cemiterio,
        text: col.texto(descricao),
    };
    Ok(Gatilho { habilidade, execute: execute.to_string(), secundario })
}

/// "When ~ enters or attacks": no Forge, duas linhas `T:` com o mesmo
/// `Execute$`, a segunda marcada `Secondary$`; no compilador, UM gatilho com
/// `TriggerCondition::Any([principal, secundária])`. Duas habilidades
/// separadas dariam o mesmo jogo na maioria dos eventos, mas não em todos (um
/// evento que satisfaça as duas metades dispararia duas vezes), então a junção
/// só acontece quando as duas metades fazem EXATAMENTE a mesma coisa; senão,
/// recusa.
pub fn juntar(gatilhos: Vec<Gatilho>, col: &mut Coletor) -> Result<Vec<TriggeredAbility>, Recusa> {
    let (secundarios, mut principais): (Vec<Gatilho>, Vec<Gatilho>) = gatilhos.into_iter().partition(|g| g.secundario);
    for s in secundarios {
        let Some(alvo) = principais.iter_mut().find(|g| g.execute == s.execute) else {
            return Err(Recusa::new("T:Secondary", "metade secundária sem principal com o mesmo Execute$"));
        };
        let (a, b) = (&mut alvo.habilidade, s.habilidade);
        let iguais = a.effect == b.effect
            && a.targets == b.targets
            && a.optional == b.optional
            && a.once_per_turn == b.once_per_turn
            && a.intervening_if == b.intervening_if;
        if !iguais {
            return Err(Recusa::new("T:Secondary", "as duas metades de \"X ou Y\" fazem coisas diferentes"));
        }
        let principal = std::mem::replace(&mut a.trigger, TriggerCondition::Any(Vec::new()));
        a.trigger = match principal {
            TriggerCondition::Any(mut v) => {
                v.push(b.trigger);
                TriggerCondition::Any(v)
            }
            outra => TriggerCondition::Any(vec![outra, b.trigger]),
        };
        // Se uma das metades olha para trás (morre, sai), o gatilho junto
        // também dispara com a carta já fora do campo — como o compilador.
        a.triggers_from_graveyard |= b.triggers_from_graveyard;
        col.peca("T:Secondary");
    }
    Ok(principais.into_iter().map(|g| g.habilidade).collect())
}

/// Despacho dos modos que só leem o evento (o resto é comum, em [`traduzir`]).
fn disparo_do_modo(modo: &str, p: &mut Params, col: &mut Coletor) -> Result<Disparo, Recusa> {
    Ok(match modo {
        "ChangesZone" => mudanca_de_zona(p, col)?,
        "Phase" => fase(p)?,
        "Attacks" => ataca(p, col)?,
        "Blocks" => bloqueia(p, col)?,
        "AttackerBlocked" => bloqueado(p, col)?,
        "DamageDone" => dano_de_combate(p, col)?,
        "DamageDoneOnce" => dano_sofrido(p, col)?,
        "SpellCast" => magica_lancada(p, col)?,
        "Drawn" | "Discarded" | "LandPlayed" => carta_de_jogador(modo, p, col)?,
        "LifeGained" | "LifeLost" => vida(modo, p)?,
        "Taps" | "Untaps" => vira(modo, p, col)?,
        "Sacrificed" => sacrificado(p, col)?,
        _ => return Err(Recusa::sem_regra(format!("T:{modo}")).na_linha(p.linha())),
    })
}

/// `IsPresent$ X` sozinho: "se você controla X" (existe ao menos um no campo).
/// Contagem (`PresentCompare$`), outra zona (`PresentZone$`) e "não
/// re-checar na resolução" (`NoResolvingCheck$`) não são lidos, e recusam.
fn se_presente(p: &mut Params, col: &mut Coletor) -> Result<Option<Condition>, Recusa> {
    let Some(v) = p.tomar("IsPresent") else { return Ok(None) };
    let (filtro, dono) = carta::filtro(v, Lugar::Campo, col)?;
    Ok(Some(Condition::Exists(Selector { zone: ZoneScope::Battlefield, filter: filtro, owner_scope: dono, max: None })))
}

/// `ValidCard$` de objeto no campo → seletor, e se é a própria fonte.
fn seletor_do_campo(valid: &str, col: &mut Coletor) -> Result<(Selector, bool), Recusa> {
    if carta::e_a_propria(valid) {
        col.peca("Prop:Self");
        return Ok((Selector::battlefield(Filter::IsSelf), true));
    }
    let (filtro, dono) = carta::filtro(valid, Lugar::Campo, col)?;
    let sel = Selector { zone: ZoneScope::Battlefield, filter: sem_tipo_do_hospede(filtro), owner_scope: dono, max: None };
    Ok((sel, false))
}

/// "Equipped creature" é `AttachedHost` sozinho no compilador: o equipamento
/// só prende criatura, e a aura só o que ela pode encantar, então o tipo ao
/// lado do hospede não restringe nada.
fn sem_tipo_do_hospede(f: Filter) -> Filter {
    match f {
        Filter::And(itens) if itens.contains(&Filter::AttachedHost) => {
            let resto: Vec<Filter> =
                itens.into_iter().filter(|i| !matches!(i, Filter::HasType(CardType::Creature))).collect();
            if resto.len() == 1 {
                Filter::AttachedHost
            } else {
                Filter::And(resto)
            }
        }
        outro => outro,
    }
}

fn bandeira(p: &mut Params, chave: &str) -> Result<bool, Recusa> {
    match p.tomar(chave) {
        None => Ok(false),
        Some("True") => Ok(true),
        Some(v) => Err(p.recusa(chave, format!("valor '{v}'"))),
    }
}

/// `ValidPlayer$` → quem. Ausente é "cada jogador" ("at the beginning of each
/// upkeep", "whenever a player gains life").
fn jogador_valido(p: &mut Params, chave: &str) -> Result<PlayerRef, Recusa> {
    match p.tomar(chave) {
        None | Some("Player") => Ok(PlayerRef::Each),
        Some("You") => Ok(PlayerRef::You),
        Some("Opponent" | "Player.Opponent") => Ok(PlayerRef::Opponents),
        Some(v) => Err(p.recusa(chave, format!("jogador '{v}'"))),
    }
}

/// Peça do qualificador de jogador (`ValidPlayer$ You`, `Card.OppCtrl`...):
/// medida à parte do modo, porque o mesmo mapeamento serve a todos eles.
pub const PECA_JOGADOR: &str = "T:Jogador";

fn jogador_do_evento() -> Vec<(&'static str, RefGatilho)> {
    vec![("TriggeredPlayer", RefGatilho::Jogador(PlayerRef::TriggerPlayer))]
}

fn mudanca_de_zona(p: &mut Params, col: &mut Coletor) -> Result<Disparo, Recusa> {
    let origem = p.tomar("Origin").unwrap_or("Any");
    let destino = p.tomar("Destination").unwrap_or("Any");
    let valida = p.exigir("ValidCard")?;
    let peca = format!("T:ChangesZone[{origem}>{destino}]");
    type Fazer = fn(Selector) -> TriggerCondition;
    let (fazer, saida): (Fazer, bool) = match (origem, destino) {
        ("Any", "Battlefield") => (TriggerCondition::EntersBattlefield, false),
        ("Battlefield", "Graveyard") => (TriggerCondition::Dies, true),
        ("Battlefield", "Any") => (TriggerCondition::LeavesBattlefield, true),
        ("Battlefield", "Exile") => (TriggerCondition::Exiled, true),
        _ => return Err(Recusa::sem_regra(peca).na_linha(p.linha())),
    };
    let (sel, propria) = seletor_do_campo(valida, col)?;
    // O controlador da PRÓPRIA carta no instante do evento é quem controla o
    // gatilho: "você", como o compilador escreve ("when ~ dies, you gain 3").
    let controlador = if propria {
        PlayerRef::You
    } else {
        PlayerRef::ControllerOf(Box::new(ObjRef::TriggerObject))
    };
    Ok(Disparo {
        condicao: fazer(sel),
        do_cemiterio: saida && propria,
        refs: vec![
            ("TriggeredCard", RefGatilho::Objeto(ObjRef::TriggerObject)),
            ("TriggeredNewCardLKICopy", RefGatilho::Objeto(ObjRef::TriggerObject)),
            ("TriggeredCardLKICopy", RefGatilho::Objeto(ObjRef::TriggerObject)),
            ("TriggeredCardController", RefGatilho::Jogador(controlador)),
        ],
        pecas: vec![peca],
    })
}

fn fase(p: &mut Params) -> Result<Disparo, Recusa> {
    let qual = p.exigir("Phase")?;
    let quem = jogador_valido(p, "ValidPlayer")?;
    let condicao = match qual {
        "Upkeep" => TriggerCondition::BeginningOfUpkeep(quem.clone()),
        "Draw" => TriggerCondition::BeginningOfDrawStep(quem.clone()),
        "Main1" => TriggerCondition::BeginningOfPrecombatMain(quem.clone()),
        "BeginCombat" => TriggerCondition::BeginningOfCombat(quem.clone()),
        "EndCombat" => TriggerCondition::EndOfCombat(quem.clone()),
        "End of Turn" => TriggerCondition::BeginningOfEndStep(quem.clone()),
        "Cleanup" => TriggerCondition::Cleanup(quem.clone()),
        // As fases que nenhum gatilho do IR distingue (Main2, Untap, "Main"
        // ambígua) recusam com o nome, para o ranking.
        _ => return Err(Recusa::sem_regra(format!("T:Phase[{qual}]")).na_linha(p.linha())),
    };
    // Uma peça só para as sete fases: a tabela acima é o mecanismo inteiro, e
    // cada linha dela tem teste (`cada_fase_vira_a_condicao_do_compilador`).
    Ok(Disparo {
        condicao,
        do_cemiterio: false,
        refs: jogador_do_evento(),
        pecas: vec!["T:Phase".to_string(), PECA_JOGADOR.to_string()],
    })
}

fn ataca(p: &mut Params, col: &mut Coletor) -> Result<Disparo, Recusa> {
    let (sel, _) = seletor_do_campo(p.exigir("ValidCard")?, col)?;
    let sozinho = bandeira(p, "Alone")?;
    let (condicao, peca) = if sozinho {
        (TriggerCondition::AttacksAlone(sel), "T:Attacks[Alone]")
    } else {
        (TriggerCondition::Attacks(sel), "T:Attacks")
    };
    Ok(Disparo {
        condicao,
        do_cemiterio: false,
        refs: vec![
            ("TriggeredDefendingPlayer", RefGatilho::Jogador(PlayerRef::TriggerPlayer)),
            ("TriggeredAttacker", RefGatilho::Objeto(ObjRef::TriggerObject)),
            ("TriggeredAttackerLKICopy", RefGatilho::Objeto(ObjRef::TriggerObject)),
        ],
        pecas: vec![peca.to_string()],
    })
}

fn bloqueia(p: &mut Params, col: &mut Coletor) -> Result<Disparo, Recusa> {
    let (sel, _) = seletor_do_campo(p.exigir("ValidCard")?, col)?;
    Ok(Disparo {
        condicao: TriggerCondition::Blocks(sel),
        do_cemiterio: false,
        refs: vec![("TriggeredBlocker", RefGatilho::Objeto(ObjRef::TriggerObject))],
        pecas: vec!["T:Blocks".to_string()],
    })
}

fn bloqueado(p: &mut Params, col: &mut Coletor) -> Result<Disparo, Recusa> {
    let (sel, _) = seletor_do_campo(p.exigir("ValidCard")?, col)?;
    Ok(Disparo {
        condicao: TriggerCondition::BecomesBlocked(sel),
        do_cemiterio: false,
        refs: vec![
            ("TriggeredAttacker", RefGatilho::Objeto(ObjRef::TriggerObject)),
            ("TriggeredDefendingPlayer", RefGatilho::Jogador(PlayerRef::TriggerPlayer)),
        ],
        pecas: vec!["T:AttackerBlocked".to_string()],
    })
}

/// "Whenever X deals combat damage to a player". Dano que não é de combate, ou
/// a outro tipo de alvo, não tem condição no IR.
fn dano_de_combate(p: &mut Params, col: &mut Coletor) -> Result<Disparo, Recusa> {
    let fonte = p.exigir("ValidSource")?;
    let alvo = p.exigir("ValidTarget")?;
    if !bandeira(p, "CombatDamage")? {
        return Err(Recusa::sem_regra("T:DamageDone").na_linha(p.linha()));
    }
    if alvo != "Player" {
        return Err(p.recusa("ValidTarget", format!("dano de combate a '{alvo}'")));
    }
    let (sel, _) = seletor_do_campo(fonte, col)?;
    Ok(Disparo {
        condicao: TriggerCondition::DealsCombatDamageToPlayer(sel),
        do_cemiterio: false,
        refs: vec![
            ("TriggeredTarget", RefGatilho::Jogador(PlayerRef::TriggerPlayer)),
            ("TriggeredDefendingPlayer", RefGatilho::Jogador(PlayerRef::TriggerPlayer)),
            ("TriggeredSource", RefGatilho::Objeto(ObjRef::TriggerObject)),
        ],
        pecas: vec!["T:DamageDone[Combate]".to_string()],
    })
}

/// "Whenever ~ is dealt damage" (Enrage): um disparo por evento de dano, que é
/// o `DamageDoneOnce` do Forge.
fn dano_sofrido(p: &mut Params, col: &mut Coletor) -> Result<Disparo, Recusa> {
    let alvo = p.exigir("ValidTarget")?;
    if !carta::e_a_propria(alvo) {
        return Err(p.recusa("ValidTarget", format!("dano sofrido por '{alvo}'")));
    }
    col.peca("Prop:Self");
    Ok(Disparo {
        condicao: TriggerCondition::DealtDamage(Selector::battlefield(Filter::IsSelf)),
        do_cemiterio: false,
        refs: Vec::new(),
        pecas: vec!["T:DamageDoneOnce".to_string()],
    })
}

/// "Whenever ~ becomes the target of a spell or ability [an opponent
/// controls]". `FirstTime$`/`Valiant$` ("for the first time each turn") são o
/// limite de uma vez por turno, lido em [`traduzir`] pelo `once_per_turn` que
/// esta função devolve.
fn vira_alvo(p: &mut Params, col: &mut Coletor) -> Result<(Disparo, bool), Recusa> {
    let alvo = p.exigir("ValidTarget")?;
    if !carta::e_a_propria(alvo) {
        return Err(p.recusa("ValidTarget", format!("alvo '{alvo}'")));
    }
    let (by, spells_only) = match p.tomar("ValidSource") {
        None | Some("SpellAbility") => (PlayerRef::Each, false),
        Some("Spell") => (PlayerRef::Each, true),
        Some("SpellAbility.OppCtrl") => (PlayerRef::Opponents, false),
        Some("SpellAbility.YouCtrl") => (PlayerRef::You, false),
        Some("Spell.OppCtrl") => (PlayerRef::Opponents, true),
        Some("Spell.YouCtrl") => (PlayerRef::You, true),
        Some(v) => return Err(p.recusa("ValidSource", format!("fonte '{v}'"))),
    };
    let primeira_vez = bandeira(p, "FirstTime")? | bandeira(p, "Valiant")?;
    col.peca("Prop:Self");
    let condicao = TriggerCondition::BecomesTarget { targeted: Selector::battlefield(Filter::IsSelf), by, spells_only };
    Ok((Disparo { condicao, do_cemiterio: false, refs: Vec::new(), pecas: vec!["T:BecomesTarget".to_string()] }, primeira_vez))
}

/// Heroico: "whenever you cast a spell that targets ~" é, no compilador, a
/// mesma condição de "~ se torna alvo", só de mágica e de quem lançou.
fn heroico(alvo: &str, p: &mut Params, col: &mut Coletor) -> Result<Disparo, Recusa> {
    if !carta::e_a_propria(alvo) {
        return Err(p.recusa("TargetsValid", format!("alvo '{alvo}'")));
    }
    match p.tomar("ValidCard") {
        None | Some("Card") => {}
        Some(v) => return Err(p.recusa("ValidCard", format!("mágica '{v}' que alveja"))),
    }
    let by = match p.tomar("ValidActivatingPlayer") {
        None | Some("Player") => PlayerRef::Each,
        Some("You") => PlayerRef::You,
        Some("Opponent" | "Player.Opponent") => PlayerRef::Opponents,
        Some(v) => return Err(p.recusa("ValidActivatingPlayer", format!("jogador '{v}'"))),
    };
    col.peca("Prop:Self");
    let condicao =
        TriggerCondition::BecomesTarget { targeted: Selector::battlefield(Filter::IsSelf), by, spells_only: true };
    Ok(Disparo { condicao, do_cemiterio: false, refs: Vec::new(), pecas: vec!["T:SpellCast[TargetsValid]".to_string()] })
}

fn magica_lancada(p: &mut Params, col: &mut Coletor) -> Result<Disparo, Recusa> {
    if let Some(alvo) = p.tomar("TargetsValid") {
        return heroico(alvo, p, col);
    }
    let valida = p.tomar("ValidCard").unwrap_or("Card");
    if valida.split(',').any(|alt| alt.split(['.', '+']).any(|x| x == "Self")) {
        return Err(p.recusa("ValidCard", "\"quando você lança esta mágica\" sem regra ainda"));
    }
    let (filtro, dono_da_carta) = carta::filtro(valida, Lugar::Pilha, col)?;
    let quem = match p.tomar("ValidActivatingPlayer") {
        None | Some("Player") => None,
        Some("You") => Some(PlayerRef::You),
        Some("Opponent" | "Player.Opponent") => Some(PlayerRef::Opponents),
        Some(v) => return Err(p.recusa("ValidActivatingPlayer", format!("jogador '{v}'"))),
    };
    let dono = match (dono_da_carta, quem) {
        (Some(a), Some(b)) if a != b => return Err(p.recusa("ValidActivatingPlayer", "dois donos diferentes")),
        (a, b) => a.or(b),
    };
    if dono.is_some() {
        col.peca(PECA_JOGADOR);
    }
    Ok(Disparo {
        condicao: TriggerCondition::SpellCast(Selector { zone: ZoneScope::Stack, filter: filtro, owner_scope: dono, max: None }),
        do_cemiterio: false,
        refs: vec![
            ("TriggeredActivator", RefGatilho::Jogador(PlayerRef::TriggerPlayer)),
            ("TriggeredCard", RefGatilho::Objeto(ObjRef::TriggerObject)),
        ],
        pecas: vec!["T:SpellCast".to_string()],
    })
}

/// Comprar, descartar, jogar terreno: o IR só guarda QUEM. O filtro da carta
/// tem de ser vazio (qualquer carta; terreno no caso de jogar terreno).
fn carta_de_jogador(modo: &str, p: &mut Params, col: &mut Coletor) -> Result<Disparo, Recusa> {
    let valida = p.tomar("ValidCard").unwrap_or("Card");
    let (filtro, dono) = carta::filtro(valida, Lugar::Pilha, col)?;
    let quem = dono.unwrap_or(PlayerRef::Each);
    let (condicao, cabe) = match modo {
        "Drawn" => (TriggerCondition::CardDrawn(quem.clone()), filtro == Filter::Any),
        // A carta descartada sai da mão; quem dispara está no campo, então
        // "outra carta" nunca exclui nada.
        "Discarded" => (TriggerCondition::CardDiscarded(quem.clone()), matches!(filtro, Filter::Any | Filter::IsOther)),
        _ => (TriggerCondition::LandPlayed(quem.clone()), filtro == Filter::HasType(CardType::Land)),
    };
    if !cabe {
        return Err(p.recusa("ValidCard", format!("filtro de carta '{valida}' sem lugar no IR")));
    }
    col.peca(PECA_JOGADOR);
    Ok(Disparo {
        condicao,
        do_cemiterio: false,
        refs: vec![
            ("TriggeredPlayer", RefGatilho::Jogador(PlayerRef::TriggerPlayer)),
            ("TriggeredCardController", RefGatilho::Jogador(PlayerRef::TriggerPlayer)),
        ],
        pecas: vec![format!("T:{modo}")],
    })
}

fn vida(modo: &str, p: &mut Params) -> Result<Disparo, Recusa> {
    let quem = jogador_valido(p, "ValidPlayer")?;
    let condicao = if modo == "LifeGained" {
        TriggerCondition::LifeGained(quem.clone())
    } else {
        TriggerCondition::LifeLost(quem.clone())
    };
    Ok(Disparo {
        condicao,
        do_cemiterio: false,
        refs: jogador_do_evento(),
        pecas: vec![format!("T:{modo}"), PECA_JOGADOR.to_string()],
    })
}

fn vira(modo: &str, p: &mut Params, col: &mut Coletor) -> Result<Disparo, Recusa> {
    let (sel, _) = seletor_do_campo(p.exigir("ValidCard")?, col)?;
    let condicao = if modo == "Taps" { TriggerCondition::Taps(sel) } else { TriggerCondition::Untaps(sel) };
    Ok(Disparo { condicao, do_cemiterio: false, refs: Vec::new(), pecas: vec![format!("T:{modo}")] })
}

fn sacrificado(p: &mut Params, col: &mut Coletor) -> Result<Disparo, Recusa> {
    let (sel, _) = seletor_do_campo(p.exigir("ValidCard")?, col)?;
    let quem = match p.tomar("ValidPlayer") {
        None => None,
        Some("You") => Some(PlayerRef::You),
        Some(v) => return Err(p.recusa("ValidPlayer", format!("quem sacrifica é '{v}'"))),
    };
    let dono = match (sel.owner_scope.clone(), quem) {
        (Some(a), Some(b)) if a != b => return Err(p.recusa("ValidPlayer", "dois donos diferentes")),
        (a, b) => a.or(b),
    };
    if sel.filter == Filter::IsSelf {
        return Err(p.recusa("ValidCard", "\"quando você sacrifica esta carta\" sem regra ainda"));
    }
    Ok(Disparo {
        condicao: TriggerCondition::Sacrificed(Selector { owner_scope: dono, ..sel }),
        do_cemiterio: false,
        refs: vec![("TriggeredCard", RefGatilho::Objeto(ObjRef::TriggerObject))],
        pecas: vec!["T:Sacrificed".to_string()],
    })
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]
    use super::*;
    use crate::script::Svar;
    use mtg_core::ir::Effect;
    use std::collections::BTreeMap;

    fn svars(corpo: &str) -> BTreeMap<String, Svar> {
        let mut s = BTreeMap::new();
        s.insert("TrigX".to_string(), Svar { valor: corpo.to_string(), numero: 9 });
        s
    }

    fn gatilho(linha: &str, corpo: &str) -> Result<(TriggeredAbility, Vec<String>), Recusa> {
        let s = svars(corpo);
        let mut c = Coletor::new("Teste", &s);
        let t = traduzir(linha, 1, &mut c)?;
        Ok((t, c.into_pecas().into_iter().collect()))
    }

    #[test]
    fn manutencao_de_cada_jogador_e_o_jogador_do_evento() {
        let (t, pecas) = gatilho(
            "Mode$ Phase | Phase$ Upkeep | TriggerZones$ Battlefield | Execute$ TrigX",
            "DB$ LoseLife | Defined$ TriggeredPlayer | LifeAmount$ 1",
        )
        .unwrap();
        assert_eq!(t.trigger, TriggerCondition::BeginningOfUpkeep(PlayerRef::Each));
        assert_eq!(t.effect, Effect::LoseLife { amount: 1.into(), player: PlayerRef::TriggerPlayer });
        assert!(pecas.contains(&"T:Phase".to_string()), "{pecas:?}");
        assert!(pecas.contains(&PECA_JOGADOR.to_string()), "{pecas:?}");
        assert!(pecas.contains(&"Def:TriggeredPlayer".to_string()));
    }

    #[test]
    fn cada_fase_vira_a_condicao_do_compilador() {
        use PlayerRef::{Each, Opponents, You};
        let casos = [
            ("Upkeep", "You", TriggerCondition::BeginningOfUpkeep(You)),
            ("Draw", "Opponent", TriggerCondition::BeginningOfDrawStep(Opponents)),
            ("Main1", "You", TriggerCondition::BeginningOfPrecombatMain(You)),
            ("BeginCombat", "Player", TriggerCondition::BeginningOfCombat(Each)),
            ("EndCombat", "You", TriggerCondition::EndOfCombat(You)),
            ("End of Turn", "Player.Opponent", TriggerCondition::BeginningOfEndStep(Opponents)),
            ("Cleanup", "You", TriggerCondition::Cleanup(You)),
        ];
        for (fase, quem, esperado) in casos {
            let linha = format!("Mode$ Phase | Phase$ {fase} | ValidPlayer$ {quem} | Execute$ TrigX");
            let (t, _) = gatilho(&linha, "DB$ Draw").unwrap();
            assert_eq!(t.trigger, esperado, "{fase}");
        }
        let r = gatilho("Mode$ Phase | Phase$ Main2 | ValidPlayer$ You | Execute$ TrigX", "DB$ Draw");
        assert_eq!(r.unwrap_err().peca, "T:Phase[Main2]");
    }

    #[test]
    fn controlador_da_propria_carta_e_voce() {
        let (t, _) = gatilho(
            "Mode$ ChangesZone | Origin$ Battlefield | Destination$ Graveyard | ValidCard$ Card.Self | Execute$ TrigX",
            "DB$ GainLife | Defined$ TriggeredCardController | LifeAmount$ 3",
        )
        .unwrap();
        assert_eq!(t.effect, Effect::GainLife { amount: 3.into(), player: PlayerRef::You });
        let (t, _) = gatilho(
            "Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Land | Execute$ TrigX",
            "DB$ LoseLife | Defined$ TriggeredCardController | LifeAmount$ 1",
        )
        .unwrap();
        assert_eq!(
            t.effect,
            Effect::LoseLife { amount: 1.into(), player: PlayerRef::ControllerOf(Box::new(ObjRef::TriggerObject)) }
        );
    }

    #[test]
    fn morte_da_propria_dispara_do_cemiterio_e_a_alheia_nao() {
        let (t, _) = gatilho(
            "Mode$ ChangesZone | Origin$ Battlefield | Destination$ Graveyard | ValidCard$ Card.Self | Execute$ TrigX",
            "DB$ Draw",
        )
        .unwrap();
        assert_eq!(t.trigger, TriggerCondition::Dies(Selector::battlefield(Filter::IsSelf)));
        assert!(t.triggers_from_graveyard);
        let (t, _) = gatilho(
            "Mode$ ChangesZone | Origin$ Battlefield | Destination$ Graveyard | ValidCard$ Creature.Other+YouCtrl | TriggerZones$ Battlefield | Execute$ TrigX",
            "DB$ Draw",
        )
        .unwrap();
        let TriggerCondition::Dies(sel) = &t.trigger else { panic!("{:?}", t.trigger) };
        assert_eq!(sel.owner_scope, Some(PlayerRef::You));
        assert_eq!(sel.filter, Filter::And(vec![Filter::HasType(CardType::Creature), Filter::IsOther]));
        assert!(!t.triggers_from_graveyard);
    }

    #[test]
    fn magica_lancada_fica_na_pilha_com_quem_lancou() {
        let (t, _) = gatilho(
            "Mode$ SpellCast | ValidCard$ Instant,Sorcery | ValidActivatingPlayer$ You | TriggerZones$ Battlefield | ActivationLimit$ 1 | Execute$ TrigX",
            "DB$ Draw",
        )
        .unwrap();
        let TriggerCondition::SpellCast(sel) = &t.trigger else { panic!("{:?}", t.trigger) };
        assert_eq!(sel.zone, ZoneScope::Stack);
        assert_eq!(sel.owner_scope, Some(PlayerRef::You));
        assert!(t.once_per_turn);
    }

    #[test]
    fn dano_de_combate_a_jogador_e_referente_do_alvo() {
        let (t, _) = gatilho(
            "Mode$ DamageDone | ValidSource$ Card.Self | ValidTarget$ Player | CombatDamage$ True | Execute$ TrigX",
            "DB$ Draw | Defined$ TriggeredTarget",
        )
        .unwrap();
        assert_eq!(t.trigger, TriggerCondition::DealsCombatDamageToPlayer(Selector::battlefield(Filter::IsSelf)));
        assert_eq!(t.effect, Effect::DrawCards { count: 1.into(), player: PlayerRef::TriggerPlayer });
        // Sem CombatDamage$ não há condição no IR.
        let r = gatilho("Mode$ DamageDone | ValidSource$ Card.Self | ValidTarget$ Player | Execute$ TrigX", "DB$ Draw");
        assert_eq!(r.unwrap_err().peca, "T:DamageDone");
    }

    #[test]
    fn referente_de_outro_gatilho_recusa() {
        // Em gatilho de fase não existe "criatura que disparou".
        let r = gatilho(
            "Mode$ Phase | Phase$ Upkeep | ValidPlayer$ You | Execute$ TrigX",
            "DB$ Destroy | Defined$ TriggeredCard",
        );
        assert_eq!(r.unwrap_err().peca, "Def:TriggeredCard");
    }

    #[test]
    fn comprar_descartar_e_terreno_so_guardam_quem() {
        let (t, _) = gatilho("Mode$ Drawn | ValidCard$ Card.YouCtrl | TriggerZones$ Battlefield | Execute$ TrigX", "DB$ Draw")
            .unwrap();
        assert_eq!(t.trigger, TriggerCondition::CardDrawn(PlayerRef::You));
        let (t, _) =
            gatilho("Mode$ Discarded | ValidCard$ Card.Other+YouOwn | Execute$ TrigX", "DB$ Draw").unwrap();
        assert_eq!(t.trigger, TriggerCondition::CardDiscarded(PlayerRef::You));
        let (t, _) = gatilho("Mode$ LandPlayed | ValidCard$ Land.OppCtrl | Execute$ TrigX", "DB$ Draw").unwrap();
        assert_eq!(t.trigger, TriggerCondition::LandPlayed(PlayerRef::Opponents));
        let r = gatilho("Mode$ Drawn | ValidCard$ Card.nonLand+YouCtrl | Execute$ TrigX", "DB$ Draw");
        assert_eq!(r.unwrap_err().peca, "T:Drawn/ValidCard", "filtro de carta não cabe no IR");
    }

    #[test]
    fn se_presente_vira_condicional_no_efeito_e_o_voce_pode_entra_nele() {
        let (t, pecas) = gatilho(
            "Mode$ Phase | Phase$ Upkeep | ValidPlayer$ You | IsPresent$ Permanent.Black+YouCtrl | OptionalDecider$ You | Execute$ TrigX",
            "DB$ Draw",
        )
        .unwrap();
        let compra = Effect::DrawCards { count: 1.into(), player: PlayerRef::You };
        let cond = Condition::Exists(Selector {
            zone: ZoneScope::Battlefield,
            filter: Filter::HasColor(mtg_core::mana::Color::Black),
            owner_scope: Some(PlayerRef::You),
            max: None,
        });
        assert_eq!(
            t.effect,
            Effect::Conditional {
                cond,
                then_do: Box::new(Effect::May { do_: Box::new(compra), prompt: String::new() }),
                else_do: None
            }
        );
        assert!(!t.optional, "o \"você pode\" já está no May");
        assert!(pecas.contains(&"T:IsPresent".to_string()));
    }

    #[test]
    fn heroico_e_virar_alvo_sao_a_mesma_condicao() {
        let (t, _) = gatilho(
            "Mode$ SpellCast | ValidActivatingPlayer$ You | TargetsValid$ Card.Self | TriggerZones$ Battlefield | Execute$ TrigX",
            "DB$ Draw",
        )
        .unwrap();
        let alvejada = Selector::battlefield(Filter::IsSelf);
        assert_eq!(
            t.trigger,
            TriggerCondition::BecomesTarget { targeted: alvejada.clone(), by: PlayerRef::You, spells_only: true }
        );
        let (t, _) = gatilho(
            "Mode$ BecomesTarget | ValidTarget$ Card.Self | ValidSource$ SpellAbility.OppCtrl | TriggerZones$ Battlefield | Execute$ TrigX",
            "DB$ Draw",
        )
        .unwrap();
        assert_eq!(
            t.trigger,
            TriggerCondition::BecomesTarget { targeted: alvejada.clone(), by: PlayerRef::Opponents, spells_only: false }
        );
        assert!(!t.once_per_turn);
        let (t, _) = gatilho(
            "Mode$ BecomesTarget | ValidTarget$ Card.Self | FirstTime$ True | TriggerZones$ Battlefield | Execute$ TrigX",
            "DB$ Draw",
        )
        .unwrap();
        assert_eq!(t.trigger, TriggerCondition::BecomesTarget { targeted: alvejada, by: PlayerRef::Each, spells_only: false });
        assert!(t.once_per_turn, "pela primeira vez em cada turno");
        let r = gatilho("Mode$ BecomesTarget | ValidTarget$ Creature.YouCtrl | Execute$ TrigX", "DB$ Draw");
        assert_eq!(r.unwrap_err().peca, "T:BecomesTarget/ValidTarget");
    }

    #[test]
    fn hospede_do_equipamento_perde_o_tipo() {
        let (t, _) = gatilho("Mode$ Attacks | ValidCard$ Creature.EquippedBy | Execute$ TrigX", "DB$ Draw").unwrap();
        assert_eq!(t.trigger, TriggerCondition::Attacks(Selector::battlefield(Filter::AttachedHost)));
    }

    #[test]
    fn modo_secundario_e_condicao_extra_recusam() {
        let r = gatilho("Mode$ Attacks | ValidCard$ Card.Self | Secondary$ True | Execute$ TrigX", "DB$ Draw");
        assert_eq!(r.unwrap_err().peca, "T:Secondary", "metade secundária solta não tem com quem juntar");
        let r = gatilho(
            "Mode$ Attacks | ValidCard$ Card.Self | IsPresent$ Elf.YouCtrl | PresentCompare$ GE2 | Execute$ TrigX",
            "DB$ Draw",
        );
        assert_eq!(r.unwrap_err().peca, "T:Attacks/PresentCompare", "contagem não é \"existe um\"");
        let r = gatilho("Mode$ Phase | Phase$ Upkeep | TriggerZones$ Graveyard | Execute$ TrigX", "DB$ Draw");
        assert_eq!(r.unwrap_err().peca, "T:Phase/TriggerZones");
        let r = gatilho("Mode$ ChaosEnsues | Execute$ TrigX", "DB$ Draw");
        assert_eq!(r.unwrap_err().peca, "T:ChaosEnsues");
    }
}
