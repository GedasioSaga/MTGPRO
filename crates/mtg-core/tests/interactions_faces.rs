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

//! Cartas de mais de uma face, provadas **executando** no motor.
//!
//! Os quatro layouts que este arquivo cobre não são variações do mesmo tema.
//! O que muda entre eles é quem é lançável e de onde:
//!
//! * `split` — as duas metades saem da mão, cada uma com custo próprio, e a
//!   carta inteira nunca vai para a pilha.
//! * `adventure` — a criatura e a aventura saem da mão; a aventura exila, e a
//!   criatura ainda volta de lá (CR 715.3d).
//! * `modal_dfc` — as duas faces saem da mão; se a de trás for terreno, ela é
//!   **jogada**, não lançada.
//! * `transform` — só a frente sai da mão; a de trás só existe no campo.
//!
//! Nenhum teste aqui afirma que o tipo compila. Todos lançam, resolvem e
//! afirmam sobre o estado que sobrou.
mod common;

use common::*;

use mtg_core::action::Action;
use mtg_core::card::{Ability, FaceLayout};
use mtg_core::engine::{cast, resolve, Game};
use mtg_core::event::Step;
use mtg_core::ids::{CardDefId, ObjectId, PlayerId};
use mtg_core::ir::{Effect, Keyword, ObjRef, PlayerRef, Value};
use mtg_core::mana::Color;
use mtg_core::types::CardType;
use mtg_core::zone::ZoneKind;

const P0: PlayerId = PlayerId::P0;

// ---------------------------------------------------------------------------
// Peças reutilizadas
// ---------------------------------------------------------------------------

fn gain_life(n: i32) -> Effect {
    Effect::GainLife {
        amount: Value::c(n),
        player: PlayerRef::You,
    }
}

fn lose_life(n: i32) -> Effect {
    Effect::LoseLife {
        amount: Value::c(n),
        player: PlayerRef::Opponents,
    }
}

/// Mana de uma cor só no pool, na quantidade exata. É assim que o teste prova
/// que cada face cobra o **seu** custo: quem não tem o mana da metade cara não
/// enxerga a ação dela.
fn pool_of(game: &mut Game, player: PlayerId, color: Color, amount: u16) {
    let pool = &mut game.state.player_mut(player).mana_pool;
    pool.colored = [0; 5];
    pool.colorless = 0;
    pool.colored[color.index()] = amount;
}

/// Ações de lançar este objeto, com a face de cada uma.
fn cast_faces(game: &Game, player: PlayerId, object: ObjectId) -> Vec<u8> {
    let mut faces: Vec<u8> = cast::priority_actions(game, player)
        .into_iter()
        .filter_map(|a| match a {
            Action::CastSpell { object: o, face, .. } if o == object => Some(face),
            _ => None,
        })
        .collect();
    faces.sort_unstable();
    faces.dedup();
    faces
}

/// Ações de jogar este objeto como terreno, com a face de cada uma.
fn land_faces(game: &Game, player: PlayerId, object: ObjectId) -> Vec<u8> {
    let mut faces: Vec<u8> = cast::priority_actions(game, player)
        .into_iter()
        .filter_map(|a| match a {
            Action::PlayLand { object: o, face } if o == object => Some(face),
            _ => None,
        })
        .collect();
    faces.sort_unstable();
    faces
}

/// Primeira ação de lançar este objeto com esta face.
fn cast_action(game: &Game, player: PlayerId, object: ObjectId, face: u8) -> Action {
    cast::priority_actions(game, player)
        .into_iter()
        .find(|a| matches!(a, Action::CastSpell { object: o, face: f, .. } if *o == object && *f == face))
        .unwrap_or_else(|| panic!("nenhuma ação de lançar {object} pela face {face}"))
}

fn name_of(game: &Game, object: ObjectId) -> String {
    game.card_name(object)
}

/// Partida pronta na fase principal do jogador ativo, com a carta na mão.
fn game_with_card_in_hand(setup: &Setup, card: CardDefId) -> (Game, ObjectId) {
    let mut game = setup.build_passing();
    let object = put_in_hand_by_def(&mut game, card, P0);
    goto_step(&mut game, Step::PrecombatMain);
    clear_pending_events(&mut game);
    (game, object)
}

// ---------------------------------------------------------------------------
// Split (CR 709)
// ---------------------------------------------------------------------------

