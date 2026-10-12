//! Família ficha e marcador: `Token`, `Investigate`, `PutCounter`,
//! `PutCounterAll`, `RemoveCounter`, `MultiplyCounter`, `CopyPermanent`.
//!
//! Formas medidas no `definition` do gabarito (o compilador é a referência):
//!
//! | Forge | IR |
//! |---|---|
//! | `Token \| TokenScript$ w_1_1_soldier \| TokenAmount$ 2` | `CreateToken{spec, Const(2), You}` (corpo em [`crate::ficha`]) |
//! | `Investigate` | `CreateToken{Clue, Const(1), You}`, Clue lido de `c_a_clue_draw` como no Java do Forge |
//! | `PutCounter \| Defined$ Self` (ou sem alvo) | `AddCounters{SelfObject, kind, n}` |
//! | `PutCounter \| ValidTgts$ Creature` | `AddCounters{Target(i), kind, n}` |
//! | `PutCounterAll \| ValidCards$ Creature.YouCtrl` | `AddCounters{All(Selector), kind, n}` — não `ForEach` |
//! | `RemoveCounter \| CounterNum$ All` | `RemoveCounters{alvo, kind, CountersOn(alvo, kind)}` |
//! | `MultiplyCounter` (dobrar) | `AddCounters{alvo, kind, CountersOn(alvo, kind)}`; `Defined$ Valid X` vira `ForEach` com `Selected` |
//! | `CopyPermanent` | `CreateTokenCopy{source, You, modifiers}` |
//!
//! **Marcador é léxico fechado**, o MESMO do compilador
//! (`compile/counters.rs::counter_kind`): +1/+1, -1/-1, carga, lealdade,
//! atordoamento e os de contabilidade pura. Marcador de palavra-chave (CR
//! 122.1d), escudo, energia e veneno (de jogador) recusam: o motor não os
//! executa, e a carta jogaria sem a regra que o marcador traz.
use mtg_core::card::{Ability, ReplacementAbility, ReplacementEvent};
use mtg_core::ir::{CopyModifiers, Effect, Filter, ObjRef, PlayerRef, Selector, TargetKind, Value, ZoneScope};
use mtg_core::types::CounterKind;

use crate::coletor::Coletor;
use crate::expr::{count, defined, valid};
use crate::ficha;
use crate::params::Params;
use crate::recusa::Recusa;

/// Tokenscript que o `InvestigateEffect.java` do Forge usa para o Clue.
pub const FICHA_CLUE: &str = "c_a_clue_draw";

/// Peça de "a ficha entra virada" (`TokenTapped$ True`): medida à parte.
pub const PECA_FICHA_VIRADA: &str = "API:Token/TokenTapped";
/// Peça de `TokenScript$ a,b` (mais de uma ficha por elo).
pub const PECA_VARIAS_FICHAS: &str = "API:Token/TokenScript[lista]";

pub fn token<'s>(p: &mut Params<'s>, col: &mut Coletor<'s>) -> Result<Effect, Recusa> {
    let scripts = p.exigir("TokenScript")?;
    let count = quantidade(p, "TokenAmount", col)?;
    let controller = dono_da_ficha(p, col)?;
    let virada = match p.tomar("TokenTapped") {
        None => false,
        Some("True") => true,
        Some(v) => return Err(p.recusa("TokenTapped", format!("valor '{v}'"))),
    };
    let nomes: Vec<&str> = scripts.split(',').map(str::trim).collect();
    if nomes.len() > 1 {
        col.peca(PECA_VARIAS_FICHAS);
    }
    if virada {
        col.peca(PECA_FICHA_VIRADA);
    }
    let mut efeitos = Vec::with_capacity(nomes.len());
    for nome in nomes {
        if nome.is_empty() {
            return Err(p.recusa("TokenScript", format!("lista de fichas malformada '{scripts}'")));
        }
        let mut spec = ficha::traduzir(nome, col).map_err(|r| r.na_linha(p.linha()))?;
        if virada {
            // A mesma forma que o compilador escreve para "create a tapped
            // Treasure token" (`compile/token_body.rs::predefined`): a entrada
            // virada é substituição da PRÓPRIA ficha (CR 614.1c).
            spec.abilities.push(Ability::Replacement(ReplacementAbility {
                event: ReplacementEvent::EntersTapped,
                replacement: Effect::Nothing,
                text: "This token enters tapped.".to_string(),
            }));
        }
        efeitos.push(Effect::CreateToken { spec, count: count.clone(), controller: controller.clone() });
    }
    Ok(super::achatar(efeitos))
}

