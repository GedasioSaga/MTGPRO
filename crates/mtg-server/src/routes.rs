//! Rotas HTTP/WS, estado compartilhado e o laço de reprodução do WebSocket.
//!
//! Pausa/retomada/passo controlam só a *reprodução* — a simulação em si
//! (`sim::run_match_blocking`) roda inteira, sem parar, numa thread
//! bloqueante à parte; o que este módulo pausa é a entrega dos frames já
//! computados ao cliente. Ver `docs/ENGINE_CONTRACT.md`.
use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::{Path as UrlPath, Query, State};
use axum::http::{HeaderValue, StatusCode};
use axum::response::IntoResponse;
use axum::routing::{get, post};
use axum::{Json, Router};
use futures_util::{SinkExt, StreamExt};
use mtg_core::card::{CardDatabase, CardDef};
use mtg_core::mana::Color;
use mtg_core::types::CardType;
use mtg_db::{CardBrief, CardPage, CardQuery, CardStore, CatalogStats, ColorMode, PrintingPage};
use serde::{Deserialize, Serialize};
use tokio::sync::{mpsc, Notify};
use tower_http::cors::{AllowOrigin, Any, CorsLayer};
use tower_http::services::{ServeDir, ServeFile};
use tower_http::trace::TraceLayer;
use tracing::{error, warn};

use mtg_cards::Format;
use mtg_format::{validate_with, CatalogLegality, LegalitySource, ScryfallLegality, Violation};

use crate::catalog::DeckInfo;
use crate::human::{LigacaoHumana, Resposta};
use crate::protocol::{
    ClientMessage, DeckLegality, DeckSummary, FormatSummary, HealthResponse, Perspective,
    SeatRequest, ServerFrame,
};
use crate::sim::{self, MatchRequest, Seat, TableRequest, MAX_SEATS, MIN_SEATS};

/// Teto de itens por página. Existe para que um `limit=999999` de cliente
/// distraído não vire uma resposta de dezenas de MB — que é exatamente o que
/// o antigo `/api/cards` fazia com o catálogo inteiro.
const MAX_PAGE_LIMIT: usize = 200;
const DEFAULT_PAGE_LIMIT: usize = 60;

pub struct AppState {
    pub db: Arc<CardDatabase>,
    pub decks: Vec<DeckInfo>,
    /// Banimento e rotação de verdade, vindos do Scryfall. `None` quando o
    /// banco não tem esse dado — ver `AppState::violations`.
    pub legality: Option<ScryfallLegality>,
}

impl AppState {
    pub fn new(db: Arc<CardDatabase>, decks: Vec<DeckInfo>) -> AppState {
        AppState { legality: crate::catalog::load_legality(&db), db, decks }
    }

    pub fn deck(&self, id: &str) -> Option<&DeckInfo> {
        self.decks.iter().find(|d| d.id == id)
    }

    /// Tudo que impede esta lista de ser jogada neste formato, de uma vez só —
    /// `mtg-format` devolve o conjunto inteiro, e quem monta deck quer a lista
    /// inteira, não um problema por rodada.
    ///
    /// Sem índice do Scryfall a checagem cai em `CatalogLegality`, que valida
    /// tamanho, cópias, singleton, identidade de cor e raridade mas **não**
    /// banimento. Degradar assim é melhor que o alternativo: o índice vazio
    /// responde "ilegal" para tudo, e aí nenhuma partida começaria.
    pub fn violations(&self, deck: &DeckInfo, format: Format) -> Vec<Violation> {
        let result = match &self.legality {
            Some(index) => self.validate(deck, format, index),
            None => self.validate(deck, format, &CatalogLegality::new(&self.db)),
        };
        result.err().unwrap_or_default()
    }

    fn validate<L: LegalitySource + ?Sized>(
        &self,
        deck: &DeckInfo,
        format: Format,
        legality: &L,
    ) -> Result<(), Vec<Violation>> {
        validate_with(&deck.list, &self.db, format, legality)
    }

    /// Quantos jogadores este formato aceita na mesa.
    ///
    /// Só Commander é multiplayer aqui: CR 903 é a variante desenhada para
    /// free-for-all, e Standard/Modern/Pauper são formatos de duelo. O motor
    /// roda quatro assentos em qualquer formato — o que segura em dois é esta
    /// regra, não uma limitação técnica.
    fn seat_range(format: Format) -> (usize, usize) {
        if format.requires_commander() {
            (MIN_SEATS, MAX_SEATS)
        } else {
            (MIN_SEATS, MIN_SEATS)
        }
    }
}

/// Estado das rotas de catálogo. `CardStore` guarda uma `rusqlite::Connection`,
/// que é `Send` mas não `Sync` — o `Mutex` é o que permite compartilhá-la
/// entre requisições. Toda consulta roda em `spawn_blocking`, então o lock
/// nunca é segurado através de um `await`.
struct CatalogState {
    store: Option<Mutex<CardStore>>,
    /// Catálogo curado em Lua, servido inteiro pela rota legada.
    curated: Arc<CardDatabase>,
}

pub fn build_router(state: Arc<AppState>) -> Router {
    let catalog = Arc::new(CatalogState {
        store: crate::catalog::open_store(&state.db).map(Mutex::new),
        curated: state.db.clone(),
    });

    let catalog_api = Router::new()
        .route("/api/cards", get(cards))
        .route("/api/cards/lookup", post(lookup_cards))
        .route("/api/cards/:oracle_id", get(card_by_oracle_id))
        .route("/api/cards/:oracle_id/printings", get(printings_by_oracle_id))
        .route("/api/catalog", get(curated_catalog))
        .route("/api/stats", get(stats))
        .with_state(catalog);

    let api = Router::new()
        .route("/api/health", get(health))
        .route("/api/decks", get(decks))
        .route("/api/formats", get(formats))
        .route("/api/art/:name", get(art))
        .route("/ws/match", get(ws_match))
        .with_state(state)
        .merge(catalog_api);

    // Vite roda em porta separada durante o desenvolvimento — libera
    // qualquer porta de localhost/127.0.0.1 em vez de fixar uma.
    let cors = CorsLayer::new()
        .allow_origin(AllowOrigin::predicate(|origin: &HeaderValue, _| {
            origin.as_bytes().starts_with(b"http://localhost:")
                || origin.as_bytes().starts_with(b"http://127.0.0.1:")
        }))
        .allow_methods(Any)
        .allow_headers(Any);

    let app = with_static_files(api);
    app.layer(cors).layer(TraceLayer::new_for_http())
}

/// Onde procurar o build de produção do frontend quando `MTG_WEB_DIST` não diz.
/// Caminho relativo: só resolve com o processo na raiz do repositório.
const DEFAULT_WEB_DIST: &str = "web/dist";

/// Serve o build de produção do frontend, com fallback para `index.html`
/// (roteamento client-side). Em desenvolvimento esse diretório não existe — a
/// UI roda via Vite em porta própria — e o servidor responde só API/WS.
///
/// `MTG_WEB_DIST` existe porque o app desktop empacotado não tem a raiz do
/// repositório por diretório de trabalho: os assets vão para a pasta de
/// recursos do bundle, cujo caminho só o hospedeiro conhece em tempo de
/// execução.
fn with_static_files(api: Router) -> Router {
    let configured = std::env::var_os("MTG_WEB_DIST").map(PathBuf::from);
    let dist = configured.unwrap_or_else(|| PathBuf::from(DEFAULT_WEB_DIST));
    if !dist.is_dir() {
        tracing::info!(path = %dist.display(), "sem build do frontend — servindo só API e WebSocket");
        return api;
    }
    let index = dist.join("index.html");
    tracing::info!(path = %dist.display(), "servindo frontend estático");
    let serve = ServeDir::new(&dist).not_found_service(ServeFile::new(index));
    api.fallback_service(serve)
}

// ---------------------------------------------------------------------------
// REST
// ---------------------------------------------------------------------------

async fn health(State(state): State<Arc<AppState>>) -> Json<HealthResponse> {
    Json(HealthResponse { status: "ok", cards: state.db.cards.len(), decks: state.decks.len() })
}

// ---------------------------------------------------------------------------
// Catálogo
// ---------------------------------------------------------------------------

/// Parâmetros de `GET /api/cards`. Tudo chega como texto e é validado aqui —
/// query string é entrada hostil, então valor malformado vira 400 com
/// mensagem, nunca `unwrap` nem filtro silenciosamente ignorado.
#[derive(Debug, Deserialize)]
struct CardsParams {
    q: Option<String>,
    /// Só o texto de regras, sem o nome — o `o:` do Scryfall.
    o: Option<String>,
    colors: Option<String>,
    /// `intersects` (padrão), `exactly`, `including`, `atmost`.
    cmode: Option<String>,
    #[serde(rename = "type")]
    card_type: Option<String>,
    /// Substring da linha de tipo, que é o que alcança subtipo ("Dragon").
    tl: Option<String>,
    mv: Option<String>,
    /// Custo de mana convertido máximo. `mv` continua sendo o exato.
    mvmax: Option<String>,
    /// Custo de mana impresso, por substring: `{W}{W}` acha `{2}{W}{W}`.
    cost: Option<String>,
    rarity: Option<String>,
    set: Option<String>,
    playable: Option<String>,
    limit: Option<String>,
    offset: Option<String>,
}

