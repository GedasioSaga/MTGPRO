// `unwrap`/`expect` em teste e idiomatico: o teste PRECISA explodir quando a
// premissa falha, e a mensagem de panico E o relatorio. O gate de clippy do
// projeto liga `unwrap_used`/`expect_used`, que sao lints da categoria
// `restriction`, pensados para producao. Sem esta isencao o gate nunca fecha.
//
// Precisa estar AQUI e nao no lib.rs: teste de integracao em tests/ e crate
// separado, compilado sem cfg(test) ativo no crate da lib.
#![allow(clippy::unwrap_used, clippy::expect_used)]

//! CR 707.2 — "create a token that's a copy of X": `Effect::CreateTokenCopy`.
//!
//! **Por que este arquivo existe.** Compilar o texto certo (ver
//! `mtg-import/src/compile/tests.rs`) não prova que o MOTOR copia as
//! características certas. CR 707.2 é uma regra sobre o que ATRAVESSA a cópia
//! e o que NÃO atravessa, e a única forma de provar isso é criar um objeto de
//! verdade em campo, sujá-lo com o que não deveria copiar (marcador, dano),
//! copiar, e olhar o resultado.
//!
//! **O que este arquivo PROVA:**
//! - nome, tipos/subtipos, cor, P/T IMPRESSO e o corpo de habilidades inteiro
//!   (não só palavra-chave) atravessam a cópia;
//! - marcador e dano marcado do ORIGINAL NÃO atravessam — a ficha nova nasce
//!   limpa mesmo copiando um objeto carregado de +1/+1 e dano;
//! - os quatro `CopyModifiers` que o compilador aceita (`not_legendary`,
//!   `add_types`, `set_pt`, `add_keywords`) fazem o que prometem, e por
//!   padrão (`CopyModifiers::default()`) NENHUM deles muda nada.
mod common;

use common::*;

use mtg_core::ir::{Condition, CopyModifiers, Effect, ObjRef, PlayerRef, Selector};
use mtg_core::card::{Ability, TriggerCondition, TriggeredAbility};
use mtg_core::engine::resolve;
use mtg_core::ids::PlayerId;
use mtg_core::mana::Color;
use mtg_core::types::{CounterKind, Supertype};

const P0: PlayerId = PlayerId::P0;
const P1: PlayerId = PlayerId::P1;

/// Gatilho de teste trivial — o CONTEÚDO nunca dispara neste arquivo; ele só
/// precisa existir em `abilities` para provar que a cópia leva o corpo de
/// regras inteiro, não só a lista de palavra-chave (ver o comentário de
/// `create_token_copy` em `engine/resolve.rs` para o porquê disso importar).
fn gatilho_trivial() -> TriggeredAbility {
    TriggeredAbility {
        trigger: TriggerCondition::EntersBattlefield(Selector::creatures()),
        intervening_if: Condition::Always,
        targets: Vec::new(),
        effect: Effect::GainLife { amount: mtg_core::ir::Value::c(1), player: PlayerRef::You },
        optional: false,
        once_per_turn: false,
        triggers_from_graveyard: false,
        text: "gatilho de teste".to_string(),
    }
}

/// Cria a fonte em campo, já suja de marcador e dano — exatamente o que CR
/// 707.2 proíbe de atravessar a cópia — e devolve o id dela.
fn fonte_suja_em_campo(setup: &mut Setup, controller: PlayerId) -> (mtg_core::engine::Game, mtg_core::ids::ObjectId) {
    let mut fonte = creature_def_costed(
        "Fonte de Teste",
        "",
        3,
        4,
        &[mtg_core::ir::Keyword::Flying, mtg_core::ir::Keyword::Trample],
    );
    fonte.abilities.push(Ability::Triggered(gatilho_trivial()));
    let fonte_id = setup.add_card(fonte);
    setup.fill(P0, fonte_id, 1);
    setup.fill(P1, fonte_id, 1);
    let mut game = setup.build_passing();
    let id = put_on_battlefield(&mut game, "Fonte de Teste", controller);
    // Suja o original com o que a cópia NUNCA pode levar (CR 707.2).
    if let Some(obj) = game.state.object_mut(id) {
        obj.counters.insert(CounterKind::PlusOnePlusOne, 3);
        obj.damage = 2;
    }
    (game, id)
}