/// Quem cria a ficha: `TokenOwner$` ou, havendo `ValidTgts$` de jogador, o
/// alvo — o `getDefinedPlayersOrTargeted` do `TokenEffect.java`.
fn dono_da_ficha<'s>(p: &mut Params<'s>, col: &mut Coletor<'s>) -> Result<PlayerRef, Recusa> {
    let dono = p.tomar("TokenOwner");
    if let Some(v) = p.tomar("ValidTgts") {
        let e = valid::alvo(v, p.tomar("TgtPrompt"), col)?;
        if !matches!(e.kind, TargetKind::Player(_)) {
            return Err(p.recusa("ValidTgts", format!("ficha com alvo que não é jogador '{v}'")));
        }
        let i = col.novo_alvo(e.kind, e.descricao)?;
        return match dono {
            None | Some("Targeted" | "TargetedPlayer") => {
                col.peca("Def:Targeted");
                Ok(PlayerRef::Target(i))
            }
            Some(d) => Err(p.recusa("TokenOwner", format!("dono '{d}' com alvo próprio no elo"))),
        };
    }
    match dono {
        None => Ok(PlayerRef::You),
        // "Opponent"/"Player": cada um desses jogadores cria as fichas — o
        // `players_of` da resolução de `CreateToken` itera o `PlayerRef`.
        Some(
            d @ ("You" | "Targeted" | "TargetedPlayer" | "TargetedController" | "Opponent" | "Player.Opponent" | "Player"),
        ) => defined::jogador(d, col).map_err(|r| r.na_linha(p.linha())),
        // "TriggeredCardController", "Remembered"...: alguém do evento ou da
        // memória, que é peça de `Def:` sem regra; recusar é o seguro.
        Some(d) => Err(p.recusa("TokenOwner", format!("dono '{d}' sem regra no tradutor ainda"))),
    }
}

pub fn investigate<'s>(p: &mut Params<'s>, col: &mut Coletor<'s>) -> Result<Effect, Recusa> {
    let count = quantidade(p, "Num", col)?;
    let controller = match p.tomar("Defined") {
        None => PlayerRef::You,
        Some("You") => defined::jogador("You", col)?,
        Some(d) => return Err(p.recusa("Defined", format!("quem investiga é '{d}'"))),
    };
    let spec = ficha::traduzir(FICHA_CLUE, col).map_err(|r| r.na_linha(p.linha()))?;
    Ok(Effect::CreateToken { spec, count, controller })
}

// Nas regras de marcador o `CounterType$` presente é conferido PRIMEIRO
// (marcador de energia recusa como marcador, não pelo `Defined$ You` que vem
// com ele), e o ausente só no fim: `Monstrosity$`, `Bolster$`, `Adapt$` e
// `Support$` vêm sem ele, e a recusa certa é o parâmetro especial que sobrou.

pub fn put_counter<'s>(p: &mut Params<'s>, col: &mut Coletor<'s>) -> Result<Effect, Recusa> {
    let kind = marcador(p)?;
    let count = quantidade(p, "CounterNum", col)?;
    let alvos = match faixa_de_alvos(p)? {
        Some((min, max)) => alvos_contados(p, col, min, max)?,
        None => vec![objeto_do_efeito(p, col)?],
    };
    let kind = marcador_exigido(p, kind)?;
    // Um alvo contado vira um elo por posição, cada um com a contagem inteira
    // ("put a +1/+1 counter on each of up to two target creatures"): a forma
    // de `compile/effect_object.rs::one_per_position`.
    let elos = alvos
        .into_iter()
        .map(|target| Effect::AddCounters { target, kind: kind.clone(), count: count.clone() })
        .collect();
    Ok(super::achatar(elos))
}

