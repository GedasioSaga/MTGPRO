//! `mtg-server` como biblioteca — o mesmo servidor que o binário sobe, mas
//! embutível em outro processo.
//!
//! Existe por causa do app desktop (`web/src-tauri`): empacotar o servidor como
//! executável separado exigiria gerenciar processo filho, porta e encerramento
//! órfão. Rodando no mesmo processo, a janela fecha e o servidor morre junto,
//! sem supervisão.
//!
//! O binário em `main.rs` é um consumidor desta biblioteca como outro qualquer.
//! Nenhuma regra de jogo mora aqui: ver `docs/ENGINE_CONTRACT.md`, seção
//! "Protocolo de rede".

// Público porque o app desktop prepara o ambiente do Forge (`ambiente`)
// antes de o servidor subir, como já faz com a cópia do banco.
pub mod atualiza_cartas;
mod bot;
// `human` e `sim` são públicos pelo mesmo motivo de `catalog`/`protocol`
// abaixo, e por mais um: `bin/mesa-manual.rs` (o binário de mesa manual desta
// tarefa) precisa de `sim::{Seat, TableRequest, run_table_blocking, MIN_SEATS,
// MAX_SEATS}` e de `human::{LigacaoHumana, Resposta}` para ligar um assento ao
// stdin/stdout em vez de a um WebSocket. Um binário do MESMO pacote enxerga
// esta biblioteca como uma dependência externa qualquer — só o que é `pub`
// aqui atravessa a fronteira, `mod` sozinho não bastava.
pub mod human;
// `catalog` e `protocol` são públicos porque seus tipos aparecem na assinatura
// de `AppState` e das rotas: mantê-los privados num crate de biblioteca dispara
// `private_interfaces`.
pub mod catalog;
mod decks_forge;
// EDHREC e MTGJSON com cópia no PC (`/api/edhrec/*`, `/api/precons*`).
// Público pelo teste `tests/fontes.rs`, que exercita leitura, cache e queda
// de rede com um buscador falso, sem internet.
pub mod fontes;
// Público pelo teste de integração `tests/forge_it.rs` (feature `forge-it`),
// que roda uma partida com a JVM de verdade sem passar pelo WebSocket.
pub mod forge;
// Público pelo mesmo motivo de `forge`: `tests/laboratorio_it.rs` conduz uma
// rodada com o motor de verdade sem passar pelo HTTP.
pub mod laboratorio;
pub mod protocol;
mod routes;
pub mod sim;

use std::sync::Arc;

pub use routes::{build_router, AppState};

/// Porta padrão do servidor. `0` pede uma porta efêmera ao sistema.
pub const DEFAULT_PORT: u16 = 8787;

/// Carrega o catálogo curado, funde com o que o SQLite marca jogável
/// (`catalog::catalogo_de_partida` — é o que permite um baralho embutido
/// citar qualquer uma das cartas jogáveis do catálogo, não só a curadoria em
/// Lua) e monta o estado compartilhado.
///
/// Falhar aqui aponta o erro para o script de carta, em vez de virar 500 na
/// primeira partida.
pub fn load_state() -> Result<Arc<AppState>, mtg_cards::LoadError> {
    let (lua, decks) = catalog::load()?;
    // A curadoria de legalidade sai do catálogo LUA, não do fundido: ver
    // `AppState::com_curadas`. O fundido serve para resolver nome e expandir
    // baralho; quem diz "esta carta é legal neste formato" continua sendo o
    // índice do Scryfall, com as poucas curadas cobrindo o buraco do bulk.
    let curadas = Arc::new(lua);
    let db = catalog::catalogo_de_partida((*curadas).clone());
    Ok(Arc::new(AppState::com_curadas(Arc::new(db), decks, curadas)))
}

/// Serve até o processo acabar. O `listener` vem de fora porque quem embute
/// precisa saber a porta real **antes** de abrir a janela — com porta efêmera
/// só o `TcpListener` já ligado sabe qual foi.
pub async fn serve(
    listener: tokio::net::TcpListener,
    state: Arc<AppState>,
) -> Result<(), std::io::Error> {
    axum::serve(listener, build_router(state)).await
}
