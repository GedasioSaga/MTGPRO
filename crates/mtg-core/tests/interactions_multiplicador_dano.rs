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

//! Três canos que o motor passou a ligar em 24/08/2026, e que antes disso
//! compilavam, rodavam e não faziam nada:
//!
//!   1. **Multiplicador de dano** (CR 614) — `ir::DamageMultiplier` lido por
//!      `engine/damage.rs::multiply`, dentro do funil único de dano. Antes não
//!      existia: a família inteira (Furnace of Rath, Fiery Emancipation,
//!      Angrath's Marauders, Twinflame Tyrant, Gratuitous Violence, Calamity
//!      Bearer) não tinha como ser escrita.
//!   2. **`Value::ChosenNumber`** — tinha leitor em `query.rs` e **zero**
//!      escritores na árvore inteira. Toda carta de "aquela quantidade"
//!      resolvia com zero, em silêncio.
//!   3. **`PlayerRef::TriggerPlayer`** — `TriggerContext::trigger_player` era
//!      gravado por `triggers.rs` e **ninguém** lia. "O jogador defensor
//!      sacrifica" só era escrevível como `Opponents`, que numa mesa de quatro
//!      cobra dos três.
//!
//! ## As cartas destes testes são reais, e são montadas à mão
//!
//! Os `CardDef` de multiplicador aqui embaixo carregam o **texto de oráculo
//! literal** das cartas de verdade, copiado de `data/catalog.db` (conferido em
//! 24/08/2026). Eles são montados no teste, e não lidos do catálogo, porque o
//! compilador de oráculo (`crates/mtg-import/`) ainda não emite estas
//! construções — é o outro lado da costura, e mora em arquivo de outro dono.
//! O que estes testes provam é o lado do motor: **dado o IR, o jogo faz a
//! coisa certa**. Nenhum deles pode ser lido como "a carta virou jogável".
//!
//! Os testes de mana usam terrenos do catálogo real (`cards/lands.lua`).
mod common;

use common::*;

use mtg_core::action::{Action, Request, TargetChoice};
use mtg_core::card::{
    Ability, CardDatabase, CardDef, StaticAbility, StaticMod, TriggerCondition, TriggeredAbility,
};
use mtg_core::engine::query::EvalCtx;
use mtg_core::engine::{combat, query, resolve, turn, Agent, Game, PlayerConfig};
use mtg_core::event::{Defender, Step};
use mtg_core::ids::PlayerId;
use mtg_core::ir::{
    ColorPool, Condition, DamageKindScope, DamageMultiplier, Effect, Filter, Keyword, ObjRef,
    PlayerRef, Selector, Value,
};
use mtg_core::mana::Color;
use mtg_core::types::{CardType, Supertype};
use mtg_core::zone::ZoneId;

use std::sync::Arc;

const P0: PlayerId = PlayerId::P0;
const P1: PlayerId = PlayerId::P1;

// ---------------------------------------------------------------------------
// Cartas reais, compiladas à mão
// ---------------------------------------------------------------------------

/// Texto de oráculo de Furnace of Rath, literal (data/catalog.db, 24/08/2026).
const FURNACE_TEXT: &str = "If a source would deal damage to a permanent or player, \
it deals double that damage to that permanent or player instead.";
/// Texto de oráculo de Fiery Emancipation, literal.
const EMANCIPATION_TEXT: &str = "If a source you control would deal damage to a permanent \
or player, it deals triple that damage to that permanent or player instead.";
/// Texto de oráculo de Twinflame Tyrant, segunda linha, literal.
const TYRANT_TEXT: &str = "If a source you control would deal damage to an opponent or a \
permanent an opponent controls, it deals double that damage instead.";
/// Texto de oráculo de Solphim, Mayhem Dominus, primeira linha, literal.
const SOLPHIM_TEXT: &str = "If a source you control would deal noncombat damage to a \
permanent or player, it deals double that damage instead.";

fn with_multiplier(mut def: CardDef, m: DamageMultiplier, text: &str) -> CardDef {
    def.oracle_text = text.to_string();
    def.abilities
        .push(Ability::Keyword(Keyword::DamageMultiplier(Box::new(m))));
    def
}