#[derive(Debug, Serialize)]
struct ApiError {
    error: String,
}

#[derive(Debug)]
enum ApiFailure {
    BadRequest(String),
    NotFound(String),
    Unavailable(String),
    Internal(String),
}

impl IntoResponse for ApiFailure {
    fn into_response(self) -> axum::response::Response {
        let (status, message) = match self {
            ApiFailure::BadRequest(m) => (StatusCode::BAD_REQUEST, m),
            ApiFailure::NotFound(m) => (StatusCode::NOT_FOUND, m),
            ApiFailure::Unavailable(m) => (StatusCode::SERVICE_UNAVAILABLE, m),
            ApiFailure::Internal(m) => (StatusCode::INTERNAL_SERVER_ERROR, m),
        };
        (status, Json(ApiError { error: message })).into_response()
    }
}

/// `GET /api/cards` — busca paginada. Substituiu a resposta que despejava o
/// catálogo inteiro num array; com 35 mil cartas aquilo eram dezenas de MB
/// por requisição. Quem precisa do array antigo usa `/api/catalog`.
async fn cards(
    State(state): State<Arc<CatalogState>>,
    Query(params): Query<CardsParams>,
) -> Result<Json<CardPage>, ApiFailure> {
    let query = build_query(&params)?;
    let page = blocking_query(state, move |store| store.search_page(&query)).await?;
    Ok(Json(page))
}

/// `GET /api/cards/:oracle_id` — uma carta, com o `CardDef` completo.
async fn card_by_oracle_id(
    State(state): State<Arc<CatalogState>>,
    UrlPath(oracle_id): UrlPath<String>,
) -> Result<impl IntoResponse, ApiFailure> {
    let wanted = oracle_id.clone();
    let found = blocking_query(state, move |store| store.find_by_oracle_id(&wanted)).await?;
    match found {
        Some(detail) => Ok(Json(detail)),
        None => Err(ApiFailure::NotFound(format!("carta não encontrada: {oracle_id}"))),
    }
}

/// Teto de nomes por lote em `POST /api/cards/lookup`. Uma lista de Commander
/// tem no máximo cem cartas distintas; o triplo é folga confortável, e o teto
/// existe para um corpo enorme não virar varredura de catálogo sem fim.
const MAX_LOOKUP_NAMES: usize = 300;

#[derive(Debug, Deserialize)]
struct LookupBody {
    names: Vec<String>,
}

#[derive(Debug, Serialize)]
struct LookupResponse {
    items: Vec<CardBrief>,
    /// Nomes pedidos que o catálogo não conhece, na ordem em que chegaram.
    /// É o que o editor mostra como erro de importação — decklist colada com
    /// nome errado tem de dizer *qual* linha está errada.
    missing: Vec<String>,
}

/// `POST /api/cards/lookup` — resolve nomes exatos em lote.
///
/// Existe para a importação de decklist e para a validação por formato: as
/// duas precisam de `legalities` e `color_identity`, que `GET /api/cards` não
/// devolve, e nenhuma das duas pode pagar uma requisição por linha. É POST
/// porque cem nomes de carta não cabem numa query string.
async fn lookup_cards(
    State(state): State<Arc<CatalogState>>,
    Json(body): Json<LookupBody>,
) -> Result<Json<LookupResponse>, ApiFailure> {
    let pedidos = normalize_lookup_names(body.names)?;
    let consulta = pedidos.clone();
    let items = blocking_query(state, move |store| store.find_by_names(&consulta)).await?;

    let achados: HashSet<String> =
        items.iter().map(|c| c.summary.name.to_lowercase()).collect();
    let missing =
        pedidos.into_iter().filter(|n| !achados.contains(&n.to_lowercase())).collect();
    Ok(Json(LookupResponse { items, missing }))
}

/// Tira espaço, descarta linha vazia e remove repetição sem diferenciar caixa,
/// preservando a ordem em que os nomes chegaram — a ordem é o que liga cada
/// nome ausente à linha da decklist de onde veio.
fn normalize_lookup_names(names: Vec<String>) -> Result<Vec<String>, ApiFailure> {
    if names.len() > MAX_LOOKUP_NAMES {
        return Err(ApiFailure::BadRequest(format!(
            "{} nomes por consulta, teto {MAX_LOOKUP_NAMES}",
            names.len()
        )));
    }
    let mut vistos: HashSet<String> = HashSet::new();
    let mut out: Vec<String> = Vec::new();
    for name in names {
        let limpo = name.trim();
        if limpo.is_empty() {
            continue;
        }
        if limpo.len() > MAX_NAME_BYTES {
            return Err(ApiFailure::BadRequest(format!(
                "nome longo demais: {} bytes, teto {MAX_NAME_BYTES}",
                limpo.len()
            )));
        }
        if vistos.insert(limpo.to_lowercase()) {
            out.push(limpo.to_string());
        }
    }
    Ok(out)
}

/// Teto de impressões por carta. Cartas muito reimpressas (Lightning Bolt,
/// Sol Ring) passam de cem; a galeria não mostra cem, e mandar tudo pela rede
/// só encareceria a resposta.
///
/// O teto não esconde nada: a resposta traz o índice de coleções inteiro, e
/// `?set=` busca a coleção que o jogador escolher. Ver `printings_for`.
const MAX_PRINTINGS: usize = 60;

/// Teto do `?name=`. Folga larga sobre o nome mais longo que existe em Magic.
const MAX_NAME_BYTES: usize = 256;

/// Teto do `?set=`. O código de coleção mais longo do Scryfall tem 6 caracteres.
const MAX_SET_BYTES: usize = 16;

/// `GET /api/cards/:oracle_id/printings` — as outras artes da mesma carta.
///
/// Aceita `?name=` porque carta curada em Lua entra no catálogo **sem**
/// `oracle_id`, e sem a queda por nome ela nunca mostraria arte alternativa.
/// O cliente manda o nome que já tem em mão; o servidor decide qual das duas
/// chaves usa.
async fn printings_by_oracle_id(
    State(state): State<Arc<CatalogState>>,
    UrlPath(oracle_id): UrlPath<String>,
    Query(params): Query<PrintingsQuery>,
) -> Result<Json<PrintingPage>, ApiFailure> {
    // `-` é o coringa de "esta carta não tem oracle_id": a rota precisa de algo
    // no segmento de caminho, e um id vazio viraria 404 do roteador.
    let oracle = (oracle_id != "-").then_some(oracle_id);
    let name = params.name.unwrap_or_default();
    if oracle.is_none() && name.is_empty() {
        return Err(ApiFailure::BadRequest(
            "sem oracle_id é obrigatório mandar ?name=".into(),
        ));
    }
    // O nome mais longo do Magic tem menos de 150 caracteres. Recusar acima
    // disso segue o que `/api/cards` já faz com `limit`: parâmetro fora de
    // faixa vira 400 explícito, não consulta que ninguém pediu.
    if name.len() > MAX_NAME_BYTES {
        return Err(ApiFailure::BadRequest(format!(
            "nome longo demais: {} bytes, teto {MAX_NAME_BYTES}",
            name.len()
        )));
    }
    // Vazio e ausente são a mesma coisa aqui: a interface manda `?set=` vazio
    // quando o jogador volta para "todas as coleções".
    let set = params.set.filter(|s| !s.is_empty());
    if let Some(codigo) = set.as_deref() {
        if codigo.len() > MAX_SET_BYTES {
            return Err(ApiFailure::BadRequest(format!(
                "coleção longa demais: {} bytes, teto {MAX_SET_BYTES}",
                codigo.len()
            )));
        }
    }
    let found = blocking_query(state, move |store| {
        store.printings_for(oracle.as_deref(), &name, set.as_deref(), MAX_PRINTINGS)
    })
    .await?;
    Ok(Json(found))
}

#[derive(Debug, serde::Deserialize)]
struct PrintingsQuery {
    name: Option<String>,
    /// Recorta a galeria numa coleção. Ausente = todas.
    set: Option<String>,
}

/// `GET /api/stats` — total, jogáveis, não jogáveis e o recorte por coleção.
async fn stats(State(state): State<Arc<CatalogState>>) -> Result<Json<CatalogStats>, ApiFailure> {
    let stats = blocking_query(state, |store| store.stats()).await?;
    Ok(Json(stats))
}

/// Rota legada, explícita: o catálogo curado em Lua inteiro, como array.
/// É o formato que `GET /api/cards` tinha antes da paginação, e é seguro
/// porque essas cartas são poucas (centenas) e todas jogáveis — o catálogo do
/// Scryfall nunca sai por aqui.
async fn curated_catalog(State(state): State<Arc<CatalogState>>) -> Json<Vec<CardDef>> {
    Json(state.curated.cards.clone())
}

