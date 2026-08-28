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

//! Restrições de bloqueio impressas na carta (CR 509.1b).
//!
//! O motor já sabia recusar bloqueio por Voar, Medo, Intimidar, Esgueirar,
//! Landwalk e Proteção — todos vindos de palavra-chave. O que faltava era a
//! restrição escrita em texto livre: "só pode ser bloqueada por criaturas com
//! voar", "não pode ser bloqueada por criaturas de poder 2 ou menos", "não pode
//! ser bloqueada". Essas moram numa habilidade estática do permanente, e a
//! habilidade estática de um permanente no campo é lida pelas camadas, não por
//! `state.continuous`.
//!
//! Todo teste aqui vai pelo `combat::can_block` de verdade — é ele que
//! `legalize_block` chama antes de gravar o bloqueio, então provar `can_block`
//! prova o motor inteiro do bloqueio.
//!
//! Escrito em 21/08/2026 junto com a costura camadas → combate.

mod common;

use common::*;

use mtg_core::action::Action;
use mtg_core::card::{Ability, CardDef, StaticAbility, StaticMod};
use mtg_core::engine::{combat, Game};
use mtg_core::event::{Defender, Step};
use mtg_core::ids::{ObjectId, PlayerId};
use mtg_core::ir::{Condition, Duration, Filter, Keyword, Selector, StaticModRuntime};
use mtg_core::state::ContinuousEffect;

const P0: PlayerId = PlayerId::P0;
const P1: PlayerId = PlayerId::P1;

/// Criatura cujo texto impresso é uma restrição de bloqueio sobre ela mesma.
fn restricted_self(name: &str, modification: StaticMod) -> CardDef {
    let mut def = creature_def_costed(name, "{1}{U}", 2, 2, &[]);
    def.abilities.push(Ability::Static(StaticAbility {
        condition: Condition::always(),
        affects: Selector::battlefield(Filter::IsSelf),
        modification,
        text: format!("{name}: restrição de bloqueio"),
    }));
    def
}

/// Encantamento que impõe a restrição às criaturas do controlador — prova que
/// o `affects` é consultado de verdade, e não ignorado em favor da fonte.
fn team_restriction(name: &str, modification: StaticMod) -> CardDef {
    let mut def = enchantment_def(name);
    def.abilities.push(Ability::Static(StaticAbility {
        condition: Condition::always(),
        affects: Selector::creatures().yours(),
        modification,
        text: format!("{name}: restrição de bloqueio na equipe"),
    }));
    def
}

fn cards() -> Vec<CardDef> {
    vec![
        creature_def_costed("Vanilla Bear", "{1}{G}", 2, 2, &[]),
        creature_def_costed("Sky Serpent", "{2}{U}", 2, 2, &[Keyword::Flying]),
        creature_def_costed("Tiny Squire", "{W}", 1, 1, &[]),
        creature_def_costed("Hulking Guard", "{4}{G}", 5, 5, &[]),
        restricted_self(
            "Cloud Runner",
            StaticMod::CantBeBlockedExceptBy(Filter::HasKeyword(Keyword::Flying)),
        ),
        restricted_self(
            "Trample Snob",
            // "não pode ser bloqueada por criaturas de poder 2 ou menos" é a
            // mesma restrição escrita pelo avesso: só bloqueia quem NÃO é
            // poder 2 ou menos (CR 509.1b).
            StaticMod::CantBeBlockedExceptBy(Filter::Not(Box::new(Filter::PowerAtMost(2)))),
        ),
        restricted_self("Phantom Thief", StaticMod::CantBeBlocked),
        team_restriction(
            "Fog Banner",
            StaticMod::CantBeBlockedExceptBy(Filter::HasKeyword(Keyword::Flying)),
        ),
        // As cinco restrições que chegaram como palavra-chave, não como
        // estática — impostas em `combat::can_block` e em `single_blocker_ok`.
        creature_def_costed("Shade Walker", "{1}{B}", 2, 2, &[Keyword::Shadow]),
        creature_def_costed("Cavalry Rider", "{1}{W}", 2, 2, &[Keyword::Horsemanship]),
        creature_def_costed("Flank Knight", "{1}{W}", 2, 2, &[Keyword::Flanking]),
        // Com Alcance de propósito: sem ele a regra normal de Voar já barraria
        // o bloqueio da voadora, e o teste mediria a restrição errada.
        creature_def_costed(
            "Cloud Watcher",
            "{1}{U}",
            2,
            2,
            &[Keyword::CanBlockOnlyFlying, Keyword::Reach],
        ),
        creature_def_costed(
            "Lone Target",
            "{2}{R}",
            3,
            3,
            &[Keyword::CantBeBlockedByMoreThanOne],
        ),
    ]
}