/// "Fire // Ice": duas metades, dois custos, e a carta inteira não é lançável.
fn split_card(setup: &mut Setup) -> CardDefId {
    let whole = setup.add_card(blank_card("Fire // Ice", "", vec![CardType::Instant]));

    let mut fire = blank_card("Fire", "{R}{R}{R}", vec![CardType::Instant]);
    fire.spell_effect = Some(lose_life(3));
    let mut ice = blank_card("Ice", "{U}", vec![CardType::Instant]);
    ice.spell_effect = Some(gain_life(4));

    setup.faces(whole, FaceLayout::Split, vec![fire, ice]);
    whole
}

#[test]
fn split_offers_the_two_halves_and_never_the_whole_card() {
    let mut setup = Setup::empty();
    let card = split_card(&mut setup);
    setup.fill(P0, card, 8).fill(PlayerId::P1, card, 8);

    let (mut game, object) = game_with_card_in_hand(&setup, card);
    // Mana de sobra nas duas cores: o que a asserção mede é o conjunto de
    // faces oferecidas, não o que o jogador consegue pagar.
    fill_mana_pool(&mut game, P0, 5);

    assert_eq!(
        cast_faces(&game, P0, object),
        vec![1, 2],
        "CR 709: as duas metades são lançáveis e a carta inteira (face 0) não"
    );
}

#[test]
fn split_charges_the_cost_of_the_half_you_choose() {
    let mut setup = Setup::empty();
    let card = split_card(&mut setup);
    setup.fill(P0, card, 8).fill(PlayerId::P1, card, 8);

    let (mut game, object) = game_with_card_in_hand(&setup, card);
    // Um azul e nada mais: paga Ice ({U}) e não chega perto de Fire ({R}{R}{R}).
    pool_of(&mut game, P0, Color::Blue, 1);

    assert_eq!(
        cast_faces(&game, P0, object),
        vec![2],
        "cada metade tem custo próprio: com {{U}} só Ice é pagável"
    );
}

#[test]
fn split_resolves_the_half_that_was_cast() {
    let mut setup = Setup::empty();
    let card = split_card(&mut setup);
    setup.fill(P0, card, 8).fill(PlayerId::P1, card, 8);

    let (mut game, object) = game_with_card_in_hand(&setup, card);
    pool_of(&mut game, P0, Color::Blue, 1);
    let before_p0 = life(&game, P0);
    let before_p1 = life(&game, PlayerId::P1);

    let action = cast_action(&game, P0, object, 2);
    cast::execute(&mut game, P0, action).expect("lançar Ice");

    assert_eq!(
        name_of(&game, object),
        "Ice",
        "CR 601.3e: o objeto na pilha é a metade escolhida, não a carta inteira"
    );
    resolve_stack(&mut game);

    assert_eq!(
        life(&game, P0) - before_p0,
        4,
        "o efeito de Ice resolveu"
    );
    assert_eq!(
        life(&game, PlayerId::P1),
        before_p1,
        "o efeito de Fire não pode ter resolvido junto: só uma metade foi lançada"
    );
    assert!(
        in_graveyard(&game, object),
        "CR 608.2m: a mágica resolvida vai para o cemitério"
    );
    assert_eq!(
        name_of(&game, object),
        "Fire // Ice",
        "CR 709.4: fora da pilha a carta volta a ser a carta inteira"
    );
}

// ---------------------------------------------------------------------------
// Adventure (CR 715)
// ---------------------------------------------------------------------------

/// Criatura com Aventura: a criatura na face 0, a aventura na face 1.
fn adventure_card(setup: &mut Setup) -> CardDefId {
    let mut creature = blank_card("Ladrão Atrevido", "{U}{U}", vec![CardType::Creature]);
    creature.power = Some(3);
    creature.toughness = Some(1);
    let card = setup.add_card(creature);

    let mut adventure = blank_card("Furto Mesquinho", "{U}", vec![CardType::Instant]);
    adventure.spell_effect = Some(gain_life(2));

    setup.faces(card, FaceLayout::Adventure, vec![adventure]);
    card
}

#[test]
fn adventure_offers_creature_and_adventure_from_hand() {
    let mut setup = Setup::empty();
    let card = adventure_card(&mut setup);
    setup.fill(P0, card, 8).fill(PlayerId::P1, card, 8);

    let (mut game, object) = game_with_card_in_hand(&setup, card);
    fill_mana_pool(&mut game, P0, 5);

    assert_eq!(
        cast_faces(&game, P0, object),
        vec![0, 1],
        "CR 715.3: a criatura e a aventura saem as duas da mão"
    );
}

