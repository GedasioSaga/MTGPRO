//! A pilha: entrada de itens, ordenação de gatilhos e resolução
//! (CR 601, 603.3, 608).
//!
//! `state.stack` é um vetor em que o **último** elemento é o topo — é a ordem
//! que `viewgen` inverte para desenhar. Só este módulo empilha e desempilha.
use std::sync::Arc;

use rand::Rng;

use super::query::EvalCtx;
use super::{derived, layers, query, resolve, turn, Game};
use crate::action::{Action, Request, TargetChoice};
use crate::card::{Ability, ActivatedAbility, CardDef, TriggeredAbility};
use crate::event::GameEvent;
use crate::ids::{ObjectId, PlayerId};
use crate::ir::{Effect, Keyword, ObjRef, TargetSpec, Value};
use crate::state::{StackItem, StackItemKind, TriggerContext};
use crate::view::MatchEvent;
use crate::zone::ZoneId;

/// Teto de permutações oferecidas para ordenar gatilhos simultâneos. 24 = 4!,
/// que já cobre a esmagadora maioria das situações reais; acima disso o custo
/// de enumerar cresce como n! sem ganho de decisão.
const MAX_TRIGGER_ORDERS: usize = 24;

// ---------------------------------------------------------------------------
// Entrada na pilha
// ---------------------------------------------------------------------------

/// Ids de item de pilha que não são objetos (habilidades) saem do topo do
/// espaço de ids, e não do `IdGen`: `state.objects` é indexado por `ObjectId.0`,
/// então gastar um id do gerador sem empurrar um `ObjectState` abriria um
/// buraco no vetor e desalinharia todo objeto criado depois.
pub(crate) fn reserve_stack_id(game: &Game) -> ObjectId {
    let taken = |id: ObjectId| {
        game.state.stack.iter().any(|i| i.id == id)
            || game.state.pending_triggers.iter().any(|i| i.id == id)
    };
    // `ObjectId::NONE` é u32::MAX e está reservado para "nenhum objeto".
    let mut candidate = u32::MAX - 1;
    while candidate > 0 && taken(ObjectId(candidate)) {
        candidate -= 1;
    }
    ObjectId(candidate)
}

/// CR 601.2a — a carta já está na zona da pilha; aqui ela ganha o item que
/// carrega alvos, X e modos escolhidos no lançamento.
pub fn push_spell(
    game: &mut Game,
    object: ObjectId,
    controller: PlayerId,
    targets: Vec<TargetChoice>,
    x: u32,
    modes: Vec<u8>,
) {
    let Some((card, face)) = game.state.object(object).map(|o| (o.card, o.face)) else {
        game.state.push_log(
            format!("{object} não existe: mágica não entra na pilha"),
            Some(controller),
        );
        return;
    };
    game.state.stack.push(StackItem {
        id: object,
        kind: StackItemKind::Spell { object },
        controller,
        card,
        face,
        targets: targets.clone(),
        x_value: x,
        modes,
        trigger_ctx: TriggerContext::default(),
        remembered: Vec::new(),
        // Mágica não tem escolha de "você pode" na entrada da pilha.
        optional_confirmed: true,
    });
    emit_became_target(game, object, controller, &targets, true);
    push_cast_triggered_keywords(game, object, controller);
}

/// CR 702.40a (Storm) e CR 702.85a (Cascade) — duas palavras-chave que
/// disparam "quando você lança esta mágica" e vão para a pilha ACIMA da
/// própria mágica, antes de qualquer jogador receber prioridade.
///
/// Não passam pela coleta genérica de `triggers::collect`: aquela só observa
/// fonte no campo de batalha (`triggers::zone_allows`, CR 603.6), e a fonte
/// aqui é a própria mágica, que acabou de entrar na PILHA. Este ponto — o
/// único cano que sabe, sem ambiguidade, que a mágica acabou de ser lançada —
/// é quem constrói e empurra o item diretamente, do mesmo jeito que
/// `triggers::fire` faz para o caminho genérico.
///
/// Chamada dos DOIS produtores de mágica na pilha: aqui (`cast::cast_spell`,
/// via `push_spell`) e `resolve_cascade` (quando ela mesma lança uma carta de
/// graça) — cascade dentro de cascade, ou storm somando uma mágica lançada por
/// cascade, funcionam pela mesma porta.
fn push_cast_triggered_keywords(game: &mut Game, object: ObjectId, controller: PlayerId) {
    let hits: Vec<(u16, bool)> = game
        .abilities_of(object)
        .iter()
        .enumerate()
        .filter_map(|(i, a)| match a {
            Ability::Keyword(Keyword::Cascade) => Some((i as u16, false)),
            Ability::Keyword(Keyword::Storm) => Some((i as u16, true)),
            _ => None,
        })
        .collect();
    if hits.is_empty() {
        return;
    }
    // CR 702.40a — a contagem de Storm é de TODAS as mágicas lançadas no turno
    // (não só as suas), e a fonte é `spells_cast_this_turn`, incrementado por
    // `cast::cast_spell` (e por `cast_without_paying`, abaixo) ANTES de chamar
    // `push_spell` — então já soma esta mágica, e o total menos um é
    // exatamente "lançadas antes dela".
    let total_spells: u32 = game.state.players.iter().map(|p| p.spells_cast_this_turn).sum();
    let storm_count = total_spells.saturating_sub(1) as i32;
    for (index, is_storm) in hits {
        push_cast_trigger(game, object, controller, index, if is_storm { storm_count } else { 0 });
    }
}

/// Constrói e empurra o item de Cascade/Storm — mesma forma de `StackItem`
/// que um gatilho comum recebe (`StackItemKind::TriggeredAbility`), mas sem
/// alvo e sem passar pela reserva de ordem de `put_triggers_on_stack` (CR
/// 603.3b não se aplica: não há "próxima vez que alguém receberia
/// prioridade" a esperar, a habilidade já nasce na pilha).
///
/// `amount` viaja em `trigger_ctx` porque é o único carona que `StackItem`
/// oferece para um número capturado no INSTANTE do disparo — Storm usa (a
/// contagem, fixada agora porque um oponente pode responder antes de a
/// habilidade resolver); Cascade ignora, sempre 0.
fn push_cast_trigger(game: &mut Game, source: ObjectId, controller: PlayerId, index: u16, amount: i32) {
    let Some((card, face)) = game.state.object(source).map(|o| (o.card, o.face)) else {
        return;
    };
    let id = reserve_stack_id(game);
    game.state.stack.push(StackItem {
        id,
        kind: StackItemKind::TriggeredAbility { source, index },
        controller,
        card,
        face,
        targets: Vec::new(),
        x_value: 0,
        modes: Vec::new(),
        trigger_ctx: TriggerContext { amount, ..Default::default() },
        remembered: Vec::new(),
        optional_confirmed: true,
    });
    let name = game.card_name(source);
    game.state
        .push_log(format!("{name}: gatilho de lançamento vai para a pilha"), Some(controller));
}

/// CR 115.7 — anuncia que cada alvo escolhido passou a ser alvo deste item.
///
/// Ponto ÚNICO do motor onde `GameEvent::BecameTarget` nasce, e por isso mora
/// aqui: "tornar-se alvo" acontece quando o item entra na pilha com os alvos
/// já escolhidos, e só este módulo empilha. Emitir de dentro de `cast` deixaria
/// o gatilho de fora dos alvos escolhidos em `prepare_trigger`, que `cast` não
/// enxerga.
///
/// Posição vazia é escolha de NÃO alvejar (`up to one target`), não alvo: ela
/// não anuncia nada. Jogador alvejado também não entra — o evento fala de
/// objeto, e nenhuma regra que o observa (ward, heroísmo) olha jogador.
fn emit_became_target(
    game: &mut Game,
    by: ObjectId,
    controller: PlayerId,
    targets: &[TargetChoice],
    by_spell: bool,
) {
    for choice in targets {
        if choice.is_empty() {
            continue;
        }
        let TargetChoice::Object(object) = choice else { continue };
        // Alvo que já saiu do jogo entre a escolha e a entrada na pilha não
        // "se tornou alvo" de nada que ainda exista para observar.
        if game.state.object(*object).is_none() {
            continue;
        }
        game.state.emit(GameEvent::BecameTarget {
            object: *object,
            by,
            controller,
            by_spell,
        });
    }
}

/// CR 602.2a — a habilidade ativada existe só na pilha, independente da fonte.
pub fn push_activated(
    game: &mut Game,
    source: ObjectId,
    index: u16,
    controller: PlayerId,
    targets: Vec<TargetChoice>,
    x: u32,
) {
    let Some((card, face)) = game.state.object(source).map(|o| (o.card, o.face)) else {
        game.state.push_log(
            format!("{source} não existe: habilidade não entra na pilha"),
            Some(controller),
        );
        return;
    };
    let id = reserve_stack_id(game);
    game.state.stack.push(StackItem {
        id,
        kind: StackItemKind::ActivatedAbility { source, index },
        controller,
        card,
        face,
        targets: targets.clone(),
        x_value: x,
        modes: Vec::new(),
        trigger_ctx: TriggerContext::default(),
        remembered: Vec::new(),
        optional_confirmed: true,
    });
    emit_became_target(game, id, controller, &targets, false);
}

/// Topo da pilha sem removê-lo.
pub fn peek(game: &Game) -> Option<&StackItem> {
    game.state.stack.last()
}

// ---------------------------------------------------------------------------
// Gatilhos esperando (CR 603.3)
// ---------------------------------------------------------------------------

