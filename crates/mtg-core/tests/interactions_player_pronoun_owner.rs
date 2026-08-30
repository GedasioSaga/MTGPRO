// `unwrap`/`expect` em teste e idiomatico: o teste PRECISA explodir quando a
// premissa falha, e a mensagem de panico E o relatorio. O gate de clippy do
// projeto liga `unwrap_used`/`expect_used`, que sao lints da categoria
// `restriction`, pensados para producao. Sem esta isencao o gate nunca fecha.
//
// Precisa estar AQUI e nao no lib.rs: teste de integracao em tests/ e crate
// separado, compilado sem cfg(test) ativo no crate da lib.
#![allow(clippy::unwrap_used, clippy::expect_used)]

//! Rodada 16 — anáfora de JOGADOR ("they"/"their"/"that player") como DONO de
//! um conjunto contado. O lado do COMPILADOR está provado em
//! `mtg-import/src/compile/tests.rs` (`their_como_dono_de_contagem_retoma_
//! quem_disparou` e vizinhos): dado o texto, o IR certo sai.
//!
//! **O que este arquivo prova, que o lado do compilador não alcança:** que o
//! MOTOR resolve `PlayerRef::TriggerPlayer` dentro de `Value::Sub`/
//! `Value::CardsInHandOf` corretamente A CADA disparo de um gatilho de
//! ESTRUTURA DE TURNO ("at the beginning of each opponent's upkeep") — e não
//! só a primeira vez. `resolve_players`/`Value::CardsInHandOf` já eram
//! genéricos e comprovados para `TriggerPlayer` via `Effect::Sacrifice`
//! (`interactions_multiplicador_dano.rs::trigger_player_cobra_so_do_
//! jogador_defensor`), mas SEMPRE por um único gatilho de ataque, disparado
//! uma vez. O que nunca foi provado: dois disparos CONSECUTIVOS do MESMO
//! gatilho de upkeep, para DOIS oponentes com contagens diferentes, cada um
//! lendo a PRÓPRIA mão — o cenário exato que travaria em silêncio se
//! `TriggerContext::trigger_player` vazasse do disparo anterior para o
//! seguinte (bug de estado compartilhado que só uma mesa de 3+ com valores
//! DIFERENTES por assento consegue expor; ver o comentário de
//! `mesa_de_tres` sobre por que duelo não bastaria).
//!
//! A carta é real (Viseling, texto de oráculo conferido em `data/catalog.db`,
//! 30/08/2026) e o `CardDef` é montado À MÃO — mesma convenção de
//! `interactions_multiplicador_dano.rs`: aqui o lado provado é o do motor,
//! dado o IR; o texto virar esse IR é provado do outro lado da costura.
mod common;

use common::*;

use mtg_core::card::{Ability, CardDatabase, CardDef, TriggerCondition, TriggeredAbility};
use mtg_core::engine::{Agent, Game, PlayerConfig};
use mtg_core::event::{GameEvent, Step};
use mtg_core::ids::PlayerId;
use mtg_core::ir::{Condition, Effect, PlayerRef, Value};
use mtg_core::types::CardType;

use std::sync::Arc;

const P0: PlayerId = PlayerId::P0;
const P1: PlayerId = PlayerId::P1;
const P2: PlayerId = PlayerId(2);

/// Viseling, oráculo real: "At the beginning of each opponent's upkeep, this
/// creature deals X damage to that player, where X is the number of cards in
/// their hand minus 4." O IR abaixo é exatamente o que
/// `mtg-import/src/compile/tests.rs::their_como_dono_de_contagem_retoma_
/// quem_disparou` prova que o compilador emite para este texto.
fn viseling() -> CardDef {
    let mut def = creature_def("Viseling de Teste", 2, 2);
    def.abilities.push(Ability::Triggered(TriggeredAbility {
        trigger: TriggerCondition::BeginningOfUpkeep(PlayerRef::Opponents),
        intervening_if: Condition::Always,
        targets: Vec::new(),
        effect: Effect::DealDamageToPlayer {
            amount: Value::Sub(
                Box::new(Value::CardsInHandOf(PlayerRef::TriggerPlayer)),
                Box::new(Value::Const(4)),
            ),
            player: PlayerRef::TriggerPlayer,
        },
        optional: false,
        once_per_turn: false,
        triggers_from_graveyard: false,
        text: "At the beginning of each opponent's upkeep, this creature deals X damage to \
               that player, where X is the number of cards in their hand minus 4."
            .to_string(),
    }));
    def
}

