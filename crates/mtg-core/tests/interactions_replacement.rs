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

//! Suíte de efeitos de substituição (CR 614 e CR 616).
//!
//! Cobre o motor de `engine/replacement.rs` e os eventos ligados hoje:
//! `ReplacementEvent::EntersTapped`, `EntersTappedUnless`, `EntersWithCounters`
//! e `DamageWouldBeDealt`.
//!
//! O que estes testes têm de afirmar não é só "entrou virado". Substituição se
//! distingue de gatilho exatamente pelo que **não** acontece: o permanente que
//! entra virado nunca foi virado, e o que entra com marcadores nunca recebeu
//! marcador. Metade dos testes aqui é sobre o evento ausente, e cada um deles
//! carrega um controle que dispara o mesmo gatilho de propósito — teste de
//! ausência sem controle é teste que passaria com o gatilho quebrado.
mod common;

use common::*;

use mtg_core::action::{Action, Request, TargetChoice};
use mtg_core::card::{
    Ability, ReplacementAbility, ReplacementEvent, TriggerCondition, TriggeredAbility,
};
use mtg_core::engine::query::EvalCtx;
use mtg_core::engine::{cast, combat, replacement, resolve, sba, triggers, turn, Agent};
use mtg_core::event::{Defender, GameEvent, Step};
use mtg_core::ids::{ObjectId, PlayerId};
use mtg_core::ir::{Cmp, Condition, Effect, Filter, ObjRef, PlayerRef, Selector, TokenSpec, Value};
use mtg_core::mana::{Color, ManaSymbol};
use mtg_core::types::{CardType, CounterKind, TypeLine};
use mtg_core::zone::ZoneId;

const P0: PlayerId = PlayerId::P0;
const P1: PlayerId = PlayerId::P1;

// ---------------------------------------------------------------------------
// Peças reutilizadas
// ---------------------------------------------------------------------------

/// `Ability::Replacement` de "entra virado" — o mesmo IR que
/// `mtg-import::compile` e `mtg-oracle` emitem para "~ enters tapped".
fn enters_tapped() -> Ability {
    Ability::Replacement(ReplacementAbility {
        event: ReplacementEvent::EntersTapped,
        replacement: Effect::Nothing,
        text: "entra virado".to_string(),
    })
}

/// `Ability::Replacement` de "entra com N marcadores".
fn enters_with_counters(kind: CounterKind, n: i32) -> Ability {
    Ability::Replacement(ReplacementAbility {
        event: ReplacementEvent::EntersWithCounters(kind, Value::Const(n)),
        replacement: Effect::Nothing,
        text: format!("entra com {n} marcador(es)"),
    })
}

fn tapped_land(name: &str) -> mtg_core::card::CardDef {
    let mut def = land_def(name, ManaSymbol::Colored(Color::White));
    def.abilities.push(enters_tapped());
    def
}

fn tapped_creature(name: &str) -> mtg_core::card::CardDef {
    let mut def = creature_def(name, 2, 2);
    def.abilities.push(enters_tapped());
    def
}

fn counter_creature(name: &str, n: i32) -> mtg_core::card::CardDef {
    let mut def = creature_def(name, 2, 2);
    def.abilities
        .push(enters_with_counters(CounterKind::PlusOnePlusOne, n));
    def
}

/// Permanente-sentinela: fica no campo só para provar que um gatilho **não**
/// disparou. Sem ele, "nenhum gatilho pendente" seria verdade por não haver
/// gatilho nenhum montado.
fn watcher(name: &str, trigger: TriggerCondition) -> mtg_core::card::CardDef {
    let mut def = enchantment_def(name);
    def.abilities.push(Ability::Triggered(TriggeredAbility {
        trigger,
        intervening_if: Condition::Always,
        targets: Vec::new(),
        effect: Effect::GainLife {
            amount: Value::c(1),
            player: PlayerRef::You,
        },
        optional: false,
        once_per_turn: false,
        triggers_from_graveyard: false,
        text: "sentinela de teste".to_string(),
    }));
    def
}

fn counters_on(game: &mtg_core::engine::Game, obj: ObjectId, kind: &CounterKind) -> i32 {
    match game.state.object(obj) {
        Some(o) => o.counter(kind),
        None => panic!("{obj} não existe: sem marcadores a ler"),
    }
}

fn queue_has_tapped(game: &mtg_core::engine::Game, obj: ObjectId) -> bool {
    game.state
        .event_queue
        .iter()
        .any(|e| matches!(e, GameEvent::Tapped { object } if *object == obj))
}

fn queue_has_counters_added(game: &mtg_core::engine::Game, obj: ObjectId) -> bool {
    game.state
        .event_queue
        .iter()
        .any(|e| matches!(e, GameEvent::CountersAdded { object, .. } if *object == obj))
}

// ===========================================================================
// 1. O módulo existe e é o dono da decisão
// ===========================================================================

/// CR 614.1 — `engine/replacement.rs` existe, está declarado em `engine/mod.rs`
/// e devolve o evento **já substituído**, que é o contrato que os testes
/// seguintes leem.
///
/// A chamada direta, fora de `move_object`, é de propósito: mostra que quem
/// decide é o módulo e não a mudança de zona. Repetir a chamada em cima de um
/// permanente que já entrou virado é inofensivo porque `EntersTapped` substitui
/// um booleano; a garantia geral de "uma vez só" é o teste do item 7.
#[test]
fn modulo_de_substituicao_devolve_o_evento_ja_substituido() {
    let mut setup = Setup::empty();
    let land = setup.add_card(tapped_land("Cova Tranquila"));
    setup.fill(P0, land, 4);
    setup.fill(P1, land, 4);

    let mut game = setup.build_passing();
    let id = put_on_battlefield(&mut game, "Cova Tranquila", P0);

    let event: replacement::EntersBattlefield = replacement::entering_battlefield(&mut game, id, false);
    assert_eq!(event.object, id, "o evento descreve o objeto que entra");
    assert!(event.tapped, "CR 614: a substituição marcou a entrada como virada");
    assert!(!event.is_unmodified(), "alguma substituição se aplicou");
    assert!(
        event.counters.is_empty(),
        "nenhuma substituição de marcador nesta carta"
    );
    assert_eq!(
        event.counters_of(&CounterKind::PlusOnePlusOne),
        0,
        "sem marcadores +1/+1 no evento"
    );
}

// ===========================================================================
// 2. Entra virada por qualquer caminho de entrada
// ===========================================================================

/// CR 614.1c — a substituição roda em `turn::move_object_inner`, que é o único
/// escritor de zona do motor. Consequência: os quatro caminhos de entrada
/// (resolução da pilha, jogar terreno, criação de ficha e retorno do cemitério)
/// entram virados sem que nenhum deles saiba que substituição existe.
#[test]
fn entra_virado_pelos_quatro_caminhos_de_entrada() {
    let mut setup = Setup::empty();
    let land = setup.add_card(tapped_land("Cova Tranquila"));
    let creature = setup.add_card(tapped_creature("Sentinela Adormecida"));
    let spirit = setup.add_card(tapped_creature("Espírito Virado"));
    setup.deck_both(&[land, creature, spirit]);
    setup.fill(P0, land, 6);
    setup.fill(P0, creature, 6);
    setup.fill(P0, spirit, 6);
    setup.fill(P1, land, 6);

    let mut game = setup.build_passing();
    goto_step(&mut game, Step::PrecombatMain);

    // (a) Resolução da pilha: a mágica de permanente vira permanente.
    let from_stack = cast_onto_stack(&mut game, "Sentinela Adormecida", P0, Vec::new());
    resolve_stack(&mut game);
    assert!(on_battlefield(&game, from_stack), "a criatura resolveu no campo");
    assert!(
        is_tapped(&game, from_stack),
        "CR 614: permanente que resolve da pilha entra virado"
    );

    // (b) Jogar terreno.
    let in_hand = put_in_hand(&mut game, "Cova Tranquila", P0);
    if let Err(e) = cast::execute(&mut game, P0, Action::PlayLand { object: in_hand, face: 0 }) {
        panic!("jogar o terreno tinha de ser legal: {e}");
    }
    assert!(
        is_tapped(&game, in_hand),
        "CR 614: terreno jogado da mão entra virado"
    );

    // (c) Ficha. `create_token` a faz entrar por `move_object`, e o nome da
    // ficha casa com uma carta do catálogo, então ela herda a substituição.
    let before: Vec<ObjectId> = battlefield(&game);
    let spec = TokenSpec {
        name: "Espírito Virado".to_string(),
        type_line: TypeLine {
            supertypes: Vec::new(),
            types: vec![CardType::Creature],
            subtypes: vec!["Spirit".to_string()],
        },
        colors: vec![Color::White],
        power: 2,
        toughness: 2,
        keywords: Vec::new(),
        abilities: Vec::new(),
        art_key: None,
    };
    let mut ctx = EvalCtx::for_source(from_stack, P0);
    resolve::resolve_effect(
        &mut game,
        &Effect::CreateToken {
            spec,
            count: Value::c(1),
            controller: PlayerRef::You,
        },
        &mut ctx,
    );
    let Some(token) = battlefield(&game).into_iter().find(|id| !before.contains(id)) else {
        panic!("a ficha não entrou no campo");
    };
    assert!(
        game.state.object(token).is_some_and(|o| o.is_token),
        "o objeto novo é a ficha"
    );
    assert!(is_tapped(&game, token), "CR 614: a ficha entra virada");

    // (d) Retorno do cemitério.
    let from_graveyard = put_in_graveyard(&mut game, "Sentinela Adormecida", P0);
    assert!(!is_tapped(&game, from_graveyard), "no cemitério nada é virado");
    turn::move_object(&mut game, from_graveyard, ZoneId::BATTLEFIELD);
    assert!(
        is_tapped(&game, from_graveyard),
        "CR 614: quem volta do cemitério também entra virado"
    );

    assert_zone_bookkeeping(&game);
}

// ===========================================================================
// 3. Entra com marcadores
// ===========================================================================

/// CR 614 — `EntersWithCounters(kind, n)` põe os n marcadores na entrada, e a
/// camada 7d os lê na hora: um 2/2 que entra com dois +1/+1 é um 4/4 sem que
/// nada mais precise acontecer.
#[test]
fn entra_com_os_marcadores_ja_aplicados() {
    let mut setup = Setup::empty();
    let brute = setup.add_card(counter_creature("Bruto Crescido", 2));
    setup.fill(P0, brute, 6);
    setup.fill(P1, brute, 6);

    let mut game = setup.build_passing();
    let id = put_on_battlefield(&mut game, "Bruto Crescido", P0);

    assert_eq!(
        counters_on(&game, id, &CounterKind::PlusOnePlusOne),
        2,
        "CR 614: os dois marcadores já estão lá quando o permanente entra"
    );
    assert_eq!(
        pt(&game, id),
        (4, 4),
        "CR 613.4d camada 7d: 2/2 com dois +1/+1 é 4/4"
    );
}