/// CR 603.3b — gatilhos que dispararam vão para a pilha na próxima vez que um
/// jogador receberia prioridade, em ordem APNAP: o jogador ativo põe os dele
/// primeiro, depois cada não-ativo na ordem de turno.
///
/// Devolve `true` se algum item chegou de fato à pilha. Quem chama usa isso para
/// reiniciar a rodada de prioridade: com três ou quatro jogadores, alguém que já
/// tinha passado precisa poder responder ao gatilho novo (CR 117.4).
pub fn put_triggers_on_stack(game: &mut Game) -> bool {
    if game.state.pending_triggers.is_empty() {
        return false;
    }
    let pending = std::mem::take(&mut game.state.pending_triggers);
    let order = apnap_order(game);
    let mut matched = 0usize;
    let mut placed = 0usize;

    for player in order.iter().copied() {
        let group: Vec<StackItem> = pending
            .iter()
            .filter(|i| i.controller == player)
            .cloned()
            .collect();
        if group.is_empty() {
            continue;
        }
        matched += group.len();
        // CR 603.3b — com dois ou mais do mesmo controlador, ele escolhe a
        // ordem em que entram (o último a entrar resolve primeiro).
        let ordered = if group.len() > 1 {
            ask_trigger_order(game, player, group)
        } else {
            group
        };
        for item in ordered {
            if let Some(ready) = prepare_trigger(game, item) {
                push_trigger_item(game, ready);
                placed += 1;
            }
        }
    }

    // CR 800.4a — gatilho de quem já deixou a partida deixa de existir; ele não
    // pode sumir sem registro, ou o log mente sobre o que aconteceu.
    if matched < pending.len() {
        let orphans: Vec<PlayerId> = pending
            .iter()
            .filter(|i| !order.contains(&i.controller))
            .map(|i| i.controller)
            .collect();
        for controller in orphans {
            game.state.push_log(
                format!("gatilho descartado: controlador {controller} fora da partida"),
                Some(controller),
            );
        }
    }

    placed > 0
}

/// Jogadores ainda na partida a partir do ativo, na ordem de turno (CR 101.4).
///
/// É a ordem canônica de toda escolha simultânea — gatilho indo para a pilha,
/// mas também qualquer decisão que vários jogadores fariam ao mesmo tempo.
pub fn apnap_order(game: &Game) -> Vec<PlayerId> {
    let mut out = Vec::with_capacity(game.state.players.len());
    let mut current = game.state.active_player;
    for _ in 0..game.state.players.len() {
        if let Some(p) = game.state.players.get(current.index()) {
            if !p.has_lost {
                out.push(current);
            }
        }
        current = game.state.next_player(current);
    }
    out
}

fn ask_trigger_order(game: &mut Game, player: PlayerId, group: Vec<StackItem>) -> Vec<StackItem> {
    let ids: Vec<ObjectId> = group.iter().map(|i| i.id).collect();
    let action = game.ask(Request::OrderTriggers {
        player,
        triggers: ids.clone(),
    });
    let Action::OrderTriggers { order } = action else {
        return group;
    };
    if !is_permutation_of(&order, &ids) {
        game.state
            .push_log("ordem de gatilhos inválida: mantida a ordem de disparo", Some(player));
        return group;
    }
    let mut out = Vec::with_capacity(group.len());
    for id in &order {
        if let Some(item) = group.iter().find(|i| i.id == *id) {
            out.push(item.clone());
        }
    }
    if out.len() == group.len() {
        out
    } else {
        group
    }
}

fn is_permutation_of(candidate: &[ObjectId], reference: &[ObjectId]) -> bool {
    if candidate.len() != reference.len() {
        return false;
    }
    let mut sorted_a = candidate.to_vec();
    let mut sorted_b = reference.to_vec();
    sorted_a.sort_unstable();
    sorted_b.sort_unstable();
    sorted_a == sorted_b
}

/// CR 603.3d — alvos de um gatilho são escolhidos ao colocá-lo na pilha; sem
/// alvo legal, o gatilho é simplesmente removido.
fn prepare_trigger(game: &mut Game, mut item: StackItem) -> Option<StackItem> {
    let specs = target_specs(game, &item);
    if specs.is_empty() || !item.targets.is_empty() {
        return Some(item);
    }
    let mut chosen: Vec<TargetChoice> = Vec::with_capacity(crate::ir::target_slot_count(&specs));
    for spec in &specs {
        let ctx = EvalCtx {
            source: Some(item.kind.source()),
            controller: item.controller,
            targets: chosen.clone(),
            x: item.x_value,
            trigger: item.trigger_ctx.clone(),
            modes: item.modes.clone(),
            ..Default::default()
        };
        let candidates: Vec<TargetChoice> = query::legal_targets(game, spec, &ctx)
            .into_iter()
            // CR 601.2c — alvo já usado por outro spec do mesmo gatilho está
            // fora. Antes isto vinha de graça porque cada spec pegava um alvo
            // só; com grupo, sem filtrar aqui o mesmo objeto entraria duas
            // vezes na lista.
            .filter(|c| !chosen.contains(c))
            .collect();
        match pick_targets(game, item.controller, item.kind.source(), spec, &candidates) {
            Some(group) => chosen.extend(group),
            None => {
                game.state.push_log(
                    format!("gatilho removido: sem alvo legal para {}", spec.description),
                    Some(item.controller),
                );
                return None;
            }
        }
    }
    item.targets = chosen;
    Some(item)
}

/// Escolhe os alvos de UM spec entre os candidatos, já com as posições vazias
/// preenchidas até `spec.slots()`.
///
/// `None` significa "não há candidatos para o mínimo" — e aí CR 603.3d manda
/// remover o gatilho da pilha. Spec de mínimo zero nunca devolve `None`: ele é
/// satisfeito pelo grupo vazio, que é o que faz "up to one target creature"
/// continuar disparando com o campo limpo.
///
/// Quem decide é sempre o controlador, e a decisão vale tanto para objeto
/// quanto para JOGADOR. `Request::SelectObjects` só sabe falar de `ObjectId`,
/// então o candidato-jogador sai por `Request::ChooseModes` — a escolha
/// indexada genérica do motor, o mesmo caminho que
/// `replacement::choose_creature_type` já usa para uma lista que não é de
/// objetos.
///
/// Até 28/08/2026 o candidato-jogador era descartado antes da pergunta e caía
/// na queda determinística abaixo: "target opponent" de Nath of the Gilt-Leaf
/// ia para a pilha com o primeiro oponente da lista já escolhido, sem uma
/// pergunta sequer (mesa 2, seed 202, turno 24 — o `stack` do frame mostra
/// `targetPlayers:[0]` e nenhum frame de escolha antes dele). Isso é CR 603.3d
/// invertida: o motor escolhia o alvo do jogador.
fn pick_targets(
    game: &mut Game,
    player: PlayerId,
    source: ObjectId,
    spec: &TargetSpec,
    candidates: &[TargetChoice],
) -> Option<Vec<TargetChoice>> {
    let slots = spec.slots();
    let min = spec.min_count();
    if candidates.len() < min {
        return None;
    }
    // Só vale perguntar quando há de fato o que decidir: mais candidatos que o
    // mínimo, ou espaço para escolher quantos.
    let decide = !candidates.is_empty() && (candidates.len() > min || slots > min);
    let has_player = candidates
        .iter()
        .any(|c| matches!(c, TargetChoice::Player(_)));
    let asked = match (decide, has_player) {
        (false, _) => None,
        (true, true) => ask_targets_by_label(game, player, source, spec, candidates, min, slots),
        (true, false) => ask_target_objects(game, player, spec, candidates, min, slots),
    };
    if let Some(group) = asked {
        return Some(group);
    }
    // Queda determinística: pega os primeiros candidatos até encher as posições.
    let mut group: Vec<TargetChoice> = candidates.iter().copied().take(slots).collect();
    group.resize(slots, TargetChoice::EMPTY);
    Some(group)
}

/// Pergunta de alvo quando TODO candidato é objeto — o caminho de sempre.
fn ask_target_objects(
    game: &mut Game,
    player: PlayerId,
    spec: &TargetSpec,
    candidates: &[TargetChoice],
    min: usize,
    slots: usize,
) -> Option<Vec<TargetChoice>> {
    let objects: Vec<ObjectId> = candidates
        .iter()
        .filter_map(|c| match c {
            TargetChoice::Object(o) => Some(*o),
            TargetChoice::Player(_) => None,
        })
        .collect();
    if objects.is_empty() {
        return None;
    }
    let action = game.ask(Request::SelectObjects {
        player,
        prompt: spec.description.clone(),
        candidates: objects.clone(),
        min: min as u8,
        max: slots as u8,
    });
    let Action::SelectObjects { objects: picked } = action else {
        return None;
    };
    let mut group: Vec<TargetChoice> = Vec::new();
    for o in picked {
        if objects.contains(&o) && !group.contains(&TargetChoice::Object(o)) {
            group.push(TargetChoice::Object(o));
        }
        if group.len() == slots {
            break;
        }
    }
    if group.len() < min {
        return None;
    }
    group.resize(slots, TargetChoice::EMPTY);
    Some(group)
}

/// Pergunta de alvo quando algum candidato é jogador ("target opponent", "any
/// target"). Um rótulo por candidato, na ordem em que `query::legal_targets` os
/// devolveu, e a resposta é o índice nessa mesma ordem.
///
/// Os nomes vão no PROMPT, e não só nos rótulos das ações: a UI desenha
/// `Action::ChooseModes` como "Modo 1", "Modo 2" — um botão que não diz quem é
/// o alvo não é uma escolha, é um sorteio com etapa extra.
///
/// Limitação conhecida: `ChooseModes` pede uma quantidade exata, então um spec
/// de faixa (`up to two target players`) é perguntado pelo máximo. Nenhum
/// gatilho do catálogo cai nisso — os 108 specs de `Player` e os 49 de
/// `ObjectOrPlayer` em habilidade disparada são todos `min == max == 1`
/// (medido em data/catalog.db, 28/08/2026) —; só uma mágica de faixa achada
/// por Cascade chegaria aqui, e escolher pelo máximo ainda é o controlador
/// escolhendo, não o motor.
fn ask_targets_by_label(
    game: &mut Game,
    player: PlayerId,
    source: ObjectId,
    spec: &TargetSpec,
    candidates: &[TargetChoice],
    min: usize,
    slots: usize,
) -> Option<Vec<TargetChoice>> {
    let options: Vec<String> = candidates
        .iter()
        .map(|c| target_label(game, *c))
        .collect();
    let lista: Vec<String> = options
        .iter()
        .enumerate()
        .map(|(i, label)| format!("{}) {label}", i + 1))
        .collect();
    let prompt = format!(
        "{}: {} — {}",
        game.card_name(source),
        spec.description,
        lista.join(", ")
    );
    let action = game.ask(Request::ChooseModes {
        player,
        prompt,
        options,
        choose: slots.min(u8::MAX as usize) as u8,
    });
    let Action::ChooseModes { modes } = action else {
        return None;
    };
    let mut group: Vec<TargetChoice> = Vec::new();
    for index in modes {
        let Some(choice) = candidates.get(index as usize).copied() else {
            continue;
        };
        if !group.contains(&choice) {
            group.push(choice);
        }
        if group.len() == slots {
            break;
        }
    }
    if group.len() < min {
        return None;
    }
    group.resize(slots, TargetChoice::EMPTY);
    Some(group)
}

