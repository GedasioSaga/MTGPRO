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

//! Vocabulário de IR desta rodada, provado **executando** no motor.
//!
//! Quatro capacidades entraram juntas e nenhuma tem produtor ainda: modal com
//! alvo por modo (CR 601.2b), custo adicional de lançamento (CR 601.2f), P/T
//! característico (camada 7a, CR 613.4b) e escudo de regeneração (CR 701.15).
//!
//! Regra desta suíte: teste que só monta o tipo não prova nada. Cada caso aqui
//! faz o motor rodar — lançar, resolver, aplicar camada, destruir — e afirma
//! sobre o estado que sobrou.
mod common;

use common::*;

use mtg_core::action::{Action, TargetChoice};
use mtg_core::card::{Ability, AdditionalCostAbility, CardDef, StaticAbility, StaticMod};
use mtg_core::engine::{cast, resolve, sba, stack, turn, Game};
use mtg_core::event::Step;
use mtg_core::ids::{ObjectId, PlayerId};
use mtg_core::ir::{
    Condition, Cost, Duration, Effect, Filter, ModalOption, ObjRef, PlayerRef, Selector,
    StaticModRuntime, TargetKind, TargetSpec, Value,
};
use mtg_core::state::ContinuousEffect;
use mtg_core::types::{CardType, CounterKind};
use mtg_core::zone::ZoneId;

const P0: PlayerId = PlayerId::P0;
const P1: PlayerId = PlayerId::P1;

// ---------------------------------------------------------------------------
// Peças reutilizadas
// ---------------------------------------------------------------------------

fn destroy_target_of(kind: CardType, label: &str) -> ModalOption {
    ModalOption {
        label: label.to_string(),
        targets: vec![TargetSpec::single(TargetKind::Object(Selector::battlefield(Filter::HasType(kind))), label)],
        effect: Effect::Destroy {
            target: ObjRef::Target(0),
            no_regeneration: false,
        },
    }
}

/// "Escolha um — destrua alvo de artefato; ou destrua alvo de encantamento."
/// O caso que `Effect::Modal` não expressa: dois modos, um alvo cada.
fn escolha_um() -> CardDef {
    let effect = Effect::ModalTargeted {
        choose: 1,
        options: vec![
            destroy_target_of(CardType::Artifact, "alvo de artefato"),
            destroy_target_of(CardType::Enchantment, "alvo de encantamento"),
        ],
    };
    sorcery_def("Escolha Um", effect, Vec::new())
}

/// Cenário comum dos testes de modal: um artefato e um encantamento no campo,
/// e a mágica modal na mão de P0.
fn modal_scene() -> (Game, ObjectId, ObjectId, ObjectId) {
    let mut setup = Setup::empty();
    let spell = setup.add_card(escolha_um());
    let art = setup.add_card(card_def("Artefato Alvo", vec![CardType::Artifact]));
    let ench = setup.add_card(card_def("Encantamento Alvo", vec![CardType::Enchantment]));
    let bear = setup.add_card(creature_def("Urso de Teste", 2, 2));
    setup.deck(P0, &[spell, art, ench]);
    setup.fill(P0, bear, 10);
    setup.fill(P1, bear, 10);

    let mut game = setup.build_passing();
    let art_obj = put_ready(&mut game, "Artefato Alvo", P0);
    let ench_obj = put_ready(&mut game, "Encantamento Alvo", P0);
    let spell_obj = put_in_hand(&mut game, "Escolha Um", P0);
    goto_step(&mut game, Step::PrecombatMain);
    clear_pending_events(&mut game);
    (game, spell_obj, art_obj, ench_obj)
}

/// Empurra a mágica para a pilha já com modos e alvos escolhidos, como
/// `cast_spell` faria depois de CR 601.2b/c.
fn push_with_modes(
    game: &mut Game,
    spell: ObjectId,
    modes: Vec<u8>,
    targets: Vec<TargetChoice>,
) {
    turn::move_object(game, spell, ZoneId::STACK);
    stack::push_spell(game, spell, P0, targets, 0, modes);
}

// ===========================================================================
// 1. Modal com alvo por modo (CR 601.2b)
// ===========================================================================