// ===========================================================================
// 4. Ordem contra CR 400.7
// ===========================================================================

/// CR 400.7 — `reset_for_zone_change` limpa marcadores; CR 614 — a entrada já
/// traz os marcadores. As duas só convivem numa ordem: reset primeiro,
/// substituição depois. Este teste falha se alguém inverter, e a segunda metade
/// prova que o reset continua fazendo o trabalho dele.
#[test]
fn marcadores_de_entrada_sobrevivem_ao_reset_de_mudanca_de_zona() {
    let mut setup = Setup::empty();
    let brute = setup.add_card(counter_creature("Bruto Crescido", 3));
    setup.fill(P0, brute, 6);
    setup.fill(P1, brute, 6);

    let mut game = setup.build_passing();
    let id = put_on_battlefield(&mut game, "Bruto Crescido", P0);
    assert_eq!(
        counters_on(&game, id, &CounterKind::PlusOnePlusOne),
        3,
        "a substituição roda depois do reset, senão o reset apagaria isto"
    );

    // Marcador extra posto em jogo, para o reset ter o que apagar além dos três
    // da entrada.
    give_counters(&mut game, id, CounterKind::PlusOnePlusOne, 2);
    assert_eq!(counters_on(&game, id, &CounterKind::PlusOnePlusOne), 5);

    turn::move_object(&mut game, id, ZoneId::graveyard(P0));
    assert_eq!(
        counters_on(&game, id, &CounterKind::PlusOnePlusOne),
        0,
        "CR 400.7: fora do campo o objeto é novo e não guarda marcador"
    );

    // Volta ao campo: os três da entrada são reaplicados do zero, não os cinco
    // de antes — é objeto novo passando pela mesma substituição.
    turn::move_object(&mut game, id, ZoneId::BATTLEFIELD);
    assert_eq!(
        counters_on(&game, id, &CounterKind::PlusOnePlusOne),
        3,
        "CR 614: a entrada seguinte reaplica só o que a habilidade manda"
    );
    assert_zone_bookkeeping(&game);
}

// ===========================================================================
// 5. Entrar virado não é virar
// ===========================================================================

/// CR 614.1c — o evento original nunca acontece. O permanente entrou virado, e
/// não foi virado: `GameEvent::Tapped` não é emitido e nenhum
/// `TriggerCondition::Taps` dispara.
#[test]
fn entrada_virada_nao_emite_evento_de_virar_nem_dispara_gatilho() {
    let mut setup = Setup::empty();
    let land = setup.add_card(tapped_land("Cova Tranquila"));
    let sentinel = setup.add_card(watcher(
        "Olho que Vigia",
        TriggerCondition::Taps(Selector::battlefield(Filter::Any)),
    ));
    setup.deck_both(&[land, sentinel]);
    setup.fill(P0, land, 6);
    setup.fill(P0, sentinel, 2);
    setup.fill(P1, land, 6);

    let mut game = setup.build_passing();
    put_on_battlefield(&mut game, "Olho que Vigia", P0);
    clear_pending_events(&mut game);

    let id = put_on_battlefield(&mut game, "Cova Tranquila", P0);
    assert!(is_tapped(&game, id), "o terreno está virado no campo");
    assert!(
        !queue_has_tapped(&game, id),
        "CR 614: entrar virado não emite GameEvent::Tapped"
    );

    triggers::collect(&mut game);
    assert!(
        game.state.pending_triggers.is_empty(),
        "CR 614: 'sempre que virar' não vê a entrada virada"
    );

    // Controle: a sentinela funciona. Sem isto, o teste acima passaria mesmo
    // com o casamento de gatilho quebrado.
    game.state.emit(GameEvent::Tapped { object: id });
    triggers::collect(&mut game);
    assert_eq!(
        game.state.pending_triggers.len(),
        1,
        "virar de verdade dispara a sentinela"
    );
}

// ===========================================================================
// 6. Entrar com marcadores não é receber marcadores
// ===========================================================================

/// CR 614 — mesma regra do item 5 do outro lado: `GameEvent::CountersAdded` não
/// é emitido na entrada, então `TriggerCondition::CounterAdded`
/// (`triggers.rs:399`) não dispara.
///
/// Nenhum teste anterior dependia deste evento na entrada: até esta rodada
/// nenhuma carta do catálogo usava `enters_with_counters` (`cards/lands.lua` só
/// usa `enters_tapped`), então não há comportamento antigo a documentar como
/// perdido.
#[test]
fn entrada_com_marcadores_nao_emite_evento_de_marcador_nem_dispara_gatilho() {
    let mut setup = Setup::empty();
    let brute = setup.add_card(counter_creature("Bruto Crescido", 2));
    let sentinel = setup.add_card(watcher(
        "Contador de Pedras",
        TriggerCondition::CounterAdded(
            Selector::battlefield(Filter::Any),
            CounterKind::PlusOnePlusOne,
        ),
    ));
    setup.deck_both(&[brute, sentinel]);
    setup.fill(P0, brute, 6);
    setup.fill(P0, sentinel, 2);
    setup.fill(P1, brute, 6);

    let mut game = setup.build_passing();
    put_on_battlefield(&mut game, "Contador de Pedras", P0);
    clear_pending_events(&mut game);

    let id = put_on_battlefield(&mut game, "Bruto Crescido", P0);
    assert_eq!(counters_on(&game, id, &CounterKind::PlusOnePlusOne), 2);
    assert!(
        !queue_has_counters_added(&game, id),
        "CR 614: entrar com marcadores não emite GameEvent::CountersAdded"
    );

    triggers::collect(&mut game);
    assert!(
        game.state.pending_triggers.is_empty(),
        "CR 614: 'sempre que receber marcador' não vê a entrada"
    );

    // Controle: a sentinela funciona.
    game.state.emit(GameEvent::CountersAdded {
        object: id,
        kind: CounterKind::PlusOnePlusOne,
        amount: 1,
    });
    triggers::collect(&mut game);
    assert_eq!(
        game.state.pending_triggers.len(),
        1,
        "receber marcador de verdade dispara a sentinela"
    );
}

// ===========================================================================
// 7. CR 614.5 — a mesma habilidade não se aplica duas vezes
// ===========================================================================

/// CR 614.5 — uma habilidade de substituição se aplica no máximo uma vez ao
/// mesmo evento. O laço de CR 616 reavalia os candidatos a cada volta, então é
/// o registro de "já aplicada" que segura o motor: sem ele, `EntersWithCounters`
/// entraria em laço e a criatura acumularia marcadores até o teto.
///
/// Duas habilidades **iguais** impressas na mesma carta continuam sendo duas
/// habilidades, e cada uma se aplica a sua vez — é a segunda metade do teste, e
/// é ela que impede a implementação preguiçosa de "só uma substituição por
/// evento" de passar.
#[test]
fn cr614_5_mesma_habilidade_nao_substitui_o_mesmo_evento_duas_vezes() {
    let mut setup = Setup::empty();
    let single = setup.add_card(counter_creature("Bruto de Um", 1));

    let mut twice = creature_def("Bruto de Dois Textos", 2, 2);
    twice
        .abilities
        .push(enters_with_counters(CounterKind::PlusOnePlusOne, 1));
    twice
        .abilities
        .push(enters_with_counters(CounterKind::PlusOnePlusOne, 1));
    let twice = setup.add_card(twice);

    setup.deck_both(&[single, twice]);
    setup.fill(P0, single, 4);
    setup.fill(P0, twice, 4);
    setup.fill(P1, single, 4);

    let mut game = setup.build_passing();

    let one = put_on_battlefield(&mut game, "Bruto de Um", P0);
    assert_eq!(
        counters_on(&game, one, &CounterKind::PlusOnePlusOne),
        1,
        "CR 614.5: uma habilidade, um marcador — a substituição não se repete"
    );

    let two = put_on_battlefield(&mut game, "Bruto de Dois Textos", P0);
    assert_eq!(
        counters_on(&game, two, &CounterKind::PlusOnePlusOne),
        2,
        "duas habilidades distintas se aplicam uma vez cada"
    );
    assert_eq!(pt(&game, two), (4, 4));
}

// ===========================================================================
// 8. CR 616 — mais de uma substituição no mesmo evento
// ===========================================================================

/// CR 616.1 — com mais de uma substituição aplicável, quem escolhe a ordem é o
/// jogador afetado; na entrada no campo, o controlador do permanente.
///
/// O motor escolhe por regra fixa (ordem de impressão na carta) em vez de
/// perguntar, porque as duas substituições de entrada mexem em campos
/// disjuntos do evento — `tapped` e `counters` — e nenhuma ordem muda o
/// resultado. Este teste é a prova disso: as duas ordens de impressão dão o
/// mesmo permanente.
#[test]
fn cr616_ordem_das_substituicoes_nao_muda_o_resultado_da_entrada() {
    fn build(tapped_first: bool) -> (mtg_core::engine::Game, ObjectId) {
        let mut setup = Setup::empty();
        let mut def = creature_def("Gigante Acorrentado", 3, 3);
        if tapped_first {
            def.abilities.push(enters_tapped());
            def.abilities
                .push(enters_with_counters(CounterKind::PlusOnePlusOne, 2));
        } else {
            def.abilities
                .push(enters_with_counters(CounterKind::PlusOnePlusOne, 2));
            def.abilities.push(enters_tapped());
        }
        let giant = setup.add_card(def);
        setup.fill(P0, giant, 4);
        setup.fill(P1, giant, 4);

        let mut game = setup.build_passing();
        let id = put_on_battlefield(&mut game, "Gigante Acorrentado", P0);
        (game, id)
    }

    for tapped_first in [true, false] {
        let (game, id) = build(tapped_first);
        assert!(
            is_tapped(&game, id),
            "CR 616 (virado primeiro = {tapped_first}): entra virado"
        );
        assert_eq!(
            counters_on(&game, id, &CounterKind::PlusOnePlusOne),
            2,
            "CR 616 (virado primeiro = {tapped_first}): entra com dois marcadores"
        );
        assert_eq!(pt(&game, id), (5, 5));
    }
}

/// CR 616 + requisito de determinismo do crate — a ordem escolhida não passa
/// pelo `rng`, então sementes diferentes produzem exatamente a mesma entrada.
/// Se algum dia a escolha virar `game.ask`, este teste é o que avisa que ela
/// passou a depender do agente.
#[test]
fn cr616_escolha_de_ordem_nao_depende_da_semente() {
    fn entry_with_seed(seed: u64) -> (bool, i32) {
        let mut setup = Setup::empty();
        let mut def = creature_def("Gigante Acorrentado", 3, 3);
        def.abilities.push(enters_tapped());
        def.abilities
            .push(enters_with_counters(CounterKind::PlusOnePlusOne, 2));
        let giant = setup.add_card(def);
        setup.fill(P0, giant, 4);
        setup.fill(P1, giant, 4);
        setup.seed = seed;

        let mut game = setup.build_passing();
        let id = put_on_battlefield(&mut game, "Gigante Acorrentado", P0);
        (
            is_tapped(&game, id),
            counters_on(&game, id, &CounterKind::PlusOnePlusOne),
        )
    }

    let baseline = entry_with_seed(1);
    assert_eq!(baseline, (true, 2), "a entrada substituída é a esperada");
    for seed in [2u64, 99, 123_456] {
        assert_eq!(
            entry_with_seed(seed),
            baseline,
            "semente {seed} mudou o resultado de CR 616"
        );
    }
}

