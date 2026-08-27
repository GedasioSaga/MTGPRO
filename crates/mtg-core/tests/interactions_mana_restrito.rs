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

//! `ManaProduction::Restricted` — Fellwar Stone, Exotic Orchard, Reflecting
//! Pool, Mox Amber como **habilidade de mana de verdade** (CR 605.1a), e não
//! como efeito que resolve na pilha.
//!
//! ## O que exatamente muda, e por que não é cosmético
//!
//! O motor já sabia executar `Effect::AddManaRestricted` (`engine/resolve.rs`)
//! desde 24/08/2026. Uma carta compilada assim **funciona**: o jogador ativa,
//! o efeito resolve, o mana entra no pool. O problema é que ela funciona pelo
//! caminho errado:
//!
//!   * habilidade de mana não usa a pilha e não pode ser respondida (CR 605.1a)
//!     — como habilidade ativada comum, ela passa pela pilha e pode;
//!   * e, o que dói de verdade, ela **some** de
//!     `engine/cast.rs::collect_sources`, que é a única lista que o
//!     solucionador de mana consulta. Um bot que precise de {U} para lançar uma
//!     mágica não enxerga o Fellwar Stone: para ele, aquele artefato não é
//!     fonte de mana nenhuma.
//!
//! O teste `efeito_e_invisivel_para_o_solucionador_a_habilidade_de_mana_nao`
//! aqui embaixo mede exatamente essa diferença, montando a **mesma carta** das
//! duas formas na mesma posição de jogo.
//!
//! ## As cartas são reais e são montadas à mão
//!
//! Os `CardDef` carregam o texto de oráculo **literal** do catálogo
//! (`data/catalog.db`, conferido em 24/08/2026), mas são montados aqui em vez
//! de lidos do banco: em 24/08/2026 o compilador (`crates/mtg-import/`) não
//! emite `ManaProduction::Restricted` — nenhuma das 46 cartas destas famílias
//! está com `playable=1`. Este arquivo prova **o lado do motor**: dado o IR, o
//! jogo faz a coisa certa. Nenhum teste daqui pode ser lido como "a carta virou
//! jogável"; o outro lado da costura mora em arquivo de outro dono.
mod common;

use common::*;

use mtg_core::action::{Action, ManaSourceChoice};
use mtg_core::card::{
    Ability, ActivatedAbility, CardDef, ManaAbility, ManaProduction,
};
use mtg_core::engine::{cast, query, Game};
use mtg_core::ids::PlayerId;
use mtg_core::ir::{
    ColorPool, Condition, Cost, Effect, Filter, PlayerRef, Selector, TimingRestriction, Value,
};
use mtg_core::mana::Color;
use mtg_core::types::CardType;

const P0: PlayerId = PlayerId::P0;
const P1: PlayerId = PlayerId::P1;

// ---------------------------------------------------------------------------
// Cartas reais, compiladas à mão
// ---------------------------------------------------------------------------

/// Texto de oráculo de Fellwar Stone e de Exotic Orchard, literal
/// (`data/catalog.db`, 24/08/2026). As duas cartas têm a mesma linha.
const FELLWAR_TEXT: &str =
    "{T}: Add one mana of any color that a land an opponent controls could produce.";
/// Texto de oráculo de Mox Amber, literal.
const MOX_AMBER_TEXT: &str =
    "{T}: Add one mana of any color among legendary creatures and planeswalkers you control.";

/// "um terreno que um oponente controla" — o recorte de Fellwar Stone e de
/// Exotic Orchard.
fn terrenos_do_oponente() -> ColorPool {
    ColorPool::CouldProduce(Selector::battlefield(Filter::HasType(CardType::Land)).opponents())
}

