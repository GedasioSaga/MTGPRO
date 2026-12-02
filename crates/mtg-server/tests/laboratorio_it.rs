#![allow(clippy::unwrap_used, clippy::expect_used)]
#![cfg(feature = "forge-it")]
//! O Laboratório com a JVM de verdade: uma rodada de 2 mesas, conduzida pelo
//! mesmo `conduzir` das rotas, com o motor real (`MotorForge`).
//!
//! As mesas são Commander de 2 (os dois decks de Commander do catálogo), e
//! não de 4 como a tela pede: Commander de 4 bots mede 4-5 min por partida, e
//! o que este teste prova (subir a JVM, turno ao vivo, `done` com `summary`
//! tipado, as duas ao mesmo tempo, nenhuma JVM sobrando) não muda com o
//! número de assentos. O de 4 é coberto pela rodada real pelo HTTP.
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use mtg_server::forge::{AssentoForge, ConfigForge, LinhaPonte, PedidoForge};
use mtg_server::laboratorio::motor::{conduzir, travar, Conducao, MotorForge, PRAZO_DA_PARTIDA_S};
use mtg_server::laboratorio::rodada::{EstadoPartida, EstadoRodada, MesaDoLab, Registro, Rodada};
use mtg_server::protocol::Perspective;

fn config() -> ConfigForge {
    let raiz = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..").join("..");
    ConfigForge::do_ambiente_em(&raiz).unwrap_or_else(|motivo| panic!("motor do Forge indisponível: {motivo}"))
}

/// Commander de 2 com os dois decks de Commander do catálogo.
fn mesa_de_dois() -> PedidoForge {
    let assentos: Vec<AssentoForge> = mtg_cards::commander_decks()
        .into_iter()
        .take(2)
        .enumerate()
        .map(|(i, d)| AssentoForge {
            nome: format!("Bot {}", i + 1),
            humano: false,
            cartas: d.cards.iter().map(|(n, c)| LinhaPonte { name: n.clone(), count: u32::from(*c) }).collect(),
            comandantes: vec![d.commander.expect("deck de Commander sem comandante")],
        })
        .collect();
    assert_eq!(assentos.len(), 2, "o catálogo precisa de 2 decks de Commander");
    let mut pedido = PedidoForge::montar(assentos, Perspective::Spectator, 0, true);
    pedido.start.match_timeout_s = PRAZO_DA_PARTIDA_S;
    pedido
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn rodada_de_duas_mesas_com_a_jvm_de_verdade() {
    let sementes = [7u32, 8];
    let mesas: Vec<MesaDoLab> = sementes
        .iter()
        .map(|s| MesaDoLab { oponentes: vec!["Bot 2".into()], posicao: 0, semente: *s })
        .collect();
    let mut registro = Registro::default();
    let id = registro.novo_id(0);
    registro.inserir(Rodada::nova(id.clone(), &mesas, 2));
    let registro = Arc::new(Mutex::new(registro));

    let t0 = Instant::now();
    let conducao = Conducao {
        registro: Arc::clone(&registro),
        id: id.clone(),
        mesas: Arc::new(vec![mesa_de_dois(), mesa_de_dois()]),
        motor: Arc::new(MotorForge::new(config())),
    };
    tokio::time::timeout(Duration::from_secs(1_200), conduzir(conducao)).await.expect("a rodada não fechou em 20 min");

    let reg = travar(&registro);
    let r = reg.rodada(&id).unwrap();
    let json = serde_json::to_string_pretty(r).unwrap();
    eprintln!("rodada de 2 mesas em {:?}:\n{}", t0.elapsed(), &json[..json.len().min(1_500)]);
    assert_eq!(r.estado, EstadoRodada::Pronta, "{json}");
    for p in r.partidas.iter().filter(|p| p.estado == EstadoPartida::Pronta) {
        let resumo = p.resumo.as_ref().expect("pronta sem resumo");
        assert_eq!(resumo.seats.len(), 2);
        assert_eq!(p.turno, Some(resumo.turns), "o turno final é o do done");
        assert!(p.duracao_ms.is_some_and(|d| d > 0));
        assert!(resumo.seats.iter().all(|s| s.opening_hand.len() <= 7));
        if let Some(v) = resumo.winner_seat {
            assert!(resumo.seats[usize::try_from(v).unwrap()].won);
        }
    }
    assert_eq!(r.prontas(), 2);
}