/// "If a source would deal damage to a permanent or player, it deals double
/// that damage to that permanent or player instead."
///
/// Note o que **não** tem: recorte de fonte (`Filter::Any` = "uma fonte", de
/// quem quer que seja) nem recorte de alvo. É o caso mais largo da família, e o
/// que prova que o motor não confundiu "uma fonte" com "uma fonte que você
/// controla".
fn furnace_of_rath() -> CardDef {
    with_multiplier(
        enchantment_def("Furnace of Rath"),
        DamageMultiplier {
            factor: 2,
            sources: Filter::Any,
            affected_objects: Some(Filter::Any),
            affected_players: Some(PlayerRef::Each),
            kind: DamageKindScope::All,
        },
        FURNACE_TEXT,
    )
}

/// Triplo, e só para fontes do controlador.
fn fiery_emancipation() -> CardDef {
    with_multiplier(
        enchantment_def("Fiery Emancipation"),
        DamageMultiplier {
            factor: 3,
            sources: Filter::ControlledBy(PlayerRef::You),
            affected_objects: Some(Filter::Any),
            affected_players: Some(PlayerRef::Each),
            kind: DamageKindScope::All,
        },
        EMANCIPATION_TEXT,
    )
}

/// Dobro, só das suas fontes e só na direção do oponente.
fn tyrant_keyword() -> Keyword {
    Keyword::DamageMultiplier(Box::new(DamageMultiplier {
        factor: 2,
        sources: Filter::ControlledBy(PlayerRef::You),
        affected_objects: Some(Filter::ControlledBy(PlayerRef::Opponents)),
        affected_players: Some(PlayerRef::Opponents),
        kind: DamageKindScope::All,
    }))
}

fn twinflame_tyrant() -> CardDef {
    let mut def = creature_def("Twinflame Tyrant", 4, 4);
    def.oracle_text = TYRANT_TEXT.to_string();
    def.abilities.push(Ability::Keyword(tyrant_keyword()));
    def
}

/// Dobro, só das suas fontes, e **só dano que não seja de combate**.
fn solphim() -> CardDef {
    with_multiplier(
        creature_def("Solphim, Mayhem Dominus", 4, 4),
        DamageMultiplier {
            factor: 2,
            sources: Filter::ControlledBy(PlayerRef::You),
            affected_objects: Some(Filter::Any),
            affected_players: Some(PlayerRef::Each),
            kind: DamageKindScope::Noncombat,
        },
        SOLPHIM_TEXT,
    )
}

/// Humility, no recorte que interessa aqui: tira todas as habilidades das
/// criaturas. Serve para provar que o multiplicador passa pela camada 6 — é a
/// razão de ele morar em `Keyword` e não num campo solto.
fn humility_for_creatures() -> CardDef {
    let mut def = enchantment_def("Humildade de Teste");
    def.abilities.push(Ability::Static(StaticAbility {
        condition: Condition::Always,
        affects: Selector::creatures(),
        modification: StaticMod::LoseKeywords(vec![tyrant_keyword()]),
        text: "Criaturas perdem o multiplicador de dano.".to_string(),
    }));
    def
}

fn damage_cards() -> Vec<CardDef> {
    vec![
        creature_def("Urso Baunilha", 2, 2),
        creature_def("Urso Grande", 4, 4),
        furnace_of_rath(),
        fiery_emancipation(),
        twinflame_tyrant(),
        solphim(),
        humility_for_creatures(),
    ]
}

/// Manda a fonte causar `amount` de dano ao oponente, sem passar por alvo:
/// o que se mede é o multiplicador, não a escolha de alvo.
fn bolt_player(game: &mut Game, source: mtg_core::ids::ObjectId, amount: i32) {
    let mut ctx = eval_ctx(source, P0, vec![]);
    resolve::resolve_effect(
        game,
        &Effect::DealDamageToPlayer {
            amount: Value::c(amount),
            player: PlayerRef::Opponents,
        },
        &mut ctx,
    );
}

// ---------------------------------------------------------------------------
// 1. Multiplicador de dano (CR 614)
// ---------------------------------------------------------------------------

#[test]
fn sem_multiplicador_o_dano_e_o_impresso() {
    // Teste negativo, e o mais importante do arquivo: é ele que separa
    // "implementei o multiplicador" de "afrouxei o funil de dano". Se este
    // ficar vermelho, o multiplicador está pegando dano que não é dele.
    let mut game = game_with_defs(damage_cards(), passing_agents());
    let fonte = put_ready(&mut game, "Urso Baunilha", P0);

    bolt_player(&mut game, fonte, 3);

    assert_eq!(life(&game, P1), 17, "3 de dano em 20 de vida dá 17");
}