// ===========================================================================
// Não-regressão: carta sem substituição entra como sempre entrou
// ===========================================================================

/// O caminho comum não pode ter mudado: permanente sem `Ability::Replacement`
/// entra desvirado, sem marcador, e continua emitindo os eventos de entrada.
#[test]
fn permanente_sem_substituicao_entra_como_antes() {
    let mut setup = Setup::empty();
    let bear = setup.add_card(creature_def("Urso de Teste", 2, 2));
    setup.fill(P0, bear, 6);
    setup.fill(P1, bear, 6);

    let mut game = setup.build_passing();
    clear_pending_events(&mut game);
    let id = put_on_battlefield(&mut game, "Urso de Teste", P0);

    assert!(!is_tapped(&game, id), "sem substituição, entra desvirado");
    assert_eq!(counters_on(&game, id, &CounterKind::PlusOnePlusOne), 0);
    assert_eq!(pt(&game, id), (2, 2));
    assert!(
        game.state.event_queue.iter().any(|e| matches!(
            e,
            GameEvent::EnteredBattlefield { object, .. } if *object == id
        )),
        "a entrada continua sendo anunciada"
    );
    assert_eq!(zone_of(&game, id), ZoneId::BATTLEFIELD);
    let _ = P1;
}

// ===========================================================================
// 9. CR 614.12 — a substituição lê o controlador **da entrada**
// ===========================================================================

/// CR 614.12 — "o controlador do objeto ao entrar" é quem decide a quantidade
/// de uma substituição de entrada. Reanimar carta do cemitério alheio é o caso
/// em que esse controlador difere do dono: no cemitério o dono controla
/// (CR 108.4), no campo controla quem reanimou (CR 110.2).
///
/// A ordem exigida por isso é "controlador antes de `move_object`", não depois:
/// `move_object` já roda a substituição e já emite `EnteredBattlefield`. Com a
/// ordem invertida a fórmula conta o campo do dono da carta, e o evento de
/// entrada anuncia o jogador errado — as duas metades deste teste.
#[test]
fn cr614_12_marcadores_de_entrada_contam_o_campo_de_quem_reanima() {
    let mut setup = Setup::empty();
    let bear = setup.add_card(creature_def("Urso de Teste", 2, 2));

    let mut horror = creature_def("Horror Reanimado", 1, 1);
    horror
        .abilities
        .push(Ability::Replacement(ReplacementAbility {
            event: ReplacementEvent::EntersWithCounters(
                CounterKind::PlusOnePlusOne,
                Value::Count(Selector::creatures().yours()),
            ),
            replacement: Effect::Nothing,
            text: "entra com um +1/+1 para cada criatura que você controla".to_string(),
        }));
    let horror = setup.add_card(horror);

    setup.deck_both(&[bear, horror]);
    setup.fill(P0, bear, 8);
    setup.fill(P1, horror, 4);
    setup.fill(P1, bear, 4);

    let mut game = setup.build_passing();

    // P0 controla três ursos; P1 não controla criatura nenhuma. Assim os dois
    // resultados possíveis são inconfundíveis: 4 pelo campo de P0 (três ursos
    // mais o próprio horror), 1 pelo campo de P1 (só o horror).
    let anchor = put_on_battlefield(&mut game, "Urso de Teste", P0);
    put_on_battlefield(&mut game, "Urso de Teste", P0);
    put_on_battlefield(&mut game, "Urso de Teste", P0);

    let corpse = put_in_graveyard(&mut game, "Horror Reanimado", P1);
    assert_eq!(
        game.state.object(corpse).map(|o| o.owner),
        Some(P1),
        "a carta reanimada é de P1"
    );
    assert_eq!(
        game.state.object(corpse).map(|o| o.controller),
        Some(P1),
        "CR 108.4: no cemitério quem controla é o dono"
    );
    clear_pending_events(&mut game);

    // P0 reanima a criatura de P1.
    let mut ctx = eval_ctx(anchor, P0, vec![TargetChoice::Object(corpse)]);
    resolve::resolve_effect(
        &mut game,
        &Effect::ReturnFromGraveyardToBattlefield { target: ObjRef::Target(0) },
        &mut ctx,
    );

    assert!(on_battlefield(&game, corpse), "a criatura voltou ao campo");
    assert_eq!(
        game.state.object(corpse).map(|o| o.controller),
        Some(P0),
        "CR 110.2: quem reanima controla"
    );
    assert_eq!(
        counters_on(&game, corpse, &CounterKind::PlusOnePlusOne),
        4,
        "CR 614.12: a fórmula conta o campo de quem reanima (3 ursos + ele mesmo)"
    );
    assert_eq!(
        pt(&game, corpse),
        (5, 5),
        "camada 7d sobre o 1/1 com quatro +1/+1"
    );
    assert!(
        game.state.event_queue.iter().any(|e| matches!(
            e,
            GameEvent::EnteredBattlefield { object, controller }
                if *object == corpse && *controller == P0
        )),
        "CR 603.2: a entrada é anunciada sob o controlador final, não sob o dono"
    );
    assert_zone_bookkeeping(&game);
}

// ===========================================================================
// 10. O efeito acompanhante da substituição
// ===========================================================================

/// Carta cuja `ReplacementAbility` traz `replacement != Effect::Nothing`. O IR
/// sempre permitiu, e o DSL de Lua escreve tabela crua, então isto é escrevível
/// hoje — o motor descartava com um `push_log`.
fn entry_with_extra(name: &str, extra: Effect) -> mtg_core::card::CardDef {
    let mut def = enchantment_def(name);
    def.abilities
        .push(Ability::Replacement(ReplacementAbility {
            event: ReplacementEvent::EntersTapped,
            replacement: extra,
            text: "entra virado, com efeito acompanhante".to_string(),
        }));
    def
}

/// CR 614 — nos eventos de entrada a variante de `ReplacementEvent` já descreve
/// a substituição inteira, então o campo `replacement` é efeito
/// **acompanhante**: a entrada acontece e ele acontece junto. Descartá-lo comia
/// metade do texto da carta em silêncio.
#[test]
fn efeito_acompanhante_da_substituicao_de_entrada_e_executado() {
    let mut setup = Setup::empty();
    let altar = setup.add_card(entry_with_extra(
        "Altar do Sacrifício",
        Effect::GainLife {
            amount: Value::c(3),
            player: PlayerRef::You,
        },
    ));
    setup.fill(P0, altar, 6);
    setup.fill(P1, altar, 6);

    let mut game = setup.build_passing();
    let before = life(&game, P0);
    let opponent_before = life(&game, P1);

    let id = put_on_battlefield(&mut game, "Altar do Sacrifício", P0);

    assert!(is_tapped(&game, id), "a substituição do evento continua valendo");
    assert_eq!(
        life(&game, P0),
        before + 3,
        "CR 614: o efeito acompanhante da substituição roda"
    );
    assert_eq!(
        life(&game, P1),
        opponent_before,
        "'you' é o controlador do permanente que entra"
    );
    assert_zone_bookkeeping(&game);
}

/// A razão pela qual o efeito acompanhante não pode rodar dentro de
/// `apply_one`: ele pode mover o próprio permanente que está entrando, e ali a
/// mudança de zona está pela metade — objeto já na lista da zona, eventos ainda
/// por emitir. Rodando no fim de `move_object_inner`, o que ele move é um
/// objeto consistente.
///
/// O teste prende as duas coisas: a contabilidade de zona fica íntegra, e o
/// evento de entrada é emitido **antes** do exílio, na ordem em que o jogo de
/// fato aconteceu.
#[test]
fn efeito_acompanhante_que_move_o_proprio_permanente_nao_quebra_a_mudanca_de_zona() {
    let mut setup = Setup::empty();
    let trap = setup.add_card(entry_with_extra(
        "Armadilha Efêmera",
        Effect::Exile {
            target: ObjRef::SelfObject,
            until_source_leaves: false,
        },
    ));
    setup.fill(P0, trap, 6);
    setup.fill(P1, trap, 6);

    let mut game = setup.build_passing();
    clear_pending_events(&mut game);
    let id = put_on_battlefield(&mut game, "Armadilha Efêmera", P0);

    assert_eq!(
        zone_of(&game, id),
        ZoneId::EXILE,
        "o efeito acompanhante exilou o permanente que acabara de entrar"
    );
    assert_zone_bookkeeping(&game);

    let queue = &game.state.event_queue;
    let entered = queue.iter().position(|e| {
        matches!(e, GameEvent::EnteredBattlefield { object, .. } if *object == id)
    });
    let left = queue
        .iter()
        .position(|e| matches!(e, GameEvent::LeftBattlefield { object, .. } if *object == id));
    let exiled = queue
        .iter()
        .position(|e| matches!(e, GameEvent::Exiled { object } if *object == id));
    let (Some(entered), Some(left), Some(exiled)) = (entered, left, exiled) else {
        panic!("faltou evento: entrou={entered:?} saiu={left:?} exilou={exiled:?}");
    };
    assert!(
        entered < left && left <= exiled,
        "a entrada foi anunciada antes da saída: entrou={entered}, saiu={left}, exilou={exiled}"
    );
}

/// Nada na regra garante que a cadeia de efeitos de entrada termine: o efeito
/// acompanhante pode pôr em jogo uma cópia da própria carta, e cada cópia
/// repete a substituição. Sem teto isso recorre em `move_object` até estourar a
/// pilha nativa — travar a partida é pior que parar a cadeia e registrar.
///
/// O teto é `MAX_ENTRY_EFFECT_DEPTH` (8), então o permanente original produz
/// exatamente oito fichas e a cadeia para.
#[test]
fn cadeia_de_efeitos_de_entrada_tem_teto_e_nao_estoura_a_pilha() {
    let name = "Enxame que se Multiplica";
    let spec = TokenSpec {
        name: name.to_string(),
        type_line: TypeLine {
            supertypes: Vec::new(),
            types: vec![CardType::Creature],
            subtypes: vec!["Insect".to_string()],
        },
        colors: vec![Color::Green],
        power: 1,
        toughness: 1,
        keywords: Vec::new(),
        abilities: Vec::new(),
        art_key: None,
    };

    let mut setup = Setup::empty();
    let mut def = creature_def(name, 1, 1);
    def.abilities
        .push(Ability::Replacement(ReplacementAbility {
            event: ReplacementEvent::EntersTapped,
            replacement: Effect::CreateToken {
                spec,
                count: Value::c(1),
                controller: PlayerRef::You,
            },
            text: "entra virado e cria uma cópia de si".to_string(),
        }));
    let swarm = setup.add_card(def);
    setup.fill(P0, swarm, 6);
    setup.fill(P1, swarm, 6);

    let mut game = setup.build_passing();
    let id = put_on_battlefield(&mut game, name, P0);

    let tokens = battlefield(&game)
        .into_iter()
        .filter(|o| game.state.object(*o).is_some_and(|s| s.is_token))
        .count();
    assert_eq!(tokens, 8, "a cadeia roda até o teto de profundidade e para");
    assert!(is_tapped(&game, id), "o original entrou virado");
    assert!(
        game.state
            .log
            .iter()
            .any(|e| e.text.contains("cadeia de efeitos de entrada muito profunda")),
        "a interrupção da cadeia fica registrada em vez de sumir"
    );
    assert_zone_bookkeeping(&game);
}

