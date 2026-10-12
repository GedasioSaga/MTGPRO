//! Estrutura de turno, prioridade e mudança de zona (CR 103, 117, 400.7, 500–514).
//!
//! Este módulo é o laço principal: monta o estado inicial, distribui mãos com
//! mulligan de Londres, percorre os passos do turno e roda o laço de prioridade.
//! Toda mudança de zona do motor passa por `move_object` — é o único lugar que
//! sabe emitir o par correto de eventos e aplicar CR 400.7.
use std::collections::BTreeMap;

use rand::Rng;

use super::{cast, combat, layers, sba, stack, triggers, Game, GameConfig, PlayerConfig};
use crate::action::{Action, ActionError, Request};
use crate::card::CardDatabase;
use crate::event::{GameEvent, LossReason, Step};
use crate::ids::{IdGen, ObjectId, PlayerId};
use crate::ir::StaticModRuntime;
use crate::state::{GameOutcome, GameState, LastKnown, ObjectState, PlayerState};
use crate::types::CounterKind;
use crate::view::MatchEvent;
use crate::zone::{Zone, ZoneId, ZoneKind};

/// Chave das zonas compartilhadas em `state.zones` (CR 400.1 — não têm dono).
const SHARED_ZONE_KEY: u8 = u8::MAX;
/// Teto de mulligans: com 7 a mão manida é vazia, então não há por que seguir.
const MAX_MULLIGANS: u8 = 7;
/// Trava contra laço de prioridade que não converge (gatilho que se re-cria).
const PRIORITY_GUARD: u32 = 20_000;
/// CR 514.3a permite limpezas repetidas; um deck patológico poderia não parar.
const CLEANUP_GUARD: u8 = 20;
/// Teto de combinações enumeradas para devolver cartas ao fundo.
const MAX_BOTTOM_OPTIONS: usize = 40;
/// Teto de iterações do descarte por limite de mão.
const DISCARD_GUARD: u8 = 30;

/// Passos que abrem uma fase — só neles vale emitir `PhaseBegan`.
const PHASE_STARTS: [Step; 5] = [
    Step::Untap,
    Step::PrecombatMain,
    Step::BeginCombat,
    Step::PostcombatMain,
    Step::End,
];

// ---------------------------------------------------------------------------
// Montagem
// ---------------------------------------------------------------------------

/// Estado inicial: zonas vazias, bibliotecas populadas, turno 1 no passo de
/// desvirar. Não embaralha nem compra — isso é responsabilidade de `Game::new`.
pub fn initial_state(
    db: &CardDatabase,
    players: &[PlayerConfig],
    config: &GameConfig,
) -> Result<GameState, ActionError> {
    if players.len() < 2 {
        return Err(ActionError::Illegal(
            "uma partida exige ao menos dois jogadores".to_string(),
        ));
    }
    if players.len() >= SHARED_ZONE_KEY as usize {
        return Err(ActionError::Illegal(
            "número de jogadores acima do suportado".to_string(),
        ));
    }

    let mut zones: BTreeMap<(ZoneKind, u8), Zone> = BTreeMap::new();
    for kind in [ZoneKind::Battlefield, ZoneKind::Stack, ZoneKind::Exile] {
        zones.insert((kind, SHARED_ZONE_KEY), Zone::new(kind));
    }

    let mut player_states: Vec<PlayerState> = Vec::with_capacity(players.len());
    let mut objects: Vec<ObjectState> = Vec::new();
    let mut id_gen = IdGen::default();

    for (index, cfg) in players.iter().enumerate() {
        let pid = PlayerId(index as u8);
        for kind in [
            ZoneKind::Library,
            ZoneKind::Hand,
            ZoneKind::Graveyard,
            ZoneKind::Command,
        ] {
            zones.insert((kind, pid.0), Zone::new(kind));
        }
        player_states.push(PlayerState::new(pid, cfg.name.clone(), config.starting_life));

        if cfg.deck.is_empty() {
            return Err(ActionError::Illegal(format!(
                "deck de {} está vazio",
                cfg.name
            )));
        }
        for card in &cfg.deck {
            if db.get(*card).is_none() {
                return Err(ActionError::Illegal(format!(
                    "{card} não existe no catálogo carregado"
                )));
            }
            let id = id_gen.next_object();
            // Índice em `objects` coincide com `ObjectId.0` porque o gerador é
            // monotônico e começa em zero — `GameState::object` conta com isso.
            objects.push(ObjectState::new(id, *card, pid, ZoneId::library(pid), 0));
            if let Some(library) = zones.get_mut(&(ZoneKind::Library, pid.0)) {
                library.push_bottom(id);
            }
        }
    }

    let active = PlayerId(0);
    Ok(GameState {
        players: player_states,
        objects,
        zones,
        stack: Vec::new(),
        continuous: Vec::new(),
        turn: 1,
        active_player: active,
        priority_player: active,
        step: Step::Untap,
        consecutive_passes: 0,
        extra_turns: Vec::new(),
        extra_combats: 0,
        first_strike_done: false,
        outcome: GameOutcome::Ongoing,
        pending: Request::Priority { player: active },
        id_gen,
        timestamp: 0,
        next_effect_id: 0,
        event_queue: Vec::new(),
        pending_triggers: Vec::new(),
        last_known: BTreeMap::new(),
        log: Vec::new(),
    })
}

/// Embaralha todas as bibliotecas. Determinístico: mesma semente, mesma ordem.
pub fn shuffle_all_libraries(game: &mut Game) {
    let ids: Vec<PlayerId> = game.state.players.iter().map(|p| p.id).collect();
    for player in ids {
        shuffle_library(game, player);
    }
}

/// Fisher-Yates sobre `game.rng`. Único ponto de aleatoriedade de biblioteca.
pub fn shuffle_library(game: &mut Game, player: PlayerId) {
    let key = (ZoneKind::Library, player.0);
    let mut cards = match game.state.zones.get(&key) {
        Some(zone) => zone.objects.clone(),
        None => return,
    };
    for i in (1..cards.len()).rev() {
        let j = game.rng.gen_range(0..=i);
        cards.swap(i, j);
    }
    if let Some(zone) = game.state.zones.get_mut(&key) {
        zone.objects = cards;
    }
}

// ---------------------------------------------------------------------------
// Mãos iniciais — mulligan de Londres (CR 103.5)
// ---------------------------------------------------------------------------

/// Distribui a mão inicial de cada jogador. Londres: sempre compra a mão cheia
/// e, ao manter com N mulligans, devolve N cartas ao fundo da biblioteca.
pub fn opening_hands(game: &mut Game) {
    let hand_size = game.config.starting_hand_size;
    let players: Vec<PlayerId> = game.state.players.iter().map(|p| p.id).collect();

    for player in players {
        let mut mulligans = 0u8;
        loop {
            deal_hand(game, player, hand_size);
            if !game.config.allow_mulligan || mulligans >= MAX_MULLIGANS {
                break;
            }
            let action = game.ask(Request::Mulligan {
                player,
                mulligans_taken: mulligans,
            });
            if !matches!(action, Action::Mulligan) {
                break;
            }
            return_hand_to_library(game, player);
            shuffle_library(game, player);
            mulligans = mulligans.saturating_add(1);
            game.state.player_mut(player).mulligans_taken = mulligans;
            let name = game.state.player(player).name.clone();
            game.state
                .push_log(format!("{name} toma mulligan #{mulligans}"), Some(player));
        }
        if mulligans > 0 {
            bottom_after_mulligan(game, player, mulligans);
        }
    }
}

/// Compra a mão inicial sem emitir evento de compra: no início do jogo não há
/// permanente em campo, então nenhum gatilho poderia observá-la.
fn deal_hand(game: &mut Game, player: PlayerId, count: usize) {
    for _ in 0..count {
        let top = zone_objects(game, ZoneId::library(player))
            .first()
            .copied();
        let Some(card) = top else {
            game.state
                .push_log("biblioteca acabou ao distribuir a mão inicial", Some(player));
            return;
        };
        move_object(game, card, ZoneId::hand(player));
    }
}