#[test]
fn furnace_of_rath_dobra_o_dano_a_jogador() {
    let mut game = game_with_defs(damage_cards(), passing_agents());
    let fonte = put_ready(&mut game, "Urso Baunilha", P0);
    put_on_battlefield(&mut game, "Furnace of Rath", P0);

    bolt_player(&mut game, fonte, 3);

    assert_eq!(
        life(&game, P1),
        14,
        "CR 614 — Furnace of Rath: 3 de dano vira 6, não 3"
    );
}

#[test]
fn furnace_of_rath_dobra_o_dano_de_combate() {
    // O multiplicador mora no funil (`damage::deal`), então precisa valer para
    // os DOIS caminhos que entram nele. Provar só o de efeito deixaria o
    // combate na condição em que os 111 equipamentos ficaram: contado e inerte.
    let mut game = game_with_defs(damage_cards(), passing_agents());
    goto_step(&mut game, Step::DeclareAttackers);
    let atacante = put_ready(&mut game, "Urso Grande", P0);
    put_on_battlefield(&mut game, "Furnace of Rath", P0);
    combat::declare_attackers(&mut game, &[(atacante, Defender::Player(P1))]);

    combat::combat_damage_step(&mut game, false);

    assert_eq!(
        life(&game, P1),
        12,
        "CR 510.2 + CR 614 — o 4/4 causa 8, não 4"
    );
}

#[test]
fn furnace_of_rath_dobra_o_dano_do_oponente_tambem() {
    // "Uma fonte", sem dono. Um motor que tenha lido `Filter::Any` como "minhas
    // fontes" passa nos outros testes e falha só aqui — e Furnace of Rath é
    // simétrica de propósito, é o que a carta é.
    let mut game = game_with_defs(damage_cards(), passing_agents());
    let fonte_do_oponente = put_ready(&mut game, "Urso Baunilha", P1);
    put_on_battlefield(&mut game, "Furnace of Rath", P0);

    let mut ctx = eval_ctx(fonte_do_oponente, P1, vec![]);
    resolve::resolve_effect(
        &mut game,
        &Effect::DealDamageToPlayer {
            amount: Value::c(3),
            player: PlayerRef::Opponents,
        },
        &mut ctx,
    );

    assert_eq!(
        life(&game, P0),
        14,
        "Furnace of Rath é simétrica: dobra o dano de quem quer que seja"
    );
}

#[test]
fn fiery_emancipation_triplica_e_nao_dobra() {
    // A armadilha da família: tratar "dobrador" como bandeira booleana faria
    // esta carta dar 6 em vez de 9, e nenhum outro teste notaria.
    let mut game = game_with_defs(damage_cards(), passing_agents());
    let fonte = put_ready(&mut game, "Urso Baunilha", P0);
    put_on_battlefield(&mut game, "Fiery Emancipation", P0);

    bolt_player(&mut game, fonte, 3);

    assert_eq!(life(&game, P1), 11, "3 × 3 = 9 de dano, não 6");
}

#[test]
fn dois_multiplicadores_multiplicam_e_nao_somam() {
    // CR 614.5 — cada habilidade se aplica uma vez, mas ao resultado da
    // anterior. Somar os fatores daria ×4 (1+1+2) e passaria por acaso no caso
    // de dois dobradores; com dobro + triplo a soma dá ×5 e o produto dá ×6, e
    // é aí que a diferença aparece.
    let mut game = game_with_defs(damage_cards(), passing_agents());
    let fonte = put_ready(&mut game, "Urso Baunilha", P0);
    put_on_battlefield(&mut game, "Furnace of Rath", P0);
    put_on_battlefield(&mut game, "Fiery Emancipation", P0);

    bolt_player(&mut game, fonte, 2);

    assert_eq!(
        life(&game, P1),
        8,
        "2 × (2 × 3) = 12 de dano; somar os fatores daria 10"
    );
}

#[test]
fn twinflame_tyrant_nao_dobra_o_dano_que_vem_na_sua_direcao() {
    // O recorte de alvo. Um motor que ignore `affected_*` dobra este dano e
    // ainda passa em todos os testes de Furnace of Rath.
    let mut game = game_with_defs(damage_cards(), passing_agents());
    let fonte_do_oponente = put_ready(&mut game, "Urso Baunilha", P1);
    put_on_battlefield(&mut game, "Twinflame Tyrant", P0);

    let mut ctx = eval_ctx(fonte_do_oponente, P1, vec![]);
    resolve::resolve_effect(
        &mut game,
        &Effect::DealDamageToPlayer {
            amount: Value::c(3),
            player: PlayerRef::Opponents,
        },
        &mut ctx,
    );

    assert_eq!(
        life(&game, P0),
        17,
        "Twinflame Tyrant só fala do dano das SUAS fontes ao oponente"
    );
}