/// Nome legível de um candidato a alvo, jogador ou objeto.
fn target_label(game: &Game, choice: TargetChoice) -> String {
    match choice {
        TargetChoice::Player(p) => game
            .state
            .players
            .get(p.index())
            .map(|s| s.name.clone())
            .unwrap_or_else(|| format!("jogador {p}")),
        TargetChoice::Object(o) => game.card_name(o),
    }
}

fn push_trigger_item(game: &mut Game, item: StackItem) {
    let name = game
        .db
        .face(item.card, item.face)
        .map(|d| d.name.clone())
        .unwrap_or_else(|| "?".to_string());
    game.state
        .push_log(format!("gatilho de {name} vai para a pilha"), Some(item.controller));
    let (id, controller, targets) = (item.id, item.controller, item.targets.clone());
    game.state.stack.push(item);
    // CR 603.3d — o gatilho escolhe alvo ao ir para a pilha, então é aqui que
    // ele "se torna alvo" de fato, e não no disparo.
    emit_became_target(game, id, controller, &targets, false);
}

/// Permutações deterministicas dos gatilhos, com teto. A ordem base é a de
/// disparo, e as permutações saem em ordem lexicográfica de índice.
pub fn trigger_order_options(triggers: &[ObjectId]) -> Vec<Action> {
    if triggers.is_empty() {
        return Vec::new();
    }
    let mut indices: Vec<usize> = (0..triggers.len()).collect();
    let mut out = Vec::new();
    loop {
        let order: Vec<ObjectId> = indices.iter().filter_map(|i| triggers.get(*i).copied()).collect();
        out.push(Action::OrderTriggers { order });
        if out.len() >= MAX_TRIGGER_ORDERS || !next_permutation(&mut indices) {
            break;
        }
    }
    out
}

/// Próxima permutação em ordem lexicográfica; `false` quando já é a última.
fn next_permutation(idx: &mut [usize]) -> bool {
    if idx.len() < 2 {
        return false;
    }
    let mut i = idx.len() - 1;
    while i > 0 && idx[i - 1] >= idx[i] {
        i -= 1;
    }
    if i == 0 {
        return false;
    }
    let pivot = i - 1;
    let mut j = idx.len() - 1;
    while idx[j] <= idx[pivot] {
        j -= 1;
    }
    idx.swap(pivot, j);
    idx[i..].reverse();
    true
}

// ---------------------------------------------------------------------------
// Resolução (CR 608)
// ---------------------------------------------------------------------------

/// Resolve o item do topo. Coração do motor: revalida alvos, roda o efeito e
/// põe o objeto na zona certa.
pub fn resolve_top(game: &mut Game) {
    let Some(item) = game.state.stack.pop() else {
        return;
    };
    let specs = target_specs(game, &item);

    let mut ctx = EvalCtx {
        source: Some(item.kind.source()),
        controller: item.controller,
        targets: item.targets.clone(),
        x: item.x_value,
        trigger: item.trigger_ctx.clone(),
        remembered: item.remembered.clone(),
        modes: item.modes.clone(),
        ..Default::default()
    };

    // CR 608.2b — alvo que ficou ilegal é ignorado; só quando TODOS os alvos
    // escolhidos ficaram ilegais é que a mágica não resolve ("fizzle").
    //
    // Com um alvo por spec os dois casos coincidiam e um contador só bastava.
    // Com faixa (`up to two`) eles se separam em três situações distintas:
    // escolheu nenhum (não há alvo, CR 608.2b não se aplica e a mágica
    // resolve), escolheu alguns e parte sobrou (resolve fazendo o que dá),
    // escolheu alguns e nenhum sobrou (contra-alvo-ilegal, não resolve).
    let mut chose_any = false;
    let mut any_legal = false;
    let mut effective = item.targets.clone();
    for (spec, base) in specs.iter().zip(crate::ir::target_slot_bases(&specs)) {
        for slot in base..base + spec.slots() {
            let Some(target) = effective.get(slot).copied() else {
                continue;
            };
            // Posição vazia é escolha de não alvejar, não alvo perdido.
            if target.is_empty() {
                continue;
            }
            chose_any = true;
            if query::target_still_legal(game, target, spec, &ctx) {
                any_legal = true;
            } else {
                // Posição preservada: `ObjRef::Target(i)` indexa por posição,
                // então remover encolheria a lista e apontaria para o alvo
                // errado.
                effective[slot] = TargetChoice::EMPTY;
            }
        }
    }
    // Item sem alvo nenhum escolhido só é malformado se algum spec exigia
    // alvo — aí não há como ter chegado à pilha legalmente e ele some.
    let exigia_alvo = specs.iter().any(|s| s.min_count() > 0);
    ctx.targets = effective;

    if (chose_any && !any_legal) || (!chose_any && exigia_alvo) {
        fizzle(game, &item);
        return;
    }

    match item.kind.clone() {
        StackItemKind::Spell { object } => resolve_spell(game, &item, object, &mut ctx),
        StackItemKind::CopiedSpell { source_card, .. } => {
            resolve_copy(game, &item, source_card, &mut ctx)
        }
        StackItemKind::ActivatedAbility { source, index } => {
            resolve_activated(game, &item, source, index, &mut ctx)
        }
        StackItemKind::TriggeredAbility { source, index } => {
            resolve_triggered(game, &item, source, index, &mut ctx)
        }
    }
}

fn resolve_spell(game: &mut Game, item: &StackItem, object: ObjectId, ctx: &mut EvalCtx) {
    let db = Arc::clone(&game.db);
    let Some(def) = db.face(item.card, item.face) else {
        game.state.push_log(
            format!("{object}: mágica sem definição, removida da pilha"),
            Some(item.controller),
        );
        return;
    };
    let name = def.name.clone();
    let effect = def.spell_effect.clone();

    if is_permanent_spell(game, object, def) {
        // CR 608.3 — mágica de permanente resolve entrando no campo de batalha.
        // A face vem junto: `turn::move_object` preserva a face vinda da pilha
        // (CR 712.11), que é o que faz a face de trás de uma MDFC entrar de
        // trás e não de frente.
        //
        // CR 107.3b — o X desta mágica precisa sobreviver até a substituição
        // de entrada (`replacement::apply_one`) resolver "~ enters with X
        // counters", e `move_object` não tem parâmetro para isso — ver o
        // comentário de `Game::pending_enter_x` para o porquê de ir pelo
        // canal lateral em vez de mudar a assinatura. Limpo logo depois de
        // `move_object` retornar, tenha a substituição consumido o valor ou
        // não: nenhuma entrada futura pode herdar o X desta mágica.
        game.pending_enter_x = Some((object, ctx.x));
        turn::move_object(game, object, ZoneId::BATTLEFIELD);
        game.pending_enter_x = None;
        if let Some(e) = effect {
            resolve::resolve_effect(game, &e, ctx);
        }
    } else {
        if let Some(e) = effect {
            resolve::resolve_effect(game, &e, ctx);
        }
        // CR 715.3d — a aventura é exilada em vez de ir para o cemitério, e o
        // dono passa a poder lançar a criatura de lá. O destino é diferente do
        // de qualquer outro feitiço, então a marca tem de ser posta **depois**
        // do movimento: `reset_for_zone_change` limpa tudo que veio antes.
        let owner = game
            .state
            .object(object)
            .map(|o| o.owner)
            .unwrap_or(item.controller);
        if db.face_goes_on_adventure(item.card, item.face) {
            turn::move_object(game, object, ZoneId::EXILE);
            if let Some(o) = game.state.object_mut(object) {
                o.on_adventure = true;
            }
            game.state
                .push_log(format!("{name} vai para a aventura"), Some(item.controller));
        } else {
            // CR 608.2m — instantâneo e feitiço vão ao cemitério do dono,
            // exceto quando o flashback troca esse destino pelo exílio.
            turn::move_object(game, object, spell_destination(game, object, owner));
        }
    }

    game.state.emit(GameEvent::SpellResolved { object });
    game.push_event(MatchEvent::SpellResolved { card: object });
    game.state
        .push_log(format!("{name} resolve"), Some(item.controller));
}

/// CR 707.10 — a cópia resolve como a original e depois deixa de existir; ela
/// nunca esteve em zona alguma, então não há movimento a fazer.
fn resolve_copy(
    game: &mut Game,
    item: &StackItem,
    source_card: crate::ids::CardDefId,
    ctx: &mut EvalCtx,
) {
    let db = Arc::clone(&game.db);
    // CR 707.10 — a cópia copia a face que a original tinha virada para cima.
    let Some(def) = db.face(source_card, item.face) else {
        game.state
            .push_log("cópia sem definição: removida da pilha", Some(item.controller));
        return;
    };
    let name = def.name.clone();
    if let Some(effect) = def.spell_effect.clone() {
        resolve::resolve_effect(game, &effect, ctx);
    }
    game.state
        .push_log(format!("cópia de {name} resolve"), Some(item.controller));
}

fn resolve_activated(
    game: &mut Game,
    item: &StackItem,
    source: ObjectId,
    index: u16,
    ctx: &mut EvalCtx,
) {
    let Some(ability) = activated_ability(game, item, source, index) else {
        game.state.push_log(
            format!("habilidade {index} de {source} não existe mais: nada resolve"),
            Some(item.controller),
        );
        return;
    };
    let effect = ability.effect.clone();
    let text = ability.text.clone();
    resolve::resolve_effect(game, &effect, ctx);
    game.state
        .push_log(format!("resolve habilidade: {text}"), Some(item.controller));
}

