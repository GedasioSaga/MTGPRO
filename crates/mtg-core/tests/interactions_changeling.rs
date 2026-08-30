// `unwrap`/`expect` em teste e idiomatico: o teste PRECISA explodir quando a
// premissa falha, e a mensagem de panico E o relatorio. O gate de clippy do
// projeto liga `unwrap_used`/`expect_used`, que sao lints da categoria
// `restriction`, pensados para producao. Sem esta isencao o gate nunca fecha.
//
// Precisa estar AQUI e nao no lib.rs: teste de integracao em tests/ e crate
// separado, compilado sem cfg(test) ativo no crate da lib.
#![allow(clippy::unwrap_used, clippy::expect_used)]

//! CR 702.73a — "Mudável" ("Changeling"): "This object is every creature
//! type."
//!
//! **Por que este arquivo existe.** `layers.rs` já prova, em teste de
//! unidade, que a palavra-chave vira `ModKind::AddTypes` na camada 4. O que
//! FALTA provar — e é o que a rodada 15 pediu de propósito ("CUIDADO:
//! changeling vale em TODAS as zonas") — é que o motor de partida de verdade
//! (`put_on_battlefield`, `put_in_hand`, `put_in_graveyard`, sem atalho) lê o
//! mesmo tipo em qualquer zona, e que a lista de tipos usada é a mesma
//! `mtg_core::types::CREATURE_TYPES` derivada do banco, não uma cópia
//! divergente.
//!
//! **NÃO coberto aqui, de propósito:** "target creature gains/loses all
//! creature types" como EFEITO de mágica (Amoeboid Changeling, Mirror
//! Entity, Ego Erasure, ...) — isso é `Effect` novo, capacidade distinta da
//! palavra-chave impressa em `Keyword::Changeling`, e fica de fora desta
//! rodada (ver relatório).
mod common;

use common::*;

use mtg_core::ids::PlayerId;
use mtg_core::ir::Keyword;
use mtg_core::types::CREATURE_TYPES;

const P0: PlayerId = PlayerId::P0;
const P1: PlayerId = PlayerId::P1;

/// CR 604.3 / 702.73a — a linha de tipo do mudável inclui uma amostra ampla
/// de tipos de criatura reais, e nenhum tipo de TERRENO nem de ENCANTAMENTO
/// (a armadilha que a rodada 13 recusou: `SUBTYPES` de `selector.rs` mistura
/// os três).
#[test]
fn mudavel_em_campo_e_todos_os_tipos_de_criatura() {
    let mut setup = Setup::empty();
    let mudavel = setup.add_card(creature_def_costed(
        "Cambiante de Teste",
        "",
        2,
        2,
        &[Keyword::Changeling],
    ));
    setup.fill(P0, mudavel, 1);
    setup.fill(P1, mudavel, 1);
    let mut game = setup.build_passing();

    let id = put_on_battlefield(&mut game, "Cambiante de Teste", P0);
    let ch = game.characteristics(id).expect("cambiante existe em campo");

    for tipo in ["Human", "Zombie", "Sliver", "Dragon", "Wolf", "Shapeshifter", "Time", "Lord"] {
        assert!(
            ch.type_line.has_subtype(tipo),
            "mudável em campo deveria ter o tipo {tipo}, tem {:?}",
            ch.type_line
        );
    }
    for nao_criatura in ["Forest", "Mountain", "Aura", "Arcane"] {
        assert!(
            !ch.type_line.has_subtype(nao_criatura),
            "{nao_criatura} não é tipo de CRIATURA e não pode vir do changeling"
        );
    }

    // "Test" (o subtipo próprio de `creature_def_costed`) mais os 334 tipos
    // de `CREATURE_TYPES`: camada 4 ACRESCENTA, não substitui (CR 613.1c) —
    // se substituísse, o subtipo próprio da carta teria desaparecido.
    assert!(
        ch.type_line.has_subtype("Test"),
        "camada 4 acrescenta tipo, não troca o que já estava lá: {:?}",
        ch.type_line
    );
    assert_eq!(
        ch.type_line.subtypes.len(),
        CREATURE_TYPES.len() + 1,
        "esperava 'Test' + todos os {} tipos de CREATURE_TYPES, sem duplicar \
         nenhum: {:?}",
        CREATURE_TYPES.len(),
        ch.type_line
    );
}

/// CR 604.3 — habilidade definidora de característica funciona em QUALQUER
/// zona. Um mudável na mão já é todo tipo de criatura para uma busca de
/// biblioteca por tipo específico; sem isto, a carta mentiria fora do campo.
#[test]
fn mudavel_na_mao_ja_e_todos_os_tipos_de_criatura() {
    let mut setup = Setup::empty();
    let mudavel = setup.add_card(creature_def_costed(
        "Cambiante de Teste",
        "",
        2,
        2,
        &[Keyword::Changeling],
    ));
    setup.fill(P0, mudavel, 1);
    setup.fill(P1, mudavel, 1);
    let mut game = setup.build_passing();

    let id = put_in_hand(&mut game, "Cambiante de Teste", P0);
    let ch = game.characteristics(id).expect("cambiante existe na mão");

    for tipo in ["Human", "Goblin", "Elf"] {
        assert!(
            ch.type_line.has_subtype(tipo),
            "CR 604.3: mudável na MÃO deveria já ser {tipo}, tem {:?}",
            ch.type_line
        );
    }
}

/// Mesma prova no cemitério — a zona que a carta explicitamente cita como
/// exemplo em CR 702.73a-adjacentes ("devolva um cartão de criatura do
/// cemitério" precisa enxergar o mudável morto como qualquer tipo pedido).
#[test]
fn mudavel_no_cemiterio_ja_e_todos_os_tipos_de_criatura() {
    let mut setup = Setup::empty();
    let mudavel = setup.add_card(creature_def_costed(
        "Cambiante de Teste",
        "",
        2,
        2,
        &[Keyword::Changeling],
    ));
    setup.fill(P0, mudavel, 1);
    setup.fill(P1, mudavel, 1);
    let mut game = setup.build_passing();

    let id = put_in_graveyard(&mut game, "Cambiante de Teste", P0);
    let ch = game.characteristics(id).expect("cambiante existe no cemitério");

    assert!(
        ch.type_line.has_subtype("Wizard"),
        "CR 604.3: mudável no CEMITÉRIO deveria já ser Wizard, tem {:?}",
        ch.type_line
    );
}

/// Controle negativo: uma criatura baunilha SEM a palavra-chave não ganha tipo
/// nenhum de graça. Sem este teste, um bug que aplicasse `AddTypes` a
/// qualquer objeto (em vez de só a quem tem `Keyword::Changeling`) passaria
/// despercebido pelos três testes acima.
#[test]
fn criatura_sem_a_palavra_chave_nao_ganha_tipo_nenhum() {
    let mut setup = Setup::empty();
    let urso = setup.add_card(creature_def("Urso Comum de Teste", 2, 2));
    setup.fill(P0, urso, 1);
    setup.fill(P1, urso, 1);
    let mut game = setup.build_passing();

    let id = put_on_battlefield(&mut game, "Urso Comum de Teste", P0);
    let ch = game.characteristics(id).expect("urso existe em campo");

    assert!(
        !ch.type_line.has_subtype("Human"),
        "criatura sem changeling não pode virar Human de graça: {:?}",
        ch.type_line
    );
    assert_eq!(
        ch.type_line.subtypes.len(),
        0,
        "urso baunilha não tem subtipo nenhum, changeling ou não: {:?}",
        ch.type_line
    );
}
