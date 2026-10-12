//! Combate: declaração de atacantes, declaração de bloqueadores e dano de
//! combate (CR 506–511).
//!
//! Três invariantes guiam o módulo:
//!   1. Legalidade é decidida por `layers::characteristics`, nunca por `CardDef`
//!      — uma criatura que ganhou Voar por efeito precisa voar de verdade.
//!   2. O dano de combate é **simultâneo** (CR 510.2): primeiro monta-se a lista
//!      inteira de atribuições, só depois ela é aplicada. Aplicar durante a
//!      coleta faria uma criatura morta parar de causar dano, o que é errado.
//!      Quem aplica é `damage::deal`, o funil por onde todo dano do motor passa;
//!      este módulo decide **quanto** e **em quem**, nunca o que é proteção nem
//!      o que é prevenção.
//!   3. A enumeração de opções para o bot é limitada e determinística. 2^n de
//!      ataque explode a árvore de decisão sem ganho tático real.
use std::collections::BTreeMap;

use super::damage::{self, Damage, DamageTarget};
use super::query::{self, EvalCtx};
use super::{layers, triggers, Characteristics, Game};
use crate::action::{Action, ActionError, Request};
use crate::event::{DamageKind, Defender, GameEvent};
use crate::ids::{ObjectId, PlayerId};
use crate::ir::{Duration, Filter, Keyword, StaticModRuntime};
use crate::mana::{Color, ColorSet};
use crate::state::ContinuousEffect;
use crate::types::CardType;
use crate::view::MatchEvent;

/// Teto de combinações devolvidas por `attack_options`/`block_options`.
const MAX_COMBAT_OPTIONS: usize = 60;
/// Acima disso, subconjuntos são gerados por ranking de poder em vez de 2^n.
const SUBSET_ENUM_LIMIT: usize = 5;
/// Teto de permutações enumeradas para a ordem de bloqueadores.
const MAX_ORDER_OPTIONS: usize = 24;
/// Dano letal mínimo atribuível a um bloqueador (CR 510.1c).
const MIN_LETHAL: i32 = 1;

// ---------------------------------------------------------------------------
// Leitura auxiliar
// ---------------------------------------------------------------------------

fn chars(game: &Game, id: ObjectId) -> Option<Characteristics> {
    layers::characteristics(game, id)
}

fn is_on_battlefield(game: &Game, id: ObjectId) -> bool {
    game.state.object(id).is_some_and(|o| o.on_battlefield())
}

fn has_kw(ch: &Characteristics, k: &Keyword) -> bool {
    ch.has_keyword(k)
}

/// Nome do jogador para o log. Só leitura: nenhuma regra depende disto.
fn player_label(game: &Game, player: PlayerId) -> String {
    game.state
        .players
        .get(player.index())
        .map(|p| p.name.clone())
        .unwrap_or_else(|| player.to_string())
}

/// Contra quem o ataque foi declarado, em texto.
fn defender_label(game: &Game, defender: Defender) -> String {
    match defender {
        Defender::Player(p) => player_label(game, p),
        Defender::Planeswalker(id) | Defender::Battle(id) => game.card_name(id),
    }
}

fn power_of(game: &Game, id: ObjectId) -> i32 {
    chars(game, id).map(|c| c.power).unwrap_or(0)
}

/// Quem o permanente está atacando, se estiver atacando.
fn attacking_defender(game: &Game, attacker: ObjectId) -> Option<Defender> {
    game.state
        .object(attacker)
        .filter(|o| o.combat.is_attacking())
        .and_then(|o| o.combat.attacking)
}

/// Jogador que está defendendo contra um atacante (CR 506.2).
fn defending_player(game: &Game, defender: Defender) -> Option<PlayerId> {
    match defender {
        Defender::Player(p) => Some(p),
        Defender::Planeswalker(id) | Defender::Battle(id) => {
            game.state.object(id).map(|o| o.controller)
        }
    }
}

// ---------------------------------------------------------------------------
// Elegibilidade
// ---------------------------------------------------------------------------

/// CR 508.1a — criaturas que o jogador ativo pode declarar como atacantes.
pub fn eligible_attackers(game: &Game, player: PlayerId) -> Vec<ObjectId> {
    let candidates: Vec<ObjectId> = game
        .state
        .permanents_controlled_by(player)
        // CR 508.1a — criatura virada não pode ser declarada atacante; uma que
        // já está atacando não é redeclarada numa fase de combate adicional.
        .filter(|o| !o.tapped && !o.combat.is_attacking())
        .map(|o| o.id)
        .collect();

    let mut out: Vec<ObjectId> = candidates
        .into_iter()
        .filter(|id| {
            let Some(ch) = chars(game, *id) else {
                return false;
            };
            if !ch.is_creature() || ch.cant_attack {
                return false;
            }
            // CR 702.3b — Defender não pode atacar.
            if has_kw(&ch, &Keyword::Defender) {
                return false;
            }
            // CR 302.6 — enjoo de invocação, salvo Ímpeto (CR 702.10b).
            let sick = game.state.object(*id).is_some_and(|o| o.summoning_sick);
            !sick || has_kw(&ch, &Keyword::Haste)
        })
        .collect();
    out.sort_unstable();
    out
}

/// CR 509.1a — criaturas desviradas que o defensor pode declarar bloqueadoras.
pub fn eligible_blockers(game: &Game, player: PlayerId) -> Vec<ObjectId> {
    let candidates: Vec<ObjectId> = game
        .state
        .permanents_controlled_by(player)
        .filter(|o| !o.tapped && !o.combat.is_attacking() && !o.combat.is_blocking())
        .map(|o| o.id)
        .collect();

    let mut out: Vec<ObjectId> = candidates
        .into_iter()
        .filter(|id| chars(game, *id).is_some_and(|ch| ch.is_creature() && !ch.cant_block))
        .collect();
    out.sort_unstable();
    out
}

/// Filtros "só pode ser bloqueada por..." que valem para o atacante.
///
/// `Characteristics` não carrega esse dado (é um predicado sobre o bloqueador,
/// não um booleano sobre o atacante), então quem responde é `layers`, que junta
/// as duas fontes: efeito criado por resolução (`state.continuous`) e habilidade
/// estática impressa num permanente no campo.
///
/// 21/08/2026 — até esta data a função lia só `state.continuous`, e nada no
/// motor jamais depositava a variante ali; a habilidade estática impressa era
/// descartada nas camadas. Toda restrição de bloqueio escrita em texto era
/// silenciosamente ignorada.
fn blocked_except_by(game: &Game, attacker: ObjectId) -> Vec<Filter> {
    layers::block_restrictions(game, attacker)
}

/// CR 509.1b — o bloqueio proposto é legal? Cobre a evasão toda menos Ameaçar,
/// que é restrição sobre o conjunto de bloqueadores e vive em `menace_ok`.
pub fn can_block(game: &Game, blocker: ObjectId, attacker: ObjectId) -> bool {
    if blocker == attacker || !is_on_battlefield(game, blocker) || !is_on_battlefield(game, attacker)
    {
        return false;
    }
    let Some(bs) = game.state.object(blocker) else {
        return false;
    };
    if bs.tapped || bs.combat.is_attacking() {
        return false;
    }
    let (Some(bch), Some(ach)) = (chars(game, blocker), chars(game, attacker)) else {
        return false;
    };
    if !bch.is_creature() || !ach.is_creature() || bch.cant_block {
        return false;
    }
    // CR 509.1a — bloqueadores são declarados pelo jogador defensor daquele
    // atacante. Com dois jogadores isso é automático; com três ou quatro, não:
    // um terceiro jogador tem criaturas desviradas e nenhum direito de bloquear
    // um atacante que não está mirando nele nem em permanente dele.
    let Some(defender) = attacking_defender(game, attacker) else {
        return false;
    };
    let Some(defending) = defending_player(game, defender) else {
        return false;
    };
    if bch.controller != defending {
        return false;
    }
    // CR 509.1b — "não pode ser bloqueada" encerra o assunto.
    if ach.cant_be_blocked {
        return false;
    }

    // CR 702.9b — Voar só é bloqueado por Voar ou Alcance.
    if has_kw(&ach, &Keyword::Flying)
        && !has_kw(&bch, &Keyword::Flying)
        && !has_kw(&bch, &Keyword::Reach)
    {
        return false;
    }
    // CR 702.28a — Sombreamento é simétrico: só bloqueia ou é bloqueada por
    // quem também o tem. Ao contrário de Voar, ter Alcance não abre exceção.
    if has_kw(&ach, &Keyword::Shadow) != has_kw(&bch, &Keyword::Shadow) {
        return false;
    }
    // Cavalaria (Portal Three Kingdoms) — só bloqueada por quem também a tem.
    // Diferente de Sombreamento: a bloqueadora com cavalaria continua livre
    // para bloquear uma atacante comum, a restrição corre num sentido só.
    if has_kw(&ach, &Keyword::Horsemanship) && !has_kw(&bch, &Keyword::Horsemanship) {
        return false;
    }
    // "~ can block only creatures with flying" é restrição sobre a
    // BLOQUEADORA, o espelho de Voar: não importa o que a atacante tem, só
    // importa se ELA tem Voar.
    if has_kw(&bch, &Keyword::CanBlockOnlyFlying) && !has_kw(&ach, &Keyword::Flying) {
        return false;
    }
    // CR 702.36b — Medo: só artefato ou criatura preta bloqueia.
    if has_kw(&ach, &Keyword::Fear) && !is_artifact(&bch) && !bch.colors.contains(Color::Black) {
        return false;
    }
    // CR 702.13b — Intimidar: só artefato ou criatura que compartilhe cor.
    if has_kw(&ach, &Keyword::Intimidate) && !is_artifact(&bch) && !bch.colors.intersects(ach.colors)
    {
        return false;
    }
    // CR 702.118a — Esgueirar: bloqueador de poder maior não pode bloquear.
    if has_kw(&ach, &Keyword::Skulk) && bch.power > ach.power {
        return false;
    }
    // CR 702.14b — Landwalk: o defensor controlando a terra nomeada não bloqueia.
    for kw in &ach.keywords {
        if let Keyword::Landwalk(subtype) = kw {
            if controls_land_subtype(game, bch.controller, subtype) {
                return false;
            }
        }
    }
    // CR 702.16e — Proteção da cor do bloqueador impede o bloqueio.
    for kw in &ach.keywords {
        if let Keyword::Protection(color) = kw {
            if bch.colors.contains(*color) {
                return false;
            }
        }
    }
    // Efeito de "só pode ser bloqueada por criaturas com ...".
    let ctx = EvalCtx::for_source(attacker, ach.controller);
    for filter in blocked_except_by(game, attacker) {
        if !query::matches_filter(game, blocker, &filter, &ctx) {
            return false;
        }
    }
    true
}

fn is_artifact(ch: &Characteristics) -> bool {
    ch.type_line.has_type(CardType::Artifact)
}

fn controls_land_subtype(game: &Game, player: PlayerId, subtype: &str) -> bool {
    let ids: Vec<ObjectId> = game
        .state
        .permanents_controlled_by(player)
        .map(|o| o.id)
        .collect();
    ids.into_iter().any(|id| {
        chars(game, id).is_some_and(|c| c.type_line.is_land() && c.type_line.has_subtype(subtype))
    })
}

/// CR 702.110b — Ameaçar exige dois ou mais bloqueadores.
fn requires_two_blockers(game: &Game, attacker: ObjectId) -> bool {
    chars(game, attacker).is_some_and(|c| has_kw(&c, &Keyword::Menace))
}

fn menace_ok(game: &Game, attacker: ObjectId, count: usize) -> bool {
    count == 0 || !requires_two_blockers(game, attacker) || count >= 2
}

/// "~ can't be blocked by more than one creature" — irmã de Ameaçar, mas com
/// o teto invertido: aquela exige PELO MENOS dois, esta proíbe mais de um.
fn forbids_multiple_blockers(game: &Game, attacker: ObjectId) -> bool {
    chars(game, attacker).is_some_and(|c| has_kw(&c, &Keyword::CantBeBlockedByMoreThanOne))
}

fn single_blocker_ok(game: &Game, attacker: ObjectId, count: usize) -> bool {
    count <= 1 || !forbids_multiple_blockers(game, attacker)
}

// ---------------------------------------------------------------------------
// Enumeração de ataques
// ---------------------------------------------------------------------------

/// Alvos legais de ataque: cada oponente vivo e cada planeswalker dele (CR 506.2).
fn attack_targets(game: &Game, attacker_controller: PlayerId) -> Vec<Defender> {
    let mut out: Vec<Defender> = game
        .state
        .players
        .iter()
        .filter(|p| p.id != attacker_controller && !p.has_lost)
        .map(|p| Defender::Player(p.id))
        .collect();

    let mut walkers: Vec<ObjectId> = game
        .state
        .permanents()
        .filter(|o| o.controller != attacker_controller)
        .map(|o| o.id)
        .collect();
    walkers
        .retain(|id| chars(game, *id).is_some_and(|c| c.type_line.has_type(CardType::Planeswalker)));
    walkers.sort_unstable();
    out.extend(walkers.into_iter().map(Defender::Planeswalker));
    out
}