// ===========================================================================
// 8. Dano que seria causado (CR 614) — a fronteira entre combate e efeito
// ===========================================================================
//
// Esta seção existe por causa de um bug de forma, não de um bug de regra. Até a
// unificação, dano de combate e dano de efeito eram dois códigos com duas
// cópias da checagem de proteção; uma substituição ligada num deles valeria
// para metade do jogo e nenhum teste acusaria, porque cada metade continuava
// certa sozinha. Os testes daqui para baixo afirmam sempre a MESMA habilidade
// nos DOIS caminhos, na mesma partida, no mesmo permanente. É essa afirmação, e
// não a existência do funil, que impede a fronteira de divergir de novo.

/// "Todo o dano que seria causado a <protegido> é substituído por nada" — o IR
/// de `DamageWouldBeDealt` com `Effect::Nothing` no lugar do dano.
///
/// O seletor aponta para outra carta de propósito: `DamageWouldBeDealt` carrega
/// `Selector`, então efeito de terceiro é expressável e é o caso mais duro de
/// acertar (o de auto-substituição sairia de graça olhando só o alvo).
fn damage_shield(name: &str, protects: &str, instead: Effect) -> mtg_core::card::CardDef {
    let mut def = enchantment_def(name);
    def.abilities.push(Ability::Replacement(ReplacementAbility {
        event: ReplacementEvent::DamageWouldBeDealt(Selector::battlefield(Filter::HasName(
            protects.to_string(),
        ))),
        replacement: instead,
        text: format!("o dano que seria causado a {protects} é substituído"),
    }));
    def
}

const GUARDED: &str = "Bastião Vivo";
const RAIDER: &str = "Lanceiro Sem Fé";
const SHIELD: &str = "Véu Absoluto";

/// Cenário comum: um atacante 3/3 de P0, um bloqueador 1/6 de P1 e, opcional, o
/// encantamento de P1 que substitui o dano causado ao bloqueador.
///
/// O bloqueador tem poder 1 para que o dano de volta sirva de prova de vida: se
/// o atacante não levar 1, o passo de combate não rodou e a asserção de "o
/// escudo segurou" seria vácua.
fn shield_scenario(instead: Option<Effect>) -> (mtg_core::engine::Game, ObjectId, ObjectId) {
    let mut setup = Setup::empty();
    let raider = setup.add_card(creature_def(RAIDER, 3, 3));
    let guarded = setup.add_card(creature_def(GUARDED, 1, 6));
    setup.fill(P0, raider, 6);
    setup.fill(P1, guarded, 6);
    if let Some(instead) = instead.clone() {
        let shield = setup.add_card(damage_shield(SHIELD, GUARDED, instead));
        setup.fill(P1, shield, 2);
    } else {
        // P1 precisa de deck com as duas cartas nos dois casos, senão os dois
        // cenários não seriam comparáveis. Sem escudo, só o bloqueador.
        setup.fill(P1, guarded, 2);
    }

    let mut game = setup.build_passing();
    let raider = put_ready(&mut game, RAIDER, P0);
    let guarded = put_ready(&mut game, GUARDED, P1);
    if instead.is_some() {
        put_on_battlefield(&mut game, SHIELD, P1);
    }
    clear_pending_events(&mut game);
    goto_step(&mut game, Step::DeclareAttackers);
    (game, guarded, raider)
}

/// Causa dano pelo caminho de efeito: uma mágica que causa N de dano ao alvo.
fn zap(game: &mut mtg_core::engine::Game, source: ObjectId, target: ObjectId, n: i32) {
    let effect = Effect::DealDamage {
        amount: Value::c(n),
        target: ObjRef::Target(0),
    };
    let mut ctx = eval_ctx(source, P0, vec![TargetChoice::Object(target)]);
    resolve::resolve_effect(game, &effect, &mut ctx);
}

/// Causa dano pelo caminho de combate: ataque, bloqueio e passo de dano.
fn clash(game: &mut mtg_core::engine::Game, attacker: ObjectId, blocker: ObjectId) {
    combat::declare_attackers(game, &[(attacker, Defender::Player(P1))]);
    combat::declare_blockers(game, &[(blocker, attacker)]);
    combat::combat_damage_step(game, false);
}

/// **O teste desta etapa.** CR 614.1 — a substituição observa o evento de dano,
/// não a origem dele. A mesma `Ability::Replacement`, no mesmo permanente, na
/// mesma partida, tem de valer para o dano de uma mágica e para o dano de
/// combate; se valer só num, os dois caminhos de dano voltaram a divergir.
#[test]
fn substituicao_de_dano_vale_igual_em_combate_e_fora_de_combate() {
    let (mut game, guarded, raider) = shield_scenario(Some(Effect::Nothing));

    zap(&mut game, raider, guarded, 3);
    assert_eq!(
        damage(&game, guarded),
        0,
        "CR 614 — o dano de mágica foi substituído por nada"
    );

    clash(&mut game, raider, guarded);
    assert_eq!(
        damage(&game, guarded),
        0,
        "a MESMA habilidade tem de valer para o dano de combate"
    );
    assert_eq!(
        damage(&game, raider),
        1,
        "o passo de combate rodou de verdade: o bloqueador revidou"
    );
    assert_zone_bookkeeping(&game);
}

/// Contraprova do anterior: sem o encantamento, o mesmo dano acontece pelos
/// mesmos dois caminhos. Sem isto, um funil que engolisse todo dano faria o
/// teste de cima passar.
#[test]
fn sem_a_substituicao_o_mesmo_dano_acontece_nos_dois_caminhos() {
    let (mut game, guarded, raider) = shield_scenario(None);

    zap(&mut game, raider, guarded, 3);
    assert_eq!(damage(&game, guarded), 3, "sem escudo o dano de mágica marca");

    clash(&mut game, raider, guarded);
    assert_eq!(
        damage(&game, guarded),
        6,
        "CR 120.3 — o dano de combate soma ao que já estava marcado"
    );
    assert_eq!(damage(&game, raider), 1);
}

/// CR 614 × CR 615 — substituir não é prevenir. Prevenir tira o dano e não põe
/// nada no lugar; substituir troca o evento por outro, e o outro acontece.
/// Com `replacement` diferente de `Effect::Nothing` as duas coisas têm de ser
/// observáveis: dano nenhum **e** o efeito rodando — nos dois caminhos.
#[test]
fn substituicao_de_dano_troca_o_evento_pelo_efeito_declarado() {
    let gain = Effect::GainLife {
        amount: Value::c(2),
        player: PlayerRef::You,
    };
    let (mut game, guarded, raider) = shield_scenario(Some(gain));
    let before = life(&game, P1);

    zap(&mut game, raider, guarded, 3);
    assert_eq!(damage(&game, guarded), 0, "o dano de mágica não aconteceu");
    assert_eq!(
        life(&game, P1),
        before + 2,
        "o efeito que entrou no lugar do dano rodou (CR 614.1)"
    );

    clash(&mut game, raider, guarded);
    assert_eq!(damage(&game, guarded), 0, "nem o de combate");
    assert_eq!(
        life(&game, P1),
        before + 4,
        "o mesmo efeito entrou no lugar do dano de combate"
    );
}

/// Limite conhecido do IR, fixado em teste para não virar surpresa: o alvo
/// protegido é descrito por `Selector`, e `Selector` seleciona objetos. Dano a
/// **jogador** não é alcançado por `DamageWouldBeDealt` — cobri-lo pede um
/// `PlayerRef` ao lado do seletor, o que é mudança de IR e dos dois
/// compiladores, não do motor.
///
/// O teste não celebra a limitação: ele impede que alguém a "resolva" aplicando
/// um seletor de objetos a um jogador, que aplicaria o escudo ao alvo errado.
#[test]
fn substituicao_de_dano_a_jogador_esta_fora_do_alcance_do_ir_de_hoje() {
    let (mut game, _guarded, raider) = shield_scenario(Some(Effect::Nothing));
    let before = life(&game, P1);

    let effect = Effect::DealDamageToPlayer {
        amount: Value::c(3),
        player: PlayerRef::Opponents,
    };
    let mut ctx = eval_ctx(raider, P0, Vec::new());
    resolve::resolve_effect(&mut game, &effect, &mut ctx);

    assert_eq!(
        life(&game, P1),
        before - 3,
        "o escudo descreve objetos; dano a jogador passa por ele"
    );
}

/// CR 614.5 garante que a **mesma** habilidade não se aplique duas vezes ao
/// **mesmo** evento, e é só isso que ela garante. Uma substituição cujo efeito
/// causa dano gera um evento **novo** a cada volta, com registro de aplicação
/// novo, e escapa da garantia: sem teto isso recorre em `resolve_effect` até
/// estourar a pilha nativa.
///
/// `MAX_DAMAGE_EFFECT_DEPTH` (8) para a cadeia e registra. Nenhum dano chega a
/// ser marcado, porque cada volta substituiu o dano da anterior.
#[test]
fn cadeia_de_substituicao_de_dano_tem_teto_e_nao_estoura_a_pilha() {
    let recursive = Effect::DealDamage {
        amount: Value::c(1),
        target: ObjRef::All(Selector::battlefield(Filter::HasName(GUARDED.to_string()))),
    };
    let (mut game, guarded, raider) = shield_scenario(Some(recursive));

    zap(&mut game, raider, guarded, 3);

    assert_eq!(
        damage(&game, guarded),
        0,
        "cada volta substituiu o dano da anterior: nada é marcado"
    );
    assert!(
        game.state
            .log
            .iter()
            .any(|e| e.text.contains("cadeia de substituição de dano muito profunda")),
        "a interrupção da cadeia fica registrada em vez de sumir"
    );
    assert_zone_bookkeeping(&game);
}