/// Fellwar Stone como **habilidade de mana** — o que o compilador deve passar a
/// emitir.
fn fellwar_habilidade_de_mana() -> CardDef {
    let mut def = blank_card("Fellwar Stone", "{2}", vec![CardType::Artifact]);
    def.oracle_text = FELLWAR_TEXT.to_string();
    def.abilities = vec![Ability::Mana(ManaAbility {
        cost: Cost::Tap,
        production: ManaProduction::Restricted { count: 1, pool: terrenos_do_oponente() },
        restriction: Condition::always(),
        rider: None,
        uses_per_turn: None,
        text: FELLWAR_TEXT.to_string(),
    })];
    def
}

/// A **mesma** carta escrita como habilidade ativada comum, que é a única forma
/// que o motor sabia representar antes desta rodada. Existe só para o teste de
/// A/B: é o "antes" da medição, e não um alvo de compilação.
fn fellwar_como_efeito() -> CardDef {
    let mut def = blank_card("Fellwar Stone", "{2}", vec![CardType::Artifact]);
    def.oracle_text = FELLWAR_TEXT.to_string();
    def.abilities = vec![Ability::Activated(ActivatedAbility {
        cost: Cost::Tap,
        targets: Vec::new(),
        effect: Effect::AddManaRestricted {
            count: Value::Const(1),
            player: PlayerRef::You,
            pool: terrenos_do_oponente(),
        },
        timing: TimingRestriction::Instant,
        restriction: Condition::always(),
        uses_per_turn: None,
        loyalty_change: None,
        text: FELLWAR_TEXT.to_string(),
    })];
    def
}

/// Exotic Orchard: mesmo cardápio de Fellwar Stone, mas é terreno. Serve ao
/// teste do par que se olha.
fn exotic_orchard() -> CardDef {
    let mut def = blank_card("Exotic Orchard", "", vec![CardType::Land]);
    def.oracle_text = FELLWAR_TEXT.to_string();
    def.abilities = vec![Ability::Mana(ManaAbility {
        cost: Cost::Tap,
        production: ManaProduction::Restricted { count: 1, pool: terrenos_do_oponente() },
        restriction: Condition::always(),
        rider: None,
        uses_per_turn: None,
        text: FELLWAR_TEXT.to_string(),
    })];
    def
}

/// Mox Amber: `ColorsOf`, não `CouldProduce` — a cor é característica do
/// permanente, não o que ele produz.
fn mox_amber() -> CardDef {
    let mut def = blank_card("Mox Amber", "", vec![CardType::Artifact]);
    def.oracle_text = MOX_AMBER_TEXT.to_string();
    def.abilities = vec![Ability::Mana(ManaAbility {
        cost: Cost::Tap,
        production: ManaProduction::Restricted {
            count: 1,
            pool: ColorPool::ColorsOf(Selector::creatures().yours()),
        },
        restriction: Condition::always(),
        rider: None,
        uses_per_turn: None,
        text: MOX_AMBER_TEXT.to_string(),
    })];
    def
}

// ---------------------------------------------------------------------------
// Montagem da partida
// ---------------------------------------------------------------------------

/// Partida com os terrenos do catálogo real (`cards/lands.lua`), a pedra do
/// jogador P0 e uma instantânea de {U} para provar o pagamento de verdade.
fn jogo_com(pedra: CardDef) -> Game {
    let mut setup = Setup::with_catalog();
    let island = setup.id("Island");
    let mountain = setup.id("Mountain");
    let pedra_id = setup.add_card(pedra);
    let orchard = setup.add_card(exotic_orchard());
    let mox = setup.add_card(mox_amber());
    let prova = setup.add_card(instant_def_costed("Prova Azul", "{U}", Effect::Nothing));
    let lenda = setup.add_card(legendary_creature_def("Lenda Verde", 2, 2));
    setup.deck_both(&[pedra_id, orchard, mox, prova, lenda]);
    setup.fill(P0, mountain, 8);
    setup.fill(P1, island, 8);
    setup.build_passing()
}

/// A instantânea de {U} aparece entre as ações legais de P0?
///
/// É a pergunta que interessa: `priority_actions` é a lista que o bot recebe, e
/// ela só contém a mágica se `solve_mana` tiver achado um plano de pagamento.
fn pode_lancar_prova_azul(game: &Game, mao: mtg_core::ids::ObjectId) -> bool {
    cast::priority_actions(game, P0)
        .iter()
        .any(|a| matches!(a, Action::CastSpell { object, .. } if *object == mao))
}