/// Retrato tático de um oponente. Só leitura; existe para eleger quais alvos de
/// ataque entram na lista **antes** do corte por teto.
struct OpponentProfile {
    player: PlayerId,
    life: i32,
    /// Soma do poder das criaturas que ele controla — o quanto ele ameaça.
    board_power: i32,
    /// Criaturas desviradas dele, que é o que ele consegue declarar bloqueando.
    ready_blockers: usize,
}

fn opponent_profiles(game: &Game, attacker_controller: PlayerId) -> Vec<OpponentProfile> {
    let mut out: Vec<OpponentProfile> = game
        .state
        .players
        .iter()
        .filter(|p| p.id != attacker_controller && !p.has_lost)
        .map(|p| OpponentProfile {
            player: p.id,
            life: p.life,
            board_power: 0,
            ready_blockers: 0,
        })
        .collect();

    for profile in out.iter_mut() {
        let ids: Vec<ObjectId> = game
            .state
            .permanents_controlled_by(profile.player)
            .map(|o| o.id)
            .collect();
        for id in ids {
            let Some(ch) = chars(game, id) else {
                continue;
            };
            if !ch.is_creature() {
                continue;
            }
            profile.board_power += ch.power.max(0);
            let untapped = game.state.object(id).is_some_and(|o| !o.tapped);
            if untapped && !ch.cant_block {
                profile.ready_blockers += 1;
            }
        }
    }
    out.sort_by_key(|p| p.player);
    out
}

fn push_unique_defender(list: &mut Vec<Defender>, d: Defender) {
    if !list.contains(&d) {
        list.push(d);
    }
}

/// Defensores na ordem em que entram na lista de opções.
///
/// Com três ou quatro jogadores o espaço de atribuições é |defensores|^|atacantes|
/// e não cabe em `MAX_COMBAT_OPTIONS`. Como o corte remove o **fim** da lista, o
/// fim tem de ser o que menos importa: primeiro vêm os alvos que um bot razoável
/// realmente considera — o oponente mais fraco, o com menos vida e o com menos
/// bloqueadores — e só depois o resto.
///
/// Todo desempate cai no id do jogador. Sem isso, dois oponentes empatados
/// trocariam de lugar conforme a ordem de iteração e a partida deixaria de ser
/// reproduzível pela semente.
fn ranked_defenders(game: &Game, player: PlayerId, defenders: &[Defender]) -> Vec<Defender> {
    let profiles = opponent_profiles(game, player);
    let weakest = profiles.iter().min_by_key(|p| (p.board_power, p.player));
    let lowest_life = profiles.iter().min_by_key(|p| (p.life, p.player));
    let fewest_blockers = profiles.iter().min_by_key(|p| (p.ready_blockers, p.player));

    let mut ranked: Vec<Defender> = Vec::new();
    for pick in [weakest, lowest_life, fewest_blockers].into_iter().flatten() {
        push_unique_defender(&mut ranked, Defender::Player(pick.player));
    }
    for d in defenders {
        push_unique_defender(&mut ranked, *d);
    }
    // Um perfil só vira opção se o defensor correspondente for mesmo legal.
    ranked.retain(|d| defenders.contains(d));
    ranked
}

/// Espalhamento: os atacantes divididos entre vários oponentes no mesmo combate
/// (CR 508.1a permite um defensor por atacante).
///
/// É a única família de atribuições que precisa de três jogadores para existir —
/// "todos contra um" nunca a produz — e por isso entra na lista antes de
/// qualquer subconjunto.
fn spread_assignments(usable: &[ObjectId], targets: &[Defender]) -> Vec<Vec<(ObjectId, Defender)>> {
    if usable.len() < 2 || targets.len() < 2 {
        return Vec::new();
    }
    let round_robin: Vec<(ObjectId, Defender)> = usable
        .iter()
        .enumerate()
        .map(|(i, id)| (*id, targets[i % targets.len()]))
        .collect();
    // Blocos contíguos: como `usable` chega ordenado por id, este corte agrupa
    // criaturas vizinhas e não alterna. Difere do rodízio sempre que houver mais
    // de dois atacantes, e é a divisão que concentra força em vez de diluí-la.
    let chunk = usable.len().div_ceil(targets.len()).max(1);
    let chunked: Vec<(ObjectId, Defender)> = usable
        .iter()
        .enumerate()
        .map(|(i, id)| (*id, targets[(i / chunk).min(targets.len() - 1)]))
        .collect();
    if chunked == round_robin {
        vec![round_robin]
    } else {
        vec![round_robin, chunked]
    }
}

/// Subconjuntos candidatos, determinísticos e em número controlado.
///
/// Até `SUBSET_ENUM_LIMIT` candidatos a enumeração é exaustiva (2^5 = 32, o que
/// cabe no teto). Acima disso, gerar 2^n é inviável: usa-se ranking por poder e
/// devolvem-se os prefixos "os k mais fortes", que é onde a decisão real mora.
fn attack_subsets(game: &Game, eligible: &[ObjectId]) -> Vec<Vec<ObjectId>> {
    let mut sorted: Vec<ObjectId> = eligible.to_vec();
    sorted.sort_unstable();
    let mut out: Vec<Vec<ObjectId>> = Vec::new();
    if sorted.is_empty() {
        return out;
    }
    // O conjunto completo é sempre a primeira alternativa oferecida.
    out.push(sorted.clone());

    if sorted.len() <= SUBSET_ENUM_LIMIT {
        let n = sorted.len();
        for mask in 1u32..(1u32 << n) {
            let subset: Vec<ObjectId> = (0..n)
                .filter(|i| mask & (1 << i) != 0)
                .map(|i| sorted[i])
                .collect();
            if subset.len() != n {
                out.push(subset);
            }
        }
    } else {
        let mut ranked = sorted.clone();
        // Poder decrescente, id como desempate — determinismo por semente exige
        // ordem total, não apenas "por poder".
        ranked.sort_by(|a, b| {
            power_of(game, *b)
                .cmp(&power_of(game, *a))
                .then_with(|| a.cmp(b))
        });
        for k in 1..ranked.len() {
            let mut subset: Vec<ObjectId> = ranked[..k].to_vec();
            subset.sort_unstable();
            out.push(subset);
        }
    }
    out
}

pub fn attack_options(game: &Game, player: PlayerId, eligible: &[ObjectId]) -> Vec<Action> {
    attack_options_counted(game, player, eligible).0
}

/// Igual a `attack_options`, mas informa quantas atribuições ficaram de fora
/// pelo teto.
///
/// `attack_options` recebe `&Game` e por isso não pode escrever no log; quem tem
/// `&mut Game` — a declaração de atacantes — usa este par para registrar o corte.
/// Sem esse registro o replay não explicaria por que uma jogada legal e óbvia
/// nunca chegou a ser oferecida ao agente.
fn attack_options_counted(
    game: &Game,
    player: PlayerId,
    eligible: &[ObjectId],
) -> (Vec<Action>, usize) {
    // CR 508.1 — não atacar é sempre legal.
    let mut out: Vec<Action> = vec![Action::Attack {
        assignments: Vec::new(),
    }];
    let usable: Vec<ObjectId> = eligible
        .iter()
        .copied()
        .filter(|id| chars(game, *id).is_some_and(|c| c.is_creature() && !c.cant_attack))
        .collect();
    if usable.is_empty() {
        return (out, 0);
    }
    let defenders = attack_targets(game, player);
    if defenders.is_empty() {
        return (out, 0);
    }
    let ranked = ranked_defenders(game, player, &defenders);
    let player_targets: Vec<Defender> = ranked
        .iter()
        .copied()
        .filter(|d| matches!(d, Defender::Player(_)))
        .collect();

    let subsets = attack_subsets(game, &usable);
    let spreads = spread_assignments(&usable, &player_targets);
    // Tamanho do espaço que **esta** enumeração considera. Não é o espaço
    // combinatório completo (|defensores|^|atacantes|), que é justamente o que
    // não se enumera; serve para dizer no log quanto o teto engoliu.
    let space = 1 + subsets.len() * ranked.len() + spreads.len();

    // 1. Todos os atacantes contra cada defensor, na ordem de prioridade tática.
    //    Isto cobre "todos no mais fraco", "todos no de menos vida" e "todos no
    //    de menos bloqueadores" sem nenhum caso especial.
    for defender in &ranked {
        if let Some(all) = subsets.first() {
            push_attack(&mut out, all, *defender);
        }
    }
    // 2. Espalhamentos, antes dos subconjuntos: o teto corta o fim da lista.
    for spread in spreads {
        let action = Action::Attack {
            assignments: spread,
        };
        if !out.contains(&action) {
            out.push(action);
        }
    }
    // 3. Subconjuntos contra cada defensor, até bater o teto.
    'outer: for subset in subsets.iter().skip(1) {
        for defender in &ranked {
            push_attack(&mut out, subset, *defender);
            if out.len() >= MAX_COMBAT_OPTIONS {
                break 'outer;
            }
        }
    }
    let truncated = out.len() >= MAX_COMBAT_OPTIONS;
    out.truncate(MAX_COMBAT_OPTIONS);
    // Só há corte quando o teto foi de fato atingido: a lista encurta também por
    // deduplicação, e isso não é perda de jogada.
    let cut = if truncated {
        space.saturating_sub(out.len())
    } else {
        0
    };
    (out, cut)
}

fn push_attack(out: &mut Vec<Action>, subset: &[ObjectId], defender: Defender) {
    let action = Action::Attack {
        assignments: subset.iter().map(|id| (*id, defender)).collect(),
    };
    if !out.contains(&action) {
        out.push(action);
    }
}

// ---------------------------------------------------------------------------
// Enumeração de bloqueios
// ---------------------------------------------------------------------------

/// Atacantes que este jogador pode bloquear: os que atacam ele ou um permanente
/// dele (CR 509.1a).
fn blockable_attackers(game: &Game, player: PlayerId, attackers: &[ObjectId]) -> Vec<ObjectId> {
    let mut out: Vec<ObjectId> = attackers
        .iter()
        .copied()
        .filter(|a| {
            attacking_defender(game, *a)
                .and_then(|d| defending_player(game, d))
                .is_some_and(|p| p == player)
        })
        .collect();
    out.sort_unstable();
    out
}

/// Jogadores que precisam declarar bloqueadores neste combate, em ordem APNAP
/// (CR 101.4): a partir do jogador ativo, na ordem de turno.
///
/// Só entra quem tem ao menos um atacante mirando nele ou num permanente dele —
/// perguntar aos outros gastaria decisão do agente sem poder mudar o combate,
/// já que `can_block` recusaria qualquer bloqueio que eles propusessem.
pub fn blocking_defenders(game: &Game, attackers: &[ObjectId]) -> Vec<PlayerId> {
    let active = game.state.active_player;
    let count = game.state.players.len();
    let mut out: Vec<PlayerId> = Vec::new();
    let mut cursor = active;
    for _ in 0..count.saturating_sub(1) {
        cursor = game.state.next_player(cursor);
        if cursor == active {
            break;
        }
        let lost = game
            .state
            .players
            .get(cursor.index())
            .is_some_and(|p| p.has_lost);
        if lost {
            continue;
        }
        if !blockable_attackers(game, cursor, attackers).is_empty() {
            out.push(cursor);
        }
    }
    out
}