// ===========================================================================
// 11. Morte substituída (CR 614.1c) — o destino da mudança de zona
// ===========================================================================
//
// A seção existe pela mesma razão da anterior, um degrau acima: `WouldDieReplace`
// não muda uma flag do permanente, muda **para onde ele vai**, e é a única
// substituição do motor cujo efeito é observável pela ausência de um evento que
// meio jogo escuta. Se `GameEvent::Died` sair quando o permanente foi exilado,
// todo gatilho de morte da partida mente junto — por isso metade dos testes
// daqui é sobre o evento que não sai, sempre com um controle que o faz sair.

/// `Ability::Replacement` de "se <alvo> fosse morrer, exile em vez disso".
///
/// O seletor aponta para outra carta pelo nome, como em `damage_shield`: é o
/// caso duro (efeito de terceiro), e o de auto-substituição sairia de graça.
fn dies_to_exile(protects: &str, instead: Effect) -> Ability {
    Ability::Replacement(ReplacementAbility {
        event: ReplacementEvent::WouldDieReplace(Selector::battlefield(Filter::HasName(
            protects.to_string(),
        ))),
        replacement: instead,
        text: format!("se {protects} fosse morrer, exile em vez disso"),
    })
}

const DOOMED: &str = "Mártir Prometido";
const MORTAL: &str = "Recruta Comum";
const CRYPT: &str = "Cripta que Reclama";

/// Cenário comum das mortes: uma criatura protegida (`DOOMED`), uma sem
/// proteção nenhuma (`MORTAL`) e o encantamento de P0 que substitui a morte da
/// primeira. `MORTAL` é o controle vivo de todos os testes da seção: sem ele,
/// "foi para o exílio" passaria com um motor que exilasse tudo.
fn death_scenario(instead: Effect) -> (mtg_core::engine::Game, ObjectId, ObjectId) {
    let mut setup = Setup::empty();
    let doomed = setup.add_card(creature_def(DOOMED, 2, 2));
    let mortal = setup.add_card(creature_def(MORTAL, 2, 2));
    let mut crypt = enchantment_def(CRYPT);
    crypt.abilities.push(dies_to_exile(DOOMED, instead));
    let crypt = setup.add_card(crypt);

    setup.fill(P0, doomed, 4);
    setup.fill(P0, mortal, 4);
    setup.fill(P0, crypt, 2);
    setup.fill(P1, mortal, 6);

    let mut game = setup.build_passing();
    put_on_battlefield(&mut game, CRYPT, P0);
    let doomed = put_ready(&mut game, DOOMED, P0);
    let mortal = put_ready(&mut game, MORTAL, P0);
    clear_pending_events(&mut game);
    (game, doomed, mortal)
}

fn queue_has_died(game: &mtg_core::engine::Game, obj: ObjectId) -> bool {
    game.state
        .event_queue
        .iter()
        .any(|e| matches!(e, GameEvent::Died { object, .. } if *object == obj))
}

/// CR 614.1c — a substituição reescreve o **destino** da mudança de zona antes
/// de ela acontecer. O permanente protegido termina no exílio; o que não é
/// descrito pelo seletor termina no cemitério, pelo mesmo caminho e na mesma
/// partida.
#[test]
fn morte_substituida_exila_em_vez_de_ir_ao_cemiterio() {
    let (mut game, doomed, mortal) = death_scenario(Effect::Nothing);

    turn::move_object(&mut game, doomed, ZoneId::graveyard(P0));
    assert_eq!(
        zone_of(&game, doomed),
        ZoneId::EXILE,
        "CR 614.1c — o destino virou o exílio antes de a mudança acontecer"
    );
    assert!(
        !game.state.graveyard(P0).contains(doomed),
        "o cemitério não pode ficar com uma cópia fantasma"
    );

    turn::move_object(&mut game, mortal, ZoneId::graveyard(P0));
    assert_eq!(
        zone_of(&game, mortal),
        ZoneId::graveyard(P0),
        "quem o seletor não descreve morre normalmente"
    );
    assert_zone_bookkeeping(&game);
}

/// **O teste desta etapa.** CR 614.1 / CR 700.4 — o permanente exilado não
/// morreu, então `GameEvent::Died` não é emitido e nenhum
/// `TriggerCondition::Dies` dispara. É a diferença inteira entre substituição e
/// gatilho, e é o que quebraria em silêncio se `move_object_inner` decidisse
/// "morreu" pelo destino que lhe pediram em vez do destino substituído.
#[test]
fn morte_substituida_nao_emite_evento_de_morte_nem_dispara_gatilho() {
    let mut setup = Setup::empty();
    let doomed = setup.add_card(creature_def(DOOMED, 2, 2));
    let mortal = setup.add_card(creature_def(MORTAL, 2, 2));
    let mut crypt = enchantment_def(CRYPT);
    crypt.abilities.push(dies_to_exile(DOOMED, Effect::Nothing));
    let crypt = setup.add_card(crypt);
    let sentinel = setup.add_card(watcher(
        "Carpideira",
        TriggerCondition::Dies(Selector::creatures()),
    ));
    setup.fill(P0, doomed, 4);
    setup.fill(P0, mortal, 4);
    setup.fill(P0, crypt, 2);
    setup.fill(P0, sentinel, 2);
    setup.fill(P1, mortal, 6);

    let mut game = setup.build_passing();
    put_on_battlefield(&mut game, CRYPT, P0);
    put_on_battlefield(&mut game, "Carpideira", P0);
    let doomed = put_ready(&mut game, DOOMED, P0);
    let mortal = put_ready(&mut game, MORTAL, P0);
    clear_pending_events(&mut game);

    turn::move_object(&mut game, doomed, ZoneId::graveyard(P0));
    assert_eq!(zone_of(&game, doomed), ZoneId::EXILE);
    assert!(
        !queue_has_died(&game, doomed),
        "CR 700.4 — quem foi exilado não morreu: nada de GameEvent::Died"
    );
    triggers::collect(&mut game);
    assert!(
        game.state.pending_triggers.is_empty(),
        "CR 614.1 — 'sempre que uma criatura morrer' não vê a morte substituída"
    );

    // Controle: a sentinela funciona. Sem isto, o teste acima passaria com o
    // casamento de gatilho de morte inteiramente quebrado.
    turn::move_object(&mut game, mortal, ZoneId::graveyard(P0));
    assert!(
        queue_has_died(&game, mortal),
        "a morte não substituída emite GameEvent::Died"
    );
    triggers::collect(&mut game);
    assert_eq!(
        game.state.pending_triggers.len(),
        1,
        "morrer de verdade dispara a sentinela"
    );
    assert_zone_bookkeeping(&game);
}

/// CR 704.5g — a morte que a partida de verdade produz vem da SBA, não de uma
/// chamada de `move_object` escrita à mão. A substituição tem de valer ali
/// também, ou ela funciona só no teste.
#[test]
fn substituicao_de_morte_vale_na_morte_por_dano_letal() {
    let (mut game, doomed, mortal) = death_scenario(Effect::Nothing);

    set_damage(&mut game, doomed, 2);
    set_damage(&mut game, mortal, 2);
    sba::check_until_stable(&mut game);

    assert_eq!(
        zone_of(&game, doomed),
        ZoneId::EXILE,
        "CR 614.1c vale para a morte que a SBA aplica"
    );
    assert_eq!(
        zone_of(&game, mortal),
        ZoneId::graveyard(P0),
        "controle: o dano letal continua matando quem não está protegido"
    );
    assert_zone_bookkeeping(&game);
}

/// CR 700.4 — "morrer" é ir do **campo de batalha** para o **cemitério**, e só.
/// A substituição não pode encostar em mudança de zona que não seja isso, ou um
/// efeito de "exile em vez de morrer" passaria a exilar cartas descartadas da
/// mão e moídas da biblioteca.
#[test]
fn substituicao_de_morte_so_alcanca_a_morte() {
    let (mut game, doomed, _mortal) = death_scenario(Effect::Nothing);

    // Do campo para a mão: sai do campo, mas não morre.
    turn::move_object(&mut game, doomed, ZoneId::hand(P0));
    assert_eq!(
        zone_of(&game, doomed),
        ZoneId::hand(P0),
        "voltar para a mão não é morrer (CR 700.4)"
    );

    // Da biblioteca para o cemitério: vai ao cemitério, mas não vem do campo.
    let milled = take_from_library(&game, P0, card_id(&game, DOOMED));
    turn::move_object(&mut game, milled, ZoneId::graveyard(P0));
    assert_eq!(
        zone_of(&game, milled),
        ZoneId::graveyard(P0),
        "ser moído não é morrer (CR 700.4)"
    );
    assert_zone_bookkeeping(&game);
}

/// CR 701.15 × CR 614.1c — regeneração e substituição de morte **não** colidem,
/// e a razão é de ordem: regenerar troca a **destruição**, que acontece antes
/// de existir qualquer evento de mudança de zona. O permanente regenerado nunca
/// chega a morrer, então `WouldDieReplace` não tem evento a substituir e o
/// escudo não é gasto à toa.
///
/// O teste é do tipo que só falha quando alguém liga a substituição no lugar
/// errado — em `sba::put_in_graveyard`, por exemplo, em vez de na mudança de
/// zona: ali as duas disputariam a mesma morte e o escudo sumiria sem efeito.
#[test]
fn regeneracao_acontece_antes_da_substituicao_de_morte() {
    let (mut game, doomed, _mortal) = death_scenario(Effect::Nothing);
    match game.state.object_mut(doomed) {
        Some(obj) => obj.regeneration_shields = 1,
        None => panic!("{doomed} não existe: escudo não aplicado"),
    }

    set_damage(&mut game, doomed, 2);
    sba::check_until_stable(&mut game);

    assert!(
        on_battlefield(&game, doomed),
        "CR 701.15 — regenerado, o permanente nem sai do campo"
    );
    assert_ne!(
        zone_of(&game, doomed),
        ZoneId::EXILE,
        "a substituição de morte não pode roubar um evento que não existiu"
    );
    assert!(is_tapped(&game, doomed), "CR 701.15 — regenerar vira");
    assert_eq!(damage(&game, doomed), 0, "CR 701.15 — e limpa o dano");
    assert_eq!(
        game.state.object(doomed).map(|o| o.regeneration_shields),
        Some(0),
        "o escudo foi gasto uma vez só"
    );
    assert_zone_bookkeeping(&game);
}

/// CR 614.1c — a variante descreve o destino por completo, então `replacement`
/// é efeito **acompanhante**: o permanente é exilado **e** o efeito roda. É a
/// mesma família de `EntersTapped`, e o oposto de `DamageWouldBeDealt`.
#[test]
fn efeito_acompanhante_da_substituicao_de_morte_e_executado() {
    let gain = Effect::GainLife {
        amount: Value::c(3),
        player: PlayerRef::You,
    };
    let (mut game, doomed, mortal) = death_scenario(gain);
    let before = life(&game, P0);

    turn::move_object(&mut game, doomed, ZoneId::graveyard(P0));
    assert_eq!(zone_of(&game, doomed), ZoneId::EXILE, "o exílio aconteceu");
    assert_eq!(
        life(&game, P0),
        before + 3,
        "CR 614 — o acompanhante roda junto com a mudança de zona substituída"
    );

    turn::move_object(&mut game, mortal, ZoneId::graveyard(P0));
    assert_eq!(
        life(&game, P0),
        before + 3,
        "morte não descrita pelo seletor não roda o acompanhante"
    );
    assert_zone_bookkeeping(&game);
}

