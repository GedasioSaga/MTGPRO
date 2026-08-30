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

//! Duas capacidades de IR desta rodada, provadas **executando** no motor:
//! ficha com habilidade própria (`TokenSpec::abilities`) e destino da busca
//! (`Effect::SearchLibrary { dest }`).
//!
//! Nenhuma das duas tem produtor ainda — o compilador de texto não as emite —,
//! então montar o tipo e olhar para ele não prova nada. Cada caso aqui manda o
//! motor rodar (pagar custo, resolver da pilha, mudar de zona) e afirma sobre o
//! estado que sobrou.
mod common;

use common::*;

use mtg_core::action::{Action, Request};
use mtg_core::card::{
    Ability, ActivatedAbility, ManaAbility, ManaProduction, TriggerCondition, TriggeredAbility,
};
use mtg_core::engine::{cast, resolve, triggers, Game};
use mtg_core::ids::{ObjectId, PlayerId};
use mtg_core::ir::{
    Condition, Cost, Effect, Filter, PlayerRef, SearchDest, Selector, TimingRestriction, TokenSpec,
    Value,
};
use mtg_core::mana::{Color, ManaSymbol};
use mtg_core::types::{CardType, Supertype, TypeLine};
use mtg_core::zone::ZoneKind;

const P0: PlayerId = PlayerId::P0;
const P1: PlayerId = PlayerId::P1;

// ---------------------------------------------------------------------------
// Fichas com corpo próprio
// ---------------------------------------------------------------------------

/// Linha de tipo de artefato com um subtipo — o corpo de Treasure e de Food.
fn artifact_line(subtype: &str) -> TypeLine {
    TypeLine {
        supertypes: Vec::new(),
        types: vec![CardType::Artifact],
        subtypes: vec![subtype.to_string()],
    }
}

/// "{T}, Sacrifice this artifact: Add one mana of any color."
fn treasure_spec() -> TokenSpec {
    TokenSpec {
        name: "Treasure".to_string(),
        type_line: artifact_line("Treasure"),
        abilities: vec![Ability::Mana(ManaAbility {
            cost: Cost::Composite(vec![Cost::Tap, Cost::Sacrifice(1, Filter::IsSelf)]),
            production: ManaProduction::AnyColor(1),
            restriction: Condition::always(),
            rider: None,
            uses_per_turn: None,
            text: "{T}, Sacrifice this artifact: Add one mana of any color.".to_string(),
        })],
        ..Default::default()
    }
}

/// "{2}, {T}, Sacrifice this artifact: You gain 3 life."
fn food_spec() -> TokenSpec {
    TokenSpec {
        name: "Food".to_string(),
        type_line: artifact_line("Food"),
        abilities: vec![Ability::Activated(ActivatedAbility {
            cost: Cost::Composite(vec![
                Cost::Mana(vec![ManaSymbol::Generic(2)]),
                Cost::Tap,
                Cost::Sacrifice(1, Filter::IsSelf),
            ]),
            targets: Vec::new(),
            effect: Effect::GainLife {
                amount: Value::c(3),
                player: PlayerRef::You,
            },
            timing: TimingRestriction::Instant,
            restriction: Condition::always(),
            uses_per_turn: None,
            loyalty_change: None,
            text: "{2}, {T}, Sacrifice this artifact: You gain 3 life.".to_string(),
        })],
        ..Default::default()
    }
}

/// Cria a ficha pelo caminho de verdade — `Effect::CreateToken` resolvido — e
/// devolve o objeto que apareceu no campo.
fn create_token(game: &mut Game, spec: TokenSpec) -> ObjectId {
    let before = battlefield(game);
    let mut ctx = eval_ctx(ObjectId::NONE, P0, Vec::new());
    resolve::resolve_effect(
        game,
        &Effect::CreateToken {
            spec,
            count: Value::c(1),
            controller: PlayerRef::You,
        },
        &mut ctx,
    );
    match battlefield(game).into_iter().find(|id| !before.contains(id)) {
        Some(id) => id,
        None => panic!("a ficha não entrou no campo de batalha"),
    }
}

/// Mesa mínima: enchimento nos dois decks e dois pântanos para P0 — o Food
/// precisa de {2} no custo, e o Treasure precisa que **nenhuma** outra fonte
/// produza a cor pedida.
fn token_scene() -> Game {
    let mut setup = Setup::empty();
    let filler = setup.add_card(creature_def("Urso de Teste", 2, 2));
    let swamp = setup.add_card(land_def("Pântano de Teste", ManaSymbol::Colored(Color::Black)));
    setup.deck(P0, &[swamp, swamp]);
    setup.fill(P0, filler, 10);
    setup.fill(P1, filler, 10);
    let mut game = setup.build_passing();
    clear_pending_events(&mut game);
    game
}