fn resolve_triggered(
    game: &mut Game,
    item: &StackItem,
    source: ObjectId,
    index: u16,
    ctx: &mut EvalCtx,
) {
    // Cascade e Storm resolvem por caminho próprio (ver `push_cast_trigger`):
    // o procedimento de cada uma não cabe no vocabulário de `Effect`, então a
    // tradução não passa por `derived::triggered_from_ability` nem pelo `match`
    // genérico abaixo. A checagem lê a palavra-chave IMPRESSA — antes de
    // qualquer tradução — porque é ela, e só ela, que diz qual das duas é.
    if let Some(Ability::Keyword(keyword)) = ability_of_item(game, item, source, index) {
        match keyword {
            Keyword::Cascade => {
                resolve_cascade(game, item, source);
                return;
            }
            Keyword::Storm => {
                resolve_storm(game, item, ctx);
                return;
            }
            _ => {}
        }
    }

    let Some(ability) = triggered_ability(game, item, source, index) else {
        game.state.push_log(
            format!("gatilho {index} de {source} não existe mais: nada resolve"),
            Some(item.controller),
        );
        return;
    };

    // CR 603.4 — a condição de intervenção é checada de novo na resolução; se
    // falhar, a habilidade é removida da pilha sem fazer nada.
    if !query::eval_condition(game, &ability.intervening_if, ctx) {
        let text = ability.text.clone();
        game.state.push_log(
            format!("gatilho não resolve, condição falhou: {text}"),
            Some(item.controller),
        );
        return;
    }

    // CR 603.5 — a escolha de "você pode" acontece na resolução.
    if ability.optional && !item.optional_confirmed {
        // O nome da carta vai no PROMPT pela mesma razão de
        // `ask_targets_by_label`: um "Sim/Não" que não diz de qual carta é a
        // pergunta não é escolha, é sorteio com etapa extra. Numa mesa de
        // quatro em Commander vários gatilhos opcionais competem pela mesma
        // janela, e o texto de oráculo sozinho não identifica nenhum.
        //
        // Só dá para resolver DAQUI: `Request::ConfirmOptional` carrega uma
        // `String` e nada mais, e `resolve_top` já tirou o item da pilha
        // (`pop()`) antes desta pergunta — quando ela chega em
        // `mtg-server/src/human.rs` não sobrou nada em `game.state.stack`
        // para aquele arquivo consultar (ver o comentário de
        // `substituir_til`, que documenta o mesmo beco).
        //
        // O nome sai de `item.card`/`item.face`, e não de
        // `game.card_name(source)`, porque na RESOLUÇÃO a fonte pode já ter
        // saído do campo ou transformado — é a mesma razão pela qual `fire`
        // grava a face no item.
        let fonte = game
            .db
            .face(item.card, item.face)
            .map(|d| d.name.clone())
            .unwrap_or_else(|| game.card_name(source));
        let prompt = format!("{fonte}: {}", ability.text);
        let action = game.ask(Request::ConfirmOptional {
            player: item.controller,
            prompt,
        });
        if !matches!(action, Action::Confirm { yes: true }) {
            game.state
                .push_log("gatilho opcional recusado", Some(item.controller));
            return;
        }
    }

    let effect = ability.effect.clone();
    let text = ability.text.clone();
    resolve::resolve_effect(game, &effect, ctx);
    game.state
        .push_log(format!("resolve gatilho: {text}"), Some(item.controller));
}

/// CR 702.40a — Storm: copia a mágica uma vez por mágica lançada ANTES dela
/// neste turno (de qualquer jogador). A contagem foi capturada no INSTANTE do
/// lançamento (`push_cast_triggered_keywords`, dentro de `push_spell`) e
/// viaja em `item.trigger_ctx.amount` — recalcular aqui, na resolução, seria
/// tarde demais: um oponente pode ter lançado um instante em resposta ao
/// gatilho, e essa mágica não "estava lançada antes" da que tem storm.
///
/// Delega para `Effect::CopySpell` (já implementado em `resolve.rs`) porque a
/// cópia em si — criar o item, copiar alvos ou perguntar novos — não é nada
/// específico de Storm; o que É específico é só a contagem, e essa já chegou
/// pronta em `n`.
fn resolve_storm(game: &mut Game, item: &StackItem, ctx: &mut EvalCtx) {
    let n = item.trigger_ctx.amount.max(0);
    let source_name = game.card_name(item.kind.source());
    game.state.push_log(
        format!("Storm de {source_name}: {n} cópia(s) (CR 702.40a)"),
        Some(item.controller),
    );
    if n == 0 {
        return;
    }
    let effect = Effect::CopySpell {
        target: ObjRef::SelfObject,
        count: Value::Const(n),
        may_choose_new_targets: true,
    };
    resolve::resolve_effect(game, &effect, ctx);
}

/// CR 702.85a — Cascade: exila cartas do topo da biblioteca até achar uma
/// carta não-terreno com valor de mana MENOR que o desta mágica; você PODE
/// lançar aquela carta sem pagar o custo de mana; o resto vai para o fundo da
/// biblioteca em ordem aleatória.
///
/// Não passa por `resolve::resolve_effect`: não há vocabulário de `Effect`
/// para "exile até achar" nem para "lance sem pagar o custo" — os dois
/// pedem `Value`/`Effect` novos, mudança de `ir.rs` fora do escopo desta
/// rodada (ver a nota de módulo em `derived.rs`). O procedimento é escrito
/// aqui, direto, reusando o mesmo encanamento que uma mágica lançada pelo
/// jogador usa — `turn::move_object` para zona, `query::legal_targets` +
/// `pick_targets` para alvo (a mesma dupla de `prepare_trigger`, abaixo) e
/// `push_spell` para a pilha —, só sem o pagamento.
fn resolve_cascade(game: &mut Game, item: &StackItem, source: ObjectId) {
    let controller = item.controller;
    let limit = layers::characteristics(game, source).map(|c| c.mana_value).unwrap_or(0);
    let mut exiled: Vec<ObjectId> = Vec::new();
    let mut hit: Option<ObjectId> = None;

    // A biblioteca encolhe a cada volta (cada uma tira um objeto dela), então
    // o laço termina sozinho — sem teto explícito como em `replacement.rs`,
    // onde a MESMA habilidade poderia reaparecer para o mesmo evento.
    // CR 702.85a não diz nada sobre perder a partida aqui: exilar a
    // biblioteca inteira sem achar nada só termina a busca vazia, quando
    // `zone_objects` fica sem próximo objeto e o `while let` sai sozinho.
    while let Some(top) = turn::zone_objects(game, ZoneId::library(controller)).into_iter().next()
    {
        turn::move_object(game, top, ZoneId::EXILE);
        let qualifies = layers::characteristics(game, top)
            .is_some_and(|c| !c.type_line.is_land() && c.mana_value < limit);
        exiled.push(top);
        if qualifies {
            hit = Some(top);
            break;
        }
    }

    if let Some(card) = hit {
        if let Some(targets) = free_cast_targets(game, controller, card) {
            let name = game.card_name(card);
            let prompt = format!("lançar {name} sem pagar o custo de mana (Cascade, CR 702.85a)");
            let accepted = matches!(
                game.ask(Request::ConfirmOptional { player: controller, prompt }),
                Action::Confirm { yes: true }
            );
            if accepted {
                cast_without_paying(game, controller, card, targets);
                exiled.retain(|&o| o != card);
            }
        }
        // `free_cast_targets` devolvendo `None` significa que a carta achada
        // não tem alvo legal para um spec obrigatório (CR 601.2c): ela não
        // pode ser lançada, então Cascade nem oferece a escolha — a carta cai
        // no monte que volta ao fundo, junto com o que foi exilado e pulado.
    }
    bottom_in_random_order(game, controller, exiled);
}

/// Alvos para uma mágica lançada sem passar por `cast::cast_spell` — mesma
/// dupla `query::legal_targets` + `pick_targets` que [`prepare_trigger`] usa
/// para gatilho, aplicada a `spell_targets`. `None` quando algum spec
/// obrigatório não tem alvo legal: aí a carta não pode ser lançada (CR
/// 601.2c), e quem chama sabe que a oferta de Cascade não deve nem existir.
///
/// Limitação conhecida, documentada e não escondida: `ModalTargeted` não é
/// tratado — a carta achada por Cascade que for modal lançaria sem modo
/// escolhido (a mesma simplificação que `resolve_top` aceitaria de um item
/// sem `modes`). Nenhuma das 26 cartas do catálogo com Cascade cascateia
/// PARA um modal — Cascade olha a biblioteca, não o próprio efeito — então
/// isto não tira fidelidade de carta nenhuma hoje; é limite do que pode ser
/// achado, registrado para quando aparecer.
fn free_cast_targets(
    game: &mut Game,
    controller: PlayerId,
    object: ObjectId,
) -> Option<Vec<TargetChoice>> {
    let (card_id, face) = game.state.object(object).map(|o| (o.card, o.face))?;
    let specs = game.db.face(card_id, face)?.spell_targets.clone();
    let mut chosen: Vec<TargetChoice> = Vec::with_capacity(crate::ir::target_slot_count(&specs));
    for spec in &specs {
        let ctx = EvalCtx {
            source: Some(object),
            controller,
            targets: chosen.clone(),
            ..Default::default()
        };
        let candidates: Vec<TargetChoice> = query::legal_targets(game, spec, &ctx)
            .into_iter()
            .filter(|c| !chosen.contains(c))
            .collect();
        let group = pick_targets(game, controller, object, spec, &candidates)?;
        chosen.extend(group);
    }
    Some(chosen)
}

/// Move o objeto (já exilado por Cascade) para a pilha e o lança sem cobrar
/// custo algum — é literalmente o que "sem pagar o custo de mana" significa:
/// nenhum `cast::pay_cost_from` roda.
///
/// Ainda assim é um LANÇAMENTO de verdade, não uma cópia: emite
/// `GameEvent::SpellCast` (é o que faz Ímpeto/heroísmo reagir a ela) e soma em
/// `spells_cast_this_turn` (é o que faz um Storm cascateado ver esta mágica
/// como "lançada antes"). `push_spell` cuida do resto — inclusive de rodar
/// `push_cast_triggered_keywords` de novo, então uma carta achada por Cascade
/// que TAMBÉM tenha Cascade ou Storm encadeia pela mesma porta.
fn cast_without_paying(
    game: &mut Game,
    controller: PlayerId,
    object: ObjectId,
    targets: Vec<TargetChoice>,
) {
    turn::move_object(game, object, ZoneId::STACK);
    game.state.player_mut(controller).spells_cast_this_turn += 1;
    let name = game.card_name(object);
    game.state
        .push_log(format!("lança {name} sem pagar o custo (Cascade)"), Some(controller));
    game.state.emit(GameEvent::SpellCast { object, controller });
    let target_ids: Vec<ObjectId> = targets
        .iter()
        .filter_map(|t| match t {
            TargetChoice::Object(o) => Some(*o),
            TargetChoice::Player(_) => None,
        })
        .collect();
    game.push_event(MatchEvent::SpellCast { card: object, player: controller, targets: target_ids });
    push_spell(game, object, controller, targets, 0, Vec::new());
}