fn return_hand_to_library(game: &mut Game, player: PlayerId) {
    for card in zone_objects(game, ZoneId::hand(player)) {
        move_object(game, card, ZoneId::library(player));
    }
}

fn bottom_after_mulligan(game: &mut Game, player: PlayerId, mulligans: u8) {
    let hand_len = zone_objects(game, ZoneId::hand(player)).len();
    let count = (mulligans as usize).min(hand_len);
    if count == 0 {
        return;
    }
    let action = game.ask(Request::BottomCards {
        player,
        count: count as u8,
    });
    let mut chosen = match action {
        Action::PutOnBottom { objects } => objects,
        _ => Vec::new(),
    };
    if chosen.is_empty() {
        chosen = zone_objects(game, ZoneId::hand(player))
            .into_iter()
            .take(count)
            .collect();
    }
    for card in chosen.into_iter().take(count) {
        if zone_objects(game, ZoneId::hand(player)).contains(&card) {
            move_object(game, card, ZoneId::library(player));
        }
    }
    let name = game.state.player(player).name.clone();
    game.state.push_log(
        format!("{name} devolve {count} carta(s) ao fundo da biblioteca"),
        Some(player),
    );
}

/// Combinações de `count` cartas da mão. Enumerar todas explode em mão grande,
/// então há teto — o agente ainda recebe variedade suficiente para decidir.
pub fn bottom_card_options(game: &Game, player: PlayerId, count: u8) -> Vec<Action> {
    let hand = zone_objects(game, ZoneId::hand(player));
    let k = (count as usize).min(hand.len());
    if k == 0 {
        return vec![Action::PutOnBottom { objects: Vec::new() }];
    }
    let mut out: Vec<Vec<ObjectId>> = Vec::new();
    combinations(&hand, k, &mut Vec::new(), 0, &mut out, MAX_BOTTOM_OPTIONS);
    if out.is_empty() {
        out.push(hand.into_iter().take(k).collect());
    }
    out.into_iter()
        .map(|objects| Action::PutOnBottom { objects })
        .collect()
}

fn combinations(
    pool: &[ObjectId],
    k: usize,
    current: &mut Vec<ObjectId>,
    start: usize,
    out: &mut Vec<Vec<ObjectId>>,
    cap: usize,
) {
    if out.len() >= cap {
        return;
    }
    if current.len() == k {
        out.push(current.clone());
        return;
    }
    for i in start..pool.len() {
        if pool.len() - i < k - current.len() {
            break;
        }
        current.push(pool[i]);
        combinations(pool, k, current, i + 1, out, cap);
        current.pop();
        if out.len() >= cap {
            return;
        }
    }
}

// ---------------------------------------------------------------------------
// Laço principal
// ---------------------------------------------------------------------------

/// Joga a partida até haver resultado, empate por limite, ou trava de segurança.
pub fn run_game(game: &mut Game) {
    game.state.push_log("partida iniciada", None);
    while !game.state.is_over() {
        // Trava de simulação: empate em vez de laço infinito.
        if game.state.turn > game.config.max_turns {
            force_draw(game, "limite de turnos atingido");
            break;
        }
        run_turn(game);
        if game.state.is_over() {
            break;
        }
        advance_turn(game);
    }
    finish_game(game);
}

fn run_turn(game: &mut Game) {
    begin_turn(game);
    for step in Step::SEQUENCE {
        if turn_interrupted(game) {
            return;
        }
        match step {
            // A fase de combate roda em bloco próprio porque pode repetir.
            Step::BeginCombat => run_combat_phase(game),
            s if s.is_combat() => {}
            Step::Cleanup => cleanup_step(game),
            s => run_step(game, s),
        }
    }
}

fn begin_turn(game: &mut Game) {
    let active = game.state.active_player;
    let turn = game.state.turn;
    // O turno começa no passo de desvirar (CR 500.1) — e o passo precisa valer
    // ANTES do log e dos eventos abaixo, porque `push_log` carimba a entrada
    // com `state.step` do instante da chamada.
    //
    // Sem isto o passo ainda era o `Cleanup` do turno ANTERIOR, e toda virada
    // de turno saía no log como "T6 Cleanup: turno 6 — Fulano". O turno 1
    // escapava por acidente: o estado nasce em `Untap`, então só ele acertava.
    // Achado JOGANDO em 30/08/2026, lendo o log da própria partida.
    game.state.step = Step::Untap;
    for player in game.state.players.iter_mut() {
        player.reset_turn_counters();
    }
    game.state.extra_combats = 0;
    game.state.first_strike_done = false;
    game.state.emit(GameEvent::TurnBegan {
        player: active,
        turn,
    });
    game.push_event(MatchEvent::TurnStart {
        turn,
        player: active,
    });
    let name = game.state.player(active).name.clone();
    game.state
        .push_log(format!("turno {turn} — {name}"), Some(active));
}

fn advance_turn(game: &mut Game) {
    let ended = game.state.active_player;
    game.state.emit(GameEvent::TurnEnded { player: ended });
    // CR 500.7 — turno extra criado por último é o tomado primeiro.
    let candidate = match game.state.extra_turns.pop() {
        Some(player) => player,
        None => game.state.next_player(ended),
    };
    let next = next_alive(&game.state, candidate).unwrap_or(candidate);
    game.state.active_player = next;
    game.state.turn = game.state.turn.saturating_add(1);
}

fn run_step(game: &mut Game, step: Step) {
    enter_step(game, step);
    step_turn_based_actions(game, step);
    // Gatilhos de começo de passo esperam a próxima prioridade para ir à pilha.
    triggers::fire_step_triggers(game);
    if !step.skips_priority() {
        give_priority(game);
    }
    leave_step(game, step);
}

fn enter_step(game: &mut Game, step: Step) {
    game.state.step = step;
    game.state.consecutive_passes = 0;
    if PHASE_STARTS.contains(&step) {
        game.state.emit(GameEvent::PhaseBegan { phase: step.phase() });
    }
    game.state.emit(GameEvent::StepBegan { step });
    game.push_event(MatchEvent::StepChange {
        step,
        label: step.label().to_string(),
    });
}

fn leave_step(game: &mut Game, step: Step) {
    // CR 511.3 — o combate termina junto com o passo de fim de combate.
    if step == Step::EndCombat {
        combat::end_combat(game);
    }
    empty_mana_pools(game);
    game.state.emit(GameEvent::StepEnded { step });
}

/// Ações baseadas em turno (CR 117.3a): acontecem automaticamente ao começar o
/// passo, antes de qualquer jogador receber prioridade, e não usam a pilha.
fn step_turn_based_actions(game: &mut Game, step: Step) {
    match step {
        Step::Untap => untap_step(game),
        Step::Draw => draw_step(game),
        Step::DeclareAttackers => declare_attackers_step(game),
        Step::DeclareBlockers => declare_blockers_step(game),
        Step::FirstStrikeDamage => combat::combat_damage_step(game, true),
        Step::CombatDamage => combat::combat_damage_step(game, false),
        _ => {}
    }
}

fn run_combat_phase(game: &mut Game) {
    loop {
        game.state.first_strike_done = false;
        run_step(game, Step::BeginCombat);
        if turn_interrupted(game) {
            return;
        }
        run_step(game, Step::DeclareAttackers);
        if turn_interrupted(game) {
            return;
        }
        // CR 508.1d — sem atacantes declarados, bloqueio e dano são pulados.
        if has_attackers(game) {
            run_step(game, Step::DeclareBlockers);
            if turn_interrupted(game) {
                return;
            }
            if combat::has_first_strike_creatures(game) {
                run_step(game, Step::FirstStrikeDamage);
                game.state.first_strike_done = true;
                if turn_interrupted(game) {
                    return;
                }
            }
            run_step(game, Step::CombatDamage);
            if turn_interrupted(game) {
                return;
            }
        }
        run_step(game, Step::EndCombat);
        // CR 506.5 — fase de combate adicional repete o bloco inteiro.
        if turn_interrupted(game) || game.state.extra_combats == 0 {
            return;
        }
        game.state.extra_combats -= 1;
        let active = game.state.active_player;
        game.state.push_log("fase de combate adicional", Some(active));
    }
}

