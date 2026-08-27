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

//! Verifica se a forma que `sim::plan_blocks` escolhe agora sobrevive na
//! lista legal de `combat::block_options`, depois da rodada de espalhamento de
//! bloqueio de 25/08/2026.
//!
//! Antes dessa rodada isso era estruturalmente impossível: `block_options`
//! nunca oferecia nenhuma forma que bloqueasse dois atacantes DIFERENTES ao
//! mesmo tempo, então sempre que `plan_blocks` (que processa os atacantes do
//! mais forte ao mais fraco e escolhe um bloqueador para cada) decidia
//! bloquear mais de um atacante, `matches_planned_blocks`
//! (`crates/mtg-ai/src/heuristic.rs:585`) nunca tinha candidato igual na lista
//! — o bônus de +50 que ele concede nunca disparava nesse caso, e o "plano"
//! ficava puramente decorativo para qualquer mesa com dois ou mais atacantes.
//!
//! O cenário abaixo é construído para não empatar: cada atacante tem um
//! bloqueador claramente melhor (mata sem morrer) e outro claramente pior
//! (mata mas morre), então tanto o `block_score` de `plan_blocks` quanto o
//! critério de poder do espalhamento guloso do motor apontam para a MESMA
//! escolha — não é coincidência de desempate por id.
use std::sync::Arc;

use mtg_ai::eval::{Side, Snapshot};
use mtg_ai::sim;
use mtg_core::card::{Ability, CardDatabase, CardDef};
use mtg_core::engine::{combat, Agent, FirstLegalAgent, Game, GameConfig, PlayerConfig};
use mtg_core::ids::{CardDefId, PlayerId};
use mtg_core::event::Defender;
use mtg_core::mana::ManaCost;
use mtg_core::types::{CardType, Rarity, TypeLine};
use mtg_core::zone::ZoneId;
use mtg_core::engine::turn;

fn creature(id: u32, name: &str, power: i32, toughness: i32) -> CardDef {
    CardDef {
        id: CardDefId(id),
        name: name.to_string(),
        mana_cost: ManaCost::FREE,
        type_line: TypeLine {
            supertypes: Vec::new(),
            types: vec![CardType::Creature],
            subtypes: vec!["Test".to_string()],
        },
        color_override: None,
        power: Some(power),
        toughness: Some(toughness),
        loyalty: None,
        abilities: Vec::<Ability>::new(),
        spell_effect: None,
        spell_targets: Vec::new(),
        oracle_text: String::new(),
        flavor_text: None,
        rarity: Rarity::Common,
        set_code: "TST".to_string(),
        collector_number: String::new(),
        artist: None,
        art_key: None,
    }
}

/// Monta uma mesa de dois jogadores com as definições dadas, sem enjoo de
/// invocação, e devolve o `Game` já pronto para deploy manual de criaturas.
fn build(defs: Vec<CardDef>) -> Game {
    let db = CardDatabase::new(defs);
    let deck: Vec<CardDefId> = (0..db.cards.len() as u32)
        .flat_map(|i| std::iter::repeat_n(CardDefId(i), 4))
        .collect();
    let config = GameConfig {
        starting_life: 20,
        starting_hand_size: 0,
        allow_mulligan: false,
        max_turns: 60,
        max_decisions: 100_000,
        ..GameConfig::default()
    };
    let players = vec![
        PlayerConfig::new("A", deck.clone()),
        PlayerConfig::new("B", deck),
    ];
    let agents: Vec<Box<dyn Agent>> = vec![Box::new(FirstLegalAgent), Box::new(FirstLegalAgent)];
    match Game::new(Arc::new(db), players, agents, config, 7) {
        Ok(g) => g,
        Err(e) => panic!("montagem de teste falhou: {e}"),
    }
}

fn deploy(game: &mut Game, player: PlayerId, def: CardDefId) -> mtg_core::ids::ObjectId {
    let card = turn::zone_objects(game, ZoneId::library(player))
        .into_iter()
        .find(|id| game.state.object(*id).is_some_and(|o| o.card == def));
    let Some(card) = card else {
        panic!("nenhuma cópia de {def} restante na biblioteca");
    };
    turn::move_object(game, card, ZoneId::BATTLEFIELD);
    if let Some(obj) = game.state.object_mut(card) {
        obj.summoning_sick = false;
    }
    card
}

#[test]
fn espalhamento_do_motor_reproduz_o_plano_da_ia_num_cenario_sem_empate() {
    let mut game = build(vec![
        // Atacantes: o mais forte primeiro, como `plan_blocks` também ordena.
        creature(0, "Atacante Forte", 4, 3),
        creature(1, "Atacante Fraco", 1, 1),
        // Bloqueador que mata o Atacante Forte sem morrer (5 > 4 de dano recebido).
        creature(2, "Guardiao Robusto", 5, 5),
        // Bloqueador que também mataria o Atacante Forte, mas morreria no troco
        // (toughness 4 contra um atacante de poder 4) — pior escolha, tanto para
        // `block_score` quanto para o critério de poder do motor.
        creature(3, "Guardiao Fragil", 4, 4),
    ]);
    let p0 = PlayerId::P0;
    let p1 = PlayerId::P1;

    let strong = deploy(&mut game, p0, CardDefId(0));
    let weak = deploy(&mut game, p0, CardDefId(1));
    let robust = deploy(&mut game, p1, CardDefId(2));
    let fragile = deploy(&mut game, p1, CardDefId(3));

    for (id, defender) in [(strong, Defender::Player(p1)), (weak, Defender::Player(p1))] {
        if let Some(obj) = game.state.object_mut(id) {
            obj.combat.attacking = Some(defender);
        }
    }

    // O plano que a IA escolheria se estivesse defendendo.
    let snapshot = Snapshot::from_game(&game, p1);
    let mut plan = sim::plan_blocks(&snapshot, Side::Me, &[strong, weak]);
    assert_eq!(
        plan.len(),
        2,
        "cenário construído para bloquear os dois atacantes: {plan:?}"
    );
    // `robust` tem de ser a escolha contra o atacante forte — é estritamente
    // melhor que `fragile` (mata sem morrer). Se isso falhar, o cenário não
    // está livre de empate como o comentário do arquivo promete.
    assert!(
        plan.contains(&(robust, strong)),
        "plan_blocks não escolheu o bloqueador estritamente melhor: {plan:?}"
    );

    // A mesma forma, como conjunto, tem de estar entre as opções que o motor
    // agora oferece ao jogador/bot que defende.
    let options = combat::block_options(&game, p1, &[robust, fragile], &[strong, weak]);
    plan.sort_unstable();
    let plan_is_offered = options.iter().any(|action| {
        let mtg_core::action::Action::Block { assignments } = action else {
            return false;
        };
        let mut candidate = assignments.clone();
        candidate.sort_unstable();
        candidate == plan
    });
    assert!(
        plan_is_offered,
        "o plano da IA ({plan:?}) não está entre as {} opções do motor — \
         sim::plan_blocks continuaria sendo costura solta mesmo depois da rodada de espalhamento",
        options.len()
    );
}