#[test]
fn adventure_exiles_and_the_creature_comes_back_from_exile() {
    let mut setup = Setup::empty();
    let card = adventure_card(&mut setup);
    setup.fill(P0, card, 8).fill(PlayerId::P1, card, 8);

    let (mut game, object) = game_with_card_in_hand(&setup, card);
    fill_mana_pool(&mut game, P0, 5);
    let before = life(&game, P0);

    // 1) A aventura é lançada e resolve.
    let action = cast_action(&game, P0, object, 1);
    cast::execute(&mut game, P0, action).expect("lançar a aventura");
    assert_eq!(name_of(&game, object), "Furto Mesquinho");
    resolve_stack(&mut game);

    assert_eq!(life(&game, P0) - before, 2, "o efeito da aventura resolveu");
    assert!(
        in_zone(&game, object, ZoneKind::Exile),
        "CR 715.3d: a aventura exila em vez de ir para o cemitério"
    );
    assert_eq!(
        name_of(&game, object),
        "Ladrão Atrevido",
        "no exílio a carta volta a mostrar a face de criatura"
    );

    // 2) Do exílio, só a criatura é lançável.
    goto_step(&mut game, Step::PrecombatMain);
    fill_mana_pool(&mut game, P0, 5);
    assert_eq!(
        cast_faces(&game, P0, object),
        vec![0],
        "CR 715.3d: do exílio volta a criatura, e só ela"
    );

    let action = cast_action(&game, P0, object, 0);
    cast::execute(&mut game, P0, action).expect("lançar a criatura do exílio");
    resolve_stack(&mut game);

    assert!(
        on_battlefield(&game, object),
        "a criatura lançada do exílio entra no campo"
    );
    assert_eq!(pt(&game, object), (3, 1), "é a criatura da face 0 que entrou");
    assert!(
        !game
            .state
            .object(object)
            .expect("objeto existe")
            .on_adventure,
        "a marca de aventura não sobrevive à saída do exílio: senão a carta \
         voltaria a ser lançável de qualquer lugar"
    );
}

#[test]
fn a_reverted_cast_leaves_the_creature_castable_from_exile() {
    let mut setup = Setup::empty();
    let card = adventure_card(&mut setup);
    setup.fill(P0, card, 8).fill(PlayerId::P1, card, 8);

    let (mut game, object) = game_with_card_in_hand(&setup, card);
    fill_mana_pool(&mut game, P0, 5);
    let action = cast_action(&game, P0, object, 1);
    cast::execute(&mut game, P0, action).expect("lançar a aventura");
    resolve_stack(&mut game);
    goto_step(&mut game, Step::PrecombatMain);

    // Sem mana: CR 601.2h desfaz o lançamento. O que não pode acontecer é a
    // tentativa cobrar a volta do exílio.
    pool_of(&mut game, P0, Color::Blue, 0);
    let attempt = Action::CastSpell {
        object,
        face: 0,
        targets: Vec::new(),
        x: 0,
        modes: Vec::new(),
        mana_plan: Vec::new(),
    };
    assert!(
        cast::execute(&mut game, P0, attempt).is_err(),
        "sem mana o lançamento tem de falhar"
    );

    assert!(
        in_zone(&game, object, ZoneKind::Exile),
        "CR 601.2h: o lançamento desfeito devolve a carta para o exílio"
    );
    fill_mana_pool(&mut game, P0, 5);
    assert_eq!(
        cast_faces(&game, P0, object),
        vec![0],
        "a tentativa fracassada não pode consumir a volta da aventura"
    );
}

#[test]
fn a_card_exiled_without_an_adventure_stays_uncastable() {
    let mut setup = Setup::empty();
    let card = adventure_card(&mut setup);
    setup.fill(P0, card, 8).fill(PlayerId::P1, card, 8);

    let mut game = setup.build_passing();
    let object = take_from_library(&game, P0, card);
    mtg_core::engine::turn::move_object(&mut game, object, mtg_core::zone::ZoneId::EXILE);
    goto_step(&mut game, Step::PrecombatMain);
    clear_pending_events(&mut game);
    fill_mana_pool(&mut game, P0, 5);

    assert!(
        cast_faces(&game, P0, object).is_empty(),
        "exílio comum não devolve carta nenhuma: só a que foi para a aventura volta"
    );
}

// ---------------------------------------------------------------------------
// Modal DFC (CR 712.9)
// ---------------------------------------------------------------------------

/// Frente criatura, verso criatura: as duas lançáveis da mão.
fn mdfc_spell_card(setup: &mut Setup) -> CardDefId {
    let mut front = blank_card("Frente Pesada", "{4}{R}", vec![CardType::Creature]);
    front.power = Some(4);
    front.toughness = Some(5);
    let card = setup.add_card(front);

    let mut back = blank_card("Verso Leve", "{U}", vec![CardType::Creature]);
    back.power = Some(1);
    back.toughness = Some(1);

    setup.faces(card, FaceLayout::ModalDfc, vec![back]);
    card
}