// ===========================================================================
// 12. CR 903.9 × CR 614.1c — duas substituições disputando o mesmo destino
// ===========================================================================

/// Agente que responde uma escolha fixa a todo `ConfirmOptional` e passa
/// prioridade no resto — é como CR 903.9 é exercitada nos dois sentidos.
fn confirming_agents(yes: bool) -> Vec<Box<dyn Agent>> {
    (0..2)
        .map(|_| -> Box<dyn Agent> {
            Box::new(ScriptedAgent::new("confirmador", move |request, legal| {
                match request {
                    Request::ConfirmOptional { .. } => Action::Confirm { yes },
                    _ => default_action(legal),
                }
            }))
        })
        .collect()
}

const GENERAL: &str = "General Assombrado";

/// Partida de Commander com o comandante de P0 em campo e o encantamento que
/// substitui a morte **dele**. As duas substituições de mudança de zona do
/// motor passam a disputar o mesmo evento.
fn commander_and_crypt(yes: bool) -> (mtg_core::engine::Game, ObjectId) {
    let mut setup = Setup::empty();
    let general = setup.add_card(legendary_creature_def(GENERAL, 3, 3));
    let filler = setup.add_card(creature_def(MORTAL, 1, 1));
    let mut crypt = enchantment_def(CRYPT);
    crypt.abilities.push(dies_to_exile(GENERAL, Effect::Nothing));
    let crypt = setup.add_card(crypt);

    setup.deck(P0, &[general]);
    setup.fill(P0, crypt, 2);
    setup.fill(P0, filler, 10);
    setup.fill(P1, filler, 10);
    setup.commander(P0, general);

    let mut game = setup.build(confirming_agents(yes));
    let commander = match game.state.command(P0).objects.first() {
        Some(id) => *id,
        None => panic!("zona de comando de P0 está vazia: CR 903.6 não rodou"),
    };
    put_on_battlefield(&mut game, CRYPT, P0);
    turn::move_object(&mut game, commander, ZoneId::BATTLEFIELD);
    clear_pending_events(&mut game);
    (game, commander)
}

/// **O teste da ordem.** CR 616.1 põe CR 903.9 e CR 614.1c no mesmo laço de
/// escolha, e `replacement::choose_zone` aplica a habilidade **antes** do
/// resgate do comandante. A consequência observável está nos dois ramos:
///
///   - dono aceita → zona de comando (CR 903.9 se aplicou ao destino que a
///     habilidade já tinha reescrito, porque o exílio também é resgatável);
///   - dono recusa → **exílio**, nunca cemitério — a habilidade se aplicou de
///     qualquer jeito.
///
/// A ordem inversa daria o mesmo par de resultados, e é isso que se quer: o
/// laço de reavaliação de CR 616.1 torna as duas ordens equivalentes. O que a
/// ordem escolhida garante a mais é que nenhuma das duas substituições some da
/// lista sem ter sido considerada.
///
/// Nos dois ramos o comandante **não morre**: nada de `GameEvent::Died`.
#[test]
fn cr903_9_e_cr614_1c_convivem_no_mesmo_evento() {
    let (mut aceita, commander) = commander_and_crypt(true);
    turn::move_object(&mut aceita, commander, ZoneId::graveyard(P0));
    assert_eq!(
        zone_of(&aceita, commander),
        ZoneId::command(P0),
        "CR 903.9 se aplica depois de CR 614.1c e leva o comandante para casa"
    );
    assert!(
        !queue_has_died(&aceita, commander),
        "CR 700.4 — não foi para o cemitério, então não morreu"
    );
    assert_zone_bookkeeping(&aceita);

    let (mut recusa, commander) = commander_and_crypt(false);
    turn::move_object(&mut recusa, commander, ZoneId::graveyard(P0));
    assert_eq!(
        zone_of(&recusa, commander),
        ZoneId::EXILE,
        "CR 903.9 recusada não devolve o comandante ao cemitério: \
         a substituição de CR 614.1c já tinha se aplicado"
    );
    assert!(
        !queue_has_died(&recusa, commander),
        "exilado também não é morto"
    );
    assert_zone_bookkeeping(&recusa);
}

/// Contraprova: sem o encantamento, CR 903.9 continua funcionando exatamente
/// como antes desta etapa. Sem isto, um `zone_change` que engolisse o resgate
/// do comandante passaria despercebido — o teste de cima só olha o caso em que
/// as duas se aplicam.
#[test]
fn cr903_9_sozinha_nao_mudou_de_comportamento() {
    let mut setup = Setup::empty();
    let general = setup.add_card(legendary_creature_def(GENERAL, 3, 3));
    let filler = setup.add_card(creature_def(MORTAL, 1, 1));
    setup.deck(P0, &[general]);
    setup.fill(P0, filler, 10);
    setup.fill(P1, filler, 10);
    setup.commander(P0, general);

    let mut game = setup.build(confirming_agents(true));
    let commander = match game.state.command(P0).objects.first() {
        Some(id) => *id,
        None => panic!("zona de comando de P0 está vazia"),
    };
    turn::move_object(&mut game, commander, ZoneId::BATTLEFIELD);
    turn::move_object(&mut game, commander, ZoneId::graveyard(P0));
    assert_eq!(
        zone_of(&game, commander),
        ZoneId::command(P0),
        "CR 903.9 sem concorrente continua levando o comandante para casa"
    );
    assert_zone_bookkeeping(&game);
}

// ===========================================================================
// 13. Compra substituída (CR 614.1b)
// ===========================================================================

/// `Ability::Replacement` de "se <quem> fosse comprar uma carta, <outra coisa>".
fn if_would_draw(who: PlayerRef, instead: Effect) -> Ability {
    Ability::Replacement(ReplacementAbility {
        event: ReplacementEvent::IfWouldDraw(who),
        replacement: instead,
        text: "se fosse comprar, faça outra coisa".to_string(),
    })
}

const PACT: &str = "Pacto do Silêncio";
const FILLER: &str = "Peão de Papel";

/// Encantamento de P0 que substitui as compras **de P0** (`PlayerRef::You`
/// resolvido do ponto de vista da fonte) pelo efeito pedido.
fn draw_scenario(who: PlayerRef, instead: Effect) -> (mtg_core::engine::Game, ObjectId) {
    let mut setup = Setup::empty();
    let filler = setup.add_card(creature_def(FILLER, 1, 1));
    let mut pact = enchantment_def(PACT);
    pact.abilities.push(if_would_draw(who, instead));
    let pact = setup.add_card(pact);

    setup.fill(P0, pact, 2);
    setup.fill(P0, filler, 10);
    setup.fill(P1, filler, 10);

    let mut game = setup.build_passing();
    let pact = put_on_battlefield(&mut game, PACT, P0);
    clear_pending_events(&mut game);
    (game, pact)
}

/// Partida idêntica à de `draw_scenario`, mas com o encantamento deixado na
/// biblioteca: é o controle de todos os testes desta seção.
fn draw_scenario_without() -> mtg_core::engine::Game {
    let mut setup = Setup::empty();
    let filler = setup.add_card(creature_def(FILLER, 1, 1));
    let mut pact = enchantment_def(PACT);
    pact.abilities
        .push(if_would_draw(PlayerRef::You, Effect::Nothing));
    let pact = setup.add_card(pact);
    setup.fill(P0, pact, 2);
    setup.fill(P0, filler, 10);
    setup.fill(P1, filler, 10);
    let mut game = setup.build_passing();
    clear_pending_events(&mut game);
    game
}

/// Manda toda a biblioteca do jogador para o cemitério, uma carta por vez e
/// pelo `move_object` de verdade — biblioteca esvaziada na marra deixaria os
/// objetos dizendo que ainda estão nela.
fn empty_library(game: &mut mtg_core::engine::Game, player: PlayerId) {
    for card in library(game, player) {
        turn::move_object(game, card, ZoneId::graveyard(player));
    }
    assert!(
        library(game, player).is_empty(),
        "a biblioteca de {player:?} tinha de estar vazia para o teste"
    );
}

fn queue_has_card_drawn(game: &mtg_core::engine::Game, player: PlayerId) -> bool {
    game.state
        .event_queue
        .iter()
        .any(|e| matches!(e, GameEvent::CardDrawn { player: p, .. } if *p == player))
}

/// CR 614.1b — a compra substituída não acontece: nenhuma carta sai da
/// biblioteca, nenhuma entra na mão, `GameEvent::CardDrawn` não é emitido, e o
/// efeito declarado roda no lugar.
///
/// P1 é o controle vivo: o mesmo `turn::draw_card`, na mesma partida, no mesmo
/// instante, compra normalmente — `PlayerRef::You` é o controlador da fonte.
#[test]
fn compra_substituida_nao_poe_carta_na_mao_e_roda_o_efeito() {
    let gain = Effect::GainLife {
        amount: Value::c(1),
        player: PlayerRef::You,
    };
    let (mut game, _pact) = draw_scenario(PlayerRef::You, gain);
    let hand_before = hand_size(&game, P0);
    let library_before = library(&game, P0).len();
    let life_before = life(&game, P0);

    assert_eq!(
        turn::draw(&mut game, P0),
        turn::DrawOutcome::Replaced,
        "CR 614.1b — o evento de compra foi trocado por outro"
    );
    assert_eq!(hand_size(&game, P0), hand_before, "nada chegou à mão");
    assert_eq!(
        library(&game, P0).len(),
        library_before,
        "nada saiu da biblioteca: a compra não aconteceu"
    );
    assert_eq!(
        life(&game, P0),
        life_before + 1,
        "o efeito que entrou no lugar da compra rodou"
    );
    assert!(
        !queue_has_card_drawn(&game, P0),
        "CR 614 — compra que não aconteceu não emite GameEvent::CardDrawn"
    );

    // Controle: a compra de quem a substituição não descreve é normal.
    let p1_hand = hand_size(&game, P1);
    assert!(
        matches!(turn::draw(&mut game, P1), turn::DrawOutcome::Drew(_)),
        "P1 não é o controlador da fonte: compra dele segue normal"
    );
    assert_eq!(hand_size(&game, P1), p1_hand + 1);
    assert_zone_bookkeeping(&game);
}

