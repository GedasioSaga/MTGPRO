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

//! CR 104.4a — empate por acordo. Três garantias:
//!   1. todos os assentos vivos aceitando, a partida empata;
//!   2. um único "não" já invalida o acordo — a mesa segue de pé;
//!   3. `Action::OfferDraw` só entra no cardápio do assento humano
//!      (`Agent::is_human`), nunca no do bot — defeito 8 de novo, porta nova.
mod common;

use common::{creature_def, default_action, game_with_defs, sim_config};

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

use mtg_core::card::CardDatabase;
use mtg_core::engine::PlayerConfig;
use mtg_core::ids::CardDefId;

use mtg_core::action::{Action, Request};
use mtg_core::engine::{cast, turn, Agent, Game};
use mtg_core::ids::PlayerId;
use mtg_core::state::GameOutcome;

/// Assento humano (`is_human` -> true, a única porta que libera
/// `Action::OfferDraw` em `enumerate_priority`) que oferece empate assim que
/// a opção aparece pela primeira vez, e passa em todas as janelas seguintes.
struct Proponente {
    ofereceu: bool,
}

impl Agent for Proponente {
    fn name(&self) -> &str {
        "proponente"
    }
    fn decide(&mut self, _game: &Game, request: &Request, legal: &[Action]) -> Action {
        if !self.ofereceu {
            if let Request::Priority { .. } = request {
                if let Some(oferta) = legal.iter().find(|a| matches!(a, Action::OfferDraw)) {
                    self.ofereceu = true;
                    return oferta.clone();
                }
            }
        }
        default_action(legal)
    }
    fn is_human(&self) -> bool {
        true
    }
}

/// O outro assento: sempre passa a vez, e responde `aceita` fixo quando o
/// motor pergunta `Agent::accepts_draw` fora do ciclo normal de decisão.
struct Respondente {
    aceita: bool,
}

impl Agent for Respondente {
    fn name(&self) -> &str {
        "respondente"
    }
    fn decide(&mut self, _game: &Game, _request: &Request, legal: &[Action]) -> Action {
        default_action(legal)
    }
    fn accepts_draw(&mut self, _game: &Game) -> bool {
        self.aceita
    }
}

fn mesa(aceita: bool) -> Game {
    let agents: Vec<Box<dyn Agent>> = vec![
        Box::new(Proponente { ofereceu: false }),
        Box::new(Respondente { aceita }),
    ];
    game_with_defs(vec![creature_def("Bicho", 1, 1)], agents)
}

#[test]
fn todos_aceitam_termina_em_empate() {
    let mut game = mesa(true);
    turn::give_priority(&mut game);
    assert_eq!(
        game.state.outcome,
        GameOutcome::Draw,
        "CR 104.4a: com o único outro assento aceitando, a partida empata"
    );
}

#[test]
fn um_recusa_partida_continua() {
    let mut game = mesa(false);
    turn::give_priority(&mut game);
    assert_eq!(
        game.state.outcome,
        GameOutcome::Ongoing,
        "CR 104.4a: um único 'não' já invalida o acordo — a mesa segue de pé"
    );
    assert!(
        !game.state.player(PlayerId::P0).has_lost && !game.state.player(PlayerId::P1).has_lost,
        "recusar uma oferta de empate não é perder a partida"
    );
}

#[test]
fn oferta_de_empate_so_existe_para_o_assento_humano() {
    let agents: Vec<Box<dyn Agent>> = vec![
        Box::new(Proponente { ofereceu: false }), // is_human() == true
        Box::new(Respondente { aceita: false }),  // is_human() == false (padrão)
    ];
    let game = game_with_defs(vec![creature_def("Bicho", 1, 1)], agents);

    let legal_humano = cast::priority_actions(&game, PlayerId::P0);
    assert!(
        legal_humano.iter().any(|a| matches!(a, Action::OfferDraw)),
        "assento humano com mais de um jogador vivo precisa ver a opção de propor empate"
    );

    let legal_bot = cast::priority_actions(&game, PlayerId::P1);
    assert!(
        !legal_bot.iter().any(|a| matches!(a, Action::OfferDraw)),
        "defeito 8: bot não deve enxergar OfferDraw — ruído puro na árvore de busca dele"
    );
}

// ---------------------------------------------------------------------------
// Mesa de quatro — o que a mesa de dois não consegue exercitar
// ---------------------------------------------------------------------------
//
// Com um único respondente, duas garantias de `resolver_oferta_de_empate`
// ficam sem prova: (1) o filtro `!p.has_lost`, que existe para não pedir voto
// a quem já saiu da partida, e (2) a saída antecipada no primeiro "não", que
// só se distingue de "perguntou a todos e juntou" quando há mais de um
// respondente na fila. Os dois testes abaixo cobrem exatamente isso.

