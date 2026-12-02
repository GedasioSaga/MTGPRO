//! Fontes públicas de deck de Commander, com cópia no PC.
//!
//! Aprovado pelo usuário em 02/12/2026: o servidor consulta **só** dois hosts
//! e guarda o que baixou em `data/cache/` (ignorado pelo git):
//!
//! - `json.edhrec.com` — cartas populares de cada comandante e o deck médio;
//! - `mtgjson.com` — a lista dos decks prontos de Commander e cada deck.
//!
//! Do PC só sai o nome do comandante (como slug) ou o nome do arquivo do deck.
//!
//! Rotas (o contrato que a tela usa):
//!
//! - `GET /api/edhrec/comandante?nome=<nome>` →
//!   `{"comandante", "slug", "decks", "cartas": [{"nome", "inclusao",
//!   "sinergia", "categoria"}], "atualizadoEm", "daCache"}`
//! - `GET /api/edhrec/deck-medio?nome=<nome>` →
//!   `{"comandante", "cartas": [{"nome", "quantidade"}], "atualizadoEm",
//!   "daCache"}`
//! - `GET /api/precons` → `{"decks": [{"arquivo", "nome", "colecao",
//!   "data"}], "atualizadoEm", "daCache"}`, só `Commander Deck`, mais
//!   recentes primeiro
//! - `GET /api/precons/<arquivo>` → `{"nome", "comandantes": [...],
//!   "cartas": [{"nome", "quantidade"}]}`
//!
//! Erro: `{"error": "<mensagem em português>"}` com 400 (parâmetro
//! inválido), 404 (a fonte não tem) ou 503 (sem rede e sem cópia).
//!
//! - [`slug`]: nome do comandante → slug do EDHREC (a regra está lá);
//! - [`rede`]: os dois hosts, teto, timeout, User-Agent, uma requisição por
//!   segundo por host;
//! - [`cache`]: a cópia em disco e a validade;
//! - [`edhrec`] / [`mtgjson`]: leitura tolerante dos JSON, sem I/O;
//! - [`servico`]: cópia fresca → rede → cópia velha.
use std::collections::HashMap;
use std::sync::Arc;

use axum::extract::rejection::QueryRejection;
use axum::extract::{Path as UrlPath, Query, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::{Json, Router};
use serde::{Deserialize, Serialize};
use serde_json::Value;

pub mod cache;
pub mod edhrec;
pub mod mtgjson;
pub mod rede;
pub mod servico;
pub mod slug;

pub use servico::{FalhaDoPedido, Fontes, Servido};

/// Uma carta e quantas cópias (deck médio e deck pronto).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CartaComQuantidade {
    pub nome: String,
    pub quantidade: u32,
}

/// Junta cartas por nome, na ordem em que aparecem, somando as cópias (o
/// MTGJSON lista o mesmo básico em mais de uma linha, uma por arte).
#[derive(Default)]
struct Somador {
    cartas: Vec<CartaComQuantidade>,
    posicao: HashMap<String, usize>,
}

impl Somador {
    fn somar(&mut self, nome: &str, quantidade: u32) {
        let nome = nome.trim();
        if nome.is_empty() || quantidade == 0 {
            return;
        }
        match self.posicao.get(nome).and_then(|&i| self.cartas.get_mut(i)) {
            // Contagem de cópias que para no teto: saturar é a resposta certa
            // (o valor não entra em conta nenhuma depois).
            Some(carta) => carta.quantidade = carta.quantidade.saturating_add(quantidade),
            None => {
                self.posicao.insert(nome.to_string(), self.cartas.len());
                self.cartas.push(CartaComQuantidade { nome: nome.to_string(), quantidade });
            }
        }
    }

    fn vazio(&self) -> bool {
        self.cartas.is_empty()
    }

    fn cartas(self) -> Vec<CartaComQuantidade> {
        self.cartas
    }
}

/// O texto de `campo` em `objeto`, aparado, ou `""` (campo ausente, nulo ou
/// de outro tipo).
fn texto<'a>(objeto: &'a Value, campo: &str) -> &'a str {
    objeto.get(campo).and_then(Value::as_str).map(str::trim).unwrap_or_default()
}