/// Roda uma consulta do SQLite fora da runtime async. O `Mutex` é travado
/// dentro do `spawn_blocking` e solto antes do retorno, então nenhum guard
/// atravessa `await`.
async fn blocking_query<T, F>(state: Arc<CatalogState>, work: F) -> Result<T, ApiFailure>
where
    T: Send + 'static,
    F: FnOnce(&CardStore) -> Result<T, mtg_db::DbError> + Send + 'static,
{
    let result = tokio::task::spawn_blocking(move || {
        let Some(store) = state.store.as_ref() else {
            return Err(ApiFailure::Unavailable("catálogo indisponível".to_string()));
        };
        // `PoisonError` só acontece se outra requisição entrou em pânico
        // segurando o lock; responder 503 é melhor que propagar o pânico.
        let guard = store
            .lock()
            .map_err(|_| ApiFailure::Unavailable("catálogo em estado inconsistente".to_string()))?;
        work(&guard).map_err(|err| {
            error!(%err, "consulta ao catálogo falhou");
            ApiFailure::Internal("falha ao consultar o catálogo".to_string())
        })
    })
    .await;

    match result {
        Ok(inner) => inner,
        Err(err) => {
            error!(%err, "tarefa de catálogo não completou");
            Err(ApiFailure::Internal("falha ao consultar o catálogo".to_string()))
        }
    }
}

fn build_query(params: &CardsParams) -> Result<CardQuery, ApiFailure> {
    let limit = parse_usize(params.limit.as_deref(), "limit")?
        .unwrap_or(DEFAULT_PAGE_LIMIT)
        .clamp(1, MAX_PAGE_LIMIT);
    let offset = parse_usize(params.offset.as_deref(), "offset")?.unwrap_or(0);

    Ok(CardQuery {
        text: params.q.as_deref().map(str::trim).filter(|s| !s.is_empty()).map(str::to_string),
        oracle: params.o.as_deref().map(str::trim).filter(|s| !s.is_empty()).map(str::to_string),
        colors: parse_colors(params.colors.as_deref())?,
        color_mode: parse_color_mode(params.cmode.as_deref())?,
        types: parse_types(params.card_type.as_deref())?,
        type_text: params.tl.as_deref().map(str::trim).filter(|s| !s.is_empty()).map(str::to_string),
        mana_cost: params.cost.as_deref().map(str::trim).filter(|s| !s.is_empty()).map(str::to_string),
        rarity: params.rarity.as_deref().map(str::trim).filter(|s| !s.is_empty()).map(str::to_string),
        mana_value_max: parse_u32(params.mvmax.as_deref(), "mvmax")?,
        mana_value: parse_u32(params.mv.as_deref(), "mv")?,
        set_code: params.set.as_deref().map(str::trim).filter(|s| !s.is_empty()).map(str::to_string),
        playable: parse_bool(params.playable.as_deref())?,
        limit,
        offset,
    })
}

/// Aceita `WU`, `w,u` ou `white,blue` — o cliente não precisa saber qual.
fn parse_colors(raw: Option<&str>) -> Result<Option<Vec<Color>>, ApiFailure> {
    let Some(raw) = raw.map(str::trim).filter(|s| !s.is_empty()) else { return Ok(None) };
    let mut out: Vec<Color> = Vec::new();
    let push = |c: Color, out: &mut Vec<Color>| {
        if !out.contains(&c) {
            out.push(c);
        }
    };
    for part in raw.split([',', ' ']).filter(|p| !p.is_empty()) {
        match part.to_ascii_lowercase().as_str() {
            "white" => push(Color::White, &mut out),
            "blue" => push(Color::Blue, &mut out),
            "black" => push(Color::Black, &mut out),
            "red" => push(Color::Red, &mut out),
            "green" => push(Color::Green, &mut out),
            // Forma compacta: `WU`, `bg`, `wubrg`. Cada letra é uma cor.
            letters => {
                for ch in letters.chars() {
                    match Color::from_letter(ch.to_ascii_uppercase()) {
                        Some(c) => push(c, &mut out),
                        None => {
                            return Err(ApiFailure::BadRequest(format!("cor desconhecida: {part}")))
                        }
                    }
                }
            }
        }
    }
    Ok(if out.is_empty() { None } else { Some(out) })
}

/// Modo de comparação de cor. Ausente é `intersects`, que era o único
/// comportamento antes de os modos existirem — cliente velho não muda de
/// resultado por causa deste parâmetro novo.
fn parse_color_mode(raw: Option<&str>) -> Result<ColorMode, ApiFailure> {
    let Some(raw) = raw.map(str::trim).filter(|s| !s.is_empty()) else {
        return Ok(ColorMode::Intersects);
    };
    match raw.to_ascii_lowercase().as_str() {
        "intersects" | "any" => Ok(ColorMode::Intersects),
        "exactly" | "exact" => Ok(ColorMode::Exactly),
        "including" | "includes" => Ok(ColorMode::Including),
        "atmost" | "at_most" => Ok(ColorMode::AtMost),
        outro => Err(ApiFailure::BadRequest(format!(
            "cmode inválido: {outro} (use intersects, exactly, including ou atmost)"
        ))),
    }
}

fn parse_types(raw: Option<&str>) -> Result<Option<Vec<CardType>>, ApiFailure> {
    let Some(raw) = raw.map(str::trim).filter(|s| !s.is_empty()) else { return Ok(None) };
    let mut out = Vec::new();
    for part in raw.split([',', ' ']).filter(|p| !p.is_empty()) {
        let parsed = match part.to_ascii_lowercase().as_str() {
            "artifact" => Some(CardType::Artifact),
            "battle" => Some(CardType::Battle),
            "creature" => Some(CardType::Creature),
            "enchantment" => Some(CardType::Enchantment),
            "instant" => Some(CardType::Instant),
            "land" => Some(CardType::Land),
            "planeswalker" => Some(CardType::Planeswalker),
            "sorcery" => Some(CardType::Sorcery),
            "kindred" | "tribal" => Some(CardType::Kindred),
            _ => None,
        };
        match parsed {
            Some(t) if !out.contains(&t) => out.push(t),
            Some(_) => {}
            None => return Err(ApiFailure::BadRequest(format!("tipo desconhecido: {part}"))),
        }
    }
    Ok(if out.is_empty() { None } else { Some(out) })
}

fn parse_bool(raw: Option<&str>) -> Result<Option<bool>, ApiFailure> {
    let Some(raw) = raw.map(str::trim).filter(|s| !s.is_empty()) else { return Ok(None) };
    match raw.to_ascii_lowercase().as_str() {
        "1" | "true" | "yes" => Ok(Some(true)),
        "0" | "false" | "no" => Ok(Some(false)),
        other => Err(ApiFailure::BadRequest(format!("playable inválido: {other}"))),
    }
}

fn parse_usize(raw: Option<&str>, field: &str) -> Result<Option<usize>, ApiFailure> {
    let Some(raw) = raw.map(str::trim).filter(|s| !s.is_empty()) else { return Ok(None) };
    raw.parse::<usize>()
        .map(Some)
        .map_err(|_| ApiFailure::BadRequest(format!("{field} inválido: {raw}")))
}

fn parse_u32(raw: Option<&str>, field: &str) -> Result<Option<u32>, ApiFailure> {
    let Some(raw) = raw.map(str::trim).filter(|s| !s.is_empty()) else { return Ok(None) };
    raw.parse::<u32>()
        .map(Some)
        .map_err(|_| ApiFailure::BadRequest(format!("{field} inválido: {raw}")))
}

/// Quantas violações de um mesmo deck vão para a tela. Uma lista de 60 cartas
/// fora do formato produz uma violação por carta, e despejar as 60 num painel
/// não informa mais que as primeiras.
const MAX_VIOLATIONS_SHOWN: usize = 8;

async fn decks(State(state): State<Arc<AppState>>) -> Json<Vec<DeckSummary>> {
    let list = state
        .decks
        .iter()
        .map(|d| DeckSummary {
            id: d.id.clone(),
            name: d.name.clone(),
            description: d.description.clone(),
            colors: d.colors.clone(),
            card_count: d.cards.len(),
            format: d.format.slug().to_string(),
            commander: d.commander.clone(),
            legality: Format::ALL
                .into_iter()
                .map(|format| {
                    let found = state.violations(d, format);
                    DeckLegality {
                        format: format.slug().to_string(),
                        legal: found.is_empty(),
                        violations: summarize(&found),
                    }
                })
                .collect(),
        })
        .collect();
    Json(list)
}

/// Violações em texto, truncadas com um resumo do que sobrou — nunca cortadas
/// em silêncio, porque "3 problemas" e "31 problemas" pedem decisões
/// diferentes de quem está montando a mesa.
fn summarize(found: &[Violation]) -> Vec<String> {
    let mut out: Vec<String> =
        found.iter().take(MAX_VIOLATIONS_SHOWN).map(|v| v.to_string()).collect();
    if found.len() > MAX_VIOLATIONS_SHOWN {
        out.push(format!("… e mais {} problema(s)", found.len() - MAX_VIOLATIONS_SHOWN));
    }
    out
}

/// `GET /api/formats` — o que a tela de abertura precisa para montar a mesa:
/// os formatos, o tamanho de deck de cada um e quantos decks servem a cada um.
async fn formats(State(state): State<Arc<AppState>>) -> Json<Vec<FormatSummary>> {
    let list = Format::ALL
        .into_iter()
        .map(|format| {
            let (min_players, max_players) = AppState::seat_range(format);
            let deck_count =
                state.decks.iter().filter(|d| state.violations(d, format).is_empty()).count();
            FormatSummary {
                slug: format.slug().to_string(),
                name: format.to_string(),
                min_deck_size: format.min_deck_size(),
                exact_deck_size: format.exact_deck_size(),
                max_copies: format.max_copies(),
                requires_commander: format.requires_commander(),
                min_players,
                max_players,
                deck_count,
            }
        })
        .collect();
    Json(list)
}