/// A ficha não tem `CardDef`: até esta rodada o motor não tinha de onde ler a
/// habilidade dela, e Treasure produzia zero mana. Aqui o custo é pago inteiro
/// — virar **e** sacrificar a própria ficha — e o mana sai da cor pedida.
#[test]
fn treasure_paga_mana_colorido_e_se_sacrifica_no_custo() {
    let mut game = token_scene();
    let treasure = create_token(&mut game, treasure_spec());
    assert!(on_battlefield(&game, treasure), "a ficha está no campo");
    assert!(
        !is_tapped(&game, treasure),
        "a ficha entra desvirada: o teste precisa do {{T}} disponível"
    );

    let cost = Cost::Mana(vec![ManaSymbol::Colored(Color::White)]);
    assert!(
        cast::can_pay(&game, P0, &cost),
        "só a ficha pode pagar {{W}}: sem a habilidade dela o custo é impagável"
    );
    if let Err(err) = cast::pay_cost(&mut game, P0, &cost, &[]) {
        panic!("pagar {{W}} com a ficha Treasure falhou: {err}");
    }

    assert!(
        game.state.stack.is_empty(),
        "CR 605.3a — habilidade de mana não usa a pilha"
    );
    assert!(
        !on_battlefield(&game, treasure),
        "CR 111.7 — a ficha foi sacrificada como custo e deixou de existir"
    );
    assert_eq!(
        game.state.player(P0).mana_pool.total(),
        0,
        "o mana produzido foi todo consumido pelo custo"
    );
}

/// Sem a habilidade no `TokenSpec` a mesma cena não paga nada. É o controle do
/// teste acima: prova que quem pagou foi a habilidade da ficha, e não outra
/// fonte de mana que a montagem tivesse deixado passar.
#[test]
fn ficha_sem_habilidade_nao_produz_mana() {
    let mut game = token_scene();
    let spec = TokenSpec {
        name: "Treasure".to_string(),
        type_line: artifact_line("Treasure"),
        ..Default::default()
    };
    let inert = create_token(&mut game, spec);
    assert!(on_battlefield(&game, inert), "a ficha inerte está no campo");

    let cost = Cost::Mana(vec![ManaSymbol::Colored(Color::White)]);
    assert!(
        !cast::can_pay(&game, P0, &cost),
        "ficha sem corpo não produz mana nenhum"
    );
}

/// CR 602.2a — a habilidade existe na pilha independente da fonte. O custo do
/// Food sacrifica a própria ficha, então quando a habilidade resolve a fonte já
/// não existe: se o motor lesse o corpo dela do campo, a vida não subiria.
#[test]
fn food_ganha_vida_mesmo_com_a_ficha_ja_sacrificada() {
    let mut game = token_scene();
    put_ready(&mut game, "Pântano de Teste", P0);
    put_ready(&mut game, "Pântano de Teste", P0);
    let food = create_token(&mut game, food_spec());
    let life_before = life(&game, P0);

    let action = Action::ActivateAbility {
        source: food,
        index: 0,
        targets: Vec::new(),
        x: 0,
        mana_plan: Vec::new(),
    };
    assert!(
        cast::priority_actions(&game, P0).contains(&action),
        "a habilidade da ficha tem de ser oferecida como ação"
    );
    if let Err(err) = cast::execute(&mut game, P0, action) {
        panic!("ativar a habilidade da ficha Food falhou: {err}");
    }

    assert!(
        !on_battlefield(&game, food),
        "CR 601.2h — o sacrifício é custo: a ficha some na ativação"
    );
    assert_eq!(
        game.state.stack.len(),
        1,
        "a habilidade ficou na pilha depois de a fonte sumir"
    );

    resolve_stack(&mut game);
    assert_eq!(
        life(&game, P0),
        life_before + 3,
        "a habilidade da ficha resolveu e deu os 3 pontos de vida"
    );
}