/// **O teste desta etapa, e o que custa a partida quando erra.** CR 614.1b
/// contra CR 704.5b: o evento de compra substituído **nunca acontece**, então
/// não houve tentativa de comprar de biblioteca vazia e não há derrota.
///
/// Inverter as duas linhas de `turn::draw` — olhar a biblioteca antes de rodar
/// a substituição — mataria este jogador. O controle abaixo prova que a mesma
/// biblioteca vazia, sem a substituição, mata mesmo.
#[test]
fn compra_substituida_de_biblioteca_vazia_nao_derrota() {
    let (mut game, _pact) = draw_scenario(PlayerRef::You, Effect::Nothing);
    empty_library(&mut game, P0);

    assert_eq!(
        turn::draw(&mut game, P0),
        turn::DrawOutcome::Replaced,
        "CR 614.1b vem antes de CR 704.5b"
    );
    assert!(
        game.state.player(P0).loss_reason.is_none(),
        "sem tentativa de compra não há motivo de derrota a marcar"
    );
    sba::check_until_stable(&mut game);
    assert!(
        !game.state.player(P0).has_lost,
        "CR 704.5b só derrota quem tentou comprar; este jogador não tentou"
    );

    // Controle: sem a substituição, a mesma biblioteca vazia mata.
    let mut control = draw_scenario_without();
    empty_library(&mut control, P0);
    assert_eq!(
        turn::draw(&mut control, P0),
        turn::DrawOutcome::EmptyLibrary,
        "sem substituição a tentativa acontece"
    );
    sba::check_until_stable(&mut control);
    assert!(
        control.state.player(P0).has_lost,
        "CR 704.5b — quem tentou comprar de biblioteca vazia perde"
    );
}

/// CR 121.2 — "compre N cartas" é uma sequência de N eventos de compra, não um
/// evento só. Cada um é substituído por conta própria.
///
/// É o teste que impede a regressão mais fácil de escrever: tratar a compra
/// substituída como falha e sair do laço de `Effect::DrawCards` na primeira.
#[test]
fn substituicao_de_compra_vale_para_cada_compra_da_sequencia() {
    let gain = Effect::GainLife {
        amount: Value::c(1),
        player: PlayerRef::You,
    };
    let (mut game, pact) = draw_scenario(PlayerRef::You, gain);
    let hand_before = hand_size(&game, P0);
    let life_before = life(&game, P0);

    let mut ctx = EvalCtx::for_source(pact, P0);
    resolve::resolve_effect(
        &mut game,
        &Effect::DrawCards {
            count: Value::c(3),
            player: PlayerRef::You,
        },
        &mut ctx,
    );

    assert_eq!(hand_size(&game, P0), hand_before, "as três compras sumiram");
    assert_eq!(
        life(&game, P0),
        life_before + 3,
        "as três foram substituídas, não só a primeira"
    );
    assert_zone_bookkeeping(&game);
}

/// CR 614.1b — quem é afetado vem do `PlayerRef` da habilidade, resolvido do
/// ponto de vista da **fonte**. Com `Opponents` num permanente de P1, quem tem
/// a compra substituída é P0 — e P1 continua comprando.
#[test]
fn substituicao_de_compra_atinge_o_jogador_que_o_playerref_descreve() {
    let mut setup = Setup::empty();
    let filler = setup.add_card(creature_def(FILLER, 1, 1));
    let mut pact = enchantment_def(PACT);
    pact.abilities.push(if_would_draw(
        PlayerRef::Opponents,
        Effect::GainLife {
            amount: Value::c(1),
            player: PlayerRef::You,
        },
    ));
    let pact = setup.add_card(pact);
    setup.fill(P0, filler, 10);
    setup.fill(P1, pact, 2);
    setup.fill(P1, filler, 10);

    let mut game = setup.build_passing();
    put_on_battlefield(&mut game, PACT, P1);
    clear_pending_events(&mut game);

    let p1_life = life(&game, P1);
    let p0_hand = hand_size(&game, P0);
    assert_eq!(
        turn::draw(&mut game, P0),
        turn::DrawOutcome::Replaced,
        "P0 é oponente da fonte: a compra dele é substituída"
    );
    assert_eq!(hand_size(&game, P0), p0_hand, "nada chegou à mão de P0");
    assert_eq!(
        life(&game, P1),
        p1_life + 1,
        "o efeito roda no frame da fonte: 'você' é P1, o controlador"
    );

    let p1_hand = hand_size(&game, P1);
    assert!(
        matches!(turn::draw(&mut game, P1), turn::DrawOutcome::Drew(_)),
        "o controlador da fonte não é oponente de si mesmo"
    );
    assert_eq!(hand_size(&game, P1), p1_hand + 1);
    assert_zone_bookkeeping(&game);
}

/// CR 614.5 garante que a **mesma** habilidade não se aplique duas vezes ao
/// **mesmo** evento, e só isso. Uma substituição de compra cujo efeito compra
/// gera um evento **novo** a cada volta e escapa da garantia: sem teto isso
/// recorre em `resolve_effect` até estourar a pilha nativa.
///
/// `MAX_REPLACEMENT_EFFECT_DEPTH` (8) para a cadeia e registra. Nenhuma carta
/// chega à mão, porque cada volta substituiu a compra da anterior.
#[test]
fn cadeia_de_substituicao_de_compra_tem_teto_e_nao_estoura_a_pilha() {
    let recursive = Effect::DrawCards {
        count: Value::c(1),
        player: PlayerRef::You,
    };
    let (mut game, _pact) = draw_scenario(PlayerRef::You, recursive);
    let hand_before = hand_size(&game, P0);
    let library_before = library(&game, P0).len();

    assert_eq!(turn::draw(&mut game, P0), turn::DrawOutcome::Replaced);

    assert_eq!(hand_size(&game, P0), hand_before, "nenhuma compra concluiu");
    assert_eq!(library(&game, P0).len(), library_before);
    assert!(
        game.state
            .log
            .iter()
            .any(|e| e.text.contains("cadeia de substituição de compra muito profunda")),
        "a interrupção da cadeia fica registrada em vez de sumir"
    );
    assert_zone_bookkeeping(&game);
}

// ===========================================================================
// 11. Entrada virada condicional (CR 614.12)
// ===========================================================================

/// O ciclo das *check lands*: "entra virado a menos que você controle outro
/// terreno". O `Filter::IsOther` é o ponto fino — o permanente que entra já
/// está na lista da zona quando a substituição roda, e sem ele a carta
/// responderia a si mesma e nunca entraria virada.
fn check_land(name: &str) -> mtg_core::card::CardDef {
    let mut def = land_def(name, ManaSymbol::Colored(Color::White));
    def.abilities.push(Ability::Replacement(ReplacementAbility {
        event: ReplacementEvent::EntersTappedUnless(Condition::Compare(
            Value::Count(
                Selector::battlefield(Filter::And(vec![
                    Filter::IsOther,
                    Filter::HasType(CardType::Land),
                ]))
                .yours(),
            ),
            Cmp::Ge,
            Value::Const(1),
        )),
        replacement: Effect::Nothing,
        text: "entra virado a menos que você controle outro terreno".to_string(),
    }));
    def
}

/// A condição só prova alguma coisa comparada consigo mesma: a **mesma** carta
/// tem de entrar virada num campo e desvirada no outro. Um teste de uma metade
/// só passaria com a condição travada em `Never`.
#[test]
fn entrada_condicional_le_o_campo_no_instante_da_entrada() {
    let mut setup = Setup::empty();
    let check = setup.add_card(check_land("Fortaleza Glacial"));
    setup.deck_both(&[check]);
    setup.fill(P0, check, 8);
    setup.fill(P1, check, 8);

    let mut game = setup.build_passing();
    goto_step(&mut game, Step::PrecombatMain);

    let sozinha = put_on_battlefield(&mut game, "Fortaleza Glacial", P0);
    assert!(
        is_tapped(&game, sozinha),
        "campo vazio: a condição falha e a substituição vira o terreno"
    );
    assert!(
        !queue_has_tapped(&game, sozinha),
        "CR 614: entrar virado não é virar — nenhum evento de virar existiu"
    );

    // Agora a primeira já é "outro terreno" para a segunda.
    let acompanhada = put_on_battlefield(&mut game, "Fortaleza Glacial", P0);
    assert!(
        !is_tapped(&game, acompanhada),
        "com outro terreno no campo, a condição vale e a substituição não se aplica"
    );

    // Terreno do oponente não conta: o seletor é dos permanentes do dono.
    let do_oponente = put_on_battlefield(&mut game, "Fortaleza Glacial", P1);
    assert!(
        is_tapped(&game, do_oponente),
        "P1 não controla terreno nenhum: a dele entra virada"
    );
    assert_zone_bookkeeping(&game);
}

/// "Coloque-o no campo de batalha virado" não pode ser desfeito por uma
/// condição satisfeita: a substituição da carta só sabe virar, e a semente
/// `tapped` do evento é cláusula de quem move o objeto (CR 614.12).
///
/// A chamada direta segue o item 1: quem decide é o módulo, não a mudança de
/// zona, e é o único jeito de semear o evento sem montar uma busca inteira.
#[test]
fn condicao_satisfeita_nao_desvira_entrada_ja_virada() {
    let mut setup = Setup::empty();
    let check = setup.add_card(check_land("Fortaleza Glacial"));
    setup.deck_both(&[check]);
    setup.fill(P0, check, 8);
    setup.fill(P1, check, 8);

    let mut game = setup.build_passing();
    goto_step(&mut game, Step::PrecombatMain);

    let primeira = put_on_battlefield(&mut game, "Fortaleza Glacial", P0);
    let segunda = put_on_battlefield(&mut game, "Fortaleza Glacial", P0);
    assert!(is_tapped(&game, primeira));
    assert!(!is_tapped(&game, segunda), "a condição está satisfeita para a segunda");

    let event = replacement::entering_battlefield(&mut game, segunda, true);
    assert!(
        event.tapped,
        "a condição satisfeita apenas não se aplica; ela não desvira o que já vinha virado"
    );
    assert!(is_tapped(&game, segunda));
}

// ===========================================================================
// 11. Ficha sem carta homônima: a substituição impressa NA ficha
// ===========================================================================