fn game() -> Game {
    let mut g = game_with_defs(cards(), passing_agents());
    goto_step(&mut g, Step::DeclareAttackers);
    g
}

fn attack_with(game: &mut Game, attacker: ObjectId) {
    combat::declare_attackers(game, &[(attacker, Defender::Player(P1))]);
    assert!(
        game.state
            .object(attacker)
            .is_some_and(|o| o.combat.is_attacking()),
        "o motor não registrou {attacker} como atacante — sem ataque o teste é vácuo"
    );
}

#[test]
fn estatica_impressa_so_pode_ser_bloqueada_por_voadora() {
    // CR 509.1b — "só pode ser bloqueada por criaturas com voar" é habilidade
    // estática do permanente. Antes desta costura as camadas a descartavam com
    // um `continue` e o combate bloqueava normalmente.
    let mut g = game();
    let runner = put_ready(&mut g, "Cloud Runner", P0);
    let ground = put_ready(&mut g, "Vanilla Bear", P1);
    let flyer = put_ready(&mut g, "Sky Serpent", P1);
    attack_with(&mut g, runner);

    assert!(
        !combat::can_block(&g, ground, runner),
        "CR 509.1b — criatura sem voar não pode bloquear quem só é bloqueada por voadoras"
    );
    assert!(
        combat::can_block(&g, flyer, runner),
        "a voadora tem de continuar bloqueando — sem isto a asserção anterior seria vácua"
    );
}

#[test]
fn estatica_impressa_e_respeitada_na_declaracao_de_bloqueio() {
    // Não basta `can_block` dizer não: `legalize_block` é quem grava, e é ele
    // que decide se o dano vai para o jogador ou para o bloqueador.
    let mut g = game();
    let runner = put_ready(&mut g, "Cloud Runner", P0);
    let ground = put_ready(&mut g, "Vanilla Bear", P1);
    attack_with(&mut g, runner);

    combat::declare_blockers(&mut g, &[(ground, runner)]);

    let blocked_by = g
        .state
        .object(runner)
        .map(|o| o.combat.blocked_by.clone())
        .unwrap_or_default();
    assert!(
        blocked_by.is_empty(),
        "o bloqueio ilegal foi gravado mesmo assim: {blocked_by:?}"
    );
    assert!(
        !g.state
            .object(runner)
            .is_some_and(|o| o.combat.was_blocked),
        "CR 509.1h — atacante que nunca foi bloqueado legalmente não pode ficar marcado como bloqueado"
    );
}

#[test]
fn restricao_por_poder_recusa_o_pequeno_e_aceita_o_grande() {
    // "Não pode ser bloqueada por criaturas de poder 2 ou menos" — a forma
    // negada da mesma restrição.
    let mut g = game();
    let snob = put_ready(&mut g, "Trample Snob", P0);
    let small = put_ready(&mut g, "Tiny Squire", P1);
    let big = put_ready(&mut g, "Hulking Guard", P1);
    attack_with(&mut g, snob);

    assert!(
        !combat::can_block(&g, small, snob),
        "1/1 tem poder 2 ou menos e não podia bloquear"
    );
    assert!(
        combat::can_block(&g, big, snob),
        "5/5 está fora da restrição e tem de poder bloquear"
    );
}

