//! Família zona (F2): mover objeto entre zonas, destruir, sacrificar, anular.
//!
//! Cada forma IMITA o compilador, medida no `definition` do gabarito:
//!
//! | Forge | IR |
//! |---|---|
//! | `Destroy` | `Destroy{alvo ou Defined, no_regeneration}` |
//! | `DestroyAll` | `Destroy{All(seletor)}` — o compilador não usa `ForEach` aqui |
//! | `ChangeZone[Battlefield>Hand]`, `[Graveyard>Hand]` | `ReturnToHand` |
//! | `ChangeZone[Battlefield>Exile]`, `[Graveyard>Exile]` | `Exile{.., until_source_leaves: false}` |
//! | `ChangeZone[Graveyard>Battlefield]` | `ReturnFromGraveyardToBattlefield` |
//! | `ChangeZone[Battlefield>Library]`, `[Graveyard>Library]` | `PutOnTopOfLibrary` / `PutOnBottomOfLibrary` |
//! | `ChangeZone[Library>Hand/Battlefield/Graveyard]` | `Sequence[SearchLibrary, ShuffleLibrary]` |
//! | `ChangeZone[Library>Library]` | `SearchLibrary{TopOfLibrary}` (o motor embaralha antes de pôr no topo) |
//! | `ChangeZoneAll` | o mesmo movimento sobre `All(seletor)` |
//! | `Sacrifice` | `Sacrifice{player, count, filter}`; "sacrifique ~" é `filter: IsSelf` |
//! | `Counter` | `CounterSpell{Target, unless_pays}` com alvo `SpellOnStack` |
//!
//! "Up to N target X" (`TargetMin$`/`TargetMax$`) é um `TargetSpec` de N
//! posições e o efeito repetido por posição, como o compilador escreve.
//!
//! O que o motor faz diferente do Forge recusa, com o motivo: reanimar sob o
//! controle do DONO (o motor põe sob o controle de quem resolve), entrar
//! virado vindo do cemitério, buscar sem embaralhar, exílio "até a fonte sair".
use mtg_core::ir::{Effect, Filter, ObjRef, PlayerRef, SearchDest, Selector, TargetKind, Value, ZoneScope};

use super::achatar;
use crate::coletor::Coletor;
use crate::expr::{defined, valid};
use crate::params::Params;
use crate::recusa::Recusa;

/// Peça de "up to N targets" / "one or two targets".
pub const PECA_QUANTIDADE_DE_ALVOS: &str = "Alvo:TargetMin/TargetMax";
/// Peça de "exile ... until ~ leaves the battlefield".
pub const PECA_ATE_A_FONTE_SAIR: &str = "Duration:UntilHostLeavesPlay";
/// Teto de alvos por elo: acima disso é `TargetMax$ X` disfarçado ou script
/// patológico, e cada posição vira um efeito repetido.
const MAX_ALVOS: u8 = 10;

pub fn destroy<'s>(p: &mut Params<'s>, col: &mut Coletor<'s>) -> Result<Effect, Recusa> {
    let no_regeneration = sim_ou_nao(p, "NoRegen")?;
    let alvos = objetos(p, col, ZoneScope::Battlefield)?;
    Ok(por_objeto(alvos, |target| Effect::Destroy { target, no_regeneration }))
}

/// "Destroy all creatures. They can't be regenerated."
pub fn destroy_all<'s>(p: &mut Params<'s>, col: &mut Coletor<'s>) -> Result<Effect, Recusa> {
    let no_regeneration = sim_ou_nao(p, "NoRegen")?;
    let sel = selecao(p.exigir("ValidCards")?, ZoneScope::Battlefield, col).map_err(|r| r.na_linha(p.linha()))?;
    Ok(Effect::Destroy { target: ObjRef::All(sel), no_regeneration })
}