/// Embaralha e move para o fundo da biblioteca — CR 702.85a, "in a random
/// order". `game.rng` é o gerador determinístico da partida (mesma fonte que
/// `resolve::ask_color` e a mistura de baralho usam), então a mesma semente
/// reproduz a mesma ordem.
///
/// Diferente da ordem fixa que `replacement.rs::choose`/`choose_zone`
/// documentam para CR 616.1: ali nenhuma ordem muda o ESTADO final e por isso
/// a regra fixa (impressão na carta) substitui a pergunta. Aqui a ORDEM É o
/// resultado que a regra pede — "em ordem aleatória" — então o embaralho tem
/// de ser de verdade (Fisher-Yates), não uma convenção determinística.
fn bottom_in_random_order(game: &mut Game, controller: PlayerId, mut objects: Vec<ObjectId>) {
    if objects.len() > 1 {
        for i in (1..objects.len()).rev() {
            let j = game.rng.gen_range(0..=i);
            objects.swap(i, j);
        }
    }
    for obj in objects {
        // Biblioteca não é `Stack`/`Graveyard`: `turn::move_object` empurra
        // para o FUNDO por padrão (ver a nota de `move_object_inner`).
        turn::move_object(game, obj, ZoneId::library(controller));
    }
}

/// CR 608.2b — mágica sem alvo legal não resolve e vai direto ao cemitério.
fn fizzle(game: &mut Game, item: &StackItem) {
    let name = game
        .db
        .face(item.card, item.face)
        .map(|d| d.name.clone())
        .unwrap_or_else(|| "?".to_string());
    match item.kind {
        StackItemKind::Spell { object } => {
            game.state.push_log(
                format!("{name} não resolve: todos os alvos ficaram ilegais"),
                Some(item.controller),
            );
            game.state.emit(GameEvent::SpellCountered { object });
            game.push_event(MatchEvent::SpellCountered { card: object });
            let owner = game
                .state
                .object(object)
                .map(|o| o.owner)
                .unwrap_or(item.controller);
            // CR 702.34a — a troca de destino vale para qualquer saída da
            // pilha, não só para a resolução.
            turn::move_object(game, object, spell_destination(game, object, owner));
        }
        _ => {
            game.state.push_log(
                format!("habilidade de {name} não resolve: alvos ilegais"),
                Some(item.controller),
            );
            game.push_event(MatchEvent::Log {
                text: format!("{name}: habilidade removida por falta de alvo legal"),
            });
        }
    }
}

// ---------------------------------------------------------------------------
// Contra-magia
// ---------------------------------------------------------------------------

/// CR 701.5c — `true` quando o item é uma MÁGICA (ou cópia dela) cuja face diz
/// "não pode ser anulada" (`Keyword::CantBeCountered`). Habilidade não entra:
/// a restrição é da mágica, não de qualquer coisa que a mesma fonte ponha na
/// pilha depois.
///
/// `item.card`/`item.face` apontam para a definição certa nos dois casos —
/// `CopiedSpell` guarda `source_card`/a face original em vez de um id de
/// cópia (ver `resolve::copy_spell`), então uma cópia herda a restrição da
/// mágica copiada, como a característica copiável que ela é (CR 707.2).
fn spell_cant_be_countered(game: &Game, item: &StackItem) -> bool {
    if !matches!(item.kind, StackItemKind::Spell { .. } | StackItemKind::CopiedSpell { .. }) {
        return false;
    }
    game.db
        .face(item.card, item.face)
        .is_some_and(|def| def.has_keyword(&Keyword::CantBeCountered))
}

/// CR 701.5 — remove um item da pilha. Mágica anulada vai ao cemitério do dono;
/// habilidade anulada simplesmente deixa de existir.
pub fn counter_item(game: &mut Game, stack_id: ObjectId) {
    let Some(pos) = game.state.stack.iter().position(|i| i.id == stack_id) else {
        game.state
            .push_log(format!("{stack_id} não está na pilha: nada a anular"), None);
        return;
    };
    // CR 701.5c — checado ANTES de tirar o item da pilha, e aqui, no único
    // ponto do motor que remove item por anulação: `Effect::CounterSpell`
    // (mágica, incluindo o "unless_pays" de Ward) e qualquer habilidade que
    // um dia chame `counter_item` direto convergem para cá, então uma
    // checagem só cobre as duas fontes — "não pode ser anulada" nunca
    // distingue quem tentou.
    if spell_cant_be_countered(game, &game.state.stack[pos]) {
        let blocked = &game.state.stack[pos];
        let name = game
            .db
            .face(blocked.card, blocked.face)
            .map(|d| d.name.clone())
            .unwrap_or_else(|| "?".to_string());
        let controller = blocked.controller;
        game.state
            .push_log(format!("{name} não pode ser anulada"), Some(controller));
        return;
    }
    let item = game.state.stack.remove(pos);
    let name = game
        .db
        .face(item.card, item.face)
        .map(|d| d.name.clone())
        .unwrap_or_else(|| "?".to_string());

    match item.kind {
        StackItemKind::Spell { object } => {
            game.state
                .push_log(format!("{name} foi anulada"), Some(item.controller));
            game.state.emit(GameEvent::SpellCountered { object });
            game.push_event(MatchEvent::SpellCountered { card: object });
            let owner = game
                .state
                .object(object)
                .map(|o| o.owner)
                .unwrap_or(item.controller);
            turn::move_object(game, object, spell_destination(game, object, owner));
        }
        // CR 707.10 — cópia anulada some sem tocar em zona nenhuma.
        StackItemKind::CopiedSpell { .. } => {
            game.state
                .push_log(format!("cópia de {name} foi anulada"), Some(item.controller));
        }
        _ => {
            game.state.push_log(
                format!("habilidade de {name} foi anulada"),
                Some(item.controller),
            );
        }
    }
}

// ---------------------------------------------------------------------------
// Auxiliares
// ---------------------------------------------------------------------------

/// Especificações de alvo do item, na mesma ordem em que os alvos foram
/// escolhidos: primeiro os alvos fixos da habilidade, depois os alvos dos
/// modos escolhidos (CR 601.2b). A cauda modal é montada por
/// `Effect::modal_target_specs`, e é ela que `resolve` desfaz.
fn target_specs(game: &Game, item: &StackItem) -> Vec<TargetSpec> {
    let card = match &item.kind {
        StackItemKind::CopiedSpell { source_card, .. } => *source_card,
        _ => item.card,
    };
    let (mut specs, effect) = match &item.kind {
        StackItemKind::Spell { .. } | StackItemKind::CopiedSpell { .. } => {
            match game.db.face(card, item.face) {
                Some(def) => (def.spell_targets.clone(), def.spell_effect.clone()),
                None => (Vec::new(), None),
            }
        }
        StackItemKind::ActivatedAbility { source, index } => {
            match ability_of_item(game, item, *source, *index) {
                Some(Ability::Activated(a)) => (a.targets, Some(a.effect)),
                _ => (Vec::new(), None),
            }
        }
        StackItemKind::TriggeredAbility { source, index } => {
            match ability_of_item(game, item, *source, *index) {
                Some(Ability::Triggered(a)) => (a.targets, Some(a.effect)),
                // Mesma tradução de `triggered_ability`: gatilho derivado de
                // palavra-chave tem de declarar os alvos dele pela mesma porta,
                // senão `resolve_top` revalidaria uma lista vazia.
                Some(other) => match derived::triggered_from_ability(&other) {
                    Some(a) => (a.targets, Some(a.effect)),
                    None => (Vec::new(), None),
                },
                None => (Vec::new(), None),
            }
        }
    };
    if let Some(effect) = effect {
        specs.extend(effect.modal_target_specs(&item.modes));
    }
    specs
}

/// A habilidade que este item da pilha resolve, copiada.
///
/// A ficha vem primeiro porque ela não tem `CardDef`: `item.card` aponta para
/// um id que o catálogo não conhece, e a habilidade só existe no `TokenSpec`.
/// Lê-la do `ObjectState` funciona mesmo depois de a ficha ter deixado de
/// existir — CR 111.7 a tira das zonas, não do vetor de objetos —, o que é
/// justamente o caso de "{2}, {T}, sacrifique esta ficha".
///
/// Para carta, o par `(item.card, item.face)` continua mandando: é o retrato de
/// quando a habilidade foi ativada, e sobrevive à fonte mudar de face ou zona.
///
/// A cópia é deliberada: quem chama vai mutar o jogo em seguida.
fn ability_of_item(
    game: &Game,
    item: &StackItem,
    source: ObjectId,
    index: u16,
) -> Option<Ability> {
    let token_body = game
        .state
        .object(source)
        .and_then(|o| o.token_spec.as_deref())
        .map(|spec| spec.abilities.as_slice())
        .filter(|abilities| !abilities.is_empty());
    // Mesma regra de `Game::abilities_of`: ficha com corpo próprio é a
    // autoridade sobre ela inteira, e não só sobre os índices que preencheu.
    let printed: &[Ability] = match token_body {
        Some(abilities) => abilities,
        None => match game.db.face(item.card, item.face) {
            Some(def) => &def.abilities,
            None => &[],
        },
    };
    if let Some(ability) = printed.get(index as usize) {
        return Some(ability.clone());
    }
    // Índice além do impresso: habilidade CONCEDIDA inteira (CR 613.6, rodada
    // 17) — Aura/Equipamento que anexa a `source`, ou efeito de resolução com
    // duração travada. `Game::abilities_of`/`granted_abilities` sempre a
    // apendam DEPOIS das impressas (mesmo contrato de índice estável que
    // `cast::collect_activation_actions` usou para oferecer esta ativação em
    // primeiro lugar); sem este braço, o item ia para a pilha com um índice
    // válido na oferta e "habilidade X não existe mais" na resolução — a
    // ativação desaparecia em silêncio, sem pagar de volta o custo nem
    // avisar por que não fez nada.
    let granted_index = (index as usize).checked_sub(printed.len())?;
    game.granted_abilities(source).into_iter().nth(granted_index)
}

fn activated_ability(
    game: &Game,
    item: &StackItem,
    source: ObjectId,
    index: u16,
) -> Option<ActivatedAbility> {
    match ability_of_item(game, item, source, index)? {
        Ability::Activated(a) => Some(a),
        // CR 702.6a / 702.29a — a palavra-chave É a habilidade. O índice
        // guardado no item aponta para ela, e a tradução é a mesma que `cast`
        // usou para oferecer a ativação. Vale especialmente para ciclar, cuja
        // fonte já está no cemitério quando isto roda.
        other => derived::from_ability(&other).map(|d| d.ability),
    }
}

