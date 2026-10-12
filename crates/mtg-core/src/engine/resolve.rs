//! Interpretador do IR de efeitos (CR 608.2).
//!
//! Este módulo é a ponte entre a carta-como-dado (`ir::Effect`) e a mutação de
//! estado. Ele nunca decide *quem* é alvo nem *quanto* é um valor: isso vem de
//! `query`. Aqui só acontece o efeito em si, com os eventos correspondentes.
//!
//! Duas invariantes valem para todo o arquivo:
//!   - variante que não dá para executar direito registra no log e segue;
//!     resolução de mágica não pode derrubar a partida (CR 608.2 — o que não
//!     puder ser feito simplesmente não é feito);
//!   - efeito contínuo criado por resolução trava seus números na hora
//!     (CR 611.2c), por isso `StaticModRuntime` guarda `i32`, não `Value`.
use rand::Rng;

use super::damage::{self, Damage, DamageTarget};
use super::query::{self, EvalCtx};
use super::{cast, layers, stack, turn, Game};
use crate::action::{Action, Request, TargetChoice};
use crate::event::{DamageKind, Defender, GameEvent, LossReason};
use crate::ids::{CardDefId, ObjectId, PlayerId};
use crate::ir::{
    CopyModifiers, Cost, Duration, Effect, Filter, Keyword, ObjRef, PlayerRef, RevealDest,
    SearchDest, Selector, StaticModRuntime, TokenSpec, Value,
};
use crate::mana::{Color, ColorSet, ManaSymbol};
use crate::state::{ContinuousEffect, ObjectState, StackItem, StackItemKind};
use crate::types::{CounterKind, Supertype};
use crate::view::MatchEvent;
use crate::zone::{ZoneId, ZoneKind};

/// Chave das zonas compartilhadas em `state.zones` (espelha `state.rs`).
const SHARED_ZONE_KEY: u8 = u8::MAX;
/// Teto de opções enumeradas numa seleção. Acima disso a árvore de decisão do
/// bot explode sem ganho tático.
const MAX_SELECTION_OPTIONS: usize = 60;
/// Teto de arranjos oferecidos num scry/surveil.
const MAX_ARRANGE_OPTIONS: usize = 24;
/// Teto de combinações de modos.
const MAX_MODE_OPTIONS: usize = 60;
/// Trava contra `Repeat`/`CreateToken` com valor absurdo vindo de dado ruim.
const REPEAT_GUARD: i32 = 100;
/// Teto de fichas criadas por uma única resolução.
const MAX_TOKENS: i32 = 100;
/// Teto de cópias de mágica por resolução.
const MAX_COPIES: i32 = 20;
/// Teto de mana produzido por `AddManaAnyColor` numa resolução.
const MAX_ANY_COLOR_MANA: i32 = 20;
/// Pergunta de [`Effect::UnlessPays`]. O custo em si não entra no texto porque
/// quem o descreve mora em `cast` e é privado de lá; a interface já mostra o
/// custo ao montar o pagamento.
const UNLESS_PAYS_PROMPT: &str = "pagar o custo para evitar o efeito";

// ---------------------------------------------------------------------------
// Despacho
// ---------------------------------------------------------------------------