// ---------------------------------------------------------------------------
// WebSocket
// ---------------------------------------------------------------------------

async fn ws_match(ws: WebSocketUpgrade, State(state): State<Arc<AppState>>) -> impl IntoResponse {
    ws.on_upgrade(move |socket| handle_socket(socket, state))
}

/// Controla a *reprodução* dos eventos já computados, nunca a simulação.
/// `notify_one` foi escolhido de propósito: guarda no máximo 1 permissão,
/// então "retomar" ou "passo" mandado antes de `gate()` bloquear não se
/// perde — é o padrão recomendado pela documentação do `tokio::sync::Notify`
/// para o caso de um único esperador.
struct PlaybackControl {
    paused: AtomicBool,
    step_credit: AtomicUsize,
    wake: Notify,
}

impl PlaybackControl {
    fn new() -> Self {
        PlaybackControl { paused: AtomicBool::new(false), step_credit: AtomicUsize::new(0), wake: Notify::new() }
    }
    fn reset(&self) {
        self.paused.store(false, Ordering::SeqCst);
        self.step_credit.store(0, Ordering::SeqCst);
        self.wake.notify_one();
    }
    fn pause(&self) {
        self.paused.store(true, Ordering::SeqCst);
    }
    fn resume(&self) {
        self.paused.store(false, Ordering::SeqCst);
        self.wake.notify_one();
    }
    fn step(&self) {
        self.step_credit.fetch_add(1, Ordering::SeqCst);
        self.wake.notify_one();
    }
    /// Bloqueia enquanto pausado, exceto por créditos de passo acumulados.
    async fn gate(&self) {
        loop {
            if !self.paused.load(Ordering::SeqCst) {
                return;
            }
            let mut cur = self.step_credit.load(Ordering::SeqCst);
            while cur > 0 {
                match self.step_credit.compare_exchange(cur, cur - 1, Ordering::SeqCst, Ordering::SeqCst) {
                    Ok(_) => return,
                    Err(actual) => cur = actual,
                }
            }
            self.wake.notified().await;
        }
    }
}

async fn handle_socket(socket: WebSocket, state: Arc<AppState>) {
    let (mut ws_tx, mut ws_rx) = socket.split();
    let (out_tx, mut out_rx) = mpsc::channel::<Message>(64);

    // Única dona do lado de envio do socket — o laço de leitura abaixo e a
    // tarefa de reprodução só mandam `Message` por este canal, nunca tocam
    // `ws_tx` diretamente. Evita a necessidade de sincronizar dois
    // escritores concorrentes no mesmo `WebSocket`.
    let writer = tokio::spawn(async move {
        while let Some(msg) = out_rx.recv().await {
            if ws_tx.send(msg).await.is_err() {
                break;
            }
        }
    });

    let control = Arc::new(PlaybackControl::new());
    let mut playback: Option<tokio::task::JoinHandle<()>> = None;
    // Lado de escrita do canal de volta, vivo entre iterações do laço: o frame
    // `start` cria o par e guarda o `Sender` aqui, e os frames `choice` que
    // chegam depois empurram por ele. `std::sync::mpsc` e não o do tokio
    // porque o outro lado precisa de `recv_timeout` — o do tokio tem
    // `blocking_recv`, mas sem prazo, e sem prazo uma aba fechada segura a
    // thread da partida para sempre.
    let mut respostas: Option<std::sync::mpsc::Sender<Resposta>> = None;
    // Assento do humano nesta mesa, ao lado de `respostas` pela mesma razão:
    // `None` quando não há humano (ou a mesa ainda não começou), e troca a
    // cada `start`. Sem isto, `ArmStop` não teria como recusar o pedido de
    // parada de um assento que não é o do próprio cliente (defeito 11,
    // cuidado c — entrada de cliente é hostil).
    let mut assento_humano: Option<usize> = None;

    while let Some(Ok(msg)) = ws_rx.next().await {
        let Message::Text(text) = msg else { continue };
        match serde_json::from_str::<ClientMessage>(text.as_str()) {
            Ok(ClientMessage::Start { deck_a, deck_b, format, seats, seed, speed, perspective }) => {
                if playback.as_ref().is_some_and(|h| !h.is_finished()) {
                    send_error(&out_tx, "partida já em andamento nesta conexão").await;
                    continue;
                }
                let observer = perspective.observer();
                let db = state.db.clone();
                let (sim_tx, sim_rx) = mpsc::channel::<ServerFrame>(64);

                // Thread bloqueante dedicada nos dois caminhos: o motor roda a
                // partida inteira numa chamada só e não pode compartilhar a
                // runtime async.
                if seats.is_empty() {
                    // Forma antiga do frame `start`: duelo por `deckA`/`deckB`.
                    let (Some(deck_a), Some(deck_b)) = (deck_a, deck_b) else {
                        send_error(&out_tx, "start precisa de seats[] ou de deckA e deckB").await;
                        continue;
                    };
                    let Some(cfg_a) = state.deck(&deck_a) else {
                        send_error(&out_tx, &format!("deck desconhecido: {deck_a}")).await;
                        continue;
                    };
                    let Some(cfg_b) = state.deck(&deck_b) else {
                        send_error(&out_tx, &format!("deck desconhecido: {deck_b}")).await;
                        continue;
                    };
                    let req = MatchRequest {
                        name_a: cfg_a.name.clone(),
                        name_b: cfg_b.name.clone(),
                        observer,
                        deck_a: cfg_a.cards.clone(),
                        deck_b: cfg_b.cards.clone(),
                        seed,
                    };
                    tokio::task::spawn_blocking(move || sim::run_match_blocking(db, req, sim_tx));
                    respostas = None;
                    assento_humano = None;
                } else {
                    let (req, humano_pedido) =
                        match build_table(&state, &seats, format.as_deref(), observer, seed) {
                            Ok(par) => par,
                            Err(message) => {
                                send_error(&out_tx, &message).await;
                                continue;
                            }
                        };
                    // O par só nasce quando alguém pediu o assento. Sem
                    // humano na mesa, `ligacao` é `None` e a partida roda
                    // exatamente como antes — nenhum caminho novo.
                    let ligacao = humano_pedido.map(|assento| {
                        let (tx, rx) = std::sync::mpsc::channel::<Resposta>();
                        respostas = Some(tx);
                        LigacaoHumana { assento, respostas: rx, limite: None }
                    });
                    if ligacao.is_none() {
                        // Partida anterior podia ter humano; esta não tem.
                        // Deixar o `Sender` velho vivo faria um `choice`
                        // atrasado cair num canal que ninguém lê.
                        respostas = None;
                    }
                    assento_humano = humano_pedido;
                    tokio::task::spawn_blocking(move || {
                        sim::run_table_blocking(db, req, sim_tx, ligacao.into_iter().collect())
                    });
                }

                control.reset();
                let control_for_playback = control.clone();
                let out_for_playback = out_tx.clone();
                let speed = if speed.is_finite() && speed > 0.0 { speed } else { 1.0 };
                playback = Some(tokio::spawn(playback_loop(sim_rx, out_for_playback, control_for_playback, speed)));
            }
            Ok(ClientMessage::Pause) => control.pause(),
            Ok(ClientMessage::Resume) => control.resume(),
            Ok(ClientMessage::Step) => control.step(),
            Ok(ClientMessage::Choice { seq, index }) => {
                // Sem validar índice aqui de propósito: quem sabe quantas
                // opções a pergunta em aberto tinha é o agente, que também
                // sabe qual `seq` está esperando. Duplicar a checagem em dois
                // lugares é como as duas versões divergem — a do agente é a
                // que manda porque é a que tem o contexto.
                encaminhar_resposta(
                    &out_tx,
                    &mut respostas,
                    Resposta::Escolha { seq, index },
                )
                .await;
            }
            // Defeito 9: o cliente monta a atribuição de ataque/bloqueio par a
            // par (clique em atacante, clique em defensor) em vez de escolher
            // de um cardápio. Igual a `Choice`, sem validar aqui: quem decide
            // se a atribuição é legal é o motor (`Game::validate_combat_action`,
            // chamado de dentro do agente humano), porque é ele quem tem a
            // regra — o servidor só encaminha identificadores.
            Ok(ClientMessage::DeclareAttack { seq, assignments }) => {
                warn!(seq, pares = assignments.len(), "DIAG: declareAttack recebido no routes");
                encaminhar_resposta(
                    &out_tx,
                    &mut respostas,
                    Resposta::Ataque { seq, assignments },
                )
                .await;
            }
            Ok(ClientMessage::DeclareBlock { seq, assignments }) => {
                encaminhar_resposta(
                    &out_tx,
                    &mut respostas,
                    Resposta::Bloqueio { seq, assignments },
                )
                .await;
            }
            // Defeito 11: arma/desarma um stop persistente numa fase. Não é
            // resposta a pergunta nenhuma — por isso não passa pelo mesmo
            // caminho de validação de `seq` que os três braços acima usam —
            // mas cuidado (c) continua valendo: paradas são POR ASSENTO, e
            // um cliente só controla o próprio. `seat` que não bate com o
            // assento humano desta mesa (incluindo mesa sem humano nenhum)
            // é recusado aqui, e nunca chega ao agente.
            Ok(ClientMessage::ArmStop { seat, step, armed }) => {
                if assento_pertence_ao_humano(assento_humano, seat) {
                    encaminhar_resposta(
                        &out_tx,
                        &mut respostas,
                        Resposta::ArmarParada { passo: step, armar: armed },
                    )
                    .await;
                } else {
                    send_error(&out_tx, "parada armada só vale para o seu próprio assento").await;
                }
            }
            // Defeito "concede-nao-concede" (docs/partidas/interface.md,
            // achado 3): igual a `ArmStop`, não é resposta a pergunta
            // nenhuma e não carrega `seq` — chega a qualquer momento. Mesmo
            // cuidado de assento: só o assento humano desta mesa pode se
            // desistir a si mesmo.
            Ok(ClientMessage::Concede { seat }) => {
                if assento_pertence_ao_humano(assento_humano, seat) {
                    encaminhar_resposta(&out_tx, &mut respostas, Resposta::Conceder).await;
                } else {
                    send_error(&out_tx, "concessão só vale para o seu próprio assento").await;
                }
            }
            Err(err) => {
                send_error(&out_tx, &format!("mensagem inválida: {err}")).await;
            }
        }
    }

    if let Some(handle) = playback {
        handle.abort();
    }
    drop(out_tx);
    let _ = writer.await;
}