/// `ChangeZone`: despacha por `Origin$>Destination$`. A peça
/// `API:ChangeZone[O>D]` é medida e liberada à parte de `API:ChangeZone`.
pub fn change_zone<'s>(p: &mut Params<'s>, col: &mut Coletor<'s>) -> Result<Effect, Recusa> {
    let origem = p.exigir("Origin")?;
    let destino = p.exigir("Destination")?;
    let peca = format!("API:ChangeZone[{origem}>{destino}]");
    let efeito = match (origem, destino) {
        ("Battlefield", "Hand") => mover(p, col, ZoneScope::Battlefield, |o| Effect::ReturnToHand { target: o })?,
        ("Graveyard", "Hand") => mover(p, col, ZoneScope::Graveyard, |o| Effect::ReturnToHand { target: o })?,
        ("Battlefield", "Exile") => exilar(p, col, ZoneScope::Battlefield)?,
        ("Graveyard", "Exile") => exilar(p, col, ZoneScope::Graveyard)?,
        ("Graveyard", "Battlefield") => reanimar(p, col)?,
        ("Battlefield", "Library") => por_na_biblioteca(p, col, ZoneScope::Battlefield)?,
        ("Graveyard", "Library") => por_na_biblioteca(p, col, ZoneScope::Graveyard)?,
        ("Library", "Hand") => buscar(p, col, Some(SearchDest::Hand))?,
        ("Library", "Graveyard") => buscar(p, col, Some(SearchDest::Graveyard))?,
        ("Library", "Library") => buscar(p, col, Some(SearchDest::TopOfLibrary))?,
        ("Library", "Battlefield") => buscar(p, col, None)?,
        _ => return Err(Recusa::sem_regra(peca).na_linha(p.linha())),
    };
    col.peca(peca);
    Ok(efeito)
}

/// `ChangeZoneAll`: o mesmo movimento sobre todos os que casam `ChangeType$`.
/// `ValidTgts$ Player` restringe ao que é do jogador-alvo ("exile target
/// player's graveyard" é `Exile{All(Graveyard, Any, owner: Target(0))}`).
pub fn change_zone_all<'s>(p: &mut Params<'s>, col: &mut Coletor<'s>) -> Result<Effect, Recusa> {
    let origem = p.exigir("Origin")?;
    let destino = p.exigir("Destination")?;
    let peca = format!("API:ChangeZoneAll[{origem}>{destino}]");
    let zona = match origem {
        "Battlefield" => ZoneScope::Battlefield,
        "Graveyard" => ZoneScope::Graveyard,
        _ => return Err(Recusa::sem_regra(peca).na_linha(p.linha())),
    };
    let tipo = p.exigir("ChangeType")?;
    let mut sel = selecao(tipo, zona, col).map_err(|r| r.na_linha(p.linha()))?;
    if let Some(v) = p.tomar("ValidTgts") {
        if sel.owner_scope.is_some() {
            return Err(p.recusa("ValidTgts", "jogador-alvo e dono no ChangeType$ ao mesmo tempo"));
        }
        let e = valid::alvo(v, p.tomar("TgtPrompt"), col)?;
        if !matches!(e.kind, TargetKind::Player(_)) {
            return Err(p.recusa("ValidTgts", format!("ChangeZoneAll só com jogador-alvo, veio '{v}'")));
        }
        sel.owner_scope = Some(PlayerRef::Target(col.novo_alvo(e.kind, e.descricao)?));
    }
    let todos = ObjRef::All(sel.clone());
    let efeito = match (origem, destino) {
        ("Battlefield", "Hand") | ("Graveyard", "Hand") => Effect::ReturnToHand { target: todos },
        ("Battlefield", "Exile") | ("Graveyard", "Exile") => {
            sem_duracao(p)?;
            Effect::Exile { target: todos, until_source_leaves: false }
        }
        ("Graveyard", "Battlefield") => {
            let ganha_controle = sim_ou_nao(p, "GainControl")?;
            recusar_virado(p)?;
            // O motor reanima sob o controle de quem resolve; o Forge, sem
            // GainControl$, sob o do dono. Só batem quando é o seu cemitério.
            if !ganha_controle && sel.owner_scope != Some(PlayerRef::You) {
                return Err(p.recusa("GainControl", "reanimar do cemitério alheio sob o controle do dono: o motor põe sob o seu"));
            }
            Effect::ReturnFromGraveyardToBattlefield { target: todos }
        }
        ("Battlefield", "Library") => match posicao_na_biblioteca(p)? {
            Topo::Cima => Effect::PutOnTopOfLibrary { target: todos },
            Topo::Fundo => Effect::PutOnBottomOfLibrary { target: todos },
        },
        _ => return Err(Recusa::sem_regra(peca).na_linha(p.linha())),
    };
    col.peca(peca);
    Ok(efeito)
}