fn has_attackers(game: &Game) -> bool {
    game.state.permanents().any(|o| o.combat.is_attacking())
}

// ---------------------------------------------------------------------------
// Passos com ação própria
// ---------------------------------------------------------------------------

/// CR 502 — desvirar. Sem prioridade, sem pilha.
fn untap_step(game: &mut Game) {
    let active = game.state.active_player;
    let controlled: Vec<ObjectId> = game
        .state
        .permanents_controlled_by(active)
        .map(|o| o.id)
        .collect();

    // CR 302.6 — o enjoo de invocação some no começo do turno do controlador.
    for id in &controlled {
        if let Some(obj) = game.state.object_mut(*id) {
            obj.summoning_sick = false;
        }
    }
    for id in controlled {
        untap_permanent(game, id);
    }
}

fn untap_permanent(game: &mut Game, id: ObjectId) {
    let does_not_untap = layers::characteristics(game, id).is_some_and(|c| c.does_not_untap);
    let mut untapped = false;
    let mut stun_removed = false;

    if let Some(obj) = game.state.object_mut(id) {
        if !obj.tapped {
            return;
        }
        if obj.counter(&CounterKind::Stun) > 0 {
            // CR 701.42a — marcador de atordoamento é gasto no lugar do desvirar.
            obj.add_counter(CounterKind::Stun, -1);
            stun_removed = true;
        } else if obj.frozen {
            // Efeito de congelamento se esgota ao pular um passo de desvirar.
            obj.frozen = false;
        } else if !does_not_untap {
            obj.tapped = false;
            untapped = true;
        }
    }

    if stun_removed {
        game.state.emit(GameEvent::CountersRemoved {
            object: id,
            kind: CounterKind::Stun,
            amount: 1,
        });
        game.push_event(MatchEvent::CountersChanged {
            card: id,
            kind: "Stun".to_string(),
            delta: -1,
        });
    }
    if untapped {
        game.state.emit(GameEvent::Untapped { object: id });
        game.push_event(MatchEvent::Untapped { card: id });
    }
}

/// CR 504.1 — o jogador ativo compra. CR 103.7a: quem começa pula a primeira.
fn draw_step(game: &mut Game) {
    let active = game.state.active_player;
    if game.state.turn == 1 {
        game.state
            .push_log("jogador inicial não compra no primeiro turno", Some(active));
        return;
    }
    draw_card(game, active);
}

/// CR 508 — declaração de atacantes é ação baseada em turno do jogador ativo.
fn declare_attackers_step(game: &mut Game) {
    let active = game.state.active_player;
    let eligible = combat::eligible_attackers(game, active);
    if eligible.is_empty() {
        return;
    }
    let action = game.ask(Request::DeclareAttackers {
        player: active,
        eligible,
    });
    if let Action::Attack { assignments } = action {
        if !assignments.is_empty() {
            combat::declare_attackers(game, &assignments);
        }
    }
}

/// CR 509 — cada jogador defensor declara bloqueadores; depois o atacante
/// ordena os bloqueadores de cada criatura bloqueada por duas ou mais.
fn declare_blockers_step(game: &mut Game) {
    let attackers: Vec<ObjectId> = game
        .state
        .permanents()
        .filter(|o| o.combat.is_attacking())
        .map(|o| o.id)
        .collect();
    if attackers.is_empty() {
        return;
    }
    // CR 509.1 / CR 101.4 — cada jogador visado por ao menos um atacante declara
    // seus bloqueadores, em ordem APNAP. Com três ou quatro jogadores há mais de
    // um defensor no mesmo combate, e a ordem em que eles decidem é regra, não
    // detalhe: quem declara antes é informação para quem declara depois.
    let defenders = combat::blocking_defenders(game, &attackers);

    for defender in defenders {
        let eligible = combat::eligible_blockers(game, defender);
        if eligible.is_empty() {
            continue;
        }
        let action = game.ask(Request::DeclareBlockers {
            player: defender,
            eligible,
            attackers: attackers.clone(),
        });
        if let Action::Block { assignments } = action {
            if !assignments.is_empty() {
                combat::declare_blockers(game, &assignments);
            }
        }
    }
    order_multiple_blockers(game, &attackers);
}

/// CR 509.2 — a ordem de dano entre bloqueadores é escolha do atacante.
fn order_multiple_blockers(game: &mut Game, attackers: &[ObjectId]) {
    for attacker in attackers {
        let (blockers, controller) = match game.state.object(*attacker) {
            Some(o) if o.combat.blocked_by.len() > 1 => (o.combat.blocked_by.clone(), o.controller),
            _ => continue,
        };
        let action = game.ask(Request::OrderBlockers {
            player: controller,
            attacker: *attacker,
            blockers: blockers.clone(),
        });
        let Action::OrderBlockers { attacker: which, order } = action else {
            continue;
        };
        let same_set = which == *attacker
            && order.len() == blockers.len()
            && order.iter().all(|b| blockers.contains(b));
        if !same_set {
            continue;
        }
        if let Some(obj) = game.state.object_mut(*attacker) {
            obj.combat.blocked_by = order;
        }
    }
}

/// CR 514 — limpeza. Descarte até o limite de mão, dano some, efeitos de fim de
/// turno expiram. Se algo dispara ou uma SBA se aplica, os jogadores recebem
/// prioridade e outra limpeza acontece (CR 514.3a).
fn cleanup_step(game: &mut Game) {
    let mut rounds = 0u8;
    loop {
        rounds = rounds.saturating_add(1);
        if rounds > CLEANUP_GUARD {
            force_draw(game, "passo de limpeza não estabilizou");
            return;
        }
        enter_step(game, Step::Cleanup);
        discard_to_hand_size(game);
        clear_damage_and_expiring_effects(game);
        triggers::fire_step_triggers(game);

        let sba_applied = sba::check(game);
        triggers::collect(game);
        let needs_priority = sba_applied || !game.state.pending_triggers.is_empty();

        if !needs_priority || turn_interrupted(game) {
            leave_step(game, Step::Cleanup);
            return;
        }
        give_priority(game);
        leave_step(game, Step::Cleanup);
        if turn_interrupted(game) {
            return;
        }
    }
}

fn discard_to_hand_size(game: &mut Game) {
    let active = game.state.active_player;
    let max = game.state.player(active).max_hand_size;
    let mut rounds = 0u8;
    loop {
        rounds = rounds.saturating_add(1);
        if rounds > DISCARD_GUARD {
            return;
        }
        let hand = zone_objects(game, ZoneId::hand(active));
        if hand.len() <= max {
            return;
        }
        let excess = (hand.len() - max).min(u8::MAX as usize);
        let action = game.ask(Request::SelectObjects {
            player: active,
            prompt: format!("Descarte {excess} carta(s): limite de mão"),
            candidates: hand.clone(),
            min: excess as u8,
            max: excess as u8,
        });
        let mut chosen = match action {
            Action::SelectObjects { objects } => objects,
            _ => Vec::new(),
        };
        if chosen.is_empty() {
            chosen = hand.into_iter().take(excess).collect();
        }
        for card in chosen.into_iter().take(excess) {
            discard_card(game, active, card);
        }
    }
}

/// CR 514.2 — dano marcado some e efeitos "até o fim do turno" terminam,
/// tudo simultaneamente e sem usar a pilha.
fn clear_damage_and_expiring_effects(game: &mut Game) {
    for obj in game.state.objects.iter_mut() {
        obj.damage = 0;
        obj.deathtouch_damage = false;
        obj.regeneration_shields = 0;
    }
    layers::expire_continuous_effects(game);
}

// ---------------------------------------------------------------------------
// Prioridade (CR 117)
// ---------------------------------------------------------------------------