pub fn block_options(
    game: &Game,
    player: PlayerId,
    eligible: &[ObjectId],
    attackers: &[ObjectId],
) -> Vec<Action> {
    // CR 509.1 — não bloquear é sempre legal.
    let mut out: Vec<Action> = vec![Action::Block {
        assignments: Vec::new(),
    }];
    let targets = blockable_attackers(game, player, attackers);
    if targets.is_empty() || eligible.is_empty() {
        return out;
    }

    let mut blockers: Vec<ObjectId> = eligible.to_vec();
    blockers.sort_unstable();

    // Pares legais, por bloqueador. Ordem estável em ambos os eixos.
    let pairs: Vec<(ObjectId, Vec<ObjectId>)> = blockers
        .iter()
        .map(|b| {
            let legal: Vec<ObjectId> = targets
                .iter()
                .copied()
                .filter(|a| can_block(game, *b, *a))
                .collect();
            (*b, legal)
        })
        .filter(|(_, legal)| !legal.is_empty())
        .collect();
    if pairs.is_empty() {
        return out;
    }

    // Caso "todos": cada bloqueador toma o atacante mais forte que consegue.
    let mut greedy: Vec<(ObjectId, ObjectId)> = Vec::new();
    for (b, legal) in &pairs {
        let best = legal.iter().copied().max_by(|x, y| {
            power_of(game, *x)
                .cmp(&power_of(game, *y))
                .then_with(|| y.cmp(x))
        });
        if let Some(a) = best {
            greedy.push((*b, a));
        }
    }
    push_block(game, &mut out, greedy);

    // Espalhamento guloso: ao contrário do caso "todos" acima — que empilha
    // tudo no mesmo atacante quando não há evasão — aqui cada atacante recebe
    // um bloqueador DIFERENTE, o mais forte ainda livre que consegue bloqueá-lo,
    // do atacante mais ameaçador para o menos. Achado de 25/08/2026: sem isto
    // não existia NENHUMA forma na lista que bloqueasse dois ou mais atacantes
    // distintos — "A bloqueia o atacante 1, B bloqueia o atacante 2" não era
    // uma jogada oferecida, apesar de legal. Custo O(atacantes × bloqueadores):
    // sempre gerado, mesmo em 6×6, nunca cortado pelo teto.
    if let Some(spread) = greedy_full_spread(game, &pairs, &targets) {
        push_block(game, &mut out, spread);
        if out.len() >= MAX_COMBAT_OPTIONS {
            out.truncate(MAX_COMBAT_OPTIONS);
            return out;
        }
    }

    // Bloqueios simples: um bloqueador contra um atacante sem Ameaçar.
    for (b, legal) in &pairs {
        for a in legal {
            if requires_two_blockers(game, *a) {
                continue;
            }
            push_block(game, &mut out, vec![(*b, *a)]);
            if out.len() >= MAX_COMBAT_OPTIONS {
                out.truncate(MAX_COMBAT_OPTIONS);
                return out;
            }
        }
    }

    // Bloqueios duplos: cobrem Ameaçar e também "duas criaturas seguram uma".
    for i in 0..pairs.len() {
        for j in (i + 1)..pairs.len() {
            let (b1, legal1) = &pairs[i];
            let (b2, legal2) = &pairs[j];
            for a in legal1 {
                if !legal2.contains(a) {
                    continue;
                }
                push_block(game, &mut out, vec![(*b1, *a), (*b2, *a)]);
                if out.len() >= MAX_COMBAT_OPTIONS {
                    out.truncate(MAX_COMBAT_OPTIONS);
                    return out;
                }
            }
        }
    }

    // Bloqueios espalhados: dois bloqueadores, dois atacantes DIFERENTES —
    // "A bloqueia o atacante 1, B bloqueia o atacante 2". Espelha o par de
    // laços dos duplos logo acima (mesmos pares de bloqueador), mas custa mais
    // — O(pares² × legal²), não O(pares² × legal) — porque `a` e `c` variam
    // independentemente em vez de um confirmar o outro. Um só laço já cobre as
    // duas "direções" (b1 no atacante forte / b2 no fraco e vice-versa): `a`
    // percorre TODO o legal de b1 e `c` TODO o legal de b2, então o produto
    // cartesiano já contém as duas. Um segundo laço com os papéis trocados só
    // devolveria os mesmos pares em ordem de vetor invertida — `push_block`
    // deduplica por igualdade exata de `Vec` (`out.contains`) e não enxerga
    // essa reordenação como repetição, então esse segundo laço foi escrito,
    // medido e removido: gastava o teto reoferecendo o mesmo bloqueio.
    //
    // Vem por ÚLTIMO de propósito — poda declarada:
    //   - singles e duplos sobre o MESMO atacante (acima) cobrem Ameaçar e
    //     trocas simples, e têm prioridade: não podem ser espremidos pelo
    //     volume combinatório do espalhamento;
    //   - o espalhamento guloso completo (acima, antes dos singles) já garante
    //     que existe UMA opção cobrindo todo atacante bloqueável, mesmo que o
    //     teto zere este loop inteiro;
    //   - este loop cobre só PARES de atacantes (2 de N), nunca trincas ou
    //     mais — combinação de "quais K de N atacantes bloquear, com qual
    //     bloqueador em cada" para K≥3 é problema de emparelhamento completo e
    //     explode combinatorialmente; não é enumerada aqui.
    // Em 6 atacantes × 6 bloqueadores sem evasão, o teto de MAX_COMBAT_OPTIONS
    // é atingido dentro deste loop — a maioria dos pares cruzados fica de fora,
    // e nenhuma opção de "bloquear exatamente 3 destes 6 atacantes" aparece.
    for i in 0..pairs.len() {
        for j in (i + 1)..pairs.len() {
            let (b1, legal1) = &pairs[i];
            let (b2, legal2) = &pairs[j];
            for a in legal1 {
                for c in legal2 {
                    if a == c {
                        continue; // isso é o duplo de cima, não espalhamento.
                    }
                    push_block(game, &mut out, vec![(*b1, *a), (*b2, *c)]);
                    if out.len() >= MAX_COMBAT_OPTIONS {
                        out.truncate(MAX_COMBAT_OPTIONS);
                        return out;
                    }
                }
            }
        }
    }

    out.truncate(MAX_COMBAT_OPTIONS);
    out
}

/// Um bloqueador por atacante, em atacantes diferentes: o atacante mais forte
/// primeiro recebe o melhor bloqueador ainda livre que consegue bloqueá-lo.
/// "Melhor" é poder, desempatado por id — o mesmo critério do caso guloso
/// empilhado logo acima, só que aqui cada atacante é servido por um
/// bloqueador DIFERENTE em vez de todos irem para o mesmo.
/// Devolve `None` quando cobre menos de dois atacantes: isso não é
/// "espalhado", é um single comum que já sai do loop de singles.
fn greedy_full_spread(
    game: &Game,
    pairs: &[(ObjectId, Vec<ObjectId>)],
    targets: &[ObjectId],
) -> Option<Vec<(ObjectId, ObjectId)>> {
    if pairs.len() < 2 || targets.len() < 2 {
        return None;
    }
    let mut ranked_attackers: Vec<ObjectId> = targets.to_vec();
    ranked_attackers.sort_by(|x, y| {
        power_of(game, *y)
            .cmp(&power_of(game, *x))
            .then_with(|| x.cmp(y))
    });

    let mut used: Vec<ObjectId> = Vec::new();
    let mut assignments: Vec<(ObjectId, ObjectId)> = Vec::new();
    for attacker in ranked_attackers {
        let best = pairs
            .iter()
            .filter(|(b, legal)| !used.contains(b) && legal.contains(&attacker))
            .max_by(|(b1, _), (b2, _)| {
                power_of(game, *b1)
                    .cmp(&power_of(game, *b2))
                    .then_with(|| b2.cmp(b1))
            });
        if let Some((b, _)) = best {
            used.push(*b);
            assignments.push((*b, attacker));
        }
    }
    if assignments.len() < 2 {
        None
    } else {
        Some(assignments)
    }
}

/// Adiciona um bloqueio se ele for legal como conjunto (inclui Ameaçar).
fn push_block(game: &Game, out: &mut Vec<Action>, assignments: Vec<(ObjectId, ObjectId)>) {
    if assignments.is_empty() {
        return;
    }
    let legal = legalize_block(game, &assignments);
    if legal.is_empty() {
        return;
    }
    let action = Action::Block { assignments: legal };
    if !out.contains(&action) {
        out.push(action);
    }
}

/// Descarta os bloqueios ilegais de um conjunto proposto e devolve o resto.
/// Um atacante com Ameaçar bloqueado por um só bloqueador perde o bloqueio
/// inteiro — meio bloqueio não existe (CR 509.1b).
fn legalize_block(game: &Game, assignments: &[(ObjectId, ObjectId)]) -> Vec<(ObjectId, ObjectId)> {
    let mut seen_blockers: Vec<ObjectId> = Vec::new();
    let mut kept: Vec<(ObjectId, ObjectId)> = Vec::new();
    for (blocker, attacker) in assignments {
        if seen_blockers.contains(blocker) {
            continue;
        }
        if !can_block(game, *blocker, *attacker) {
            continue;
        }
        seen_blockers.push(*blocker);
        kept.push((*blocker, *attacker));
    }
    let mut counts: BTreeMap<ObjectId, usize> = BTreeMap::new();
    for (_, attacker) in &kept {
        *counts.entry(*attacker).or_insert(0) += 1;
    }
    kept.retain(|(_, attacker)| {
        let n = counts.get(attacker).copied().unwrap_or(0);
        menace_ok(game, *attacker, n) && single_blocker_ok(game, *attacker, n)
    });
    kept
}

// ---------------------------------------------------------------------------
// Validação de atribuições montadas por fora (defeito 9)
// ---------------------------------------------------------------------------
//
// `attack_options`/`block_options` enumeram um CARDÁPIO heurístico e capado
// (`MAX_COMBAT_OPTIONS`) — bom o bastante para um bot escolher entre
// alternativas, ruim para um humano que quer decidir par a par (atacante X
// contra defensor Y, bloqueador A contra atacante B) porque a combinação que
// ele monta pode simplesmente não estar na lista. As duas funções abaixo
// respondem à pergunta "esta atribuição É legal?" sem depender de estar
// enumerada — é o que permite `Game::validate_combat_action` aceitar uma
// `Action::Attack`/`Action::Block` montada pelo cliente mesmo fora do
// cardápio.
//
// TUDO OU NADA: um único par ilegal reprova o conjunto inteiro. Entrada de
// cliente é hostil (id inventado, criatura de outro jogador, criatura virada,
// defensor que não é defensor legal); aplicar só a parte boa em silêncio
// esconderia do jogador que metade do clique dele foi descartada, e é
// exatamente o "recusada não pode ser silenciosa" que o defeito exige.
//
// `declare_attackers`/`declare_blockers` (abaixo) continuam com o próprio
// filtro par-a-par — não duplicado aqui de propósito, é rede de segurança: no
// momento em que eles rodam, `Game::ask` já validou o conjunto inteiro contra
// estas funções, então o filtro deles nunca tem nada a descartar no caminho
// humano. Ele continua existindo para o caminho de replay/script que chama
// `declare_attackers`/`declare_blockers` direto, sem passar por `ask`.

/// A atribuição de ataque montada por fora é legal? CR 508.1a par a par:
/// cada atacante precisa estar em `eligible_attackers` (controlado por
/// `player`, desvirado, criatura, sem Defensor, sem enjoo salvo Ímpeto) e
/// cada defensor precisa estar em `attack_targets` (oponente vivo ou
/// planeswalker dele). Nenhuma criatura pode ser declarada duas vezes.
///
/// Não modela restrição de CONJUNTO nenhuma — "deve atacar se puder" (CR
/// 508.1d/ efeitos de "ataca cada combate, se puder") e "não pode atacar
/// sozinha" não existem em lugar nenhum deste motor (nem para o bot); não há
/// o que preservar aqui porque não há o que o motor já impunha.
pub fn validate_attack_assignment(
    game: &Game,
    player: PlayerId,
    assignments: &[(ObjectId, Defender)],
) -> Result<(), ActionError> {
    let eligible = eligible_attackers(game, player);
    let targets = attack_targets(game, player);
    let mut seen: Vec<ObjectId> = Vec::new();
    for (creature, defender) in assignments {
        if !eligible.contains(creature) {
            return Err(ActionError::BadObject(*creature));
        }
        if seen.contains(creature) {
            return Err(ActionError::Illegal(format!(
                "{creature} foi declarado atacante duas vezes"
            )));
        }
        seen.push(*creature);
        if !targets.contains(defender) {
            return Err(ActionError::BadTargets(format!(
                "{defender:?} não é defensor legal para {creature}"
            )));
        }
    }
    Ok(())
}