/// `Sacrifice`. Sem `SacValid$`, o Forge sacrifica a própria fonte
/// (`SacrificeEffect.java`: padrão "Self"), e "sacrifique ~" no compilador é
/// `Sacrifice{You, 1, IsSelf}` (Ball Lightning).
pub fn sacrifice<'s>(p: &mut Params<'s>, col: &mut Coletor<'s>) -> Result<Effect, Recusa> {
    // Só texto do prompt do Forge ("Select a creature to sacrifice").
    let _ = p.tomar("SacMessage");
    let valido = p.tomar("SacValid").unwrap_or("Self");
    if matches!(valido, "Self" | "CARDNAME") {
        col.peca("Prop:Self");
        return Ok(Effect::Sacrifice { player: PlayerRef::You, count: Value::Const(1), filter: Filter::IsSelf });
    }
    let count = match p.tomar("Amount") {
        None => Value::Const(1),
        Some(v) => match v.trim().parse::<i32>() {
            Ok(n) if n >= 1 => Value::Const(n),
            _ => return Err(p.recusa("Amount", format!("quantidade '{v}' não literal"))),
        },
    };
    let mut filtros = Vec::new();
    for alt in valido.split(',').map(str::trim) {
        let (f, dono) = valid::filtro_de_objeto(alt, col).map_err(|r| r.na_linha(p.linha()))?;
        // Cada jogador sacrifica do que ELE controla: um filtro que fale de
        // dono não tem leitura fiel.
        if dono.is_some() {
            return Err(p.recusa("SacValid", format!("filtro com controlador '{valido}'")));
        }
        filtros.push(f);
    }
    let filter = if filtros.len() == 1 { filtros.pop().unwrap_or(Filter::Any) } else { Filter::Or(filtros) };
    let player = jogador_que_age(p, col)?;
    Ok(Effect::Sacrifice { player, count, filter })
}

/// `SacrificeAll`: cada objeto que casa `ValidCards$` é sacrificado pelo
/// próprio controlador (CR 701.21a) — `SacrificeObject{All(seletor)}`, o
/// irmão de `Destroy{All}`. Atenção: o compilador lê "sacrifice all creatures
/// you control" como `Sacrifice{You, 1, ..}` (UM só); a divergência no
/// portão é dele (Yukora, Death Pit Offering).
pub fn sacrifice_all<'s>(p: &mut Params<'s>, col: &mut Coletor<'s>) -> Result<Effect, Recusa> {
    let alvo = match (p.tomar("ValidCards"), p.tomar("Defined")) {
        (Some(_), Some(_)) => return Err(p.recusa("Defined", "ValidCards$ e Defined$ no mesmo elo")),
        (Some(v), None) => ObjRef::All(selecao(v, ZoneScope::Battlefield, col).map_err(|r| r.na_linha(p.linha()))?),
        (None, Some(d)) => defined::objeto(d, col).map_err(|r| r.na_linha(p.linha()))?,
        (None, None) => return Err(p.recusa("ValidCards", "sacrificar tudo sem dizer o quê")),
    };
    Ok(Effect::SacrificeObject { target: alvo })
}