/// Laço de prioridade do passo corrente. Sai quando **todos** os jogadores
/// ainda na partida passam em sequência com a pilha vazia — com dois, três ou
/// quatro, o critério é o mesmo: `consecutive_passes == alive` (CR 117.4).
/// Com pilha cheia, resolve o topo e recomeça a rodada (CR 117.3b).
pub fn give_priority(game: &mut Game) {
    let mut guard = 0u32;
    game.state.priority_player = game.state.active_player;
    game.state.consecutive_passes = 0;

    loop {
        guard += 1;
        if guard > PRIORITY_GUARD {
            force_draw(game, "laço de prioridade não terminou");
            break;
        }

        // CR 117.5 — antes de qualquer jogador receber prioridade: SBA, depois
        // gatilhos esperando vão para a pilha.
        let sba_applied = sba::check_until_stable(game);
        if game.state.is_over() {
            break;
        }
        triggers::collect(game);
        let triggers_placed = stack::put_triggers_on_stack(game);
        if game.state.is_over() {
            break;
        }
        // CR 800.4 — o jogador ativo deixou a partida: o turno dele acaba na
        // hora, e com ele este passo.
        if active_player_left(&game.state) {
            break;
        }

        // CR 117.4 — "passar em sequência" quer dizer sem nada acontecer no
        // meio. SBA aplicada ou gatilho novo na pilha muda o estado, então a
        // rodada recomeça: com quatro jogadores, quem já tinha passado antes do
        // gatilho existir seria pulado sem isto.
        if sba_applied || triggers_placed {
            game.state.consecutive_passes = 0;
        }

        let alive = alive_count(&game.state);
        if alive <= 1 {
            break;
        }
        let Some(player) = next_alive(&game.state, game.state.priority_player) else {
            break;
        };
        game.state.priority_player = player;

        let action = game.ask(Request::Priority { player });
        if game.state.is_over() {
            break;
        }

        match action {
            Action::PassPriority => {
                game.state.consecutive_passes = game.state.consecutive_passes.saturating_add(1);
                if (game.state.consecutive_passes as usize) < alive {
                    game.state.priority_player = game.state.next_player(player);
                    continue;
                }
                game.state.consecutive_passes = 0;
                // CR 117.4 — todos passaram com pilha vazia: o passo termina.
                if game.state.stack.is_empty() {
                    break;
                }
                stack::resolve_top(game);
                // CR 117.3b — depois de resolver, o jogador ativo recebe prioridade.
                game.state.priority_player = game.state.active_player;
            }
            Action::Concede => {
                lose_game(game, player, LossReason::Concede);
                // Desistir é uma ação: a sequência de passes recomeça.
                game.state.consecutive_passes = 0;
            }
            Action::OfferDraw => {
                // CR 104.4a — precisa de unanimidade entre quem ainda está na
                // mesa. `resolver_oferta_de_empate` já exclui `player` (é
                // quem propôs, não quem responde) e para no primeiro "não".
                if game.resolver_oferta_de_empate(player) {
                    force_draw(game, "empate acordado");
                } else {
                    game.state
                        .push_log("oferta de empate recusada".to_string(), Some(player));
                }
                // Propor é uma ação, aceita ou não: a sequência de passes
                // recomeça e a prioridade continua com quem ofereceu — mesmo
                // tratamento do braço de `Concede` acima.
                game.state.consecutive_passes = 0;
            }
            other => {
                if let Err(err) = cast::execute(game, player, other) {
                    game.state
                        .push_log(format!("ação rejeitada: {err}"), Some(player));
                }
                // CR 117.3c — quem agiu recebe prioridade de novo.
                game.state.consecutive_passes = 0;
                game.state.priority_player = player;
            }
        }
    }

    empty_mana_pools(game);
}

/// CR 500.4 — o pool de mana esvazia no fim de cada passo e fase.
fn empty_mana_pools(game: &mut Game) {
    for player in game.state.players.iter_mut() {
        player.mana_pool.clear();
    }
}

pub(crate) fn alive_count(state: &GameState) -> usize {
    state.players.iter().filter(|p| !p.has_lost).count()
}

/// CR 800.4 — o jogador ativo deixou a partida no meio do próprio turno.
fn active_player_left(state: &GameState) -> bool {
    state
        .players
        .get(state.active_player.index())
        .is_none_or(|p| p.has_lost)
}

/// Motivo para abandonar o turno em andamento: a partida acabou, ou o jogador
/// ativo saiu e o turno dele termina imediatamente (CR 800.4).
fn turn_interrupted(game: &Game) -> bool {
    game.state.is_over() || active_player_left(&game.state)
}

/// CR 800.4d — quem deixou a partida sai da ordem de turno. A partir de
/// `from` (inclusive), o primeiro jogador que ainda está na partida.
///
/// `pub(crate)` porque `layers::expire_continuous_effects` precisa do
/// **mesmo** sucessor que `advance_turn` usa: se os dois discordarem, um
/// efeito "até o seu próximo turno" do jogador que herdou a vez nunca
/// expira. Num duelo os dois coincidem sempre (quem perde encerra a
/// partida), então a divergência só aparece de três jogadores para cima.
pub(crate) fn next_alive(state: &GameState, from: PlayerId) -> Option<PlayerId> {
    let total = state.players.len();
    let mut current = from;
    for _ in 0..total {
        match state.players.get(current.index()) {
            Some(p) if !p.has_lost => return Some(current),
            _ => current = state.next_player(current),
        }
    }
    None
}

// ---------------------------------------------------------------------------
// Mudança de zona (CR 400.7)
// ---------------------------------------------------------------------------

fn zone_key(zone: ZoneId) -> (ZoneKind, u8) {
    (zone.kind, zone.owner.map_or(SHARED_ZONE_KEY, |p| p.0))
}

/// Conteúdo de uma zona, sem risco de pânico se a chave não existir.
pub fn zone_objects(game: &Game, zone: ZoneId) -> Vec<ObjectId> {
    game.state
        .zones
        .get(&zone_key(zone))
        .map(|z| z.objects.clone())
        .unwrap_or_default()
}

/// Move um objeto de zona. Ponto único: só aqui o motor aplica CR 400.7 e emite
/// o par de eventos correto. Destinos ordenados recebem a carta no topo, exceto
/// biblioteca — para o topo da biblioteca use `move_object_top`.
pub fn move_object(game: &mut Game, obj: ObjectId, to: ZoneId) {
    move_object_inner(game, obj, to, false, false);
}

/// Igual a `move_object`, mas força a posição de topo (topo da biblioteca).
pub fn move_object_top(game: &mut Game, obj: ObjectId, to: ZoneId) {
    move_object_inner(game, obj, to, true, false);
}

/// "Coloque-o no campo de batalha virado" (CR 614.12).
///
/// Existe separada de `move_object` porque virar depois de entrar é outra
/// coisa: o permanente teria passado desvirado por um instante que a regra diz
/// não existir, e todo gatilho de entrada — e a SBA — leriam esse instante. O
/// estado virado é semeado no evento de entrada, antes de qualquer emissão.
pub fn move_onto_battlefield_tapped(game: &mut Game, obj: ObjectId) {
    move_object_inner(game, obj, ZoneId::BATTLEFIELD, false, true);
}