/// Lenda verde: dá verde ao cardápio de Mox Amber.
fn lenda_verde() -> CardDef {
    let mut def = legendary_creature_def("Lenda Verde", 2, 2);
    def.color_override = Some(mtg_core::mana::ColorSet::single(Color::Green));
    def
}

// ---------------------------------------------------------------------------
// A medição: efeito x habilidade de mana
// ---------------------------------------------------------------------------

#[test]
fn efeito_e_invisivel_para_o_solucionador_a_habilidade_de_mana_nao() {
    // A MESMA carta, na MESMA posição de jogo, escrita das duas formas. Só o IR
    // muda. Esta é a medição inteira desta rodada: não é que a carta "funcione"
    // ou "não funcione" — é que o bot a enxerga ou não.
    let ilha_do_oponente = |game: &mut Game| {
        put_on_battlefield(game, "Island", P1);
    };

    // --- antes: habilidade ativada comum com `Effect::AddManaRestricted` ---
    let mut antes = jogo_com(fellwar_como_efeito());
    ilha_do_oponente(&mut antes);
    put_ready(&mut antes, "Fellwar Stone", P0);
    let prova_antes = put_in_hand(&mut antes, "Prova Azul", P0);

    assert_eq!(
        cast::available_mana(&antes, P0).total,
        0,
        "como efeito, a pedra não conta como fonte de mana nenhuma"
    );
    assert!(
        !pode_lancar_prova_azul(&antes, prova_antes),
        "e o bot não consegue lançar a mágica de {{U}}: para ele não há de onde tirar azul"
    );

    // --- depois: a mesma carta como habilidade de mana ---
    let mut depois = jogo_com(fellwar_habilidade_de_mana());
    ilha_do_oponente(&mut depois);
    let pedra = put_ready(&mut depois, "Fellwar Stone", P0);
    let prova_depois = put_in_hand(&mut depois, "Prova Azul", P0);

    assert_eq!(
        cast::available_mana(&depois, P0).total,
        1,
        "como habilidade de mana, a pedra entra na conta de mana disponível"
    );
    assert!(
        pode_lancar_prova_azul(&depois, prova_depois),
        "e agora o bot lança a mágica de {{U}} pagando com a pedra"
    );

    // O pagamento acontece de verdade, e vira a pedra.
    let plano_de_mana = plano(pedra, Some(Color::Blue));
    let r = cast::execute(
        &mut depois,
        P0,
        Action::CastSpell {
            object: prova_depois,
            face: 0,
            targets: Vec::new(),
            x: 0,
            modes: Vec::new(),
            mana_plan: plano_de_mana,
        },
    );
    assert!(r.is_ok(), "o lançamento tinha de passar: {r:?}");
    assert!(
        depois.state.object(pedra).is_some_and(|o| o.tapped),
        "a pedra foi virada para pagar"
    );
}

// ---------------------------------------------------------------------------
// Cardápio vazio
// ---------------------------------------------------------------------------

#[test]
fn cardapio_vazio_nao_e_fonte_de_mana() {
    // Exotic Orchard com o oponente sem terreno na mesa. O erro que esta
    // variante existe para impedir é justamente o contrário: compilada como
    // "qualquer cor", a carta prometeria as cinco.
    let mut game = jogo_com(fellwar_habilidade_de_mana());
    put_ready(&mut game, "Fellwar Stone", P0);
    let prova = put_in_hand(&mut game, "Prova Azul", P0);

    assert_eq!(
        cast::available_mana(&game, P0).total,
        0,
        "sem terreno do oponente, a pedra não produz mana nenhum"
    );
    assert!(
        !pode_lancar_prova_azul(&game, prova),
        "e nada de {{U}}: a fonte de mana some da lista em vez de virar coringa"
    );
}