/// O modo escolhido resolve com o alvo **dele**, e o outro modo não acontece.
#[test]
fn modal_com_alvo_por_modo_resolve_so_o_modo_escolhido() {
    let (mut game, spell, art, ench) = modal_scene();
    push_with_modes(&mut game, spell, vec![1], vec![TargetChoice::Object(ench)]);
    resolve_stack(&mut game);

    assert!(
        in_graveyard(&game, ench),
        "o modo 1 destrói o encantamento alvo"
    );
    assert!(
        on_battlefield(&game, art),
        "o artefato não foi escolhido como alvo de modo nenhum e sobrevive"
    );
    assert_zone_bookkeeping(&game);
}

/// O outro modo da mesma carta usa a mesma posição de alvo e atinge outra
/// coisa: é isto que uma lista de alvos por mágica não consegue expressar.
#[test]
fn modal_com_alvo_por_modo_troca_o_alvo_junto_com_o_modo() {
    let (mut game, spell, art, ench) = modal_scene();
    push_with_modes(&mut game, spell, vec![0], vec![TargetChoice::Object(art)]);
    resolve_stack(&mut game);

    assert!(in_graveyard(&game, art), "o modo 0 destrói o artefato alvo");
    assert!(on_battlefield(&game, ench), "o encantamento sobrevive");
}

/// Alvo fixo da mágica **antes** do modal: a cauda modal começa depois dele.
/// É o caso que pega erro de deslocamento — com a cauda lida do começo da
/// lista, o modo receberia o jogador alvo no lugar do encantamento.
#[test]
fn alvo_fixo_e_alvo_de_modo_convivem_na_mesma_magica() {
    let mut setup = Setup::empty();
    let effect = Effect::Sequence(vec![
        Effect::DealDamageToPlayer {
            amount: Value::c(2),
            player: PlayerRef::Target(0),
        },
        Effect::ModalTargeted {
            choose: 1,
            options: vec![
                destroy_target_of(CardType::Artifact, "alvo de artefato"),
                destroy_target_of(CardType::Enchantment, "alvo de encantamento"),
            ],
        },
    ]);
    let spell = setup.add_card(sorcery_def(
        "Golpe e Escolha",
        effect,
        vec![TargetSpec::single(TargetKind::Player(PlayerRef::Opponents), "jogador alvo")],
    ));
    let art = setup.add_card(card_def("Artefato Alvo", vec![CardType::Artifact]));
    let ench = setup.add_card(card_def("Encantamento Alvo", vec![CardType::Enchantment]));
    let bear = setup.add_card(creature_def("Urso de Teste", 2, 2));
    setup.deck(P0, &[spell, art, ench]);
    setup.fill(P0, bear, 10);
    setup.fill(P1, bear, 10);

    let mut game = setup.build_passing();
    let art_obj = put_ready(&mut game, "Artefato Alvo", P0);
    let ench_obj = put_ready(&mut game, "Encantamento Alvo", P0);
    let spell_obj = put_in_hand(&mut game, "Golpe e Escolha", P0);
    goto_step(&mut game, Step::PrecombatMain);
    clear_pending_events(&mut game);
    let life_before = life(&game, P1);

    push_with_modes(
        &mut game,
        spell_obj,
        vec![1],
        vec![TargetChoice::Player(P1), TargetChoice::Object(ench_obj)],
    );
    resolve_stack(&mut game);

    assert_eq!(life(&game, P1), life_before - 2, "o alvo fixo levou o dano");
    assert!(in_graveyard(&game, ench_obj), "o alvo do modo foi destruído");
    assert!(on_battlefield(&game, art_obj), "o outro modo não aconteceu");
    assert_zone_bookkeeping(&game);
}

