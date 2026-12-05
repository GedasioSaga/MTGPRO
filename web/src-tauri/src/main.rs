//! MTGPRO desktop — hospeda o `mtg-server` dentro do processo da janela.
//!
//! Desenho, e o porquê dele: a janela aponta para `http://127.0.0.1:<porta>`,
//! servida pelo nosso próprio axum, em vez de carregar os assets pelo protocolo
//! `tauri://`. Assim a interface, a API REST e o WebSocket ficam todos na
//! **mesma origem** — nenhuma regra de CORS entra na história, e existe um só
//! caminho de execução em produção, idêntico ao que rodar `mtg-server` sozinho
//! já faz hoje. A alternativa (assets em `tauri://localhost` chamando a API em
//! `http://127.0.0.1`) exigiria afrouxar o CORS do servidor para um esquema que
//! só o desktop usa, e criaria um segundo modelo de origem para manter.
//!
//! O servidor roda no runtime que o próprio Tauri já mantém: fechar a janela
//! encerra o processo e o servidor junto, sem processo filho para supervisionar.

// Sem console atrás da janela no build de release. Em debug o console fica,
// porque é onde o log do servidor aparece.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod atualizacao;
mod recursos;

use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::path::PathBuf;

use tauri::{Manager, WebviewUrl, WebviewWindowBuilder};
use tokio::net::TcpListener;
use tracing_subscriber::EnvFilter;

/// Porta preferida. Igual à do `mtg-server` avulso, para que o log e as
/// instruções do projeto valham nos dois. Ocupada, o sistema escolhe outra —
/// a interface descobre a porta pela própria origem, então qualquer uma serve.
const PREFERRED_PORT: u16 = 8787;

/// Nome da pasta de recursos onde o bundle deposita o build do frontend.
/// Casa com a chave `bundle.resources` de `tauri.conf.json`.
const BUNDLED_WEB_DIR: &str = "web-dist";