/// Custo de **zero** mana como veículo de teste.
///
/// `pay_mana` roda o plano do agente antes de resolver o resto (CR 601.2g), e
/// um custo de `{0}` não tem requisito nenhum a debitar. É o único jeito de
/// olhar o pool logo depois de a habilidade de mana produzir, sem que o
/// pagamento consuma o que ela produziu no mesmo instante.
fn custo_zero() -> Cost {
    Cost::Mana(vec![mtg_core::mana::ManaSymbol::Generic(0)])
}

fn plano(fonte: mtg_core::ids::ObjectId, cor: Option<Color>) -> Vec<ManaSourceChoice> {
    vec![ManaSourceChoice { source: fonte, ability_index: 0, color: cor }]
}

#[test]
fn cardapio_vazio_nao_poe_mana_no_pool() {
    // Caminho separado do teste acima: aqui a habilidade é ativada por um plano
    // explícito, e não pelo solucionador. `produced_mana` tem de devolver lista
    // vazia mesmo assim — senão a carta produziria mana que ela não produz por
    // um caminho que o solucionador não vigia.
    let mut game = jogo_com(fellwar_habilidade_de_mana());
    let pedra = put_ready(&mut game, "Fellwar Stone", P0);
    let antes = game.state.players[P0.index()].mana_pool.total();

    let r = cast::pay_cost(&mut game, P0, &custo_zero(), &plano(pedra, Some(Color::Blue)));

    assert!(r.is_ok(), "o custo de zero mana é pagável: {r:?}");
    assert_eq!(
        game.state.players[P0.index()].mana_pool.total(),
        antes,
        "sem terreno do oponente, nenhum mana entrou no pool"
    );
}

// ---------------------------------------------------------------------------
// O par que se olha
// ---------------------------------------------------------------------------

#[test]
fn dois_exotic_orchards_se_olham_e_nao_produzem_nada() {
    // CR 106.7 e o motivo de `producible_colors` devolver vazio para a variante
    // restrita. Se cada Orchard perguntasse a cor ao outro, isto não seria um
    // resultado errado: seria recursão infinita e estouro da pilha do processo.
    // O teste falha por travamento, não por asserção, se alguém trocar aquele
    // braço do `match` por um curinga.
    let mut game = jogo_com(fellwar_habilidade_de_mana());
    put_ready(&mut game, "Exotic Orchard", P0);
    put_ready(&mut game, "Exotic Orchard", P1);
    let prova = put_in_hand(&mut game, "Prova Azul", P0);

    assert_eq!(
        cast::available_mana(&game, P0).total,
        0,
        "o único terreno do oponente é outro Orchard, que não contribui com cor"
    );
    assert!(!pode_lancar_prova_azul(&game, prova), "nada de {{U}}");
}

#[test]
fn orchard_com_terreno_normal_do_outro_lado_produz() {
    // Positivo do teste acima: o par que se olha não produz por causa do
    // cardápio, não porque a variante esteja desligada.
    let mut game = jogo_com(fellwar_habilidade_de_mana());
    put_ready(&mut game, "Exotic Orchard", P0);
    put_on_battlefield(&mut game, "Island", P1);
    let prova = put_in_hand(&mut game, "Prova Azul", P0);

    assert_eq!(cast::available_mana(&game, P0).total, 1, "a Ilha do oponente dá o azul");
    assert!(pode_lancar_prova_azul(&game, prova), "e o {{U}} é pagável");
}

// ---------------------------------------------------------------------------
// A cor escolhida é conferida na volta
// ---------------------------------------------------------------------------