/// CR 601.2b/c — o enumerador oferece, por modo, só os alvos daquele modo.
/// Nunca os dois de uma vez: "escolha um" que pede dois alvos é a
/// infidelidade que motivou a variante.
#[test]
fn enumerador_casa_alvo_com_modo() {
    let (game, spell, art, ench) = modal_scene();
    let casts: Vec<(Vec<u8>, Vec<TargetChoice>)> = cast::priority_actions(&game, P0)
        .into_iter()
        .filter_map(|a| match a {
            Action::CastSpell { object, modes, targets, .. } if object == spell => {
                Some((modes, targets))
            }
            _ => None,
        })
        .collect();

    assert!(!casts.is_empty(), "a mágica modal tem de ser lançável");
    assert!(
        casts.iter().all(|(_, t)| t.len() == 1),
        "cada modo exige exatamente um alvo: {casts:?}"
    );
    assert!(
        casts
            .iter()
            .any(|(m, t)| m == &[0] && t == &[TargetChoice::Object(art)]),
        "o modo 0 tem de aparecer com o artefato como alvo: {casts:?}"
    );
    assert!(
        casts
            .iter()
            .any(|(m, t)| m == &[1] && t == &[TargetChoice::Object(ench)]),
        "o modo 1 tem de aparecer com o encantamento como alvo: {casts:?}"
    );
    assert!(
        !casts
            .iter()
            .any(|(m, t)| m == &[0] && t == &[TargetChoice::Object(ench)]),
        "o alvo de um modo não pode ser oferecido para o outro: {casts:?}"
    );
}

// ===========================================================================
// 2. Custo adicional de lançamento (CR 601.2f)
// ===========================================================================

/// "Como custo adicional para lançar esta mágica, sacrifique uma criatura."
fn sacrificio_adicional() -> CardDef {
    let mut def = sorcery_def_costed(
        "Preço de Sangue",
        "{1}",
        Effect::GainLife {
            amount: Value::c(3),
            player: PlayerRef::You,
        },
    );
    def.abilities = vec![Ability::AdditionalCost(AdditionalCostAbility {
        cost: Cost::Sacrifice(1, Filter::creature()),
        text: "Como custo adicional, sacrifique uma criatura.".to_string(),
    })];
    def
}

fn preco_de_sangue_scene(com_criatura: bool) -> (Game, ObjectId, Option<ObjectId>) {
    let mut setup = Setup::empty();
    let spell = setup.add_card(sacrificio_adicional());
    let bear = setup.add_card(creature_def("Urso de Teste", 2, 2));
    setup.deck(P0, &[spell]);
    setup.fill(P0, bear, 10);
    setup.fill(P1, bear, 10);

    let mut game = setup.build_passing();
    let creature = com_criatura.then(|| put_ready(&mut game, "Urso de Teste", P0));
    let spell_obj = put_in_hand(&mut game, "Preço de Sangue", P0);
    goto_step(&mut game, Step::PrecombatMain);
    fill_mana_pool(&mut game, P0, 5);
    clear_pending_events(&mut game);
    (game, spell_obj, creature)
}

fn cast_actions_for(game: &Game, spell: ObjectId) -> Vec<Action> {
    cast::priority_actions(game, P0)
        .into_iter()
        .filter(|a| matches!(a, Action::CastSpell { object, .. } if *object == spell))
        .collect()
}

/// CR 601.2f/h — o custo adicional é pago junto com o mana, e o sacrifício
/// acontece de verdade.
#[test]
fn custo_adicional_e_pago_ao_lancar() {
    let (mut game, spell, creature) = preco_de_sangue_scene(true);
    let creature = creature.expect("cenário com criatura");
    let life_before = life(&game, P0);

    let action = cast_actions_for(&game, spell)
        .into_iter()
        .next()
        .expect("com criatura e mana, a mágica é lançável");
    if let Err(e) = cast::execute(&mut game, P0, action) {
        panic!("lançamento com custo adicional pagável falhou: {e}");
    }
    assert!(
        in_graveyard(&game, creature),
        "CR 601.2h: a criatura foi sacrificada como parte do custo"
    );

    resolve_stack(&mut game);
    assert_eq!(
        life(&game, P0),
        life_before + 3,
        "o efeito da mágica resolve depois do custo pago"
    );
    assert_zone_bookkeeping(&game);
}

/// CR 601.2h — custo que não pode ser pago torna o lançamento impossível: a
/// ação nem é oferecida, e forçá-la é erro.
#[test]
fn custo_adicional_impagavel_impede_o_lancamento() {
    let (mut game, spell, _) = preco_de_sangue_scene(false);
    assert!(
        cast_actions_for(&game, spell).is_empty(),
        "sem criatura para sacrificar a mágica não pode ser lançada"
    );

    let forced = Action::CastSpell {
        face: 0,
        object: spell,
        targets: Vec::new(),
        x: 0,
        modes: Vec::new(),
        mana_plan: Vec::new(),
    };
    let Err(_) = cast::execute(&mut game, P0, forced) else {
        panic!("CR 601.2h: lançar sem poder pagar o custo adicional tinha de falhar")
    };
    assert_eq!(
        zone(&game, ZoneId::hand(P0)).len(),
        1,
        "lançamento revertido devolve a carta à mão"
    );
}