/// `Counter`: só mágica (`TargetType$ Spell`), para o cemitério, com
/// "a menos que o controlador dela pague" (`UnlessCost$`) quando há.
pub fn counter<'s>(p: &mut Params<'s>, col: &mut Coletor<'s>) -> Result<Effect, Recusa> {
    match p.exigir("TargetType")? {
        "Spell" => {}
        outro => return Err(p.recusa("TargetType", format!("anular '{outro}' (habilidade): sem regra"))),
    }
    let v = p.exigir("ValidTgts")?;
    let (min, max) = quantidade_de_alvos(p, col)?;
    let filtro = valid::filtro_de_magica(v, col).map_err(|r| r.na_linha(p.linha()))?;
    let descricao = col.texto(p.tomar("TgtPrompt")).trim_start_matches("Select ").to_string();
    let base = col.novo_alvo_contado(TargetKind::SpellOnStack(filtro), descricao, min, max)?;
    let unless_pays = match p.tomar("UnlessCost") {
        None => None,
        Some(custo) => {
            // Forge: pagador padrão é `TargetedController` (AbilityUtils.
            // handleUnlessCost), o mesmo que o motor (CR 118.5: quem controla
            // a mágica anulada).
            match p.tomar("UnlessPayer") {
                None | Some("TargetedController") => {}
                Some(outro) => return Err(p.recusa("UnlessPayer", format!("quem paga é '{outro}'"))),
            }
            // `X` aqui é SVar de quantidade, não o X da contramágica.
            if custo.split_whitespace().any(|t| t.contains('X')) {
                return Err(p.recusa("UnlessCost", format!("custo variável '{custo}'")));
            }
            Some(crate::cost::traduzir(custo, col).map_err(|r| r.na_linha(p.linha()))?)
        }
    };
    let posicoes = faixa(base, max)?;
    Ok(por_objeto(
        posicoes.into_iter().map(ObjRef::Target).collect(),
        |target| Effect::CounterSpell { target, unless_pays: unless_pays.clone() },
    ))
}

/// `Attach`: anexa a própria fonte (`Object$` ausente ou `Self`, padrão do
/// Forge) ao alvo ou ao `Defined$`. "When ~ enters, attach it to target
/// creature you control" é `AttachTo{equipment, Target(0)}`; o compilador
/// escreve a fonte como `TriggerObject` dentro do gatilho de entrada, que é o
/// mesmo objeto (a bancada do N2 confere).
pub fn attach<'s>(p: &mut Params<'s>, col: &mut Coletor<'s>) -> Result<Effect, Recusa> {
    let equipment = match p.tomar("Object") {
        None | Some("Self") => ObjRef::SelfObject,
        Some(o) => return Err(p.recusa("Object", format!("anexar outro objeto ('{o}')"))),
    };
    let alvos = objetos(p, col, ZoneScope::Battlefield)?;
    let [target] = <[ObjRef; 1]>::try_from(alvos)
        .map_err(|_| p.recusa("TargetMax", "anexar a mais de um objeto"))?;
    if target == ObjRef::SelfObject {
        return Err(p.recusa("ValidTgts", "anexar a fonte a ela mesma"));
    }
    Ok(Effect::AttachTo { equipment, target })
}

// ---------------------------------------------------------------------------
// Movimentos de ChangeZone
// ---------------------------------------------------------------------------

/// Objeto de zona conhecida (campo, cemitério) por alvo ou `Defined$`.
fn mover<'s>(
    p: &mut Params<'s>,
    col: &mut Coletor<'s>,
    zona: ZoneScope,
    efeito: impl Fn(ObjRef) -> Effect,
) -> Result<Effect, Recusa> {
    let alvos = objetos(p, col, zona)?;
    Ok(por_objeto(alvos, efeito))
}