#[test]
fn nao_pode_ser_bloqueada_impressa_recusa_qualquer_bloqueador() {
    // CR 509.1b absoluto. `ch.cant_be_blocked` já existia; o que faltava era
    // uma habilidade estática impressa capaz de ligá-lo.
    let mut g = game();
    let thief = put_ready(&mut g, "Phantom Thief", P0);
    let ground = put_ready(&mut g, "Vanilla Bear", P1);
    let flyer = put_ready(&mut g, "Sky Serpent", P1);
    attack_with(&mut g, thief);

    assert!(
        !combat::can_block(&g, ground, thief),
        "nada bloqueia quem não pode ser bloqueada"
    );
    assert!(
        !combat::can_block(&g, flyer, thief),
        "nem a voadora: a restrição absoluta não tem exceção"
    );
}

#[test]
fn restricao_de_outro_permanente_segue_o_seletor() {
    // A fonte da restrição não é o atacante: um encantamento diz "criaturas que
    // você controla só podem ser bloqueadas por criaturas com voar". Se o motor
    // ignorasse `affects` e aplicasse à fonte, a criatura do oponente também
    // ficaria protegida — e o teste pega isso.
    let mut g = game();
    let _banner = put_ready(&mut g, "Fog Banner", P0);
    let mine = put_ready(&mut g, "Vanilla Bear", P0);
    let ground = put_ready(&mut g, "Vanilla Bear", P1);
    attack_with(&mut g, mine);

    assert!(
        !combat::can_block(&g, ground, mine),
        "a restrição do encantamento tem de alcançar as criaturas do controlador dele"
    );

    // Contraprova pelo outro lado: sem o encantamento do lado do atacante, o
    // bloqueio volta a ser legal.
    let mut g2 = game();
    let mine2 = put_ready(&mut g2, "Vanilla Bear", P0);
    let ground2 = put_ready(&mut g2, "Vanilla Bear", P1);
    attack_with(&mut g2, mine2);
    assert!(
        combat::can_block(&g2, ground2, mine2),
        "sem o encantamento não existe restrição nenhuma"
    );
}

/// Regressão da rodada de espalhamento de bloqueio (25/08/2026): antes só
/// existiam quatro formas em `block_options` — vazia, guloso empilhado,
/// simples e duplo sobre o mesmo atacante — e nenhuma delas conseguia
/// combinar dois atacantes distintos numa mesma ação, então uma restrição de
/// bloqueio nunca era testada nesse caminho. Com dois atacantes e dois
/// bloqueadores, o novo espalhamento cruzado (`legal1 × legal2`, atacantes
/// diferentes) tem de continuar filtrando pelo mesmo `can_block`/
/// `legalize_block` de sempre — nenhuma opção pode colar o bloqueador
/// terrestre no atacante "só bloqueada por voadora".
#[test]
fn bloqueio_espalhado_nao_ignora_restricao_de_voo_com_dois_atacantes() {
    let mut g = game();
    let runner = put_ready(&mut g, "Cloud Runner", P0); // só voadora bloqueia
    let bear_atk = put_ready(&mut g, "Vanilla Bear", P0); // sem restrição
    let ground = put_ready(&mut g, "Vanilla Bear", P1);
    let flyer = put_ready(&mut g, "Sky Serpent", P1);
    attack_with(&mut g, runner);
    attack_with(&mut g, bear_atk);

    let options = combat::block_options(&g, P1, &[ground, flyer], &[runner, bear_atk]);
    assert!(!options.is_empty());

    for option in &options {
        let Action::Block { assignments } = option else {
            continue;
        };
        for (blocker, attacker) in assignments {
            if *attacker == runner {
                assert_eq!(
                    *blocker, flyer,
                    "CR 509.1b — nenhuma opção espalhada pode encostar o bloqueador terrestre \
                     no atacante que só aceita voadora: {assignments:?}"
                );
            }
        }
    }

    // Contraprova: o espalhamento legal (voadora no restrito, terrestre no
    // comum) tem de existir — senão a asserção acima seria vácua.
    let has_legal_split = options.iter().any(|a| match a {
        Action::Block { assignments } => {
            assignments.len() == 2
                && assignments.contains(&(flyer, runner))
                && assignments.contains(&(ground, bear_atk))
        }
        _ => false,
    });
    assert!(
        has_legal_split,
        "o espalhamento legal (voadora no restrito, terrestre no comum) tem de estar na lista"
    );
}