#[test]
fn twinflame_tyrant_dobra_o_dano_na_direcao_do_oponente() {
    let mut game = game_with_defs(damage_cards(), passing_agents());
    let fonte = put_ready(&mut game, "Urso Baunilha", P0);
    put_on_battlefield(&mut game, "Twinflame Tyrant", P0);

    bolt_player(&mut game, fonte, 3);

    assert_eq!(life(&game, P1), 14, "o lado que a carta de fato dobra");
}

#[test]
fn solphim_nao_dobra_dano_de_combate() {
    // O recorte por tipo de dano. Solphim é comandante de mesa e ataca; ler o
    // texto dele como "todo dano" dobraria o próprio combate dele.
    let mut game = game_with_defs(damage_cards(), passing_agents());
    goto_step(&mut game, Step::DeclareAttackers);
    let atacante = put_ready(&mut game, "Urso Grande", P0);
    put_on_battlefield(&mut game, "Solphim, Mayhem Dominus", P0);
    combat::declare_attackers(&mut game, &[(atacante, Defender::Player(P1))]);

    combat::combat_damage_step(&mut game, false);

    assert_eq!(
        life(&game, P1),
        16,
        "\"noncombat damage\": o 4/4 causa 4 no combate, não 8"
    );
}

#[test]
fn solphim_dobra_dano_que_nao_e_de_combate() {
    let mut game = game_with_defs(damage_cards(), passing_agents());
    let fonte = put_ready(&mut game, "Urso Baunilha", P0);
    put_on_battlefield(&mut game, "Solphim, Mayhem Dominus", P0);

    bolt_player(&mut game, fonte, 3);

    assert_eq!(life(&game, P1), 14, "dano de efeito é o que Solphim dobra");
}

#[test]
fn multiplicador_em_criatura_morre_com_a_perda_de_habilidades() {
    // Por que o multiplicador é `Keyword` e não um campo solto: ele passa pela
    // camada 6 (CR 613.1f) de graça. "Criaturas perdem todas as habilidades"
    // desliga o Twinflame Tyrant sem uma linha de código a mais.
    let mut game = game_with_defs(damage_cards(), passing_agents());
    let fonte = put_ready(&mut game, "Urso Baunilha", P0);
    let tirano = put_on_battlefield(&mut game, "Twinflame Tyrant", P0);
    put_on_battlefield(&mut game, "Humildade de Teste", P1);
    assert!(
        !has_keyword(&game, tirano, &tyrant_keyword()),
        "pré-condição: a camada 6 tirou o multiplicador do Tirano"
    );

    bolt_player(&mut game, fonte, 3);

    assert_eq!(
        life(&game, P1),
        17,
        "CR 613.1f — sem a habilidade, não há multiplicador"
    );
}

#[test]
fn multiplicador_marca_dano_dobrado_na_criatura() {
    // O outro alvo possível. `affected_objects` e `affected_players` são campos
    // distintos e um motor pode ligar só um dos dois.
    let mut game = game_with_defs(damage_cards(), passing_agents());
    let fonte = put_ready(&mut game, "Urso Baunilha", P0);
    let vitima = put_ready(&mut game, "Urso Grande", P1);
    put_on_battlefield(&mut game, "Furnace of Rath", P0);

    let mut ctx = eval_ctx(fonte, P0, vec![TargetChoice::Object(vitima)]);
    resolve::resolve_effect(
        &mut game,
        &Effect::DealDamage {
            amount: Value::c(2),
            target: ObjRef::Target(0),
        },
        &mut ctx,
    );

    assert_eq!(
        damage_on(&game, vitima),
        4,
        "CR 120.3 — a marca no permanente é do dano JÁ multiplicado"
    );
}

// ---------------------------------------------------------------------------
// 2. `Value::ChosenNumber` ganhou escritor
// ---------------------------------------------------------------------------