/// Repassa os frames da simulação para o cliente, espaçados no tempo por
/// `MatchEvent::suggested_duration_ms` dividido pela velocidade pedida.
/// `Init`/`Error` passam direto; só `Events` é pausável — pausar antes da
/// partida começar ou depois que ela termina não faz sentido.
///
/// `Choice` também passa direto, e tem que passar: ele é a pergunta ao humano,
/// e a thread da simulação está BLOQUEADA esperando a resposta. Atrasá-lo pelo
/// ritmo de animação seria atrasar o próprio jogador. A ordem continua certa
/// porque ele vem pelo mesmo canal, atrás dos eventos que o antecedem — o
/// jogador vê o que aconteceu antes de decidir.
///
/// Consequência de pausar com humano na mesa: `gate()` segura os `Events`, o
/// canal enche, e o `blocking_send` do `Choice` fica preso atrás deles. Ou
/// seja, pausar congela a sua própria vez também. É o comportamento certo
/// para quem assiste e estranho para quem joga, e fica anotado porque a
/// correção (não deixar pausar quando o assento é humano) é decisão de
/// produto, não de código.
async fn playback_loop(
    mut rx: mpsc::Receiver<ServerFrame>,
    out: mpsc::Sender<Message>,
    control: Arc<PlaybackControl>,
    speed: f64,
) {
    while let Some(frame) = rx.recv().await {
        let is_final = matches!(frame, ServerFrame::Done { .. } | ServerFrame::Error { .. });

        if let ServerFrame::Events { ref events, .. } = frame {
            control.gate().await;
            let total_ms: f64 = events.iter().map(|e| e.suggested_duration_ms() as f64).sum();
            let delay_ms = (total_ms / speed).round() as u64;
            if delay_ms > 0 {
                tokio::time::sleep(Duration::from_millis(delay_ms)).await;
            }
        }

        if !send_frame(&out, &frame).await || is_final {
            return;
        }
    }
}

/// Teto de linhas na mensagem de erro de legalidade. Quatro assentos com deck
/// errado geram dezenas de violações; a caixa da tela precisa continuar legível.
const MAX_PROBLEMS_REPORTED: usize = 12;

/// Monta a mesa pedida, ou devolve, numa mensagem só, TUDO que impede montá-la.
///
/// Nada aqui pode entrar em pânico: `seats` vem do cliente, que é entrada
/// hostil. Formato desconhecido, deck inexistente, contagem de assentos fora da
/// faixa e deck ilegal viram texto para o usuário ler.
fn build_table(
    state: &AppState,
    seats: &[SeatRequest],
    format: Option<&str>,
    observer: mtg_core::view::Observer,
    seed: u64,
    // `Option<usize>` no retorno: o índice do assento que pediu `human`. Sai
    // daqui junto com a mesa, e não num campo de `TableRequest`, porque quem
    // liga o assento ao socket é `handle_socket` — `TableRequest` atravessa
    // para a thread bloqueante e não sabe o que é um WebSocket.
) -> Result<(TableRequest, Option<usize>), String> {
    let slug = format.unwrap_or_else(|| Format::Casual.slug());
    let Some(format) = Format::from_slug(slug) else {
        return Err(format!("formato desconhecido: {slug}"));
    };

    let (min, max) = AppState::seat_range(format);
    let found = seats.len();
    if !(min..=max).contains(&found) {
        return Err(if min == max {
            format!("{format} é formato de duelo: pede {min} jogadores, e vieram {found}")
        } else {
            format!("{format} aceita de {min} a {max} jogadores, e vieram {found}")
        });
    }

    let mut problems: Vec<String> = Vec::new();
    let mut built: Vec<Seat> = Vec::new();
    let mut taken: Vec<String> = Vec::new();
    let mut humano: Option<usize> = None;

    for (index, request) in seats.iter().enumerate() {
        let position = index + 1;
        let Some(deck) = state.deck(&request.deck) else {
            problems.push(format!("Assento {position}: deck desconhecido: {}", request.deck));
            continue;
        };
        for violation in state.violations(deck, format) {
            problems.push(format!("Assento {position} ({}): {violation}", deck.name));
        }

        // Comandante pedido pelo cliente ganha do declarado pela lista — é o
        // que permite trocar o comandante sem editar `decks.rs`.
        let commander = match request.commander.as_deref() {
            Some(name) => match state.db.id_by_name(name) {
                Some(id) => Some(id),
                None => {
                    problems.push(format!("Assento {position}: comandante desconhecido: {name}"));
                    None
                }
            },
            None => deck.commander_id,
        };

        // O bot do assento humano NÃO é ignorado: ele vira a reserva que
        // decide quando o jogador desconecta ou deixa o prazo passar (ver
        // `human.rs`). Por isso a linha abaixo é a mesma nos dois casos.
        let bot = request.bot.clone().unwrap_or_else(|| mtg_ai::DEFAULT_BOT.to_string());
        if request.human {
            if humano.is_some() {
                problems.push(
                    "só um assento pode ser humano: a conexão é uma só e não haveria \
                     como saber de quem é a resposta que chega"
                        .to_string(),
                );
            } else {
                humano = Some(built.len());
            }
        }
        let mut seat =
            Seat::new(unique_name(&deck.name, &mut taken), deck.cards.clone()).with_bot(bot);
        if let Some(id) = commander {
            seat = seat.with_commander(id);
        }
        built.push(seat);
    }

    if !problems.is_empty() {
        let extra = problems.len().saturating_sub(MAX_PROBLEMS_REPORTED);
        problems.truncate(MAX_PROBLEMS_REPORTED);
        if extra > 0 {
            problems.push(format!("\u{2026} e mais {extra} problema(s)"));
        }
        return Err(problems.join("\n"));
    }

    // Com humano na mesa, a transmissão é DELE, não a que o frame pediu.
    // Não é preferência: `perspective` decide qual mão vem aberta no
    // `GameView`, e alguém jogando o assento 3 enquanto recebe a visão do
    // jogador 1 não veria as próprias cartas e veria as de outro. O cliente
    // não precisa mandar nada — o certo é derivável, e derivar é melhor que
    // pedir para o cliente acertar.
    let observer = match humano {
        Some(index) => Perspective::for_seat(index).observer(),
        None => observer,
    };
    let table = TableRequest { seats: built, format, seed, observer };
    // Cinto e suspensório: `run_table_blocking` revalida, mas responder aqui
    // dá a mensagem antes de gastar uma thread bloqueante.
    table.validate().map_err(|err| err.to_string())?;
    Ok((table, humano))
}

/// Nome de assento único. Dois assentos com o mesmo deck teriam o mesmo nome, e
/// aí o placar da mesa mostra a mesma etiqueta duas vezes sem dizer quem é quem.
fn unique_name(base: &str, taken: &mut Vec<String>) -> String {
    let mut name = base.to_string();
    let mut n = 2usize;
    while taken.iter().any(|t| t == &name) {
        name = format!("{base} #{n}");
        n += 1;
    }
    taken.push(name.clone());
    name
}

/// Encaminha uma resposta do humano (cardápio ou atribuição montada por fora,
/// defeito 9) para o canal do agente. Sem assento humano na mesa, ou com o
/// agente já dropado (partida acabou, cliente clicou tarde), o comportamento é
/// o mesmo dos três `ClientMessage` que chamam isto — daí a extração.
/// `true` quando um pedido de ESTADO por assento (`ClientMessage::ArmStop`,
/// `ClientMessage::Concede`) pode ser aceito: só quando `seat` é o assento
/// humano desta mesa.
///
/// Extraída como função pura — mesmo padrão de `art_name_is_safe` — para
/// testar a recusa (defeito 11, cuidado c) sem montar um WebSocket de
/// verdade. `None` cobre tanto "mesa sem humano nenhum" quanto "partida
/// ainda não começou"; as duas têm de recusar igual, porque não existe
/// assento nenhum para o pedido valer. Nasceu batizada para `ArmStop`
/// (`parada_pertence_ao_assento`) e ganhou o nome genérico quando
/// `ClientMessage::Concede` (defeito "concede-nao-concede") passou a
/// precisar da MESMA checagem — a regra nunca foi específica de parada, era
/// "seat é o assento humano?".
fn assento_pertence_ao_humano(assento_humano: Option<usize>, seat: usize) -> bool {
    assento_humano == Some(seat)
}