/// Regressão de 21/08/2026 — a substituição impressa na própria ficha era
/// **eleita e descartada em silêncio**.
///
/// `replacement::candidates` indexava `game.abilities_of(fonte)`, que para a
/// ficha devolve `token_spec.abilities` (CR 111.1: a ficha é literal). Já
/// `apply_one` re-resolvia o **mesmo índice** contra `db.face(card, face)`, que
/// é outra lista: para a ficha sem carta homônima ela é `None`, e o
/// `let ... else { return }` jogava fora uma substituição que já tinha sido
/// escolhida. Duas listas, um índice só.
///
/// O teste do caminho (c) de `entra_virado_pelos_quatro_caminhos_de_entrada`
/// não pegava isso: lá a ficha se chama como uma carta do catálogo, então
/// `db.face` respondia e o índice, por coincidência de layout, apontava para a
/// habilidade certa. Aqui o nome da ficha **não existe** no catálogo — é o caso
/// real do Treasure e do Food, que não têm carta de onde herdar corpo algum.
#[test]
fn ficha_sem_carta_homonima_aplica_a_substituicao_impressa_nela() {
    let mut setup = Setup::empty();
    // A carta só existe para dar uma fonte ao efeito; o nome da ficha
    // ("Relíquia Adormecida") deliberadamente não está no catálogo.
    let source = setup.add_card(creature_def("Invocador de Relíquias", 1, 1));
    setup.fill(P0, source, 6);
    setup.fill(P1, source, 6);

    let mut game = setup.build_passing();
    goto_step(&mut game, Step::PrecombatMain);
    let summoner = put_on_battlefield(&mut game, "Invocador de Relíquias", P0);

    let spec = TokenSpec {
        name: "Relíquia Adormecida".to_string(),
        type_line: TypeLine {
            supertypes: Vec::new(),
            types: vec![CardType::Artifact, CardType::Creature],
            subtypes: vec!["Construct".to_string()],
        },
        colors: Vec::new(),
        power: 1,
        toughness: 1,
        keywords: Vec::new(),
        // Corpo impresso na ficha: entra virada e entra com um +1/+1.
        abilities: vec![
            enters_tapped(),
            enters_with_counters(CounterKind::PlusOnePlusOne, 1),
        ],
        art_key: None,
    };

    let before: Vec<ObjectId> = battlefield(&game);
    let mut ctx = EvalCtx::for_source(summoner, P0);
    resolve::resolve_effect(
        &mut game,
        &Effect::CreateToken { spec, count: Value::c(1), controller: PlayerRef::You },
        &mut ctx,
    );
    let Some(token) = battlefield(&game).into_iter().find(|id| !before.contains(id)) else {
        panic!("a ficha não entrou no campo");
    };
    assert!(
        game.state.object(token).is_some_and(|o| o.is_token),
        "o objeto novo é a ficha"
    );
    assert!(
        game.db.id_by_name("Relíquia Adormecida").is_none(),
        "premissa do teste: a ficha não tem carta homônima de onde herdar corpo"
    );

    assert!(
        is_tapped(&game, token),
        "CR 614: a ficha entra virada pelo que está impresso NELA"
    );
    assert_eq!(
        counters_on(&game, token, &CounterKind::PlusOnePlusOne),
        1,
        "CR 614: a ficha entra com o marcador que está impresso NELA"
    );
    // Substituição, não gatilho: nenhum dos dois eventos chegou a existir.
    assert!(!queue_has_tapped(&game, token), "a ficha nunca foi virada");
    assert!(
        !queue_has_counters_added(&game, token),
        "a ficha nunca recebeu marcador"
    );
}

/// Regressão irmã da anterior, do outro lado do mesmo bug: a habilidade
/// **concedida** por outro permanente desloca o índice.
///
/// `abilities_of` é o funil de "o que este objeto sabe fazer"; se ele um dia
/// passar a devolver habilidade concedida (o caminho já existe para a ficha),
/// o índice colhido nessa lista não vale na lista impressa. O teste trava a
/// invariante que o conserto criou: candidato e aplicação leem a **mesma**
/// lista, então o índice sempre aponta para a habilidade que foi eleita.
#[test]
fn indice_de_substituicao_vale_na_lista_de_onde_veio() {
    let mut setup = Setup::empty();
    let plain = setup.add_card(creature_def("Autômato Vazio", 2, 2));
    setup.fill(P0, plain, 6);
    setup.fill(P1, plain, 6);

    let mut game = setup.build_passing();
    goto_step(&mut game, Step::PrecombatMain);
    let anchor = put_on_battlefield(&mut game, "Autômato Vazio", P0);

    // Ficha cujo corpo impresso tem uma habilidade NÃO-substituição antes das
    // duas substituições: se alguém voltar a indexar outra lista, o índice 1 e
    // o 2 caem no lugar errado e um dos dois asserts abaixo cai.
    let spec = TokenSpec {
        name: "Golem Deslocado".to_string(),
        type_line: TypeLine {
            supertypes: Vec::new(),
            types: vec![CardType::Artifact, CardType::Creature],
            subtypes: vec!["Golem".to_string()],
        },
        colors: Vec::new(),
        power: 3,
        toughness: 3,
        keywords: Vec::new(),
        abilities: vec![
            // Habilidade não-substituição na frente, para que os índices das
            // duas substituições não sejam 0 e 1.
            Ability::Triggered(TriggeredAbility {
                trigger: TriggerCondition::BeginningOfEndStep(PlayerRef::You),
                intervening_if: Condition::Always,
                targets: Vec::new(),
                effect: Effect::GainLife { amount: Value::c(1), player: PlayerRef::You },
                optional: false,
                once_per_turn: false,
                triggers_from_graveyard: false,
                text: "enchimento de índice".to_string(),
            }),
            enters_with_counters(CounterKind::PlusOnePlusOne, 2),
            enters_tapped(),
        ],
        art_key: None,
    };

    let before: Vec<ObjectId> = battlefield(&game);
    let mut ctx = EvalCtx::for_source(anchor, P0);
    resolve::resolve_effect(
        &mut game,
        &Effect::CreateToken { spec, count: Value::c(1), controller: PlayerRef::You },
        &mut ctx,
    );
    let Some(token) = battlefield(&game).into_iter().find(|id| !before.contains(id)) else {
        panic!("a ficha não entrou no campo");
    };

    assert!(is_tapped(&game, token), "o índice do `EntersTapped` deslocado ainda vale");
    assert_eq!(
        counters_on(&game, token, &CounterKind::PlusOnePlusOne),
        2,
        "o índice do `EntersWithCounters` deslocado ainda vale"
    );
}

// ===========================================================================
// 13. Entrada virada a menos que se pague (CR 614.12) — as *shocklands*
// ===========================================================================

/// O ciclo das *shocklands*: "As ~ enters, you may pay 2 life. If you don't, it
/// enters tapped".
///
/// Distinta da *check land* da seção 11 num ponto que decide a modelagem: lá o
/// motor **pergunta ao campo** e ninguém decide nada; aqui o motor **pergunta
/// ao controlador** e a resposta gasta vida. É por isso que o evento carrega
/// `Cost` e não `Condition`.
fn shockland(name: &str, life: i32) -> mtg_core::card::CardDef {
    let mut def = land_def(name, ManaSymbol::Colored(Color::Black));
    def.abilities.push(Ability::Replacement(ReplacementAbility {
        event: ReplacementEvent::EntersTappedUnlessPay(mtg_core::ir::Cost::PayLife(Value::c(life))),
        replacement: Effect::Nothing,
        text: format!("entra virado a menos que você pague {life} de vida"),
    }));
    def
}

/// Agente que responde uma escolha fixa a todo `ConfirmOptional` e passa
/// prioridade no resto.
fn confirming(name: &str, yes: bool) -> Box<dyn Agent> {
    ScriptedAgent::new(name, move |request, legal| match request {
        Request::ConfirmOptional { .. } => Action::Confirm { yes },
        _ => default_action(legal),
    })
    .boxed()
}

fn shock_setup(life: i32) -> (Setup, mtg_core::ids::CardDefId) {
    let mut setup = Setup::empty();
    let shock = setup.add_card(shockland("Cripta de Sangue", life));
    setup.deck_both(&[shock]);
    setup.fill(P0, shock, 8);
    setup.fill(P1, shock, 8);
    (setup, shock)
}

/// Pagar entra desvirada e a vida sai. As duas metades importam: sem a
/// conferência da vida o teste passaria com o pagamento nunca cobrado, que é
/// uma shockland grátis.
#[test]
fn shockland_paga_entra_desvirada_e_a_vida_sai() {
    let (setup, _) = shock_setup(2);
    let mut game = setup.build(vec![confirming("paga", true), confirming("paga", true)]);
    goto_step(&mut game, Step::PrecombatMain);
    let antes = life(&game, P0);

    let terreno = put_on_battlefield(&mut game, "Cripta de Sangue", P0);

    assert!(!is_tapped(&game, terreno), "quem pagou entra desvirado");
    assert_eq!(life(&game, P0), antes - 2, "a vida sai como parte da entrada");
    assert!(
        !queue_has_tapped(&game, terreno),
        "nem virado nem desvirado: nenhum evento de virar existiu na entrada"
    );
    assert_zone_bookkeeping(&game);
}

/// Recusar entra virada e a vida fica. Este é o par obrigatório do teste acima:
/// a **mesma** carta tem de dar os dois resultados, senão um evento travado em
/// "sempre paga" passaria nos dois.
#[test]
fn shockland_recusada_entra_virada_e_a_vida_fica() {
    let (setup, _) = shock_setup(2);
    let mut game = setup.build(vec![confirming("recusa", false), confirming("recusa", false)]);
    goto_step(&mut game, Step::PrecombatMain);
    let antes = life(&game, P0);

    let terreno = put_on_battlefield(&mut game, "Cripta de Sangue", P0);

    assert!(is_tapped(&game, terreno), "quem recusou entra virado");
    assert_eq!(life(&game, P0), antes, "recusar não cobra nada");
    assert!(
        !queue_has_tapped(&game, terreno),
        "CR 614: entrar virado não é virar — nenhum gatilho de 'sempre que virar' vê isto"
    );
    assert_zone_bookkeeping(&game);
}

/// Vida insuficiente entra virada **sem perguntar**. A pergunta que não pode
/// ser respondida com sim é ruído na interface e ramo a mais no bot; e sem esta
/// conferência o pagamento levaria o controlador a vida negativa.
#[test]
fn shockland_sem_vida_suficiente_entra_virada_e_nao_pergunta() {
    let (setup, _) = shock_setup(2);
    let perguntas = counter();
    let contando = perguntas.clone();
    let mut game = setup.build(vec![
        ScriptedAgent::new("conta as perguntas", move |request, legal| {
            if matches!(request, Request::ConfirmOptional { .. }) {
                match contando.lock() {
                    Ok(mut g) => *g += 1,
                    Err(e) => panic!("contador de teste envenenado: {e}"),
                }
                // Responde SIM de propósito: se a pergunta chegasse mesmo sem
                // vida, o terreno entraria desvirado e o teste falharia por
                // dois motivos independentes em vez de um só.
                return Action::Confirm { yes: true };
            }
            default_action(legal)
        })
        .boxed(),
        confirming("outro", true),
    ]);
    goto_step(&mut game, Step::PrecombatMain);
    set_life(&mut game, P0, 1);

    let terreno = put_on_battlefield(&mut game, "Cripta de Sangue", P0);

    assert!(is_tapped(&game, terreno), "sem vida para pagar, entra virado");
    assert_eq!(life(&game, P0), 1, "nada foi cobrado");
    assert_eq!(
        *perguntas.lock().expect("contador"),
        0,
        "custo impagável não vira pergunta"
    );
    assert_zone_bookkeeping(&game);
}