fn triggered_ability(
    game: &Game,
    item: &StackItem,
    source: ObjectId,
    index: u16,
) -> Option<TriggeredAbility> {
    match ability_of_item(game, item, source, index)? {
        Ability::Triggered(a) => Some(a),
        // CR 702.21b — a palavra-chave É o gatilho, pela mesma tradução que
        // `triggers` usou para dispará-lo. Sem esta linha o item de ward
        // chegaria à pilha e resolveria sem fazer nada.
        other => derived::triggered_from_ability(&other),
    }
}

/// Para onde a mágica vai ao deixar a pilha: cemitério do dono (CR 608.2m) ou
/// exílio, quando ela foi lançada por flashback (CR 702.34a).
///
/// A origem é lida de `state.last_known`, gravado por `turn::move_object` no
/// próprio lançamento. Sem esse registro o motor não teria como distinguir a
/// mesma carta lançada da mão da lançada do cemitério — e sem a distinção o
/// flashback voltaria ao cemitério e poderia ser pago de novo, para sempre.
fn spell_destination(game: &Game, object: ObjectId, owner: PlayerId) -> ZoneId {
    let veio_do_cemiterio = game
        .state
        .last_known
        .get(&object)
        .is_some_and(|last| last.zone.kind == crate::zone::ZoneKind::Graveyard);
    if veio_do_cemiterio && derived::has_flashback(&game.abilities_of(object)) {
        return ZoneId::EXILE;
    }
    ZoneId::graveyard(owner)
}

/// Tipo de permanente decide o destino da mágica ao resolver. A fonte de
/// verdade é `layers`; o tipo impresso só entra quando as camadas não têm o que
/// dizer sobre o objeto (por exemplo, objeto já removido).
fn is_permanent_spell(game: &Game, object: ObjectId, def: &CardDef) -> bool {
    match layers::characteristics(game, object) {
        Some(ch) => ch.type_line.is_permanent(),
        None => def.type_line.is_permanent(),
    }
}

// ---------------------------------------------------------------------------
// Testes
// ---------------------------------------------------------------------------

#[cfg(test)]
pub(crate) mod testkit {
    //! Fábrica mínima de partida para os testes dos módulos deste agente.

    // Fábrica de teste: `expect` aqui é o relatório de falha, não tratamento
    // de erro. Interno ao módulo para a produção seguir coberta pelo lint.
    #![allow(clippy::unwrap_used, clippy::expect_used)]
    use std::sync::Arc;

    use super::*;
    use crate::card::{CardDatabase, CardDef};
    use crate::engine::{FirstLegalAgent, GameConfig, PlayerConfig};
    use crate::ids::CardDefId;
    use crate::mana::ManaCost;
    use crate::types::{CardType, Rarity, TypeLine};

    pub fn card(id: u32, name: &str, types: Vec<CardType>) -> CardDef {
        CardDef {
            id: CardDefId(id),
            name: name.to_string(),
            mana_cost: ManaCost::FREE,
            type_line: TypeLine {
                supertypes: Vec::new(),
                types,
                subtypes: Vec::new(),
            },
            color_override: None,
            power: Some(1),
            toughness: Some(1),
            loyalty: None,
            abilities: Vec::new(),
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

    /// Partida de duas pessoas com deck de 12 cópias da primeira carta e
    /// mulligan desligado — nenhuma decisão acontece na montagem.
    pub fn game_with(cards: Vec<CardDef>) -> Game {
        let mut db = CardDatabase::new(cards);
        db.reindex();
        let deck: Vec<CardDefId> = (0..12).map(|_| CardDefId(0)).collect();
        let players = vec![
            PlayerConfig { name: "A".into(), deck: deck.clone(), commander: None },
            PlayerConfig { name: "B".into(), deck, commander: None },
        ];
        let agents: Vec<Box<dyn crate::engine::Agent>> =
            vec![Box::new(FirstLegalAgent), Box::new(FirstLegalAgent)];
        let config = GameConfig { allow_mulligan: false, ..Default::default() };
        match Game::new(Arc::new(db), players, agents, config, 42) {
            Ok(g) => g,
            Err(e) => panic!("montagem de partida de teste falhou: {e}"),
        }
    }

    /// Partida de `count` jogadores (nomes `P0`..`Pn`), todos com o mesmo deck e
    /// com o agente que sempre escolhe a primeira ação legal.
    pub fn game_with_players(cards: Vec<CardDef>, count: usize) -> Game {
        let agents: Vec<Box<dyn crate::engine::Agent>> = (0..count)
            .map(|_| Box::new(FirstLegalAgent) as Box<dyn crate::engine::Agent>)
            .collect();
        game_with_agents(cards, agents)
    }

    /// Igual a `game_with_players`, mas com agentes escolhidos pelo teste — a
    /// quantidade de agentes define a quantidade de jogadores.
    pub fn game_with_agents(
        cards: Vec<CardDef>,
        agents: Vec<Box<dyn crate::engine::Agent>>,
    ) -> Game {
        let mut db = CardDatabase::new(cards);
        db.reindex();
        let deck: Vec<CardDefId> = (0..12).map(|_| CardDefId(0)).collect();
        let players: Vec<PlayerConfig> = (0..agents.len())
            .map(|i| PlayerConfig { name: format!("P{i}"), deck: deck.clone(), commander: None })
            .collect();
        let config = GameConfig { allow_mulligan: false, ..Default::default() };
        match Game::new(Arc::new(db), players, agents, config, 42) {
            Ok(g) => g,
            Err(e) => panic!("montagem de partida de teste falhou: {e}"),
        }
    }

    /// Coloca um objeto qualquer no campo de batalha, devolvendo seu id.
    pub fn put_on_battlefield(game: &mut Game, owner: PlayerId) -> ObjectId {
        let id = turn::zone_objects(game, ZoneId::library(owner))
            .first()
            .copied()
            .expect("biblioteca de teste vazia");
        turn::move_object(game, id, ZoneId::BATTLEFIELD);
        game.state.event_queue.clear();
        id
    }

    pub fn trigger_item(id: ObjectId, source: ObjectId, controller: PlayerId) -> StackItem {
        StackItem {
            id,
            kind: StackItemKind::TriggeredAbility { source, index: 0 },
            controller,
            card: CardDefId(0),
            face: 0,
            targets: Vec::new(),
            x_value: 0,
            modes: Vec::new(),
            trigger_ctx: TriggerContext::default(),
            remembered: Vec::new(),
            optional_confirmed: true,
        }
    }
}

#[cfg(test)]
mod tests {
    // `unwrap`/`expect` em teste e idiomatico: o teste PRECISA explodir quando
    // a premissa falha. O atributo e interno ao modulo de teste, e nao do
    // arquivo, para o codigo de producao acima seguir coberto pelo lint.
    #![allow(clippy::unwrap_used, clippy::expect_used)]
    use super::testkit::*;
    use super::*;
    use crate::card::{ReplacementAbility, ReplacementEvent};
    use crate::ir::{Selector, TargetKind};
    use crate::types::{CardType, CounterKind};

    fn spell_card_with_target() -> Vec<CardDef> {
        let mut land = card(0, "Terreno de Teste", vec![CardType::Land]);
        land.power = None;
        land.toughness = None;
        let mut bolt = card(1, "Raio de Teste", vec![CardType::Instant]);
        bolt.power = None;
        bolt.toughness = None;
        bolt.spell_targets = vec![TargetSpec::single(TargetKind::Object(Selector::creatures()), "alvo de criatura")];
        vec![land, bolt]
    }

    #[test]
    fn magica_sem_alvo_legal_nao_resolve_e_vai_ao_cemiterio() {
        let mut game = game_with(spell_card_with_target());
        let owner = PlayerId::P0;
        let spell = put_on_battlefield(&mut game, owner);
        // Coloca a carta na pilha como se tivesse sido lançada com um alvo que
        // já não existe — nenhum objeto tem o id NONE.
        turn::move_object(&mut game, spell, ZoneId::STACK);
        if let Some(o) = game.state.object_mut(spell) {
            o.card = crate::ids::CardDefId(1);
        }
        push_spell(
            &mut game,
            spell,
            owner,
            vec![TargetChoice::Object(ObjectId::NONE)],
            0,
            Vec::new(),
        );
        assert_eq!(game.state.stack.len(), 1);

        resolve_top(&mut game);

        assert!(game.state.stack.is_empty(), "a pilha deveria esvaziar");
        let graveyard = turn::zone_objects(&game, ZoneId::graveyard(owner));
        assert!(graveyard.contains(&spell), "mágica sem alvo vai ao cemitério");
        assert!(
            game.state
                .event_queue
                .iter()
                .any(|e| matches!(e, GameEvent::SpellCountered { .. })),
            "fizzle precisa emitir SpellCountered"
        );
        assert!(
            !game
                .state
                .event_queue
                .iter()
                .any(|e| matches!(e, GameEvent::SpellResolved { .. })),
            "mágica que não resolve não pode emitir SpellResolved"
        );
    }

    /// Criatura com `EntersWithCounters(PlusOnePlusOne, Value::X)`, no molde de
    /// Benevolent Hydra / Apocalypse Hydra: "~ enters the battlefield with X
    /// +1/+1 counters on it."
    fn hydra_de_teste() -> CardDef {
        let mut hydra = card(1, "Hidra de Teste", vec![CardType::Creature]);
        hydra.abilities.push(Ability::Replacement(ReplacementAbility {
            event: ReplacementEvent::EntersWithCounters(CounterKind::PlusOnePlusOne, Value::X),
            replacement: Effect::Nothing,
            text: "~ enters the battlefield with X +1/+1 counters on it.".to_string(),
        }));
        hydra
    }

    #[test]
    fn x_da_magica_lancada_chega_aos_marcadores_de_entrada_cr_107_3b() {
        // Prova a costura inteira: stack.rs (x_value no EvalCtx) ->
        // Game::pending_enter_x -> replacement.rs::apply_one -> o permanente
        // tem os marcadores certos DEPOIS de resolver, não só o IR certo.
        let mut land = card(0, "Terreno de Teste", vec![CardType::Land]);
        land.power = None;
        land.toughness = None;
        let mut game = game_with(vec![land, hydra_de_teste()]);
        let owner = PlayerId::P0;

        // Mesmo truque de `magica_sem_alvo_legal_nao_resolve_e_vai_ao_cemiterio`:
        // pega um objeto de teste já existente, força a zona da pilha e troca a
        // definição para a hidra antes de empurrar como mágica lançada com X=4.
        let spell = put_on_battlefield(&mut game, owner);
        turn::move_object(&mut game, spell, ZoneId::STACK);
        if let Some(o) = game.state.object_mut(spell) {
            o.card = crate::ids::CardDefId(1);
        }
        push_spell(&mut game, spell, owner, Vec::new(), 4, Vec::new());

        resolve_top(&mut game);

        let battlefield = turn::zone_objects(&game, ZoneId::BATTLEFIELD);
        assert!(battlefield.contains(&spell), "a hidra precisa ter resolvido para o campo");
        assert_eq!(
            game.state.object(spell).map(|o| o.counter(&CounterKind::PlusOnePlusOne)),
            Some(4),
            "X=4 no lançamento precisa virar 4 marcadores +1/+1 na entrada"
        );
    }

    #[test]
    fn hidra_que_entra_sem_ter_sido_lancada_tem_x_zero_cr_107_3b() {
        // CR 107.3b — permanente que entra SEM ter sido lançado (reanimado,
        // colocado por efeito, copiado) tem X = 0. Aqui isso é literal: o
        // objeto vai direto da biblioteca para o campo por `turn::move_object`,
        // nunca passa por `push_spell`/`resolve_spell`, então
        // `Game::pending_enter_x` nunca é escrito e o `EvalCtx::default()` de
        // `apply_one` fica em 0. Sem este teste, herdar X de outra fonte por
        // engano faria a hidra entrar com contador demais em silêncio.
        let mut land = card(0, "Terreno de Teste", vec![CardType::Land]);
        land.power = None;
        land.toughness = None;
        let mut game = game_with(vec![land, hydra_de_teste()]);
        let owner = PlayerId::P0;

        let obj = turn::zone_objects(&game, ZoneId::library(owner))
            .first()
            .copied()
            .expect("biblioteca de teste vazia");
        if let Some(o) = game.state.object_mut(obj) {
            o.card = crate::ids::CardDefId(1);
        }
        turn::move_object(&mut game, obj, ZoneId::BATTLEFIELD);

        let battlefield = turn::zone_objects(&game, ZoneId::BATTLEFIELD);
        assert!(battlefield.contains(&obj), "a hidra precisa ter entrado no campo");
        assert_eq!(
            game.state.object(obj).map(|o| o.counter(&CounterKind::PlusOnePlusOne)),
            Some(0),
            "entrada sem lançamento precisa ter X=0 (CR 107.3b), nunca herdar X alheio"
        );
    }

    #[test]
    fn gatilhos_entram_na_pilha_em_ordem_apnap() {
        let mut game = game_with(vec![card(0, "Peça", vec![CardType::Creature])]);
        game.state.active_player = PlayerId::P1;
        let source_a = put_on_battlefield(&mut game, PlayerId::P0);
        let source_b = put_on_battlefield(&mut game, PlayerId::P1);

        // Ordem de disparo propositalmente ao contrário da APNAP.
        game.state.pending_triggers = vec![
            trigger_item(ObjectId(9000), source_a, PlayerId::P0),
            trigger_item(ObjectId(9001), source_b, PlayerId::P1),
        ];

        put_triggers_on_stack(&mut game);

        let ids: Vec<ObjectId> = game.state.stack.iter().map(|i| i.id).collect();
        assert_eq!(
            ids,
            vec![ObjectId(9001), ObjectId(9000)],
            "o jogador ativo (P1) põe o gatilho dele primeiro"
        );
        // Último a entrar é o topo, logo resolve antes.
        assert_eq!(peek(&game).map(|i| i.id), Some(ObjectId(9000)));
    }

    #[test]
    fn apnap_com_quatro_jogadores_ordena_gatilhos() {
        let mut game = game_with_players(vec![card(0, "Peça", vec![CardType::Creature])], 4);
        // Ativo no meio da mesa: a ordem correta dá a volta e não é a ordem dos
        // ids nem a ordem de disparo.
        game.state.active_player = PlayerId(2);
        let sources: Vec<ObjectId> = (0..4)
            .map(|i| put_on_battlefield(&mut game, PlayerId(i)))
            .collect();

        // Ordem de disparo propositalmente embaralhada.
        game.state.pending_triggers = vec![
            trigger_item(ObjectId(9000), sources[1], PlayerId(1)),
            trigger_item(ObjectId(9001), sources[3], PlayerId(3)),
            trigger_item(ObjectId(9002), sources[0], PlayerId(0)),
            trigger_item(ObjectId(9003), sources[2], PlayerId(2)),
        ];

        assert!(
            put_triggers_on_stack(&mut game),
            "os quatro gatilhos tinham que entrar na pilha"
        );

        let controllers: Vec<PlayerId> = game.state.stack.iter().map(|i| i.controller).collect();
        assert_eq!(
            controllers,
            vec![PlayerId(2), PlayerId(3), PlayerId(0), PlayerId(1)],
            "CR 101.4: ativo primeiro, depois os não-ativos em ordem de turno"
        );
        let Some(top) = peek(&game) else {
            panic!("a pilha ficou vazia depois de colocar quatro gatilhos");
        };
        assert_eq!(
            top.controller,
            PlayerId(1),
            "o último a entrar é o topo, logo resolve primeiro"
        );
    }

    #[test]
    fn opcoes_de_ordem_de_gatilho_sao_permutacoes_limitadas() {
        let two = trigger_order_options(&[ObjectId(1), ObjectId(2)]);
        assert_eq!(two.len(), 2);
        assert_eq!(
            two[0],
            Action::OrderTriggers { order: vec![ObjectId(1), ObjectId(2)] }
        );
        assert_eq!(
            two[1],
            Action::OrderTriggers { order: vec![ObjectId(2), ObjectId(1)] }
        );

        let many: Vec<ObjectId> = (0..8).map(ObjectId).collect();
        let opts = trigger_order_options(&many);
        assert_eq!(opts.len(), MAX_TRIGGER_ORDERS, "teto de permutações respeitado");
        for (i, a) in opts.iter().enumerate() {
            assert!(
                !opts[i + 1..].contains(a),
                "permutações não podem repetir"
            );
        }
    }

    // -----------------------------------------------------------------------
    // CR 603.3d — alvo de gatilho é escolhido pelo CONTROLADOR
    // -----------------------------------------------------------------------

    /// O IR do gatilho de manutenção de Nath of the Gilt-Leaf, copiado
    /// verbatim da coluna `definition` de `data/catalog.db` (28/08/2026).
    ///
    /// É fixture e não leitura do banco de propósito: o banco não viaja no git
    /// (só a árvore principal o tem), então um teste que o lesse passaria a
    /// depender de qual árvore o roda. O que importa provar é que o motor
    /// executa o IR que o compilador de oráculo REALMENTE gravou — e é este,
    /// letra por letra. Note `optional: true` e o alvo `Player: Opponents`: o
    /// compilador está certo, e a mesa 2 mostrou o defeito depois dele.
    const NATH_UPKEEP_IR: &str = r#"{"Triggered":{
        "trigger":{"BeginningOfUpkeep":"You"},
        "intervening_if":"Always",
        "targets":[{"kind":{"Player":"Opponents"},"description":"target opponent","min":1,"max":1}],
        "effect":{"Discard":{"count":{"Const":1},"player":{"Target":0},"filter":"Any","random":true}},
        "optional":true,
        "once_per_turn":false,
        "triggers_from_graveyard":false,
        "text":"At the beginning of your upkeep, you may have target opponent discard a card at random"
    }}"#;