fn move_object_inner(
    game: &mut Game,
    obj: ObjectId,
    to: ZoneId,
    force_top: bool,
    enters_tapped: bool,
) {
    // CR 614 — o destino pode ser reescrito antes de a mudança de zona
    // acontecer: `WouldDieReplace` (CR 614.1c) e o resgate do comandante
    // (CR 903.9) disputam o mesmo evento. `replacement::zone_change` é o dono
    // único dessa disputa e da ordem entre as duas; aqui só chega o destino
    // final. Roda como primeira coisa, com o objeto ainda na zona de origem,
    // porque é isso que os seletores das habilidades leem.
    let planned = super::replacement::zone_change(game, obj, to);
    let to = planned.to;

    let Some(snapshot) = game.state.object(obj) else {
        game.state
            .push_log(format!("{obj} não existe: mudança de zona ignorada"), None);
        return;
    };
    let from = snapshot.zone;
    let owner = snapshot.owner;
    let controller = snapshot.controller;
    let is_token = snapshot.is_token;

    // CR 603.6d — o retrato tem que sair daqui, antes de `detach_all` soltar as
    // auras e de `reset_for_zone_change` zerar marcador, dano e combate. Depois
    // deste ponto a informação já não existe em lugar nenhum.
    if from.kind == ZoneKind::Battlefield {
        capture_last_known(game, obj, from);
    }
    // CR 702.34a — a mágica lançada por flashback é exilada em vez de voltar ao
    // cemitério, e `stack::spell_destination` precisa saber de onde ela veio.
    // O registro é estreito de propósito: só carta COM flashback indo do
    // cemitério para a pilha. Qualquer coisa mais larga sobrescreveria o
    // retrato de saída do campo, que é o que CR 603.6d usa.
    if from.kind == ZoneKind::Graveyard
        && to.kind == ZoneKind::Stack
        && super::derived::has_flashback(&game.abilities_of(obj))
    {
        capture_last_known(game, obj, from);
    }
    // ...e é apagado assim que a mágica deixa a pilha, tenha ela resolvido,
    // sido anulada ou tido o lançamento revertido por custo impagável
    // (CR 601.2h). Marca esquecida é pior que marca ausente: a mesma carta,
    // devolvida à mão dez turnos depois, seria exilada por um lançamento que
    // nunca aconteceu.
    if from.kind == ZoneKind::Stack
        && game
            .state
            .last_known
            .get(&obj)
            .is_some_and(|l| l.zone.kind == ZoneKind::Graveyard)
    {
        game.state.last_known.remove(&obj);
    }

    detach_all(game, obj);

    let turn = game.state.turn;
    let timestamp = game.state.next_timestamp();

    if let Some(zone) = game.state.zones.get_mut(&zone_key(from)) {
        zone.remove(obj);
    }
    if let Some(object) = game.state.object_mut(obj) {
        // CR 400.7 — objeto novo: nada do estado anterior sobrevive.
        object.reset_for_zone_change(to, turn, timestamp);
        // CR 108.4 — fora do campo e da pilha, o dono volta a controlar.
        if !matches!(to.kind, ZoneKind::Battlefield | ZoneKind::Stack) {
            object.controller = owner;
        }
    }

    // CR 111.7 — ficha que deixa o campo deixa de existir; some sem entrar em
    // zona alguma, mas os eventos de saída ainda acontecem.
    let ceases_to_exist = is_token && from.kind == ZoneKind::Battlefield;
    if !ceases_to_exist {
        match game.state.zones.get_mut(&zone_key(to)) {
            Some(zone) => {
                let top = force_top
                    || matches!(to.kind, ZoneKind::Stack | ZoneKind::Graveyard);
                if top {
                    zone.push_top(obj);
                } else {
                    zone.push_bottom(obj);
                }
            }
            None => {
                game.state
                    .push_log(format!("zona destino inexistente para {obj}"), Some(owner));
            }
        }
    }

    // CR 614.1c — a substituição da entrada acontece aqui: depois de
    // `reset_for_zone_change` desvirar e limpar marcadores (CR 400.7) e de o
    // objeto já estar na lista da zona, e antes de qualquer evento ser emitido.
    // O permanente que entra virado nunca "virou", então nada pode observar a
    // versão não substituída do evento.
    let entry = if to.kind == ZoneKind::Battlefield && !ceases_to_exist {
        Some(super::replacement::entering_battlefield(game, obj, enters_tapped))
    } else {
        None
    };

    game.state.emit(GameEvent::ObjectMoved { object: obj, from, to });
    if from.kind == ZoneKind::Battlefield {
        game.state.emit(GameEvent::LeftBattlefield { object: obj, to });
        // CR 700.4 lido do evento **já substituído**: "morrer" é ir do campo
        // para o cemitério. Uma substituição que trocou o cemitério pelo exílio
        // ou pela zona de comando fez o permanente não morrer, e nenhum gatilho
        // de morte pode ver o contrário (CR 614.1) — é exatamente esta linha
        // que separa "foi para outro lugar" de "morreu".
        if planned.is_death() {
            game.state.emit(GameEvent::Died { object: obj, controller });
            game.push_event(MatchEvent::Died { card: obj });
        }
    }
    if to.kind == ZoneKind::Battlefield {
        game.state
            .emit(GameEvent::EnteredBattlefield { object: obj, controller });
    }
    if to.kind == ZoneKind::Exile {
        game.state.emit(GameEvent::Exiled { object: obj });
        game.push_event(MatchEvent::Exiled { card: obj });
    }

    game.push_event(MatchEvent::CardMoved {
        card: obj,
        from: from.kind,
        to: to.kind,
        owner,
        reveal: !to.kind.is_hidden(),
    });

    // Último passo de propósito: a substituição de entrada pode trazer um efeito
    // acompanhante (CR 614), e ele só pode rodar com a mudança de zona já
    // fechada — se ele mover o permanente de novo, o que ele move é um objeto
    // consistente, não um a meio caminho.
    if let Some(entry) = entry {
        super::replacement::run_entry_effects(game, &entry);
    }
    // Mesma razão para o acompanhante da substituição de morte: ele só pode
    // rodar com a mudança de zona fechada.
    super::replacement::run_zone_change_effects(game, &planned);
}

/// Grava a informação conhecida por último do objeto (CR 603.6d).
///
/// Só é chamada em saída do campo de batalha: é o único lugar onde o objeto
/// perde características que um gatilho ainda pode querer ler. Uma entrada por
/// objeto — a saída mais recente sobrescreve a anterior, então o mapa nunca
/// passa de `objects.len()`, e quem lê confere a zona antes de acreditar.
fn capture_last_known(game: &mut Game, obj: ObjectId, from: ZoneId) {
    let Some(state) = game.state.object(obj) else { return };
    let owner = state.owner;
    let counters = state.counters.clone();
    let tapped = state.tapped;
    let damage = state.damage;
    let is_token = state.is_token;
    let summoning_sick = state.summoning_sick;
    let combat = state.combat.clone();

    // Passa pelas camadas: anthem, equipamento e mudança de tipo valiam no
    // instante do evento e fazem parte do que foi conhecido por último.
    let Some(ch) = layers::characteristics(game, obj) else { return };

    game.state.last_known.insert(
        obj,
        LastKnown {
            object: obj,
            zone: from,
            name: ch.name,
            power: ch.power,
            toughness: ch.toughness,
            mana_value: ch.mana_value,
            type_line: ch.type_line,
            colors: ch.colors,
            keywords: ch.keywords,
            counters,
            controller: ch.controller,
            owner,
            tapped,
            damage,
            is_token,
            summoning_sick,
            combat,
        },
    );
}

/// Solta auras/equipamentos ligados ao objeto e o solta do que ele equipava —
/// referência pendurada é o jeito mais fácil de corromper o campo de batalha.
fn detach_all(game: &mut Game, obj: ObjectId) {
    let (host, attachments) = match game.state.object(obj) {
        Some(o) => (o.attached_to, o.attachments.clone()),
        None => return,
    };
    if let Some(h) = host {
        if let Some(host_obj) = game.state.object_mut(h) {
            host_obj.attachments.retain(|x| *x != obj);
        }
        game.state
            .emit(GameEvent::Unattached { equipment: obj, from: h });
    }
    for attached in attachments {
        if let Some(a) = game.state.object_mut(attached) {
            a.attached_to = None;
        }
        game.state.emit(GameEvent::Unattached {
            equipment: attached,
            from: obj,
        });
    }
}

// ---------------------------------------------------------------------------
// Cartas
// ---------------------------------------------------------------------------

/// O que aconteceu com um evento de compra.
///
/// Existe porque "não veio carta para a mão" tem **dois** motivos que se
/// comportam de forma oposta, e um `Option` os confunde: a compra substituída
/// (CR 614.1b) é um evento normal e a sequência continua, enquanto a biblioteca
/// vazia (CR 704.5b) interrompe e mata. `Effect::DrawCards { count: 3 }` com
/// uma substituição em campo tem de substituir as três compras, não parar na
/// primeira.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DrawOutcome {
    /// A carta foi para a mão.
    Drew(ObjectId),
    /// CR 614.1b — o evento foi substituído: nada foi comprado, e o efeito que
    /// entrou no lugar já rodou.
    Replaced,
    /// CR 704.5b — tentativa de compra em biblioteca vazia, já marcada no
    /// jogador. A derrota é da SBA, não daqui.
    EmptyLibrary,
}

