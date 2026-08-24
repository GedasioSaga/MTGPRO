//! `mtg-server` — roda a simulação bot-vs-bot e transmite para a UI web.
//!
//! Binário fino: tudo que ele faz é escolher a porta, ligar o log e chamar a
//! biblioteca do mesmo crate (`lib.rs`). O app desktop em `web/src-tauri`
//! consome a mesma biblioteca — dois hospedeiros, um servidor só.

use std::net::{IpAddr, Ipv4Addr, SocketAddr};

use tracing_subscriber::EnvFilter;

#[tokio::main]
async fn main() {
    tracing_subscriber::fmt()
        .with_env_filter(EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")))
        .init();

    let state = match mtg_server::load_state() {
        Ok(state) => state,
        Err(err) => {
            // Sem catálogo não há partida: falhar aqui aponta o erro para o
            // script de carta, em vez de virar 500 no primeiro `start`.
            tracing::error!(%err, "não foi possível carregar o catálogo de cartas");
            std::process::exit(1);
        }
    };
    // Só o catálogo curado em Lua. O total do banco (curadas + importadas do
    // Scryfall) é logado por `catalog::open_store`, na montagem do router.
    tracing::info!(
        cards = state.db.cards.len(),
        decks = state.decks.len(),
        "catálogo curado (Lua) carregado"
    );

    let port = std::env::var("MTG_PORT")
        .ok()
        .and_then(|v| v.parse::<u16>().ok())
        .unwrap_or(mtg_server::DEFAULT_PORT);
    let addr = SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), port);

    let listener = match tokio::net::TcpListener::bind(addr).await {
        Ok(l) => l,
        Err(err) => {
            tracing::error!(%err, %addr, "não foi possível abrir a porta — MTG_PORT já em uso?");
            std::process::exit(1);
        }
    };
    tracing::info!(%addr, "mtg-server no ar");

    if let Err(err) = mtg_server::serve(listener, state).await {
        tracing::error!(%err, "servidor encerrou com erro");
    }
}