    fn nath_card() -> Vec<CardDef> {
        let ability: Ability = match serde_json::from_str(NATH_UPKEEP_IR) {
            Ok(a) => a,
            Err(e) => panic!("o IR de Nath não desserializa: {e}"),
        };
        let mut c = card(0, "Nath of the Gilt-Leaf", vec![CardType::Creature]);
        c.abilities = vec![ability];
        vec![c]
    }

    /// Agente que registra tudo que lhe perguntam e, diante de uma escolha
    /// indexada, responde sempre o ÚLTIMO índice.
    ///
    /// As duas metades são o teste: o registro prova que a pergunta existiu, e
    /// responder o último (nunca o primeiro) separa "o jogador escolheu" de "o
    /// motor pegou o primeiro candidato", que é exatamente o defeito. Se o
    /// motor voltar a decidir sozinho, ele acerta P0 e o teste acusa.
    #[derive(Clone, Default)]
    struct Interrogado(std::sync::Arc<std::sync::Mutex<Vec<Request>>>);

    impl crate::engine::Agent for Interrogado {
        fn name(&self) -> &str {
            "interrogado"
        }
        fn decide(&mut self, _game: &Game, request: &Request, legal: &[Action]) -> Action {
            if let Ok(mut log) = self.0.lock() {
                log.push(request.clone());
            }
            if let Request::ChooseModes { options, .. } = request {
                let ultimo = options.len().saturating_sub(1) as u8;
                if let Some(a) = legal.iter().find(|a| {
                    matches!(a, Action::ChooseModes { modes } if modes.first().copied() == Some(ultimo))
                }) {
                    return a.clone();
                }
            }
            legal.first().cloned().unwrap_or(Action::PassPriority)
        }
    }

    /// Agente que registra tudo que lhe perguntam e RECUSA todo "você pode".
    ///
    /// Existe para a metade oposta de `Interrogado`: aceitar a recusa e
    /// executar o efeito assim mesmo seria a mesma mentira do defeito
    /// original, só invertida — um "may" que não obedece à resposta é um
    /// botão que não dispara nada.
    #[derive(Clone, Default)]
    struct Recusa(std::sync::Arc<std::sync::Mutex<Vec<Request>>>);

    impl crate::engine::Agent for Recusa {
        fn name(&self) -> &str {
            "recusa"
        }
        fn decide(&mut self, _game: &Game, request: &Request, legal: &[Action]) -> Action {
            if let Ok(mut log) = self.0.lock() {
                log.push(request.clone());
            }
            if matches!(request, Request::ConfirmOptional { .. }) {
                return Action::Confirm { yes: false };
            }
            if let Request::ChooseModes { options, .. } = request {
                let ultimo = options.len().saturating_sub(1) as u8;
                if let Some(a) = legal.iter().find(|a| {
                    matches!(a, Action::ChooseModes { modes } if modes.first().copied() == Some(ultimo))
                }) {
                    return a.clone();
                }
            }
            legal.first().cloned().unwrap_or(Action::PassPriority)
        }
    }

