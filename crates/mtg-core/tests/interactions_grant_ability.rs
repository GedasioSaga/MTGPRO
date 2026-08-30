// `unwrap`/`expect` em teste e idiomatico: o teste PRECISA explodir quando a
// premissa falha, e a mensagem de panico E o relatorio. O gate de clippy do
// projeto liga `unwrap_used`/`expect_used`, que sao lints da categoria
// `restriction`, pensados para producao. Sem esta isencao o gate nunca fecha,
// e quem roda o gate reporta falha que nao e dele.
//
// Precisa estar AQUI e nao no lib.rs: teste de integracao em tests/ e crate
// separado, compilado sem cfg(test) ativo no crate da lib, entao
// #![cfg_attr(test, allow(...))] no lib.rs nao alcanca este arquivo.
#![allow(clippy::unwrap_used, clippy::expect_used)]

//! CR 613.6, rodada 17 — "Conceder uma Ability inteira, não só Keyword".
//!
//! **Por que este arquivo existe.** Compilar a citação (`compile/tests.rs`)
//! prova que o PARSER entende a frase. Não prova que o MOTOR faz alguma coisa
//! com o resultado — e essa era exatamente a lacuna: `StaticModRuntime`
//! carregava `Keyword`, mas não uma `Ability` inteira, então a habilidade
//! citada não tinha onde morar em tempo de partida. Este arquivo ativa a
//! habilidade concedida de verdade (`cast::execute`) e confere o EFEITO —
//! quem tapa, quem toma dano, quem some quando o turno acaba.
//!
//! **CUIDADO 1 do relatório, provado aqui, não só afirmado:** "has" (Aura/
//! Equipamento) e "gains ... until end of turn" são mecanismos DIFERENTES.
//! `equipamento_concede_ativada_...` mostra que "has" sobrevive a
//! `expire_continuous_effects` (não está em `state.continuous`, é
//! recalculado a cada consulta via `attached_to`); `efeito_temporario_...`
//! mostra que "gains ... until end of turn" é exatamente o oposto — trava a
//! duração no momento da resolução e desaparece na limpeza mesmo que nada
//! tenha mudado a fonte.
//!
//! **CUIDADO 2 do relatório:** dentro da citação, "this creature" (já virado
//! "~" pelo normalizador global antes de chegar ao compilador) se refere ao
//! permanente RECEPTOR, não à Aura/Equipamento. `equipamento_concede_ativada_
//! e_ativacao_usa_a_criatura_como_fonte` prova isso pelo lado que quebra em
//! silêncio se alguém errar: quem TAPA ao ativar é a criatura, não o
//! Equipamento — e é exatamente esse campo que um `source` trocado deixaria
//! errado sem derrubar teste nenhum de compilação.
mod common;

use common::*;

use mtg_core::action::{Action, TargetChoice};
use mtg_core::card::{Ability, ActivatedAbility, CardDef, StaticAbility, StaticMod};
use mtg_core::engine::{cast, layers};
use mtg_core::ids::PlayerId;
use mtg_core::ir::{
    Condition, Cost, Duration, Effect, Filter, ObjRef, PlayerRef, Selector, StaticModRuntime,
    TargetKind, TargetSpec, TimingRestriction, Value,
};
use mtg_core::state::ContinuousEffect;
use mtg_core::types::CardType;

const P0: PlayerId = PlayerId::P0;
const P1: PlayerId = PlayerId::P1;

fn equipment_def(name: &str) -> CardDef {
    let mut c = card_def(name, vec![CardType::Artifact]);
    c.type_line.subtypes.push("Equipment".to_string());
    c
}

/// "{T}: Deal 1 damage to target opponent." — o corpo que a citação de
/// Viridian Longbow compilaria, com o alvo trocado para jogador (evita
/// depender de `Filter`/`Selector` de criatura só para provar entrega).
fn granted_activated_ability() -> ActivatedAbility {
    ActivatedAbility {
        cost: Cost::Tap,
        targets: vec![TargetSpec::single(TargetKind::Player(PlayerRef::Opponents), "jogador alvo")],
        effect: Effect::DealDamage { amount: Value::c(1), target: ObjRef::Target(0) },
        timing: TimingRestriction::Instant,
        restriction: Condition::always(),
        uses_per_turn: None,
        loyalty_change: None,
        text: "{T}: Deal 1 damage to target opponent.".to_string(),
    }
}