// ===========================================================================
// 3. P/T característico — camada 7a (CR 613.4b)
// ===========================================================================

/// Criatura `*/*` cujo P/T é a contagem de criaturas em jogo.
fn goyf() -> CardDef {
    let mut def = card_def("Contador Vivo", vec![CardType::Creature]);
    def.abilities = vec![Ability::Static(StaticAbility {
        condition: Condition::always(),
        affects: Selector::battlefield(Filter::IsSelf),
        modification: StaticMod::CharacteristicPT(
            Value::Count(Selector::creatures()),
            Value::Count(Selector::creatures()),
        ),
        text: "O poder e a resistência são iguais ao número de criaturas em jogo.".to_string(),
    })];
    def
}

fn goyf_scene(bears: usize) -> (Game, ObjectId) {
    let mut setup = Setup::empty();
    let star = setup.add_card(goyf());
    let bear = setup.add_card(creature_def("Urso de Teste", 2, 2));
    setup.deck(P0, &[star]);
    setup.fill(P0, bear, 10);
    setup.fill(P1, bear, 10);

    let mut game = setup.build_passing();
    let star_obj = put_ready(&mut game, "Contador Vivo", P0);
    for _ in 0..bears {
        put_ready(&mut game, "Urso de Teste", P0);
    }
    clear_pending_events(&mut game);
    (game, star_obj)
}

/// O P/T se recalcula sozinho quando o estado muda — é isso que um número
/// impresso em `CardDef.power` não consegue fazer.
#[test]
fn pt_caracteristico_acompanha_o_estado() {
    let (mut game, star) = goyf_scene(2);
    assert_eq!(pt(&game, star), (3, 3), "ela própria mais dois ursos");

    put_ready(&mut game, "Urso de Teste", P0);
    assert_eq!(pt(&game, star), (4, 4), "mais um urso, mais um ponto");

    // CR 613.4d — marcador é camada 7d e soma ao valor característico.
    give_counters(&mut game, star, CounterKind::PlusOnePlusOne, 1);
    assert_eq!(pt(&game, star), (5, 5), "7d vem depois de 7a");
}

/// A ordem é o que separa 7a de 7b: um efeito que **define** P/T sobrescreve o
/// valor característico mesmo tendo timestamp anterior, e um que **modifica**
/// soma depois dos dois (CR 613.1, 613.4).
#[test]
fn pt_caracteristico_e_camada_7a_antes_de_7b_e_7c() {
    let (mut game, star) = goyf_scene(2);
    assert_eq!(pt(&game, star), (3, 3));

    // O timestamp da habilidade característica é o do objeto. Fixá-lo alto é o
    // que faz deste teste um discriminador: o efeito que define P/T entra logo
    // abaixo com timestamp menor, então, se 7a fosse 7b, a característica
    // ganharia por ser mais nova e o resultado final seria (4, 4).
    match game.state.object_mut(star) {
        Some(obj) => obj.timestamp = 500,
        None => panic!("a criatura precisa existir"),
    }

    // Antema de encantamento: camada 7c, aplicada a todas as criaturas.
    let anthem = ContinuousEffect {
        id: 1,
        source: star,
        affected: vec![star],
        modification: StaticModRuntime::ModifyPT(1, 1),
        duration: Duration::Permanent,
        timestamp: 900,
        created_turn: game.state.turn,
        controller: P0,
    };
    game.state.continuous.push(anthem);
    assert_eq!(pt(&game, star), (4, 4), "7c soma sobre o valor de 7a");

    let set_pt = ContinuousEffect {
        id: 2,
        source: star,
        affected: vec![star],
        modification: StaticModRuntime::SetPT(0, 1),
        duration: Duration::Permanent,
        timestamp: 1,
        created_turn: game.state.turn,
        controller: P0,
    };
    game.state.continuous.push(set_pt);
    assert_eq!(
        pt(&game, star),
        (1, 2),
        "7b apaga o valor característico e 7c soma depois"
    );
}

