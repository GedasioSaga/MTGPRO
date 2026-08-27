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

//! Contagem e opcionalidade de alvo (CR 601.2c, CR 608.2b), provadas
//! **executando** no motor — 21/08/2026.
//!
//! `TargetSpec` passou a ter faixa `min..=max`. O que essa suíte defende:
//!
//! - "up to one target creature" é lançável com o campo limpo, e "target
//!   creature" não é. Isso é legalidade de lançamento, não estética: compilar
//!   um pelo outro muda quando a carta pode sair da mão.
//! - Cada spec ocupa `max` posições em `ctx.targets`, e `ObjRef::Target(i)`
//!   continua indexando posição. Posição não escolhida guarda
//!   `TargetChoice::EMPTY` e o efeito ali não faz nada.
//! - CR 608.2b com contagem separa três casos que com um alvo só coincidiam:
//!   escolheu nenhum (resolve), escolheu e sobrou algum (resolve fazendo o que
//!   dá), escolheu e não sobrou nenhum (não resolve).
mod common;

use common::*;

use mtg_core::action::{Action, Request, TargetChoice};
use mtg_core::card::CardDef;
use mtg_core::engine::{stack, turn, Game};
use mtg_core::event::Step;
use mtg_core::ids::{ObjectId, PlayerId};
use mtg_core::ir::{Effect, ObjRef, PlayerRef, Selector, TargetKind, TargetSpec, Value};
use mtg_core::zone::ZoneId;

const P0: PlayerId = PlayerId::P0;

// ---------------------------------------------------------------------------
// Peças
// ---------------------------------------------------------------------------

/// "Cause 1 ponto de dano a cada uma de até duas criaturas alvo. Você ganha 2
/// pontos de vida."
///
/// O ganho de vida é o sensor de resolução: dano em criatura que sumiu não
/// deixa rastro, então sem ele "resolveu sem alvo" e "não resolveu" seriam
/// indistinguíveis do lado de fora.
fn faisca_dupla(min: u8, max: u8) -> CardDef {
    let effect = Effect::Sequence(vec![
        Effect::DealDamage { amount: Value::c(1), target: ObjRef::Target(0) },
        Effect::DealDamage { amount: Value::c(1), target: ObjRef::Target(1) },
        Effect::GainLife { amount: Value::c(2), player: PlayerRef::You },
    ]);
    instant_def(
        "Faisca Dupla",
        effect,
        vec![TargetSpec::count(
            min,
            max,
            TargetKind::Object(Selector::creatures()),
            "ate duas criaturas alvo",
        )],
    )
}

/// Cenário: a mágica na mão de P0 e `criaturas` ursos prontos no campo.
fn cena(def: CardDef, criaturas: usize) -> (Game, ObjectId, Vec<ObjectId>) {
    let nome = def.name.clone();
    let mut setup = Setup::empty();
    let spell = setup.add_card(def);
    let bear = setup.add_card(creature_def("Urso de Teste", 2, 2));
    setup.deck(P0, &[spell]);
    setup.fill(P0, bear, 10);
    setup.fill(PlayerId::P1, bear, 10);

    let mut game = setup.build_passing();
    let ursos: Vec<ObjectId> = (0..criaturas)
        .map(|_| put_ready(&mut game, "Urso de Teste", P0))
        .collect();
    let spell_obj = put_in_hand(&mut game, &nome, P0);
    goto_step(&mut game, Step::PrecombatMain);
    clear_pending_events(&mut game);
    (game, spell_obj, ursos)
}

/// Empurra a mágica para a pilha com os alvos já escolhidos, como `cast_spell`
/// faria depois de CR 601.2c.
fn push(game: &mut Game, spell: ObjectId, targets: Vec<TargetChoice>) {
    turn::move_object(game, spell, ZoneId::STACK);
    stack::push_spell(game, spell, P0, targets, 0, Vec::new());
}

/// As listas de alvos que o motor oferece para lançar `spell`.
fn combinacoes_de_alvo(game: &Game, spell: ObjectId) -> Vec<Vec<TargetChoice>> {
    game.legal_actions_for(&Request::Priority { player: P0 })
        .into_iter()
        .filter_map(|a| match a {
            Action::CastSpell { object, targets, .. } if object == spell => Some(targets),
            _ => None,
        })
        .collect()
}

// ===========================================================================
// 1. Legalidade do lançamento (CR 601.2c)
// ===========================================================================

/// O caso que motivou a faixa: com o campo limpo, "up to two" ainda sai da mão
/// escolhendo zero alvos. Compilar isso como alvo obrigatório proibiria o
/// lançamento — erro de regra, não aproximação.
#[test]
fn ate_dois_alvos_e_lancavel_com_o_campo_limpo() {
    let (game, spell, _) = cena(faisca_dupla(0, 2), 0);
    let combos = combinacoes_de_alvo(&game, spell);

    assert_eq!(
        combos,
        vec![vec![TargetChoice::EMPTY, TargetChoice::EMPTY]],
        "sem criatura no campo sobra uma escolha só: nenhum alvo, duas posicoes vazias"
    );
}

