// `unwrap`/`expect` em teste e idiomatico: o teste PRECISA explodir quando a
// premissa falha, e a mensagem de panico E o relatorio. O gate de clippy do
// projeto liga `unwrap_used`/`expect_used`, que sao lints da categoria
// `restriction`, pensados para producao. Sem esta isencao o gate nunca fecha.
//
// Precisa estar AQUI e nao no lib.rs: teste de integracao em tests/ e crate
// separado, compilado sem cfg(test) ativo no crate da lib.
#![allow(clippy::unwrap_used, clippy::expect_used)]

//! CR 608.2b — "if you do" / "if you don't": o encadeamento entre uma ação
//! (opcional ou mandatória) e a frase SEGUINTE que só acontece se a primeira
//! de fato tiver acontecido.
//!
//! **Por que este arquivo existe.** Antes desta rodada o IR não tinha
//! `Condition` nenhuma para "a ação anterior aconteceu" — só a ação em si, via
//! `Effect::May` (ver o comentário histórico em
//! `mtg-import/src/compile/effect_player.rs::reveal_top_card_if_type`). 377
//! cartas do catálogo (`data/catalog.db`) reprovavam só por causa disso.
//!
//! **O que este arquivo PROVA, e o que `compile/effect.rs::tests_if_then` (o
//! outro lado da costura) já prova sozinho:** aqui é o MOTOR — dado o IR já
//! montado, `Condition::LastActionHappened` lê o que de fato aconteceu na
//! resolução, nunca o que foi "tentado". Do lado do compilador está provado
//! que o texto vira essa IR corretamente (e que texto parecido, mas que NÃO é
//! esta forma, continua reprovando pelo motivo de sempre).
//!
//! A distinção que mais importa (CUIDADO da rodada): "if you do" não é "if you
//! can". Um `Effect::May` recusado (o jogador NÃO QUIS) e um
//! `Effect::SacrificeObject` sobre um objeto que já não está mais em campo (a
//! ação NÃO PÔDE acontecer, sem nenhuma recusa envolvida) são dois jeitos
//! diferentes de chegar em "não aconteceu", e os dois têm de acender a mesma
//! bandeira `false` — nunca só o primeiro.
mod common;

use common::*;

use mtg_core::action::{Action, Request};
use mtg_core::card::{Ability, TriggerCondition, TriggeredAbility};
use mtg_core::engine::{resolve, stack, triggers, turn};
use mtg_core::ids::PlayerId;
use mtg_core::ir::{Condition, Effect, ObjRef, PlayerRef, Selector, Value};
use mtg_core::zone::ZoneId;

const P0: PlayerId = PlayerId::P0;
const P1: PlayerId = PlayerId::P1;

fn gain_life(n: i32) -> Effect {
    Effect::GainLife { amount: Value::c(n), player: PlayerRef::You }
}

fn draw_cards(n: i32) -> Effect {
    Effect::DrawCards { count: Value::c(n), player: PlayerRef::You }
}

/// Gatilho de teste — mesmos valores-padrão que `interactions_core.rs` usa
/// (a habilidade em si nunca é opcional; a opcionalidade mora DENTRO do
/// `effect`, via `Effect::May`, que é exatamente a peça desta rodada).
fn triggered(trigger: TriggerCondition, effect: Effect) -> TriggeredAbility {
    TriggeredAbility {
        trigger,
        intervening_if: Condition::Always,
        targets: Vec::new(),
        effect,
        optional: false,
        once_per_turn: false,
        triggers_from_graveyard: false,
        text: "gatilho de teste".to_string(),
    }
}

/// "When ~ enters, you may gain 1 life. If you do, draw a card." — a forma
/// dominante do catálogo (Keldon Raider, Excavating Anurid, Viashino
/// Racketeer... texto real, trocando "discard a card" por "gain 1 life" só
/// para não depender do tamanho da mão de teste).
fn may_then_draw_ability() -> TriggeredAbility {
    triggered(
        TriggerCondition::EntersBattlefield(Selector::creatures()),
        Effect::Sequence(vec![
            Effect::May { do_: Box::new(gain_life(1)), prompt: "ganhar 1 de vida".to_string() },
            Effect::Conditional {
                cond: Condition::LastActionHappened,
                then_do: Box::new(draw_cards(1)),
                else_do: None,
            },
        ]),
    )
}