/// Compra uma carta. Biblioteca vazia não derrota na hora: marca o jogador e
/// deixa a SBA aplicar (CR 704.5b) — o que permite ganhar antes de perder.
///
/// Funil único de compra do motor: passo de compra e `Effect::DrawCards` entram
/// os dois por aqui, então é o único lugar em que a substituição de CR 614.1b
/// pode ser ligada sem deixar caminho de fora.
pub fn draw(game: &mut Game, player: PlayerId) -> DrawOutcome {
    // CR 614.1b antes de CR 704.5b, e a ordem decide quem perde a partida: o
    // evento de compra substituído **nunca acontece**, então não houve
    // tentativa de comprar de biblioteca vazia e não há derrota a marcar. Ver a
    // nota em `replacement::would_draw`.
    if super::replacement::would_draw(game, player) {
        return DrawOutcome::Replaced;
    }

    let top = zone_objects(game, ZoneId::library(player)).first().copied();
    let Some(card) = top else {
        let p = game.state.player_mut(player);
        if p.loss_reason.is_none() {
            p.loss_reason = Some(LossReason::DrewFromEmptyLibrary);
        }
        game.state
            .push_log("tentou comprar de biblioteca vazia", Some(player));
        return DrawOutcome::EmptyLibrary;
    };

    move_object(game, card, ZoneId::hand(player));
    game.state.player_mut(player).cards_drawn_this_turn += 1;
    game.state.emit(GameEvent::CardDrawn { player, object: card });
    game.push_event(MatchEvent::CardDrawn { card, player });
    DrawOutcome::Drew(card)
}

/// A carta que a compra trouxe, se trouxe alguma. Atalho para quem só precisa
/// disso; quem precisa distinguir substituição de biblioteca vazia usa [`draw`].
pub fn draw_card(game: &mut Game, player: PlayerId) -> Option<ObjectId> {
    match draw(game, player) {
        DrawOutcome::Drew(card) => Some(card),
        DrawOutcome::Replaced | DrawOutcome::EmptyLibrary => None,
    }
}

/// Descarta uma carta específica da mão do jogador.
pub fn discard_card(game: &mut Game, player: PlayerId, card: ObjectId) {
    if !zone_objects(game, ZoneId::hand(player)).contains(&card) {
        return;
    }
    let name = game.card_name(card);
    move_object(game, card, ZoneId::graveyard(player));
    game.state
        .emit(GameEvent::CardDiscarded { player, object: card });
    game.state
        .push_log(format!("descartou {name}"), Some(player));
}

// ---------------------------------------------------------------------------
// Fim de jogo
// ---------------------------------------------------------------------------

/// Tira um jogador da partida e recalcula o resultado (CR 104.2a, 800.4).
///
/// Com dois jogadores, quem perde encerra a partida e não há o que limpar. Com
/// três ou quatro, a partida continua sem ele: aí é `leave_game` que aplica o
/// CR 800.4 — objetos, efeitos de controle e itens de pilha dele saem junto.
pub fn lose_game(game: &mut Game, player: PlayerId, reason: LossReason) {
    if game.state.players.get(player.index()).is_none_or(|p| p.has_lost) {
        return;
    }
    if let Some(p) = game.state.players.get_mut(player.index()) {
        p.has_lost = true;
        p.loss_reason = Some(reason);
    }
    let name = game.state.player(player).name.clone();
    let label = loss_label(reason);
    game.state
        .push_log(format!("{name} perdeu a partida: {label}"), Some(player));
    game.state.emit(GameEvent::PlayerLost { player, reason });
    game.push_event(MatchEvent::PlayerLost {
        player,
        reason: label.to_string(),
    });

    if game.state.is_over() {
        return;
    }
    let remaining: Vec<PlayerId> = game
        .state
        .players
        .iter()
        .filter(|p| !p.has_lost)
        .map(|p| p.id)
        .collect();
    match remaining.as_slice() {
        // CR 104.4b — todos saíram ao mesmo tempo: a partida empata.
        [] => {
            game.state.outcome = GameOutcome::Draw;
            game.state.emit(GameEvent::GameDrawn);
        }
        [winner] => {
            game.state.outcome = GameOutcome::Winner(*winner);
            game.state.emit(GameEvent::PlayerWon { player: *winner });
        }
        // CR 104.2a — ainda há dois ou mais jogadores: a partida segue, e só
        // agora vale o trabalho de tirar da mesa o que era dele.
        _ => {
            leave_game(game, player);
            return;
        }
    }
    let outcome = game.state.outcome;
    game.push_event(MatchEvent::GameOver { outcome });
    game.state.pending = Request::GameOver;
}

// ---------------------------------------------------------------------------
// Saída de jogador (CR 800.4)
// ---------------------------------------------------------------------------

/// CR 800.4a — o jogador deixa a partida imediatamente e leva junto o que é
/// dele. A ordem é a da regra, e ela importa:
///   1. efeitos que davam controle a ele terminam, e o que ele controlava sem
///      possuir volta ao dono;
///   2. o que ele controlava na pilha deixa de existir (mágica de outro dono
///      que ele controlava é exilada);
///   3. tudo o que ele possui sai do jogo, em qualquer zona.
///
/// Inverter 2 e 3 deixaria item de pilha apontando para objeto que já saiu.
fn leave_game(game: &mut Game, player: PlayerId) {
    end_control_effects_of(game, player);
    return_borrowed_permanents(game, player);
    discard_stack_items_of(game, player);
    remove_owned_objects(game, player);

    let name = game.state.player(player).name.clone();
    game.state.push_log(
        format!("{name} deixa a partida: objetos e efeitos saem junto (CR 800.4a)"),
        Some(player),
    );
}

/// CR 800.4a — "qualquer efeito que dê a esse jogador o controle de objetos
/// termina". Só os efeitos de controle: um `+3/+3 até o fim do turno` que ele
/// lançou continua valendo, porque não é o controle dele que o sustenta.
fn end_control_effects_of(game: &mut Game, player: PlayerId) {
    let before = game.state.continuous.len();
    game.state.continuous.retain(|eff| {
        !matches!(eff.modification, StaticModRuntime::GainControl(p) if p == player)
    });
    let removed = before.saturating_sub(game.state.continuous.len());
    if removed > 0 {
        game.state.push_log(
            format!("{removed} efeito(s) de controle terminaram com a saída do jogador"),
            Some(player),
        );
    }
}

/// CR 800.4a — permanente que ele controlava sem possuir volta ao dono. O efeito
/// que dava o controle já terminou em `end_control_effects_of`; aqui só falta o
/// controlador base, que é o que `ObjectState` guarda.
fn return_borrowed_permanents(game: &mut Game, player: PlayerId) {
    let borrowed: Vec<ObjectId> = zone_objects(game, ZoneId::BATTLEFIELD)
        .into_iter()
        .filter(|id| {
            game.state
                .object(*id)
                .is_some_and(|o| o.controller == player && o.owner != player)
        })
        .collect();

    for id in borrowed {
        let owner = match game.state.object_mut(id) {
            Some(obj) => {
                let owner = obj.owner;
                obj.controller = owner;
                // CR 302.6 — o dono não controlava a criatura desde o começo do
                // turno dele, então ela volta com enjoo de invocação.
                obj.summoning_sick = true;
                owner
            }
            None => continue,
        };
        game.state.emit(GameEvent::ControlChanged {
            object: id,
            from: player,
            to: owner,
        });
        let name = game.card_name(id);
        game.state
            .push_log(format!("{name} volta ao controle do dono (CR 800.4a)"), Some(owner));
    }
}