/// O contraste, e a garantia de que a faixa não afrouxou o alvo comum: com
/// `min` 1 o mesmo campo limpo torna a mágica impossível de lançar.
#[test]
fn alvo_obrigatorio_continua_impedindo_o_lancamento_sem_candidato() {
    let (game, spell, _) = cena(faisca_dupla(1, 2), 0);

    assert!(
        combinacoes_de_alvo(&game, spell).is_empty(),
        "CR 601.2c: sem alvo legal para o minimo, nao ha lancamento"
    );
}

/// Com duas criaturas, o motor enumera as quatro escolhas de "até duas": as
/// duas juntas, cada uma sozinha e nenhuma. Escolha incompleta vem com a
/// posição livre no fim.
#[test]
fn ate_dois_alvos_enumera_zero_um_e_dois() {
    let (game, spell, ursos) = cena(faisca_dupla(0, 2), 2);
    let (a, b) = (TargetChoice::Object(ursos[0]), TargetChoice::Object(ursos[1]));
    let combos = combinacoes_de_alvo(&game, spell);
    let vazio = TargetChoice::EMPTY;

    // As quatro escolhas de "até duas": as duas juntas, cada uma sozinha, e
    // nenhuma. `[a,b]` e `[b,a]` são a mesma escolha para as regras — a
    // afirmação é sobre quais conjuntos existem, não sobre a ordem interna do
    // enumerador.
    assert!(
        combos.contains(&vec![a, b]) || combos.contains(&vec![b, a]),
        "faltou a escolha com as duas criaturas: {combos:?}"
    );
    for uma in [a, b] {
        assert!(
            combos.contains(&vec![uma, vazio]),
            "faltou a escolha de uma criatura so ({uma:?}): {combos:?}"
        );
    }
    assert!(
        combos.contains(&vec![vazio, vazio]),
        "faltou a escolha de nenhum alvo: {combos:?}"
    );
}

/// "one or two target creatures" — `min` 1: a escolha vazia não existe, mas a
/// de um alvo só existe. É o meio-termo que um booleano "opcional" não alcança.
#[test]
fn faixa_de_um_a_dois_recusa_a_escolha_vazia() {
    let (game, spell, ursos) = cena(faisca_dupla(1, 2), 2);
    let combos = combinacoes_de_alvo(&game, spell);

    assert!(
        !combos.contains(&vec![TargetChoice::EMPTY, TargetChoice::EMPTY]),
        "minimo 1 nao aceita lancar sem alvo: {combos:?}"
    );
    assert!(
        combos.contains(&vec![TargetChoice::Object(ursos[0]), TargetChoice::EMPTY]),
        "um alvo so continua valendo: {combos:?}"
    );
}

// ===========================================================================
// 2. Resolução (CR 608.2b)
// ===========================================================================

/// Escolheu nenhum alvo: não há alvo para ficar ilegal, então CR 608.2b não se
/// aplica e a mágica resolve. Com um alvo por spec esse caso nem existia.
#[test]
fn escolher_zero_alvos_resolve_a_magica() {
    let (mut game, spell, _) = cena(faisca_dupla(0, 2), 0);
    let vida = life(&game, P0);

    push(&mut game, spell, vec![TargetChoice::EMPTY, TargetChoice::EMPTY]);
    resolve_stack(&mut game);

    assert_eq!(life(&game, P0), vida + 2, "a magica resolveu sem alvo nenhum");
    assert_zone_bookkeeping(&game);
}

/// Dois alvos escolhidos, um sumiu: CR 608.2b manda ignorar o que ficou ilegal
/// e resolver o resto. É aqui que contagem separa o que antes coincidia — com
/// um alvo só, "parte sumiu" e "tudo sumiu" eram a mesma frase.
#[test]
fn um_alvo_perdido_de_dois_ainda_resolve_no_que_sobrou() {
    let (mut game, spell, ursos) = cena(faisca_dupla(0, 2), 2);
    let vida = life(&game, P0);
    let (vivo, morto) = (ursos[0], ursos[1]);

    push(
        &mut game,
        spell,
        vec![TargetChoice::Object(vivo), TargetChoice::Object(morto)],
    );
    // Sai do campo antes de resolver: deixa de casar com o seletor e vira alvo
    // ilegal.
    turn::move_object(&mut game, morto, ZoneId::graveyard(P0));
    resolve_stack(&mut game);

    assert_eq!(damage_on(&game, vivo), 1, "o alvo que sobrou levou o dano");
    assert_eq!(life(&game, P0), vida + 2, "o resto da magica aconteceu");
    assert_zone_bookkeeping(&game);
}