// Ponto de entrada: se o runtime do Tauri não sobe, não há o que recuperar,
// então abortar com mensagem é o comportamento correto.
#[allow(clippy::expect_used)]
fn main() {
    tracing_subscriber::fmt()
        .with_env_filter(EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")))
        .init();

    tauri::Builder::default()
        // Atualização pelo GitHub: o plugin só aceita pacote assinado pela
        // chave cuja metade pública está em tauri.conf.json. Quem decide
        // QUANDO é a tela do menu, pelos comandos de `atualizacao.rs`.
        .plugin(tauri_plugin_updater::Builder::new().build())
        .manage(atualizacao::EstadoDaAtualizacao::default())
        .invoke_handler(tauri::generate_handler![
            atualizacao::atualizacao_procurar,
            atualizacao::atualizacao_baixar,
            atualizacao::atualizacao_instalar
        ])
        .setup(|app| {
            let dist = resolve_web_dist(app.handle());
            match &dist {
                Some(path) => {
                    tracing::info!(path = %path.display(), "frontend encontrado");
                    // O servidor lê isto para saber o que servir na raiz. Sem
                    // isto ele procuraria `web/dist` relativo ao diretório de
                    // trabalho, que num app instalado não é a raiz do repo.
                    std::env::set_var("MTG_WEB_DIST", path);
                }
                None => tracing::error!(
                    "build do frontend não encontrado — a janela vai abrir vazia. \
                     Rode `npm run build` em web/ antes de empacotar."
                ),
            }

            recursos::apontar_jar_do_forge(app.handle());
            recursos::apontar_forge_embutido(app.handle());
            recursos::preparar_ambiente_do_forge();
            // Depois do ambiente do Forge: o catálogo extra é reaplicado na
            // cópia do banco com o veredito do ambiente desta abertura.
            resolve_catalog_db(app.handle());

            let state = mtg_server::load_state()?;
            tracing::info!(
                cards = state.db.cards.len(),
                decks = state.decks.len(),
                "catálogo curado (Lua) carregado"
            );

            // Ligar o socket ANTES de abrir a janela é o que garante que a
            // primeira requisição da página não chegue a um servidor que ainda
            // não subiu — e é a única forma de saber a porta quando ela é
            // escolhida pelo sistema.
            let listener = tauri::async_runtime::block_on(bind_local())?;
            let port = listener.local_addr()?.port();
            tracing::info!(port, "servidor embutido no ar");

            tauri::async_runtime::spawn(async move {
                if let Err(err) = mtg_server::serve(listener, state).await {
                    tracing::error!(%err, "servidor embutido encerrou com erro");
                }
            });
            // Depois do servidor, em thread de fundo: a janela não espera o
            // GitHub, e o que achar só vale na próxima abertura.
            recursos::checar_cartas_novas();

            let origem = atualizacao::origem_da_pagina(port);
            let url = origem.parse()?;

            // Antes da janela: a primeira procura de atualização da página não
            // pode chegar antes da permissão. Só esta porta, só esta janela.
            app.add_capability(atualizacao::capacidade_da_pagina(port))?;

            WebviewWindowBuilder::new(app, atualizacao::JANELA, WebviewUrl::External(url))
                .title("MTGPRO")
                .inner_size(1600.0, 900.0)
                .min_inner_size(1280.0, 720.0)
                .resizable(true)
                .build()?;

            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("falha ao iniciar o app");
}

/// Liga na porta preferida; se ela estiver ocupada, aceita qualquer porta livre.
///
/// Ocupada normalmente significa que há um `mtg-server` de desenvolvimento
/// rodando. Cair para porta efêmera deixa os dois conviverem em vez de o app
/// desktop se recusar a abrir.
async fn bind_local() -> Result<TcpListener, std::io::Error> {
    let loopback = IpAddr::V4(Ipv4Addr::LOCALHOST);
    match TcpListener::bind(SocketAddr::new(loopback, PREFERRED_PORT)).await {
        Ok(listener) => Ok(listener),
        Err(err) => {
            tracing::warn!(%err, port = PREFERRED_PORT, "porta preferida ocupada — usando porta livre");
            TcpListener::bind(SocketAddr::new(loopback, 0)).await
        }
    }
}

/// Aponta `MTG_DB_PATH` para o banco do Scryfall, se houver um.
///
/// Sem isto, `mtg-db` procura `data/catalog.db` **relativo ao diretório de
/// trabalho** — que no app é a pasta do executável, não a raiz do repositório.
/// O sintoma é silencioso e caro: a partida roda com as 174 cartas curadas em
/// vez das 32 mil importadas, e nada quebra. Foi exatamente esse o bug que o
/// projeto já tomou duas vezes; `/api/stats` é quem o denuncia.
///
/// Não achar banco nenhum é um estado legítimo — o app roda com o catálogo
/// curado e a legalidade cai na estrutural, com o aviso que `mtg-server` já
/// emite. O que não pode é achar e não usar.
///
/// Ordem: o banco que veio no instalador (via cópia de trabalho, ver
/// `recursos::banco_embutido`) antes do repositório — o app instalado é
/// autossuficiente e não muda de banco conforme a máquina tem ou não o repo.
fn resolve_catalog_db(app: &tauri::AppHandle) {
    if std::env::var_os(mtg_db::DB_PATH_ENV).is_some() {
        return; // Escolha explícita de quem rodou ganha.
    }

    let embutido = recursos::banco_embutido(app);
    let repo = repo_root().map(|root| root.join(mtg_db::DEFAULT_DB_PATH));
    let installed = app.path().app_data_dir().ok().map(|dir| dir.join("catalog.db"));

    match [embutido, repo, installed].into_iter().flatten().find(|path| path.is_file()) {
        Some(path) => {
            tracing::info!(path = %path.display(), "banco do Scryfall encontrado");
            std::env::set_var(mtg_db::DB_PATH_ENV, path);
        }
        None => tracing::warn!(
            "sem banco do Scryfall — o app roda com o catálogo curado (174 cartas). \
             Rode `cargo run -p mtg-import` para importar o catálogo completo."
        ),
    }
}

/// Raiz do repositório, deduzida do lugar deste crate em tempo de compilação
/// (`web/src-tauri` → sobe dois níveis). Só existe em build feito do repo.
fn repo_root() -> Option<PathBuf> {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).ancestors().nth(2).map(PathBuf::from)
}

/// Onde está o build do frontend, na ordem em que faz sentido procurar.
///
/// Instalado, ele vem da pasta de recursos do bundle. Rodando por `cargo run`
/// direto do repositório, não há bundle — daí a queda para o caminho do repo,
/// que é o que permite testar o app desktop sem empacotar antes.
fn resolve_web_dist(app: &tauri::AppHandle) -> Option<PathBuf> {
    let bundled = app.path().resource_dir().ok().map(|dir| dir.join(BUNDLED_WEB_DIR));
    let repo = PathBuf::from(env!("CARGO_MANIFEST_DIR")).parent().map(|web| web.join("dist"));

    [bundled, repo].into_iter().flatten().find(|path| path.is_dir())
}