/// Equipamento cuja habilidade estática concede a ativada acima ao
/// hospedeiro — a mesma forma que `grant_ability_citation` compila para
/// "Equipped creature has "<ability>"".
fn equipment_with_granted_ability(name: &str) -> CardDef {
    let mut def = equipment_def(name);
    def.abilities = vec![Ability::Static(StaticAbility {
        condition: Condition::always(),
        affects: Selector::battlefield(Filter::AttachedHost),
        modification: StaticMod::GrantAbility(Box::new(Ability::Activated(granted_activated_ability()))),
        text: "Equipped creature has \"{T}: Deal 1 damage to target opponent.\"".to_string(),
    })];
    def
}

/// CR 613.6 de ponta a ponta: a criatura equipada ganha a ativada citada,
/// ativá-la de verdade tapa a CRIATURA (não o Equipamento — CUIDADO 2) e
/// causa o dano de verdade. Por cima, prova CUIDADO 1: a concessão continua
/// de pé depois de `expire_continuous_effects`, porque "has" nunca esteve em
/// `state.continuous` — é `StaticMod`, recalculado a cada consulta.
#[test]
fn equipamento_concede_ativada_e_ativacao_usa_a_criatura_como_fonte() {
    let mut setup = Setup::empty();
    let bear = setup.add_card(creature_def("Urso de Teste", 2, 2));
    let equip = setup.add_card(equipment_with_granted_ability("Arco de Teste"));
    setup.deck(P0, &[equip]);
    setup.fill(P0, bear, 1);
    setup.fill(P1, bear, 1);
    let mut game = setup.build_passing();

    let host = put_ready(&mut game, "Urso de Teste", P0);
    let equipment = put_on_battlefield(&mut game, "Arco de Teste", P0);

    let Some(o) = game.state.object_mut(equipment) else {
        panic!("{equipment} não existe: o equipamento precisa estar em campo");
    };
    o.attached_to = Some(host);
    let Some(o) = game.state.object_mut(host) else {
        panic!("{host} não existe: a criatura equipada precisa estar em campo");
    };
    o.attachments.push(equipment);

    assert!(
        mtg_core::card::activated_abilities(&game.abilities_of(host)).next().is_some(),
        "a criatura equipada tem de enxergar a ativada citada em abilities_of"
    );

    let life_before = life(&game, P1);
    let index = first_activated_index(&game, host);
    let action = Action::ActivateAbility {
        source: host,
        index,
        targets: vec![TargetChoice::Player(P1)],
        x: 0,
        mana_plan: Vec::new(),
    };
    if let Err(e) = cast::execute(&mut game, P0, action) {
        panic!("ativar a habilidade concedida pelo Equipamento falhou: {e}");
    }
    resolve_stack(&mut game);

    let Some(criatura) = game.state.object(host) else {
        panic!("{host} não pode ter saído do campo ao ativar a habilidade");
    };
    assert!(
        criatura.tapped,
        "CR 613.6/CUIDADO 2: ativar a habilidade concedida tem de virar a \
         CRIATURA equipada, não o Equipamento — a citação passa a ser dela"
    );
    let Some(equip_obj) = game.state.object(equipment) else {
        panic!("{equipment} não pode ter saído do campo");
    };
    assert!(
        !equip_obj.tapped,
        "o Equipamento não é a fonte da ativação — ele não deveria virar"
    );
    assert_eq!(
        life(&game, P1),
        life_before - 1,
        "a habilidade concedida tem de causar o dano de verdade, não só existir na lista"
    );

    // CUIDADO 1 — "has" não é "até o fim do turno". A limpeza de efeito
    // contínuo (`state.continuous`) não tem nada a ver com esta concessão.
    layers::expire_continuous_effects(&mut game);
    assert!(
        mtg_core::card::activated_abilities(&game.abilities_of(host)).next().is_some(),
        "a concessão de Equipamento continua de pé depois da limpeza de fim de \
         turno: ela dura enquanto o anexo durar, não um turno"
    );
}