/// Todos os alvos escolhidos ficaram ilegais: a mágica é contra-alvo-ilegal e
/// não resolve — nem a parte que não dependia de alvo.
#[test]
fn todos_os_alvos_perdidos_nao_resolvem_a_magica() {
    let (mut game, spell, ursos) = cena(faisca_dupla(0, 2), 2);
    let vida = life(&game, P0);

    push(
        &mut game,
        spell,
        vec![TargetChoice::Object(ursos[0]), TargetChoice::Object(ursos[1])],
    );
    turn::move_object(&mut game, ursos[0], ZoneId::graveyard(P0));
    turn::move_object(&mut game, ursos[1], ZoneId::graveyard(P0));
    resolve_stack(&mut game);

    assert_eq!(
        life(&game, P0),
        vida,
        "CR 608.2b: sem nenhum alvo legal a magica inteira nao resolve"
    );
    assert_zone_bookkeeping(&game);
}

/// Um alvo escolhido de dois possíveis, e ele some: a mágica tinha alvo e
/// perdeu todos os que tinha, então não resolve. Não confundir com escolher
/// zero — a posição vazia da segunda escolha não conta como alvo perdido.
#[test]
fn escolher_um_e_perde_lo_nao_resolve() {
    let (mut game, spell, ursos) = cena(faisca_dupla(0, 2), 2);
    let vida = life(&game, P0);

    push(
        &mut game,
        spell,
        vec![TargetChoice::Object(ursos[0]), TargetChoice::EMPTY],
    );
    turn::move_object(&mut game, ursos[0], ZoneId::graveyard(P0));
    resolve_stack(&mut game);

    assert_eq!(life(&game, P0), vida, "escolheu um alvo e perdeu: nao resolve");
    assert_eq!(damage_on(&game, ursos[1]), 0, "a posicao vazia nunca alvejou ninguem");
    assert_zone_bookkeeping(&game);
}

/// Os dois alvos escolhidos e vivos: cada posição atinge a sua criatura. Prova
/// que `ObjRef::Target(1)` alcança a segunda posição do **mesmo** spec.
#[test]
fn duas_posicoes_do_mesmo_spec_atingem_criaturas_diferentes() {
    let (mut game, spell, ursos) = cena(faisca_dupla(0, 2), 2);

    push(
        &mut game,
        spell,
        vec![TargetChoice::Object(ursos[0]), TargetChoice::Object(ursos[1])],
    );
    resolve_stack(&mut game);

    assert_eq!(damage_on(&game, ursos[0]), 1, "primeira posicao");
    assert_eq!(damage_on(&game, ursos[1]), 1, "segunda posicao");
    assert_zone_bookkeeping(&game);
}

// ===========================================================================
// 3. Aritmética de posição
// ===========================================================================

/// O invariante em que todo o resto se apoia: um spec ocupa `max` posições, e
/// a base do spec seguinte pula essas posições. Enquanto todo alvo era `1..=1`
/// isso era `specs.len()`, e é o que quebra em silêncio se alguém contar specs
/// onde deveria contar posições.
#[test]
fn specs_ocupam_max_posicoes_cada() {
    use mtg_core::ir::{target_slot_bases, target_slot_count};

    let specs = vec![
        TargetSpec::single(TargetKind::Player(PlayerRef::Opponents), "jogador alvo"),
        TargetSpec::up_to(2, TargetKind::Object(Selector::creatures()), "ate duas criaturas"),
        TargetSpec::single(TargetKind::Object(Selector::creatures()), "criatura alvo"),
    ];

    assert_eq!(target_slot_count(&specs), 4);
    assert_eq!(target_slot_bases(&specs), vec![0, 1, 3]);
    assert!(specs[1].is_optional());
    assert!(!specs[0].is_optional());
    assert_eq!(specs[1].slots(), 2);
}

/// `max` zero não existe em carta nenhuma e um spec de zero posições seria
/// invisível para o motor inteiro — o construtor normaliza em vez de aceitar.
#[test]
fn faixa_degenerada_e_normalizada_para_uma_posicao() {
    let spec = TargetSpec::count(3, 0, TargetKind::Object(Selector::creatures()), "x");

    assert_eq!(spec.slots(), 1);
    assert_eq!(spec.min_count(), 1, "minimo nunca passa do maximo");
}

/// O catálogo em `data/catalog.db` foi serializado antes de existir contagem:
/// as 7.230 cartas jogáveis de hoje têm `TargetSpec` sem `min` nem `max`. Sem o
/// `serde(default)`, todas elas parariam de carregar de uma vez — por isso o
/// campo entrou com padrão em vez de ser obrigatório.
#[test]
fn spec_serializado_sem_contagem_carrega_como_alvo_obrigatorio() {
    let antigo = r#"{"kind":{"Player":"Opponents"},"description":"jogador alvo"}"#;
    let spec: TargetSpec = serde_json::from_str(antigo).expect("formato antigo continua legivel");

    assert_eq!(spec.min_count(), 1);
    assert_eq!(spec.slots(), 1);
    assert!(!spec.is_optional());
}