async fn encaminhar_resposta(
    out: &mpsc::Sender<Message>,
    respostas: &mut Option<std::sync::mpsc::Sender<Resposta>>,
    resposta: Resposta,
) {
    match respostas.as_ref() {
        Some(tx) => {
            if tx.send(resposta).is_err() {
                // A partida acabou e o agente foi dropado. Não é erro do
                // cliente — ele respondeu tarde — então continua sem
                // `ServerFrame::Error`. Mas DEIXA RASTRO: sem o log, uma
                // resposta que evapora aqui é indistinguível de uma que o
                // agente ignorou por `seq`, e as duas exigem investigações
                // completamente diferentes.
                warn!("resposta do cliente chegou depois do fim da partida; descartada");
                *respostas = None;
            }
        }
        None => {
            send_error(out, "não há assento humano nesta partida").await;
        }
    }
}

async fn send_error(out: &mpsc::Sender<Message>, message: &str) {
    warn!(message, "erro de protocolo em /ws/match");
    send_frame(out, &ServerFrame::Error { message: message.to_string() }).await;
}

/// Serializa e manda um frame; devolve `false` se o canal de saída já
/// fechou (cliente desconectado) para o chamador poder parar de trabalhar.
async fn send_frame(out: &mpsc::Sender<Message>, frame: &ServerFrame) -> bool {
    let text = match serde_json::to_string(frame) {
        Ok(t) => t,
        Err(err) => {
            error!(%err, "falha ao serializar ServerFrame");
            return true; // não é motivo para derrubar a conexão
        }
    };
    out.send(Message::Text(text)).await.is_ok()
}

// ---------------------------------------------------------------------------
// Arte local opcional
// ---------------------------------------------------------------------------

/// Extensões aceitas, e o tipo MIME de cada uma. A lista é fechada de propósito:
/// o diretório é do usuário, e servir qualquer arquivo que ele largue ali
/// transformaria uma pasta de arte num servidor de arquivos.
const ART_TYPES: [(&str, &str); 4] = [
    ("png", "image/png"),
    ("jpg", "image/jpeg"),
    ("jpeg", "image/jpeg"),
    ("webp", "image/webp"),
];

/// Onde procurar a arte que o usuário largou.
///
/// Herda do banco em vez de ter caminho próprio: o app desktop já resolve
/// `MTG_DB_PATH` para um caminho absoluto em tempo de execução, porque o
/// executável não tem a raiz do repositório por diretório de trabalho. Colar a
/// arte no mesmo diretório faz ela funcionar no exe **sem fiação nova** — e o
/// usuário larga o arquivo ao lado do `catalog.db`, que é onde ele já sabe ir.
fn art_dir() -> PathBuf {
    if let Some(dir) = std::env::var_os("MTG_ART_DIR") {
        return PathBuf::from(dir);
    }
    if let Some(db) = std::env::var_os(mtg_db::DB_PATH_ENV) {
        if let Some(parent) = PathBuf::from(db).parent() {
            return parent.join("art");
        }
    }
    PathBuf::from("data/art")
}

/// `true` para nome que não consegue sair do diretório de arte.
///
/// Sem ponto e sem barra, então `..`, `..\\`, `%2e%2e` e caminho absoluto não
/// se formam — a extensão quem escolhe é a rota, não o pedido.
fn art_name_is_safe(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 40
        && name.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
}

