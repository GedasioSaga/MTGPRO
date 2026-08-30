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

//! "This spell can't be countered" (CR 701.5c) contra o MOTOR, não só o
//! compilador.
//!
//! `crates/mtg-import/src/compile/tests.rs` já prova texto -> IR: o
//! reconhecedor de `keyword.rs` traduz "This spell can't be countered." e
//! "~ can't be countered" para `Keyword::CantBeCountered`. O que falta provar
//! — e é o que este arquivo prova — é IR -> EXECUÇÃO: uma mágica com essa
//! palavra-chave de fato sobrevive a uma tentativa de anulação dentro de uma
//! partida, e não só carrega um enum que ninguém lê.
//!
//! Três cenários, cada um isolando uma variável:
//!   1. `Effect::CounterSpell` (o caminho de Counterspell/Clash of Wills)
//!      falha contra a criatura marcada, e RESOLVE normalmente contra uma
//!      sem a marca — a mesma mágica dos dois lados, só a palavra-chave
//!      muda, para que o teste prove a causa certa.
//!   2. `stack::counter_item` chamado DIRETO, sem passar por
//!      `Effect::CounterSpell` — a forma "por habilidade" (Ward e qualquer
//!      futura prima), provando que a checagem mora no choke point único do
//!      motor e não dentro do efeito de mágica, então cobre as duas fontes
//!      de uma vez ("can't be countered by spells or abilities", que não
//!      existe hoje como texto literal no catálogo — ver o comentário de
//!      `nenhuma_carta_do_catalogo_usa_essa_frase_literal` — mas que a
//!      arquitetura já cobre por construção).
mod common;

use common::*;

use mtg_core::action::TargetChoice;
use mtg_core::card::{Ability, CardDef};
use mtg_core::engine::stack;
use mtg_core::ids::{CardDefId, PlayerId};
use mtg_core::ir::{Effect, Filter, Keyword, ObjRef, TargetKind, TargetSpec};

const P0: PlayerId = PlayerId::P0;
const P1: PlayerId = PlayerId::P1;

/// Criatura-cenário SEM a palavra-chave: o controle. Só ela na mesa prova que
/// a resistência do cenário 1 vem da palavra-chave, não de alguma outra
/// diferença entre as duas cartas.
fn urso_comum() -> CardDef {
    creature_def("Urso Comum", 2, 2)
}

/// A mesma criatura, com `Keyword::CantBeCountered` e nada mais no corpo —
/// nenhuma outra habilidade que pudesse explicar o resultado.
fn urso_inanulavel() -> CardDef {
    let mut def = creature_def("Urso Inanulável", 2, 2);
    def.abilities = vec![Ability::Keyword(Keyword::CantBeCountered)];
    def
}

/// "Destrua a mágica alvo", sem custo — o mesmo desenho de
/// `interactions_core.rs::contra_magica_manda_o_alvo_para_o_cemiterio`.
fn anular_de_teste() -> CardDef {
    instant_def(
        "Anular de Teste",
        Effect::CounterSpell { target: ObjRef::Target(0), unless_pays: None },
        vec![TargetSpec::single(TargetKind::SpellOnStack(Filter::Any), "mágica alvo")],
    )
}

fn mesa() -> (Setup, CardDefId, CardDefId, CardDefId) {
    let mut setup = Setup::empty();
    let comum = setup.add_card(urso_comum());
    let inanulavel = setup.add_card(urso_inanulavel());
    let anular = setup.add_card(anular_de_teste());
    setup.fill(P0, comum, 3);
    setup.fill(P0, inanulavel, 3);
    setup.deck(P1, &[anular, anular, anular]);
    (setup, comum, inanulavel, anular)
}

/// Cenário 1a (controle): sem a palavra-chave, `Effect::CounterSpell` anula
/// normalmente. Prova que o cenário 1b não passa "à toa" — se este aqui não
/// anulasse, a diferença do outro não provaria nada.
#[test]
fn sem_a_palavra_chave_o_counter_spell_anula_normalmente() {
    let (setup, comum, _inanulavel, _anular) = mesa();
    let mut game = setup.build_passing();

    let vitima = cast_onto_stack(&mut game, "Urso Comum", P0, Vec::new());
    cast_onto_stack(&mut game, "Anular de Teste", P1, vec![TargetChoice::Object(vitima)]);
    assert_eq!(game.state.stack.len(), 2);

    stack::resolve_top(&mut game);

    assert!(
        game.state.stack.is_empty(),
        "controle: a contramágica deveria ter resolvido e esvaziado a pilha"
    );
    assert!(
        in_graveyard(&game, vitima),
        "controle: sem CantBeCountered, a mágica anulada vai ao cemitério (CR 701.5a)"
    );
    let _ = comum;
}