#[test]
fn mdfc_back_face_is_cast_from_hand_and_enters_as_the_back_face() {
    let mut setup = Setup::empty();
    let card = mdfc_spell_card(&mut setup);
    setup.fill(P0, card, 8).fill(PlayerId::P1, card, 8);

    let (mut game, object) = game_with_card_in_hand(&setup, card);
    fill_mana_pool(&mut game, P0, 5);

    assert_eq!(
        cast_faces(&game, P0, object),
        vec![0, 1],
        "CR 712.9: as duas faces de uma MDFC saem da mão"
    );
    assert_eq!(
        name_of(&game, object),
        "Frente Pesada",
        "na mão a carta mostra a frente (CR 712.14a)"
    );

    let action = cast_action(&game, P0, object, 1);
    cast::execute(&mut game, P0, action).expect("lançar a face de trás");
    resolve_stack(&mut game);

    assert!(on_battlefield(&game, object), "a face de trás resolveu no campo");
    assert_eq!(
        name_of(&game, object),
        "Verso Leve",
        "CR 712.11: o permanente entra com a mesma face que a mágica tinha"
    );
    assert_eq!(pt(&game, object), (1, 1), "P/T são os da face de trás");
}

#[test]
fn mdfc_land_back_face_is_played_as_a_land_not_cast() {
    let mut setup = Setup::empty();
    let mut front = blank_card("Guerreiro do Akoum", "{5}{R}", vec![CardType::Creature]);
    front.power = Some(4);
    front.toughness = Some(5);
    let card = setup.add_card(front);
    let back = land_def("Presas do Akoum", mtg_core::mana::ManaSymbol::Colored(Color::Red));
    setup.faces(card, FaceLayout::ModalDfc, vec![back]);
    setup.fill(P0, card, 8).fill(PlayerId::P1, card, 8);

    let (mut game, object) = game_with_card_in_hand(&setup, card);
    fill_mana_pool(&mut game, P0, 9);

    assert_eq!(
        land_faces(&game, P0, object),
        vec![1],
        "CR 305.1: a face de terreno é JOGADA, e só ela aparece como terreno"
    );
    assert_eq!(
        cast_faces(&game, P0, object),
        vec![0],
        "terreno não é lançado: a face de trás some da lista de mágicas"
    );

    cast::execute(&mut game, P0, Action::PlayLand { object, face: 1 })
        .expect("jogar a face de terreno");

    assert!(on_battlefield(&game, object));
    assert_eq!(
        name_of(&game, object),
        "Presas do Akoum",
        "CR 712.9: o terreno entra com a face de trás para cima"
    );
    assert!(
        has_mana_ability_now(&game, object),
        "a habilidade de mana lida é a da face que entrou"
    );
}

/// Habilidade de mana da face virada para cima. Difere de `has_mana_ability`
/// do módulo comum, que lê a carta física.
fn has_mana_ability_now(game: &Game, object: ObjectId) -> bool {
    game.def_of(object)
        .is_some_and(|d| d.mana_abilities().next().is_some())
}

// ---------------------------------------------------------------------------
// Transform (CR 712.4)
// ---------------------------------------------------------------------------

fn transform_card(setup: &mut Setup) -> CardDefId {
    let mut front = blank_card("Vigia Insone", "{U}", vec![CardType::Creature]);
    front.power = Some(1);
    front.toughness = Some(1);
    let card = setup.add_card(front);

    let mut back = blank_card("Aberração Insetoide", "", vec![CardType::Creature]);
    back.power = Some(3);
    back.toughness = Some(2);
    back.abilities = vec![Ability::Keyword(Keyword::Flying)];

    setup.faces(card, FaceLayout::Transform, vec![back]);
    card
}

#[test]
fn transform_back_face_is_not_castable_from_hand() {
    let mut setup = Setup::empty();
    let card = transform_card(&mut setup);
    setup.fill(P0, card, 8).fill(PlayerId::P1, card, 8);

    let (mut game, object) = game_with_card_in_hand(&setup, card);
    fill_mana_pool(&mut game, P0, 5);

    assert_eq!(
        cast_faces(&game, P0, object),
        vec![0],
        "CR 712.4: só a frente é lançável; a de trás só se alcança transformando"
    );
    assert!(
        land_faces(&game, P0, object).is_empty(),
        "nenhuma das faces é terreno"
    );
}