/// `TargetMin$`/`TargetMax$` literais. `None` quando o elo não conta alvos.
fn faixa_de_alvos(p: &mut Params) -> Result<Option<(u8, u8)>, Recusa> {
    let (min, max) = (p.tomar("TargetMin"), p.tomar("TargetMax"));
    if min.is_none() && max.is_none() {
        return Ok(None);
    }
    let numero = |chave: &str, v: Option<&str>| -> Result<u8, Recusa> {
        let v = v.ok_or_else(|| p.recusa(chave, "faixa de alvos pela metade"))?;
        v.trim().parse::<u8>().map_err(|_| p.recusa(chave, format!("faixa de alvos variável '{v}'")))
    };
    Ok(Some((numero("TargetMin", min)?, numero("TargetMax", max)?)))
}

/// `ValidTgts$` contado: uma posição de alvo por objeto possível.
fn alvos_contados<'s>(p: &mut Params<'s>, col: &mut Coletor<'s>, min: u8, max: u8) -> Result<Vec<ObjRef>, Recusa> {
    let v = p.exigir("ValidTgts")?;
    let e = valid::alvo(v, p.tomar("TgtPrompt"), col)?;
    col.peca("Alvos:contado");
    let posicoes = col.novo_alvo_contado(e.kind, e.descricao, min, max).map_err(|r| r.na_linha(p.linha()))?;
    Ok(posicoes.into_iter().map(ObjRef::Target).collect())
}

pub fn put_counter_all<'s>(p: &mut Params<'s>, col: &mut Coletor<'s>) -> Result<Effect, Recusa> {
    let kind = marcador(p)?;
    let count = quantidade(p, "CounterNum", col)?;
    let valid = p.exigir("ValidCards")?;
    let sel = selecao(valid, col).map_err(|r| r.na_linha(p.linha()))?;
    let kind = marcador_exigido(p, kind)?;
    Ok(Effect::AddCounters { target: ObjRef::All(sel), kind, count })
}

pub fn remove_counter<'s>(p: &mut Params<'s>, col: &mut Coletor<'s>) -> Result<Effect, Recusa> {
    if p.tomar(CHAVE_MARCADOR).is_some_and(|t| t.eq_ignore_ascii_case("All")) {
        return remover_todos(p, col);
    }
    let kind = marcador(p)?;
    let target = objeto_do_efeito(p, col)?;
    let num = p.tomar("CounterNum");
    let kind = marcador_exigido(p, kind)?;
    let count = match num {
        None => Value::Const(1),
        // "remove all X counters": a quantidade é o que o objeto carrega, lido
        // na resolução — a forma de `compile/counters.rs::removed_count`.
        Some("All") => Value::CountersOn(target.clone(), kind.clone()),
        Some(v) => count::quantidade(v, col).map_err(|r| r.na_linha(p.linha()))?,
    };
    Ok(Effect::RemoveCounters { target, kind, count })
}

/// `CounterType$ All | CounterNum$ All`: "remove all counters from X" — um
/// `RemoveCounters` por marcador do léxico, cada um tirando o que o objeto
/// tem (`compile/counters.rs::remove_all_counters`, ramo de objeto único).
fn remover_todos<'s>(p: &mut Params<'s>, col: &mut Coletor<'s>) -> Result<Effect, Recusa> {
    let target = objeto_do_efeito(p, col)?;
    match p.tomar("CounterNum") {
        Some(n) if n.eq_ignore_ascii_case("All") => {}
        outro => {
            let n = outro.unwrap_or("1");
            return Err(p.recusa("CounterNum", format!("tirar '{n}' marcador(es) de qualquer tipo")));
        }
    }
    col.peca(PECA_TODOS_OS_MARCADORES);
    let elos = todos_os_marcadores()
        .into_iter()
        .map(|kind| Effect::RemoveCounters { count: Value::CountersOn(target.clone(), kind.clone()), target: target.clone(), kind })
        .collect();
    Ok(Effect::Sequence(elos))
}

