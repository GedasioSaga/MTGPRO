// `unwrap`/`expect` em teste e idiomatico: o teste PRECISA explodir quando a
// premissa falha, e a mensagem de panico E o relatorio. O gate de clippy do
// projeto liga `unwrap_used`/`expect_used`, que sao lints da categoria
// `restriction`, pensados para producao. Sem esta isencao o gate nunca fecha,
// e quem roda o gate reporta falha que nao e dele.
//
// Precisa estar AQUI e nao no lib.rs: teste de integracao em tests/ e crate
// separado, compilado sem cfg(test) ativo no crate da lib.
#![allow(clippy::unwrap_used, clippy::expect_used)]

//! CR 608.2 — "Um Value que sabe contar" (rodada 15): `Value::Count(Selector)`
//! tem de ser avaliado no MOMENTO DA RESOLUÇÃO, com o estado de então, nunca
//! no lançamento e nunca guardado.
//!
//! **Por que este arquivo existe.** `Value::Count` e `engine/query.rs::eval_value`
//! já existiam antes desta rodada — o que a rodada 15 fez foi ensinar o
//! compilador a CONSTRUIR essa variante a partir de "for each X"/"where X is
//! the number of X" quando a cláusula gruda na vítima em vez do número
//! (`compile/amount.rs::strip_trailing_for_each`/`strip_trailing_where_x_is`,
//! usados em `compile/effect.rs::damage` e
//! `compile/effect_object.rs::counter_effect`). Nenhum teste de PARTIDA
//! provava que o resultado dessa composição respeita CR 608.2 — só o IR
//! (`mtg-import/src/compile/tests.rs`) estava coberto, e IR correto com timing
//! errado é o próprio risco que o prompt desta rodada nomeia: "for each
//! creature you control" recalculado tarde, ou congelado cedo, é invisível em
//! teste de compilação e só aparece em partida.
//!
//! As quatro provas abaixo mudam o CONJUNTO contado depois que a mágica já
//! está na pilha (`cast_onto_stack` + mutação direta de estado + só ENTÃO
//! `stack::resolve_top`) e conferem que o resultado usa a contagem de
//! RESOLUÇÃO — nunca a de lançamento.
mod common;

use common::*;

use mtg_core::engine::{stack, turn};
use mtg_core::ids::PlayerId;
use mtg_core::ir::{Effect, Filter, PlayerRef, Selector, Value};
use mtg_core::mana::{Color, ManaSymbol};
use mtg_core::zone::ZoneId;

const P0: PlayerId = PlayerId::P0;
const P1: PlayerId = PlayerId::P1;

// ---------------------------------------------------------------------------
// "Draw a card for each creature you control." (Lotleth Giant, Seasoned
// Pyromancer e a família inteira que `parse_card_count`/`count_of` já
// converte) — o Value nasce de `Value::Count(Selector::creatures().yours())`.
// ---------------------------------------------------------------------------

fn compra_por_criatura() -> mtg_core::card::CardDef {
    instant_def(
        "Compra por Criatura de Teste",
        Effect::DrawCards { count: Value::Count(Selector::creatures().yours()), player: PlayerRef::You },
        Vec::new(),
    )
}

/// Uma criatura MORRE depois que a mágica já está na pilha, antes de
/// resolver. CR 608.2 manda contar no momento da resolução: se o compilador
/// tivesse fixado o valor no lançamento (ou snapshotado o `Selector` cedo
/// demais), este teste compraria 2 cartas; a implementação correta compra 1.
#[test]
fn compra_por_criatura_conta_no_momento_da_resolucao_nao_do_lancamento() {
    let mut setup = Setup::empty();
    let bear = setup.add_card(creature_def("Urso de Teste", 2, 2));
    let spell = setup.add_card(compra_por_criatura());
    setup.deck(P0, &[spell]);
    setup.fill(P0, bear, 10);
    setup.fill(P1, bear, 1);

    let mut game = setup.build_passing();
    let primeiro = put_on_battlefield(&mut game, "Urso de Teste", P0);
    let segundo = put_on_battlefield(&mut game, "Urso de Teste", P0);
    cast_onto_stack(&mut game, "Compra por Criatura de Teste", P0, Vec::new());
    let antes = zone(&game, ZoneId::hand(P0)).len();

    // O segundo urso morre ANTES de a mágica resolver: no momento da
    // resolução só sobra uma criatura.
    turn::move_object(&mut game, segundo, ZoneId::graveyard(P0));
    game.state.event_queue.clear();

    stack::resolve_top(&mut game);

    let depois = zone(&game, ZoneId::hand(P0)).len();
    assert_eq!(
        depois - antes,
        1,
        "CR 608.2: com 1 criatura no momento da resolução (a outra morreu \
         antes de resolver), a compra tem de ser 1 — se viesse 2, o valor foi \
         calculado (ou guardado) no lançamento, quando havia duas"
    );
    let _ = primeiro;
}