#[test]
fn efeito_de_resolucao_continua_valendo() {
    // Guarda de regressão: o caminho `state.continuous` já funcionava antes da
    // costura e não pode ter sido substituído por ela — as duas fontes somam
    // (CR 613.1, camada 6).
    let mut g = game();
    let bear = put_ready(&mut g, "Vanilla Bear", P0);
    let ground = put_ready(&mut g, "Vanilla Bear", P1);
    let flyer = put_ready(&mut g, "Sky Serpent", P1);
    attack_with(&mut g, bear);

    let turn = g.state.turn;
    g.state.continuous.push(ContinuousEffect {
        id: 9001,
        source: bear,
        affected: vec![bear],
        modification: StaticModRuntime::CantBeBlockedExceptBy(Filter::HasKeyword(Keyword::Flying)),
        duration: Duration::EndOfTurn,
        timestamp: 9001,
        created_turn: turn,
        controller: P0,
    });

    assert!(
        !combat::can_block(&g, ground, bear),
        "o efeito de resolução tem de continuar recusando o bloqueio terrestre"
    );
    assert!(
        combat::can_block(&g, flyer, bear),
        "e continuar aceitando a voadora"
    );
}

// ---------------------------------------------------------------------------
// As cinco palavras-chave de restrição de combate.
//
// Estas variantes chegaram ao IR sem nenhum teste que provasse que o motor as
// lê — e variante que o motor ignora faz a carta compilar e mentir, que é o
// defeito que Aniquilador teve antes de ser costurado. Cada teste abaixo passa
// por `combat::can_block` ou por `combat::declare_blockers` de verdade.
// ---------------------------------------------------------------------------

#[test]
fn sombreamento_e_simetrico_nos_dois_sentidos() {
    // CR 702.28a — quem tem Sombreamento só bloqueia ou é bloqueada por quem
    // também tem. Ao contrário de Voar, não existe o par assimétrico
    // "Alcance bloqueia voadora": as duas criaturas fogem do combate normal.
    let mut g = game();
    let sombra = put_ready(&mut g, "Shade Walker", P0);
    let chao = put_ready(&mut g, "Vanilla Bear", P1);
    let outra_sombra = put_ready(&mut g, "Shade Walker", P1);
    attack_with(&mut g, sombra);

    assert!(
        !combat::can_block(&g, chao, sombra),
        "criatura sem Sombreamento não bloqueia quem tem"
    );
    assert!(
        combat::can_block(&g, outra_sombra, sombra),
        "Sombreamento contra Sombreamento tem de valer — sem isto a asserção acima é vácua"
    );
}

#[test]
fn sombreamento_tambem_impede_bloquear_criatura_comum() {
    // O outro sentido da simetria, e o que separa Sombreamento de Voar: a
    // criatura COM Sombreamento não pode bloquear uma atacante comum.
    let mut g = game();
    let comum = put_ready(&mut g, "Vanilla Bear", P0);
    let sombra = put_ready(&mut g, "Shade Walker", P1);
    attack_with(&mut g, comum);

    assert!(
        !combat::can_block(&g, sombra, comum),
        "CR 702.28a — Sombreamento não bloqueia quem não tem Sombreamento"
    );
}

#[test]
fn cavalaria_corre_num_sentido_so() {
    // Portal Three Kingdoms: "só pode ser bloqueada por criaturas com
    // cavalaria". Diferente de Sombreamento — quem tem cavalaria continua
    // livre para bloquear uma atacante comum.
    let mut g = game();
    let montado = put_ready(&mut g, "Cavalry Rider", P0);
    let pe = put_ready(&mut g, "Vanilla Bear", P1);
    attack_with(&mut g, montado);
    assert!(
        !combat::can_block(&g, pe, montado),
        "sem cavalaria não se bloqueia quem tem"
    );

    let mut g2 = game();
    let comum = put_ready(&mut g2, "Vanilla Bear", P0);
    let montado2 = put_ready(&mut g2, "Cavalry Rider", P1);
    attack_with(&mut g2, comum);
    assert!(
        combat::can_block(&g2, montado2, comum),
        "a restrição é só sobre SER bloqueada; bloquear uma comum continua legal"
    );
}