/// CUIDADO 1 da rodada 16 (30/08/2026): "this token", quando a carta cita uma
/// habilidade entre aspas para a ficha que acabou de criar
/// (`compile::token_body::parse_quoted_ability`), tem de virar autorreferência
/// à PRÓPRIA FICHA — nunca à carta que a criou. Cena adversarial: um
/// permanente distinto (o "urso", representando a fonte) fica no campo ao
/// lado da ficha. Se o compilador tivesse resolvido "this token" contra a
/// fonte do efeito em vez de contra a ficha, pagar o custo sacrificaria o
/// permanente errado — e é exatamente isso que a última asserção pega.
#[test]
fn ficha_com_mana_ability_citada_sacrifica_a_propria_ficha_nao_a_fonte() {
    let mut game = token_scene();
    let fonte = put_ready(&mut game, "Urso de Teste", P0);
    // Mesma forma que `token_body::parse_quoted_ability` produz para
    // "Create a 0/1 colorless Eldrazi Spawn creature token with "Sacrifice
    // this token: Add {C}."" — provado por
    // `compile::tests::ficha_com_habilidade_de_mana_citada_vira_ability_mana`.
    let spec = TokenSpec {
        name: "Eldrazi Spawn".to_string(),
        type_line: TypeLine {
            supertypes: Vec::new(),
            types: vec![CardType::Creature],
            subtypes: vec!["Eldrazi".to_string(), "Spawn".to_string()],
        },
        power: 0,
        toughness: 1,
        abilities: vec![Ability::Mana(ManaAbility {
            cost: Cost::Sacrifice(1, Filter::IsSelf),
            production: ManaProduction::Fixed(vec![ManaSymbol::Colorless]),
            restriction: Condition::always(),
            rider: None,
            uses_per_turn: None,
            text: "Sacrifice this token: Add {C}.".to_string(),
        })],
        ..Default::default()
    };
    let token = create_token(&mut game, spec);
    assert!(on_battlefield(&game, fonte), "a fonte está no campo antes de pagar");
    assert!(on_battlefield(&game, token), "a ficha está no campo antes de pagar");

    let cost = Cost::Mana(vec![ManaSymbol::Colorless]);
    assert!(cast::can_pay(&game, P0, &cost), "só a ficha produz {{C}} nesta cena");
    if let Err(err) = cast::pay_cost(&mut game, P0, &cost, &[]) {
        panic!("pagar {{C}} com a ficha falhou: {err}");
    }

    assert!(!on_battlefield(&game, token), "a ficha foi sacrificada como custo");
    assert!(
        on_battlefield(&game, fonte),
        "a fonte (o urso) não pode ter sido sacrificada no lugar da ficha"
    );
}

/// O funil de habilidades vale para **todo** tipo de habilidade, não só para as
/// duas que Treasure e Food usam. Sem isto um produtor poderia emitir ficha com
/// gatilho e o motor a ignoraria em silêncio — o modo de falhar que este projeto
/// não aceita.
#[test]
fn ficha_com_gatilho_de_entrada_dispara() {
    let mut game = token_scene();
    let spec = TokenSpec {
        name: "Sentinela".to_string(),
        type_line: TypeLine {
            supertypes: Vec::new(),
            types: vec![CardType::Creature],
            subtypes: vec!["Soldier".to_string()],
        },
        power: 1,
        toughness: 1,
        abilities: vec![Ability::Triggered(TriggeredAbility {
            trigger: TriggerCondition::EntersBattlefield(Selector::creatures()),
            intervening_if: Condition::always(),
            targets: Vec::new(),
            effect: Effect::GainLife {
                amount: Value::c(2),
                player: PlayerRef::You,
            },
            optional: false,
            once_per_turn: false,
            triggers_from_graveyard: false,
            text: "Quando esta ficha entra no campo, ganhe 2 pontos de vida.".to_string(),
        })],
        ..Default::default()
    };
    let life_before = life(&game, P0);

    create_token(&mut game, spec);
    triggers::collect(&mut game);
    resolve_stack(&mut game);

    assert_eq!(
        life(&game, P0),
        life_before + 2,
        "o gatilho impresso na ficha disparou e resolveu"
    );
}

// ---------------------------------------------------------------------------
// Destino da busca
// ---------------------------------------------------------------------------

/// Biblioteca de P0 com básicos e enchimento não-básico, para o filtro ter o
/// que descartar. Devolve também o registro do que o agente escolheu: afirmar
/// sobre o **objeto** escolhido, e não sobre o nome, é o que impede o teste de
/// passar por acaso quando o destino não faz nada.
fn search_scene() -> (Game, Log<ObjectId>) {
    let mut setup = Setup::empty();
    let mut forest = land_def("Forest", ManaSymbol::Colored(Color::Green));
    forest.type_line.supertypes = vec![Supertype::Basic];
    let basic = setup.add_card(forest);
    let filler = setup.add_card(creature_def("Urso de Teste", 2, 2));
    setup.fill(P0, basic, 10);
    setup.fill(P0, filler, 10);
    setup.fill(P1, filler, 10);

    // O motor pergunta o que pegar; sem escolher, `ask_select` aceita o mínimo
    // (zero) e a busca não acharia nada.
    let picked = log::<ObjectId>();
    let record = picked.clone();
    let agents = vec![
        ScriptedAgent::new("A", move |request, legal| {
            if let Request::SelectObjects { candidates, .. } = request {
                if let Some(first) = candidates.first() {
                    let choice = Action::SelectObjects { objects: vec![*first] };
                    if legal.contains(&choice) {
                        push_log(&record, *first);
                        return choice;
                    }
                }
            }
            default_action(legal)
        })
        .boxed(),
        FixedAgent::passing("B").boxed(),
    ];
    let mut game = setup.build(agents);
    clear_pending_events(&mut game);
    (game, picked)
}