/// "Double the number of +1/+1 counters on X" — `Multiplier$` ausente é 2.
/// Sem `CounterType$` é "each kind of counter": um `AddCounters` por
/// marcador do léxico, a forma de `compile/counters.rs::double_all_counters`
/// (o marcador que o objeto não tem dobra de 0 para 0).
pub fn multiply_counter<'s>(p: &mut Params<'s>, col: &mut Coletor<'s>) -> Result<Effect, Recusa> {
    let kinds = match marcador(p)? {
        Some(k) => vec![k],
        None => {
            col.peca(PECA_TODOS_OS_MARCADORES);
            todos_os_marcadores()
        }
    };
    if let Some(valid) = p.tomar("Defined").and_then(|d| d.strip_prefix("Valid ")) {
        // "on each creature you control": cada objeto dobra o PRÓPRIO
        // marcador. `CountersOn(All)` somaria o campo inteiro e daria essa
        // soma a cada um — por isso `ForEach` com `Selected`, a forma do
        // compilador em Kalonian Hydra.
        if p.tomar("ValidTgts").is_some() {
            return Err(p.recusa("Defined", "ValidTgts$ e Defined$ no mesmo elo"));
        }
        let over = selecao(valid, col).map_err(|r| r.na_linha(p.linha()))?;
        col.peca("Def:Valid");
        let do_ = dobrar(ObjRef::Selected, kinds);
        return Ok(Effect::ForEach { over, do_: Box::new(do_) });
    }
    let target = objeto_do_efeito(p, col)?;
    Ok(dobrar(target, kinds))
}

/// Peça de "dobrar todo tipo de marcador" (`MultiplyCounter` sem tipo).
pub const PECA_TODOS_OS_MARCADORES: &str = "Marcador:todos";

/// Um `AddCounters` que conta a si mesmo, por tipo; um tipo só fica solto,
/// vários viram `Sequence` (o compilador escreve a lista inteira).
fn dobrar(target: ObjRef, kinds: Vec<CounterKind>) -> Effect {
    let mut elos: Vec<Effect> = kinds
        .into_iter()
        .map(|kind| Effect::AddCounters { count: Value::CountersOn(target.clone(), kind.clone()), target: target.clone(), kind })
        .collect();
    match elos.len() {
        1 => elos.pop().unwrap_or(Effect::Nothing),
        _ => Effect::Sequence(elos),
    }
}

/// Todo marcador que o motor sabe aplicar, na ORDEM de
/// `compile/counters.rs::all_counter_kinds` (o teste em `compile/forge.rs`
/// compara as duas listas pela forma que cada lado emite).
pub fn todos_os_marcadores() -> Vec<CounterKind> {
    let mut kinds = vec![
        CounterKind::PlusOnePlusOne,
        CounterKind::MinusOneMinusOne,
        CounterKind::Charge,
        CounterKind::Loyalty,
        CounterKind::Stun,
    ];
    kinds.extend(MARCADORES_CONTABEIS.iter().map(|w| CounterKind::Named((*w).to_string())));
    kinds
}

/// "Create a token that's a copy of X" — só a cópia pura e "except it isn't
/// legendary"; as outras exceções recusam pelo parâmetro que sobra.
pub fn copy_permanent<'s>(p: &mut Params<'s>, col: &mut Coletor<'s>) -> Result<Effect, Recusa> {
    let not_legendary = match p.tomar("NonLegendary") {
        None => false,
        Some("True") => true,
        Some(v) => return Err(p.recusa("NonLegendary", format!("valor '{v}'"))),
    };
    match p.tomar("NumCopies") {
        None | Some("1") => {}
        Some(v) => return Err(p.recusa("NumCopies", format!("{v} cópias: CreateTokenCopy faz uma"))),
    }
    match p.tomar("Controller") {
        None | Some("You") => {}
        Some(v) => return Err(p.recusa("Controller", format!("cópia controlada por '{v}'"))),
    }
    let source = objeto_do_efeito(p, col)?;
    let modifiers = CopyModifiers { not_legendary, ..CopyModifiers::default() };
    Ok(Effect::CreateTokenCopy { source, controller: PlayerRef::You, modifiers })
}