/// Respondente que CONTA quantas vezes foi perguntado.
///
/// O agente vira `Box<dyn Agent>` dentro do `Game` e não dá para lê-lo de
/// volta, então o contador é compartilhado por `Arc`.
struct RespondenteContado {
    aceita: bool,
    vezes: Arc<AtomicUsize>,
}

impl Agent for RespondenteContado {
    fn name(&self) -> &str {
        "respondente-contado"
    }
    fn decide(&mut self, _game: &Game, _request: &Request, legal: &[Action]) -> Action {
        default_action(legal)
    }
    fn accepts_draw(&mut self, _game: &Game) -> bool {
        self.vezes.fetch_add(1, Ordering::Relaxed);
        self.aceita
    }
}

/// Mesa de quatro assentos, todos com o mesmo baralho sintético. `respostas`
/// diz, para os assentos 1..3, se aquele assento aceita o empate; devolve o
/// jogo mais os três contadores, na ordem dos assentos.
fn mesa_de_quatro(respostas: [bool; 3]) -> (Game, [Arc<AtomicUsize>; 3]) {
    let mut defs = vec![creature_def("Bicho", 1, 1)];
    defs[0].id = CardDefId(0);
    let mut db = CardDatabase::new(defs);
    db.reindex();
    let deck: Vec<CardDefId> = std::iter::repeat_n(CardDefId(0), 40).collect();

    let contadores: [Arc<AtomicUsize>; 3] = [
        Arc::new(AtomicUsize::new(0)),
        Arc::new(AtomicUsize::new(0)),
        Arc::new(AtomicUsize::new(0)),
    ];

    let mut players = Vec::with_capacity(4);
    let mut agents: Vec<Box<dyn Agent>> = Vec::with_capacity(4);
    agents.push(Box::new(Proponente { ofereceu: false }));
    for (i, aceita) in respostas.iter().enumerate() {
        agents.push(Box::new(RespondenteContado {
            aceita: *aceita,
            vezes: Arc::clone(&contadores[i]),
        }));
    }
    for seat in 0..4 {
        players.push(PlayerConfig {
            name: format!("P{seat}"),
            deck: deck.clone(),
            commander: None,
        });
    }

    let game = match Game::new(Arc::new(db), players, agents, sim_config(), 7) {
        Ok(g) => g,
        Err(err) => panic!("montagem da mesa de quatro falhou: {err}"),
    };
    (game, contadores)
}

/// CR 104.4a fala dos jogadores *na partida*. Quem já saiu não vota — e, mais
/// importante, não pode BLOQUEAR o acordo dos que ficaram. Aqui o assento 2
/// recusaria, mas já perdeu: o empate tem que sair mesmo assim, e ele nem
/// pode ter sido perguntado.
#[test]
fn assento_eliminado_nao_vota_nem_bloqueia_o_empate() {
    let (mut game, contadores) = mesa_de_quatro([true, false, true]);
    game.state.player_mut(PlayerId(2)).has_lost = true;

    assert!(
        game.resolver_oferta_de_empate(PlayerId::P0),
        "o assento 2 recusaria, mas já saiu da partida — não pode bloquear o acordo dos vivos"
    );
    assert_eq!(
        contadores[1].load(Ordering::Relaxed),
        0,
        "quem já perdeu não devia sequer ter sido perguntado"
    );
    assert_eq!(
        contadores[0].load(Ordering::Relaxed),
        1,
        "o assento 1 está vivo e tinha que ter sido perguntado uma vez"
    );
    assert_eq!(
        contadores[2].load(Ordering::Relaxed),
        1,
        "o assento 3 está vivo e tinha que ter sido perguntado uma vez"
    );
}

/// A saída antecipada: o primeiro "não" encerra a consulta. Não é economia
/// cosmética — `accepts_draw` roda a avaliação de posição do bot
/// (`mtg-ai::eval`), e perguntar a mais gente depois de já ter a resposta é
/// trabalho jogado fora numa função que roda dentro do laço de prioridade.
#[test]
fn a_consulta_para_no_primeiro_nao() {
    let (mut game, contadores) = mesa_de_quatro([true, false, true]);

    assert!(
        !game.resolver_oferta_de_empate(PlayerId::P0),
        "um 'não' no meio da fila já invalida o acordo"
    );
    assert_eq!(contadores[0].load(Ordering::Relaxed), 1, "o assento 1 aceitou — foi perguntado");
    assert_eq!(contadores[1].load(Ordering::Relaxed), 1, "o assento 2 recusou — foi perguntado");
    assert_eq!(
        contadores[2].load(Ordering::Relaxed),
        0,
        "depois do primeiro 'não' a consulta para: o assento 3 não podia ter sido perguntado"
    );
}