/// Heartwarming Redemption, recorte de "aquela quantidade":
/// "Discard all the cards in your hand, then draw that many cards plus one."
///
/// A armadilha está no `Value` do primeiro passo: `CardsInHandOf(You)` vale 3
/// antes do descarte e **zero** depois. Reavaliar na leitura compraria nada.
fn descarte_e_compre_aquela_quantidade() -> Effect {
    Effect::seq([
        Effect::Discard {
            count: Value::CardsInHandOf(PlayerRef::You),
            player: PlayerRef::You,
            filter: Filter::Any,
            random: false,
        },
        Effect::DrawCards {
            count: Value::ChosenNumber,
            player: PlayerRef::You,
        },
    ])
}

fn number_cards() -> Vec<CardDef> {
    vec![creature_def("Urso Baunilha", 2, 2), card_def("Papel", vec![CardType::Artifact])]
}

#[test]
fn chosen_number_guarda_o_que_o_descarte_realizou() {
    let mut game = game_with_defs(number_cards(), passing_agents());
    let fonte = put_ready(&mut game, "Urso Baunilha", P0);
    for _ in 0..3 {
        put_in_hand(&mut game, "Papel", P0);
    }
    assert_eq!(hand_size(&game, P0), 3, "pré-condição: três cartas na mão");
    let biblioteca_antes = library(&game, P0).len();

    let mut ctx = eval_ctx(fonte, P0, vec![]);
    resolve::resolve_effect(&mut game, &descarte_e_compre_aquela_quantidade(), &mut ctx);

    assert_eq!(
        hand_size(&game, P0),
        3,
        "descartou 3 e comprou 3: `ChosenNumber` guardou o número do descarte"
    );
    assert_eq!(
        library(&game, P0).len(),
        biblioteca_antes - 3,
        "as três compras saíram da biblioteca de verdade"
    );
    assert_eq!(ctx.chosen_number, 3, "o contexto ficou com o número produzido");
}

#[test]
fn chosen_number_e_o_realizado_e_nao_o_pedido() {
    // Mão vazia: o pedido continua sendo "todas as cartas da sua mão", e o
    // realizado é zero. Guardar o pedido faria a mágica comprar do nada.
    let mut game = game_with_defs(number_cards(), passing_agents());
    let fonte = put_ready(&mut game, "Urso Baunilha", P0);
    assert_eq!(hand_size(&game, P0), 0, "pré-condição: mão vazia");
    let biblioteca_antes = library(&game, P0).len();

    let mut ctx = eval_ctx(fonte, P0, vec![]);
    resolve::resolve_effect(&mut game, &descarte_e_compre_aquela_quantidade(), &mut ctx);

    assert_eq!(hand_size(&game, P0), 0, "nada descartado, nada comprado");
    assert_eq!(library(&game, P0).len(), biblioteca_antes, "biblioteca intacta");
}

#[test]
fn chosen_number_sem_passo_produtor_vale_zero() {
    // Teste negativo: `ChosenNumber` não pode virar "um número qualquer que
    // sobrou". Sem produtor antes dele, é zero, e o efeito não acontece.
    let mut game = game_with_defs(number_cards(), passing_agents());
    let fonte = put_ready(&mut game, "Urso Baunilha", P0);
    let biblioteca_antes = library(&game, P0).len();

    let mut ctx = eval_ctx(fonte, P0, vec![]);
    resolve::resolve_effect(
        &mut game,
        &Effect::DrawCards {
            count: Value::ChosenNumber,
            player: PlayerRef::You,
        },
        &mut ctx,
    );

    assert_eq!(library(&game, P0).len(), biblioteca_antes, "nenhuma compra");
}

#[test]
fn chosen_number_atravessa_dano_e_vida() {
    // "cause N de dano ... você ganha aquele tanto de vida" — o outro sintagma
    // da família ("that much", não "that many").
    let mut game = game_with_defs(number_cards(), passing_agents());
    let fonte = put_ready(&mut game, "Urso Baunilha", P0);
    set_life(&mut game, P0, 10);

    let mut ctx = eval_ctx(fonte, P0, vec![]);
    resolve::resolve_effect(
        &mut game,
        &Effect::seq([
            Effect::DealDamageToPlayer {
                amount: Value::c(4),
                player: PlayerRef::Opponents,
            },
            Effect::GainLife {
                amount: Value::ChosenNumber,
                player: PlayerRef::You,
            },
        ]),
        &mut ctx,
    );

    assert_eq!(life(&game, P1), 16, "os 4 de dano");
    assert_eq!(life(&game, P0), 14, "e os mesmos 4 de vida");
}

// ---------------------------------------------------------------------------
// 3. `PlayerRef::TriggerPlayer` ganhou leitor
// ---------------------------------------------------------------------------