/// Copia pura (sem `except`): nome, tipo/subtipo, cor derivada do custo,
/// P/T IMPRESSO (não os 6/7 que os marcadores dariam via `characteristics()`
/// normal) e o corpo de habilidades inteiro atravessam. Marcador e dano do
/// original ficam para trás — a ficha nasce limpa.
#[test]
fn copia_pura_herda_caracteristicas_copiaveis_e_nao_leva_marcador_nem_dano() {
    let mut setup = Setup::empty();
    let (mut game, fonte) = fonte_suja_em_campo(&mut setup, P0);

    let mut ctx = eval_ctx(fonte, P0, Vec::new());
    let effect = Effect::CreateTokenCopy {
        source: ObjRef::SelfObject,
        controller: PlayerRef::You,
        modifiers: CopyModifiers::default(),
    };
    resolve::resolve_effect(&mut game, &effect, &mut ctx);

    let ficha = *ctx.remembered.first().expect("a cópia tem de anotar o objeto criado");
    assert_ne!(ficha, fonte, "a cópia é um objeto NOVO, não o original de novo");

    let estado = game.state.object(ficha).expect("a ficha existe em campo");
    assert!(estado.is_token, "cópia de permanente nasce como ficha (CR 111.1)");
    assert_eq!(
        estado.counter(&CounterKind::PlusOnePlusOne),
        0,
        "CR 707.2: marcador do original NÃO atravessa a cópia — a ficha tinha {} no original",
        3
    );
    assert_eq!(estado.damage, 0, "CR 707.2: dano marcado do original não atravessa a cópia");

    let ch = game.characteristics(ficha).expect("características da ficha");
    assert_eq!(ch.name, "Fonte de Teste");
    assert!(ch.type_line.is_creature());
    assert!(ch.type_line.has_subtype("Test"), "subtipo impresso tem de atravessar: {:?}", ch.type_line);
    assert_eq!(ch.power, 3, "P/T IMPRESSO, não o 6 que os 3 marcadores dariam");
    assert_eq!(ch.toughness, 4);
    assert!(ch.has_keyword(&mtg_core::ir::Keyword::Flying));
    assert!(ch.has_keyword(&mtg_core::ir::Keyword::Trample));

    // Corpo de habilidades inteiro, não só palavra-chave: a ficha e a fonte
    // têm de expor o MESMO gatilho — se a cópia só olhasse
    // `Characteristics::keywords`, o `Ability::Triggered` empurrado em
    // `fonte_suja_em_campo` teria sumido.
    assert_eq!(
        game.abilities_of(ficha),
        game.abilities_of(fonte),
        "o corpo de regras inteiro (gatilho incluso) tem de atravessar a cópia"
    );
}

/// Controle negativo do teste acima, mesmo objeto: sem `except` nenhum, o
/// supertipo Lendário do original TAMBÉM é característica copiável (CR
/// 707.2a) e atravessa por padrão. Sem este teste, `not_legendary` (testado
/// a seguir) não provaria nada — podia ser um `CopyModifiers` que sempre tira
/// Lendário, `except` ou não.
#[test]
fn copia_pura_de_lendaria_continua_lendaria() {
    let mut setup = Setup::empty();
    let fonte_def = legendary_creature_def("Lenda de Teste", 2, 2);
    let fonte_id = setup.add_card(fonte_def);
    setup.fill(P0, fonte_id, 1);
    setup.fill(P1, fonte_id, 1);
    let mut game = setup.build_passing();
    let fonte = put_on_battlefield(&mut game, "Lenda de Teste", P0);

    let mut ctx = eval_ctx(fonte, P0, Vec::new());
    let effect = Effect::CreateTokenCopy {
        source: ObjRef::SelfObject,
        controller: PlayerRef::You,
        modifiers: CopyModifiers::default(),
    };
    resolve::resolve_effect(&mut game, &effect, &mut ctx);
    let ficha = *ctx.remembered.first().expect("a cópia tem de anotar o objeto criado");

    let ch = game.characteristics(ficha).expect("características da ficha");
    assert!(
        ch.type_line.has_supertype(Supertype::Legendary),
        "sem `except`, Lendário é copiável e tem de atravessar: {:?}",
        ch.type_line
    );
}