/// CR 800.4a — habilidade na pilha controlada por ele deixa de existir; mágica
/// de outro dono que ele controlava é exilada. Mágica que ele possui sai do jogo
/// junto com o resto, em `remove_owned_objects`.
fn discard_stack_items_of(game: &mut Game, player: PlayerId) {
    let items = std::mem::take(&mut game.state.stack);
    let mut kept: Vec<crate::state::StackItem> = Vec::with_capacity(items.len());
    let mut exile: Vec<ObjectId> = Vec::new();
    let mut removed = 0usize;

    for item in items {
        let spell_object = match item.kind {
            crate::state::StackItemKind::Spell { object } => Some(object),
            _ => None,
        };
        let owned_by_leaver = spell_object
            .and_then(|obj| game.state.object(obj))
            .is_some_and(|o| o.owner == player);
        if item.controller != player && !owned_by_leaver {
            kept.push(item);
            continue;
        }
        removed += 1;
        if let (Some(object), false) = (spell_object, owned_by_leaver) {
            exile.push(object);
        }
    }
    game.state.stack = kept;
    // Gatilho que ainda esperava a pilha nunca vai chegar lá.
    game.state.pending_triggers.retain(|i| i.controller != player);

    for object in exile {
        move_object(game, object, ZoneId::EXILE);
    }
    if removed > 0 {
        game.state.push_log(
            format!("{removed} item(ns) da pilha saíram com o jogador (CR 800.4a)"),
            Some(player),
        );
    }
}

/// CR 800.4a — todo objeto que ele possui deixa o jogo, esteja onde estiver.
fn remove_owned_objects(game: &mut Game, player: PlayerId) {
    let owned: Vec<ObjectId> = game
        .state
        .objects
        .iter()
        .filter(|o| o.owner == player)
        .map(|o| o.id)
        .collect();
    for id in owned {
        remove_from_game(game, id);
    }
}

/// Tira o objeto do jogo. "Sair do jogo" não é ir para outra zona: o modelo não
/// tem zona fora do jogo, então o objeto é retirado da lista da zona em que
/// estava e não entra em nenhuma outra — nenhuma consulta volta a encontrá-lo.
/// Por isso não passa por `move_object`, que sempre põe o objeto em uma zona.
fn remove_from_game(game: &mut Game, obj: ObjectId) {
    let (from, owner) = match game.state.object(obj) {
        Some(state) => (state.zone, state.owner),
        None => return,
    };
    // Ficha que já deixou de existir, ou objeto já retirado: não está listado em
    // zona alguma e não há evento a emitir de novo.
    if !zone_objects(game, from).contains(&obj) {
        return;
    }

    if from.kind == ZoneKind::Battlefield {
        capture_last_known(game, obj, from);
    }
    detach_all(game, obj);

    let turn = game.state.turn;
    let timestamp = game.state.next_timestamp();
    if let Some(zone) = game.state.zones.get_mut(&zone_key(from)) {
        zone.remove(obj);
    }
    if let Some(object) = game.state.object_mut(obj) {
        // CR 400.7 — fora do jogo, nada do estado anterior sobrevive.
        object.reset_for_zone_change(ZoneId::EXILE, turn, timestamp);
        object.controller = owner;
    }

    // Só a saída do campo e da pilha é observável por quem ficou na partida;
    // carta que sai de mão ou biblioteca não é evento que gatilho algum veja.
    if matches!(from.kind, ZoneKind::Battlefield | ZoneKind::Stack) {
        game.state.emit(GameEvent::ObjectMoved {
            object: obj,
            from,
            to: ZoneId::EXILE,
        });
        if from.kind == ZoneKind::Battlefield {
            game.state.emit(GameEvent::LeftBattlefield {
                object: obj,
                to: ZoneId::EXILE,
            });
        }
        game.push_event(MatchEvent::CardMoved {
            card: obj,
            from: from.kind,
            to: ZoneKind::Exile,
            owner,
            reveal: true,
        });
    }
}

/// Encerra a partida em empate — trava de segurança da simulação, não regra.
pub fn force_draw(game: &mut Game, reason: &str) {
    if game.state.is_over() {
        return;
    }
    game.state.outcome = GameOutcome::Draw;
    game.state.push_log(format!("empate: {reason}"), None);
    game.state.emit(GameEvent::GameDrawn);
    game.push_event(MatchEvent::GameOver {
        outcome: GameOutcome::Draw,
    });
    game.state.pending = Request::GameOver;
}

fn finish_game(game: &mut Game) {
    if !game.state.is_over() {
        force_draw(game, "laço de turnos encerrado sem vencedor");
    }
    game.state.pending = Request::GameOver;
    let outcome = game.state.outcome;
    // Empresta os agentes para poder passar `&Game` imutável — mesmo truque de
    // `Game::ask`, sem o qual o borrow checker rejeita a chamada.
    let mut agents = std::mem::take(&mut game.agents);
    for agent in agents.iter_mut() {
        agent.on_game_end(game, outcome);
    }
    game.agents = agents;
}

fn loss_label(reason: LossReason) -> &'static str {
    match reason {
        LossReason::ZeroLife => "vida chegou a zero",
        LossReason::DrewFromEmptyLibrary => "comprou de biblioteca vazia",
        LossReason::PoisonCounters => "dez marcadores de veneno",
        LossReason::CommanderDamage => "21 de dano de um mesmo comandante",
        LossReason::Effect => "efeito de carta",
        LossReason::Concede => "desistiu",
    }
}