/// Exílio. `Duration$ UntilHostLeavesPlay` (Banishing Light, Banisher Priest)
/// é `until_source_leaves: true`, a forma do compilador para "until ~ leaves
/// the battlefield". O motor ainda trata as duas fontes igual (exílio
/// permanente com aviso no log, `resolve.rs`); a regra aqui é o IR fiel.
fn exilar<'s>(p: &mut Params<'s>, col: &mut Coletor<'s>, zona: ZoneScope) -> Result<Effect, Recusa> {
    let until_source_leaves = match p.tomar("Duration") {
        None => false,
        Some("UntilHostLeavesPlay") if zona == ZoneScope::Battlefield => {
            col.peca(PECA_ATE_A_FONTE_SAIR);
            true
        }
        Some(v) => return Err(p.recusa("Duration", format!("exílio com duração '{v}'"))),
    };
    mover(p, col, zona, |target| Effect::Exile { target, until_source_leaves })
}

/// Cemitério → campo. O motor põe sob o controle de quem resolve (CR 110.2
/// para "under your control"); o Forge, sem `GainControl$`, sob o do DONO.
/// Os dois só coincidem quando o alvo é do seu cemitério, ou com
/// `GainControl$ True`.
fn reanimar<'s>(p: &mut Params<'s>, col: &mut Coletor<'s>) -> Result<Effect, Recusa> {
    let ganha_controle = sim_ou_nao(p, "GainControl")?;
    recusar_virado(p)?;
    let alvos = match (p.tomar("ValidTgts"), p.tomar("Defined")) {
        (Some(_), Some(_)) => return Err(p.recusa("Defined", "ValidTgts$ e Defined$ no mesmo elo")),
        (Some(v), None) => {
            let (posicoes, sel) = alvos_de_objeto(p, col, v, ZoneScope::Graveyard)?;
            if !ganha_controle && sel.owner_scope != Some(PlayerRef::You) {
                return Err(p.recusa("GainControl", "reanimar do cemitério alheio sob o controle do dono: o motor põe sob o seu"));
            }
            posicoes.into_iter().map(ObjRef::Target).collect()
        }
        (None, Some("Self")) => vec![defined::objeto("Self", col)?],
        (None, Some(d)) => return Err(Recusa::sem_regra(format!("Def:{d}")).na_linha(p.linha())),
        (None, None) => return Err(sem_alvo(p)),
    };
    Ok(por_objeto(alvos, |target| Effect::ReturnFromGraveyardToBattlefield { target }))
}

enum Topo {
    Cima,
    Fundo,
}

/// `LibraryPosition$`: ausente ou 0 é o topo, -1 é o fundo. Outra posição
/// ("terceira do topo") não tem forma no IR.
fn posicao_na_biblioteca(p: &mut Params) -> Result<Topo, Recusa> {
    match p.tomar("LibraryPosition") {
        None | Some("0") => Ok(Topo::Cima),
        Some("-1") => Ok(Topo::Fundo),
        Some(v) => Err(p.recusa("LibraryPosition", format!("posição '{v}' na biblioteca"))),
    }
}

fn por_na_biblioteca<'s>(p: &mut Params<'s>, col: &mut Coletor<'s>, zona: ZoneScope) -> Result<Effect, Recusa> {
    let topo = posicao_na_biblioteca(p)?;
    let alvos = objetos(p, col, zona)?;
    Ok(match topo {
        Topo::Cima => por_objeto(alvos, |target| Effect::PutOnTopOfLibrary { target }),
        Topo::Fundo => por_objeto(alvos, |target| Effect::PutOnBottomOfLibrary { target }),
    })
}