/// O espelho do teste acima: uma criatura ENTRA depois que a mágica já está
/// na pilha. Sem este par, o teste de cima sozinho não distingue "conta certo
/// na resolução" de "conta sempre o mínimo possível" — os dois sentidos
/// precisam estar cobertos.
#[test]
fn compra_por_criatura_cresce_se_uma_criatura_entrar_antes_de_resolver() {
    let mut setup = Setup::empty();
    let bear = setup.add_card(creature_def("Urso de Teste", 2, 2));
    let spell = setup.add_card(compra_por_criatura());
    setup.deck(P0, &[spell]);
    setup.fill(P0, bear, 10);
    setup.fill(P1, bear, 1);

    let mut game = setup.build_passing();
    put_on_battlefield(&mut game, "Urso de Teste", P0);
    cast_onto_stack(&mut game, "Compra por Criatura de Teste", P0, Vec::new());
    let antes = zone(&game, ZoneId::hand(P0)).len();

    // Uma segunda criatura entra em resposta, antes de a mágica resolver.
    put_on_battlefield(&mut game, "Urso de Teste", P0);
    game.state.event_queue.clear();

    stack::resolve_top(&mut game);

    let depois = zone(&game, ZoneId::hand(P0)).len();
    assert_eq!(
        depois - antes,
        2,
        "CR 608.2: com 2 criaturas no momento da resolução, a compra tem de \
         ser 2 — se viesse 1, o valor foi calculado (ou guardado) no \
         lançamento, quando só havia uma"
    );
}

// ---------------------------------------------------------------------------
// "~ deals X damage to any target, where X is the number of Mountains you
// control." (Scourge of Valkas, e o exemplo citado no prompt desta rodada) —
// mesma prova, agora em dano a jogador, para cobrir a família que
// `effect::damage` corrige.
// ---------------------------------------------------------------------------

fn dano_por_montanha() -> mtg_core::card::CardDef {
    instant_def(
        "Queima por Montanha de Teste",
        Effect::DealDamageToPlayer {
            amount: Value::Count(Selector::battlefield(Filter::HasSubtype("Mountain".to_string())).yours()),
            player: PlayerRef::Opponents,
        },
        Vec::new(),
    )
}

/// Uma Montanha é destruída depois do lançamento, antes da resolução. Se o
/// compilador tivesse lido "X" no momento errado, o dano sairia 2 em vez de 1.
#[test]
fn dano_por_montanha_conta_no_momento_da_resolucao_nao_do_lancamento() {
    let mut setup = Setup::empty();
    let mountain = setup.add_card(land_def("Mountain", ManaSymbol::Colored(Color::Red)));
    let spell = setup.add_card(dano_por_montanha());
    setup.deck(P0, &[spell]);
    setup.fill(P0, mountain, 5);
    setup.fill(P1, mountain, 1);

    let mut game = setup.build_passing();
    put_on_battlefield(&mut game, "Mountain", P0);
    let segunda = put_on_battlefield(&mut game, "Mountain", P0);
    cast_onto_stack(&mut game, "Queima por Montanha de Teste", P0, Vec::new());
    let antes = life(&game, P1);

    // A segunda Montanha é destruída ANTES de a mágica resolver.
    turn::move_object(&mut game, segunda, ZoneId::graveyard(P0));
    game.state.event_queue.clear();

    stack::resolve_top(&mut game);

    assert_eq!(
        antes - life(&game, P1),
        1,
        "CR 608.2: com 1 Montanha no momento da resolução, o dano tem de ser \
         1 — 2 provaria que X foi lido no lançamento, quando havia duas"
    );
}

/// Espelho: uma Montanha entra em resposta, antes da resolução, e o dano tem
/// de crescer para acompanhar — não pode ficar fixo no que havia ao lançar.
#[test]
fn dano_por_montanha_cresce_se_uma_montanha_entrar_antes_de_resolver() {
    let mut setup = Setup::empty();
    let mountain = setup.add_card(land_def("Mountain", ManaSymbol::Colored(Color::Red)));
    let spell = setup.add_card(dano_por_montanha());
    setup.deck(P0, &[spell]);
    setup.fill(P0, mountain, 5);
    setup.fill(P1, mountain, 1);

    let mut game = setup.build_passing();
    put_on_battlefield(&mut game, "Mountain", P0);
    cast_onto_stack(&mut game, "Queima por Montanha de Teste", P0, Vec::new());
    let antes = life(&game, P1);

    // Uma segunda Montanha entra em resposta, antes de a mágica resolver.
    put_on_battlefield(&mut game, "Mountain", P0);
    game.state.event_queue.clear();

    stack::resolve_top(&mut game);

    assert_eq!(
        antes - life(&game, P1),
        2,
        "CR 608.2: com 2 Montanhas no momento da resolução, o dano tem de ser \
         2 — 1 provaria que X ficou preso ao que havia no lançamento"
    );
}