/// Controle negativo: o MESMO Equipamento no campo, mas SEM anexar a
/// ninguém, não vaza a habilidade para uma criatura ao acaso. Sem este teste,
/// um bug em `Game::abilities_of` que ignorasse `attached_to` (ou testasse a
/// condição errada) passaria despercebido pelo teste positivo acima.
#[test]
fn equipamento_solto_nao_concede_a_habilidade_a_ninguem() {
    let mut setup = Setup::empty();
    let bear = setup.add_card(creature_def("Urso de Teste", 2, 2));
    let equip = setup.add_card(equipment_with_granted_ability("Arco de Teste"));
    setup.deck(P0, &[equip]);
    setup.fill(P0, bear, 1);
    setup.fill(P1, bear, 1);
    let mut game = setup.build_passing();

    let host = put_ready(&mut game, "Urso de Teste", P0);
    put_on_battlefield(&mut game, "Arco de Teste", P0);
    // Sem anexar: `attached_to` continua `None`, exatamente o estado com que
    // um permanente entra em campo.

    assert!(
        mtg_core::card::activated_abilities(&game.abilities_of(host)).next().is_none(),
        "Equipamento solto no campo não pode conceder a habilidade a uma \
         criatura qualquer — só ao que ele de fato equipa"
    );
}

/// "Target creature gains "<ability>" until end of turn." — mecanismo
/// DIFERENTE do "has" (CUIDADO 1): duração travada em `Duration::EndOfTurn`
/// via `StaticModRuntime::GrantAbility` em `state.continuous`, não
/// recalculada. A habilidade funciona enquanto vale (ativa de verdade, causa
/// dano de verdade) e desaparece na limpeza mesmo que a fonte continue no
/// campo — o oposto exato do teste de Equipamento acima.
#[test]
fn efeito_temporario_concede_habilidade_ate_o_fim_do_turno_e_depois_some() {
    let mut setup = Setup::empty();
    let bear = setup.add_card(creature_def("Urso de Teste", 2, 2));
    setup.fill(P0, bear, 1);
    setup.fill(P1, bear, 1);
    let mut game = setup.build_passing();

    let host = put_ready(&mut game, "Urso de Teste", P0);

    let timestamp = game.state.next_timestamp();
    let created_turn = game.state.turn;
    game.state.continuous.push(ContinuousEffect {
        id: 1,
        source: host,
        affected: vec![host],
        modification: StaticModRuntime::GrantAbility(Box::new(Ability::Activated(
            granted_activated_ability(),
        ))),
        duration: Duration::EndOfTurn,
        timestamp,
        created_turn,
        controller: P0,
    });

    assert!(
        mtg_core::card::activated_abilities(&game.abilities_of(host)).next().is_some(),
        "a concessão temporária tem de aparecer em abilities_of enquanto vale"
    );

    let life_before = life(&game, P1);
    let index = first_activated_index(&game, host);
    let action = Action::ActivateAbility {
        source: host,
        index,
        targets: vec![TargetChoice::Player(P1)],
        x: 0,
        mana_plan: Vec::new(),
    };
    if let Err(e) = cast::execute(&mut game, P0, action) {
        panic!("ativar a habilidade temporária concedida falhou: {e}");
    }
    resolve_stack(&mut game);
    assert_eq!(
        life(&game, P1),
        life_before - 1,
        "a habilidade concedida temporariamente tem de funcionar de verdade"
    );

    layers::expire_continuous_effects(&mut game);
    assert!(
        mtg_core::card::activated_abilities(&game.abilities_of(host)).next().is_none(),
        "CUIDADO 1: \"gains ... until end of turn\" tem duração FIXA — some na \
         limpeza mesmo que a fonte (a própria criatura) continue no campo"
    );
}