/// Objeto que recebe o efeito: alvo (`ValidTgts$`), `Defined$`, ou a própria
/// carta — o padrão `Self` de `getDefinedEntitiesOrTargeted` no Forge.
fn objeto_do_efeito<'s>(p: &mut Params<'s>, col: &mut Coletor<'s>) -> Result<ObjRef, Recusa> {
    match (p.tomar("ValidTgts"), p.tomar("Defined")) {
        (Some(_), Some(_)) => Err(p.recusa("Defined", "ValidTgts$ e Defined$ no mesmo elo")),
        (Some(v), None) => {
            let e = valid::alvo(v, p.tomar("TgtPrompt"), col)?;
            if !matches!(e.kind, TargetKind::Object(_)) {
                return Err(p.recusa("ValidTgts", format!("marcador/cópia pede objeto, veio '{v}'")));
            }
            Ok(ObjRef::Target(col.novo_alvo(e.kind, e.descricao)?))
        }
        // `Targeted` cujo pai mirou JOGADOR recusa em `defined::objeto`.
        (None, Some(d)) => defined::objeto(d, col).map_err(|r| r.na_linha(p.linha())),
        (None, None) => defined::objeto("Self", col).map_err(|r| r.na_linha(p.linha())),
    }
}

/// `CounterNum$`/`TokenAmount$`/`Num$`: ausente é 1.
fn quantidade<'s>(p: &mut Params<'s>, chave: &str, col: &mut Coletor<'s>) -> Result<Value, Recusa> {
    match p.tomar(chave) {
        None => Ok(Value::Const(1)),
        Some(v) => count::quantidade(v, col).map_err(|r| r.na_linha(p.linha())),
    }
}

/// `CounterType$` → `CounterKind`, no léxico fechado do compilador. `None`
/// quando o parâmetro não veio (quem decide é [`marcador_exigido`]).
fn marcador(p: &mut Params) -> Result<Option<CounterKind>, Recusa> {
    let Some(t) = p.tomar(CHAVE_MARCADOR) else { return Ok(None) };
    tipo_de_marcador(t).map(Some).ok_or_else(|| {
        Recusa::new(
            format!("Marcador:{}", t.to_ascii_uppercase()),
            "marcador fora do léxico do compilador (o motor não executa a regra dele)",
        )
        .na_linha(p.linha())
    })
}

/// Sem `CounterType$`, o parâmetro especial que sobrou (`Monstrosity$`...) é
/// a recusa, se houver; senão, a ausência.
fn marcador_exigido(p: &Params, kind: Option<CounterKind>) -> Result<CounterKind, Recusa> {
    match kind {
        Some(k) => Ok(k),
        None => {
            p.exigir_tudo_consumido()?;
            Err(p.recusa(CHAVE_MARCADOR, "parâmetro obrigatório ausente"))
        }
    }
}

const CHAVE_MARCADOR: &str = "CounterType";

/// O nome do marcador no Forge (`P1P1`, `CHARGE`, `Stun`, `QUEST`) →
/// `CounterKind`. `None` fora do léxico.
pub fn tipo_de_marcador(forge: &str) -> Option<CounterKind> {
    let t = forge.trim();
    let kind = match t.to_ascii_uppercase().as_str() {
        "P1P1" => CounterKind::PlusOnePlusOne,
        "M1M1" => CounterKind::MinusOneMinusOne,
        "CHARGE" => CounterKind::Charge,
        "LOYALTY" => CounterKind::Loyalty,
        "STUN" => CounterKind::Stun,
        _ => {
            let nome = t.to_ascii_lowercase();
            if !MARCADORES_CONTABEIS.contains(&nome.as_str()) {
                return None;
            }
            CounterKind::Named(nome)
        }
    };
    Some(kind)
}

/// `ValidCards$ Creature.YouCtrl,Artifact.YouCtrl` → `Selector` do campo.
/// Mesma gramática do alvo (`expr::valid`), mas sem ser alvo: alternativas
/// viram `Or`, e todas têm de concordar no controlador (um `Selector` só tem
/// um `owner_scope`).
fn selecao(valid: &str, col: &mut Coletor) -> Result<Selector, Recusa> {
    let mut filtros = Vec::new();
    let mut dono: Option<Option<PlayerRef>> = None;
    for alt in valid.split(',').map(str::trim) {
        let (f, d) = valid::filtro_de_objeto(alt, col)?;
        if dono.as_ref().is_some_and(|anterior| *anterior != d) {
            return Err(Recusa::new("Valid:controlador", format!("alternativas com controladores diferentes em '{valid}'")));
        }
        dono = Some(d);
        filtros.push(f);
    }
    let filter = match filtros.len() {
        1 => filtros.pop().unwrap_or(Filter::Any),
        _ => Filter::Or(filtros),
    };
    Ok(Selector { zone: ZoneScope::Battlefield, filter, owner_scope: dono.flatten(), max: None })
}

