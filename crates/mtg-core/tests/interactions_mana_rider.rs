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

//! CR 605.1a — habilidade de mana com **cláusula-carona**, provada executando.
//!
//! O que estes testes guardam não é o parser, é o consumidor. `ManaAbility`
//! ganhou `rider` e `uses_per_turn` nesta rodada, e campo de IR sem consumidor
//! é a pior espécie de carta jogável: Ancient Tomb contaria no catálogo e daria
//! dois manas incolores de graça, sem os 2 de dano que são o preço impresso.
//!
//! Por isso nenhum teste aqui monta o tipo e olha para ele. Cada um manda o
//! motor pagar um custo de verdade e afirma sobre a vida e sobre o mana que
//! sobrou.
mod common;

use common::*;

use mtg_core::action::Action;
use mtg_core::card::{Ability, CardDef, ManaAbility, ManaProduction};
use mtg_core::engine::{cast, Game};
use mtg_core::event::Step;
use mtg_core::ids::{ObjectId, PlayerId};
use mtg_core::ir::{Condition, Cost, Effect, PlayerRef, Value};
use mtg_core::mana::ManaSymbol;
use mtg_core::types::CardType;

const P0: PlayerId = PlayerId::P0;
const P1: PlayerId = PlayerId::P1;

/// Terra que produz {C}{C} com a carona e o teto que o teste pedir.
fn fonte(name: &str, rider: Option<Effect>, uses_per_turn: Option<u8>) -> CardDef {
    let mut def = blank_card(name, "", vec![CardType::Land]);
    def.type_line.subtypes = vec![name.to_string()];
    def.abilities = vec![Ability::Mana(ManaAbility {
        cost: Cost::Tap,
        production: ManaProduction::Fixed(vec![ManaSymbol::Colorless, ManaSymbol::Colorless]),
        restriction: Condition::always(),
        rider,
        uses_per_turn,
        text: "{T}: Add {C}{C}.".to_string(),
    })];
    def
}

/// Ancient Tomb: `{T}: Add {C}{C}. ~ deals 2 damage to you`.
fn ancient_tomb() -> CardDef {
    fonte(
        "Ancient Tomb",
        Some(Effect::DealDamageToPlayer {
            amount: Value::c(2),
            player: PlayerRef::You,
        }),
        None,
    )
}

/// Mesa mínima: a fonte no campo de P0, pronta, e uma criatura de {2} na mão —
/// custo que só fecha virando a fonte.
fn cena(terra: CardDef) -> (Game, ObjectId) {
    let nome = terra.name.clone();
    let mut setup = Setup::empty();
    let filler = setup.add_card(creature_def("Urso de Teste", 2, 2));
    let fonte_id = setup.add_card(terra);
    let caro = setup.add_card(creature_def_costed("Urso Caro", "{2}", 2, 2, &[]));
    setup.deck(P0, &[fonte_id, caro]);
    setup.fill(P0, filler, 10);
    setup.fill(P1, filler, 10);
    let mut game = setup.build_passing();
    set_active(&mut game, P0);
    goto_step(&mut game, Step::PrecombatMain);
    let terra = put_on_battlefield_ready(&mut game, &nome, P0);
    (game, terra)
}

fn lanca_o_urso_caro(game: &mut Game) {
    let urso = put_in_hand(game, "Urso Caro", P0);
    let action = Action::CastSpell {
        face: 0,
        object: urso,
        targets: Vec::new(),
        x: 0,
        modes: Vec::new(),
        mana_plan: Vec::new(),
    };
    if let Err(err) = cast::execute(game, P0, action) {
        panic!("lançar o Urso Caro falhou: {err}");
    }
}

#[test]
fn carona_de_dano_cobra_o_preco_ao_produzir_mana() {
    let (mut game, _) = cena(ancient_tomb());
    let antes = life(&game, P0);

    lanca_o_urso_caro(&mut game);

    assert_eq!(
        life(&game, P0),
        antes - 2,
        "a carona de Ancient Tomb não cobrou os 2 de dano"
    );
    assert_eq!(life(&game, P1), antes, "a carona é 'to you', não ao oponente");
}

#[test]
fn fonte_com_carona_continua_visivel_como_fonte_de_mana() {
    // O segundo jeito de a capacidade sumir: virar habilidade ativada comum e
    // ficar invisível para `collect_sources`. Zero aqui quer dizer que o bot
    // não sabe pagar com a terra, mesmo ela estando no campo.
    let (game, _) = cena(ancient_tomb());
    assert_eq!(cast::available_mana(&game, P0).total, 2);
}

#[test]
fn carona_nao_cobra_nada_enquanto_ninguem_ativa() {
    // A carona é parte da ativação, não da entrada no campo.
    let (game, _) = cena(ancient_tomb());
    assert_eq!(life(&game, P0), life(&game, P1));
}

#[test]
fn teto_por_turno_tira_a_fonte_de_circulacao() {
    let (mut game, terra) = cena(fonte("Poço Limitado", None, Some(1)));
    assert_eq!(cast::available_mana(&game, P0).total, 2, "antes de ativar");

    lanca_o_urso_caro(&mut game);
    // Desvirar não devolve a habilidade: o teto conta ativação, não o estado
    // virado — é o que separa "uma vez por turno" de "{T}".
    match game.state.object_mut(terra) {
        Some(state) => state.tapped = false,
        None => panic!("a terra sumiu do campo"),
    }

    assert_eq!(
        cast::available_mana(&game, P0).total,
        0,
        "o teto de uma ativação não foi respeitado"
    );
}