/// A atribuição de bloqueio montada por fora é legal? CR 509.1a/1b par a par
/// via `can_block` (voar, medo, intimidar, esgueirar, landwalk, proteção,
/// "só pode ser bloqueada por...", defensor certo em multiplayer) mais a
/// restrição de CONJUNTO que existe no motor: Ameaçar exige dois ou mais
/// bloqueadores no mesmo atacante (`menace_ok`). Cada bloqueador só pode
/// aparecer uma vez — um bloqueador bloqueia um atacante só, CR 509.1c,
/// porque não há keyword modelada aqui que conceda bloquear mais de um.
pub fn validate_block_assignment(
    game: &Game,
    player: PlayerId,
    assignments: &[(ObjectId, ObjectId)],
    attackers: &[ObjectId],
) -> Result<(), ActionError> {
    let eligible = eligible_blockers(game, player);
    let targets = blockable_attackers(game, player, attackers);
    let mut seen: Vec<ObjectId> = Vec::new();
    let mut counts: BTreeMap<ObjectId, usize> = BTreeMap::new();
    for (blocker, attacker) in assignments {
        if !eligible.contains(blocker) {
            return Err(ActionError::BadObject(*blocker));
        }
        if seen.contains(blocker) {
            return Err(ActionError::Illegal(format!(
                "{blocker} foi declarado bloqueador duas vezes"
            )));
        }
        seen.push(*blocker);
        if !targets.contains(attacker) {
            return Err(ActionError::BadObject(*attacker));
        }
        if !can_block(game, *blocker, *attacker) {
            return Err(ActionError::Illegal(format!(
                "{blocker} não pode bloquear {attacker}"
            )));
        }
        *counts.entry(*attacker).or_insert(0) += 1;
    }
    for (attacker, count) in &counts {
        if !menace_ok(game, *attacker, *count) {
            return Err(ActionError::Illegal(format!(
                "{attacker} tem Ameaçar e precisa de dois bloqueadores"
            )));
        }
        if !single_blocker_ok(game, *attacker, *count) {
            return Err(ActionError::Illegal(format!(
                "{attacker} não pode ser bloqueada por mais de uma criatura"
            )));
        }
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Ordem de bloqueadores e distribuição de dano
// ---------------------------------------------------------------------------

pub fn order_options(attacker: ObjectId, blockers: &[ObjectId]) -> Vec<Action> {
    if blockers.len() < 2 {
        return vec![Action::OrderBlockers {
            attacker,
            order: blockers.to_vec(),
        }];
    }
    let mut out: Vec<Action> = Vec::new();
    if blockers.len() <= 4 {
        // Permutações completas, geradas em ordem determinística de índice.
        let mut indices: Vec<usize> = (0..blockers.len()).collect();
        let mut perms: Vec<Vec<usize>> = Vec::new();
        permute(&mut indices, 0, &mut perms);
        for idx in perms {
            let order: Vec<ObjectId> = idx.iter().map(|i| blockers[*i]).collect();
            let action = Action::OrderBlockers { attacker, order };
            if !out.contains(&action) {
                out.push(action);
            }
        }
    } else {
        // Rotações: n opções em vez de n!, mantendo toda criatura como primeira.
        for shift in 0..blockers.len() {
            let mut order: Vec<ObjectId> = Vec::with_capacity(blockers.len());
            for i in 0..blockers.len() {
                order.push(blockers[(i + shift) % blockers.len()]);
            }
            out.push(Action::OrderBlockers { attacker, order });
        }
    }
    out.truncate(MAX_ORDER_OPTIONS);
    out
}

fn permute(items: &mut Vec<usize>, k: usize, out: &mut Vec<Vec<usize>>) {
    if k + 1 >= items.len() {
        out.push(items.clone());
        return;
    }
    for i in k..items.len() {
        items.swap(k, i);
        permute(items, k + 1, out);
        items.swap(k, i);
    }
}

/// Quanto falta para matar `blocker`, contando dano já marcado e dano já
/// atribuído neste mesmo passo (CR 510.1c).
fn lethal_needed(game: &Game, blocker: ObjectId, pending: &BTreeMap<ObjectId, i32>) -> i32 {
    let toughness = chars(game, blocker).map(|c| c.toughness).unwrap_or(0);
    let marked = game.state.object(blocker).map(|o| o.damage).unwrap_or(0);
    let already = pending.get(&blocker).copied().unwrap_or(0);
    (toughness - marked - already).max(MIN_LETHAL)
}

pub fn damage_assignment_options(
    game: &Game,
    attacker: ObjectId,
    blockers: &[ObjectId],
    total: i32,
) -> Vec<Action> {
    let mut out: Vec<Action> = Vec::new();
    if total <= 0 || blockers.is_empty() {
        out.push(Action::AssignDamage {
            attacker,
            assignments: Vec::new(),
            trample_to_defender: total.max(0),
        });
        return out;
    }
    let ch = chars(game, attacker);
    let deathtouch = ch.as_ref().is_some_and(|c| has_kw(c, &Keyword::Deathtouch));
    let trample = ch.as_ref().is_some_and(|c| has_kw(c, &Keyword::Trample));

    // Opção canônica: letal em ordem, excedente ao defensor se houver Atropelar.
    let mut pending: BTreeMap<ObjectId, i32> = BTreeMap::new();
    let mut assignments: Vec<(ObjectId, i32)> = Vec::new();
    let mut remaining = total;
    for b in blockers {
        if remaining <= 0 {
            break;
        }
        // CR 702.2c — com Toque Mortal, 1 já é letal.
        let need = if deathtouch {
            MIN_LETHAL
        } else {
            lethal_needed(game, *b, &pending)
        };
        let give = remaining.min(need);
        assignments.push((*b, give));
        *pending.entry(*b).or_insert(0) += give;
        remaining -= give;
    }
    if remaining > 0 && !trample {
        if let Some(last) = assignments.last_mut() {
            last.1 += remaining;
            remaining = 0;
        }
    }
    push_assign(
        &mut out,
        Action::AssignDamage {
            attacker,
            assignments,
            trample_to_defender: if trample { remaining } else { 0 },
        },
    );

    // Alternativa: concentrar tudo no primeiro bloqueador.
    if let Some(first) = blockers.first() {
        push_assign(
            &mut out,
            Action::AssignDamage {
                attacker,
                assignments: vec![(*first, total)],
                trample_to_defender: 0,
            },
        );
    }

    // Alternativa: o mínimo letal em cada bloqueador e o resto no defensor.
    if trample {
        let mut pending2: BTreeMap<ObjectId, i32> = BTreeMap::new();
        let mut minimal: Vec<(ObjectId, i32)> = Vec::new();
        let mut left = total;
        for b in blockers {
            if left <= 0 {
                break;
            }
            let need = if deathtouch {
                MIN_LETHAL
            } else {
                lethal_needed(game, *b, &pending2)
            };
            let give = left.min(need);
            minimal.push((*b, give));
            *pending2.entry(*b).or_insert(0) += give;
            left -= give;
        }
        push_assign(
            &mut out,
            Action::AssignDamage {
                attacker,
                assignments: minimal,
                trample_to_defender: left.max(0),
            },
        );
    }
    out.truncate(MAX_COMBAT_OPTIONS);
    out
}

fn push_assign(out: &mut Vec<Action>, action: Action) {
    if !out.contains(&action) {
        out.push(action);
    }
}

// ---------------------------------------------------------------------------
// Declaração de atacantes (CR 508)
// ---------------------------------------------------------------------------

pub fn declare_attackers(game: &mut Game, assignments: &[(ObjectId, Defender)]) {
    let active = game.state.active_player;
    let eligible = eligible_attackers(game, active);
    let targets = attack_targets(game, active);

    // O teto de opções esconde atribuições legais do agente. Registrar o corte é
    // o que permite ler um replay e saber que a jogada ausente não foi escolha
    // do bot, foi limite de enumeração.
    let cut = attack_options_counted(game, active, &eligible).1;
    if cut > 0 {
        game.state.push_log(
            format!(
                "opções de ataque cortadas no teto de {MAX_COMBAT_OPTIONS}: ~{cut} atribuições não enumeradas"
            ),
            Some(active),
        );
    }

    let mut declared: Vec<(ObjectId, Defender)> = Vec::new();
    for (creature, defender) in assignments {
        if !eligible.contains(creature) || !targets.contains(defender) {
            game.state
                .push_log(format!("ataque ilegal ignorado: {creature}"), Some(active));
            continue;
        }
        if declared.iter().any(|(id, _)| id == creature) {
            continue;
        }
        declared.push((*creature, *defender));
    }
    if declared.is_empty() {
        return;
    }

    for (creature, defender) in &declared {
        let vigilance = chars(game, *creature).is_some_and(|c| has_kw(&c, &Keyword::Vigilance));
        if let Some(obj) = game.state.object_mut(*creature) {
            obj.combat.attacking = Some(*defender);
            obj.combat.removed_from_combat = false;
        }
        // CR 508.1f — atacar vira a criatura, salvo Vigilância (CR 702.20b).
        if !vigilance {
            tap_for_attack(game, *creature);
        }
        game.state.emit(GameEvent::Attacked {
            object: *creature,
            defender: *defender,
        });
        let name = game.card_name(*creature);
        let against = defender_label(game, *defender);
        game.state
            .push_log(format!("{name} ataca {against}"), Some(active));
    }

    let ids: Vec<ObjectId> = declared.iter().map(|(id, _)| *id).collect();
    game.state
        .emit(GameEvent::AttackersDeclared { attackers: ids });
    game.push_event(MatchEvent::AttackersDeclared {
        attackers: declared,
    });
    // CR 508.2 — gatilhos de "quando ataca" disparam depois da declaração toda.
    triggers::collect(game);
}

fn tap_for_attack(game: &mut Game, id: ObjectId) {
    let already = game.state.object(id).map(|o| o.tapped).unwrap_or(true);
    if already {
        return;
    }
    if let Some(obj) = game.state.object_mut(id) {
        obj.tapped = true;
    }
    game.state.emit(GameEvent::Tapped { object: id });
    game.push_event(MatchEvent::Tapped { card: id });
}

// ---------------------------------------------------------------------------
// Declaração de bloqueadores (CR 509)
// ---------------------------------------------------------------------------

/// CR 702.24b — Flanqueio aplica -1/-1 até o final do turno no instante em
/// que os bloqueadores são declarados, e **não** usa a pilha. É por isso que
/// a tradução mora aqui, e não em `derived.rs` junto das outras
/// palavras-chave disparadas: `TriggeredAbility` sempre passa pela pilha (CR
/// 603.3b), e o texto de Flanqueio é explícito que o dele não passa — um
/// jogador não tem janela de prioridade para reagir antes do -1/-1 acontecer.
///
/// Constrói o `ContinuousEffect` à mão em vez de chamar a rotina que
/// `resolve.rs` usa para efeito de mágica: aquela função é privada ao módulo
/// e existe para ler alvo já escolhido de uma pilha resolvendo, o que não é o
/// caso aqui — não há item de pilha, só a declaração de bloqueadores que
/// acabou de terminar.
fn apply_flanking(game: &mut Game, by_attacker: &BTreeMap<ObjectId, Vec<ObjectId>>) {
    for (&attacker, blockers) in by_attacker {
        let Some(ach) = chars(game, attacker) else {
            continue;
        };
        if !has_kw(&ach, &Keyword::Flanking) {
            continue;
        }
        for &blocker in blockers {
            let Some(bch) = chars(game, blocker) else {
                continue;
            };
            if has_kw(&bch, &Keyword::Flanking) {
                continue;
            }
            let id = game.state.next_effect_id;
            game.state.next_effect_id = game.state.next_effect_id.saturating_add(1);
            let timestamp = game.state.next_timestamp();
            let created_turn = game.state.turn;
            game.state.continuous.push(ContinuousEffect {
                id,
                source: attacker,
                affected: vec![blocker],
                modification: StaticModRuntime::ModifyPT(-1, -1),
                duration: Duration::EndOfTurn,
                timestamp,
                created_turn,
                controller: ach.controller,
            });
            let name = game.card_name(blocker);
            game.state.push_log(
                format!("{name} recebe -1/-1 até o final do turno (flanqueio)"),
                Some(ach.controller),
            );
        }
    }
}

pub fn declare_blockers(game: &mut Game, assignments: &[(ObjectId, ObjectId)]) {
    let kept = legalize_block(game, assignments);
    if kept.is_empty() {
        return;
    }

    let mut by_attacker: BTreeMap<ObjectId, Vec<ObjectId>> = BTreeMap::new();
    for (blocker, attacker) in &kept {
        if let Some(obj) = game.state.object_mut(*blocker) {
            if !obj.combat.blocking.contains(attacker) {
                obj.combat.blocking.push(*attacker);
            }
        }
        by_attacker.entry(*attacker).or_default().push(*blocker);
    }

    for (attacker, blockers) in &by_attacker {
        if let Some(obj) = game.state.object_mut(*attacker) {
            for b in blockers {
                if !obj.combat.blocked_by.contains(b) {
                    obj.combat.blocked_by.push(*b);
                }
            }
            // CR 509.1h — uma vez bloqueada, a criatura segue bloqueada mesmo
            // que todos os bloqueadores saiam do combate; e nesse caso ela não
            // causa dano ao jogador.
            obj.combat.was_blocked = true;
        }
    }

    apply_flanking(game, &by_attacker);

    // CR 509.2 — o atacante escolhe a ordem de dano entre dois ou mais bloqueadores.
    let ordered: Vec<ObjectId> = by_attacker.keys().copied().collect();
    for attacker in ordered {
        let (current, controller) = match game.state.object(attacker) {
            Some(o) if o.combat.blocked_by.len() > 1 => (o.combat.blocked_by.clone(), o.controller),
            _ => continue,
        };
        let action = game.ask(Request::OrderBlockers {
            player: controller,
            attacker,
            blockers: current.clone(),
        });
        let Action::OrderBlockers {
            attacker: which,
            order,
        } = action
        else {
            continue;
        };
        let same_set = which == attacker
            && order.len() == current.len()
            && order.iter().all(|b| current.contains(b));
        if !same_set {
            continue;
        }
        if let Some(obj) = game.state.object_mut(attacker) {
            obj.combat.blocked_by = order;
        }
    }

    let mut blocks: Vec<(ObjectId, Vec<ObjectId>)> = Vec::new();
    for attacker in by_attacker.keys() {
        let list = game
            .state
            .object(*attacker)
            .map(|o| o.combat.blocked_by.clone())
            .unwrap_or_default();
        if list.is_empty() {
            continue;
        }
        let attacker_name = game.card_name(*attacker);
        let blocker_names: Vec<String> = list.iter().map(|b| game.card_name(*b)).collect();
        let blocker_controller = list
            .first()
            .and_then(|b| game.state.object(*b))
            .map(|o| o.controller);
        game.state.push_log(
            format!("{} bloqueia {attacker_name}", blocker_names.join(" e ")),
            blocker_controller,
        );
        game.state.emit(GameEvent::Blocked {
            attacker: *attacker,
            blockers: list.clone(),
        });
        blocks.push((*attacker, list));
    }
    game.state.emit(GameEvent::BlockersDeclared {
        blocks: blocks.clone(),
    });
    game.push_event(MatchEvent::BlockersDeclared { blocks });
    // CR 509.4 — gatilhos de "quando bloqueia / torna-se bloqueada".
    triggers::collect(game);
}

// ---------------------------------------------------------------------------
// Dano de combate (CR 510)
// ---------------------------------------------------------------------------

// A atribuição de dano de combate é um `damage::Damage` como qualquer outro.
// O combate não tem tipo próprio de propósito: era o tipo próprio — com a sua
// própria checagem de proteção logo atrás — que mantinha as duas metades do dano
// separadas e livres para divergir.

/// Esta criatura causa dano neste passo? (CR 510.5)
fn deals_damage_now(game: &Game, ch: &Characteristics, first_strike: bool) -> bool {
    let fs = has_kw(ch, &Keyword::FirstStrike);
    let ds = has_kw(ch, &Keyword::DoubleStrike);
    if first_strike {
        return fs || ds;
    }
    // Sem passo de primeiro golpe nesta fase, todo mundo causa no passo normal.
    if !game.state.first_strike_done {
        return true;
    }
    // Golpe Duplo causa nos dois passos; primeiro golpe puro já causou.
    ds || !fs
}

pub fn combat_damage_step(game: &mut Game, first_strike: bool) {
    let mut attackers: Vec<ObjectId> = game
        .state
        .permanents()
        .filter(|o| o.combat.is_attacking())
        .map(|o| o.id)
        .collect();
    attackers.sort_unstable();
    let mut blockers: Vec<ObjectId> = game
        .state
        .permanents()
        .filter(|o| o.combat.is_blocking())
        .map(|o| o.id)
        .collect();
    blockers.sort_unstable();
    if attackers.is_empty() && blockers.is_empty() {
        return;
    }

    let mut pending: BTreeMap<ObjectId, i32> = BTreeMap::new();
    let mut assigns: Vec<Damage> = Vec::new();

    for attacker in &attackers {
        collect_attacker_damage(game, *attacker, first_strike, &mut pending, &mut assigns);
    }
    for blocker in &blockers {
        collect_blocker_damage(game, *blocker, first_strike, &mut pending, &mut assigns);
    }

    // CR 510.2 — só agora o dano acontece, e acontece tudo ao mesmo tempo.
    if !assigns.is_empty() {
        let label = if first_strike {
            "dano de primeiro golpe"
        } else {
            "dano de combate"
        };
        game.state.push_log(label, None);
    }
    // Daqui em diante o dano é do funil: proteção, prevenção, substituição,
    // marcação e vínculo com a vida moram lá, iguais para combate e efeito.
    damage::deal(game, &assigns);
    game.state.emit(GameEvent::CombatDamageDealt);
    triggers::collect(game);
}

fn collect_attacker_damage(
    game: &Game,
    attacker: ObjectId,
    first_strike: bool,
    pending: &mut BTreeMap<ObjectId, i32>,
    out: &mut Vec<Damage>,
) {
    let Some(ch) = chars(game, attacker) else {
        return;
    };
    // CR 510.1a — dano de 0 ou menos não é atribuído.
    if !ch.is_creature() || !deals_damage_now(game, &ch, first_strike) || ch.power <= 0 {
        return;
    }
    let Some(defender) = attacking_defender(game, attacker) else {
        return;
    };
    let deathtouch = has_kw(&ch, &Keyword::Deathtouch);
    let trample = has_kw(&ch, &Keyword::Trample);
    let lifelink = has_kw(&ch, &Keyword::Lifelink);
    let infect = has_kw(&ch, &Keyword::Infect);

    let was_blocked = game
        .state
        .object(attacker)
        .is_some_and(|o| o.combat.was_blocked);
    let live_blockers: Vec<ObjectId> = game
        .state
        .object(attacker)
        .map(|o| o.combat.blocked_by.clone())
        .unwrap_or_default()
        .into_iter()
        .filter(|b| {
            is_on_battlefield(game, *b)
                && game
                    .state
                    .object(*b)
                    .is_some_and(|o| o.combat.blocking.contains(&attacker))
        })
        .collect();

    let mut remaining = ch.power;

    if !live_blockers.is_empty() {
        // CR 510.1c — letal em cada bloqueador antes de passar ao próximo.
        for b in &live_blockers {
            if remaining <= 0 {
                break;
            }
            // CR 702.2c — Toque Mortal torna 1 de dano letal, o que basta para
            // liberar o excedente de Atropelar.
            let need = if deathtouch {
                MIN_LETHAL
            } else {
                lethal_needed(game, *b, pending)
            };
            let give = remaining.min(need);
            *pending.entry(*b).or_insert(0) += give;
            out.push(Damage {
                source: attacker,
                controller: Some(ch.controller),
                target: DamageTarget::Object(*b),
                amount: give,
                kind: DamageKind::Combat,
                deathtouch,
                lifelink,
                infect,
                colors: ch.colors,
            });
            remaining -= give;
        }
        if remaining > 0 && !trample {
            // Sem Atropelar o excedente não vaza: sobra no último bloqueador.
            //
            // E soma na atribuição que JÁ existe para ele, em vez de virar um
            // segundo `Damage`. CR 510.1c é UMA atribuição por bloqueador: o
            // excedente preso é parte dela, não um evento novo.
            //
            // Empurrar um segundo item fazia `damage::deal` tratar o mesmo
            // dano como dois eventos independentes — e por evento roda a
            // substituição de CR 614 (`replacement::damage_would_be_dealt`).
            // Uma substituição que não escale pelo valor ("em vez disso,
            // compre um card") aconteceria DUAS vezes. O sintoma visível era
            // menor: a linha de log duplicada que apareceu jogando em
            // 30/08/2026, "Branchblight Stalker causa 2 de dano" duas vezes,
            // onde o correto é uma linha de 4.
            //
            // O `rev().find()` sempre acerta: com `remaining > 0` aqui, o laço
            // acima não saiu pelo `break` (ele só sai com `remaining <= 0`),
            // logo percorreu todos os `live_blockers` e cada volta empurrou um
            // item — o último é o de `live_blockers.last()`.
            if let Some(last) = live_blockers.last() {
                *pending.entry(*last).or_insert(0) += remaining;
                let alvo = DamageTarget::Object(*last);
                match out
                    .iter_mut()
                    .rev()
                    .find(|d| d.source == attacker && d.target == alvo)
                {
                    Some(ja) => ja.amount += remaining,
                    None => out.push(Damage {
                        source: attacker,
                        controller: Some(ch.controller),
                        target: alvo,
                        amount: remaining,
                        kind: DamageKind::Combat,
                        deathtouch,
                        lifelink,
                        infect,
                        colors: ch.colors,
                    }),
                }
            }
            remaining = 0;
        }
    } else if was_blocked && !trample {
        // CR 509.1h — bloqueada e sem bloqueadores restantes: nenhum dano.
        // Com Atropelar (CR 702.19b) o total vai para o defensor.
        return;
    }

    if remaining > 0 {
        push_defender_damage(
            game,
            defender,
            attacker,
            ch.controller,
            remaining,
            deathtouch,
            lifelink,
            infect,
            ch.colors,
            out,
        );
    }
}

#[allow(clippy::too_many_arguments)]
fn push_defender_damage(
    game: &Game,
    defender: Defender,
    source: ObjectId,
    controller: PlayerId,
    amount: i32,
    deathtouch: bool,
    lifelink: bool,
    infect: bool,
    colors: ColorSet,
    out: &mut Vec<Damage>,
) {
    let target = match defender {
        Defender::Player(p) => DamageTarget::Player(p),
        Defender::Planeswalker(id) | Defender::Battle(id) => {
            if !is_on_battlefield(game, id) {
                return;
            }
            DamageTarget::Object(id)
        }
    };
    out.push(Damage {
        source,
        controller: Some(controller),
        target,
        amount,
        kind: DamageKind::Combat,
        deathtouch,
        lifelink,
        infect,
        colors,
    });
}

fn collect_blocker_damage(
    game: &Game,
    blocker: ObjectId,
    first_strike: bool,
    pending: &mut BTreeMap<ObjectId, i32>,
    out: &mut Vec<Damage>,
) {
    let Some(ch) = chars(game, blocker) else {
        return;
    };
    if !ch.is_creature() || !deals_damage_now(game, &ch, first_strike) || ch.power <= 0 {
        return;
    }
    let blocked: Vec<ObjectId> = game
        .state
        .object(blocker)
        .map(|o| o.combat.blocking.clone())
        .unwrap_or_default()
        .into_iter()
        .filter(|a| {
            is_on_battlefield(game, *a)
                && game.state.object(*a).is_some_and(|o| o.combat.is_attacking())
        })
        .collect();
    let Some(target) = blocked.first().copied() else {
        return;
    };
    // Bloqueando mais de um atacante o dano seria dividido pelo controlador;
    // a escolha determinística é concentrar tudo no primeiro da ordem.
    *pending.entry(target).or_insert(0) += ch.power;
    out.push(Damage {
        source: blocker,
        controller: Some(ch.controller),
        target: DamageTarget::Object(target),
        amount: ch.power,
        kind: DamageKind::Combat,
        deathtouch: has_kw(&ch, &Keyword::Deathtouch),
        lifelink: has_kw(&ch, &Keyword::Lifelink),
        infect: has_kw(&ch, &Keyword::Infect),
        colors: ch.colors,
    });
}

// ---------------------------------------------------------------------------
// Fim de combate (CR 511)
// ---------------------------------------------------------------------------

/// CR 511.3 — no fim do passo de fim de combate todas as criaturas deixam o
/// combate; nenhum permanente continua marcado como atacante ou bloqueador.
pub fn end_combat(game: &mut Game) {
    let had_combat = game
        .state
        .objects
        .iter()
        .any(|o| o.combat.is_attacking() || o.combat.is_blocking());

    for obj in game.state.objects.iter_mut() {
        obj.combat.clear();
    }
    game.state.first_strike_done = false;

    if had_combat {
        game.state.push_log("fim de combate", None);
        game.push_event(MatchEvent::Log {
            text: "fim de combate".to_string(),
        });
    }
}

/// Existe alguém em combate com primeiro golpe? Decide se o passo extra roda.
pub fn has_first_strike_creatures(game: &Game) -> bool {
    let ids: Vec<ObjectId> = game
        .state
        .permanents()
        .filter(|o| o.combat.is_attacking() || o.combat.is_blocking())
        .map(|o| o.id)
        .collect();
    ids.into_iter().any(|id| {
        chars(game, id).is_some_and(|c| {
            has_kw(&c, &Keyword::FirstStrike) || has_kw(&c, &Keyword::DoubleStrike)
        })
    })
}

// ---------------------------------------------------------------------------
// Testes
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    // `unwrap`/`expect` em teste e idiomatico: o teste PRECISA explodir quando
    // a premissa falha. O atributo e interno ao modulo de teste, e nao do
    // arquivo, para o codigo de producao acima seguir coberto pelo lint.
    #![allow(clippy::unwrap_used, clippy::expect_used)]
    use super::*;
    use crate::card::{Ability, CardDatabase, CardDef};
    use crate::engine::turn;
    use crate::engine::{Agent, FirstLegalAgent, GameConfig, PlayerConfig};
    use crate::state::GameOutcome;
    use crate::ids::CardDefId;
    use crate::mana::ManaCost;
    use crate::types::{Rarity, TypeLine};
    use crate::zone::ZoneId;
    use std::sync::Arc;

    fn creature(id: u32, name: &str, power: i32, toughness: i32, kws: &[Keyword]) -> CardDef {
        CardDef {
            id: CardDefId(id),
            name: name.to_string(),
            mana_cost: ManaCost::FREE,
            type_line: TypeLine {
                supertypes: Vec::new(),
                types: vec![CardType::Creature],
                subtypes: vec!["Test".to_string()],
            },
            color_override: None,
            power: Some(power),
            toughness: Some(toughness),
            loyalty: None,
            abilities: kws.iter().cloned().map(Ability::Keyword).collect(),
            spell_effect: None,
            spell_targets: Vec::new(),
            oracle_text: String::new(),
            flavor_text: None,
            rarity: Rarity::Common,
            set_code: "TST".to_string(),
            collector_number: String::new(),
            artist: None,
            art_key: None,
        }
    }

    fn build(defs: Vec<CardDef>) -> Game {
        build_players(defs, 2)
    }

    /// Partida com `count` jogadores (Commander vai de 2 a 4). O motor é
    /// multijogador por construção: aqui nada muda além do tamanho de `players`.
    fn build_players(defs: Vec<CardDef>, count: usize) -> Game {
        let db = CardDatabase::new(defs);
        let deck: Vec<CardDefId> = (0..db.cards.len() as u32)
            .flat_map(|i| std::iter::repeat_n(CardDefId(i), 4))
            .collect();
        let config = GameConfig {
            starting_life: 20,
            starting_hand_size: 0,
            allow_mulligan: false,
            max_turns: 60,
            max_decisions: 100_000,
            ..GameConfig::default()
        };
        let names = ["A", "B", "C", "D"];
        let mut players: Vec<PlayerConfig> = Vec::with_capacity(count);
        let mut agents: Vec<Box<dyn Agent>> = Vec::with_capacity(count);
        for i in 0..count {
            let Some(name) = names.get(i) else {
                panic!("teste pediu {count} jogadores; há nome para {}", names.len());
            };
            players.push(PlayerConfig::new(*name, deck.clone()));
            agents.push(Box::new(FirstLegalAgent));
        }
        match Game::new(Arc::new(db), players, agents, config, 7) {
            Ok(g) => g,
            Err(e) => panic!("montagem de teste falhou: {e}"),
        }
    }

    /// Coloca uma cópia de `def` no campo sob controle de `player`, já sem enjoo.
    fn deploy(game: &mut Game, player: PlayerId, def: CardDefId) -> ObjectId {
        let card = turn::zone_objects(game, ZoneId::library(player))
            .into_iter()
            .find(|id| game.state.object(*id).is_some_and(|o| o.card == def));
        let Some(card) = card else {
            panic!("nenhuma cópia de {def} restante na biblioteca");
        };
        turn::move_object(game, card, ZoneId::BATTLEFIELD);
        if let Some(obj) = game.state.object_mut(card) {
            obj.summoning_sick = false;
        }
        card
    }

    fn set_attacking(game: &mut Game, attacker: ObjectId, defender: PlayerId) {
        if let Some(obj) = game.state.object_mut(attacker) {
            obj.combat.attacking = Some(Defender::Player(defender));
        }
    }

    fn set_block(game: &mut Game, attacker: ObjectId, blockers: &[ObjectId]) {
        for b in blockers {
            if let Some(obj) = game.state.object_mut(*b) {
                obj.combat.blocking.push(attacker);
            }
        }
        if let Some(obj) = game.state.object_mut(attacker) {
            obj.combat.blocked_by = blockers.to_vec();
            obj.combat.was_blocked = true;
        }
    }

    fn damage_on(game: &Game, id: ObjectId) -> i32 {
        game.state.object(id).map(|o| o.damage).unwrap_or(-1)
    }

    #[test]
    fn trample_com_bloqueador_menor_vaza_para_o_jogador() {
        let mut game = build(vec![
            creature(0, "Atropelador", 5, 5, &[Keyword::Trample]),
            creature(1, "Bichinho", 1, 1, &[]),
        ]);
        let attacker = deploy(&mut game, PlayerId::P0, CardDefId(0));
        let blocker = deploy(&mut game, PlayerId::P1, CardDefId(1));
        set_attacking(&mut game, attacker, PlayerId::P1);
        set_block(&mut game, attacker, &[blocker]);

        combat_damage_step(&mut game, false);

        assert_eq!(damage_on(&game, blocker), 1, "letal exato no bloqueador");
        assert_eq!(
            game.state.player(PlayerId::P1).life,
            16,
            "os 4 de excedente atravessam com Atropelar"
        );
    }

    #[test]
    fn deathtouch_marca_com_um_de_dano() {
        let mut game = build(vec![
            creature(0, "Serpente", 1, 1, &[Keyword::Deathtouch]),
            creature(1, "Gigante", 4, 4, &[]),
        ]);
        let attacker = deploy(&mut game, PlayerId::P0, CardDefId(0));
        let blocker = deploy(&mut game, PlayerId::P1, CardDefId(1));
        set_attacking(&mut game, attacker, PlayerId::P1);
        set_block(&mut game, attacker, &[blocker]);

        combat_damage_step(&mut game, false);

        assert_eq!(damage_on(&game, blocker), 1);
        assert!(
            game.state
                .object(blocker)
                .is_some_and(|o| o.deathtouch_damage),
            "CR 702.2b — o dano precisa ficar marcado como de toque mortal"
        );
    }

    #[test]
    fn primeiro_golpe_causa_dano_antes_do_passo_normal() {
        let mut game = build(vec![
            creature(0, "Lanceiro", 2, 2, &[Keyword::FirstStrike]),
            creature(1, "Recruta", 2, 2, &[]),
        ]);
        let attacker = deploy(&mut game, PlayerId::P0, CardDefId(0));
        let blocker = deploy(&mut game, PlayerId::P1, CardDefId(1));
        set_attacking(&mut game, attacker, PlayerId::P1);
        set_block(&mut game, attacker, &[blocker]);

        assert!(has_first_strike_creatures(&game));
        combat_damage_step(&mut game, true);

        assert_eq!(damage_on(&game, blocker), 2, "o primeiro golpe acerta");
        assert_eq!(
            damage_on(&game, attacker),
            0,
            "o bloqueador sem primeiro golpe ainda não revidou"
        );

        // No passo normal o primeiro golpe puro não bate de novo.
        game.state.first_strike_done = true;
        combat_damage_step(&mut game, false);
        assert_eq!(damage_on(&game, blocker), 2);
        assert_eq!(damage_on(&game, attacker), 2);
    }

    #[test]
    fn menace_exige_dois_bloqueadores() {
        let mut game = build(vec![
            creature(0, "Bruto", 3, 3, &[Keyword::Menace]),
            creature(1, "Guarda", 2, 2, &[]),
        ]);
        let attacker = deploy(&mut game, PlayerId::P0, CardDefId(0));
        let b1 = deploy(&mut game, PlayerId::P1, CardDefId(1));
        set_attacking(&mut game, attacker, PlayerId::P1);

        let one = block_options(&game, PlayerId::P1, &[b1], &[attacker]);
        assert!(
            one.iter()
                .all(|a| matches!(a, Action::Block { assignments } if assignments.is_empty())),
            "CR 702.110b — um bloqueador sozinho não bloqueia Ameaçar"
        );

        let b2 = deploy(&mut game, PlayerId::P1, CardDefId(1));
        let two = block_options(&game, PlayerId::P1, &[b1, b2], &[attacker]);
        assert!(
            two.iter()
                .any(|a| matches!(a, Action::Block { assignments } if assignments.len() == 2)),
            "com dois bloqueadores o bloqueio duplo tem de aparecer"
        );

        // A declaração também precisa rejeitar o bloqueio solitário.
        declare_blockers(&mut game, &[(b1, attacker)]);
        assert!(game
            .state
            .object(attacker)
            .is_some_and(|o| o.combat.blocked_by.is_empty()));
    }

    #[test]
    fn trample_com_deathtouch_atribui_um_por_bloqueador() {
        let mut game = build(vec![
            creature(0, "Hidra", 5, 5, &[Keyword::Trample, Keyword::Deathtouch]),
            creature(1, "Muralha", 3, 3, &[]),
        ]);
        let attacker = deploy(&mut game, PlayerId::P0, CardDefId(0));
        let b1 = deploy(&mut game, PlayerId::P1, CardDefId(1));
        let b2 = deploy(&mut game, PlayerId::P1, CardDefId(1));
        set_attacking(&mut game, attacker, PlayerId::P1);
        set_block(&mut game, attacker, &[b1, b2]);

        combat_damage_step(&mut game, false);

        assert_eq!(damage_on(&game, b1), 1, "CR 702.2c — 1 já é letal");
        assert_eq!(damage_on(&game, b2), 1);
        assert_eq!(
            game.state.player(PlayerId::P1).life,
            17,
            "os 3 restantes atropelam"
        );
    }

    #[test]
    fn atacante_bloqueado_sem_bloqueadores_nao_atinge_o_jogador() {
        let mut game = build(vec![creature(0, "Soldado", 3, 3, &[])]);
        let attacker = deploy(&mut game, PlayerId::P0, CardDefId(0));
        set_attacking(&mut game, attacker, PlayerId::P1);
        let Some(obj) = game.state.object_mut(attacker) else {
            panic!("{attacker} não existe: o cenário exige o atacante em campo");
        };
        // CR 509.1h — foi bloqueada, e depois ficou sem bloqueadores.
        obj.combat.was_blocked = true;

        combat_damage_step(&mut game, false);
        assert_eq!(game.state.player(PlayerId::P1).life, 20);
    }

    #[test]
    fn opcoes_de_ataque_contem_vazio_e_todos_dentro_do_teto() {
        let mut game = build(vec![creature(0, "Recruta", 1, 1, &[])]);
        let mut ids = Vec::new();
        for _ in 0..4 {
            ids.push(deploy(&mut game, PlayerId::P0, CardDefId(0)));
        }
        let options = attack_options(&game, PlayerId::P0, &ids);
        assert!(options.len() <= MAX_COMBAT_OPTIONS);
        assert!(options
            .iter()
            .any(|a| matches!(a, Action::Attack { assignments } if assignments.is_empty())));
        assert!(options
            .iter()
            .any(|a| matches!(a, Action::Attack { assignments } if assignments.len() == ids.len())));
    }

    // -----------------------------------------------------------------------
    // Combate com 3 e 4 jogadores (CR 506.2, 508)
    // -----------------------------------------------------------------------

    /// CR 508.1a — cada atacante escolhe o **seu** defensor. Duas criaturas do
    /// mesmo controlador podem mirar oponentes diferentes no mesmo combate.
    #[test]
    fn atacantes_do_mesmo_jogador_miram_defensores_diferentes() {
        let mut game = build_players(vec![creature(0, "Recruta", 2, 2, &[])], 3);
        let a1 = deploy(&mut game, PlayerId::P0, CardDefId(0));
        let a2 = deploy(&mut game, PlayerId::P0, CardDefId(0));

        let options = attack_options(&game, PlayerId::P0, &[a1, a2]);
        let mixed = options.iter().find_map(|action| match action {
            Action::Attack { assignments } if assignments.len() == 2 => {
                let (_, d0) = assignments[0];
                let (_, d1) = assignments[1];
                if d0 == d1 {
                    None
                } else {
                    Some(assignments.clone())
                }
            }
            _ => None,
        });
        let Some(mixed) = mixed else {
            panic!("com dois oponentes a enumeração precisa oferecer um espalhamento");
        };

        declare_attackers(&mut game, &mixed);

        for (attacker, defender) in &mixed {
            let Some(obj) = game.state.object(*attacker) else {
                panic!("{attacker} sumiu do campo durante a declaração");
            };
            assert_eq!(
                obj.combat.attacking,
                Some(*defender),
                "cada atacante guarda o defensor que foi atribuído a ele"
            );
        }
        let (_, d0) = mixed[0];
        let (_, d1) = mixed[1];
        assert_ne!(d0, d1, "o espalhamento tem de mirar dois defensores distintos");
    }

    /// CR 509.1a — bloqueadores são declarados pelo jogador defensor daquele
    /// atacante; um terceiro jogador não tem o que declarar contra ele.
    #[test]
    fn so_o_defensor_visado_pode_bloquear_aquele_atacante() {
        let mut game = build_players(vec![creature(0, "Soldado", 2, 2, &[])], 3);
        let attacker = deploy(&mut game, PlayerId::P0, CardDefId(0));
        let visado = deploy(&mut game, PlayerId::P1, CardDefId(0));
        let terceiro = deploy(&mut game, PlayerId(2), CardDefId(0));
        set_attacking(&mut game, attacker, PlayerId::P1);

        assert!(
            can_block(&game, visado, attacker),
            "o jogador atacado bloqueia normalmente"
        );
        assert!(
            !can_block(&game, terceiro, attacker),
            "quem não está sendo atacado não pode bloquear este atacante"
        );

        let options = block_options(&game, PlayerId(2), &[terceiro], &[attacker]);
        assert_eq!(
            options,
            vec![Action::Block {
                assignments: Vec::new()
            }],
            "sem atacante mirando P2, a única opção legal é não bloquear"
        );

        declare_blockers(&mut game, &[(terceiro, attacker)]);
        let Some(obj) = game.state.object(attacker) else {
            panic!("{attacker} sumiu do campo");
        };
        assert!(
            obj.combat.blocked_by.is_empty(),
            "bloqueio declarado por quem não é o defensor é descartado"
        );

        assert_eq!(
            blocking_defenders(&game, &[attacker]),
            vec![PlayerId::P1],
            "só o defensor visado é perguntado na rodada de bloqueio"
        );
    }

    /// CR 510.1d — o dano que passa vai ao jogador que **aquele** atacante
    /// estava atacando. Não existe "o defensor" da fase de combate.
    #[test]
    fn dano_que_passa_vai_ao_defensor_correto() {
        let mut game = build_players(
            vec![
                creature(0, "Lanceiro", 3, 3, &[]),
                creature(1, "Arqueiro", 1, 1, &[]),
            ],
            4,
        );
        let forte = deploy(&mut game, PlayerId::P0, CardDefId(0));
        let fraco = deploy(&mut game, PlayerId::P0, CardDefId(1));
        set_attacking(&mut game, forte, PlayerId::P1);
        set_attacking(&mut game, fraco, PlayerId(3));

        combat_damage_step(&mut game, false);

        assert_eq!(
            game.state.player(PlayerId::P1).life,
            17,
            "P1 leva os 3 do Lanceiro"
        );
        assert_eq!(
            game.state.player(PlayerId(2)).life,
            20,
            "P2 não estava sendo atacado e não perde vida"
        );
        assert_eq!(
            game.state.player(PlayerId(3)).life,
            19,
            "P3 leva 1 do Arqueiro"
        );
    }

    /// CR 903.10 — dano de **combate** de um comandante entra na matriz do
    /// jogador atingido, além de tirar vida. Dano de outra criatura não entra.
    #[test]
    fn dano_de_combate_de_comandante_e_creditado() {
        let mut game = build_players(vec![creature(0, "General", 4, 4, &[])], 3);
        let general = deploy(&mut game, PlayerId::P0, CardDefId(0));
        let tropa = deploy(&mut game, PlayerId::P0, CardDefId(0));
        // A designação de comandante é do módulo de Commander; aqui ela é feita
        // à mão só para exercitar o crédito que o combate faz.
        let Some(obj) = game.state.object_mut(general) else {
            panic!("{general} não está no campo: o cenário exige o comandante em jogo");
        };
        obj.is_commander = true;
        game.state.player_mut(PlayerId::P0).commander = Some(general);

        set_attacking(&mut game, general, PlayerId(2));
        set_attacking(&mut game, tropa, PlayerId(2));

        combat_damage_step(&mut game, false);

        assert_eq!(
            game.state.player(PlayerId(2)).life,
            12,
            "as duas criaturas causam 8 de dano ao todo"
        );
        assert_eq!(
            game.state.player(PlayerId(2)).commander_damage_from(general),
            4,
            "CR 903.10 — só o dano do comandante entra na matriz"
        );
        assert_eq!(
            game.state.player(PlayerId(2)).commander_damage_from(tropa),
            0,
            "criatura comum não credita nada"
        );
        assert_eq!(
            game.state.player(PlayerId::P1).commander_damage_from(general),
            0,
            "quem não foi atacado não acumula dano de comandante"
        );
    }

    /// O teto de opções continua valendo com quatro jogadores, e a enumeração
    /// segue determinística — mesma entrada, mesma lista.
    #[test]
    fn opcoes_de_ataque_multijogador_respeitam_teto_e_sao_deterministicas() {
        let mut game = build_players(vec![creature(0, "Recruta", 1, 1, &[])], 4);
        let mut ids = Vec::new();
        for _ in 0..4 {
            ids.push(deploy(&mut game, PlayerId::P0, CardDefId(0)));
        }
        let first = attack_options(&game, PlayerId::P0, &ids);
        let second = attack_options(&game, PlayerId::P0, &ids);
        assert_eq!(first, second, "mesma entrada, mesma saída");
        assert!(first.len() <= MAX_COMBAT_OPTIONS);

        for defender in [PlayerId::P1, PlayerId(2), PlayerId(3)] {
            let has_all_in = first.iter().any(|a| match a {
                Action::Attack { assignments } => {
                    assignments.len() == ids.len()
                        && assignments
                            .iter()
                            .all(|(_, d)| *d == Defender::Player(defender))
                }
                _ => false,
            });
            assert!(
                has_all_in,
                "'todos contra {defender}' precisa sobreviver ao corte por teto"
            );
        }
    }

    /// Quando o espaço de atribuições estoura o teto, o corte precisa aparecer
    /// no log — sem isso o replay não explicaria a jogada que nunca foi
    /// oferecida ao agente.
    #[test]
    fn corte_de_opcoes_de_ataque_vai_para_o_log() {
        let mut game = build_players(
            vec![
                creature(0, "Recruta", 1, 1, &[]),
                creature(1, "Milícia", 1, 1, &[]),
            ],
            4,
        );
        let mut ids = Vec::new();
        for _ in 0..3 {
            ids.push(deploy(&mut game, PlayerId::P0, CardDefId(0)));
        }
        for _ in 0..2 {
            ids.push(deploy(&mut game, PlayerId::P0, CardDefId(1)));
        }
        let options = attack_options(&game, PlayerId::P0, &ids);
        assert_eq!(
            options.len(),
            MAX_COMBAT_OPTIONS,
            "cinco atacantes e três oponentes têm de estourar o teto"
        );

        let Some(first) = ids.first().copied() else {
            panic!("o cenário exige ao menos um atacante");
        };
        declare_attackers(&mut game, &[(first, Defender::Player(PlayerId::P1))]);

        assert!(
            game.state
                .log
                .iter()
                .any(|e| e.text.contains("opções de ataque cortadas")),
            "o corte por teto tem de ficar registrado no log"
        );
    }

    /// Partida completa com quatro jogadores: o laço de combate precisa
    /// atravessar declaração, bloqueio e dano sem travar, e o resultado precisa
    /// ser reprodutível pela semente (mesma semente, mesma partida).
    #[test]
    fn partida_de_quatro_jogadores_roda_ate_o_fim_e_e_reprodutivel() {
        let defs = vec![creature(0, "Recruta", 2, 2, &[])];

        let mut first = build_players(defs.clone(), 4);
        let outcome = first.run();
        assert!(
            !matches!(outcome, GameOutcome::Ongoing),
            "a partida tem de chegar a um desfecho"
        );
        assert!(
            first.state.players.iter().any(|p| p.damage_taken_this_turn > 0
                || p.life < 20
                || p.has_lost),
            "com quatro jogadores o combate precisa ter causado algum dano"
        );

        let mut second = build_players(defs, 4);
        assert_eq!(second.run(), outcome, "mesma semente, mesmo desfecho");
        assert_eq!(
            second.state.log.len(),
            first.state.log.len(),
            "mesma semente, mesmo log"
        );
    }

    /// Achado medido em 25/08/2026: com três atacantes de poderes distintos e
    /// três bloqueadores iguais, a enumeração antiga só produzia "todos
    /// empilhados no mesmo atacante", pares simples e duplos sobre um único
    /// atacante — nunca uma forma que bloqueasse dois ou mais atacantes
    /// DIFERENTES ao mesmo tempo. "A bloqueia o atacante 1, B bloqueia o
    /// atacante 2" é jogada legal de Magic que o motor nunca oferecia.
    #[test]
    fn bloqueio_espalhado_entre_atacantes_diferentes_esta_na_lista() {
        let mut game = build(vec![
            creature(0, "Grande", 5, 5, &[]),
            creature(1, "Media", 4, 4, &[]),
            creature(2, "Pequena", 3, 3, &[]),
            creature(3, "Guarda", 2, 3, &[]),
        ]);
        let a1 = deploy(&mut game, PlayerId::P0, CardDefId(0));
        let a2 = deploy(&mut game, PlayerId::P0, CardDefId(1));
        let a3 = deploy(&mut game, PlayerId::P0, CardDefId(2));
        let b1 = deploy(&mut game, PlayerId::P1, CardDefId(3));
        let b2 = deploy(&mut game, PlayerId::P1, CardDefId(3));
        let b3 = deploy(&mut game, PlayerId::P1, CardDefId(3));
        set_attacking(&mut game, a1, PlayerId::P1);
        set_attacking(&mut game, a2, PlayerId::P1);
        set_attacking(&mut game, a3, PlayerId::P1);

        let options = block_options(&game, PlayerId::P1, &[b1, b2, b3], &[a1, a2, a3]);
        // Medido: 39 opções (era 20 antes desta rodada) — cabem sob o teto de
        // 60 sem cortar nada; ver `bloqueio_espalhado_respeita_teto_em_6x6`
        // para o cenário onde o teto de fato entra em ação.
        assert_eq!(
            options.len(),
            39,
            "cenário medido do achado: 3 atacantes × 3 bloqueadores sem evasão"
        );

        let spread_count = options
            .iter()
            .filter(|a| match a {
                Action::Block { assignments } => {
                    let mut attacked: Vec<ObjectId> =
                        assignments.iter().map(|(_, atk)| *atk).collect();
                    attacked.sort_unstable();
                    attacked.dedup();
                    attacked.len() >= 2
                }
                _ => false,
            })
            .count();
        assert!(
            spread_count > 0,
            "achado medido: nenhuma das {} opções bloqueava 2+ atacantes distintos; \
             sem isso o jogador não consegue dividir bloqueadores entre atacantes diferentes",
            options.len()
        );

        // A forma canônica esperada: os três atacantes cobertos, cada um por
        // um bloqueador diferente (guloso completo). Os blocos são idênticos
        // em poder/resistência, então não se fixa QUAL bloqueador vai em qual
        // atacante — só que os três pares existem e ninguém repete.
        let full_spread = options.iter().any(|a| match a {
            Action::Block { assignments } => {
                if assignments.len() != 3 {
                    return false;
                }
                let mut blockers: Vec<ObjectId> =
                    assignments.iter().map(|(b, _)| *b).collect();
                let mut attackers: Vec<ObjectId> =
                    assignments.iter().map(|(_, atk)| *atk).collect();
                blockers.sort_unstable();
                attackers.sort_unstable();
                let mut expect_blockers = vec![b1, b2, b3];
                let mut expect_attackers = vec![a1, a2, a3];
                expect_blockers.sort_unstable();
                expect_attackers.sort_unstable();
                blockers == expect_blockers && attackers == expect_attackers
            }
            _ => false,
        });
        assert!(
            full_spread,
            "o espalhamento guloso completo (um bloqueador por atacante) tem de estar na lista"
        );
    }

    /// Poda declarada: com 6 atacantes × 6 bloqueadores sem evasão, a
    /// enumeração ingênua de espalhamento (todas as formas de "qual K de 6
    /// atacantes bloquear, com qual bloqueador em cada") estouraria o teto por
    /// larga margem. `MAX_COMBAT_OPTIONS` continua sendo o limite duro, e
    /// mesmo saturado o guloso completo (uma opção cobrindo os 6 atacantes,
    /// um bloqueador cada) sobrevive — ele é gerado antes de qualquer
    /// combinação e nunca depende do que resta de orçamento.
    #[test]
    fn bloqueio_espalhado_respeita_teto_em_6x6() {
        // `build` só põe 4 cópias de cada definição no deck; 6 atacantes e 6
        // bloqueadores idênticos por estatística pedem defs distintas.
        let mut defs = Vec::new();
        for i in 0..6 {
            defs.push(creature(i, "Atacante", 3, 3, &[]));
        }
        for i in 6..12 {
            defs.push(creature(i, "Defensor", 2, 2, &[]));
        }
        let mut game = build(defs);
        let mut attackers = Vec::new();
        for i in 0..6 {
            let a = deploy(&mut game, PlayerId::P0, CardDefId(i));
            set_attacking(&mut game, a, PlayerId::P1);
            attackers.push(a);
        }
        let mut blockers = Vec::new();
        for i in 6..12 {
            blockers.push(deploy(&mut game, PlayerId::P1, CardDefId(i)));
        }

        let options = block_options(&game, PlayerId::P1, &blockers, &attackers);
        assert_eq!(
            options.len(),
            MAX_COMBAT_OPTIONS,
            "6×6 sem evasão estoura o teto — a poda tem de entrar em ação"
        );

        let mut sorted_attackers = attackers.clone();
        sorted_attackers.sort_unstable();
        let full_spread_covers_all_six = options.iter().any(|a| match a {
            Action::Block { assignments } => {
                if assignments.len() != 6 {
                    return false;
                }
                let mut covered: Vec<ObjectId> =
                    assignments.iter().map(|(_, atk)| *atk).collect();
                covered.sort_unstable();
                covered.dedup();
                covered == sorted_attackers
            }
            _ => false,
        });
        assert!(
            full_spread_covers_all_six,
            "o espalhamento guloso completo (custo O(n²), sempre gerado) tem de sobreviver ao corte \
             mesmo quando o resto do espaço combinatório é descartado"
        );

        // O que a poda de fato descarta: nem toda combinação "bloquear
        // exatamente 3 destes 6 atacantes, um bloqueador cada, deixando os
        // outros 3 passar" está na lista — o espaço completo para K=3 de 6 é
        // C(6,3) × 3! = 120 combinações só para essa fatia, e não cabe nos 60
        // do teto ao lado de tudo o mais. Não é bug: é a poda declarada.
        let three_of_six_count = options
            .iter()
            .filter(|a| match a {
                Action::Block { assignments } => {
                    if assignments.len() != 3 {
                        return false;
                    }
                    let mut covered: Vec<ObjectId> =
                        assignments.iter().map(|(_, atk)| *atk).collect();
                    covered.sort_unstable();
                    covered.dedup();
                    covered.len() == 3
                }
                _ => false,
            })
            .count();
        assert!(
            three_of_six_count < 120,
            "a poda tem de estar cortando o espaço combinatório completo de K=3, não reproduzindo-o"
        );
    }

    #[test]
    fn ordem_de_bloqueadores_gera_permutacoes_determinsticas() {
        let a = ObjectId(1);
        let blockers = vec![ObjectId(10), ObjectId(11), ObjectId(12)];
        let first = order_options(a, &blockers);
        let second = order_options(a, &blockers);
        assert_eq!(first, second, "mesma entrada, mesma saída");
        assert_eq!(first.len(), 6, "3! permutações");
        assert!(first.len() <= MAX_ORDER_OPTIONS);
    }

    // -----------------------------------------------------------------------
    // Defeito 9 — validação de ataque/bloqueio montado por fora do cardápio
    // -----------------------------------------------------------------------

    /// A combinação real (dois atacantes espalhados em dois defensores
    /// distintos) é exatamente o tipo de jogada que o cardápio heurístico
    /// pode cortar em mesas maiores — e mesmo quando não corta, o ponto do
    /// defeito 9 é que o jogador não devia precisar que ela estivesse lá.
    #[test]
    fn ataque_valido_e_aceito_mesmo_fora_do_cardapio() {
        let mut game = build_players(vec![creature(0, "Recruta", 2, 2, &[])], 3);
        let a1 = deploy(&mut game, PlayerId::P0, CardDefId(0));
        let a2 = deploy(&mut game, PlayerId::P0, CardDefId(0));

        let montado = vec![
            (a1, Defender::Player(PlayerId::P1)),
            (a2, Defender::Player(PlayerId(2))),
        ];
        assert!(
            validate_attack_assignment(&game, PlayerId::P0, &montado).is_ok(),
            "cada atacante contra um defensor legal, sem repetição, tem de passar"
        );
    }

    #[test]
    fn ataque_com_id_inventado_e_recusado() {
        let mut game = build_players(vec![creature(0, "Recruta", 2, 2, &[])], 2);
        let a1 = deploy(&mut game, PlayerId::P0, CardDefId(0));
        let inventado = ObjectId(999_999);

        let montado = vec![
            (a1, Defender::Player(PlayerId::P1)),
            (inventado, Defender::Player(PlayerId::P1)),
        ];
        assert!(
            validate_attack_assignment(&game, PlayerId::P0, &montado).is_err(),
            "id que não existe no campo derruba o conjunto inteiro (tudo ou nada)"
        );
    }

    #[test]
    fn ataque_com_criatura_de_outro_jogador_e_recusado() {
        let mut game = build_players(vec![creature(0, "Recruta", 2, 2, &[])], 2);
        let da_defesa = deploy(&mut game, PlayerId::P1, CardDefId(0));

        let montado = vec![(da_defesa, Defender::Player(PlayerId::P1))];
        let err = validate_attack_assignment(&game, PlayerId::P0, &montado);
        assert!(
            err.is_err(),
            "criatura que o cliente não controla não é atacante elegível dele"
        );
    }

    #[test]
    fn ataque_com_criatura_virada_e_recusado() {
        let mut game = build_players(vec![creature(0, "Recruta", 2, 2, &[])], 2);
        let a1 = deploy(&mut game, PlayerId::P0, CardDefId(0));
        let Some(obj) = game.state.object_mut(a1) else {
            panic!("{a1} sumiu do campo logo após o deploy");
        };
        obj.tapped = true;

        let montado = vec![(a1, Defender::Player(PlayerId::P1))];
        assert!(
            validate_attack_assignment(&game, PlayerId::P0, &montado).is_err(),
            "CR 508.1a — criatura virada não pode ser declarada atacante"
        );
    }

    #[test]
    fn ataque_com_defensor_ilegal_e_recusado() {
        let mut game = build_players(vec![creature(0, "Recruta", 2, 2, &[])], 2);
        let a1 = deploy(&mut game, PlayerId::P0, CardDefId(0));
        // Nem oponente do próprio atacante nem planeswalker dele: um alvo que
        // `attack_targets` nunca produziria para P0.
        let montado = vec![(a1, Defender::Player(PlayerId::P0))];
        assert!(
            validate_attack_assignment(&game, PlayerId::P0, &montado).is_err(),
            "atacar o próprio controlador não é defensor legal (CR 506.2)"
        );
    }

    #[test]
    fn ataque_com_mesma_criatura_duas_vezes_e_recusado() {
        let mut game = build_players(vec![creature(0, "Recruta", 2, 2, &[])], 2);
        let a1 = deploy(&mut game, PlayerId::P0, CardDefId(0));
        let montado = vec![
            (a1, Defender::Player(PlayerId::P1)),
            (a1, Defender::Player(PlayerId::P1)),
        ];
        assert!(
            validate_attack_assignment(&game, PlayerId::P0, &montado).is_err(),
            "a mesma criatura não pode aparecer duas vezes no conjunto"
        );
    }

    #[test]
    fn bloqueio_valido_e_aceito_mesmo_fora_do_cardapio() {
        let mut game = build(vec![creature(0, "Guarda", 2, 2, &[])]);
        let attacker = deploy(&mut game, PlayerId::P0, CardDefId(0));
        let blocker = deploy(&mut game, PlayerId::P1, CardDefId(0));
        set_attacking(&mut game, attacker, PlayerId::P1);

        let montado = vec![(blocker, attacker)];
        assert!(validate_block_assignment(&game, PlayerId::P1, &montado, &[attacker]).is_ok());
    }

    #[test]
    fn bloqueio_com_id_inventado_e_recusado() {
        let mut game = build(vec![creature(0, "Guarda", 2, 2, &[])]);
        let attacker = deploy(&mut game, PlayerId::P0, CardDefId(0));
        set_attacking(&mut game, attacker, PlayerId::P1);
        let inventado = ObjectId(999_999);

        let montado = vec![(inventado, attacker)];
        assert!(validate_block_assignment(&game, PlayerId::P1, &montado, &[attacker]).is_err());
    }

    #[test]
    fn bloqueio_com_criatura_de_outro_jogador_e_recusado() {
        let mut game = build(vec![creature(0, "Guarda", 2, 2, &[])]);
        let attacker = deploy(&mut game, PlayerId::P0, CardDefId(0));
        let da_ofensa = deploy(&mut game, PlayerId::P0, CardDefId(0));
        set_attacking(&mut game, attacker, PlayerId::P1);

        let montado = vec![(da_ofensa, attacker)];
        assert!(
            validate_block_assignment(&game, PlayerId::P1, &montado, &[attacker]).is_err(),
            "criatura que P1 não controla não é bloqueador elegível dele"
        );
    }

    #[test]
    fn bloqueio_com_criatura_virada_e_recusado() {
        let mut game = build(vec![creature(0, "Guarda", 2, 2, &[])]);
        let attacker = deploy(&mut game, PlayerId::P0, CardDefId(0));
        let blocker = deploy(&mut game, PlayerId::P1, CardDefId(0));
        set_attacking(&mut game, attacker, PlayerId::P1);
        let Some(obj) = game.state.object_mut(blocker) else {
            panic!("{blocker} sumiu do campo logo após o deploy");
        };
        obj.tapped = true;

        let montado = vec![(blocker, attacker)];
        assert!(
            validate_block_assignment(&game, PlayerId::P1, &montado, &[attacker]).is_err(),
            "CR 509.1a — criatura virada não pode ser declarada bloqueadora"
        );
    }

    #[test]
    fn bloqueio_com_defensor_ilegal_e_recusado() {
        // O bloqueador existe e está pronto, mas o "atacante" apontado nunca
        // atacou ninguém: não está na lista de atacantes da requisição.
        let mut game = build(vec![creature(0, "Guarda", 2, 2, &[])]);
        let nao_atacante = deploy(&mut game, PlayerId::P0, CardDefId(0));
        let blocker = deploy(&mut game, PlayerId::P1, CardDefId(0));

        let montado = vec![(blocker, nao_atacante)];
        assert!(
            validate_block_assignment(&game, PlayerId::P1, &montado, &[]).is_err(),
            "bloquear algo que não está atacando este jogador é recusado"
        );
    }

    #[test]
    fn bloqueio_de_ameacar_com_um_so_bloqueador_e_recusado() {
        let mut game = build(vec![
            creature(0, "Bruto", 3, 3, &[Keyword::Menace]),
            creature(1, "Guarda", 2, 2, &[]),
        ]);
        let attacker = deploy(&mut game, PlayerId::P0, CardDefId(0));
        let b1 = deploy(&mut game, PlayerId::P1, CardDefId(1));
        set_attacking(&mut game, attacker, PlayerId::P1);

        let montado = vec![(b1, attacker)];
        assert!(
            validate_block_assignment(&game, PlayerId::P1, &montado, &[attacker]).is_err(),
            "CR 702.110b — Ameaçar exige dois ou mais bloqueadores, mesmo montado por fora"
        );

        let b2 = deploy(&mut game, PlayerId::P1, CardDefId(1));
        let com_dois = vec![(b1, attacker), (b2, attacker)];
        assert!(
            validate_block_assignment(&game, PlayerId::P1, &com_dois, &[attacker]).is_ok(),
            "com dois bloqueadores o mesmo conjunto passa a ser legal"
        );
    }

    #[test]
    fn bloqueio_com_mesmo_bloqueador_duas_vezes_e_recusado() {
        let mut game = build(vec![creature(0, "Guarda", 2, 2, &[])]);
        let attacker = deploy(&mut game, PlayerId::P0, CardDefId(0));
        let blocker = deploy(&mut game, PlayerId::P1, CardDefId(0));
        set_attacking(&mut game, attacker, PlayerId::P1);

        let montado = vec![(blocker, attacker), (blocker, attacker)];
        assert!(
            validate_block_assignment(&game, PlayerId::P1, &montado, &[attacker]).is_err(),
            "o mesmo bloqueador não pode aparecer duas vezes no conjunto"
        );
    }

    /// Achado (docs/partidas/mesa-1.md, achado #1): numa mesa de quatro
    /// jogadores, "Atacar com X" nunca perguntava contra quem. A reprodução
    /// registrada é exatamente este cenário — UM atacante, três oponentes
    /// vivos — então este teste fixa que `attack_options` já enumera um
    /// `Action::Attack` distinto por defensor legal (a escolha existe no
    /// nível do motor) e que cada um deles, quando aceito, ataca de fato quem
    /// o cardápio prometeu — nunca outro assento escolhido em silêncio.
    #[test]
    fn cardapio_de_ataque_com_um_atacante_oferece_cada_defensor_de_quatro_jogadores() {
        let mut game = build_players(vec![creature(0, "Peregrino", 2, 2, &[])], 4);
        let attacker = deploy(&mut game, PlayerId::P0, CardDefId(0));

        let options = attack_options(&game, PlayerId::P0, &[attacker]);
        assert_eq!(
            options.len(),
            4,
            "com um atacante e três oponentes: não atacar + um ataque por defensor"
        );
        assert!(
            options
                .iter()
                .any(|a| matches!(a, Action::Attack { assignments } if assignments.is_empty())),
            "\"não atacar\" continua sendo opção legal"
        );
        for defender in [PlayerId::P1, PlayerId(2), PlayerId(3)] {
            let esperado = Action::Attack {
                assignments: vec![(attacker, Defender::Player(defender))],
            };
            assert!(
                options.contains(&esperado),
                "o cardápio precisa oferecer \"atacar {defender}\" como opção própria, \
                 não escondida atrás de uma única opção genérica"
            );
        }

        // A regra que não se quebra: se o cardápio ofereceu "atacar P2" e o
        // jogador escolheu essa opção, o motor executa CONTRA P2 — nunca
        // contra o defensor que `ranked_defenders` prioriza por padrão (que,
        // sem esta prova, poderia ser o único que o cardápio de fato aplica).
        declare_attackers(&mut game, &[(attacker, Defender::Player(PlayerId(2)))]);
        let Some(obj) = game.state.object(attacker) else {
            panic!("{attacker} sumiu do campo durante a declaração");
        };
        assert_eq!(
            obj.combat.attacking,
            Some(Defender::Player(PlayerId(2))),
            "a ação aceita tem de resultar no ataque exatamente a quem ela anunciava"
        );
    }

    /// Espelho do teste acima: com um só defensor legal, não há o que
    /// perguntar — o cardápio não deve multiplicar a mesma jogada.
    #[test]
    fn cardapio_de_ataque_com_um_so_defensor_nao_pergunta_a_toa() {
        let mut game = build(vec![creature(0, "Peregrino", 2, 2, &[])]);
        let attacker = deploy(&mut game, PlayerId::P0, CardDefId(0));

        let options = attack_options(&game, PlayerId::P0, &[attacker]);
        assert_eq!(
            options,
            vec![
                Action::Attack {
                    assignments: Vec::new()
                },
                Action::Attack {
                    assignments: vec![(attacker, Defender::Player(PlayerId::P1))]
                },
            ],
            "com um único oponente, só existe \"não atacar\" e \"atacar o único alvo\" — \
             pergunta de uma opção só é ruído"
        );
    }
}