/// Aniquilador 2, como o texto de oráculo o descreve: "Whenever this creature
/// attacks, defending player sacrifices two permanents."
fn aniquilador() -> CardDef {
    let mut def = creature_def("Aniquilador de Teste", 3, 3);
    def.abilities.push(Ability::Triggered(TriggeredAbility {
        trigger: TriggerCondition::Attacks(Selector::battlefield(Filter::IsSelf)),
        intervening_if: Condition::Always,
        targets: Vec::new(),
        effect: Effect::Sacrifice {
            player: PlayerRef::TriggerPlayer,
            count: Value::c(2),
            filter: Filter::Any,
        },
        optional: false,
        once_per_turn: false,
        triggers_from_graveyard: false,
        text: "Whenever this creature attacks, defending player sacrifices two permanents."
            .to_string(),
    }));
    def
}

fn seat_cards() -> Vec<CardDef> {
    vec![
        aniquilador(),
        creature_def("Urso Baunilha", 2, 2),
        card_def("Papel", vec![CardType::Artifact]),
    ]
}

/// Mesa de quatro. É a única montagem em que `TriggerPlayer` e `Opponents`
/// dão respostas diferentes — em duelo os dois coincidem, e um teste de duelo
/// passaria com a implementação errada.
fn mesa_de_quatro() -> Game {
    let mut defs = seat_cards();
    for (i, def) in defs.iter_mut().enumerate() {
        def.id = mtg_core::ids::CardDefId(i as u32);
    }
    let ids: Vec<mtg_core::ids::CardDefId> = defs.iter().map(|d| d.id).collect();
    let mut db = CardDatabase::new(defs);
    db.reindex();
    let deck: Vec<mtg_core::ids::CardDefId> = ids
        .iter()
        .flat_map(|id| std::iter::repeat_n(*id, 12))
        .collect();
    let players: Vec<PlayerConfig> = ["Alice", "Bob", "Carol", "Dave"]
        .iter()
        .map(|n| PlayerConfig::new(*n, deck.clone()))
        .collect();
    let agents: Vec<Box<dyn Agent>> = (0..4)
        .map(|i| FixedAgent::passing(&format!("bot{i}")).boxed())
        .collect();
    match Game::new(Arc::new(db), players, agents, test_config(), TEST_SEED) {
        Ok(g) => g,
        Err(e) => panic!("mesa de quatro não montou: {e}"),
    }
}

fn permanentes_de(game: &Game, player: PlayerId) -> usize {
    turn::zone_objects(game, ZoneId::BATTLEFIELD)
        .into_iter()
        .filter(|o| game.state.object(*o).is_some_and(|s| s.controller == player))
        .count()
}

#[test]
fn trigger_player_cobra_so_do_jogador_defensor() {
    let mut game = mesa_de_quatro();
    goto_step(&mut game, Step::DeclareAttackers);
    let atacante = put_ready(&mut game, "Aniquilador de Teste", P0);
    // Dois permanentes para cada oponente, para que o sacrifício de 2 seja
    // possível em qualquer um dos três — se o motor cobrar do errado, o
    // sacrifício acontece e o teste vê onde.
    for seat in [P1, PlayerId(2), PlayerId(3)] {
        put_ready(&mut game, "Papel", seat);
        put_ready(&mut game, "Papel", seat);
    }
    combat::declare_attackers(&mut game, &[(atacante, Defender::Player(P1))]);

    resolve_stack(&mut game);

    assert_eq!(
        permanentes_de(&game, P1),
        0,
        "o jogador defensor sacrificou os dois"
    );
    assert_eq!(
        permanentes_de(&game, PlayerId(2)),
        2,
        "quem não estava defendendo não perde nada — é o que `Opponents` erraria"
    );
    assert_eq!(
        permanentes_de(&game, PlayerId(3)),
        2,
        "idem para o terceiro assento"
    );
}

#[test]
fn trigger_player_sem_gatilho_nao_resolve_para_ninguem() {
    // Teste negativo: `TriggerPlayer` fora de gatilho tem de virar lista vazia,
    // não "o controlador" nem "o jogador ativo". Se virasse qualquer coisa, uma
    // mágica compilada por engano com esta referência sacrificaria do dono.
    let game = mesa_de_quatro();
    let ctx = EvalCtx { controller: P0, ..Default::default() };

    let quem = query::resolve_players(&game, &PlayerRef::TriggerPlayer, &ctx);

    assert!(quem.is_empty(), "sem contexto de gatilho não há jogador do evento");
}