#[test]
fn cor_de_fora_do_cardapio_nao_entra_no_pool() {
    // `ManaSourceChoice::color` vem do solucionador ou do agente, e nenhum dos
    // dois está obrigado a respeitar o cardápio. Um plano pedindo vermelho num
    // cardápio de azul não pode produzir vermelho.
    let mut game = jogo_com(fellwar_habilidade_de_mana());
    let pedra = put_ready(&mut game, "Fellwar Stone", P0);
    put_on_battlefield(&mut game, "Island", P1);

    let r = cast::pay_cost(&mut game, P0, &custo_zero(), &plano(pedra, Some(Color::Red)));

    assert!(r.is_ok(), "o custo de zero mana é pagável: {r:?}");
    let pool = &game.state.players[P0.index()].mana_pool;
    assert_eq!(pool.get(Some(Color::Red)), 0, "vermelho não está no cardápio");
    assert_eq!(
        pool.get(Some(Color::Blue)),
        1,
        "e a escolha caiu no azul, que é o cardápio inteiro"
    );
}

#[test]
fn plano_sem_cor_escolhe_dentro_do_cardapio() {
    // Positivo do de cima pelo outro lado: `color: None` (o agente não opinou)
    // também não pode virar "qualquer cor".
    let mut game = jogo_com(fellwar_habilidade_de_mana());
    let pedra = put_ready(&mut game, "Fellwar Stone", P0);
    put_on_battlefield(&mut game, "Island", P1);

    let r = cast::pay_cost(&mut game, P0, &custo_zero(), &plano(pedra, None));

    assert!(r.is_ok(), "{r:?}");
    let pool = &game.state.players[P0.index()].mana_pool;
    assert_eq!(pool.total(), 1, "um mana entrou");
    assert_eq!(pool.get(Some(Color::Blue)), 1, "e ele é azul");
}

// ---------------------------------------------------------------------------
// Mox Amber: cor do permanente, não a produção dele
// ---------------------------------------------------------------------------

#[test]
fn mox_amber_le_a_cor_da_lenda_e_nao_a_producao_do_terreno() {
    let mut setup = Setup::with_catalog();
    let mountain = setup.id("Mountain");
    let mox = setup.add_card(mox_amber());
    let lenda = setup.add_card(lenda_verde());
    let prova = setup.add_card(instant_def_costed("Prova Verde", "{G}", Effect::Nothing));
    setup.deck_both(&[mox, lenda, prova]);
    setup.fill(P0, mountain, 8);
    setup.fill(P1, mountain, 8);
    let mut game = setup.build_passing();

    put_ready(&mut game, "Mox Amber", P0);
    // Uma Montanha na mesa produz vermelho, mas é incolor (CR 105.2a): o Mox
    // não pode ler nada dela. Este é o negativo que separa `ColorsOf` de
    // `CouldProduce`.
    put_ready(&mut game, "Mountain", P0);
    assert_eq!(
        cast::available_mana(&game, P0).by_color[Color::Red.index()],
        1,
        "a Montanha produz vermelho sozinha; o Mox não acrescenta nada"
    );

    put_ready(&mut game, "Lenda Verde", P0);
    assert_eq!(
        cast::available_mana(&game, P0).by_color[Color::Green.index()],
        1,
        "com a lenda verde na mesa, o Mox passa a ser uma fonte de verde"
    );
}

// ---------------------------------------------------------------------------
// Negativo do lado de `query`
// ---------------------------------------------------------------------------

#[test]
fn producao_restrita_nao_contribui_cor_para_quem_pergunta() {
    // O braço `Restricted { .. } => {}` de `producible_colors`, medido pela
    // porta da frente: um Fellwar Stone do oponente não dá cor nenhuma ao
    // cardápio de outra carta restrita.
    let mut game = jogo_com(fellwar_habilidade_de_mana());
    let meu = put_ready(&mut game, "Exotic Orchard", P0);
    put_ready(&mut game, "Exotic Orchard", P1);
    put_on_battlefield(&mut game, "Island", P1);
    let ctx = eval_ctx(meu, P0, vec![]);

    let cores = query::color_pool(&game, &terrenos_do_oponente(), &ctx);

    assert!(cores.contains(Color::Blue), "a Ilha do oponente entra");
    assert_eq!(
        cores.count(),
        1,
        "e só ela: o Exotic Orchard do oponente não contribui com cor nenhuma"
    );
}