// ===========================================================================
// 4. Escudo de regeneração (CR 701.15)
// ===========================================================================

/// Criatura com "{0}: Regenere esta criatura."
fn regeneravel() -> CardDef {
    let mut def = creature_def("Tronco Rebrotante", 2, 2);
    def.abilities = vec![Ability::Activated(activated_ability(
        Cost::Free,
        Effect::RegenerationShield {
            target: ObjRef::SelfObject,
        },
        "{0}: Regenere esta criatura.",
    ))];
    def
}

fn regen_scene() -> (Game, ObjectId) {
    let mut setup = Setup::empty();
    let regen = setup.add_card(regeneravel());
    let bear = setup.add_card(creature_def("Urso de Teste", 2, 2));
    setup.deck(P0, &[regen]);
    setup.fill(P0, bear, 10);
    setup.fill(P1, bear, 10);

    let mut game = setup.build_passing();
    let obj = put_ready(&mut game, "Tronco Rebrotante", P0);
    goto_step(&mut game, Step::PrecombatMain);
    clear_pending_events(&mut game);
    (game, obj)
}

fn shields(game: &Game, obj: ObjectId) -> u8 {
    match game.state.object(obj) {
        Some(o) => o.regeneration_shields,
        None => panic!("{obj} não existe: sem escudo a ler"),
    }
}

/// Ativar a habilidade cria o escudo; a habilidade em si não regenera nada.
fn ativar_regeneracao(game: &mut Game, obj: ObjectId) {
    let index = first_activated_index(game, obj);
    let action = Action::ActivateAbility {
        source: obj,
        index,
        targets: Vec::new(),
        x: 0,
        mana_plan: Vec::new(),
    };
    if let Err(e) = cast::execute(game, P0, action) {
        panic!("ativar a regeneração falhou: {e}");
    }
    resolve_stack(game);
}

/// CR 701.15a — o escudo troca a destruição por: tirar do combate, remover o
/// dano e virar. E é consumido: a segunda destruição mata.
#[test]
fn escudo_de_regeneracao_substitui_a_destruicao_uma_vez() {
    let (mut game, obj) = regen_scene();
    ativar_regeneracao(&mut game, obj);
    assert_eq!(shields(&game, obj), 1, "a habilidade criou o escudo");

    set_damage(&mut game, obj, 1);
    let mut ctx = eval_ctx(obj, P0, Vec::new());
    let destroy = Effect::Destroy {
        target: ObjRef::SelfObject,
        no_regeneration: false,
    };
    resolve::resolve_effect(&mut game, &destroy, &mut ctx);

    assert!(on_battlefield(&game, obj), "regenerou em vez de morrer");
    assert!(is_tapped(&game, obj), "CR 701.15a: regenerar vira o permanente");
    assert_eq!(damage(&game, obj), 0, "CR 701.15a: o dano marcado sai");
    assert_eq!(shields(&game, obj), 0, "o escudo foi consumido");

    resolve::resolve_effect(&mut game, &destroy, &mut ctx);
    assert!(
        in_graveyard(&game, obj),
        "sem escudo, a segunda destruição mata"
    );
}

/// CR 704.5g — o escudo também responde à morte por dano letal, que é ação
/// baseada em estado e não passa por `Effect::Destroy`.
#[test]
fn escudo_de_regeneracao_salva_de_dano_letal() {
    let (mut game, obj) = regen_scene();
    ativar_regeneracao(&mut game, obj);

    set_damage(&mut game, obj, 2);
    sba::check_until_stable(&mut game);

    assert!(on_battlefield(&game, obj), "a SBA regenerou em vez de matar");
    assert_eq!(damage(&game, obj), 0);
    assert_eq!(shields(&game, obj), 0);
    assert_zone_bookkeeping(&game);
}