// ---------------------------------------------------------------------------
// 4. Cardápio de cores restrito (Fellwar Stone, Exotic Orchard)
// ---------------------------------------------------------------------------

/// Partida com o catálogo real (`cards/lands.lua`): os terrenos daqui são os
/// mesmos que o jogo usa, não moldes de teste.
fn mana_game(agents: Vec<Box<dyn Agent>>) -> Game {
    let mut setup = Setup::with_catalog();
    let mountain = setup.id("Mountain");
    let island = setup.id("Island");
    let forest = setup.id("Forest");
    let bear = setup.add_card(creature_def("Urso Baunilha", 2, 2));
    setup.deck_both(&[mountain, island, forest, bear]);
    setup.fill(P0, mountain, 8);
    setup.fill(P1, island, 8);
    setup.build(agents)
}

fn adicione_restrito(pool: ColorPool) -> Effect {
    Effect::AddManaRestricted {
        count: Value::c(1),
        player: PlayerRef::You,
        pool,
    }
}

fn pool_total(game: &Game, player: PlayerId) -> u32 {
    game.state.players[player.index()].mana_pool.total()
}

/// "um terreno que um oponente controla" — o recorte de Fellwar Stone e Exotic
/// Orchard, escrito como o seletor que `ColorPool::CouldProduce` leva.
fn terrenos_do_oponente() -> ColorPool {
    ColorPool::CouldProduce(Selector::battlefield(Filter::HasType(CardType::Land)).opponents())
}

#[test]
fn cores_dos_terrenos_do_oponente_e_o_que_o_oponente_tem() {
    let mut game = mana_game(passing_agents());
    put_on_battlefield(&mut game, "Island", P1);
    put_on_battlefield(&mut game, "Mountain", P0);
    let fonte = put_ready(&mut game, "Urso Baunilha", P0);
    let ctx = eval_ctx(fonte, P0, vec![]);

    let cores = query::color_pool(
        &game,
        &terrenos_do_oponente(),
        &ctx,
    );

    assert!(cores.contains(Color::Blue), "a Ilha do oponente entra");
    assert!(
        !cores.contains(Color::Red),
        "a Montanha é MINHA: Fellwar Stone não lê os meus terrenos"
    );
    assert_eq!(cores.count(), 1, "uma cor só no cardápio");
}

#[test]
fn sem_terreno_do_oponente_nao_ha_mana() {
    // O caso que separa esta construção de "qualquer cor". Exotic Orchard com o
    // oponente sem terreno não produz nada — compilar como `AddManaAnyColor`
    // daria mana das cinco cores, e é exatamente o que o auditor procura.
    let mut game = mana_game(passing_agents());
    put_on_battlefield(&mut game, "Mountain", P0);
    let fonte = put_ready(&mut game, "Urso Baunilha", P0);
    let antes = pool_total(&game, P0);

    let mut ctx = eval_ctx(fonte, P0, vec![]);
    resolve::resolve_effect(
        &mut game,
        &adicione_restrito(terrenos_do_oponente()),
        &mut ctx,
    );

    assert_eq!(pool_total(&game, P0), antes, "nenhum mana adicionado");
}

#[test]
fn cardapio_de_uma_cor_nao_pergunta_e_entrega_a_cor_certa() {
    let mut game = mana_game(passing_agents());
    put_on_battlefield(&mut game, "Island", P1);
    let fonte = put_ready(&mut game, "Urso Baunilha", P0);

    let mut ctx = eval_ctx(fonte, P0, vec![]);
    resolve::resolve_effect(
        &mut game,
        &adicione_restrito(terrenos_do_oponente()),
        &mut ctx,
    );

    assert_eq!(pool_total(&game, P0), 1, "um mana entrou no pool");
    assert_eq!(
        game.state.players[P0.index()].mana_pool.get(Some(Color::Blue)),
        1,
        "e ele é azul, que é a única cor que os terrenos do oponente produzem"
    );
}