/// Executa um efeito do IR. Ponto de entrada único: `stack::resolve_top`,
/// `cast` (custos adicionais) e o próprio interpretador recursam por aqui.
pub fn resolve_effect(game: &mut Game, effect: &Effect, ctx: &mut EvalCtx) {
    // CR 104.1 — partida acabada não resolve mais nada.
    if game.state.is_over() {
        return;
    }
    match effect {
        Effect::Nothing => {}
        Effect::Sequence(list) => {
            for step in list {
                if game.state.is_over() {
                    return;
                }
                resolve_effect(game, step, ctx);
            }
        }

        // --- dano e vida -------------------------------------------------
        Effect::DealDamage { amount, target } => {
            let n = value_of(game, amount, ctx);
            if n <= 0 {
                return;
            }
            // CR 608.2 — os alvos do mesmo efeito recebem o dano ao mesmo tempo,
            // então vão num lote só, como o combate faz. A diferença aparece no
            // vínculo com a vida: um ganho, não um por alvo (CR 702.15b).
            let targets = damage_targets_of(game, target, ctx);
            let batch = damage_batch(game, ctx.source, targets.into_iter(), n);
            damage::deal(game, &batch);
            note_produced(ctx, n);
        }
        Effect::DealDamageToPlayer { amount, player } => {
            let n = value_of(game, amount, ctx);
            if n <= 0 {
                return;
            }
            let targets = players_of(game, player, ctx);
            let total = n * targets.len() as i32;
            let batch = damage_batch(game, ctx.source, targets.into_iter().map(DamageTarget::Player), n);
            damage::deal(game, &batch);
            note_produced(ctx, total);
        }
        Effect::DivideDamage { total, targets } => divide_damage(game, total, targets, ctx),
        Effect::GainLife { amount, player } => {
            let n = value_of(game, amount, ctx);
            let alvos = players_of(game, player, ctx);
            let total = n * alvos.len() as i32;
            for p in alvos {
                gain_life(game, p, n);
            }
            note_produced(ctx, total);
        }
        Effect::LoseLife { amount, player } => {
            let n = value_of(game, amount, ctx);
            let alvos = players_of(game, player, ctx);
            let total = n * alvos.len() as i32;
            for p in alvos {
                lose_life(game, p, n);
            }
            note_produced(ctx, total);
        }
        Effect::SetLife { amount, player } => {
            let n = value_of(game, amount, ctx);
            for p in players_of(game, player, ctx) {
                set_life(game, p, n);
            }
        }
        Effect::AddPoisonCounters { amount, player } => {
            let n = value_of(game, amount, ctx);
            let alvos = players_of(game, player, ctx);
            let total = n * alvos.len() as i32;
            for p in alvos {
                add_poison(game, p, n);
            }
            note_produced(ctx, total);
        }

        // --- cartas ------------------------------------------------------
        Effect::DrawCards { count, player } => {
            let n = count_of(game, count, ctx);
            let mut drawn = 0usize;
            for p in players_of(game, player, ctx) {
                drawn = 0;
                for _ in 0..n {
                    // CR 121.2 — "compre N cartas" é uma sequência de N eventos
                    // de compra, não um evento só. Compra substituída
                    // (CR 614.1b) é um evento que aconteceu normalmente, então
                    // as seguintes também acontecem e também são substituídas;
                    // só a biblioteca vazia interrompe a sequência.
                    if matches!(turn::draw(game, p), turn::DrawOutcome::EmptyLibrary) {
                        break;
                    }
                    drawn += 1;
                }
            }
            note_produced(ctx, clamp_count(drawn));
            ctx.last_action_happened = Some(drawn > 0);
        }
        Effect::Discard { count, player, filter, random } => {
            let n = count_of(game, count, ctx);
            let mut discarded = 0usize;
            for p in players_of(game, player, ctx) {
                discarded = discard(game, p, n, filter, *random, ctx);
            }
            // O numero DESCARTADO, nao o pedido: "descarte todas as cartas da
            // sua mao, entao compre aquela quantidade" com a mao vazia compra
            // zero, e e o descarte que sabe disso.
            note_produced(ctx, clamp_count(discarded));
            ctx.last_action_happened = Some(discarded > 0);
        }
        Effect::DiscardObject { target } => {
            let mut happened = false;
            for obj in objects_of(game, target, ctx) {
                if let Some(owner) = owner_of(game, obj) {
                    // A mesma checagem que `turn::discard_card` já faz por
                    // dentro (carta tem de estar NA MÃO) — repetida aqui
                    // porque é a única forma de saber se ele de fato moveu
                    // algo sem mudar a assinatura dele para todo chamador.
                    if turn::zone_objects(game, ZoneId::hand(owner)).contains(&obj) {
                        turn::discard_card(game, owner, obj);
                        happened = true;
                    }
                }
            }
            ctx.last_action_happened = Some(happened);
        }
        Effect::Mill { count, player } => {
            let n = count_of(game, count, ctx);
            let mut milled = 0usize;
            for p in players_of(game, player, ctx) {
                milled = mill(game, p, n);
            }
            note_produced(ctx, clamp_count(milled));
        }
        Effect::Scry { count, player } => {
            let n = count_of(game, count, ctx);
            for p in players_of(game, player, ctx) {
                look_at_top(game, p, n, false);
            }
        }
        Effect::Surveil { count, player } => {
            let n = count_of(game, count, ctx);
            for p in players_of(game, player, ctx) {
                look_at_top(game, p, n, true);
            }
        }
        Effect::SearchLibrary { count, filter, player, dest } => {
            let n = count_of(game, count, ctx);
            for p in players_of(game, player, ctx) {
                search_library(game, p, n, filter, *dest, ctx);
            }
        }
        Effect::ShuffleLibrary { player } => {
            for p in players_of(game, player, ctx) {
                turn::shuffle_library(game, p);
            }
        }
        Effect::Reveal { source } => reveal(game, source, ctx),
        Effect::RevealTopOfLibrary { count, player } => {
            let n = count_of(game, count, ctx);
            for p in players_of(game, player, ctx) {
                reveal_top_of_library(game, p, n, ctx);
            }
        }
        Effect::RevealUntil { filter, count, player } => {
            let n = count_of(game, count, ctx);
            for p in players_of(game, player, ctx) {
                reveal_until(game, p, n, filter, ctx);
            }
        }
        Effect::SortRevealed { matches, matched, rest } => {
            sort_revealed(game, matches, *matched, *rest, ctx);
        }
        Effect::SortLastRevealed { matched, rest } => {
            sort_last_revealed(game, *matched, *rest, ctx);
        }
        Effect::ChooseFromZone { source, chooser } => choose_from_zone(game, source, chooser, ctx),
        Effect::PutOnTopOfLibrary { target } => {
            for obj in objects_of(game, target, ctx) {
                if let Some(owner) = owner_of(game, obj) {
                    turn::move_object_top(game, obj, ZoneId::library(owner));
                }
            }
        }
        Effect::PutOnBottomOfLibrary { target } => {
            for obj in objects_of(game, target, ctx) {
                if let Some(owner) = owner_of(game, obj) {
                    turn::move_object(game, obj, ZoneId::library(owner));
                }
            }
        }
        Effect::ReturnToHand { target } => {
            for obj in objects_of(game, target, ctx) {
                if let Some(owner) = owner_of(game, obj) {
                    turn::move_object(game, obj, ZoneId::hand(owner));
                }
            }
        }
        Effect::ReturnFromGraveyardToBattlefield { target } => {
            for obj in objects_of(game, target, ctx) {
                // Só volta o que ainda está no cemitério: alvo que já mudou de
                // zona é outro objeto (CR 400.7).
                let in_graveyard = game
                    .state
                    .object(obj)
                    .is_some_and(|o| o.zone.kind == ZoneKind::Graveyard);
                if in_graveyard {
                    // CR 614.12 — a quantidade de uma substituição de entrada é
                    // calculada com "o controlador do objeto ao entrar". Quem
                    // reanima controla (CR 110.2), e no cemitério o controlador
                    // ainda é o dono (CR 108.4), então o controlador final tem de
                    // valer **antes** da mudança de zona: `move_object` já roda a
                    // substituição e já emite `EnteredBattlefield` com ele. Mesma
                    // ordem que `create_token` usa.
                    if let Some(o) = game.state.object_mut(obj) {
                        o.controller = ctx.controller;
                    }
                    turn::move_object(game, obj, ZoneId::BATTLEFIELD);
                }
            }
        }

        // --- permanentes -------------------------------------------------
        Effect::Destroy { target, no_regeneration } => {
            for obj in objects_of(game, target, ctx) {
                destroy(game, obj, *no_regeneration);
            }
        }
        Effect::Exile { target, until_source_leaves } => {
            let objs = objects_of(game, target, ctx);
            ctx.last_action_happened = Some(!objs.is_empty());
            for obj in objs {
                turn::move_object(game, obj, ZoneId::EXILE);
            }
            if *until_source_leaves {
                // Exílio com retorno depende de rastrear a saída da fonte, que
                // ainda não existe no estado: o objeto fica exilado.
                game.state.push_log(
                    "exílio \"até a fonte sair\" tratado como exílio permanente",
                    Some(ctx.controller),
                );
            }
        }
        Effect::Sacrifice { player, count, filter } => {
            let n = count_of(game, count, ctx);
            let mut sacrificed = 0usize;
            for p in players_of(game, player, ctx) {
                sacrificed = sacrifice(game, p, n, filter, ctx);
            }
            note_produced(ctx, clamp_count(sacrificed));
            ctx.last_action_happened = Some(sacrificed > 0);
        }
        Effect::SacrificeObject { target } => {
            let mut sacrificed = 0usize;
            for obj in objects_of(game, target, ctx) {
                if sacrifice_object(game, obj) {
                    sacrificed += 1;
                }
            }
            note_produced(ctx, clamp_count(sacrificed));
            ctx.last_action_happened = Some(sacrificed > 0);
        }
        Effect::Tap { target } => {
            let objs = objects_of(game, target, ctx);
            ctx.last_action_happened = Some(!objs.is_empty());
            for obj in objs {
                set_tapped(game, obj, true);
            }
        }
        Effect::Untap { target } => {
            for obj in objects_of(game, target, ctx) {
                set_tapped(game, obj, false);
            }
        }
        Effect::Freeze { target } => {
            for obj in objects_of(game, target, ctx) {
                if let Some(o) = game.state.object_mut(obj) {
                    o.frozen = true;
                }
            }
        }
        Effect::GainControl { target, player, duration } => {
            let Some(new_controller) = players_of(game, player, ctx).first().copied() else {
                game.state
                    .push_log("troca de controle sem jogador definido", Some(ctx.controller));
                return;
            };
            let objs = objects_of(game, target, ctx);
            gain_control(game, &objs, new_controller, *duration, ctx);
        }
        Effect::AttachTo { equipment, target } => {
            let equips = objects_of(game, equipment, ctx);
            let hosts = objects_of(game, target, ctx);
            if let Some(host) = hosts.first().copied() {
                for eq in equips {
                    attach(game, eq, host);
                }
            }
        }
        Effect::Unattach { equipment } => {
            for eq in objects_of(game, equipment, ctx) {
                unattach(game, eq);
            }
        }
        Effect::Transform { target } => {
            for obj in objects_of(game, target, ctx) {
                // CR 701.28c — mandar transformar um permanente que não tem
                // face de trás não faz nada. Sem esta checagem, "transforme"
                // numa carta comum trocaria a face para um índice inexistente.
                let Some(state) = game.state.object(obj) else { continue };
                let Some(next) = game.db.transform_face(state.card, state.face) else {
                    continue;
                };
                if let Some(o) = game.state.object_mut(obj) {
                    o.face = next;
                }
                game.state.emit(GameEvent::Transformed { object: obj });
            }
        }
        Effect::RegenerationShield { target } => {
            for obj in objects_of(game, target, ctx) {
                give_regeneration_shield(game, obj);
            }
        }
        Effect::CreateToken { spec, count, controller } => {
            let n = value_of(game, count, ctx).clamp(0, MAX_TOKENS);
            for p in players_of(game, controller, ctx) {
                for _ in 0..n {
                    if let Some(id) = create_token(game, spec, p) {
                        ctx.remembered.push(id);
                    }
                }
            }
            note_produced(ctx, n);
        }
        Effect::CreateTokenCopy { source, controller, modifiers } => {
            let mut produced = 0i32;
            for src in objects_of(game, source, ctx) {
                for p in players_of(game, controller, ctx) {
                    if let Some(id) = create_token_copy(game, src, modifiers, p) {
                        ctx.remembered.push(id);
                        produced += 1;
                    }
                }
            }
            note_produced(ctx, produced);
        }

        // --- modificações contínuas --------------------------------------
        Effect::ModifyPT { target, power, toughness, duration } => {
            let p = value_of(game, power, ctx);
            let t = value_of(game, toughness, ctx);
            let objs = objects_of(game, target, ctx);
            push_continuous(game, &objs, StaticModRuntime::ModifyPT(p, t), *duration, ctx);
        }
        Effect::SetPT { target, power, toughness, duration } => {
            let p = value_of(game, power, ctx);
            let t = value_of(game, toughness, ctx);
            let objs = objects_of(game, target, ctx);
            push_continuous(game, &objs, StaticModRuntime::SetPT(p, t), *duration, ctx);
        }
        Effect::GrantKeywords { target, keywords, duration } => {
            let objs = objects_of(game, target, ctx);
            let modification = StaticModRuntime::GrantKeywords(keywords.clone());
            push_continuous(game, &objs, modification, *duration, ctx);
        }
        // CR 613.6, rodada 17 — irmã de `GrantKeywords`, mas concede a
        // habilidade CITADA inteira (estática, ativada, disparada ou
        // substituição), não só palavra-chave. `Game::abilities_of` é quem lê
        // `state.continuous` de volta para expor isso ao resto do motor.
        Effect::GrantAbility { target, ability, duration } => {
            let objs = objects_of(game, target, ctx);
            let modification = StaticModRuntime::GrantAbility(ability.clone());
            push_continuous(game, &objs, modification, *duration, ctx);
        }
        Effect::LoseKeywords { target, keywords, duration } => {
            let objs = objects_of(game, target, ctx);
            let modification = StaticModRuntime::LoseKeywords(keywords.clone());
            push_continuous(game, &objs, modification, *duration, ctx);
        }
        Effect::AddCounters { target, kind, count } => {
            let n = value_of(game, count, ctx);
            for obj in objects_of(game, target, ctx) {
                change_counters(game, obj, kind, n);
            }
            note_produced(ctx, n);
        }
        Effect::RemoveCounters { target, kind, count } => {
            let n = value_of(game, count, ctx);
            // A quantidade REMOVIDA, não a pedida (CR 122.1c): `change_counters`
            // já recorta para o que havia em cada objeto, e é dela que "remove
            // that many counters, draw that many cards" (Give // Take) fala —
            // gravar `n` pedido faria a segunda frase agir sobre um número que
            // o campo nunca teve.
            let mut removed = 0i32;
            for obj in objects_of(game, target, ctx) {
                // `change_counters` devolve o delta APLICADO, que é <= 0 aqui
                // porque `-n` é <= 0; negar de volta dá a contagem positiva
                // que a frase seguinte espera (mesmo acordo de `note_produced`
                // acima, sempre não-negativo).
                removed += -change_counters(game, obj, kind, -n);
            }
            note_produced(ctx, removed);
            ctx.last_action_happened = Some(removed > 0);
        }
        Effect::CantBeBlocked { target, duration } => {
            let objs = objects_of(game, target, ctx);
            push_continuous(game, &objs, StaticModRuntime::CantBeBlocked, *duration, ctx);
        }
        Effect::CantAttackOrBlock { target, duration } => {
            let objs = objects_of(game, target, ctx);
            push_continuous(game, &objs, StaticModRuntime::CantAttackOrBlock, *duration, ctx);
        }

        // --- pilha --------------------------------------------------------
        Effect::CounterSpell { target, unless_pays } => {
            for obj in objects_of(game, target, ctx) {
                counter_spell(game, obj, unless_pays.as_ref(), ctx);
            }
        }
        Effect::CopySpell { target, count, may_choose_new_targets } => {
            let n = value_of(game, count, ctx).clamp(0, MAX_COPIES);
            for obj in objects_of(game, target, ctx) {
                for _ in 0..n {
                    copy_spell(game, obj, *may_choose_new_targets, ctx);
                }
            }
        }

        // --- mana ----------------------------------------------------------
        Effect::AddMana { symbols, player } => {
            for p in players_of(game, player, ctx) {
                for symbol in symbols {
                    add_mana_symbol(game, p, *symbol);
                }
            }
        }
        Effect::AddManaRestricted { count, player, pool } => {
            let n = value_of(game, count, ctx).clamp(0, MAX_ANY_COLOR_MANA);
            // O cardapio e calculado com o controlador do efeito como "voce":
            // o "oponente" de Fellwar Stone e oponente de quem a ativou.
            let allowed = query::color_pool(game, pool, ctx);
            // CR 106.1b - sem cor no cardapio nao ha mana a adicionar. Exotic
            // Orchard sem terreno do oponente na mesa produz nada, e devolver
            // "qualquer cor" aqui seria dar mana que a carta nao produz.
            if allowed.is_colorless() {
                game.state.push_log(
                    "nenhuma cor disponivel: nenhum mana adicionado",
                    Some(ctx.controller),
                );
                return;
            }
            for p in players_of(game, player, ctx) {
                for _ in 0..n {
                    let Some(color) = ask_color_from(game, p, allowed) else { continue };
                    if let Some(state) = game.state.players.get_mut(p.index()) {
                        state.mana_pool.add(Some(color), 1);
                    }
                }
            }
        }
        Effect::AddManaAnyColor { count, player } => {
            let n = value_of(game, count, ctx).clamp(0, MAX_ANY_COLOR_MANA);
            for p in players_of(game, player, ctx) {
                for _ in 0..n {
                    let color = ask_color(game, p, "escolha a cor do mana");
                    if let Some(state) = game.state.players.get_mut(p.index()) {
                        state.mana_pool.add(Some(color), 1);
                    }
                }
            }
        }

        // --- combate --------------------------------------------------------
        Effect::Fight { a, b } => {
            let first = objects_of(game, a, ctx).first().copied();
            let second = objects_of(game, b, ctx).first().copied();
            if let (Some(x), Some(y)) = (first, second) {
                fight(game, x, y);
            }
        }
        Effect::PutOntoBattlefieldAttacking { spec, controller } => {
            for p in players_of(game, controller, ctx) {
                put_token_attacking(game, spec, p);
            }
        }
        Effect::ExtraCombatPhase { player } => {
            for p in players_of(game, player, ctx) {
                // Só o jogador ativo pode ganhar fase extra no turno corrente
                // (CR 500.8) — para os demais o efeito não faz nada.
                if p == game.state.active_player {
                    game.state.extra_combats = game.state.extra_combats.saturating_add(1);
                    game.state.push_log("ganha uma fase de combate extra", Some(p));
                } else {
                    game.state
                        .push_log("fase de combate extra ignorada: não é o jogador ativo", Some(p));
                }
            }
        }
        Effect::ExtraTurn { player } => {
            for p in players_of(game, player, ctx) {
                game.state.extra_turns.push(p);
                game.state.push_log("ganha um turno extra", Some(p));
            }
        }

        // --- controle de fluxo ---------------------------------------------
        Effect::Conditional { cond, then_do, else_do } => {
            if query::eval_condition(game, cond, ctx) {
                resolve_effect(game, then_do, ctx);
            } else if let Some(other) = else_do {
                resolve_effect(game, other, ctx);
            }
        }
        Effect::ForEach { over, do_ } => {
            let ids = query::select(game, over, ctx);
            for_each_ids(game, &ids, do_, ctx);
        }
        Effect::Repeat { times, do_ } => {
            let n = value_of(game, times, ctx).clamp(0, REPEAT_GUARD);
            for _ in 0..n {
                if game.state.is_over() {
                    return;
                }
                resolve_effect(game, do_, ctx);
            }
        }
        Effect::May { do_, prompt } => {
            let accepted = ask_confirm(game, ctx.controller, prompt);
            // Grava ANTES de rodar `do_`: se `do_` for ele mesmo um efeito que
            // regrava este mesmo sinal (`Sacrifice`, `Discard`...), o valor
            // mais preciso — "aconteceu de verdade", não só "foi aceito" —
            // vence por cima deste. Recusa nunca chega a rodar `do_`, então
            // fica só o `false` de recusar mesmo.
            ctx.last_action_happened = Some(accepted);
            if accepted {
                game.state
                    .push_log(format!("aceitou: {prompt}"), Some(ctx.controller));
                resolve_effect(game, do_, ctx);
            } else {
                game.state
                    .push_log(format!("recusou: {prompt}"), Some(ctx.controller));
            }
        }
        Effect::UnlessPays { who, cost, otherwise } => {
            for p in players_of(game, who, ctx) {
                if game.state.is_over() {
                    return;
                }
                // A fonte só acompanha o pagamento quando quem paga a controla.
                // "Sacrifique ~ a menos que você pague" é o caso comum e a
                // fonte é dele; "a menos que aquele jogador pague" não é, e aí
                // {T}/marcador simplesmente não têm de onde sair.
                let source = ctx
                    .source
                    .filter(|s| game.state.object(*s).is_some_and(|o| o.controller == p));
                if offer_cost(game, p, cost, source, ctx.x, UNLESS_PAYS_PROMPT) {
                    game.state
                        .push_log("pagou o custo e evitou o efeito", Some(p));
                } else {
                    resolve_effect(game, otherwise, ctx);
                }
            }
        }
        Effect::Modal { choose, options } => resolve_modal(game, *choose, options, ctx),
        Effect::ModalTargeted { choose, options } => {
            resolve_modal_targeted(game, *choose, options, ctx)
        }

        // --- fim de jogo ------------------------------------------------------
        Effect::WinGame { player } => {
            for p in players_of(game, player, ctx) {
                // Vencer por efeito = todos os outros perdem (CR 104.2a).
                let others: Vec<PlayerId> = game
                    .state
                    .players
                    .iter()
                    .filter(|x| x.id != p && !x.has_lost)
                    .map(|x| x.id)
                    .collect();
                for other in others {
                    turn::lose_game(game, other, LossReason::Effect);
                }
            }
        }
        Effect::LoseGame { player } => {
            for p in players_of(game, player, ctx) {
                turn::lose_game(game, p, LossReason::Effect);
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Ponte com `query`
// ---------------------------------------------------------------------------

/// Objetos referenciados. Toda a inteligência de referência mora em `query`;
/// aqui só se consome o resultado.
fn objects_of(game: &Game, r: &ObjRef, ctx: &EvalCtx) -> Vec<ObjectId> {
    query::resolve_objects(game, r, ctx)
}

fn players_of(game: &Game, r: &PlayerRef, ctx: &EvalCtx) -> Vec<PlayerId> {
    query::resolve_players(game, r, ctx)
}

/// Alvos de dano, que ao contrário do resto do motor não são só objetos.
///
/// CR 115.4 — "any target" e "target player or planeswalker" põem jogador e
/// objeto no MESMO slot de alvo, e só na hora da escolha se sabe qual dos dois
/// veio. Ler esse slot com `objects_of` devolveria lista vazia para o jogador,
/// e dano que evapora sem log é a falha que não dá para diagnosticar depois.
/// As demais referências (`All`, `Attached`, gatilho...) só produzem objeto,
/// então caem no caminho comum.
fn damage_targets_of(game: &Game, r: &ObjRef, ctx: &EvalCtx) -> Vec<DamageTarget> {
    if let ObjRef::Target(i) = r {
        return match ctx.targets.get(*i as usize) {
            Some(TargetChoice::Object(o)) => vec![DamageTarget::Object(*o)],
            Some(TargetChoice::Player(p)) => vec![DamageTarget::Player(*p)],
            None => Vec::new(),
        };
    }
    objects_of(game, r, ctx).into_iter().map(DamageTarget::Object).collect()
}

fn value_of(game: &Game, v: &Value, ctx: &EvalCtx) -> i32 {
    query::eval_value(game, v, ctx)
}

/// Valor usado como quantidade de repetições: nunca negativo, sempre limitado.
fn count_of(game: &Game, v: &Value, ctx: &EvalCtx) -> usize {
    value_of(game, v, ctx).clamp(0, REPEAT_GUARD) as usize
}

fn clamp_count(n: usize) -> i32 {
    i32::try_from(n).unwrap_or(i32::MAX)
}

/// Grava a quantidade que o passo recém-executado produziu, para o passo
/// SEGUINTE da mesma resolução ler como [`Value::ChosenNumber`] ("aquela
/// quantidade", "aquele tanto").
///
/// **Gravar aqui, e não recalcular na leitura, é o ponto inteiro.** Em
/// "descarte todas as cartas da sua mão, então compre aquela quantidade"
/// (Heartwarming Redemption) a fonte do número — a mão — está vazia quando o
/// segundo passo roda; um `Value` reavaliado ali devolve zero e a mágica não
/// compra nada, sem erro nenhum aparecer.
///
/// Produzem quantidade: comprar, descartar, moer, sacrificar (por filtro ou
/// por objeto já identificado), causar dano, ganhar e perder vida, pôr e
/// remover marcadores, e criar fichas. Onde o número pedido e o realizado
/// podem divergir (compra, descarte, moagem, sacrifício, remoção de
/// marcador — CR 122.1c não deixa remover mais do que o objeto tem), o
/// gravado é o **realizado**: é dele que a carta fala.
///
/// Limite conhecido, e é contrato com quem compila: o valor é UM número, então
/// só é fiel quando o passo produtor afeta um jogador só. "Cada jogador
/// descarta a mão, então cria aquela quantidade de fichas" (Awaken the
/// Erstwhile) precisa de um número por jogador e **não deve ser compilado**
/// para esta forma — com vários jogadores sobra aqui o do último.
fn note_produced(ctx: &mut EvalCtx, n: i32) {
    ctx.chosen_number = n;
}

/// Pergunta a cor ao jogador dentro de um cardápio fechado.
///
/// `Request::ChooseColor` não carrega o conjunto permitido, então o cardápio
/// entra no texto da pergunta (para a interface poder mostrá-lo) e a resposta é
/// conferida na volta. Cor de fora vira a primeira do cardápio em vez de ser
/// aceita: agente que responde errado não pode produzir mana que a carta não
/// produz.
fn ask_color_from(game: &mut Game, player: PlayerId, allowed: ColorSet) -> Option<Color> {
    let first = allowed.iter().next()?;
    // Uma cor só não é escolha: perguntar seria pedir decisão inexistente ao
    // agente, e um passo a mais no roteiro de todo teste que passe por aqui.
    if allowed.is_monocolored() {
        return Some(first);
    }
    let menu: Vec<String> = allowed.iter().map(|c| format!("{c:?}")).collect();
    let prompt = format!("escolha a cor do mana ({})", menu.join(", "));
    let chosen = ask_color(game, player, &prompt);
    Some(if allowed.contains(chosen) { chosen } else { first })
}

fn owner_of(game: &Game, obj: ObjectId) -> Option<PlayerId> {
    game.state.object(obj).map(|o| o.owner)
}

fn zone_key(zone: ZoneId) -> (ZoneKind, u8) {
    (zone.kind, zone.owner.map_or(SHARED_ZONE_KEY, |p| p.0))
}

// ---------------------------------------------------------------------------
// Perguntas ao agente
// ---------------------------------------------------------------------------

fn ask_confirm(game: &mut Game, player: PlayerId, prompt: &str) -> bool {
    match game.ask(Request::ConfirmOptional { player, prompt: prompt.to_string() }) {
        Action::Confirm { yes } => yes,
        // Sem resposta válida, o opcional não acontece: é a escolha que nunca
        // muda o estado, então é a única segura.
        _ => false,
    }
}

fn ask_color(game: &mut Game, player: PlayerId, prompt: &str) -> Color {
    match game.ask(Request::ChooseColor { player, prompt: prompt.to_string() }) {
        Action::ChooseColor { color } => color,
        _ => Color::White,
    }
}

/// Seleção de objetos com validação: o agente não consegue devolver algo fora
/// da lista de candidatos nem fora do intervalo pedido.
fn ask_select(
    game: &mut Game,
    player: PlayerId,
    prompt: &str,
    candidates: &[ObjectId],
    min: u8,
    max: u8,
) -> Vec<ObjectId> {
    if candidates.is_empty() || max == 0 {
        return Vec::new();
    }
    let fallback: Vec<ObjectId> = candidates
        .iter()
        .copied()
        .take((min as usize).min(candidates.len()))
        .collect();
    let action = game.ask(Request::SelectObjects {
        player,
        prompt: prompt.to_string(),
        candidates: candidates.to_vec(),
        min,
        max,
    });
    let Action::SelectObjects { objects } = action else {
        return fallback;
    };
    let valid = objects.len() >= min as usize
        && objects.len() <= max as usize
        && objects.iter().all(|o| candidates.contains(o))
        && !has_duplicates(&objects);
    if valid {
        objects
    } else {
        fallback
    }
}

fn has_duplicates(ids: &[ObjectId]) -> bool {
    ids.iter().enumerate().any(|(i, id)| ids[i + 1..].contains(id))
}

/// Scry/surveil: separa em topo e destino alternativo, validando a resposta.
fn ask_arrange(
    game: &mut Game,
    player: PlayerId,
    prompt: &str,
    cards: &[ObjectId],
    alt_label: &str,
) -> (Vec<ObjectId>, Vec<ObjectId>) {
    let action = game.ask(Request::ArrangeCards {
        player,
        prompt: prompt.to_string(),
        cards: cards.to_vec(),
        alt_label: alt_label.to_string(),
    });
    let Action::ArrangeCards { top, alt } = action else {
        return (cards.to_vec(), Vec::new());
    };
    let total = top.len() + alt.len();
    let covers_all = total == cards.len()
        && top.iter().chain(alt.iter()).all(|c| cards.contains(c))
        && !has_duplicates(&top)
        && !has_duplicates(&alt)
        && top.iter().all(|c| !alt.contains(c));
    if covers_all {
        (top, alt)
    } else {
        (cards.to_vec(), Vec::new())
    }
}

// ---------------------------------------------------------------------------
// Dano e vida
// ---------------------------------------------------------------------------

/// Monta um lote de dano de efeito: mesma fonte, mesma quantidade, vários alvos.
///
/// Existe para que o interpretador nunca precise saber o que é toque mortal,
/// vínculo com a vida ou cor de fonte — isso é `Damage::from_source`, e é o
/// mesmo construtor que o combate usa.
fn damage_batch(
    game: &Game,
    source: Option<ObjectId>,
    targets: impl Iterator<Item = DamageTarget>,
    amount: i32,
) -> Vec<Damage> {
    targets
        // CR 119.2 — dano de mágica ou de habilidade não é dano de combate.
        .map(|t| Damage::from_source(game, source, t, amount, DamageKind::Noncombat))
        .collect()
}

/// CR 119.3 — ganho de vida. `pub(super)` porque o vínculo com a vida é pago
/// pelo funil de dano (`damage::deal`), que precisa entrar pela mesma porta que
/// `Effect::GainLife`: dois lugares somando vida seria a mesma fronteira sem
/// dono que a unificação do dano acabou de fechar.
pub(super) fn gain_life(game: &mut Game, player: PlayerId, amount: i32) {
    if amount <= 0 {
        return;
    }
    let Some(state) = game.state.players.get_mut(player.index()) else { return };
    state.life += amount;
    state.life_gained_this_turn += amount;
    let total = state.life;
    game.state.emit(GameEvent::LifeGained { player, amount });
    game.push_event(MatchEvent::LifeChanged { player, delta: amount, total });
}

fn lose_life(game: &mut Game, player: PlayerId, amount: i32) {
    if amount <= 0 {
        return;
    }
    let Some(state) = game.state.players.get_mut(player.index()) else { return };
    state.life -= amount;
    state.life_lost_this_turn += amount;
    let total = state.life;
    game.state.emit(GameEvent::LifeLost { player, amount });
    game.push_event(MatchEvent::LifeChanged { player, delta: -amount, total });
}

/// CR 122.4 — marcador de veneno num jogador. Hoje só [`Effect::AddPoisonCounters`]
/// entra por aqui — a redireção de Infecção (CR 702.90c) soma direto em
/// `engine::damage::to_player`, sem passar por este efeito, porque ali é
/// TROCA (o dano vira veneno) e não um efeito à parte que se somaria por
/// cima de vida já perdida.
fn add_poison(game: &mut Game, player: PlayerId, amount: i32) {
    if amount <= 0 {
        return;
    }
    let Some(state) = game.state.players.get_mut(player.index()) else { return };
    state.poison += amount;
    let total = state.poison;
    game.state.emit(GameEvent::PoisonCountersAdded { player, amount });
    game.push_event(MatchEvent::PoisonChanged { player, delta: amount, total });
}

fn set_life(game: &mut Game, player: PlayerId, amount: i32) {
    let current = match game.state.players.get(player.index()) {
        Some(p) => p.life,
        None => return,
    };
    // CR 119.3f — definir vida é ganhar ou perder a diferença.
    match amount - current {
        d if d > 0 => gain_life(game, player, d),
        d if d < 0 => lose_life(game, player, -d),
        _ => {}
    }
}

/// Divide um total de dano entre os alvos escolhidos. A divisão é feita o mais
/// uniforme possível e o resto vai aos primeiros alvos — determinístico.
fn divide_damage(game: &mut Game, total: &Value, targets: &[u8], ctx: &mut EvalCtx) {
    let amount = value_of(game, total, ctx);
    if amount <= 0 || targets.is_empty() {
        return;
    }
    let chosen: Vec<TargetChoice> = targets
        .iter()
        .filter_map(|i| ctx.targets.get(*i as usize).copied())
        .collect();
    if chosen.is_empty() {
        game.state
            .push_log("divisão de dano sem alvo válido", Some(ctx.controller));
        return;
    }
    let n = chosen.len() as i32;
    let base = amount / n;
    let rest = amount % n;
    // CR 608.2 — a divisão inteira acontece de uma vez; por isso o lote.
    let mut batch: Vec<Damage> = Vec::with_capacity(chosen.len());
    for (i, target) in chosen.iter().enumerate() {
        let share = base + if (i as i32) < rest { 1 } else { 0 };
        if share <= 0 {
            continue;
        }
        let hit = match target {
            TargetChoice::Object(o) => DamageTarget::Object(*o),
            TargetChoice::Player(p) => DamageTarget::Player(*p),
        };
        batch.push(Damage::from_source(
            game,
            ctx.source,
            hit,
            share,
            DamageKind::Noncombat,
        ));
    }
    damage::deal(game, &batch);
}

// ---------------------------------------------------------------------------
// Cartas e zonas
// ---------------------------------------------------------------------------

/// Devolve quantas cartas foram de fato descartadas — é o que
/// [`Value::ChosenNumber`] guarda depois de "descarte ..., então ...".
fn discard(
    game: &mut Game,
    player: PlayerId,
    count: usize,
    filter: &Filter,
    random: bool,
    ctx: &EvalCtx,
) -> usize {
    if count == 0 {
        return 0;
    }
    let hand = turn::zone_objects(game, ZoneId::hand(player));
    let candidates: Vec<ObjectId> = hand
        .into_iter()
        .filter(|o| query::matches_filter(game, *o, filter, ctx))
        .collect();
    if candidates.is_empty() {
        return 0;
    }
    let n = count.min(candidates.len());
    let picked = if random {
        // CR 701.9 — descarte aleatório usa o gerador do jogo, nunca o do SO.
        let mut pool = candidates;
        let mut out = Vec::with_capacity(n);
        for _ in 0..n {
            if pool.is_empty() {
                break;
            }
            let idx = game.rng.gen_range(0..pool.len());
            out.push(pool.remove(idx));
        }
        out
    } else {
        let cap = n.min(u8::MAX as usize) as u8;
        ask_select(game, player, "descarte cartas", &candidates, cap, cap)
    };
    let mut done = 0usize;
    for card in picked {
        turn::discard_card(game, player, card);
        done += 1;
    }
    done
}

/// CR 701.16 — publica a identidade dos objetos que casam `source`.
///
/// O motor é oniscente por dentro (`query::matches_filter` já enxerga a mão
/// inteira do adversário, revelada ou não), então revelar não abre porta
/// nenhuma que já não estivesse aberta para o resto do IR — o que faltava era
/// só a PARTIDA saber que aquilo aconteceu. É por isso que este efeito não
/// muda nenhuma zona nem estado de jogo: ele só registra, no log privado e no
/// evento público (`MatchEvent::Log`, o mesmo canal que
/// `give_regeneration_shield` já usa para texto que todo mundo vê), o que foi
/// mostrado.
fn reveal(game: &mut Game, source: &Selector, ctx: &EvalCtx) {
    let objs = query::select(game, source, ctx);
    let text = if objs.is_empty() {
        "revelou a mão: vazia".to_string()
    } else {
        let names: Vec<String> = objs.iter().map(|&o| game.card_name(o)).collect();
        format!("revelou: {}", names.join(", "))
    };
    game.state.push_log(text.clone(), Some(ctx.controller));
    game.push_event(MatchEvent::Log { text });
}

/// "you choose a X card from it" (Duress, Thoughtseize, Inquisition of
/// Kozilek e a família) — ao contrário de `sacrifice`/`discard` acima, que
/// sempre perguntam a QUEM PERDE o objeto (CR 701.1, 701.8), aqui quem
/// escolhe é `chooser`: o controlador do efeito, nunca o dono da zona. A
/// escolha fica em `ctx.remembered` para o passo seguinte do mesmo `Sequence`
/// (tipicamente `Effect::DiscardObject`/`Effect::Exile` sobre
/// `ObjRef::Remembered(0)`) — o mesmo elo que `Effect::CreateToken` já deixa
/// para "essa ficha".
///
/// Sem candidato (mão vazia, ou vazia depois do filtro) não sobra nada para
/// lembrar: CR 701.16b não obriga escolha onde não há o que escolher, e um
/// `Sequence` que depois tentasse `Remembered(0)` encontraria a lista vazia —
/// não objeto nenhum inventado.
fn choose_from_zone(game: &mut Game, source: &Selector, chooser: &PlayerRef, ctx: &mut EvalCtx) {
    let candidates = query::select(game, source, ctx);
    if candidates.is_empty() {
        return;
    }
    let Some(&player) = players_of(game, chooser, ctx).first() else { return };
    let picked = ask_select(game, player, "escolha uma carta", &candidates, 1, 1);
    ctx.remembered.extend(picked);
}

/// "Reveal the top N cards of your library." — primeira metade da família
/// documentada em [`crate::ir::Effect::RevealTopOfLibrary`].
///
/// As cartas continuam fisicamente na biblioteca (topo, na mesma ordem):
/// só saem de lá quando `sort_revealed` (a frase seguinte da mesma
/// habilidade) decidir o destino de cada uma. O que este passo faz é
/// publicar a identidade (mesmo canal de `reveal`, acima) e GUARDAR os ids em
/// `ctx.remembered`, na ordem em que estavam empilhadas — é esse lote,
/// e não um `Selector` por zona, que `sort_revealed` consome, porque na hora
/// em que ele rodar as cartas já podem ter mudado de zona.
///
/// Biblioteca com menos de N cartas revela o que houver (CR 701.16a não exige
/// o número cheio) — nunca inventa carta para completar a contagem.
fn reveal_top_of_library(game: &mut Game, player: PlayerId, count: usize, ctx: &mut EvalCtx) {
    if count == 0 {
        return;
    }
    let cards: Vec<ObjectId> =
        turn::zone_objects(game, ZoneId::library(player)).into_iter().take(count).collect();
    if cards.is_empty() {
        return;
    }
    let names: Vec<String> = cards.iter().map(|&o| game.card_name(o)).collect();
    let text = format!("revelou do topo: {}", names.join(", "));
    game.state.push_log(text.clone(), Some(player));
    game.push_event(MatchEvent::Log { text });
    ctx.remembered.extend(cards);
}

/// "Reveal cards from the top of your library until you reveal N \<filtro\>
/// card(s)." — outra metade da família documentada em
/// [`crate::ir::Effect::RevealUntil`]. Ao contrário de `reveal_top_of_library`
/// (contagem fixa e conhecida antes de revelar), aqui o motor revela do topo
/// UMA carta de cada vez e só para quando `count` delas casarem `filter` — ou
/// a biblioteca acabar primeiro (CR 701.16a não obriga achar).
///
/// Toda carta revelada pelo caminho — casada ou não — vai para
/// `ctx.remembered`, na ordem em que saiu do topo, igual a
/// `reveal_top_of_library`. Quando o filtro é reafirmado na segunda frase
/// ("put all \<filtro\> cards revealed this way..."), quem reparte é o mesmo
/// `sort_revealed` que a outra metade da família usa. Para a forma singular
/// ("that card", sem reafirmar o filtro) o consumidor é `sort_last_revealed`,
/// logo abaixo, e É POR ISSO que esta função também grava em
/// `ctx.chosen_number` se a busca ACHOU (1) ou a biblioteca esgotou sem achar
/// (0, CR 701.16a) — sem esse sinal a última carta revelada por uma busca que
/// FALHOU (um MISS, não a carta que o texto promete) pararia na mão ou no
/// campo como se tivesse casado. `sort_revealed` não lê esse sinal — ele
/// reaplica o próprio filtro e por isso não corre esse risco.
fn reveal_until(game: &mut Game, player: PlayerId, count: usize, filter: &Filter, ctx: &mut EvalCtx) {
    if count == 0 {
        ctx.chosen_number = 0;
        return;
    }
    let library = turn::zone_objects(game, ZoneId::library(player));
    let mut revealed = Vec::new();
    let mut found = 0usize;
    for card in library {
        revealed.push(card);
        if query::matches_filter(game, card, filter, ctx) {
            found += 1;
            if found >= count {
                break;
            }
        }
    }
    ctx.chosen_number = if found >= count { 1 } else { 0 };
    if revealed.is_empty() {
        return;
    }
    let names: Vec<String> = revealed.iter().map(|&o| game.card_name(o)).collect();
    let text = format!("revelou do topo ate achar: {}", names.join(", "));
    game.state.push_log(text.clone(), Some(player));
    game.push_event(MatchEvent::Log { text });
    ctx.remembered.extend(revealed);
}

/// "Put all \<filtro\> cards revealed this way into \<matched\> and the rest
/// into \<rest\>." — segunda metade da família, ver
/// [`crate::ir::Effect::RevealTopOfLibrary`]. Consome o lote que a chamada
/// anterior (mesmo `Sequence`) deixou em `ctx.remembered` — `take` de
/// propósito, e não leitura: o lote é transitório, e uma segunda leitura sem
/// `RevealTopOfLibrary` novo antes encontra lista vazia, não o lote de uma
/// habilidade anterior que por acaso não foi limpo.
///
/// Cada carta vai para a zona do PRÓPRIO dono (ver o comentário do `Effect`)
/// — por isso não há `player` aqui, só `owner_of` por carta.
fn sort_revealed(
    game: &mut Game,
    matches: &Filter,
    matched: RevealDest,
    rest: RevealDest,
    ctx: &mut EvalCtx,
) {
    let batch = std::mem::take(&mut ctx.remembered);
    let (hit, miss): (Vec<ObjectId>, Vec<ObjectId>) =
        batch.into_iter().partition(|&obj| query::matches_filter(game, obj, matches, ctx));
    move_revealed(game, hit, matched);
    move_revealed(game, miss, rest);
}

/// "Put that card into \<matched\> and the rest \<rest\>." — segunda metade
/// da forma singular de [`crate::ir::Effect::RevealUntil`], ver o comentário
/// de [`crate::ir::Effect::SortLastRevealed`]. Ao contrário de
/// `sort_revealed`, não reaplica filtro nenhum: `reveal_until` já marcou em
/// `ctx.chosen_number` se a busca achou, e quando achou a carta que casou é
/// sempre a ÚLTIMA do lote — é ela, e só ela, que sai como `matched`.
fn sort_last_revealed(game: &mut Game, matched: RevealDest, rest: RevealDest, ctx: &mut EvalCtx) {
    let mut batch = std::mem::take(&mut ctx.remembered);
    let found = ctx.chosen_number == 1;
    // Biblioteca esgotada sem achar (`found == false`): não existe "a carta
    // que casou" nenhuma, e tratar a última revelada como se tivesse casado
    // seria exatamente o erro silencioso que a regra da capacidade proíbe —
    // por isso o lote inteiro vira `rest` neste caso, nenhuma carta some para
    // `matched`.
    let hit: Vec<ObjectId> = if found { batch.pop().into_iter().collect() } else { Vec::new() };
    move_revealed(game, hit, matched);
    move_revealed(game, batch, rest);
}

/// Move um lote já revelado para o destino pedido — cada carta para a zona do
/// seu PRÓPRIO dono, nunca de quem controla o efeito (CR 400.2, zona de carta
/// é sempre relativa ao dono).
fn move_revealed(game: &mut Game, cards: Vec<ObjectId>, dest: RevealDest) {
    // "in a random order" embaralha o lote ANTES de empilhar, com o RNG do
    // jogo — nunca o do SO (mesma exigência de CR 701.9 que `discard`
    // aleatório já segue). "in any order" preserva a ordem revelada: é uma
    // das ordens que a cláusula permite, nunca uma aproximação dela.
    let cards = match dest {
        RevealDest::BottomOfLibrary { random: true } => {
            let mut pool = cards;
            let mut shuffled = Vec::with_capacity(pool.len());
            while !pool.is_empty() {
                let idx = game.rng.gen_range(0..pool.len());
                shuffled.push(pool.remove(idx));
            }
            shuffled
        }
        _ => cards,
    };
    for obj in cards {
        let Some(owner) = owner_of(game, obj) else { continue };
        match dest {
            RevealDest::Hand => turn::move_object(game, obj, ZoneId::hand(owner)),
            RevealDest::Graveyard => turn::move_object(game, obj, ZoneId::graveyard(owner)),
            RevealDest::BottomOfLibrary { .. } => turn::move_object(game, obj, ZoneId::library(owner)),
            RevealDest::Exile => turn::move_object(game, obj, ZoneId::EXILE),
            // Mesma ordem de `put_found_card`/`SearchDest::Battlefield`: o
            // controlador é atribuído ANTES da mudança de zona, porque o
            // movimento já roda a substituição de entrada (CR 614.12) e já
            // emite `EnteredBattlefield` com ele.
            RevealDest::Battlefield { tapped } => {
                if let Some(o) = game.state.object_mut(obj) {
                    o.controller = owner;
                }
                if tapped {
                    turn::move_onto_battlefield_tapped(game, obj);
                } else {
                    turn::move_object(game, obj, ZoneId::BATTLEFIELD);
                }
            }
        }
    }
}

/// Devolve quantas cartas foram de fato moídas: biblioteca curta moe menos.
fn mill(game: &mut Game, player: PlayerId, count: usize) -> usize {
    let library = turn::zone_objects(game, ZoneId::library(player));
    let mut done = 0usize;
    for card in library.into_iter().take(count) {
        done += 1;
        turn::move_object(game, card, ZoneId::graveyard(player));
        game.state
            .emit(GameEvent::CardMilled { player, object: card });
    }
    done
}

/// Scry (CR 701.18) e surveil (CR 701.42) só diferem no destino alternativo.
fn look_at_top(game: &mut Game, player: PlayerId, count: usize, to_graveyard: bool) {
    if count == 0 {
        return;
    }
    let cards: Vec<ObjectId> = turn::zone_objects(game, ZoneId::library(player))
        .into_iter()
        .take(count)
        .collect();
    if cards.is_empty() {
        return;
    }
    let (label, prompt) = if to_graveyard {
        ("cemitério", "surveil: escolha o que vai ao cemitério")
    } else {
        ("fundo", "scry: escolha o que vai ao fundo")
    };
    let (top, alt) = ask_arrange(game, player, prompt, &cards, label);

    if to_graveyard {
        for card in &alt {
            turn::move_object(game, *card, ZoneId::graveyard(player));
        }
        reorder_library_top(game, player, &top, &[]);
    } else {
        reorder_library_top(game, player, &top, &alt);
    }
    game.state.push_log(
        format!("olhou {} carta(s) do topo ({label}: {})", cards.len(), alt.len()),
        Some(player),
    );
}

/// Reposiciona cartas dentro da própria biblioteca. Não passa por `move_object`
/// de propósito: não há mudança de zona, então CR 400.7 não se aplica.
fn reorder_library_top(game: &mut Game, player: PlayerId, top: &[ObjectId], bottom: &[ObjectId]) {
    let key = zone_key(ZoneId::library(player));
    let Some(zone) = game.state.zones.get_mut(&key) else { return };
    for card in top.iter().chain(bottom.iter()) {
        zone.remove(*card);
    }
    for card in top.iter().rev() {
        zone.push_top(*card);
    }
    for card in bottom {
        zone.push_bottom(*card);
    }
}

fn search_library(
    game: &mut Game,
    player: PlayerId,
    count: usize,
    filter: &Filter,
    dest: SearchDest,
    ctx: &EvalCtx,
) {
    let library = turn::zone_objects(game, ZoneId::library(player));
    let candidates: Vec<ObjectId> = library
        .into_iter()
        .filter(|o| query::matches_filter(game, *o, filter, ctx))
        .collect();
    let cap = count.min(candidates.len()).min(u8::MAX as usize) as u8;
    // Procurar é sempre opcional em quantidade (CR 701.19b): mínimo zero.
    let picked = ask_select(game, player, "procure na biblioteca", &candidates, 0, cap);
    for card in &picked {
        put_found_card(game, player, *card, dest);
    }
    // CR 701.19c — quem procura embaralha depois.
    turn::shuffle_library(game, player);
    // O topo só existe depois do embaralhamento: pôr a carta lá antes a
    // devolveria ao monte, que é exatamente o contrário do que o texto pede.
    // A ordem é invertida para a primeira escolhida terminar por cima.
    if dest == SearchDest::TopOfLibrary {
        for card in picked.iter().rev() {
            turn::move_object_top(game, *card, ZoneId::library(player));
        }
    }
}

/// Leva uma carta achada ao destino da busca.
///
/// `TopOfLibrary` não move nada aqui: a carta continua na biblioteca, e mover
/// antes do embaralhamento a jogaria de volta ao monte.
fn put_found_card(game: &mut Game, player: PlayerId, card: ObjectId, dest: SearchDest) {
    match dest {
        SearchDest::Hand => turn::move_object(game, card, ZoneId::hand(player)),
        SearchDest::Graveyard => turn::move_object(game, card, ZoneId::graveyard(player)),
        SearchDest::Battlefield { tapped } => {
            // Mesma ordem de `ReturnFromGraveyardToBattlefield`: controlador antes
            // da mudança de zona, porque o movimento já roda a substituição de
            // entrada (CR 614.12) e já emite `EnteredBattlefield` com ele. Aqui a
            // biblioteca varrida é sempre a de `player`, então o controlador
            // coincide com o dono e a atribuição não muda nada hoje — fica pela
            // ordem, para o dia em que um efeito procurar na biblioteca alheia.
            if let Some(o) = game.state.object_mut(card) {
                o.controller = player;
            }
            if tapped {
                turn::move_onto_battlefield_tapped(game, card);
            } else {
                turn::move_object(game, card, ZoneId::BATTLEFIELD);
            }
        }
        // A carta fica onde está; quem a põe no topo é `search_library`,
        // depois do embaralhamento.
        SearchDest::TopOfLibrary => {}
    }
}


// ---------------------------------------------------------------------------
// Permanentes
// ---------------------------------------------------------------------------

/// CR 701.15 — "regenere ~" cria um **escudo**, não um efeito imediato: ele
/// fica no permanente e só faz alguma coisa quando a destruição chegar.
///
/// Quem consome o escudo é `destroy` (destruição por efeito) e a SBA 704.5g/h
/// (dano letal). Este efeito só o cria; escudo em permanente que nunca é
/// destruído simplesmente some no fim do turno, em `turn`.
fn give_regeneration_shield(game: &mut Game, obj: ObjectId) {
    // Objeto fora do campo de batalha não pode ser destruído, logo não tem o
    // que regenerar. Marcar mesmo assim deixaria um escudo que a mudança de
    // zona apagaria sem aviso.
    if !game.state.object(obj).is_some_and(|o| o.on_battlefield()) {
        return;
    }
    if let Some(o) = game.state.object_mut(obj) {
        o.regeneration_shields = o.regeneration_shields.saturating_add(1);
    }
    let name = game.card_name(obj);
    game.state
        .push_log(format!("{name} ganha um escudo de regeneração"), None);
    game.push_event(MatchEvent::Log {
        text: format!("{name}: escudo de regeneração"),
    });
}

/// CR 701.7 — destruir. Indestrutível ignora; escudo de regeneração substitui.
fn destroy(game: &mut Game, obj: ObjectId, no_regeneration: bool) {
    let on_battlefield = game
        .state
        .object(obj)
        .is_some_and(|o| o.zone.kind == ZoneKind::Battlefield);
    if !on_battlefield {
        return;
    }
    if layers::characteristics(game, obj)
        .is_some_and(|c| c.has_keyword(&Keyword::Indestructible))
    {
        // CR 700.4 — permanente indestrutível não é destruído.
        game.state.push_log(
            format!("{} é indestrutível: destruição ignorada", game.card_name(obj)),
            None,
        );
        return;
    }
    let shields = game
        .state
        .object(obj)
        .map(|o| o.regeneration_shields)
        .unwrap_or(0);
    if !no_regeneration && shields > 0 {
        // CR 701.15a — regenerar substitui a destruição: vira, tira do combate
        // e remove todo o dano marcado.
        if let Some(o) = game.state.object_mut(obj) {
            o.regeneration_shields = shields.saturating_sub(1);
            o.damage = 0;
            o.deathtouch_damage = false;
            o.combat.removed_from_combat = true;
        }
        set_tapped(game, obj, true);
        game.state
            .push_log(format!("{} regenerou", game.card_name(obj)), None);
        return;
    }
    let owner = match owner_of(game, obj) {
        Some(o) => o,
        None => return,
    };
    game.push_event(MatchEvent::Destroyed { card: obj });
    turn::move_object(game, obj, ZoneId::graveyard(owner));
}

/// Devolve quantos permanentes foram de fato sacrificados.
fn sacrifice(
    game: &mut Game,
    player: PlayerId,
    count: usize,
    filter: &Filter,
    ctx: &EvalCtx,
) -> usize {
    if count == 0 {
        return 0;
    }
    let candidates: Vec<ObjectId> = game
        .state
        .battlefield()
        .objects
        .clone()
        .into_iter()
        .filter(|o| game.state.object(*o).is_some_and(|s| s.controller == player))
        .filter(|o| query::matches_filter(game, *o, filter, ctx))
        .collect();
    if candidates.is_empty() {
        return 0;
    }
    let n = count.min(candidates.len()).min(u8::MAX as usize) as u8;
    let picked = ask_select(game, player, "sacrifique", &candidates, n, n);
    let mut done = 0usize;
    for obj in picked {
        let owner = owner_of(game, obj).unwrap_or(player);
        game.state
            .emit(GameEvent::Sacrificed { object: obj, controller: player });
        turn::move_object(game, obj, ZoneId::graveyard(owner));
        done += 1;
    }
    done
}

/// Sacrifica um objeto JÁ IDENTIFICADO — irmã de [`sacrifice`] acima para
/// "Sacrifice it.", "Sacrifice ~ unless ...": quem chama já sabe qual objeto
/// (um alvo anterior, ou o próprio disparo), então não há escolha a pedir.
///
/// Quem sacrifica é o CONTROLADOR DO OBJETO, nunca o controlador da fonte do
/// efeito (CR 701.20a) — os dois divergem sempre que a carta rouba ou mata
/// algo alheio. Devolve se o sacrifício de fato aconteceu: falso quando o
/// objeto já não está mais no campo de batalha (mudou de zona antes desta
/// resolução, ou o `ObjRef` não resolveu nada).
fn sacrifice_object(game: &mut Game, obj: ObjectId) -> bool {
    let Some(state) = game.state.object(obj) else { return false };
    if state.zone.kind != ZoneKind::Battlefield {
        return false;
    }
    let controller = state.controller;
    let owner = state.owner;
    game.state.emit(GameEvent::Sacrificed { object: obj, controller });
    turn::move_object(game, obj, ZoneId::graveyard(owner));
    true
}

fn set_tapped(game: &mut Game, obj: ObjectId, tapped: bool) {
    let current = match game.state.object(obj) {
        Some(o) => o.tapped,
        None => return,
    };
    if current == tapped {
        return;
    }
    if let Some(o) = game.state.object_mut(obj) {
        o.tapped = tapped;
    }
    if tapped {
        game.state.emit(GameEvent::Tapped { object: obj });
        game.push_event(MatchEvent::Tapped { card: obj });
    } else {
        game.state.emit(GameEvent::Untapped { object: obj });
        game.push_event(MatchEvent::Untapped { card: obj });
    }
}

/// Muda a contagem de marcadores e devolve o que de fato foi aplicado — que não
/// é o pedido quando se remove mais do que há (CR 122.1c). Quem danifica
/// planeswalker e batalha precisa desse número para saber se o dano foi letal.
pub(super) fn change_counters(
    game: &mut Game,
    obj: ObjectId,
    kind: &CounterKind,
    delta: i32,
) -> i32 {
    if delta == 0 {
        return 0;
    }
    let Some(state) = game.state.object_mut(obj) else { return 0 };
    let current = state.counter(kind);
    // CR 122.1c — não existe quantidade negativa de marcador: remover mais do
    // que há em cima do objeto só remove o que há.
    let applied = if delta < 0 { -current.min(-delta) } else { delta };
    if applied == 0 {
        return 0;
    }
    state.add_counter(kind.clone(), applied);
    let event = if applied > 0 {
        GameEvent::CountersAdded { object: obj, kind: kind.clone(), amount: applied }
    } else {
        GameEvent::CountersRemoved { object: obj, kind: kind.clone(), amount: -applied }
    };
    game.state.emit(event);
    game.push_event(MatchEvent::CountersChanged {
        card: obj,
        kind: counter_label(kind),
        delta: applied,
    });
    applied
}

fn counter_label(kind: &CounterKind) -> String {
    match kind {
        CounterKind::Named(name) => name.clone(),
        other => format!("{other:?}"),
    }
}

fn gain_control(
    game: &mut Game,
    objects: &[ObjectId],
    new_controller: PlayerId,
    duration: Duration,
    ctx: &EvalCtx,
) {
    if duration == Duration::Instant {
        for obj in objects {
            let from = match game.state.object(*obj) {
                Some(o) => o.controller,
                None => continue,
            };
            if from == new_controller {
                continue;
            }
            if let Some(o) = game.state.object_mut(*obj) {
                o.controller = new_controller;
                // CR 302.6 — quem acabou de ganhar o controle não controlava a
                // criatura desde o começo do turno.
                o.summoning_sick = true;
            }
            game.state.emit(GameEvent::ControlChanged {
                object: *obj,
                from,
                to: new_controller,
            });
        }
        return;
    }
    for obj in objects {
        if let Some(o) = game.state.object_mut(*obj) {
            o.summoning_sick = true;
        }
    }
    push_continuous(
        game,
        objects,
        StaticModRuntime::GainControl(new_controller),
        duration,
        ctx,
    );
}

fn attach(game: &mut Game, equipment: ObjectId, host: ObjectId) {
    if equipment == host {
        return;
    }
    let both_present = game.state.object(equipment).is_some()
        && game
            .state
            .object(host)
            .is_some_and(|o| o.zone.kind == ZoneKind::Battlefield);
    if !both_present {
        return;
    }
    unattach(game, equipment);
    if let Some(eq) = game.state.object_mut(equipment) {
        eq.attached_to = Some(host);
    }
    if let Some(h) = game.state.object_mut(host) {
        if !h.attachments.contains(&equipment) {
            h.attachments.push(equipment);
        }
    }
    game.state
        .emit(GameEvent::Attached { equipment, to: host });
}

fn unattach(game: &mut Game, equipment: ObjectId) {
    let host = match game.state.object(equipment) {
        Some(o) => o.attached_to,
        None => return,
    };
    let Some(host) = host else { return };
    if let Some(eq) = game.state.object_mut(equipment) {
        eq.attached_to = None;
    }
    if let Some(h) = game.state.object_mut(host) {
        h.attachments.retain(|x| *x != equipment);
    }
    game.state
        .emit(GameEvent::Unattached { equipment, from: host });
}

// ---------------------------------------------------------------------------
// Efeitos contínuos (CR 611)
// ---------------------------------------------------------------------------

/// Registra um efeito contínuo já com os números calculados. CR 611.2c: o valor
/// é travado na resolução, não recalculado depois — por isso o parâmetro é
/// `StaticModRuntime` e não `StaticMod`.
fn push_continuous(
    game: &mut Game,
    affected: &[ObjectId],
    modification: StaticModRuntime,
    duration: Duration,
    ctx: &EvalCtx,
) {
    if affected.is_empty() {
        return;
    }
    if duration == Duration::Instant {
        // Modificação sem duração não tem como existir no sistema de camadas.
        game.state.push_log(
            "modificação contínua com duração instantânea ignorada",
            Some(ctx.controller),
        );
        return;
    }
    let id = game.state.next_effect_id;
    game.state.next_effect_id = game.state.next_effect_id.saturating_add(1);
    let timestamp = game.state.next_timestamp();
    let created_turn = game.state.turn;
    game.state.continuous.push(ContinuousEffect {
        id,
        source: ctx.source.unwrap_or(ObjectId::NONE),
        affected: affected.to_vec(),
        modification,
        duration,
        timestamp,
        created_turn,
        controller: ctx.controller,
    });
}

// ---------------------------------------------------------------------------
// Fichas (CR 111)
// ---------------------------------------------------------------------------

/// Reserva um id novo mantendo `objects` indexado por `id.0` — `GameState::object`
/// depende dessa coincidência para ser O(1) sem mapa.
fn alloc_object_id(game: &mut Game) -> ObjectId {
    let id = ObjectId(game.state.objects.len() as u32);
    // Mantém o gerador global à frente: outro subsistema pode consumir ids sem
    // criar `ObjectState` (item de pilha, por exemplo).
    loop {
        if game.state.id_gen.next_object().0 >= id.0 {
            break;
        }
    }
    id
}

/// Cria uma ficha no campo de batalha. A ficha nasce fora de qualquer zona e
/// entra pelo `turn::move_object`, que é quem emite `EnteredBattlefield`.
fn create_token(game: &mut Game, spec: &TokenSpec, controller: PlayerId) -> Option<ObjectId> {
    game.state.players.get(controller.index())?;
    let id = alloc_object_id(game);
    let timestamp = game.state.next_timestamp();
    let turn_number = game.state.turn;
    // Se o catálogo tiver uma carta com o nome da ficha, ela serve de base para
    // as camadas; senão a ficha vive só do `token_spec`.
    let card = game
        .db
        .id_by_name(&spec.name)
        .unwrap_or(CardDefId(u32::MAX));

    // Nasce no exílio *sem* entrar na lista da zona: é só um ponto de partida
    // neutro para a mudança de zona não emitir "saiu do campo".
    let mut state = ObjectState::new(id, card, controller, ZoneId::EXILE, timestamp);
    state.controller = controller;
    state.is_token = true;
    state.token_spec = Some(Box::new(spec.clone()));
    state.entered_turn = turn_number;
    if id.0 as usize != game.state.objects.len() {
        game.state
            .push_log(format!("id {id} fora de sequência: ficha não criada"), None);
        return None;
    }
    game.state.objects.push(state);

    turn::move_object(game, id, ZoneId::BATTLEFIELD);
    if let Some(o) = game.state.object_mut(id) {
        o.controller = controller;
    }
    game.push_event(MatchEvent::TokenCreated { card: id, controller });
    game.state
        .push_log(format!("criou a ficha {}", spec.name), Some(controller));
    Some(id)
}

/// Cria uma ficha que é cópia de `source` (CR 707.2, `Effect::CreateTokenCopy`).
///
/// Duas fontes de leitura, de propósito:
/// - nome/tipo/cor/P·T vêm de `layers::base_characteristics` — a ÚNICA
///   consulta do motor que já ignora toda camada contínua (anthem, +N/+N de
///   aura, marcador, troca de controle). Ler `layers::characteristics` (com
///   camada) aqui colaria o bônus de um anthem na ficha nova — exatamente o
///   que CR 707.2 proíbe ("as those values exist ... as printed", nunca como
///   modificado por efeito que agia sobre o ORIGINAL).
/// - habilidades vêm de `game.abilities_of`, a mesma fonte que gatilho e
///   ativada já leem para QUALQUER objeto (ficha ou carta — ver
///   `engine/mod.rs::abilities_of`). `Characteristics::keywords` sozinho não
///   basta: carrega só a lista de palavra-chave da camada 6, nunca ativada,
///   disparada ou estática — usar só ele perderia o "{T}: ..." de um
///   Treasure copiado ou o "when ~ dies, ..." de um Zombie qualquer.
///
/// Marcador, dano marcado e efeito contínuo que já agia sobre `source` NÃO
/// entram — nem em `base_characteristics` nem aqui —, exatamente como CR
/// 707.2 exige e a lista de o quê fica de fora nos comentários de
/// `Effect::CreateTokenCopy` já promete.
fn create_token_copy(
    game: &mut Game,
    source: ObjectId,
    modifiers: &CopyModifiers,
    controller: PlayerId,
) -> Option<ObjectId> {
    let base = layers::base_characteristics(game, source)?;
    let abilities = game.abilities_of(source);

    let mut type_line = base.type_line;
    if modifiers.not_legendary {
        type_line.supertypes.retain(|s| *s != Supertype::Legendary);
    }
    for t in &modifiers.add_types.types {
        if !type_line.types.contains(t) {
            type_line.types.push(*t);
        }
    }
    type_line.subtypes.extend(modifiers.add_types.subtypes.iter().cloned());

    let mut keywords = base.keywords;
    for k in &modifiers.add_keywords {
        if !keywords.contains(k) {
            keywords.push(k.clone());
        }
    }

    let (power, toughness) = modifiers.set_pt.unwrap_or((base.power, base.toughness));
    let colors = match &modifiers.set_colors {
        Some(cs) => cs.clone(),
        None => base.colors.iter().collect(),
    };

    let spec = TokenSpec {
        name: base.name,
        type_line,
        colors,
        power,
        toughness,
        keywords,
        // A ficha PRECISA possuir as habilidades: ela sobrevive ao objeto
        // copiado. Aqui a cópia é o comportamento certo, não o custo que
        // `abilities_of` evita devolvendo `Cow`.
        abilities: abilities.into_owned(),
        art_key: None,
    };
    create_token(game, &spec, controller)
}

fn put_token_attacking(game: &mut Game, spec: &TokenSpec, controller: PlayerId) {
    let Some(id) = create_token(game, spec, controller) else { return };
    let defender = game
        .state
        .opponents(controller)
        .into_iter()
        .find(|p| game.state.players.get(p.index()).is_some_and(|s| !s.has_lost));
    let Some(defender) = defender else { return };
    let target = Defender::Player(defender);
    if let Some(o) = game.state.object_mut(id) {
        o.combat.attacking = Some(target);
    }
    // CR 508.3a — colocada atacando, a ficha nunca foi declarada atacante, então
    // não dispara gatilhos de "ataca".
    game.state
        .emit(GameEvent::Attacked { object: id, defender: target });
}

// ---------------------------------------------------------------------------
// Pilha
// ---------------------------------------------------------------------------

fn counter_spell(game: &mut Game, stack_id: ObjectId, unless_pays: Option<&Cost>, ctx: &EvalCtx) {
    let Some(index) = game.state.stack.iter().position(|it| it.id == stack_id) else {
        game.state.push_log(
            format!("{stack_id} não está mais na pilha: contramágica sem efeito"),
            Some(ctx.controller),
        );
        return;
    };
    if let Some(cost) = unless_pays {
        let owner = game.state.stack[index].controller;
        // CR 118.5 — "a menos que pague": o controlador da mágica escolhe.
        //
        // Fonte `None` de propósito: quem paga é o controlador da mágica
        // anulada, e a fonte do efeito é a contramágica, que é de OUTRO
        // jogador. Passá-la deixaria o pagador virar ou tirar marcador de um
        // permanente que não é dele.
        //
        // `ctx.x`, não `0`: quando o preço é "{X}" (Mindswipe, Clash of
        // Wills, Overrule...), CR 601.2b já fixou X no lançamento da
        // CONTRAMÁGICA, e `ctx.x` é o mesmo `StackItem::x_value` que
        // `Value::X` lê para "deals X damage"/"gain X life" na mesma carta
        // (ver `query::eval_value`). Passar `0` aqui SEMPRE zerava os pips de
        // `{X}` em `build_reqs`, e "pagar {X}" virava pagar nada — a
        // contramágica nunca contramagicava. (24/08/2026)
        if offer_cost(game, owner, cost, None, ctx.x, "pagar para não anular") {
            game.state
                .push_log("pagou o custo e a mágica não foi anulada", Some(owner));
            return;
        }
    }
    stack::counter_item(game, stack_id);
}

/// CR 118.5 — oferece `cost` a `player` e devolve `true` se ele pagou de fato.
///
/// Ponto ÚNICO do motor para "a menos que ... pague". `counter_spell` e
/// [`Effect::UnlessPays`] passam os dois por aqui, então a ordem — *pode*
/// pagar, *quer* pagar, pagou mesmo — é a mesma nos dois e uma correção vale
/// para os dois. Antes de 21/08/2026 essa sequência existia solta dentro de
/// `counter_spell` e era o único "unless" do motor.
///
/// `source` é o objeto de onde saem as parcelas que agem sobre a FONTE ({T},
/// tirar marcador). Ela só deve ser passada quando quem paga a controla:
/// `cast::can_pay_from` confere `controller == player` e devolve `false` caso
/// contrário, o que é a degradação segura, mas cobrar {T} do permanente errado
/// nunca é o que a carta diz.
///
/// Não poder pagar e não querer pagar dão no mesmo resultado (`false`), como CR
/// 118.5 manda; a diferença fica só no log, porque no jogo real ela importa
/// para quem está assistindo.
fn offer_cost(
    game: &mut Game,
    player: PlayerId,
    cost: &Cost,
    source: Option<ObjectId>,
    x: u32,
    prompt: &str,
) -> bool {
    // `can_pay_from` em vez de `can_pay`: `can_pay` fixa `source = None` e
    // `x = 0`, e com isso {T} e "remova um marcador de ~" passariam na
    // conferência sem ninguém checar se a fonte está desvirada ou tem marcador
    // — custo de graça, e a carta travaria na hora de pagar de verdade.
    if !cast::can_pay_from(game, player, source, cost, x) {
        game.state
            .push_log(format!("não pode {prompt}"), Some(player));
        return false;
    }
    if !ask_confirm(game, player, prompt) {
        return false;
    }
    match cast::pay_cost_from(game, player, source, cost, x, &[]) {
        Ok(()) => true,
        Err(err) => {
            game.state
                .push_log(format!("pagamento falhou: {err}"), Some(player));
            false
        }
    }
}

/// Copia uma mágica na pilha (CR 707.10). A cópia não é um objeto-carta: ela
/// existe só como item de pilha.
fn copy_spell(game: &mut Game, stack_id: ObjectId, new_targets: bool, ctx: &EvalCtx) {
    let Some(index) = game.state.stack.iter().position(|it| it.id == stack_id) else {
        return;
    };
    let original = game.state.stack[index].clone();
    let id = alloc_object_id(game);
    let copy = StackItem {
        id,
        kind: StackItemKind::CopiedSpell {
            original: original.kind.source(),
            source_card: original.card,
        },
        controller: ctx.controller,
        card: original.card,
        face: original.face,
        targets: original.targets.clone(),
        x_value: original.x_value,
        modes: original.modes.clone(),
        trigger_ctx: original.trigger_ctx.clone(),
        remembered: Vec::new(),
        optional_confirmed: original.optional_confirmed,
    };
    // A cópia entra acima do original. A ponta "de cima" de `state.stack` é
    // descoberta em vez de assumida: `stack::peek` é a autoridade.
    let top_is_first = game.state.stack.len() >= 2
        && match stack::peek(game) {
            Some(top) => game.state.stack.first().is_some_and(|f| f.id == top.id),
            None => false,
        };
    if top_is_first {
        game.state.stack.insert(index, copy);
    } else {
        game.state.stack.insert(index + 1, copy);
    }
    if new_targets {
        // Escolher alvos novos exige reenumerar alvos legais da mágica copiada,
        // o que depende da definição da carta: a cópia mantém os alvos.
        game.state.push_log(
            "cópia mantém os alvos originais: escolha de novos alvos não suportada",
            Some(ctx.controller),
        );
    }
    game.state
        .push_log("copiou uma mágica na pilha", Some(ctx.controller));
}

// ---------------------------------------------------------------------------
// Mana
// ---------------------------------------------------------------------------

fn add_mana_symbol(game: &mut Game, player: PlayerId, symbol: ManaSymbol) {
    let Some(state) = game.state.players.get_mut(player.index()) else { return };
    match symbol {
        ManaSymbol::Colored(c) => state.mana_pool.add(Some(c), 1),
        ManaSymbol::Colorless | ManaSymbol::Snow => state.mana_pool.add(None, 1),
        ManaSymbol::Generic(n) => state.mana_pool.add(None, n as u16),
        // Híbrido produzido por efeito: a primeira cor é a escolha determinística.
        ManaSymbol::Hybrid(a, _) | ManaSymbol::HybridPhyrexian(a, _) => state.mana_pool.add(Some(a), 1),
        ManaSymbol::MonoHybrid(c) | ManaSymbol::Phyrexian(c) => state.mana_pool.add(Some(c), 1),
        ManaSymbol::X => {}
    }
}

// ---------------------------------------------------------------------------
// Combate
// ---------------------------------------------------------------------------

/// CR 701.13 — as duas criaturas causam dano igual ao próprio poder ao mesmo
/// tempo, então os dois poderes são lidos antes de qualquer dano ser marcado.
fn fight(game: &mut Game, a: ObjectId, b: ObjectId) {
    let power_a = layers::characteristics(game, a).map(|c| c.power);
    let power_b = layers::characteristics(game, b).map(|c| c.power);
    let (Some(power_a), Some(power_b)) = (power_a, power_b) else {
        game.state
            .push_log("luta cancelada: criatura sem características", None);
        return;
    };
    let mut batch: Vec<Damage> = Vec::new();
    if power_a > 0 {
        batch.push(Damage::from_source(
            game,
            Some(a),
            DamageTarget::Object(b),
            power_a,
            DamageKind::Noncombat,
        ));
    }
    if power_b > 0 {
        batch.push(Damage::from_source(
            game,
            Some(b),
            DamageTarget::Object(a),
            power_b,
            DamageKind::Noncombat,
        ));
    }
    // O lote é o que torna "ao mesmo tempo" verdade: a criatura que morre nesta
    // troca ainda causou o dano dela.
    damage::deal(game, &batch);
}

// ---------------------------------------------------------------------------
// Fluxo
// ---------------------------------------------------------------------------

/// Executa o corpo do `ForEach` uma vez por objeto, com `ctx.selected` apontando
/// para o item da volta. O valor anterior é restaurado no fim para que um
/// `ForEach` aninhado não corrompa o de fora.
fn for_each_ids(game: &mut Game, ids: &[ObjectId], body: &Effect, ctx: &mut EvalCtx) {
    let previous = ctx.selected;
    for id in ids {
        if game.state.is_over() {
            break;
        }
        ctx.selected = Some(*id);
        resolve_effect(game, body, ctx);
    }
    ctx.selected = previous;
}

fn resolve_modal(game: &mut Game, choose: u8, options: &[(String, Effect)], ctx: &mut EvalCtx) {
    if options.is_empty() || choose == 0 {
        return;
    }
    let labels: Vec<String> = options.iter().map(|(label, _)| label.clone()).collect();
    let wanted = (choose as usize).min(options.len());
    let action = game.ask(Request::ChooseModes {
        player: ctx.controller,
        prompt: "escolha os modos".to_string(),
        options: labels,
        choose: wanted as u8,
    });
    let mut modes: Vec<u8> = match action {
        Action::ChooseModes { modes } => modes,
        _ => Vec::new(),
    };
    // CR 700.2d — o mesmo modo não pode ser escolhido duas vezes.
    modes.retain(|m| (*m as usize) < options.len());
    modes.dedup();
    if modes.len() != wanted {
        modes = (0..wanted as u8).collect();
    }
    // Modos resolvem na ordem impressa, não na ordem escolhida (CR 601.2b).
    let mut ordered = modes;
    ordered.sort_unstable();
    for index in ordered {
        if game.state.is_over() {
            return;
        }
        if let Some((_, effect)) = options.get(index as usize) {
            resolve_effect(game, effect, ctx);
        }
    }
}

/// Modal com alvo por modo (CR 601.2b).
///
/// Diferença de fundo para `resolve_modal`: aqui os modos **não** são
/// perguntados de novo. Eles já foram escolhidos ao lançar, e os alvos foram
/// escolhidos para eles; perguntar outra vez faria o modo sorteado na
/// resolução ler os alvos do modo sorteado no lançamento.
///
/// Layout dos alvos — o outro lado de `Effect::modal_target_specs`: os alvos
/// dos modos escolhidos ocupam a **cauda** de `ctx.targets`, na ordem impressa
/// dos modos. O começo da cauda sai do tamanho dela, e não de um índice
/// guardado, para que a conta continue certa quando a habilidade também tiver
/// alvos fixos antes do modal.
fn resolve_modal_targeted(
    game: &mut Game,
    choose: u8,
    options: &[crate::ir::ModalOption],
    ctx: &mut EvalCtx,
) {
    let modes = crate::ir::normalize_modes(&ctx.modes, choose, options.len());
    if modes.is_empty() {
        return;
    }
    // A conta é em POSIÇÕES de `ctx.targets`, não em número de specs: um spec
    // de "up to two" ocupa duas posições, e medir por `len()` da lista de
    // specs faria a cauda começar no lugar errado a partir do primeiro modo
    // com alvo de quantidade.
    let tail: usize = modes
        .iter()
        .filter_map(|m| options.get(*m as usize))
        .map(|opt| crate::ir::target_slot_count(&opt.targets))
        .sum();
    let mut offset = ctx.targets.len().saturating_sub(tail);

    for index in modes {
        let Some(opt) = options.get(index as usize) else { continue };
        let width = crate::ir::target_slot_count(&opt.targets);
        let slice: Vec<TargetChoice> = ctx
            .targets
            .get(offset..offset + width)
            .map(<[TargetChoice]>::to_vec)
            .unwrap_or_default();
        offset += width;
        if game.state.is_over() {
            return;
        }
        // Dentro do modo, `ObjRef::Target(0)` é o primeiro alvo **do modo**.
        // O contexto de fora é devolvido depois: um modal aninhado num
        // `ForEach` não pode deixar o de fora com a lista trocada.
        let outer = std::mem::replace(&mut ctx.targets, slice);
        resolve_effect(game, &opt.effect, ctx);
        ctx.targets = outer;
    }
}

// ---------------------------------------------------------------------------
// Enumeração de opções (consumida por `Game::legal_actions_for`)
// ---------------------------------------------------------------------------

/// Combinações de `choose` modos entre `count` disponíveis, em ordem crescente
/// e determinística.
pub fn mode_options(count: usize, choose: u8) -> Vec<Action> {
    if count == 0 || choose == 0 {
        return vec![Action::ChooseModes { modes: Vec::new() }];
    }
    let k = (choose as usize).min(count);
    let pool: Vec<u8> = (0..count.min(u8::MAX as usize) as u8).collect();
    let mut out: Vec<Vec<u8>> = Vec::new();
    combinations(&pool, k, &mut Vec::new(), 0, &mut out, MAX_MODE_OPTIONS);
    if out.is_empty() {
        out.push(pool.into_iter().take(k).collect());
    }
    out.into_iter()
        .map(|modes| Action::ChooseModes { modes })
        .collect()
}

/// Todos os subconjuntos de tamanho entre `min` e `max`, com teto de opções.
/// A ordem é sempre a mesma para a mesma entrada — determinismo é requisito.
pub fn selection_options(candidates: &[ObjectId], min: u8, max: u8) -> Vec<Action> {
    let len = candidates.len();
    let lo = (min as usize).min(len);
    let hi = (max as usize).min(len);
    if hi == 0 || lo > hi {
        // Impossível atender ao mínimo: a única resposta é a lista inteira, o
        // que mantém o motor com ao menos uma ação legal.
        let objects = candidates.iter().copied().take(hi).collect();
        return vec![Action::SelectObjects { objects }];
    }
    let mut out: Vec<Vec<ObjectId>> = Vec::new();
    for k in lo..=hi {
        if out.len() >= MAX_SELECTION_OPTIONS {
            break;
        }
        combinations(candidates, k, &mut Vec::new(), 0, &mut out, MAX_SELECTION_OPTIONS);
    }
    if out.is_empty() {
        out.push(candidates.iter().copied().take(lo).collect());
    }
    out.into_iter()
        .map(|objects| Action::SelectObjects { objects })
        .collect()
}

/// Particionamentos ordenados de um scry/surveil: cada carta vai para o topo ou
/// para o destino alternativo, preservando a ordem relativa; para topos com duas
/// cartas ou mais a ordem invertida também é oferecida.
pub fn arrange_options(cards: &[ObjectId]) -> Vec<Action> {
    if cards.is_empty() {
        return vec![Action::ArrangeCards { top: Vec::new(), alt: Vec::new() }];
    }
    let n = cards.len().min(16);
    let mut splits: Vec<(Vec<ObjectId>, Vec<ObjectId>)> = Vec::new();
    let total = 1usize << n;
    for mask in 0..total {
        if splits.len() >= MAX_ARRANGE_OPTIONS {
            break;
        }
        let mut top = Vec::new();
        let mut alt = Vec::new();
        for (i, card) in cards.iter().take(n).enumerate() {
            if mask & (1 << i) == 0 {
                top.push(*card);
            } else {
                alt.push(*card);
            }
        }
        splits.push((top, alt));
    }
    let mut out: Vec<Action> = splits
        .iter()
        .map(|(top, alt)| Action::ArrangeCards { top: top.clone(), alt: alt.clone() })
        .collect();
    for (top, alt) in &splits {
        if out.len() >= MAX_ARRANGE_OPTIONS {
            break;
        }
        if top.len() >= 2 {
            let mut reversed = top.clone();
            reversed.reverse();
            out.push(Action::ArrangeCards { top: reversed, alt: alt.clone() });
        }
    }
    out.truncate(MAX_ARRANGE_OPTIONS);
    out
}

/// Combinações de tamanho `k`, em ordem lexicográfica de índice, com teto.
fn combinations<T: Copy>(
    pool: &[T],
    k: usize,
    current: &mut Vec<T>,
    start: usize,
    out: &mut Vec<Vec<T>>,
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
// Testes
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    // `unwrap`/`expect` em teste e idiomatico: o teste PRECISA explodir quando
    // a premissa falha. O atributo e interno ao modulo de teste, e nao do
    // arquivo, para o codigo de producao acima seguir coberto pelo lint.
    #![allow(clippy::unwrap_used, clippy::expect_used)]
    use super::*;
    use crate::card::{CardDatabase, CardDef};
    use crate::engine::{Agent, GameConfig, PlayerConfig};
    use crate::ids::CardDefId;
    use crate::mana::{ColorSet, ManaCost};
    use crate::state::GameOutcome;
    use crate::types::{CardType, Rarity, Supertype, TypeLine};
    use std::sync::Arc;

    /// Agente que responde de uma fila roteirizada e passa quando ela acaba.
    struct Scripted {
        answers: std::collections::VecDeque<Action>,
    }

    impl Scripted {
        fn boxed(answers: Vec<Action>) -> Box<dyn Agent> {
            Box::new(Scripted { answers: answers.into() })
        }
    }

    impl Agent for Scripted {
        fn name(&self) -> &str {
            "scripted"
        }
        fn decide(&mut self, _game: &Game, _request: &Request, legal: &[Action]) -> Action {
            self.answers
                .pop_front()
                .unwrap_or_else(|| legal.first().cloned().unwrap_or(Action::PassPriority))
        }
    }

    fn bear() -> CardDef {
        CardDef {
            id: CardDefId(0),
            name: "Grizzly Bears".to_string(),
            mana_cost: ManaCost::FREE,
            type_line: TypeLine {
                supertypes: Vec::new(),
                types: vec![CardType::Creature],
                subtypes: vec!["Bear".to_string()],
            },
            color_override: None,
            power: Some(2),
            toughness: Some(2),
            loyalty: None,
            abilities: Vec::new(),
            spell_effect: None,
            spell_targets: Vec::new(),
            oracle_text: String::new(),
            flavor_text: None,
            rarity: Rarity::Common,
            set_code: "TST".to_string(),
            collector_number: "1".to_string(),
            artist: None,
            art_key: None,
        }
    }

    fn game_with(answers: Vec<Action>) -> Game {
        let mut db = CardDatabase::new(vec![bear()]);
        db.reindex();
        let deck: Vec<CardDefId> = vec![CardDefId(0); 10];
        let players = vec![
            PlayerConfig { name: "A".to_string(), deck: deck.clone(), commander: None },
            PlayerConfig { name: "B".to_string(), deck, commander: None },
        ];
        let agents: Vec<Box<dyn Agent>> = vec![Scripted::boxed(answers), Scripted::boxed(Vec::new())];
        let config = GameConfig { allow_mulligan: false, ..GameConfig::default() };
        match Game::new(Arc::new(db), players, agents, config, 42) {
            Ok(g) => g,
            Err(err) => panic!("montagem de teste falhou: {err}"),
        }
    }

    /// Segunda carta de teste, exigida por `reveal_until`/`sort_last_revealed`:
    /// `game_with` só cadastra "Grizzly Bears", e um baralho de UM tipo só não
    /// prova busca nenhuma — toda carta revelada seria criatura, "até achar
    /// terreno" nunca teria um MISS de verdade para separar do MATCH.
    fn island() -> CardDef {
        CardDef {
            id: CardDefId(1),
            name: "Island".to_string(),
            mana_cost: ManaCost::FREE,
            type_line: TypeLine {
                supertypes: vec![Supertype::Basic],
                types: vec![CardType::Land],
                subtypes: vec!["Island".to_string()],
            },
            color_override: None,
            power: None,
            toughness: None,
            loyalty: None,
            abilities: Vec::new(),
            spell_effect: None,
            spell_targets: Vec::new(),
            oracle_text: String::new(),
            flavor_text: None,
            rarity: Rarity::Common,
            set_code: "TST".to_string(),
            collector_number: "2".to_string(),
            artist: None,
            art_key: None,
        }
    }

    /// Baralho misto (metade urso, metade ilha) para provar que `reveal_until`
    /// de fato PARA no primeiro terreno em vez de revelar a biblioteca
    /// inteira — o que `game_with` (baralho homogêneo) não consegue exercitar.
    fn game_with_lands_and_bears() -> Game {
        let mut db = CardDatabase::new(vec![bear(), island()]);
        db.reindex();
        let deck: Vec<CardDefId> =
            vec![CardDefId(0); 5].into_iter().chain(vec![CardDefId(1); 5]).collect();
        let players = vec![
            PlayerConfig { name: "A".to_string(), deck: deck.clone(), commander: None },
            PlayerConfig { name: "B".to_string(), deck, commander: None },
        ];
        let agents: Vec<Box<dyn Agent>> =
            vec![Scripted::boxed(Vec::new()), Scripted::boxed(Vec::new())];
        let config = GameConfig { allow_mulligan: false, ..GameConfig::default() };
        match Game::new(Arc::new(db), players, agents, config, 42) {
            Ok(g) => g,
            Err(err) => panic!("montagem de teste falhou: {err}"),
        }
    }

    fn ctx_of(game: &Game) -> EvalCtx {
        let source = game.state.objects.first().map(|o| o.id);
        EvalCtx {
            source,
            controller: PlayerId::P0,
            ..EvalCtx::default()
        }
    }

    /// Duas cópias no campo de batalha. CR 120.3 — dano só se marca em
    /// permanente, então carta parada na biblioteca não serve de alvo.
    fn two_on_battlefield(game: &mut Game) -> (ObjectId, ObjectId) {
        let ids = turn::zone_objects(game, ZoneId::library(PlayerId::P0));
        let (a, b) = match ids.as_slice() {
            [a, b, ..] => (*a, *b),
            _ => panic!("biblioteca de teste com objetos insuficientes"),
        };
        turn::move_object(game, a, ZoneId::BATTLEFIELD);
        turn::move_object(game, b, ZoneId::BATTLEFIELD);
        (a, b)
    }

    /// Dano de efeito montado à mão, para os testes que precisam ligar toque
    /// mortal ou vínculo com a vida sem inventar uma carta que os tenha.
    fn hit(source: ObjectId, target: ObjectId, amount: i32) -> Damage {
        Damage {
            source,
            controller: Some(PlayerId::P0),
            target: DamageTarget::Object(target),
            amount,
            kind: DamageKind::Noncombat,
            deathtouch: false,
            lifelink: false,
            infect: false,
            colors: ColorSet::COLORLESS,
        }
    }

    /// Recorte de Duress/Thoughtseize: "Target opponent reveals their hand.
    /// You choose a nonland card from it. That player discards that card."
    /// Prova as duas coisas que a rodada pediu: a informação REALMENTE chega
    /// a um evento público (não fica presa dentro do `Effect::Reveal`, que o
    /// resto do IR nem lê), e a cadeia inteira resolve na carta certa — o
    /// mesmo objeto que o log de "revelou" cita é o que acaba no cemitério.
    #[test]
    fn revelar_mao_emite_evento_publico_e_a_escolha_vira_descarte() {
        use crate::ir::ZoneScope;

        let mut game = game_with(Vec::new());
        // Duas cartas na mão de P1 — é a "mão" que "target opponent" revela.
        let library_p1 = turn::zone_objects(&game, ZoneId::library(PlayerId::P1));
        let hand_cards: Vec<ObjectId> = library_p1.into_iter().take(2).collect();
        assert_eq!(hand_cards.len(), 2, "biblioteca de teste sem cartas suficientes");
        for card in &hand_cards {
            turn::move_object(&mut game, *card, ZoneId::hand(PlayerId::P1));
        }

        let mut ctx = ctx_of(&game);
        ctx.controller = PlayerId::P0;
        // "target opponent" já escolhido no lançamento: alvo 0 é o jogador P1.
        ctx.targets = vec![TargetChoice::Player(PlayerId::P1)];

        let hand_of_target = Selector {
            zone: ZoneScope::Hand,
            filter: Filter::Any,
            owner_scope: Some(PlayerRef::Target(0)),
            max: None,
        };
        // Medido como DELTA, e nao como total: `game_with` ja distribui a mao
        // inicial, entao P1 tem sete cartas antes das duas que este teste poe
        // la. Afirmar "sobrou 1" so valeria com mao vazia, e a premissa errada
        // fazia o teste falhar num mecanismo que estava certo.
        let mao_antes = turn::zone_objects(&game, ZoneId::hand(PlayerId::P1)).len();
        let cemiterio_antes = turn::zone_objects(&game, ZoneId::graveyard(PlayerId::P1)).len();

        let effect = Effect::Sequence(vec![
            Effect::Reveal { source: hand_of_target.clone() },
            Effect::ChooseFromZone { source: hand_of_target, chooser: PlayerRef::You },
            Effect::DiscardObject { target: ObjRef::Remembered(0) },
        ]);
        resolve_effect(&mut game, &effect, &mut ctx);

        // A revelação é PÚBLICA: o nome da carta aparece no evento de
        // partida, não só num log interno que nenhum viewer lê.
        assert!(
            game.match_events.iter().any(|e| {
                matches!(e, MatchEvent::Log { text } if text.contains("Grizzly Bears"))
            }),
            "Effect::Reveal não emitiu MatchEvent::Log com o nome da carta revelada: {:?}",
            game.match_events
        );
        // A escolha (P0, sem fila de respostas, cai no primeiro candidato
        // legal — `Game::ask`) foi de fato descartada por QUEM TINHA a carta
        // na mão (P1), não por quem escolheu (P0, CR 701.8 invertido).
        assert_eq!(
            turn::zone_objects(&game, ZoneId::hand(PlayerId::P1)).len(),
            mao_antes - 1,
            "exatamente UMA carta devia ter saído da mão de quem revelou"
        );
        assert_eq!(
            turn::zone_objects(&game, ZoneId::graveyard(PlayerId::P1)).len(),
            cemiterio_antes + 1,
            "a carta escolhida devia estar no cemitério de quem a revelou, não no de quem escolheu"
        );
        assert_eq!(
            turn::zone_objects(&game, ZoneId::graveyard(PlayerId::P0)).len(),
            0,
            "CR 701.8 invertido: quem ESCOLHE não é quem descarta"
        );
    }

    /// Recorte de Clifftop Lookout: "reveal cards from the top of your
    /// library until you reveal a land card. Put that card onto the
    /// battlefield tapped and the rest on the bottom of your library in a
    /// random order." Prova as duas coisas que a rodada pediu: a carta que
    /// casou realmente sai do topo, entra virada no campo, e o log público
    /// registra o que foi revelado — e as que NÃO casaram (os "misses" pelo
    /// caminho) voltam para a MESMA biblioteca, não somem nem vão para a
    /// mão por engano.
    #[test]
    fn clifftop_lookout_revela_ate_terreno_poe_virado_e_devolve_o_resto() {
        let mut game = game_with_lands_and_bears();
        let mut ctx = ctx_of(&game);
        ctx.controller = PlayerId::P0;

        // Reordena o topo à mão: `move_object_top` empurra cada chamada para
        // o topo absoluto, então construir [urso, urso, ilha, ...] exige
        // empurrar a ilha primeiro e os ursos depois, na ordem inversa da
        // pilha final.
        let library = turn::zone_objects(&game, ZoneId::library(PlayerId::P0));
        let bears: Vec<ObjectId> =
            library.iter().copied().filter(|&o| game.card_name(o) == "Grizzly Bears").take(2).collect();
        let island = library
            .iter()
            .copied()
            .find(|&o| game.card_name(o) == "Island")
            .expect("baralho de teste sem ilha");
        assert_eq!(bears.len(), 2, "baralho de teste sem ursos suficientes");
        turn::move_object_top(&mut game, island, ZoneId::library(PlayerId::P0));
        for &b in bears.iter().rev() {
            turn::move_object_top(&mut game, b, ZoneId::library(PlayerId::P0));
        }
        let topo = turn::zone_objects(&game, ZoneId::library(PlayerId::P0));
        assert_eq!(&topo[0..3], &[bears[0], bears[1], island], "topo não ficou na ordem esperada");

        let biblioteca_antes = turn::zone_objects(&game, ZoneId::library(PlayerId::P0)).len();
        let campo_antes = turn::zone_objects(&game, ZoneId::BATTLEFIELD).len();
        let mao_antes = turn::zone_objects(&game, ZoneId::hand(PlayerId::P0)).len();

        let effect = Effect::Sequence(vec![
            Effect::RevealUntil {
                filter: Filter::HasType(CardType::Land),
                count: Value::Const(1),
                player: PlayerRef::You,
            },
            Effect::SortLastRevealed {
                matched: RevealDest::Battlefield { tapped: true },
                rest: RevealDest::BottomOfLibrary { random: true },
            },
        ]);
        resolve_effect(&mut game, &effect, &mut ctx);

        // A revelação é PÚBLICA — mesma exigência do teste de Duress acima.
        assert!(
            game.match_events.iter().any(|e| matches!(e, MatchEvent::Log { text } if text.contains("Island"))),
            "reveal_until não emitiu MatchEvent::Log com o nome da carta revelada: {:?}",
            game.match_events
        );

        // A ilha (a que casou) foi para o campo, VIRADA.
        assert!(
            turn::zone_objects(&game, ZoneId::BATTLEFIELD).contains(&island),
            "a carta que casou devia estar no campo de batalha"
        );
        assert_eq!(
            game.state.object(island).map(|o| o.tapped),
            Some(true),
            "\"onto the battlefield tapped\" não deixou a carta virada"
        );
        assert_eq!(
            turn::zone_objects(&game, ZoneId::BATTLEFIELD).len(),
            campo_antes + 1,
            "exatamente UMA carta devia ter entrado no campo"
        );

        // Os dois ursos (miss) voltaram para a MESMA biblioteca — não foram
        // para a mão, nem descartados, nem ficaram presos em `ctx.remembered`.
        assert_eq!(mao_antes, turn::zone_objects(&game, ZoneId::hand(PlayerId::P0)).len(), "miss não devia ir para a mão");
        let biblioteca_depois = turn::zone_objects(&game, ZoneId::library(PlayerId::P0));
        assert_eq!(
            biblioteca_depois.len(),
            biblioteca_antes - 1,
            "só a carta que casou devia ter saído da biblioteca (os misses voltam pro fundo)"
        );
        assert!(biblioteca_depois.contains(&bears[0]) && biblioteca_depois.contains(&bears[1]), "os dois misses devem continuar na biblioteca");
        assert!(ctx.remembered.is_empty(), "o lote transitório devia ter sido consumido inteiro");
    }

    fn log_count(game: &Game, needle: &str) -> usize {
        game.state
            .log
            .iter()
            .filter(|entry| entry.text.contains(needle))
            .count()
    }

    #[test]
    fn sequencia_com_for_each_roda_o_corpo_uma_vez_por_objeto() {
        let mut game = game_with(vec![
            Action::Confirm { yes: true },
            Action::Confirm { yes: true },
            Action::Confirm { yes: true },
            Action::Confirm { yes: true },
        ]);
        let ids: Vec<ObjectId> = game.state.objects.iter().take(2).map(|o| o.id).collect();
        let mut ctx = ctx_of(&game);
        ctx.selected = None;

        // Sequência de dois `May` por item: quatro confirmações no total.
        let body = Effect::Sequence(vec![
            Effect::May { do_: Box::new(Effect::Nothing), prompt: "um".to_string() },
            Effect::May { do_: Box::new(Effect::Nothing), prompt: "dois".to_string() },
        ]);
        for_each_ids(&mut game, &ids, &body, &mut ctx);

        assert_eq!(log_count(&game, "aceitou: um"), 2);
        assert_eq!(log_count(&game, "aceitou: dois"), 2);
        // `ctx.selected` volta ao valor anterior para não vazar para fora do laço.
        assert_eq!(ctx.selected, None);
    }

    #[test]
    fn modify_pt_cria_efeito_continuo_com_valores_travados() {
        let mut game = game_with(Vec::new());
        let id = match game.state.objects.first() {
            Some(o) => o.id,
            None => panic!("estado de teste sem objetos"),
        };
        let ctx = ctx_of(&game);

        push_continuous(
            &mut game,
            &[id],
            StaticModRuntime::ModifyPT(2, 3),
            Duration::EndOfTurn,
            &ctx,
        );

        assert_eq!(game.state.continuous.len(), 1);
        let effect = match game.state.continuous.first() {
            Some(e) => e,
            None => panic!("efeito contínuo não registrado"),
        };
        // O número está travado no efeito (CR 611.2c), não é um `Value` a reavaliar.
        assert_eq!(effect.modification, StaticModRuntime::ModifyPT(2, 3));
        assert_eq!(effect.affected, vec![id]);
        assert_eq!(effect.duration, Duration::EndOfTurn);
        assert_eq!(effect.created_turn, game.state.turn);
        assert!(effect.timestamp > 0, "efeito contínuo precisa de timestamp");
    }

    #[test]
    fn duracao_instantanea_nao_cria_efeito_continuo() {
        let mut game = game_with(Vec::new());
        let id = match game.state.objects.first() {
            Some(o) => o.id,
            None => panic!("estado de teste sem objetos"),
        };
        let ctx = ctx_of(&game);
        push_continuous(
            &mut game,
            &[id],
            StaticModRuntime::ModifyPT(1, 1),
            Duration::Instant,
            &ctx,
        );
        assert!(game.state.continuous.is_empty());
    }

    #[test]
    fn may_recusado_nao_faz_nada() {
        let mut game = game_with(vec![Action::Confirm { yes: false }]);
        let objects_before = game.state.objects.len();
        let continuous_before = game.state.continuous.len();
        let mut ctx = ctx_of(&game);

        let effect = Effect::May {
            do_: Box::new(Effect::CreateToken {
                spec: TokenSpec {
                    name: "Soldier".to_string(),
                    type_line: TypeLine::default(),
                    colors: Vec::new(),
                    power: 1,
                    toughness: 1,
                    keywords: Vec::new(),
                    abilities: Vec::new(),
                    art_key: None,
                },
                count: Value::Const(1),
                controller: PlayerRef::You,
            }),
            prompt: "criar ficha".to_string(),
        };
        resolve_effect(&mut game, &effect, &mut ctx);

        assert_eq!(log_count(&game, "recusou: criar ficha"), 1);
        assert_eq!(log_count(&game, "aceitou: criar ficha"), 0);
        assert_eq!(game.state.objects.len(), objects_before);
        assert_eq!(game.state.continuous.len(), continuous_before);
        assert!(game.state.battlefield().is_empty());
    }

    #[test]
    fn dano_com_toque_mortal_marca_a_flag() {
        let mut game = game_with(Vec::new());
        let (source, target) = two_on_battlefield(&mut game);

        let mut d = hit(source, target, 3);
        d.deathtouch = true;
        damage::deal(&mut game, &[d]);

        let obj = match game.state.object(target) {
            Some(o) => o,
            None => panic!("alvo sumiu"),
        };
        assert_eq!(obj.damage, 3);
        assert!(obj.deathtouch_damage, "dano de toque mortal precisa marcar a flag");
        assert!(game.state.event_queue.iter().any(|e| matches!(
            e,
            GameEvent::DamageDealt { deathtouch: true, amount: 3, .. }
        )));
        assert!(game
            .match_events
            .iter()
            .any(|e| matches!(e, MatchEvent::DamageDealt { lethal: true, .. })));
    }

    #[test]
    fn dano_sem_toque_mortal_nao_marca_a_flag() {
        let mut game = game_with(Vec::new());
        let (source, target) = two_on_battlefield(&mut game);
        damage::deal(&mut game, &[hit(source, target, 1)]);
        damage::deal(&mut game, &[hit(source, target, 1)]);
        let obj = match game.state.object(target) {
            Some(o) => o,
            None => panic!("alvo sumiu"),
        };
        // Dano acumula na mesma criatura até a limpeza (CR 120.3).
        assert_eq!(obj.damage, 2);
        assert!(!obj.deathtouch_damage);
    }

    #[test]
    fn vinculo_com_a_vida_da_vida_ao_controlador_da_fonte() {
        let mut game = game_with(Vec::new());
        let (source, target) = two_on_battlefield(&mut game);
        let before = game.state.player(PlayerId::P0).life;
        let mut d = hit(source, target, 4);
        d.lifelink = true;
        damage::deal(&mut game, &[d]);
        assert_eq!(game.state.player(PlayerId::P0).life, before + 4);
    }

    #[test]
    fn ficha_entra_no_campo_e_emite_evento() {
        let mut game = game_with(Vec::new());
        let spec = TokenSpec {
            name: "Soldier".to_string(),
            type_line: TypeLine {
                supertypes: Vec::new(),
                types: vec![CardType::Creature],
                subtypes: vec!["Soldier".to_string()],
            },
            colors: Vec::new(),
            power: 1,
            toughness: 1,
            keywords: Vec::new(),
            abilities: Vec::new(),
            art_key: None,
        };
        let id = match create_token(&mut game, &spec, PlayerId::P0) {
            Some(id) => id,
            None => panic!("ficha não foi criada"),
        };
        let obj = match game.state.object(id) {
            Some(o) => o,
            None => panic!("ficha sem estado"),
        };
        assert!(obj.is_token);
        assert_eq!(obj.controller, PlayerId::P0);
        assert!(obj.on_battlefield());
        // CR 302.6 — ficha entra com enjoo de invocação como qualquer criatura.
        assert!(obj.summoning_sick);
        assert!(game.state.battlefield().contains(id));
        assert!(game
            .match_events
            .iter()
            .any(|e| matches!(e, MatchEvent::TokenCreated { .. })));
        assert!(game
            .state
            .event_queue
            .iter()
            .any(|e| matches!(e, GameEvent::EnteredBattlefield { .. })));
    }

    #[test]
    fn perder_o_jogo_por_efeito_encerra_a_partida() {
        let mut game = game_with(Vec::new());
        let mut ctx = ctx_of(&game);
        ctx.controller = PlayerId::P0;
        turn::lose_game(&mut game, PlayerId::P1, LossReason::Effect);
        assert_eq!(game.state.outcome, GameOutcome::Winner(PlayerId::P0));
        // Partida encerrada não resolve mais efeito nenhum.
        let before = game.state.log.len();
        resolve_effect(
            &mut game,
            &Effect::May { do_: Box::new(Effect::Nothing), prompt: "tarde".to_string() },
            &mut ctx,
        );
        assert_eq!(game.state.log.len(), before);
    }

    #[test]
    fn contadores_nao_ficam_negativos() {
        let mut game = game_with(Vec::new());
        let id = match game.state.objects.first() {
            Some(o) => o.id,
            None => panic!("estado de teste sem objetos"),
        };
        change_counters(&mut game, id, &CounterKind::PlusOnePlusOne, 2);
        change_counters(&mut game, id, &CounterKind::PlusOnePlusOne, -5);
        let obj = match game.state.object(id) {
            Some(o) => o,
            None => panic!("objeto sumiu"),
        };
        assert_eq!(obj.counter(&CounterKind::PlusOnePlusOne), 0);
    }

    #[test]
    fn mode_options_enumera_combinacoes() {
        let opts = mode_options(3, 1);
        assert_eq!(opts.len(), 3);
        let opts = mode_options(3, 2);
        assert_eq!(opts.len(), 3);
        assert!(opts.contains(&Action::ChooseModes { modes: vec![0, 1] }));
        assert!(opts.contains(&Action::ChooseModes { modes: vec![1, 2] }));
        // Escolher mais modos que o disponível não pode gerar lista vazia.
        assert_eq!(mode_options(2, 5).len(), 1);
        assert_eq!(mode_options(0, 1).len(), 1);
    }

    #[test]
    fn selection_options_respeita_min_e_max() {
        let ids = [ObjectId(1), ObjectId(2), ObjectId(3)];
        let opts = selection_options(&ids, 1, 2);
        // 3 de tamanho 1 + 3 de tamanho 2.
        assert_eq!(opts.len(), 6);
        assert!(opts.contains(&Action::SelectObjects { objects: vec![ObjectId(1)] }));
        assert!(opts.contains(&Action::SelectObjects {
            objects: vec![ObjectId(2), ObjectId(3)]
        }));
        // Determinismo: mesma entrada, mesma saída na mesma ordem.
        assert_eq!(opts, selection_options(&ids, 1, 2));
        assert!(!selection_options(&[], 0, 3).is_empty());
        assert!(selection_options(&ids, 0, 3).len() <= MAX_SELECTION_OPTIONS);
    }

    #[test]
    fn arrange_options_cobre_topo_e_alternativo() {
        let ids = [ObjectId(7), ObjectId(8)];
        let opts = arrange_options(&ids);
        assert!(!opts.is_empty());
        assert!(opts.len() <= MAX_ARRANGE_OPTIONS);
        assert!(opts.contains(&Action::ArrangeCards {
            top: vec![ObjectId(7), ObjectId(8)],
            alt: Vec::new()
        }));
        assert!(opts.contains(&Action::ArrangeCards {
            top: Vec::new(),
            alt: vec![ObjectId(7), ObjectId(8)]
        }));
        // A ordem invertida do topo precisa estar disponível — é o ponto do scry.
        assert!(opts.contains(&Action::ArrangeCards {
            top: vec![ObjectId(8), ObjectId(7)],
            alt: Vec::new()
        }));
        assert_eq!(opts, arrange_options(&ids));
    }

    // -----------------------------------------------------------------------
    // "A menos que ... pague" (CR 118.5)
    // -----------------------------------------------------------------------

    /// Castigo observável sem alvo e sem pergunta: empilha em `extra_turns` e
    /// deixa rastro no log. Serve de "o `otherwise` rodou" nos testes abaixo.
    fn unless(cost: Cost) -> Effect {
        Effect::UnlessPays {
            who: PlayerRef::You,
            cost,
            otherwise: Box::new(Effect::ExtraTurn { player: PlayerRef::You }),
        }
    }

    fn life_p0(game: &Game) -> i32 {
        match game.state.players.first() {
            Some(p) => p.life,
            None => panic!("estado de teste sem jogadores"),
        }
    }

    #[test]
    fn unless_pays_pagando_evita_o_castigo() {
        let mut game = game_with(vec![Action::Confirm { yes: true }]);
        let mut ctx = ctx_of(&game);

        resolve_effect(&mut game, &unless(Cost::PayLife(Value::Const(3))), &mut ctx);

        assert_eq!(life_p0(&game), 17, "o custo tem de ser cobrado de verdade");
        assert!(game.state.extra_turns.is_empty(), "quem pagou não sofre o castigo");
    }

    #[test]
    fn unless_pays_recusando_sofre_o_castigo() {
        let mut game = game_with(vec![Action::Confirm { yes: false }]);
        let mut ctx = ctx_of(&game);

        resolve_effect(&mut game, &unless(Cost::PayLife(Value::Const(3))), &mut ctx);

        assert_eq!(life_p0(&game), 20, "recusar não pode cobrar nada");
        assert_eq!(game.state.extra_turns.len(), 1);
    }

    /// Não *poder* pagar e não *querer* pagar dão no mesmo (CR 118.5). A
    /// confirmação nem chega a ser pedida: a fila do agente sai intacta.
    #[test]
    fn unless_pays_sem_recurso_nao_pergunta_e_castiga() {
        let mut game = game_with(vec![Action::Confirm { yes: true }]);
        let mut ctx = ctx_of(&game);

        resolve_effect(&mut game, &unless(Cost::PayLife(Value::Const(999))), &mut ctx);

        assert_eq!(life_p0(&game), 20);
        assert_eq!(game.state.extra_turns.len(), 1);
        assert_eq!(log_count(&game, "não pode pagar o custo"), 1);
    }

    /// A armadilha que este trabalho existia para fechar: `cast::can_pay` fixa
    /// `source = None`, e com ela {T} passava na conferência sem ninguém olhar
    /// a fonte — custo de graça e carta travada na partida real.
    /// `offer_cost` passa a fonte, então fonte já virada não paga.
    #[test]
    fn unless_pays_com_tap_nao_e_de_graca_quando_a_fonte_ja_esta_virada() {
        let mut game = game_with(vec![Action::Confirm { yes: true }]);
        let (id, _) = two_on_battlefield(&mut game);
        if let Some(o) = game.state.object_mut(id) {
            o.tapped = true;
        }
        let mut ctx = ctx_of(&game);
        ctx.source = Some(id);

        resolve_effect(&mut game, &unless(Cost::Tap), &mut ctx);

        assert_eq!(game.state.extra_turns.len(), 1, "fonte virada não paga {{T}}");
    }

    #[test]
    fn unless_pays_com_tap_vira_a_fonte_quando_ela_esta_desvirada() {
        let mut game = game_with(vec![Action::Confirm { yes: true }]);
        let (id, _) = two_on_battlefield(&mut game);
        let mut ctx = ctx_of(&game);
        ctx.source = Some(id);

        resolve_effect(&mut game, &unless(Cost::Tap), &mut ctx);

        assert!(game.state.extra_turns.is_empty());
        assert!(
            game.state.object(id).is_some_and(|o| o.tapped),
            "pagar {{T}} tem de virar a fonte, não só devolver `true`"
        );
    }

    /// Mesma armadilha, outra parcela: fonte sem marcador não paga "remova um
    /// marcador de ~".
    #[test]
    fn unless_pays_com_marcador_ausente_nao_paga() {
        let mut game = game_with(vec![Action::Confirm { yes: true }]);
        let (id, _) = two_on_battlefield(&mut game);
        let mut ctx = ctx_of(&game);
        ctx.source = Some(id);

        let cost = Cost::RemoveCounters(1, CounterKind::PlusOnePlusOne);
        resolve_effect(&mut game, &unless(cost), &mut ctx);

        assert_eq!(game.state.extra_turns.len(), 1);
    }

    /// A fonte é do controlador do efeito, não de quem paga: cobrar {T} de um
    /// oponente viraria permanente alheio. `can_pay_from` recusa, e o castigo
    /// acontece — que é o desfecho seguro.
    #[test]
    fn unless_pays_de_oponente_nao_vira_permanente_alheio() {
        let mut game = game_with(Vec::new());
        let (id, _) = two_on_battlefield(&mut game);
        let mut ctx = ctx_of(&game);
        ctx.source = Some(id);

        let effect = Effect::UnlessPays {
            who: PlayerRef::Opponents,
            cost: Cost::Tap,
            otherwise: Box::new(Effect::ExtraTurn { player: PlayerRef::You }),
        };
        resolve_effect(&mut game, &effect, &mut ctx);

        assert!(
            game.state.object(id).is_some_and(|o| !o.tapped),
            "permanente do controlador não pode ser virado por oponente"
        );
        assert_eq!(game.state.extra_turns.len(), 1);
    }

    /// Recorte de "Slave of Bolas" ("Gain control of target creature. ...
    /// Sacrifice it at the beginning of the next end step."): a criatura é de
    /// P1 (dono), mas está sob controle de P0 quando é sacrificada — e a
    /// FONTE do "sacrifice it" (aqui, `ctx.controller`) é de um terceiro
    /// papel ainda, P1, simulando uma Aura presa à criatura antes dela ser
    /// roubada. Três jogadores possíveis, e só um é o certo: `Effect::
    /// SacrificeObject` existe exatamente porque `Effect::Sacrifice` (que só
    /// sabe "um JOGADOR escolhe por filtro") não tem como expressar "quem
    /// sacrifica é o controlador ATUAL de um objeto já identificado" — ver o
    /// comentário da variante em `ir.rs`.
    #[test]
    fn sacrifice_object_sacrifica_pelo_controlador_do_objeto_nao_do_efeito() {
        let mut game = game_with(Vec::new());
        let obj = *turn::zone_objects(&game, ZoneId::library(PlayerId::P1))
            .first()
            .expect("biblioteca de teste sem objetos");
        turn::move_object(&mut game, obj, ZoneId::BATTLEFIELD);
        // Simula o roubo: o objeto continua sendo DE P1 (owner nunca muda de
        // zona a zona), mas quem o CONTROLA agora é P0.
        if let Some(o) = game.state.object_mut(obj) {
            o.controller = PlayerId::P0;
        }

        let mut ctx = ctx_of(&game);
        ctx.controller = PlayerId::P1;
        ctx.targets = vec![TargetChoice::Object(obj)];

        let cemiterio_p1_antes = turn::zone_objects(&game, ZoneId::graveyard(PlayerId::P1)).len();

        resolve_effect(&mut game, &Effect::SacrificeObject { target: ObjRef::Target(0) }, &mut ctx);

        assert!(
            !game.state.battlefield().contains(obj),
            "objeto sacrificado não pode continuar no campo de batalha"
        );
        assert_eq!(
            turn::zone_objects(&game, ZoneId::graveyard(PlayerId::P1)).len(),
            cemiterio_p1_antes + 1,
            "objeto sacrificado vai para o cemitério do DONO (CR 400.7): P1, não P0"
        );
        assert!(
            game.state.event_queue.iter().any(|e| matches!(
                e,
                GameEvent::Sacrificed { object, controller: PlayerId::P0 } if *object == obj
            )),
            "quem sacrifica é o CONTROLADOR DO OBJETO (P0), não o controlador do \
             efeito (P1, em ctx.controller): {:?}",
            game.state.event_queue
        );
    }

    /// Tar Pit Warrior ("When this creature becomes the target of a spell or
    /// ability, sacrifice it."): o "it" tem de virar `TriggerSource`, e a
    /// diferença entre as duas referências é a carta funcionar ou nunca fazer
    /// nada.
    ///
    /// Em `BecomesTarget`, `triggers::match_condition` grava `trigger_object`
    /// = o ITEM DE PILHA que alvejou (é o que Ward precisa anular) e
    /// `trigger_source` = o objeto alvejado. Item de pilha não está no campo,
    /// então `sacrifice_object` cai no guard de zona e devolve `false` sem
    /// emitir nada — a criatura sobrevive em 100% das vezes, com a carta
    /// marcada como jogável. O teste prova as duas metades: `TriggerSource`
    /// sacrifica, `TriggerObject` não mexe em nada. (29/08/2026)
    #[test]
    fn sacrifice_it_de_becomes_target_pega_a_criatura_nao_o_item_de_pilha() {
        let mut game = game_with(Vec::new());
        let criatura = *turn::zone_objects(&game, ZoneId::library(PlayerId::P0))
            .first()
            .expect("biblioteca de teste sem objetos");
        turn::move_object(&mut game, criatura, ZoneId::BATTLEFIELD);

        // O item de pilha que alvejou: id reservado, nunca no campo — é
        // exatamente o que `trigger_object` guarda nesta condição.
        let item_de_pilha = super::stack::reserve_stack_id(&game);

        let mut ctx = ctx_of(&game);
        ctx.trigger.trigger_object = Some(item_de_pilha);
        ctx.trigger.trigger_source = Some(criatura);

        // A referência ERRADA não faz nada — e é silenciosa, que é o que a
        // torna cara: nenhum erro, nenhum evento, a carta parece funcionar.
        resolve_effect(
            &mut game,
            &Effect::SacrificeObject { target: ObjRef::TriggerObject },
            &mut ctx,
        );
        assert!(
            game.state.battlefield().contains(criatura),
            "TriggerObject é o item de pilha: não podia sacrificar a criatura"
        );

        resolve_effect(
            &mut game,
            &Effect::SacrificeObject { target: ObjRef::TriggerSource },
            &mut ctx,
        );
        assert!(
            !game.state.battlefield().contains(criatura),
            "TriggerSource é a criatura alvejada: tinha de sair do campo"
        );
        assert_eq!(
            turn::zone_objects(&game, ZoneId::graveyard(PlayerId::P0)).len(),
            1,
            "a criatura sacrificada vai para o cemitério do dono (CR 400.7)"
        );
    }

    /// Recorte de "Give // Take" ("Remove all +1/+1 counters from target
    /// creature or planeswalker. Draw that many cards."): a segunda frase
    /// fala da quantidade REMOVIDA, não da pedida — e CR 122.1c não deixa
    /// remover mais marcador do que o objeto tem. Pede a remoção de 5 num
    /// objeto com só 2, e confere que a compra seguinte (`Value::
    /// ChosenNumber`) tira exatamente 2 cartas, não 5 e não 0.
    #[test]
    fn remove_counters_conta_o_removido_nao_o_pedido() {
        let mut game = game_with(Vec::new());
        // UM objeto só (não `two_on_battlefield`): a compra que a segunda
        // frase faz precisa de biblioteca com cartas sobrando, e um segundo
        // objeto puxado à toa consumiria a carta que faltaria depois.
        let obj = *turn::zone_objects(&game, ZoneId::library(PlayerId::P0))
            .first()
            .expect("biblioteca de teste sem objetos");
        turn::move_object(&mut game, obj, ZoneId::BATTLEFIELD);
        if let Some(o) = game.state.object_mut(obj) {
            o.add_counter(CounterKind::PlusOnePlusOne, 2);
        }

        let mut ctx = ctx_of(&game);
        ctx.controller = PlayerId::P0;
        ctx.targets = vec![TargetChoice::Object(obj)];
        let mao_antes = turn::zone_objects(&game, ZoneId::hand(PlayerId::P0)).len();

        let effect = Effect::Sequence(vec![
            Effect::RemoveCounters {
                target: ObjRef::Target(0),
                kind: CounterKind::PlusOnePlusOne,
                count: Value::Const(5),
            },
            Effect::DrawCards { count: Value::ChosenNumber, player: PlayerRef::You },
        ]);
        resolve_effect(&mut game, &effect, &mut ctx);

        assert_eq!(
            game.state.object(obj).map(|o| o.counter(&CounterKind::PlusOnePlusOne)),
            Some(0),
            "os dois marcadores que existiam deviam ter sido removidos"
        );
        assert_eq!(
            turn::zone_objects(&game, ZoneId::hand(PlayerId::P0)).len(),
            mao_antes + 2,
            "\"draw that many cards\" tem de comprar o REMOVIDO (2), não o PEDIDO (5)"
        );
        assert!(
            game.state.event_queue.iter().any(|e| matches!(
                e,
                GameEvent::CountersRemoved { object, kind: CounterKind::PlusOnePlusOne, amount: 2 }
                    if *object == obj
            )),
            "evento de remoção precisa registrar o delta APLICADO (2), não o pedido (5): {:?}",
            game.state.event_queue
        );
    }
}