/// O objeto que o agente pegou na biblioteca. Sem ele o teste só saberia dizer
/// "alguma Forest apareceu", o que uma busca quebrada também satisfaria.
fn chosen(picked: &Log<ObjectId>) -> ObjectId {
    match read_log(picked).first().copied() {
        Some(id) => id,
        None => panic!("o motor nunca perguntou o que pegar: a busca não rodou"),
    }
}

fn basic_land_filter() -> Filter {
    Filter::And(vec![
        Filter::HasSupertype(Supertype::Basic),
        Filter::HasType(CardType::Land),
    ])
}

fn search_for_basic(game: &mut Game, dest: SearchDest) {
    let mut ctx = eval_ctx(ObjectId::NONE, P0, Vec::new());
    resolve::resolve_effect(
        game,
        &Effect::SearchLibrary {
            count: Value::c(1),
            filter: basic_land_filter(),
            player: PlayerRef::You,
            dest,
        },
        &mut ctx,
    );
}

/// "Search your library for a basic land card, put it onto the battlefield
/// tapped, then shuffle" — o texto mais repetido do jogo depois de terra
/// básica. Até esta rodada `SearchLibrary` só sabia mão ou campo desvirado, e
/// um Rampant Growth desvirado seria carta melhor que a impressa.
#[test]
fn busca_poe_o_terreno_no_campo_virado() {
    let (mut game, picked) = search_scene();
    let before = battlefield(&game);

    search_for_basic(&mut game, SearchDest::Battlefield { tapped: true });

    let found = chosen(&picked);
    assert!(
        !before.contains(&found) && on_battlefield(&game, found),
        "o terreno escolhido está no campo de batalha"
    );
    assert_eq!(
        game.card_name(found),
        "Forest",
        "o que entrou foi o terreno básico procurado"
    );
    assert!(
        is_tapped(&game, found),
        "CR 614.12 — o terreno entra virado, não vira depois de entrar"
    );
}

/// O mesmo destino sem a cláusula "virado" continua entrando desvirado: o
/// booleano do destino é a diferença entre Rampant Growth e uma carta melhor.
#[test]
fn busca_para_o_campo_sem_a_clausula_entra_desvirada() {
    let (mut game, picked) = search_scene();

    search_for_basic(&mut game, SearchDest::Battlefield { tapped: false });

    let found = chosen(&picked);
    assert!(on_battlefield(&game, found), "o terreno escolhido entrou");
    assert!(!is_tapped(&game, found), "sem a cláusula, entra desvirado");
}

#[test]
fn busca_para_o_cemiterio_leva_a_carta_ao_cemiterio() {
    let (mut game, picked) = search_scene();
    let before = graveyard(&game, P0).len();

    search_for_basic(&mut game, SearchDest::Graveyard);

    let found = chosen(&picked);
    assert_eq!(
        graveyard(&game, P0).len(),
        before + 1,
        "uma carta a mais no cemitério"
    );
    assert!(in_graveyard(&game, found), "a carta escolhida é a que desceu");
}

/// CR 701.19c — o embaralhamento vem antes de a carta ir para o topo. Se a
/// ordem fosse a inversa, a carta achada voltaria para o meio do monte e o
/// efeito não teria feito nada observável.
#[test]
fn busca_para_o_topo_sobrevive_ao_embaralhamento() {
    let (mut game, picked) = search_scene();
    let size_before = library(&game, P0).len();

    search_for_basic(&mut game, SearchDest::TopOfLibrary);

    let found = chosen(&picked);
    let library_after = library(&game, P0);
    assert_eq!(
        library_after.len(),
        size_before,
        "a carta continua na biblioteca: o destino é o topo dela"
    );
    assert_eq!(
        library_after.first().copied(),
        Some(found),
        "a escolhida ficou no topo; pô-la lá antes de embaralhar a devolveria ao monte"
    );
    assert_eq!(zone_of(&game, found).kind, ZoneKind::Library);
}

/// Mão continua funcionando como antes: é o destino que o compilador já emite
/// hoje, e a troca de `to_hand: bool` por `SearchDest` não pode tê-lo mexido.
#[test]
fn busca_para_a_mao_continua_igual() {
    let (mut game, picked) = search_scene();
    let before = hand_size(&game, P0);

    search_for_basic(&mut game, SearchDest::Hand);

    let found = chosen(&picked);
    assert_eq!(hand_size(&game, P0), before + 1, "uma carta a mais na mão");
    assert!(
        in_zone(&game, found, ZoneKind::Hand),
        "a escolhida foi para a mão"
    );
}