#[test]
fn cor_de_fora_do_cardapio_e_recusada() {
    // `Request::ChooseColor` não carrega o conjunto permitido, então a resposta
    // do agente é conferida na volta. Um agente que responda vermelho num
    // cardápio de azul/verde não pode produzir vermelho.
    let respondendo_vermelho = ScriptedAgent::new("teimoso", |request, legal| match request {
        Request::ChooseColor { .. } => Action::ChooseColor { color: Color::Red },
        _ => default_action(legal),
    });
    let agents: Vec<Box<dyn Agent>> = vec![
        respondendo_vermelho.boxed(),
        FixedAgent::passing("bob").boxed(),
    ];
    let mut game = mana_game(agents);
    put_on_battlefield(&mut game, "Island", P1);
    put_on_battlefield(&mut game, "Forest", P1);
    let fonte = put_ready(&mut game, "Urso Baunilha", P0);

    let mut ctx = eval_ctx(fonte, P0, vec![]);
    resolve::resolve_effect(
        &mut game,
        &adicione_restrito(terrenos_do_oponente()),
        &mut ctx,
    );

    let pool = &game.state.players[P0.index()].mana_pool;
    assert_eq!(pool.total(), 1, "um mana entrou");
    assert_eq!(
        pool.get(Some(Color::Red)),
        0,
        "e não é vermelho: a cor fora do cardápio foi recusada"
    );
}

#[test]
fn terreno_basico_e_um_recorte_que_o_seletor_sabe_escrever() {
    // O caso que obrigou `CouldProduce` a levar um `Selector` inteiro em vez de
    // um `PlayerRef`: "add one mana of any color that a BASIC land you control
    // could produce" (Star Compass). O recorte não é de dono, é de supertipo —
    // um `PlayerRef` sozinho não tem onde escrevê-lo, e compilar a carta sem o
    // "básico" daria mana que ela não produz assim que entrasse um terreno não
    // básico na mesa.
    let mut game = mana_game(passing_agents());
    // Montanha é básica; a "Ilha" do catálogo também. Para separar os dois
    // recortes é preciso um terreno NÃO básico que produza uma cor que nenhum
    // básico meu produza — aqui, o próprio bosque do oponente não entra porque
    // o recorte é "you control".
    put_on_battlefield(&mut game, "Mountain", P0);
    put_on_battlefield(&mut game, "Forest", P1);
    let fonte = put_ready(&mut game, "Urso Baunilha", P0);
    let ctx = eval_ctx(fonte, P0, vec![]);

    let basicos_meus = query::color_pool(
        &game,
        &ColorPool::CouldProduce(
            Selector::battlefield(Filter::And(vec![
                Filter::HasType(CardType::Land),
                Filter::HasSupertype(Supertype::Basic),
            ]))
            .yours(),
        ),
        &ctx,
    );

    assert!(basicos_meus.contains(Color::Red), "a Montanha básica que eu controlo entra");
    assert!(
        !basicos_meus.contains(Color::Green),
        "o Bosque é do oponente: 'you control' não o alcança"
    );
    assert_eq!(basicos_meus.count(), 1, "uma cor só");
}

#[test]
fn nao_basico_fica_de_fora_do_recorte_de_basico() {
    // Teste negativo do de cima: com o filtro de supertipo, um terreno NÃO
    // básico não pode contribuir com cor. Sem ele, contribuiria — e é
    // exatamente a diferença que o `Selector` existe para carregar.
    let mut game = mana_game(passing_agents());
    put_on_battlefield(&mut game, "Mountain", P0);
    let fonte = put_ready(&mut game, "Urso Baunilha", P0);
    let ctx = eval_ctx(fonte, P0, vec![]);

    let so_nao_basicos = query::color_pool(
        &game,
        &ColorPool::CouldProduce(
            Selector::battlefield(Filter::And(vec![
                Filter::HasType(CardType::Land),
                Filter::Not(Box::new(Filter::HasSupertype(Supertype::Basic))),
            ]))
            .yours(),
        ),
        &ctx,
    );

    assert!(
        so_nao_basicos.is_colorless(),
        "só tenho Montanha, que é básica: o recorte de não-básico não pega nada"
    );
}

#[test]
fn cores_de_objetos_leem_a_cor_e_nao_a_producao() {
    // Mox Amber: "any color among legendary creatures and planeswalkers you
    // control" — a cor é característica do permanente, não o que ele produz.
    let mut game = mana_game(passing_agents());
    put_on_battlefield(&mut game, "Forest", P0);
    let fonte = put_ready(&mut game, "Urso Baunilha", P0);
    let ctx = eval_ctx(fonte, P0, vec![]);

    let cores = query::color_pool(
        &game,
        &ColorPool::ColorsOf(Selector::battlefield(Filter::HasType(CardType::Land)).yours()),
        &ctx,
    );

    assert!(
        cores.is_colorless(),
        "terreno é incolor (CR 105.2a): produzir verde não o torna verde"
    );
}