#[test]
fn transform_switches_the_face_of_a_permanent_and_the_layers_follow() {
    let mut setup = Setup::empty();
    let card = transform_card(&mut setup);
    setup.fill(P0, card, 8).fill(PlayerId::P1, card, 8);

    let mut game = setup.build_passing();
    let object = put_on_battlefield_by_def(&mut game, card, P0);
    clear_pending_events(&mut game);

    assert_eq!(pt(&game, object), (1, 1), "entrou pela frente");
    assert!(!has_keyword(&game, object, &Keyword::Flying));

    let mut ctx = eval_ctx(object, P0, Vec::new());
    resolve::resolve_effect(
        &mut game,
        &Effect::Transform {
            target: ObjRef::SelfObject,
        },
        &mut ctx,
    );

    assert_eq!(
        name_of(&game, object),
        "Aberração Insetoide",
        "CR 701.28: transformar troca a face virada para cima"
    );
    assert_eq!(pt(&game, object), (3, 2), "P/T passam a ser os da face de trás");
    assert!(
        has_keyword(&game, object, &Keyword::Flying),
        "as habilidades lidas são as da face de trás, não as da frente"
    );
}

#[test]
fn a_transformed_permanent_leaves_the_battlefield_front_face_up() {
    let mut setup = Setup::empty();
    let card = transform_card(&mut setup);
    setup.fill(P0, card, 8).fill(PlayerId::P1, card, 8);

    let mut game = setup.build_passing();
    let object = put_on_battlefield_by_def(&mut game, card, P0);
    clear_pending_events(&mut game);

    let mut ctx = eval_ctx(object, P0, Vec::new());
    resolve::resolve_effect(
        &mut game,
        &Effect::Transform {
            target: ObjRef::SelfObject,
        },
        &mut ctx,
    );
    assert_eq!(name_of(&game, object), "Aberração Insetoide");

    mtg_core::engine::turn::move_object(
        &mut game,
        object,
        mtg_core::zone::ZoneId::graveyard(P0),
    );

    assert_eq!(
        name_of(&game, object),
        "Vigia Insone",
        "CR 712.14a: fora do campo a carta tem só as características da frente"
    );
}

#[test]
fn transform_does_nothing_to_a_card_without_a_back_face() {
    let mut setup = Setup::empty();
    let plain = setup.add_card(creature_def("Urso Comum", 2, 2));
    setup.fill(P0, plain, 8).fill(PlayerId::P1, plain, 8);

    let mut game = setup.build_passing();
    let object = put_on_battlefield_by_def(&mut game, plain, P0);
    clear_pending_events(&mut game);

    let mut ctx = eval_ctx(object, P0, Vec::new());
    resolve::resolve_effect(
        &mut game,
        &Effect::Transform {
            target: ObjRef::SelfObject,
        },
        &mut ctx,
    );

    assert_eq!(
        name_of(&game, object),
        "Urso Comum",
        "CR 701.28c: mandar transformar quem não tem face de trás não faz nada"
    );
    assert_eq!(pt(&game, object), (2, 2));
}

// ---------------------------------------------------------------------------
// Carta de uma face: o caminho que não pode ter mudado
// ---------------------------------------------------------------------------

#[test]
fn a_single_faced_card_still_offers_exactly_one_cast_face() {
    let mut setup = Setup::empty();
    let mut bolt = blank_card("Raio", "{R}", vec![CardType::Instant]);
    bolt.spell_effect = Some(lose_life(3));
    let card = setup.add_card(bolt);
    setup.fill(P0, card, 8).fill(PlayerId::P1, card, 8);

    let (mut game, object) = game_with_card_in_hand(&setup, card);
    pool_of(&mut game, P0, Color::Red, 1);

    assert_eq!(
        cast_faces(&game, P0, object),
        vec![0],
        "carta comum não ganhou face nenhuma"
    );
    let action = cast_action(&game, P0, object, 0);
    cast::execute(&mut game, P0, action).expect("lançar");
    resolve_stack(&mut game);
    assert!(in_graveyard(&game, object));
}

/// Tira uma cópia da carta da biblioteca e a põe no campo. Existe aqui, e não
/// no módulo comum, porque as cartas deste arquivo são sintéticas e não têm
/// nome no catálogo real.
fn put_on_battlefield_by_def(game: &mut Game, def: CardDefId, controller: PlayerId) -> ObjectId {
    let id = take_from_library(game, controller, def);
    mtg_core::engine::turn::move_object(game, id, mtg_core::zone::ZoneId::BATTLEFIELD);
    id
}