/// Marcadores de contabilidade pura: CÓPIA do `BOOKKEEPING` de
/// `mtg-import/src/compile/counters.rs` (este crate não depende do
/// compilador). Um teste em `mtg-import` (`compile/forge.rs`) prova que todo
/// nome daqui o compilador também aceita — a lista pode ficar menor que a de
/// lá (recusa a mais), nunca maior.
pub const MARCADORES_CONTABEIS: &[&str] = &[
    "acorn", "age", "aim", "arrow", "arrowhead", "art", "awakening", "bait", "blaze", "blessing", "blight", "blood",
    "book", "bounty", "bribery", "brick", "cage", "carrion", "chip", "chorus", "coin", "collection", "component",
    "conqueror", "corpse", "corruption", "credit", "crystal", "cube", "currency", "curse", "day", "death", "delay",
    "depletion", "descent", "despair", "devotion", "discovery", "divinity", "doom", "dread", "dream", "duty", "echo",
    "egg", "elixir", "ember", "enlightened", "eon", "everything", "eyeball", "fade", "fate", "feather", "feeding",
    "filibuster", "film", "fire", "flame", "flood", "foreshadow", "fungus", "fuse", "gem", "glyph", "gold", "growth",
    "harmony", "hatchling", "healing", "hit", "hole", "hoofprint", "hope", "hour", "hourglass", "hunger", "ice",
    "impostor", "incubation", "infection", "influence", "ingenuity", "ingredient", "intervention", "invitation",
    "isolation", "javelin", "judgment", "ki", "kick", "landmark", "loot", "lore", "luck", "magnet", "mannequin",
    "matrix", "memory", "midway", "milk", "mine", "mining", "mire", "music", "muster", "nest", "net", "night", "odor",
    "oil", "omen", "ore", "page", "pain", "palliation", "paralyzation", "pause", "petal", "petrification", "phyresis",
    "pin", "plague", "plan", "plot", "point", "polyp", "pressure", "prey", "promotion", "pupa", "quest", "rebuilding",
    "refine", "rejection", "resonance", "revival", "ribbon", "rope", "rust", "saurian", "scream", "shell", "shred",
    "silver", "skewer", "sleep", "sleight", "slime", "slumber", "soot", "soul", "spore", "stash", "storage", "story",
    "strife", "stroopwafel", "study", "supply", "takeover", "task", "taste", "tide", "time", "tower", "traffic",
    "trap", "treasure", "velocity", "verse", "void", "vortex", "vow", "wage", "winch", "wind", "wish",
];

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]
    use super::*;

    #[test]
    fn lexico_de_marcador_e_o_do_compilador() {
        assert_eq!(tipo_de_marcador("P1P1"), Some(CounterKind::PlusOnePlusOne));
        assert_eq!(tipo_de_marcador("M1M1"), Some(CounterKind::MinusOneMinusOne));
        assert_eq!(tipo_de_marcador("Stun"), Some(CounterKind::Stun), "o Forge escreve Stun e STUN");
        assert_eq!(tipo_de_marcador("STUN"), Some(CounterKind::Stun));
        assert_eq!(tipo_de_marcador("QUEST"), Some(CounterKind::Named("quest".into())));
        // Fora do léxico: energia é de jogador, escudo e voar são regra do
        // próprio marcador, P1P0 o motor não aplica.
        for fora in ["ENERGY", "SHIELD", "Flying", "P1P0", "M0M2", "Any", "All", "ExistingCounter", ""] {
            assert_eq!(tipo_de_marcador(fora), None, "{fora}");
        }
        assert_eq!(MARCADORES_CONTABEIS.len(), 179, "a cópia tem o tamanho da lista do compilador");
        let mut ordenada = MARCADORES_CONTABEIS.to_vec();
        ordenada.sort_unstable();
        ordenada.dedup();
        assert_eq!(ordenada.len(), MARCADORES_CONTABEIS.len(), "sem repetidos");
    }
}