fn seat_cards() -> Vec<CardDef> {
    vec![viseling(), blank_card("Papel de Teste", "0", vec![CardType::Artifact])]
}

/// Mesa de TRÊS. Duelo não provaria nada: com um oponente só,
/// `PlayerRef::TriggerPlayer` e `PlayerRef::Opponents` sempre coincidem (o
/// mesmo cuidado que `interactions_multiplicador_dano.rs::mesa_de_quatro`
/// documenta), e um bug em que o motor sempre lê a mão do MESMO oponente —
/// nunca a de quem realmente está de upkeep — passaria despercebido. Com dois
/// oponentes de mão DIFERENTE, só o antecedente certo por disparo bate os
/// dois números.
fn mesa_de_tres() -> Game {
    let mut defs = seat_cards();
    for (i, def) in defs.iter_mut().enumerate() {
        def.id = mtg_core::ids::CardDefId(i as u32);
    }
    let ids: Vec<mtg_core::ids::CardDefId> = defs.iter().map(|d| d.id).collect();
    let mut db = CardDatabase::new(defs);
    db.reindex();
    let deck: Vec<mtg_core::ids::CardDefId> =
        ids.iter().flat_map(|id| std::iter::repeat_n(*id, 12)).collect();
    let players: Vec<PlayerConfig> = ["Alice", "Bob", "Carol"]
        .iter()
        .map(|n| PlayerConfig::new(*n, deck.clone()))
        .collect();
    let agents: Vec<Box<dyn Agent>> =
        (0..3).map(|i| FixedAgent::passing(&format!("bot{i}")).boxed()).collect();
    match Game::new(Arc::new(db), players, agents, test_config(), TEST_SEED) {
        Ok(g) => g,
        Err(e) => panic!("mesa de três não montou: {e}"),
    }
}

#[test]
fn each_opponents_upkeep_le_a_mao_de_quem_esta_disparando_nao_a_de_sempre() {
    let mut game = mesa_de_tres();
    put_on_battlefield(&mut game, "Viseling de Teste", P0);

    // P1 entra no upkeep com 7 cartas na mão: 7 - 4 = 3 de dano.
    for _ in 0..7 {
        put_in_hand(&mut game, "Papel de Teste", P1);
    }
    // P2 entra com só 2: 2 - 4 satura em 0, não em dano negativo nem pânico.
    for _ in 0..2 {
        put_in_hand(&mut game, "Papel de Teste", P2);
    }

    let vida_p1_antes = life(&game, P1);
    let vida_p2_antes = life(&game, P2);
    let vida_p0_antes = life(&game, P0);

    set_active(&mut game, P1);
    clear_pending_events(&mut game);
    game.state.emit(GameEvent::StepBegan { step: Step::Upkeep });
    resolve_stack(&mut game);

    assert_eq!(
        life(&game, P1),
        vida_p1_antes - 3,
        "upkeep de P1 (7 na mão): 7 - 4 = 3 de dano, para P1"
    );
    assert_eq!(life(&game, P2), vida_p2_antes, "P2 não estava de upkeep, não leva nada ainda");
    assert_eq!(life(&game, P0), vida_p0_antes, "P0 é o controlador, nunca é o oponente de si mesmo");

    // Segundo disparo do MESMO gatilho, agora para P2. Se `trigger_player`
    // vazasse do disparo anterior (ficasse travado em P1), este dano cairia
    // em P1 de novo, ou usaria a mão de P1 (7) em vez da de P2 (2).
    set_active(&mut game, P2);
    clear_pending_events(&mut game);
    game.state.emit(GameEvent::StepBegan { step: Step::Upkeep });
    resolve_stack(&mut game);

    assert_eq!(
        life(&game, P2),
        vida_p2_antes,
        "upkeep de P2 (2 na mão): 2 - 4 satura em 0 — sem dano, sem pânico"
    );
    assert_eq!(
        life(&game, P1),
        vida_p1_antes - 3,
        "segundo disparo não pode repetir o dano em P1 nem usar a mão errada"
    );
}