/// CR 701.15c — "destrua, ela não pode ser regenerada" ignora o escudo.
#[test]
fn destruicao_sem_regeneracao_ignora_o_escudo() {
    let (mut game, obj) = regen_scene();
    ativar_regeneracao(&mut game, obj);
    assert_eq!(shields(&game, obj), 1);

    let mut ctx = eval_ctx(obj, P0, Vec::new());
    resolve::resolve_effect(
        &mut game,
        &Effect::Destroy {
            target: ObjRef::SelfObject,
            no_regeneration: true,
        },
        &mut ctx,
    );
    assert!(in_graveyard(&game, obj), "o escudo não protege desta");
}

// ===========================================================================
// 6. "Any target": dano que escolhe entre objeto e jogador
// ===========================================================================

/// Lightning Bolt no rosto. O teste existe porque **isto já esteve quebrado**.
///
/// Até esta sessão, `Effect::DealDamage` resolvia o alvo com `objects_of`, que
/// devolve só objetos: alvo jogador virava lista vazia e o dano **sumia em
/// silêncio** — sem pânico, sem log, sem teste vermelho. Toda carta de "any
/// target" errava contra jogador, Lightning Bolt inclusive, e a partida seguia
/// como se o feitiço tivesse resolvido.
///
/// Os testes que existiam usavam `DealDamageToPlayer`, que é outra variante e
/// sempre funcionou. É o buraco clássico: cobertura alta no vizinho do defeito.
#[test]
fn dano_de_alvo_qualquer_atinge_o_jogador_escolhido() {
    let mut setup = Setup::empty();
    let bolt = setup.add_card(sorcery_def(
        "Raio de Teste",
        Effect::DealDamage { amount: Value::c(3), target: ObjRef::Target(0) },
        vec![TargetSpec::single(TargetKind::ObjectOrPlayer(
                Selector::battlefield(Filter::HasType(CardType::Creature)),
                PlayerRef::Each,
            ), "alvo qualquer")],
    ));
    let bear = setup.add_card(creature_def("Urso de Teste", 2, 2));
    setup.deck(P0, &[bolt]);
    setup.fill(P0, bear, 10);
    setup.fill(P1, bear, 10);

    let mut game = setup.build_passing();
    let magica = put_in_hand(&mut game, "Raio de Teste", P0);
    goto_step(&mut game, Step::PrecombatMain);
    clear_pending_events(&mut game);
    let antes = life(&game, P1);

    turn::move_object(&mut game, magica, ZoneId::STACK);
    stack::push_spell(&mut game, magica, P0, vec![TargetChoice::Player(P1)], 0, Vec::new());
    resolve_stack(&mut game);

    assert_eq!(
        life(&game, P1),
        antes - 3,
        "o dano tem de chegar ao jogador alvo, não evaporar"
    );
    assert_zone_bookkeeping(&game);
}

/// O mesmo efeito, com o outro lado do `ObjectOrPlayer`, para provar que a
/// correção não trocou um caminho quebrado por outro.
#[test]
fn dano_de_alvo_qualquer_ainda_mata_a_criatura_escolhida() {
    let mut setup = Setup::empty();
    let bolt = setup.add_card(sorcery_def(
        "Raio de Teste",
        Effect::DealDamage { amount: Value::c(3), target: ObjRef::Target(0) },
        vec![TargetSpec::single(TargetKind::ObjectOrPlayer(
                Selector::battlefield(Filter::HasType(CardType::Creature)),
                PlayerRef::Each,
            ), "alvo qualquer")],
    ));
    let bear = setup.add_card(creature_def("Urso de Teste", 2, 2));
    setup.deck(P0, &[bolt]);
    setup.fill(P0, bear, 10);
    setup.fill(P1, bear, 10);

    let mut game = setup.build_passing();
    let alvo = put_ready(&mut game, "Urso de Teste", P1);
    let magica = put_in_hand(&mut game, "Raio de Teste", P0);
    goto_step(&mut game, Step::PrecombatMain);
    clear_pending_events(&mut game);
    let antes = life(&game, P1);

    turn::move_object(&mut game, magica, ZoneId::STACK);
    stack::push_spell(&mut game, magica, P0, vec![TargetChoice::Object(alvo)], 0, Vec::new());
    resolve_stack(&mut game);
    sba::check(&mut game);

    assert!(in_graveyard(&game, alvo), "3 de dano mata um 2/2");
    assert_eq!(life(&game, P1), antes, "o jogador não leva dano quando o alvo é a criatura");
}