/// Biblioteca → mão/campo/cemitério/topo: "search your library for ...".
///
/// O motor deixa escolher de 0 até N (CR 701.19b) e SEMPRE embaralha depois
/// (CR 701.19c), então `Shuffle$ False` (que o Forge usa quando a carta segue
/// mexendo na biblioteca) recusa, e `Optional$ True` ("você pode procurar")
/// só bate quando o Forge também embaralha ao recusar (`ShuffleNonMandatory$`).
/// `dest` `None` é o campo, e aí vale `Tapped$`.
fn buscar<'s>(p: &mut Params<'s>, col: &mut Coletor<'s>, dest: Option<SearchDest>) -> Result<Effect, Recusa> {
    // Biblioteca é zona oculta: o Forge procura nela com ou sem a marca.
    match p.tomar("Hidden") {
        None | Some("True") => {}
        Some(v) => return Err(p.recusa("Hidden", format!("valor '{v}'"))),
    }
    // Só o texto do prompt de escolha do Forge.
    let _ = p.tomar("SelectPrompt");
    let tipo = p.exigir("ChangeType")?;
    let sel = valid::selecao_em_zona(tipo, ZoneScope::Library, col).map_err(|r| r.na_linha(p.linha()))?;
    if sel.owner_scope.is_some() {
        return Err(p.recusa("ChangeType", format!("busca com dono no filtro '{tipo}'")));
    }
    let count = match p.tomar("ChangeNum") {
        None => Value::Const(1),
        Some(v) => match v.trim().parse::<i32>() {
            Ok(n) if n >= 1 => Value::Const(n),
            _ => return Err(p.recusa("ChangeNum", format!("quantidade '{v}' não literal"))),
        },
    };
    let player = match p.tomar("DefinedPlayer") {
        None => PlayerRef::You,
        Some(d) => defined::jogador(d, col).map_err(|r| r.na_linha(p.linha()))?,
    };
    // "search for a card" e "search for up to one card" são o mesmo
    // `SearchLibrary` no compilador e no motor.
    let _ = sim_ou_nao(p, "Mandatory")?;
    // `ShuffleNonMandatory$` (embaralhar mesmo quem recusou procurar) é o que
    // o motor sempre faz; sozinho, sem `Optional$`, não muda nada — o "você
    // pode" fica no gatilho (`OptionalDecider$`), como o compilador escreve.
    let opcional = sim_ou_nao(p, "Optional")?;
    let embaralha_ao_recusar = sim_ou_nao(p, "ShuffleNonMandatory")?;
    if opcional && !embaralha_ao_recusar {
        return Err(p.recusa("Optional", "busca opcional que não embaralha ao recusar: o motor sempre embaralha"));
    }
    match p.tomar("Shuffle") {
        None | Some("True") => {}
        Some(v) => return Err(p.recusa("Shuffle", format!("busca sem embaralhar ('{v}'): o motor sempre embaralha"))),
    }
    let dest = match dest {
        Some(SearchDest::TopOfLibrary) => {
            match p.tomar("LibraryPosition") {
                None | Some("0") => {}
                Some(v) => return Err(p.recusa("LibraryPosition", format!("posição '{v}' na biblioteca"))),
            }
            SearchDest::TopOfLibrary
        }
        Some(d) => d,
        None => SearchDest::Battlefield { tapped: sim_ou_nao(p, "Tapped")? },
    };
    // Mostrar a carta achada não muda o jogo (o compilador também não modela).
    if !matches!(dest, SearchDest::Battlefield { .. } | SearchDest::Graveyard) {
        let _ = sim_ou_nao(p, "Reveal")?;
    }
    let busca = Effect::SearchLibrary { count, filter: sel.filter, player: player.clone(), dest };
    Ok(match dest {
        SearchDest::TopOfLibrary => busca,
        SearchDest::Hand | SearchDest::Graveyard | SearchDest::Battlefield { .. } => {
            Effect::Sequence(vec![busca, Effect::ShuffleLibrary { player }])
        }
    })
}

// ---------------------------------------------------------------------------
// Peças comuns
// ---------------------------------------------------------------------------