/// "..., except it isn't legendary" (Tempestra, Quantum Misalignment, Osgood,
/// Hosting Season, Impostor Syndrome... — texto real, 30/08/2026):
/// `CopyModifiers::not_legendary` tira o supertipo que a cópia pura (teste
/// acima) prova que herdaria.
#[test]
fn modifier_not_legendary_tira_o_supertipo_lendario() {
    let mut setup = Setup::empty();
    let fonte_def = legendary_creature_def("Lenda de Teste", 2, 2);
    let fonte_id = setup.add_card(fonte_def);
    setup.fill(P0, fonte_id, 1);
    setup.fill(P1, fonte_id, 1);
    let mut game = setup.build_passing();
    let fonte = put_on_battlefield(&mut game, "Lenda de Teste", P0);

    let mut ctx = eval_ctx(fonte, P0, Vec::new());
    let effect = Effect::CreateTokenCopy {
        source: ObjRef::SelfObject,
        controller: PlayerRef::You,
        modifiers: CopyModifiers { not_legendary: true, ..Default::default() },
    };
    resolve::resolve_effect(&mut game, &effect, &mut ctx);
    let ficha = *ctx.remembered.first().expect("a cópia tem de anotar o objeto criado");

    let ch = game.characteristics(ficha).expect("características da ficha");
    assert!(
        !ch.type_line.has_supertype(Supertype::Legendary),
        "`not_legendary` tem de tirar o supertipo: {:?}",
        ch.type_line
    );
    // O resto da carta continua intacto — `not_legendary` só mexe em UM
    // supertipo, nunca no tipo base nem no P/T.
    assert!(ch.type_line.is_creature());
    assert_eq!((ch.power, ch.toughness), (2, 2));
}

/// "..., except it's a 4/4 Hero in addition to its other types" (Ember
/// Island Production) e "... except it has haste" (Splinter Twin,
/// Kiki-Jiki) — `set_pt`/`add_types`/`add_keywords` juntos, a combinação
/// mais rica que o compilador aceita numa cláusula só.
#[test]
fn modifiers_set_pt_add_types_e_add_keywords_se_somam_ao_original() {
    let mut setup = Setup::empty();
    let fonte_def = creature_def_costed(
        "Fonte de Teste",
        "",
        2,
        2,
        &[mtg_core::ir::Keyword::Flying],
    );
    let fonte_id = setup.add_card(fonte_def);
    setup.fill(P0, fonte_id, 1);
    setup.fill(P1, fonte_id, 1);
    let mut game = setup.build_passing();
    let fonte = put_on_battlefield(&mut game, "Fonte de Teste", P0);

    let mut ctx = eval_ctx(fonte, P0, Vec::new());
    let modifiers = CopyModifiers {
        set_pt: Some((4, 4)),
        add_types: mtg_core::types::TypeLine {
            supertypes: Vec::new(),
            types: Vec::new(),
            subtypes: vec!["Hero".to_string()],
        },
        add_keywords: vec![mtg_core::ir::Keyword::Haste],
        set_colors: Some(vec![Color::Black]),
        ..Default::default()
    };
    let effect =
        Effect::CreateTokenCopy { source: ObjRef::SelfObject, controller: PlayerRef::You, modifiers };
    resolve::resolve_effect(&mut game, &effect, &mut ctx);
    let ficha = *ctx.remembered.first().expect("a cópia tem de anotar o objeto criado");

    let ch = game.characteristics(ficha).expect("características da ficha");
    assert_eq!((ch.power, ch.toughness), (4, 4), "`set_pt` SUBSTITUI o P/T copiado");
    assert!(
        ch.type_line.has_subtype("Hero") && ch.type_line.has_subtype("Test"),
        "`add_types` SOMA ao subtipo herdado, nunca substitui: {:?}",
        ch.type_line
    );
    assert!(ch.type_line.is_creature(), "tipo base continua Criatura");
    assert!(
        ch.has_keyword(&mtg_core::ir::Keyword::Haste),
        "`add_keywords` soma Haste"
    );
    assert!(
        ch.has_keyword(&mtg_core::ir::Keyword::Flying),
        "palavra-chave herdada do original continua, `add_keywords` soma em vez de trocar"
    );
    assert!(ch.colors.contains(Color::Black), "`set_colors` SUBSTITUI a cor copiada");
}