    /// Mesa de quatro com Nath no campo de P3, `p3` no assento dele e o
    /// gatilho de manutenção AINDA NÃO disparado.
    fn mesa_de_nath(p3: Box<dyn crate::engine::Agent>) -> Game {
        let agents: Vec<Box<dyn crate::engine::Agent>> = vec![
            Box::new(crate::engine::FirstLegalAgent),
            Box::new(crate::engine::FirstLegalAgent),
            Box::new(crate::engine::FirstLegalAgent),
            p3,
        ];
        let mut game = game_with_agents(nath_card(), agents);
        put_on_battlefield(&mut game, PlayerId(3));
        game.state.active_player = PlayerId(3);
        game.state.pending_triggers.clear();
        game
    }

    /// Contagem de cartas na mão dos quatro — a mesma medida que
    /// `docs/partidas/mesa-2.md` usou para dizer que nada tinha acontecido.
    fn maos(game: &Game) -> Vec<usize> {
        (0..4)
            .map(|i| turn::zone_objects(game, ZoneId::hand(PlayerId(i as u8))).len())
            .collect()
    }

    /// Mesa de quatro com Nath no campo de P3 e o gatilho de manutenção dele
    /// já na pilha. Devolve a partida e o registro de perguntas feitas a P3.
    fn mesa_com_gatilho_de_nath() -> (Game, std::sync::Arc<std::sync::Mutex<Vec<Request>>>) {
        let interrogado = Interrogado::default();
        let registro = std::sync::Arc::clone(&interrogado.0);
        let mut game = mesa_de_nath(Box::new(interrogado));

        game.state.event_queue = vec![GameEvent::StepBegan { step: crate::event::Step::Upkeep }];
        super::super::triggers::collect(&mut game);
        assert_eq!(
            game.state.pending_triggers.len(),
            1,
            "a manutenção de quem controla Nath tem que disparar o gatilho"
        );
        put_triggers_on_stack(&mut game);
        (game, registro)
    }

    /// Defeito da mesa 2 (seed 202, turno 24): o gatilho ia para a pilha com
    /// `targetPlayers:[0]` — o primeiro oponente — sem uma única pergunta ao
    /// assento manual. Com três oponentes vivos, escolher o alvo é decisão do
    /// controlador (CR 603.3d), não do motor.
    #[test]
    fn gatilho_com_alvo_de_jogador_pergunta_ao_controlador() {
        let (game, registro) = mesa_com_gatilho_de_nath();

        let perguntas = match registro.lock() {
            Ok(p) => p.clone(),
            Err(e) => panic!("registro de perguntas envenenado: {e}"),
        };
        let Some(Request::ChooseModes { options, prompt, choose, .. }) = perguntas
            .iter()
            .find(|r| matches!(r, Request::ChooseModes { .. }))
            .cloned()
        else {
            panic!(
                "o controlador nunca foi perguntado qual oponente é o alvo; \
                 perguntas feitas: {perguntas:?}"
            );
        };
        assert_eq!(options.len(), 3, "os três oponentes são candidatos");
        assert_eq!(choose, 1, "o spec é de um alvo só");
        for oponente in ["P0", "P1", "P2"] {
            assert!(
                prompt.contains(oponente),
                "o prompt precisa nomear {oponente}: um menu que não diz quem é \
                 o alvo não é escolha. Prompt: {prompt}"
            );
        }
        assert!(
            prompt.contains("Nath of the Gilt-Leaf"),
            "o prompt precisa dizer de qual carta é a pergunta. Prompt: {prompt}"
        );

        let Some(item) = peek(&game) else {
            panic!("o gatilho não chegou à pilha")
        };
        assert_eq!(
            item.targets,
            vec![TargetChoice::Player(PlayerId(2))],
            "o alvo é o que o controlador escolheu (o último oponente), e não \
             o primeiro candidato que o motor encontrou"
        );
    }

    /// A outra metade da mesma regra: aceitar a escolha e não executá-la seria
    /// só trocar de mentira. O oponente escolhido descarta, e apenas ele.
    #[test]
    fn alvo_escolhido_no_gatilho_e_quem_de_fato_descarta() {
        let (mut game, _registro) = mesa_com_gatilho_de_nath();
        let maos = |g: &Game| -> Vec<usize> {
            (0..4)
                .map(|i| turn::zone_objects(g, ZoneId::hand(PlayerId(i as u8))).len())
                .collect()
        };
        let antes = maos(&game);

        resolve_top(&mut game);

        let depois = maos(&game);
        assert_eq!(
            depois[2],
            antes[2] - 1,
            "P2 foi o alvo escolhido: é a mão dele que encolhe (antes {antes:?}, depois {depois:?})"
        );
        for outro in [0usize, 1, 3] {
            assert_eq!(
                depois[outro], antes[outro],
                "ninguém além do alvo descarta (jogador {outro}; antes {antes:?}, depois {depois:?})"
            );
        }
    }

    /// A OUTRA pergunta do achado 1 de `docs/partidas/mesa-2.md`: o "you may".
    ///
    /// O relatório diz que ela nunca chegou ao assento manual. O log da
    /// própria partida (`target/partidas/m2/log.txt`, `seq":42`) mostra que
    /// chegou — com "Sim"/"Não" e tudo. O que ele NÃO diz é de qual carta é a
    /// pergunta: o prompt era o texto de oráculo cru, sem nome nenhum, e numa
    /// mesa de quatro isso é indistinguível de qualquer outro gatilho
    /// opcional na mesma janela.
    #[test]
    fn o_voce_pode_pergunta_e_diz_de_qual_carta_e() {
        let (mut game, registro) = mesa_com_gatilho_de_nath();

        resolve_top(&mut game);

        let perguntas = match registro.lock() {
            Ok(p) => p.clone(),
            Err(e) => panic!("registro de perguntas envenenado: {e}"),
        };
        let Some(Request::ConfirmOptional { prompt, player }) = perguntas
            .iter()
            .find(|r| matches!(r, Request::ConfirmOptional { .. }))
            .cloned()
        else {
            panic!(
                "CR 603.5: um gatilho 'you may' tem que perguntar na resolução; \
                 perguntas feitas: {perguntas:?}"
            );
        };
        assert_eq!(player, PlayerId(3), "quem decide o 'você pode' é o controlador");
        assert!(
            prompt.contains("Nath of the Gilt-Leaf"),
            "o Sim/Não precisa dizer de qual carta é a pergunta: {prompt}"
        );
        assert!(
            prompt.contains("discard a card at random"),
            "o texto da habilidade não pode sumir do prompt: {prompt}"
        );
    }

    /// A recusa é obedecida. Um "você pode" que descarta mesmo com "Não" é o
    /// mesmo defeito do achado 1 pelo avesso — a mesa mentindo sobre o que a
    /// decisão do jogador vale.
    #[test]
    fn recusar_o_voce_pode_nao_faz_ninguem_descartar() {
        let recusa = Recusa::default();
        let registro = std::sync::Arc::clone(&recusa.0);
        let mut game = mesa_de_nath(Box::new(recusa));
        game.state.event_queue = vec![GameEvent::StepBegan { step: crate::event::Step::Upkeep }];
        super::super::triggers::collect(&mut game);
        put_triggers_on_stack(&mut game);
        let antes = maos(&game);

        resolve_top(&mut game);

        let perguntas = match registro.lock() {
            Ok(p) => p.clone(),
            Err(e) => panic!("registro de perguntas envenenado: {e}"),
        };
        assert!(
            perguntas
                .iter()
                .any(|r| matches!(r, Request::ConfirmOptional { .. })),
            "sem a pergunta não há recusa para obedecer: {perguntas:?}"
        );
        assert_eq!(
            maos(&game),
            antes,
            "recusado o 'você pode', nenhuma mão pode encolher"
        );
    }

    /// O caminho de VERDADE, o mesmo que a mesa 2 percorreu: o passo de
    /// manutenção começa, o gatilho vai para a pilha na próxima prioridade
    /// (CR 603.3) e resolve dentro do laço de prioridade — nada montado à mão.
    ///
    /// Os testes acima chamam `resolve_top` direto; este prova que a corrente
    /// inteira fecha sozinha, que é o que faltava para dizer que a mecânica de
    /// Nath funciona numa partida e não só no módulo.
    #[test]
    fn manutencao_de_nath_resolve_sozinha_no_laco_de_prioridade() {
        let interrogado = Interrogado::default();
        let registro = std::sync::Arc::clone(&interrogado.0);
        let mut game = mesa_de_nath(Box::new(interrogado));
        let antes = maos(&game);

        // O que `turn::run_step` faz num passo de manutenção, com as duas
        // funções públicas que ele usa.
        game.state.step = crate::event::Step::Upkeep;
        game.state.event_queue.push(GameEvent::StepBegan { step: crate::event::Step::Upkeep });
        super::super::triggers::fire_step_triggers(&mut game);
        turn::give_priority(&mut game);

        let perguntas = match registro.lock() {
            Ok(p) => p.clone(),
            Err(e) => panic!("registro de perguntas envenenado: {e}"),
        };
        assert!(
            perguntas
                .iter()
                .any(|r| matches!(r, Request::ChooseModes { .. })),
            "o alvo tem que ser perguntado ao controlador (CR 603.3d): {perguntas:?}"
        );
        assert!(
            perguntas
                .iter()
                .any(|r| matches!(r, Request::ConfirmOptional { .. })),
            "o 'você pode' tem que ser perguntado na resolução (CR 603.5): {perguntas:?}"
        );
        assert!(
            game.state.stack.is_empty(),
            "o gatilho não pode ficar pendurado na pilha ao fim do passo"
        );
        let depois = maos(&game);
        assert_eq!(
            depois[2],
            antes[2] - 1,
            "P2 foi o oponente escolhido: é a mão dele que encolhe \
             (antes {antes:?}, depois {depois:?})"
        );
        for outro in [0usize, 1, 3] {
            assert_eq!(
                depois[outro], antes[outro],
                "ninguém além do alvo descarta (jogador {outro}; antes {antes:?}, depois {depois:?})"
            );
        }
    }

    #[test]
    fn ids_de_item_de_pilha_nao_colidem() {
        let mut game = game_with(vec![card(0, "Peça", vec![CardType::Creature])]);
        let first = reserve_stack_id(&game);
        game.state
            .pending_triggers
            .push(trigger_item(first, ObjectId(0), PlayerId::P0));
        let second = reserve_stack_id(&game);
        assert_ne!(first, second);
        assert!(!first.is_none() && !second.is_none());
    }
}