#[test]
fn so_bloqueia_voadora_e_o_espelho_de_voar() {
    // A restrição mora na BLOQUEADORA, não na atacante: não importa o que a
    // atacante tem além de Voar.
    let mut g = game();
    let chao = put_ready(&mut g, "Vanilla Bear", P0);
    let voadora = put_ready(&mut g, "Sky Serpent", P0);
    let vigia = put_ready(&mut g, "Cloud Watcher", P1);
    attack_with(&mut g, chao);
    attack_with(&mut g, voadora);

    assert!(
        !combat::can_block(&g, vigia, chao),
        "quem só bloqueia voadoras não bloqueia uma atacante terrestre"
    );
    assert!(
        combat::can_block(&g, vigia, voadora),
        "contra a voadora o bloqueio tem de valer — sem isto a asserção acima é vácua"
    );
}

#[test]
fn nao_pode_ser_bloqueada_por_mais_de_uma_recusa_o_par() {
    // Irmã de Ameaçar com o teto invertido: aquela exige PELO MENOS dois
    // bloqueadores, esta proíbe mais de um. Quem grava é `legalize_block`, e é
    // ele que decide se o dano vai para o jogador ou para os bloqueadores.
    let mut g = game();
    let alvo = put_ready(&mut g, "Lone Target", P0);
    let um = put_ready(&mut g, "Vanilla Bear", P1);
    let dois = put_ready(&mut g, "Tiny Squire", P1);
    attack_with(&mut g, alvo);

    combat::declare_blockers(&mut g, &[(um, alvo), (dois, alvo)]);
    let bloqueadores = g
        .state
        .object(alvo)
        .map(|o| o.combat.blocked_by.clone())
        .unwrap_or_default();
    assert!(
        bloqueadores.len() <= 1,
        "dois bloqueadores foram gravados numa criatura que não aceita mais de um: {bloqueadores:?}"
    );
}

#[test]
fn nao_pode_ser_bloqueada_por_mais_de_uma_aceita_um_bloqueador() {
    // O par da asserção acima: sem este teste, um motor que recusasse TODO
    // bloqueio passaria no anterior.
    let mut g = game();
    let alvo = put_ready(&mut g, "Lone Target", P0);
    let um = put_ready(&mut g, "Vanilla Bear", P1);
    attack_with(&mut g, alvo);

    combat::declare_blockers(&mut g, &[(um, alvo)]);
    let bloqueadores = g
        .state
        .object(alvo)
        .map(|o| o.combat.blocked_by.clone())
        .unwrap_or_default();
    assert_eq!(
        bloqueadores.len(),
        1,
        "um bloqueador só é legal e tinha de ser gravado: {bloqueadores:?}"
    );
}

#[test]
fn flanqueio_encolhe_a_bloqueadora_sem_flanqueio() {
    // CR 702.24a/b — a bloqueadora sem Flanqueio leva -1/-1 até o fim do
    // turno, e o efeito NÃO usa a pilha: vale no instante da declaração.
    let mut g = game();
    let cavaleiro = put_ready(&mut g, "Flank Knight", P0);
    let bloqueadora = put_ready(&mut g, "Vanilla Bear", P1);
    attack_with(&mut g, cavaleiro);
    assert_eq!(pt(&g, bloqueadora), (2, 2), "premissa: 2/2 antes de bloquear");

    combat::declare_blockers(&mut g, &[(bloqueadora, cavaleiro)]);
    assert_eq!(
        pt(&g, bloqueadora),
        (1, 1),
        "CR 702.24a — quem bloqueia uma criatura com Flanqueio e não tem Flanqueio recebe -1/-1"
    );
}

#[test]
fn flanqueio_nao_encolhe_quem_tambem_tem_flanqueio() {
    // O par: sem ele, um motor que aplicasse -1/-1 a QUALQUER bloqueadora
    // passaria no teste acima.
    let mut g = game();
    let cavaleiro = put_ready(&mut g, "Flank Knight", P0);
    let outro = put_ready(&mut g, "Flank Knight", P1);
    attack_with(&mut g, cavaleiro);

    combat::declare_blockers(&mut g, &[(outro, cavaleiro)]);
    assert_eq!(
        pt(&g, outro),
        (2, 2),
        "CR 702.24a — bloqueadora COM Flanqueio não é afetada"
    );
}
