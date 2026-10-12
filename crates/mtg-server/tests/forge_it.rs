#![allow(clippy::unwrap_used, clippy::expect_used)]
//! Partida IA x IA no motor do Forge, com a JVM de verdade.
//!
//! Critério de pronto da Fase 1 (`data/ponte-forge/plano-motor-forge.md`,
//! seção 11): três sementes, cada uma termina em `done` com vencedor, todo
//! frame passa pelos tipos de `mtg_core::view`, e os eventos principais
//! aparecem. Exige Java 17, o jar (`mvn package` em `tools/forge-ponte`) e o
//! clone do Forge, por isso fica atrás de feature:
//!
//! ```text
//! cargo test --release -p mtg-server --features forge-it forge_ia_x_ia -- --nocapture
//! ```
//!
//! Os caminhos saem das mesmas variáveis do servidor (`MTG_JAVA`,
//! `MTG_FORGE_JAR`, `MTG_FORGE_ASSETS`, `MTG_FORGE_DIR`); sem elas, o jar
//! padrão é procurado a partir da raiz do repositório.
#![cfg(feature = "forge-it")]

use std::collections::BTreeSet;
use std::path::PathBuf;
use std::time::Instant;

use mtg_core::state::GameOutcome;
use mtg_server::forge::{run_partida_com_config, ConfigForge, PedidoForge};
use mtg_server::protocol::{Perspective, ServerFrame};

fn raiz_do_repo() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..").join("..")
}

/// Os eventos que o critério de pronto exige ver ao menos uma vez.
const EVENTOS_EXIGIDOS: [&str; 8] = [
    "turnStart",
    "stepChange",
    "cardMoved",
    "spellCast",
    "attackersDeclared",
    "damageToPlayer",
    "lifeChanged",
    "gameOver",
];

#[test]
fn forge_ia_x_ia() {
    let cfg = ConfigForge::resolver(|k| std::env::var_os(k), &raiz_do_repo())
        .unwrap_or_else(|motivo| panic!("motor do Forge indisponível nesta máquina: {motivo}"));
    eprintln!("java={} jar={} assets={}", cfg.java.display(), cfg.jar.display(), cfg.assets.display());

    let mut vistos: BTreeSet<String> = BTreeSet::new();
    for seed in [1u64, 2, 3] {
        let (tx, mut rx) = tokio::sync::mpsc::channel::<ServerFrame>(4096);
        let pedido = PedidoForge::ia_x_ia(seed, Perspective::Spectator);
        let cfg_da_thread = cfg.clone();
        let t0 = Instant::now();
        let partida = std::thread::spawn(move || run_partida_com_config(&cfg_da_thread, &pedido, &tx));

        let mut frames = Vec::new();
        let mut ate_init = None;
        while let Some(frame) = rx.blocking_recv() {
            if ate_init.is_none() && matches!(frame, ServerFrame::Init { .. }) {
                ate_init = Some(t0.elapsed());
            }
            frames.push(frame);
        }
        partida.join().expect("a thread da partida entrou em pânico");
        let total = t0.elapsed();

        let erros: Vec<&String> = frames
            .iter()
            .filter_map(|f| match f {
                ServerFrame::Error { message } => Some(message),
                _ => None,
            })
            .collect();
        assert!(erros.is_empty(), "seed {seed}: a partida mandou erro: {erros:?}");

        let Some(ServerFrame::Init { players, seed: semente, view }) = frames.first() else {
            panic!("seed {seed}: o 1º frame não é init");
        };
        assert_eq!(*semente, seed);
        assert_eq!(players.len(), 2);
        assert_eq!(view.players.len(), 2);

        let Some(ServerFrame::Done { outcome, turns, duration_ms }) = frames.last() else {
            panic!("seed {seed}: o último frame não é done");
        };
        assert!(matches!(outcome, GameOutcome::Winner(_)), "seed {seed}: sem vencedor: {outcome:?}");

        let mut eventos = 0usize;
        for frame in &frames[1..frames.len() - 1] {
            let ServerFrame::Events { events, .. } = frame else {
                panic!("seed {seed}: frame fora de ordem entre init e done");
            };
            eventos += events.len();
            for e in events {
                let v = serde_json::to_value(e).unwrap();
                vistos.insert(v["type"].as_str().unwrap().to_string());
            }
        }
        eprintln!(
            "seed {seed}: {outcome:?} em {turns} turnos | ate_init={:?} partida_forge={duration_ms}ms \
             total={total:?} | {} frames, {eventos} eventos",
            ate_init.unwrap_or_default(),
            frames.len()
        );
    }

    for exigido in EVENTOS_EXIGIDOS {
        assert!(vistos.contains(exigido), "evento {exigido} não apareceu em 3 partidas; vistos: {vistos:?}");
    }
}