// ---------------------------------------------------------------------------
// Testes — multijogador (CR 101.4, 117, 800.4)
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    // `unwrap`/`expect` em teste e idiomatico: o teste PRECISA explodir quando
    // a premissa falha. O atributo e interno ao modulo de teste, e nao do
    // arquivo, para o codigo de producao acima seguir coberto pelo lint.
    #![allow(clippy::unwrap_used, clippy::expect_used)]
    use std::sync::{Arc, Mutex};

    use super::*;
    use crate::card::CardDef;
    use crate::engine::stack::testkit::{
        card, game_with_agents, game_with_players, put_on_battlefield,
    };
    use crate::engine::Agent;
    use crate::ir::Duration;
    use crate::state::ContinuousEffect;
    use crate::types::CardType;

    fn creature_deck() -> Vec<CardDef> {
        vec![card(0, "Soldado", vec![CardType::Creature])]
    }

    /// Instantâneo de custo zero: garante que todo jogador tem mais de uma ação
    /// legal em qualquer prioridade, então o agente é de fato consultado.
    fn instant_deck() -> Vec<CardDef> {
        let mut trick = card(0, "Truque", vec![CardType::Instant]);
        trick.power = None;
        trick.toughness = None;
        vec![trick]
    }

    /// Agente que anota de quem foi cada prioridade recebida. Com `cast_once`,
    /// lança uma única mágica na primeira oportunidade e passa daí em diante.
    struct PassRecorder {
        seen: Arc<Mutex<Vec<PlayerId>>>,
        cast_once: bool,
    }

    impl Agent for PassRecorder {
        fn name(&self) -> &str {
            "pass-recorder"
        }
        fn decide(&mut self, _game: &Game, request: &Request, legal: &[Action]) -> Action {
            if let Request::Priority { player } = request {
                if let Ok(mut seen) = self.seen.lock() {
                    seen.push(*player);
                }
            }
            if self.cast_once {
                if let Some(cast) = legal.iter().find(|a| matches!(a, Action::CastSpell { .. })) {
                    self.cast_once = false;
                    return cast.clone();
                }
            }
            if legal.contains(&Action::PassPriority) {
                return Action::PassPriority;
            }
            legal.first().cloned().unwrap_or(Action::PassPriority)
        }
    }

    fn recorders(seen: &Arc<Mutex<Vec<PlayerId>>>, caster: Option<usize>) -> Vec<Box<dyn Agent>> {
        (0..4)
            .map(|i| {
                Box::new(PassRecorder {
                    seen: Arc::clone(seen),
                    cast_once: caster == Some(i),
                }) as Box<dyn Agent>
            })
            .collect()
    }

    #[test]
    fn passo_so_termina_quando_todos_os_quatro_passam() {
        let seen: Arc<Mutex<Vec<PlayerId>>> = Arc::new(Mutex::new(Vec::new()));
        let mut game = game_with_agents(instant_deck(), recorders(&seen, None));
        game.state.step = Step::PrecombatMain;

        give_priority(&mut game);

        let Ok(order) = seen.lock() else {
            panic!("o registro de prioridades foi envenenado");
        };
        assert_eq!(
            *order,
            vec![PlayerId(0), PlayerId(1), PlayerId(2), PlayerId(3)],
            "CR 117.4: o passo só acaba depois que os quatro passam em sequência"
        );
    }

    /// A outra metade do CR 117.4 com quatro jogadores: mágica lançada e mágica
    /// resolvida reiniciam a rodada, então os quatro têm que passar de novo.
    #[test]
    fn magica_resolvida_reinicia_a_rodada_de_prioridade_com_quatro() {
        let seen: Arc<Mutex<Vec<PlayerId>>> = Arc::new(Mutex::new(Vec::new()));
        let mut game = game_with_agents(instant_deck(), recorders(&seen, Some(0)));
        game.state.step = Step::PrecombatMain;

        give_priority(&mut game);

        let Ok(order) = seen.lock() else {
            panic!("o registro de prioridades foi envenenado");
        };
        assert_eq!(
            *order,
            vec![
                // Lança e recebe prioridade de volta (CR 117.3c).
                PlayerId(0),
                // Rodada com a mágica na pilha: os quatro passam, ela resolve.
                PlayerId(0),
                PlayerId(1),
                PlayerId(2),
                PlayerId(3),
                // CR 117.3b — resolvida, o jogador ativo recomeça a rodada.
                PlayerId(0),
                PlayerId(1),
                PlayerId(2),
                PlayerId(3),
            ],
            "resolver um objeto da pilha reinicia a rodada de prioridade"
        );
        assert!(
            game.state.stack.is_empty(),
            "a mágica lançada tinha que ter resolvido antes do passo acabar"
        );
    }

    #[test]
    fn jogador_eliminado_leva_seus_permanentes_junto() {
        let mut game = game_with_players(creature_deck(), 3);
        let doomed = PlayerId(1);
        let permanent = put_on_battlefield(&mut game, doomed);
        let Some(hand_card) = zone_objects(&game, ZoneId::hand(doomed)).first().copied() else {
            panic!("o jogador de teste precisa de carta na mão");
        };

        lose_game(&mut game, doomed, LossReason::ZeroLife);

        assert_eq!(
            game.state.outcome,
            GameOutcome::Ongoing,
            "com três jogadores, perder um não encerra a partida"
        );
        assert!(
            !zone_objects(&game, ZoneId::BATTLEFIELD).contains(&permanent),
            "CR 800.4a: o permanente dele sai do campo junto com ele"
        );
        assert!(
            !zone_objects(&game, ZoneId::hand(doomed)).contains(&hand_card),
            "CR 800.4a: a mão dele também deixa o jogo"
        );
        assert!(
            zone_objects(&game, ZoneId::library(doomed)).is_empty(),
            "CR 800.4a: a biblioteca dele também deixa o jogo"
        );
        assert!(
            !zone_objects(&game, ZoneId::EXILE).contains(&permanent),
            "sair do jogo não é ir para o exílio: nenhuma zona lista o objeto"
        );
    }

    #[test]
    fn permanente_emprestado_volta_ao_dono_na_eliminacao() {
        let mut game = game_with_players(creature_deck(), 3);
        let owner = PlayerId(0);
        let thief = PlayerId(1);
        let creature = put_on_battlefield(&mut game, owner);

        // Controle roubado do jeito que `resolve::gain_control` deixa o estado:
        // controlador base trocado e um efeito contínuo de camada 2.
        let Some(obj) = game.state.object_mut(creature) else {
            panic!("{creature} não existe: não dá para roubar o controle");
        };
        obj.controller = thief;
        game.state.continuous.push(ContinuousEffect {
            id: 1,
            source: creature,
            affected: vec![creature],
            modification: StaticModRuntime::GainControl(thief),
            duration: Duration::Permanent,
            timestamp: 1,
            created_turn: 1,
            controller: thief,
        });

        lose_game(&mut game, thief, LossReason::Concede);

        assert!(
            zone_objects(&game, ZoneId::BATTLEFIELD).contains(&creature),
            "CR 800.4a: o permanente é do dono, então fica no campo"
        );
        let Some(state) = game.state.object(creature) else {
            panic!("{creature} sumiu: o permanente do dono não podia sair do jogo");
        };
        assert_eq!(
            state.controller, owner,
            "CR 800.4a: o controle volta ao dono quando o controlador sai"
        );
        assert!(
            !game
                .state
                .continuous
                .iter()
                .any(|e| matches!(e.modification, StaticModRuntime::GainControl(p) if p == thief)),
            "CR 800.4a: o efeito que dava o controle a ele termina"
        );
        let Some(ch) = layers::characteristics(&game, creature) else {
            panic!("{creature} ficou sem características depois da eliminação");
        };
        assert_eq!(
            ch.controller, owner,
            "as camadas também precisam devolver o controle ao dono"
        );
    }

    #[test]
    fn turno_termina_quando_jogador_ativo_e_eliminado() {
        let mut game = game_with_players(creature_deck(), 3);
        let active = game.state.active_player;
        assert_eq!(active, PlayerId(0), "a partida começa no primeiro jogador");
        // Morre na primeira checagem de ações baseadas em estado do turno dele.
        game.state.player_mut(active).life = 0;

        run_turn(&mut game);

        assert!(
            game.state.player(active).has_lost,
            "CR 704.5a: vida zero derrota o jogador ativo"
        );
        assert_eq!(
            game.state.outcome,
            GameOutcome::Ongoing,
            "ainda sobram dois jogadores"
        );
        assert_eq!(
            game.state.step,
            Step::Upkeep,
            "CR 800.4: o turno acaba no passo em que o jogador ativo saiu"
        );

        advance_turn(&mut game);

        assert_eq!(
            game.state.active_player,
            PlayerId(1),
            "o turno passa para o próximo jogador ainda na partida"
        );
    }

    /// Agente determinístico que escolhe sempre a última ação legal — com deck
    /// de criaturas isso quer dizer lançar e atacar, então a mesa de fato anda.
    struct GreedyAgent;

    impl Agent for GreedyAgent {
        fn name(&self) -> &str {
            "greedy"
        }
        fn decide(&mut self, _game: &Game, _request: &Request, legal: &[Action]) -> Action {
            legal.last().cloned().unwrap_or(Action::PassPriority)
        }
    }

    /// Partida inteira de quatro jogadores, do começo ao fim. É o teste que
    /// prova que eliminação, prioridade e ordem de turno funcionam juntas.
    #[test]
    fn partida_de_quatro_jogadores_termina_com_um_vencedor() {
        let agents: Vec<Box<dyn Agent>> =
            (0..4).map(|_| Box::new(GreedyAgent) as Box<dyn Agent>).collect();
        let mut game = game_with_agents(creature_deck(), agents);

        let outcome = game.run();

        let GameOutcome::Winner(winner) = outcome else {
            panic!("mesa de quatro terminou sem vencedor: {outcome:?}");
        };
        let alive: Vec<PlayerId> = game
            .state
            .players
            .iter()
            .filter(|p| !p.has_lost)
            .map(|p| p.id)
            .collect();
        assert_eq!(alive, vec![winner], "CR 104.2a: o vencedor é o único que sobra");
        // A limpeza do CR 800.4a só acontece enquanto a partida continua; a
        // última eliminação encerra o jogo e não tem o que limpar. Com quatro,
        // ao menos uma eliminação aconteceu com a mesa ainda de pé.
        assert!(
            game.state
                .log
                .iter()
                .any(|entry| entry.text.contains("deixa a partida")),
            "CR 800.4a: alguém saiu com a partida em andamento e levou o que era dele"
        );
    }

    #[test]
    fn partida_acaba_quando_resta_um() {
        let mut game = game_with_players(creature_deck(), 4);

        lose_game(&mut game, PlayerId(0), LossReason::Concede);
        assert_eq!(
            game.state.outcome,
            GameOutcome::Ongoing,
            "com três jogadores vivos a partida continua"
        );

        lose_game(&mut game, PlayerId(1), LossReason::ZeroLife);
        assert_eq!(
            game.state.outcome,
            GameOutcome::Ongoing,
            "com dois jogadores vivos a partida continua"
        );

        lose_game(&mut game, PlayerId(3), LossReason::PoisonCounters);
        assert_eq!(
            game.state.outcome,
            GameOutcome::Winner(PlayerId(2)),
            "CR 104.2a: sobrou um jogador, e ele vence"
        );
    }
}