/// Objeto(s) de um elo: posições de alvo (`ValidTgts$`, na zona de origem) ou
/// a referência de `Defined$`.
fn objetos<'s>(p: &mut Params<'s>, col: &mut Coletor<'s>, zona: ZoneScope) -> Result<Vec<ObjRef>, Recusa> {
    match (p.tomar("ValidTgts"), p.tomar("Defined")) {
        (Some(_), Some(_)) => Err(p.recusa("Defined", "ValidTgts$ e Defined$ no mesmo elo")),
        (Some(v), None) => Ok(alvos_de_objeto(p, col, v, zona)?.0.into_iter().map(ObjRef::Target).collect()),
        // A fonte só é "~ no campo": fora dele, `SelfObject` seria a carta que
        // já mudou de zona (CR 400.7) e o motor a moveria mesmo assim.
        (None, Some("Self")) if zona != ZoneScope::Battlefield => {
            Err(p.recusa("Defined", "a própria fonte vinda de fora do campo"))
        }
        (None, Some(d)) => Ok(vec![defined::objeto(d, col).map_err(|r| r.na_linha(p.linha()))?]),
        // Sem alvo, sem `Defined$` e sem `ChangeType$`, o Forge move a própria
        // fonte (`AbilityUtils.getDefinedCards` sem `Defined$` devolve o
        // hospedeiro): "{0}: Return ~ to its owner's hand" (Blinking Spirit).
        // Com `ChangeType$` é "escolha um", que não é alvo e não tem forma.
        (None, None) if zona == ZoneScope::Battlefield => {
            if p.tomar("ChangeType").is_some() || p.tomar("Hidden").is_some() {
                return Err(sem_alvo(p));
            }
            Ok(vec![defined::objeto("Self", col)?])
        }
        (None, None) => Err(sem_alvo(p)),
    }
}

/// Sem alvo nem `Defined$`, com `ChangeType$`: no Forge é "escolha um", que
/// não é alvo e não tem forma no IR.
fn sem_alvo(p: &Params) -> Recusa {
    p.recusa("ValidTgts", "sem alvo nem Defined$ (escolha sem alvo: sem forma no IR)")
}

/// `ValidTgts$` de objeto numa zona, com a quantidade: as posições, em
/// ordem, e o seletor (para quem precisa saber de quem é o alvo).
fn alvos_de_objeto<'s>(
    p: &mut Params<'s>,
    col: &mut Coletor<'s>,
    v: &'s str,
    zona: ZoneScope,
) -> Result<(Vec<u8>, Selector), Recusa> {
    let (min, max) = quantidade_de_alvos(p, col)?;
    let prompt = p.tomar("TgtPrompt");
    let e = if zona == ZoneScope::Battlefield {
        valid::alvo(v, prompt, col)?
    } else {
        valid::alvo_em_zona(v, prompt, zona, col)?
    };
    let TargetKind::Object(sel) = &e.kind else {
        return Err(p.recusa("ValidTgts", format!("alvo de objeto esperado, veio '{v}'")));
    };
    let sel = sel.clone();
    let base = col.novo_alvo_contado(e.kind, e.descricao, min, max)?;
    Ok((faixa(base, max)?, sel))
}

/// `TargetMin$`/`TargetMax$` literais (padrão 1 e 1, como no Forge).
fn quantidade_de_alvos(p: &mut Params, col: &mut Coletor) -> Result<(u8, u8), Recusa> {
    let mut ler = |chave: &str| -> Result<Option<u8>, Recusa> {
        match p.tomar(chave) {
            None => Ok(None),
            Some(v) => match v.trim().parse::<u8>() {
                Ok(n) if n <= MAX_ALVOS => Ok(Some(n)),
                _ => Err(p.recusa(chave, format!("quantidade de alvos '{v}' não literal"))),
            },
        }
    };
    let min = ler("TargetMin")?;
    let max = ler("TargetMax")?;
    if min.is_none() && max.is_none() {
        return Ok((1, 1));
    }
    let (min, max) = (min.unwrap_or(1), max.unwrap_or(1));
    if max == 0 || min > max {
        return Err(p.recusa("TargetMax", format!("faixa de alvos {min}..{max}")));
    }
    col.peca(PECA_QUANTIDADE_DE_ALVOS);
    Ok((min, max))
}