/// CR 603.5/608.2b — recusar o "you may" da frase anterior é diferente de a
/// habilidade inteira ser opcional: aqui a habilidade SEMPRE dispara e
/// resolve; é só a compra que depende da escolha de dentro.
#[test]
fn may_recusado_nao_compra_carta() {
    let mut setup = Setup::empty();
    let mut fonte = creature_def("Fonte de Teste", 1, 1);
    fonte.abilities.push(Ability::Triggered(may_then_draw_ability()));
    let fonte_id = setup.add_card(fonte);
    let bear = setup.add_card(creature_def("Urso de Teste", 2, 2));
    setup.deck(P0, &[fonte_id]);
    setup.fill(P0, bear, 5);
    setup.fill(P1, bear, 5);

    let agents = vec![
        ScriptedAgent::new("A", |request, legal| {
            if matches!(request, Request::ConfirmOptional { .. }) {
                return Action::Confirm { yes: false };
            }
            default_action(legal)
        })
        .boxed(),
        FixedAgent::passing("B").boxed(),
    ];
    let mut game = setup.build(agents);

    let vida_antes = life(&game, P0);
    let mao_antes = zone(&game, ZoneId::hand(P0)).len();

    put_on_battlefield(&mut game, "Fonte de Teste", P0);
    triggers::collect(&mut game);
    stack::put_triggers_on_stack(&mut game);
    assert_eq!(game.state.stack.len(), 1, "o gatilho (mandatório) foi para a pilha");
    stack::resolve_top(&mut game);

    assert_eq!(life(&game, P0), vida_antes, "recusou o \"you may\": vida não muda");
    assert_eq!(
        zone(&game, ZoneId::hand(P0)).len(),
        mao_antes,
        "\"if you do\" com a ação RECUSADA não pode comprar carta nenhuma"
    );
}

/// O par do teste acima: aceito o "you may", a compra tem de acontecer — senão
/// a recusa do teste anterior não estava provando nada (podia ser um `Effect`
/// que nunca compra, recusado ou não).
#[test]
fn may_aceito_encadeia_com_if_you_do() {
    let mut setup = Setup::empty();
    let mut fonte = creature_def("Fonte de Teste", 1, 1);
    fonte.abilities.push(Ability::Triggered(may_then_draw_ability()));
    let fonte_id = setup.add_card(fonte);
    let bear = setup.add_card(creature_def("Urso de Teste", 2, 2));
    setup.deck(P0, &[fonte_id]);
    setup.fill(P0, bear, 5);
    setup.fill(P1, bear, 5);

    let agents = vec![
        ScriptedAgent::new("A", |request, legal| {
            if matches!(request, Request::ConfirmOptional { .. }) {
                return Action::Confirm { yes: true };
            }
            default_action(legal)
        })
        .boxed(),
        FixedAgent::passing("B").boxed(),
    ];
    let mut game = setup.build(agents);

    let vida_antes = life(&game, P0);
    let mao_antes = zone(&game, ZoneId::hand(P0)).len();

    put_on_battlefield(&mut game, "Fonte de Teste", P0);
    triggers::collect(&mut game);
    stack::put_triggers_on_stack(&mut game);
    stack::resolve_top(&mut game);

    assert_eq!(life(&game, P0), vida_antes + 1, "aceitou o \"you may\": ganhou a vida");
    assert_eq!(
        zone(&game, ZoneId::hand(P0)).len(),
        mao_antes + 1,
        "\"if you do\" com a ação ACEITA e cumprida tem de comprar a carta"
    );
}

/// CUIDADO da rodada: "if you do" não é "if you can". Aqui NÃO HÁ `Effect::
/// May` nenhum — a ação é mandatória (`Effect::SacrificeObject`) — e mesmo
/// assim ela pode deixar de acontecer, porque o objeto já não está mais no
/// campo de batalha quando a resolução chega (ele saiu por outro caminho
/// antes, o equivalente de "a fonte foi destruída em resposta ao próprio
/// gatilho"). Isto prova que `Condition::LastActionHappened` lê o que
/// ACONTECEU, não "houve uma tentativa" — a diferença entre um jogador que
/// recusou e uma ação que nunca teve como se cumprir.
#[test]
fn sacrificio_mandatorio_que_falha_de_verdade_nao_encadeia() {
    let mut setup = Setup::empty();
    let alvo_id = setup.add_card(creature_def("Alvo de Teste", 1, 1));
    setup.fill(P0, alvo_id, 5);
    setup.fill(P1, alvo_id, 5);
    let mut game = setup.build_passing();
    let alvo = put_on_battlefield(&mut game, "Alvo de Teste", P0);

    // O objeto já saiu do campo ANTES desta resolução chegar — nenhuma
    // recusa envolvida, a ação simplesmente não tem mais o que sacrificar.
    turn::move_object(&mut game, alvo, ZoneId::graveyard(P0));

    let vida_antes = life(&game, P0);
    let mut ctx = eval_ctx(alvo, P0, Vec::new());
    let effect = Effect::Sequence(vec![
        Effect::SacrificeObject { target: ObjRef::SelfObject },
        Effect::Conditional {
            cond: Condition::LastActionHappened,
            then_do: Box::new(gain_life(99)),
            else_do: None,
        },
    ]);
    resolve::resolve_effect(&mut game, &effect, &mut ctx);

    assert_eq!(
        life(&game, P0),
        vida_antes,
        "sacrifício que não pôde acontecer (objeto já fora do campo) não é \"if you do\": \
         nenhum ganho de vida podia ter rodado"
    );
}