/// Arte local opcional, para quem quiser trocar a do Scryfall por uma melhor.
///
/// O Scryfall é a fonte padrão e não passa de **745px** de largura para o Bolas
/// — medido nas 12 impressões, não suposto. Quem tiver um arquivo melhor larga
/// em `data/art/<nome>.<png|jpg|jpeg|webp>` e ele ganha; sem arquivo a rota
/// responde 404 e o cliente cai no Scryfall sozinho.
///
/// É por isso que arte da Wizards **nunca** entra no repositório: `data/` já
/// está no `.gitignore`, então o arquivo fica na máquina de quem baixou e o
/// repositório continua só com código.
async fn art(UrlPath(name): UrlPath<String>) -> impl IntoResponse {
    if !art_name_is_safe(&name) {
        return StatusCode::BAD_REQUEST.into_response();
    }
    // `tokio` aqui não tem a feature `fs`, e ler do disco direto no handler
    // travaria uma thread do executor. `spawn_blocking` é o mesmo caminho que
    // as rotas de catálogo já usam para o SQLite.
    let achado = tokio::task::spawn_blocking(move || {
        let dir = art_dir();
        ART_TYPES.iter().find_map(|(ext, mime)| {
            let path = dir.join(format!("{name}.{ext}"));
            std::fs::read(&path).ok().map(|bytes| (path, *mime, bytes))
        })
    })
    .await;

    match achado {
        Ok(Some((path, mime, bytes))) => {
            tracing::debug!(path = %path.display(), bytes = bytes.len(), "arte local servida");
            ([(axum::http::header::CONTENT_TYPE, mime)], bytes).into_response()
        }
        Ok(None) => StatusCode::NOT_FOUND.into_response(),
        Err(err) => {
            error!(%err, "falha ao ler arte local");
            StatusCode::INTERNAL_SERVER_ERROR.into_response()
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]
    use super::*;
    use mtg_core::view::Observer;

    #[test]
    fn nome_de_arte_nao_escapa_do_diretorio() {
        assert!(art_name_is_safe("menu-bolas"));
        assert!(art_name_is_safe("bolas2"));
        // Ponto e barra são o que forma travessia; sem eles não há `..`,
        // nem caminho absoluto, nem extensão escolhida por quem pede.
        for hostil in [
            "..",
            "../secret",
            "..\\secret",
            "menu.bolas",
            "/etc/passwd",
            "C:\\Windows",
            "menu%2ebolas",
            "MENU",
            "",
        ] {
            assert!(!art_name_is_safe(hostil), "deveria recusar {hostil:?}");
        }
        assert!(!art_name_is_safe(&"a".repeat(41)), "nome longo demais deve cair");
    }

    /// (3) do defeito 11: parada de um assento que não é o humano desta
    /// mesa é recusada. `None` cobre a mesa sem humano nenhum (partida de
    /// bots, ou ainda não começou); `Some(1)` cobre o caso hostil de pedir a
    /// parada de um assento ALHEIO enquanto se está sentado no 0.
    #[test]
    fn parada_de_outro_assento_e_recusada() {
        assert!(!assento_pertence_ao_humano(None, 0));
        assert!(!assento_pertence_ao_humano(Some(1), 0));
        assert!(assento_pertence_ao_humano(Some(0), 0));
    }

    /// Mesma checagem de `parada_de_outro_assento_e_recusada`, agora para
    /// `ClientMessage::Concede` (defeito "concede-nao-concede") — a função é
    /// a mesma, e é exatamente esse reaproveitamento que este teste tranca:
    /// se um dia `assento_pertence_ao_humano` ganhar um caso especial só
    /// para `ArmStop`, este teste quebra.
    #[test]
    fn concessao_de_outro_assento_e_recusada() {
        assert!(!assento_pertence_ao_humano(None, 0));
        assert!(!assento_pertence_ao_humano(Some(1), 0));
        assert!(assento_pertence_ao_humano(Some(0), 0));
    }

    #[test]
    fn diretorio_de_arte_segue_o_banco() {
        // O app desktop resolve `MTG_DB_PATH` para caminho absoluto em tempo de
        // execução. Herdar dele é o que faz a arte local funcionar no exe sem
        // uma variável de ambiente a mais para o usuário configurar.
        let anterior = std::env::var_os(mtg_db::DB_PATH_ENV);
        std::env::remove_var("MTG_ART_DIR");
        std::env::set_var(mtg_db::DB_PATH_ENV, "/qualquer/lugar/catalog.db");
        assert_eq!(art_dir(), PathBuf::from("/qualquer/lugar").join("art"));

        std::env::set_var("MTG_ART_DIR", "/outro/lugar");
        assert_eq!(art_dir(), PathBuf::from("/outro/lugar"), "MTG_ART_DIR tem de vencer");

        std::env::remove_var("MTG_ART_DIR");
        match anterior {
            Some(v) => std::env::set_var(mtg_db::DB_PATH_ENV, v),
            None => std::env::remove_var(mtg_db::DB_PATH_ENV),
        }
    }

    fn params() -> CardsParams {
        CardsParams {
            q: None,
            o: None,
            colors: None,
            cmode: None,
            card_type: None,
            tl: None,
            mv: None,
            mvmax: None,
            cost: None,
            rarity: None,
            set: None,
            playable: None,
            limit: None,
            offset: None,
        }
    }

    #[test]
    fn limit_is_capped_and_defaulted() {
        let q = build_query(&params()).expect("query padrão");
        assert_eq!(q.limit, DEFAULT_PAGE_LIMIT);
        assert_eq!(q.offset, 0);

        let mut p = params();
        p.limit = Some("999999".into());
        assert_eq!(build_query(&p).expect("limit alto").limit, MAX_PAGE_LIMIT);

        // limit=0 devolveria página vazia para sempre — sobe para 1.
        p.limit = Some("0".into());
        assert_eq!(build_query(&p).expect("limit zero").limit, 1);
    }

    #[test]
    fn lookup_names_are_trimmed_deduped_and_capped() {
        let nomes = vec![
            "  Lightning Bolt ".to_string(),
            "lightning bolt".to_string(),
            String::new(),
            "Forest".to_string(),
        ];
        // Repetição em caixa diferente é a mesma carta; a ordem de chegada fica.
        assert_eq!(
            normalize_lookup_names(nomes).expect("nomes válidos"),
            vec!["Lightning Bolt".to_string(), "Forest".to_string()]
        );

        let demais = vec!["Forest".to_string(); MAX_LOOKUP_NAMES + 1];
        assert!(matches!(normalize_lookup_names(demais), Err(ApiFailure::BadRequest(_))));

        let longo = vec!["x".repeat(MAX_NAME_BYTES + 1)];
        assert!(matches!(normalize_lookup_names(longo), Err(ApiFailure::BadRequest(_))));
    }

    #[test]
    fn malformed_numbers_are_rejected_not_ignored() {
        let mut p = params();
        p.limit = Some("abc".into());
        assert!(matches!(build_query(&p), Err(ApiFailure::BadRequest(_))));

        let mut p = params();
        p.mv = Some("-1".into());
        assert!(matches!(build_query(&p), Err(ApiFailure::BadRequest(_))));

        let mut p = params();
        p.offset = Some("1e9".into());
        assert!(matches!(build_query(&p), Err(ApiFailure::BadRequest(_))));
    }

    #[test]
    fn colors_accept_letters_commas_and_names() {
        assert_eq!(parse_colors(Some("WU")).expect("letras"), Some(vec![Color::White, Color::Blue]));
        assert_eq!(parse_colors(Some("w,u")).expect("vírgula"), Some(vec![Color::White, Color::Blue]));
        assert_eq!(
            parse_colors(Some("white blue")).expect("nomes"),
            Some(vec![Color::White, Color::Blue])
        );
        // Repetição não duplica o filtro.
        assert_eq!(parse_colors(Some("GG")).expect("repetido"), Some(vec![Color::Green]));
        assert_eq!(parse_colors(Some("  ")).expect("vazio"), None);
        assert!(parse_colors(Some("roxo")).is_err());
    }

    #[test]
    fn types_and_playable_parse_or_fail_loudly() {
        assert_eq!(
            parse_types(Some("creature,land")).expect("tipos"),
            Some(vec![CardType::Creature, CardType::Land])
        );
        assert!(parse_types(Some("planeswalkerr")).is_err());

        assert_eq!(parse_bool(Some("true")).expect("bool"), Some(true));
        assert_eq!(parse_bool(Some("0")).expect("bool"), Some(false));
        assert_eq!(parse_bool(None).expect("bool"), None);
        assert!(parse_bool(Some("talvez")).is_err());
    }

    #[test]
    fn blank_text_filter_is_dropped() {
        let mut p = params();
        p.q = Some("   ".into());
        assert!(build_query(&p).expect("query").text.is_none());

        p.q = Some("  bolt  ".into());
        assert_eq!(build_query(&p).expect("query").text.as_deref(), Some("bolt"));
    }

    // -----------------------------------------------------------------
    // Frame `start`: mesa de dois a quatro
    // -----------------------------------------------------------------

    /// Estado com os decks reais do catálogo. Sem banco em disco no diretório
    /// do crate, `legality` fica `None` e a validação cai na estrutural — que é
    /// o que estes testes exercitam (tamanho, singleton, comandante).
    fn table_state() -> Arc<AppState> {
        let (db, decks) = match crate::catalog::load() {
            Ok(v) => v,
            Err(err) => panic!("catálogo não carregou: {err}"),
        };
        assert!(decks.len() >= 6, "catálogo com {} decks: pouco para a mesa", decks.len());
        Arc::new(AppState::new(Arc::new(db), decks))
    }

    fn seat(deck: &str) -> SeatRequest {
        SeatRequest { deck: deck.to_string(), bot: None, commander: None, human: false }
    }

    /// Descarta o assento humano de propósito: os testes de montagem de mesa
    /// perguntam sobre a MESA, e quem cuida do humano é `mesa_com_humano`
    /// logo abaixo. Espalhar `.0` por vinte asserções só ia esconder o que
    /// cada uma checa.
    fn commander_table(state: &AppState, count: usize) -> Result<TableRequest, String> {
        mesa_com_humano(state, count).map(|(table, _)| table)
    }

    fn mesa_com_humano(
        state: &AppState,
        count: usize,
    ) -> Result<(TableRequest, Option<usize>), String> {
        let seats: Vec<SeatRequest> = (0..count).map(|_| seat("conclave-of-emmara")).collect();
        build_table(state, &seats, Some("commander"), Observer::Spectator, 7)
    }

    #[test]
    fn assento_humano_e_achado_pelo_indice() {
        let state = table_state();
        let mut seats: Vec<SeatRequest> =
            (0..4).map(|_| seat("conclave-of-emmara")).collect();
        seats[2].human = true;
        let (_, humano) =
            build_table(&state, &seats, Some("commander"), Observer::Spectator, 7)
                .expect("mesa de quatro em Commander devia montar");
        assert_eq!(humano, Some(2));
    }

    #[test]
    fn sem_pedido_nenhum_assento_e_humano() {
        let state = table_state();
        let (_, humano) = mesa_com_humano(&state, 4).expect("mesa devia montar");
        assert_eq!(humano, None, "mesa só de bots não pode nascer com humano");
    }

    /// Duas respostas chegando pela mesma conexão não teriam como ser
    /// atribuídas ao assento certo. Recusar é a única saída honesta — o
    /// contrário seria adivinhar.
    #[test]
    fn dois_assentos_humanos_sao_recusados() {
        let state = table_state();
        let mut seats: Vec<SeatRequest> =
            (0..4).map(|_| seat("conclave-of-emmara")).collect();
        seats[0].human = true;
        seats[3].human = true;
        let erro = build_table(&state, &seats, Some("commander"), Observer::Spectator, 7)
            .expect_err("dois humanos deviam ser recusados");
        assert!(erro.contains("só um assento pode ser humano"), "mensagem foi: {erro}");
    }

    /// Quem senta no assento 3 tem que ver a MÃO DELE.
    ///
    /// `perspective` decide qual mão vem aberta no `GameView`. Com o padrão
    /// (`player0`) e o humano no assento 3, ele jogaria sem ver as próprias
    /// cartas e vendo as de outro — pior que não ver mão nenhuma. Por isso o
    /// observador é derivado do assento e ignora o que o frame pediu.
    #[test]
    fn a_transmissao_segue_o_assento_humano() {
        let state = table_state();
        for assento in 0..4usize {
            let mut seats: Vec<SeatRequest> =
                (0..4).map(|_| seat("conclave-of-emmara")).collect();
            seats[assento].human = true;
            let (table, humano) = build_table(
                &state,
                &seats,
                Some("commander"),
                // De propósito o "errado": mesmo pedindo espectador, a mesa
                // com humano transmite a visão dele.
                Observer::Spectator,
                7,
            )
            .expect("mesa devia montar");
            assert_eq!(humano, Some(assento));
            assert_eq!(
                table.observer,
                Observer::Player(mtg_core::ids::PlayerId(assento as u8)),
                "assento {assento} não recebeu a própria visão",
            );
        }
    }

    /// O bot pedido para o assento humano não é descartado: ele vira a
    /// reserva que decide se o jogador cair. Sem isto, uma desconexão
    /// prenderia também os OUTROS jogadores da mesa.
    #[test]
    fn assento_humano_mantem_o_bot_como_reserva() {
        let state = table_state();
        let mut seats: Vec<SeatRequest> =
            (0..4).map(|_| seat("conclave-of-emmara")).collect();
        seats[1].human = true;
        seats[1].bot = Some("greedy".to_string());
        let (table, humano) =
            build_table(&state, &seats, Some("commander"), Observer::Spectator, 7)
                .expect("mesa devia montar");
        assert_eq!(humano, Some(1));
        assert_eq!(table.seats[1].bot, "greedy");
    }

    /// Cliente antigo manda `deckA`/`deckB` e mais nada. Se isto quebrar, a
    /// versão publicada da UI para de iniciar partida sem aviso de compilador.
    /// O FIO DO ATAQUE, capturado do navegador em 28/08/2026 e colado aqui
    /// sem editar uma vírgula.
    ///
    /// O jogador clicava "Confirmar ataque (1)", o cliente mandava isto, e o
    /// servidor não respondia nada — nem `Rejected`, nem `Error`. Este teste
    /// separa as duas explicações possíveis: ou a mensagem não desserializa
    /// (e o bug é de contrato), ou desserializa (e o bug é depois). Sem ele a
    /// investigação fica escolhendo hipótese por gosto.
    #[test]
    fn declare_attack_do_navegador_desserializa() {
        let raw = r#"{"type":"declareAttack","seq":4,"assignments":[[25,{"Player":1}]]}"#;
        match serde_json::from_str::<ClientMessage>(raw) {
            Ok(ClientMessage::DeclareAttack { seq, assignments }) => {
                assert_eq!(seq, 4, "o seq tem que atravessar o fio intacto");
                assert_eq!(
                    assignments,
                    vec![(
                        mtg_core::ids::ObjectId(25),
                        mtg_core::event::Defender::Player(mtg_core::ids::PlayerId(1))
                    )],
                    "o par (criatura, defensor) tem que chegar exatamente como saiu do cliente"
                );
            }
            Ok(outra) => panic!("desserializou como outra variante: {outra:?}"),
            Err(err) => panic!("o frame REAL do navegador não desserializa: {err}"),
        }
    }

    #[test]
    fn start_antigo_continua_desserializando() {
        let raw = r#"{"type":"start","deckA":"goblin-onslaught","deckB":"azorius-control","seed":9}"#;
        let msg = match serde_json::from_str::<ClientMessage>(raw) {
            Ok(m) => m,
            Err(err) => panic!("frame antigo deixou de desserializar: {err}"),
        };
        let ClientMessage::Start { deck_a, deck_b, format, seats, seed, speed, .. } = msg else {
            panic!("frame antigo virou outra variante");
        };
        assert_eq!(deck_a.as_deref(), Some("goblin-onslaught"));
        assert_eq!(deck_b.as_deref(), Some("azorius-control"));
        assert_eq!(seed, 9);
        assert_eq!(speed, 1.0, "speed omitido tem de cair no padrão");
        assert!(format.is_none());
        assert!(seats.is_empty(), "frame antigo não declara assento");
    }

    #[test]
    fn start_novo_le_assentos_formato_e_comandante() {
        let raw = r#"{"type":"start","format":"commander","seed":3,"speed":2.0,
            "seats":[{"deck":"a","bot":"greedy","commander":"Emmara, Soul of the Accord"},
                     {"deck":"b"}]}"#;
        let msg = match serde_json::from_str::<ClientMessage>(raw) {
            Ok(m) => m,
            Err(err) => panic!("frame novo não desserializa: {err}"),
        };
        let ClientMessage::Start { format, seats, deck_a, speed, .. } = msg else {
            panic!("frame novo virou outra variante");
        };
        assert_eq!(format.as_deref(), Some("commander"));
        assert_eq!(speed, 2.0);
        assert!(deck_a.is_none());
        assert_eq!(seats.len(), 2);
        assert_eq!(seats[0].bot.as_deref(), Some("greedy"));
        assert_eq!(seats[0].commander.as_deref(), Some("Emmara, Soul of the Accord"));
        // Assento sem bot nem comandante é legal: os dois têm padrão.
        assert!(seats[1].bot.is_none() && seats[1].commander.is_none());
    }

    #[test]
    fn commander_monta_de_dois_a_quatro_assentos() {
        let state = table_state();
        for count in MIN_SEATS..=MAX_SEATS {
            let table = match commander_table(&state, count) {
                Ok(t) => t,
                Err(err) => panic!("mesa de {count} devia montar: {err}"),
            };
            assert_eq!(table.seats.len(), count);
            assert_eq!(table.format, Format::Commander);
            // CR 903.6 — o comandante não está na biblioteca.
            for s in &table.seats {
                assert_eq!(s.deck.len(), 99, "biblioteca de {} não tem 99", s.name);
                assert!(s.commander.is_some(), "{} sem comandante", s.name);
            }
            // Mesmo deck em todos os assentos não pode virar nomes iguais.
            let mut names = table.player_names();
            names.sort();
            let total = names.len();
            names.dedup();
            assert_eq!(names.len(), total, "assentos com nome repetido");
        }
    }

    #[test]
    fn mesa_fora_da_faixa_responde_erro_e_nao_panico() {
        let state = table_state();
        for count in [0usize, 1, 5, 9] {
            let Err(message) = commander_table(&state, count) else {
                panic!("mesa de {count} passou e não devia");
            };
            assert!(
                message.contains("de 2 a 4"),
                "mensagem de {count} assentos não diz a faixa: {message}"
            );
        }
    }

    #[test]
    fn formato_de_duelo_recusa_tres_assentos() {
        let state = table_state();
        let seats: Vec<SeatRequest> = (0..3).map(|_| seat("goblin-onslaught")).collect();
        let Err(message) = build_table(&state, &seats, Some("modern"), Observer::Spectator, 1)
        else {
            panic!("Modern aceitou três jogadores");
        };
        assert!(message.contains("duelo"), "mensagem não explica o limite: {message}");
    }

    #[test]
    fn formato_desconhecido_vira_mensagem_e_nao_padrao_silencioso() {
        let state = table_state();
        let seats = vec![seat("goblin-onslaught"), seat("azorius-control")];
        let Err(message) = build_table(&state, &seats, Some("vintage"), Observer::Spectator, 1)
        else {
            panic!("formato inventado foi aceito");
        };
        assert!(message.contains("vintage"), "mensagem não cita o formato: {message}");
    }

    /// Formato omitido é o duelo casual — é o que a forma antiga do frame
    /// significava, e trocar esse padrão mudaria o resultado de cliente antigo.
    #[test]
    fn formato_omitido_cai_em_casual() {
        let state = table_state();
        let seats = vec![seat("goblin-onslaught"), seat("azorius-control")];
        let table = match build_table(&state, &seats, None, Observer::Spectator, 1) {
            Ok((t, _)) => t,
            Err(err) => panic!("duelo casual devia montar: {err}"),
        };
        assert_eq!(table.format, Format::Casual);
    }

    #[test]
    fn deck_de_sessenta_em_commander_devolve_as_violacoes_de_uma_vez() {
        let state = table_state();
        let seats = vec![seat("goblin-onslaught"), seat("conclave-of-emmara")];
        let Err(message) = build_table(&state, &seats, Some("commander"), Observer::Spectator, 1)
        else {
            panic!("deck de 60 passou em Commander");
        };
        assert!(message.contains("Assento 1"), "erro não diz o assento: {message}");
        // CR 903.5a (tamanho) e CR 903.3 (comandante) falham juntas, e as duas
        // têm de chegar na mesma resposta.
        assert!(message.contains("100"), "erro não cita o tamanho: {message}");
        assert!(message.contains("comandante"), "erro não cita o comandante: {message}");
        assert!(!message.contains("Assento 2"), "assento válido virou problema: {message}");
    }

    #[test]
    fn deck_desconhecido_no_assento_vira_mensagem() {
        let state = table_state();
        let seats = vec![seat("conclave-of-emmara"), seat("deck-que-nao-existe")];
        let Err(message) = build_table(&state, &seats, Some("commander"), Observer::Spectator, 1)
        else {
            panic!("deck inexistente foi aceito");
        };
        assert!(message.contains("deck-que-nao-existe"), "mensagem inútil: {message}");
    }

    #[test]
    fn comandante_pedido_pelo_cliente_ganha_do_declarado_na_lista() {
        let state = table_state();
        let mut seats = vec![seat("conclave-of-emmara"), seat("conclave-of-emmara")];
        seats[0].commander = Some("Adeliz, the Cinder Wind".to_string());
        let table = match build_table(&state, &seats, Some("commander"), Observer::Spectator, 1) {
            Ok((t, _)) => t,
            Err(err) => panic!("troca de comandante devia montar: {err}"),
        };
        let esperado = state.db.id_by_name("Adeliz, the Cinder Wind");
        assert!(esperado.is_some(), "catálogo sem a carta: o teste não afirmaria nada");
        assert_eq!(table.seats[0].commander, esperado);
        assert_ne!(table.seats[1].commander, esperado, "assento 2 devia manter o da lista");

        seats[0].commander = Some("Ornitorrinco Lendário".to_string());
        let Err(message) = build_table(&state, &seats, Some("commander"), Observer::Spectator, 1)
        else {
            panic!("comandante inexistente foi aceito");
        };
        assert!(message.contains("Ornitorrinco"), "mensagem não cita a carta: {message}");
    }

    #[test]
    fn bot_pedido_chega_ao_assento_e_ausente_cai_no_padrao() {
        let state = table_state();
        let mut seats = vec![seat("conclave-of-emmara"), seat("storm-of-adeliz")];
        seats[0].bot = Some("greedy".to_string());
        let table = match build_table(&state, &seats, Some("commander"), Observer::Spectator, 1) {
            Ok((t, _)) => t,
            Err(err) => panic!("mesa devia montar: {err}"),
        };
        assert_eq!(table.seats[0].bot, "greedy");
        assert_eq!(table.seats[1].bot, mtg_ai::DEFAULT_BOT);
    }

    #[test]
    fn nome_de_assento_repetido_ganha_sufixo() {
        let mut taken: Vec<String> = Vec::new();
        assert_eq!(unique_name("Emmara", &mut taken), "Emmara");
        assert_eq!(unique_name("Emmara", &mut taken), "Emmara #2");
        assert_eq!(unique_name("Emmara", &mut taken), "Emmara #3");
        assert_eq!(unique_name("Adeliz", &mut taken), "Adeliz");
    }

    /// Único teste que mexe em `MTG_DB_PATH` — o valor `:memory:` evita que
    /// rodar a suíte crie arquivo de banco na árvore do repositório.
    #[test]
    fn router_builds_with_all_catalog_routes() {
        std::env::set_var("MTG_DB_PATH", ":memory:");
        let db = match mtg_cards::build_database() {
            Ok(db) => db,
            Err(err) => panic!("catálogo não carregou: {err}"),
        };
        let state = Arc::new(AppState::new(Arc::new(db), Vec::new()));
        // Rota duplicada ou conflito de padrão viraria pânico aqui, não 404
        // em produção.
        let _router = build_router(state);
    }
}