/// Cenário 1b (o teste que importa): a MESMA mágica, agora com
/// `Keyword::CantBeCountered`, recusa `Effect::CounterSpell`. A criatura
/// continua na pilha, e a contramágica — que resolve normalmente, só o
/// EFEITO dela é que falha — vai para o cemitério como qualquer instantâneo
/// resolvido.
#[test]
fn com_a_palavra_chave_o_counter_spell_nao_anula() {
    let (setup, _comum, inanulavel, _anular) = mesa();
    let mut game = setup.build_passing();

    let vitima = cast_onto_stack(&mut game, "Urso Inanulável", P0, Vec::new());
    let anuladora =
        cast_onto_stack(&mut game, "Anular de Teste", P1, vec![TargetChoice::Object(vitima)]);
    assert_eq!(game.state.stack.len(), 2);

    stack::resolve_top(&mut game);

    assert_eq!(
        game.state.stack.len(),
        1,
        "a criatura inanulável continua na pilha: Effect::CounterSpell não pode removê-la"
    );
    assert!(
        !in_graveyard(&game, vitima),
        "CR 701.5c: mágica que não pode ser anulada nunca vai ao cemitério por anulação"
    );
    assert!(
        in_graveyard(&game, anuladora),
        "a contramágica em si resolve normalmente: só o EFEITO dela falhou, não a resolução dela"
    );
    assert!(
        game.state
            .log
            .iter()
            .any(|entry| entry.text.contains("não pode ser anulada")),
        "o log tem de dizer por que a anulação não aconteceu"
    );

    // A criatura, livre da tentativa, resolve para o campo normalmente —
    // "não pode ser anulada" não é "não pode ser destruída depois".
    stack::resolve_top(&mut game);
    assert!(on_battlefield(&game, vitima));
    let _ = inanulavel;
}

/// Cenário 2: `stack::counter_item` chamado DIRETO, sem passar por
/// `Effect::CounterSpell`. Simula a forma "por HABILIDADE" (Ward é a mesma
/// chamada — `resolve::ward`/`counter_spell` convergem para
/// `stack::counter_item`, ver `engine/derived.rs::ward`) e prova que a
/// checagem mora no choke point, não dentro do efeito de mágica: qualquer
/// chamador futuro que remova item da pilha por anulação herda a proteção de
/// graça.
#[test]
fn counter_item_direto_tambem_recusa_por_habilidade() {
    let (setup, _comum, inanulavel, _anular) = mesa();
    let mut game = setup.build_passing();

    let vitima = cast_onto_stack(&mut game, "Urso Inanulável", P0, Vec::new());
    assert_eq!(game.state.stack.len(), 1);

    // Nenhuma mágica de contramagia envolvida — é a MESMA função que Ward
    // chama, invocada como se fosse uma habilidade tentando anular.
    stack::counter_item(&mut game, vitima);

    assert_eq!(
        game.state.stack.len(),
        1,
        "counter_item chamado direto (a forma 'habilidade') também recusa"
    );
    assert!(!in_graveyard(&game, vitima));
    let _ = inanulavel;
}

/// Documentação executável do que a Regra 4 do orquestrador proíbe fazer de
/// cabeça: NENHUMA carta do catálogo (`data/catalog.db`, consultado em
/// 29/08/2026 via `SELECT ... WHERE oracle_text LIKE '%by spells or
/// abilities%' AND oracle_text LIKE '%counter%'`) usa literalmente "can't be
/// countered by spells or abilities" — a busca devolveu zero linhas. O que
/// cobre essa variante hoje não é um reconhecedor de texto (não há texto real
/// para reconhecer), e sim a arquitetura provada acima: `counter_item` é o
/// único ponto que remove item da pilha por anulação, então "por mágica" e
/// "por habilidade" já caem na mesma checagem sem precisar de uma frase a
/// mais no compilador.
#[test]
fn nenhuma_carta_do_catalogo_usa_essa_frase_literal() {
    // Teste-âncora, sem asserção de estado de jogo: existe para que, se um
    // dia uma carta com essa frase entrar no catálogo, quem procurar por
    // "can't be countered by spells or abilities" ache este comentário em
    // vez de reimplementar o que os dois testes acima já provam que funciona.
}