pub fn rotas(fontes: Arc<Fontes>) -> Router {
    Router::new()
        .route("/api/edhrec/comandante", get(comandante))
        .route("/api/edhrec/deck-medio", get(deck_medio))
        .route("/api/precons", get(precons))
        .route("/api/precons/:arquivo", get(precon))
        .with_state(fontes)
}

#[derive(Debug, Deserialize)]
struct PorNome {
    nome: Option<String>,
}

/// Resultado com a hora do download e a origem, no formato do contrato.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ComCarimbo<T> {
    #[serde(flatten)]
    dados: T,
    atualizado_em: String,
    da_cache: bool,
}

impl<T> From<Servido<T>> for ComCarimbo<T> {
    fn from(servido: Servido<T>) -> Self {
        ComCarimbo { dados: servido.dados, atualizado_em: servido.atualizado_em, da_cache: servido.da_cache }
    }
}

#[derive(Serialize)]
struct Erro {
    error: String,
}

fn erro(status: StatusCode, mensagem: impl Into<String>) -> Response {
    (status, Json(Erro { error: mensagem.into() })).into_response()
}

fn falha(falha: FalhaDoPedido) -> Response {
    match falha {
        FalhaDoPedido::Invalido(m) => erro(StatusCode::BAD_REQUEST, m),
        FalhaDoPedido::NaoEncontrado(m) => erro(StatusCode::NOT_FOUND, m),
        FalhaDoPedido::SemRede(m) => erro(StatusCode::SERVICE_UNAVAILABLE, m),
    }
}

/// Roda `trabalho` (disco, rede e a espera da vez do host) fora do executor.
async fn em_segundo_plano<T, F>(trabalho: F) -> Result<T, Response>
where
    T: Send + 'static,
    F: FnOnce() -> Result<T, FalhaDoPedido> + Send + 'static,
{
    match tokio::task::spawn_blocking(trabalho).await {
        Ok(Ok(valor)) => Ok(valor),
        Ok(Err(f)) => Err(falha(f)),
        Err(e) => Err(erro(StatusCode::INTERNAL_SERVER_ERROR, format!("falha interna: {e}"))),
    }
}

/// O `nome` da query, ou a mensagem do 400.
fn nome_do_pedido(query: Result<Query<PorNome>, QueryRejection>) -> Result<String, &'static str> {
    let Ok(Query(PorNome { nome })) = query else {
        return Err("parâmetros da URL ilegíveis");
    };
    match nome {
        Some(nome) if !nome.trim().is_empty() => Ok(nome),
        _ => Err("falta o parâmetro nome (o nome do comandante)"),
    }
}

async fn comandante(
    State(fontes): State<Arc<Fontes>>,
    query: Result<Query<PorNome>, QueryRejection>,
) -> Response {
    let nome = match nome_do_pedido(query) {
        Ok(nome) => nome,
        Err(mensagem) => return erro(StatusCode::BAD_REQUEST, mensagem),
    };
    match em_segundo_plano(move || fontes.comandante(&nome, cache::agora())).await {
        Ok(servido) => Json(ComCarimbo::from(servido)).into_response(),
        Err(resposta) => resposta,
    }
}

async fn deck_medio(
    State(fontes): State<Arc<Fontes>>,
    query: Result<Query<PorNome>, QueryRejection>,
) -> Response {
    let nome = match nome_do_pedido(query) {
        Ok(nome) => nome,
        Err(mensagem) => return erro(StatusCode::BAD_REQUEST, mensagem),
    };
    match em_segundo_plano(move || fontes.deck_medio(&nome, cache::agora())).await {
        Ok(servido) => Json(ComCarimbo::from(servido)).into_response(),
        Err(resposta) => resposta,
    }
}

async fn precons(State(fontes): State<Arc<Fontes>>) -> Response {
    match em_segundo_plano(move || fontes.precons(cache::agora())).await {
        Ok(servido) => Json(ComCarimbo::from(servido)).into_response(),
        Err(resposta) => resposta,
    }
}

async fn precon(State(fontes): State<Arc<Fontes>>, UrlPath(arquivo): UrlPath<String>) -> Response {
    match em_segundo_plano(move || fontes.precon(&arquivo, cache::agora())).await {
        // O contrato desta rota é só o deck, sem carimbo.
        Ok(servido) => Json(servido.dados).into_response(),
        Err(resposta) => resposta,
    }
}