/// Posições `base..base+max`, sem estourar `u8`.
fn faixa(base: u8, max: u8) -> Result<Vec<u8>, Recusa> {
    let ultimo = base
        .checked_add(max.saturating_sub(1))
        .ok_or_else(|| Recusa::new("Alvos:quantidade", "mais de 255 posições de alvo"))?;
    Ok((base..=ultimo).collect())
}

/// O efeito aplicado a cada objeto, em ordem; um só vira ele mesmo.
fn por_objeto(objetos: Vec<ObjRef>, efeito: impl Fn(ObjRef) -> Effect) -> Effect {
    achatar(objetos.into_iter().map(efeito).collect())
}

/// Conjunto de objetos de uma zona (`ValidCards$`, `ChangeType$`).
fn selecao(valid_cards: &str, zona: ZoneScope, col: &mut Coletor) -> Result<Selector, Recusa> {
    if zona != ZoneScope::Battlefield {
        return valid::selecao_em_zona(valid_cards, zona, col);
    }
    match valid::alvo(valid_cards, None, col)?.kind {
        TargetKind::Object(sel) => Ok(sel),
        _ => Err(Recusa::new("Valid:jogador", format!("conjunto de objetos esperado, veio '{valid_cards}'"))),
    }
}

/// Jogador que age (sacrifica): `ValidTgts$` de jogador, `Defined$`, ou você.
fn jogador_que_age<'s>(p: &mut Params<'s>, col: &mut Coletor<'s>) -> Result<PlayerRef, Recusa> {
    match (p.tomar("ValidTgts"), p.tomar("Defined")) {
        (Some(_), Some(_)) => Err(p.recusa("Defined", "ValidTgts$ e Defined$ no mesmo elo")),
        (Some(v), None) => {
            let e = valid::alvo(v, p.tomar("TgtPrompt"), col)?;
            if !matches!(e.kind, TargetKind::Player(_)) {
                return Err(p.recusa("ValidTgts", format!("alvo de jogador esperado, veio '{v}'")));
            }
            Ok(PlayerRef::Target(col.novo_alvo(e.kind, e.descricao)?))
        }
        (None, Some(d)) => defined::jogador(d, col).map_err(|r| r.na_linha(p.linha())),
        (None, None) => Ok(PlayerRef::You),
    }
}

/// Parâmetro booleano do Forge: ausente é falso, `True` é verdadeiro.
fn sim_ou_nao(p: &mut Params, chave: &str) -> Result<bool, Recusa> {
    match p.tomar(chave) {
        None => Ok(false),
        Some("True") => Ok(true),
        Some(v) => Err(p.recusa(chave, format!("valor '{v}'"))),
    }
}

/// `Tapped$ True` vindo de zona que não é a biblioteca: o IR não tem
/// "devolva ao campo virado" (peça da tabela de recusas).
fn recusar_virado(p: &mut Params) -> Result<(), Recusa> {
    if p.tomar("Tapped").is_some() {
        return Err(Recusa::sem_regra("API:ChangeZone[->Battlefield virado]").na_linha(p.linha()));
    }
    Ok(())
}

/// `Duration$ UntilHostLeavesPlay` (Banisher Priest): o motor ainda não
/// devolve o exilado quando a fonte sai (`resolve.rs`, `until_source_leaves`
/// vira exílio permanente), então recusa em vez de aproximar.
fn sem_duracao(p: &mut Params) -> Result<(), Recusa> {
    match p.tomar("Duration") {
        None => Ok(()),
        Some(v) => Err(p.recusa("Duration", format!("exílio com duração '{v}': o motor não devolve"))),
    }
}
