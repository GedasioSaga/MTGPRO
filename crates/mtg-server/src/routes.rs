//! Rotas HTTP/WS, estado compartilhado e o laço de reprodução do WebSocket.
//!
//! Pausa/retomada/passo controlam só a *reprodução* — a simulação em si
//! (`sim::run_match_blocking`) roda inteira, sem parar, numa thread
//! bloqueante à parte; o que este módulo pausa é a entrega dos frames já
//! computados ao cliente. Ver `docs/ENGINE_CONTRACT.md`.
use std::collections::hash_map::Entry;
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::{Path as UrlPath, Query, State};
use axum::http::{HeaderValue, StatusCode};
use axum::response::IntoResponse;
use axum::routing::{get, post};
use axum::{Json, Router};
use futures_util::{SinkExt, StreamExt};
use mtg_core::card::{CardDatabase, CardDef};
use mtg_core::ids::CardDefId;
use mtg_core::mana::Color;
use mtg_core::types::CardType;
use mtg_db::{CardBrief, CardPage, CardQuery, CardStore, CatalogStats, ColorMode, PrintingPage};
use serde::{Deserialize, Serialize};
use tokio::sync::{mpsc, Notify};
use tower_http::cors::{AllowOrigin, Any, CorsLayer};
use tower_http::services::{ServeDir, ServeFile};
use tower_http::trace::TraceLayer;
use tracing::{error, warn};

use mtg_cards::{DeckList, Format};
use mtg_format::{validate_with, CatalogLegality, LegalitySource, ScryfallLegality, Violation};

use crate::atualiza_cartas::orquestrador::PartidaEmAndamento;
use crate::catalog::{CatalogPool, DeckInfo};
use crate::forge::{self, AssentoForge, LinhaPonte, PedidoForge};
use crate::human::{LigacaoHumana, Resposta};
use crate::protocol::{
    ClientMessage, DeckLegality, DeckSummary, EmbeddedCard, Engine, EngineStatus, EnginesResponse,
    ForgeDecksResponse, FormatSummary, HealthResponse, Perspective, SeatRequest, ServerFrame,
};
use crate::protocol::MAX_ITENS_POR_RESPOSTA;
use crate::sim::{self, MatchRequest, Seat, TableRequest, MAX_SEATS, MIN_SEATS};

/// Teto de itens por página. Existe para que um `limit=999999` de cliente
/// distraído não vire uma resposta de dezenas de MB — que é exatamente o que
/// o antigo `/api/cards` fazia com o catálogo inteiro.
const MAX_PAGE_LIMIT: usize = 200;
const DEFAULT_PAGE_LIMIT: usize = 60;

pub struct AppState {
    pub db: Arc<CardDatabase>,
    /// Só as cartas escritas à mão em Lua.
    ///
    /// Separado de `db` desde que existe `catalogo_de_partida`: `db` passou a
    /// ser o catálogo FUNDIDO (Lua + tudo que o SQLite marca jogável), e há
    /// dois lugares onde usar o fundido no lugar do curado causa estrago —
    /// `load_legality` (ver `com_curadas`) e `open_store`, que **semeia o
    /// SQLite** com o que recebe. Semear com o fundido regrava as linhas
    /// importadas por cima com dados de carta curada, e carta curada não tem
    /// `oracle_id` — o efeito medido foi 11.307 cartas perdendo o `oracle_id`
    /// no banco, em silêncio, na simples subida do servidor.
    pub curadas: Arc<CardDatabase>,
    pub decks: Vec<DeckInfo>,
    /// Banimento e rotação de verdade, vindos do Scryfall. `None` quando o
    /// banco não tem esse dado — ver `AppState::violations`.
    pub legality: Option<ScryfallLegality>,
}

impl AppState {
    pub fn new(db: Arc<CardDatabase>, decks: Vec<DeckInfo>) -> AppState {
        let legality = crate::catalog::load_legality(&db);
        AppState { legality, curadas: Arc::clone(&db), db, decks }
    }

    /// Como `new`, mas com a lista de curadas dada à parte.
    ///
    /// Existe por causa de `catalogo_de_partida`: desde que o servidor funde o
    /// catálogo Lua com tudo que o SQLite marca jogável, `self.db` deixou de
    /// ser "as cartas escritas à mão" e passou a ser ~11 mil. Passar esse `db`
    /// grande para `load_legality` alimenta `ScryfallLegality::with_curated`,
    /// e o contrato de `curated` é **"conhecida, logo legal em qualquer
    /// formato"** (`scryfall_legality.rs`, `legal_in`) — pensado para as
    /// poucas cartas antigas que o bulk descarta por serem digital-only.
    ///
    /// Hoje isso não muda veredito nenhum: as 11.307 jogáveis têm `legalities`
    /// preenchido, então `get()` sempre acha e o ramo de `curated` nunca é
    /// alcançado. Mas é bomba armada — o próprio importador documenta que
    /// "`legalities` ausente não é o mesmo que ilegal", e no dia em que entrar
    /// uma jogável sem esse dado ela viraria legal em todo formato **em
    /// silêncio**, sem nunca ter sido vetada à mão.
    ///
    /// Por isso a curadoria continua sendo só o catálogo Lua, e o catálogo
    /// fundido serve apenas para resolver nome e expandir baralho.
    pub fn com_curadas(
        db: Arc<CardDatabase>,
        decks: Vec<DeckInfo>,
        curadas: Arc<CardDatabase>,
    ) -> AppState {
        let legality = crate::catalog::load_legality(&curadas);
        AppState { legality, curadas, db, decks }
    }

    pub fn deck(&self, id: &str) -> Option<&DeckInfo> {
        self.decks.iter().find(|d| d.id == id)
    }

    /// Tudo que impede esta lista de ser jogada neste formato, de uma vez só —
    /// `mtg-format` devolve o conjunto inteiro, e quem monta deck quer a lista
    /// inteira, não um problema por rodada.
    ///
    /// Recebe `&DeckList`, não `&DeckInfo`: um deck do catálogo passa
    /// `&d.list`, e um baralho embutido (`SeatRequest::deck_list`) não tem
    /// `DeckInfo` nenhum — só existe a lista que chegou na mensagem. As duas
    /// origens passam pela MESMA validação a partir daqui.
    ///
    /// Sem índice do Scryfall a checagem cai em `CatalogLegality`, que valida
    /// tamanho, cópias, singleton, identidade de cor e raridade mas **não**
    /// banimento. Degradar assim é melhor que o alternativo: o índice vazio
    /// responde "ilegal" para tudo, e aí nenhuma partida começaria.
    pub fn violations(&self, deck: &DeckList, format: Format) -> Vec<Violation> {
        let result = match &self.legality {
            Some(index) => self.validate(deck, format, index),
            None => self.validate(deck, format, &CatalogLegality::new(&self.db)),
        };
        result.err().unwrap_or_default()
    }

    fn validate<L: LegalitySource + ?Sized>(
        &self,
        deck: &DeckList,
        format: Format,
        legality: &L,
    ) -> Result<(), Vec<Violation>> {
        validate_with(deck, &self.db, format, legality)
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

/// Estado das rotas de catálogo. As conexões do SQLite ficam no
/// `CatalogPool`, uma consulta por conexão livre. Toda consulta roda em
/// `spawn_blocking`, então nenhum lock é segurado através de um `await`.
struct CatalogState {
    store: Option<CatalogPool>,
    /// Catálogo curado em Lua, servido inteiro pela rota legada.
    curated: Arc<CardDatabase>,
}

pub fn build_router(state: Arc<AppState>) -> Router {
    let catalog = Arc::new(CatalogState {
        // `curadas`, NAO `db`: open_pool SEMEIA o SQLite com o que recebe, e
        // desde catalogo_de_partida o `db` e o catalogo fundido. Semear com ele
        // regrava as linhas importadas por cima com dados de carta curada, que
        // nao tem oracle_id — 11.307 cartas o perderam em silencio na subida.
        store: crate::catalog::open_pool(&state.curadas),
        curated: state.db.clone(),
    });
    aquecer_catalogo(Arc::clone(&catalog));

    let catalog_api = Router::new()
        .route("/api/cards", get(cards))
        .route("/api/cards/lookup", post(lookup_cards))
        .route("/api/cards/:oracle_id", get(card_by_oracle_id))
        .route("/api/cards/:oracle_id/printings", get(printings_by_oracle_id))
        .route("/api/catalog", get(curated_catalog))
        .route("/api/stats", get(stats))
        .with_state(catalog);

    // O Laboratório monta cada mesa com os decks e o catálogo do `AppState`;
    // o resto do estado dele (as rodadas) é só dele.
    let laboratorio = crate::laboratorio::rotas::rotas(Arc::clone(&state));

    // EDHREC e MTGJSON com cópia em `data/cache` (ver `fontes`). Estado
    // próprio: a pasta do cache e o cliente HTTP, nada do `AppState`.
    let fontes = crate::fontes::rotas(Arc::new(crate::fontes::Fontes::do_ambiente()));

    let api = Router::new()
        .route("/api/health", get(health))
        .route("/api/decks", get(decks))
        .route("/api/formats", get(formats))
        .route("/api/engines", get(engines))
        .route("/api/forge/decks", get(forge_decks))
        .route("/api/art/:name", get(art))
        .route("/ws/match", get(ws_match))
        .with_state(state)
        .merge(catalog_api)
        .merge(laboratorio)
        .merge(fontes)
        .merge(crate::atualiza_cartas::estado::rotas_do_processo());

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

/// Quais motores o lobby pode oferecer. O do Forge é conferido a cada
/// chamada (Java, jar e clone no disco): o usuário pode instalar o Java com
/// o servidor no ar, e um cache diria "indisponível" até reiniciar.
///
/// O lobby do Duelo chama esta rota ao abrir, e é aqui que a JVM reserva do
/// Forge começa a subir (`forge::reserva`): o clique em Iniciar vem segundos
/// depois e leva a JVM já pronta, ou quase.
async fn engines() -> Json<EnginesResponse> {
    motores(forge::estado_do_motor_e_reserva).await
}

/// A resposta de `GET /api/engines` com o estado do Forge dado por
/// `estado_do_forge`. Em `spawn_blocking` porque procurar o Java percorre o
/// `PATH` inteiro no sistema de arquivos.
async fn motores(estado_do_forge: fn() -> EngineStatus) -> Json<EnginesResponse> {
    let forge = tokio::task::spawn_blocking(estado_do_forge).await.unwrap_or_else(|err| {
        EngineStatus {
            ok: false,
            motivo: Some(format!("falha ao conferir o motor do Forge: {err}")),
            forge_commit: None,
        }
    });
    Json(EnginesResponse { mtgpro: EngineStatus::pronto(), forge })
}

/// `GET /api/forge/decks` — os `.dck` do Forge de mesa, para a tela importar
/// com um botão. Sem parâmetro DE PROPÓSITO: a pasta é decidida pelo servidor
/// (`decks_forge::resolver_pasta`), nunca pelo pedido. Pasta ausente responde
/// 200 com lista vazia e `aviso`; ver `decks_forge::ler_decks`.
///
/// Em `spawn_blocking` pelo mesmo motivo de `art`: ler do disco direto no
/// handler travaria uma thread do executor.
async fn forge_decks() -> Result<Json<ForgeDecksResponse>, ApiFailure> {
    tokio::task::spawn_blocking(|| {
        crate::decks_forge::ler_decks_do_forge(|chave| std::env::var_os(chave))
    })
    .await
    .map(Json)
    .map_err(|err| ApiFailure::Internal(format!("falha ao ler os decks do Forge: {err}")))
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
///
/// Nome que não casa inteiro tenta a face da frente (`find_by_front_faces`):
/// `"Agadeem's Awakening"`, como o `.dck` do Forge escreve, volta em `items`
/// como a carta inteira `"Agadeem's Awakening // Agadeem, the Undercrypt"` e
/// sai de `missing`. O que ainda sobra tenta as outras faces
/// (`find_by_back_faces`): `"Insectile Aberration"`, que a mesa recebe da
/// carta já transformada, volta como `"Delver of Secrets // Insectile
/// Aberration"`. Quem chamou liga o pedido à carta pelas faces do nome.
async fn lookup_cards(
    State(state): State<Arc<CatalogState>>,
    Json(body): Json<LookupBody>,
) -> Result<Json<LookupResponse>, ApiFailure> {
    let pedidos = normalize_lookup_names(body.names)?;
    let consulta = pedidos.clone();
    let (items, por_face) = blocking_query(state, move |store| {
        let mut items = store.find_by_names(&consulta)?;
        let exatos: HashSet<String> = items.iter().map(|c| c.summary.name.to_lowercase()).collect();
        let sobra: Vec<String> = consulta.into_iter().filter(|n| !exatos.contains(&n.to_lowercase())).collect();
        let pela_frente = store.find_by_front_faces(&sobra)?;
        let resolvidos_pela_frente: HashSet<String> =
            pela_frente.iter().map(|(pedido, _)| pedido.to_lowercase()).collect();
        let sobra: Vec<String> =
            sobra.into_iter().filter(|n| !resolvidos_pela_frente.contains(&n.to_lowercase())).collect();
        let por_tras = store.find_by_back_faces(&sobra)?;

        let mut por_face: HashSet<String> = HashSet::new();
        let mut ja_na_lista = exatos;
        for (pedido, carta) in pela_frente.into_iter().chain(por_tras) {
            por_face.insert(pedido.to_lowercase());
            // Duas faces (ou grafias) da mesma carta trazem a carta uma vez só.
            if ja_na_lista.insert(carta.summary.name.to_lowercase()) {
                items.push(carta);
            }
        }
        // A ordem alfabética que o lookup exato já devolvia.
        items.sort_by(|a, b| a.summary.name.cmp(&b.summary.name));
        Ok((items, por_face))
    })
    .await?;

    let achados: HashSet<String> =
        items.iter().map(|c| c.summary.name.to_lowercase()).collect();
    let missing = pedidos
        .into_iter()
        .filter(|n| {
            let chave = n.to_lowercase();
            !achados.contains(&chave) && !por_face.contains(&chave)
        })
        .collect();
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

/// Paga o arquivo frio do catálogo logo na subida (ver `CatalogPool::aquecer`),
/// numa thread própria: a subida não espera, e `build_router` também roda
/// fora de uma runtime tokio, onde `spawn_blocking` entraria em pânico.
fn aquecer_catalogo(catalog: Arc<CatalogState>) {
    let aquecimento = std::thread::Builder::new().name("aquece-catalogo".to_string()).spawn(move || {
        let Some(pool) = catalog.store.as_ref() else {
            return;
        };
        let inicio = Instant::now();
        match pool.aquecer() {
            Some(Ok(_)) => tracing::info!(ms = inicio.elapsed().as_millis(), "catálogo aquecido"),
            Some(Err(err)) => warn!(%err, "aquecimento do catálogo falhou"),
            None => warn!("aquecimento do catálogo sem conexão sã"),
        }
    });
    if let Err(err) = aquecimento {
        warn!(%err, "não deu para abrir a thread de aquecimento do catálogo");
    }
}

/// Roda uma consulta do SQLite fora da runtime async, na primeira conexão
/// livre do pool. A conexão é travada dentro do `spawn_blocking` e solta
/// antes do retorno, então nenhum guard atravessa `await`.
async fn blocking_query<T, F>(state: Arc<CatalogState>, work: F) -> Result<T, ApiFailure>
where
    T: Send + 'static,
    F: FnOnce(&CardStore) -> Result<T, mtg_db::DbError> + Send + 'static,
{
    let result = tokio::task::spawn_blocking(move || {
        let Some(pool) = state.store.as_ref() else {
            return Err(ApiFailure::Unavailable("catálogo indisponível".to_string()));
        };
        // `None` só quando toda conexão foi envenenada por uma requisição que
        // entrou em pânico com ela na mão; 503 é melhor que propagar o pânico.
        let Some(resposta) = pool.com_conexao(work) else {
            return Err(ApiFailure::Unavailable("catálogo em estado inconsistente".to_string()));
        };
        resposta.map_err(|err| {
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
    // O SQLite pagina em i64. Offset acima disso é pedido impossível, não
    // página vazia — e o banco recusaria com erro interno (500).
    if i64::try_from(offset).is_err() {
        return Err(ApiFailure::BadRequest(format!("offset {offset} fora da faixa")));
    }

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
                    let found = state.violations(&d.list, format);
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
                state.decks.iter().filter(|d| state.violations(&d.list, format).is_empty()).count();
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

/// Teto de tamanho de mensagem do WebSocket. Sem isto o teto real é o padrão
/// do `axum` (64 MiB): `serde_json` já aloca o corpo inteiro ANTES de
/// `MAX_EMBEDDED_ENTRIES`/`MAX_EMBEDDED_LIBRARY` (abaixo) rejeitarem uma lista
/// grande demais, e os comentários que prometem esses tetos mentiam sobre o
/// que o cliente conseguia de fato mandar.
///
/// A conta que justifica o número: um `start` legítimo tem no máximo
/// `MAX_SEATS` (4) assentos, cada um com até `MAX_EMBEDDED_ENTRIES` (300)
/// linhas de até `MAX_NAME_BYTES` (256) bytes de nome — `{"name":"…","count":
/// 255},` fica em ~280 bytes por linha, então cada assento pesa ~84 KB e a
/// mesa inteira, ~336 KB. Dobrar isso dá folga a acento/aspas escapadas e
/// aos outros campos do frame, e ainda sobra mais de uma ordem de grandeza
/// até o teto: 1 MiB.
const MAX_WS_MESSAGE_BYTES: usize = 1024 * 1024;

async fn ws_match(
    headers: axum::http::HeaderMap,
    ws: WebSocketUpgrade,
    State(state): State<Arc<AppState>>,
) -> axum::response::Response {
    let origem = headers.get(axum::http::header::ORIGIN);
    if !origem_permitida(origem) {
        warn!(origem = ?origem, "upgrade de /ws/match recusado: Origin de fora");
        return StatusCode::FORBIDDEN.into_response();
    }
    ws.max_message_size(MAX_WS_MESSAGE_BYTES)
        .on_upgrade(move |socket| handle_socket(socket, state))
        .into_response()
}

/// `Origin` que pode abrir partida. O navegador manda o cabeçalho em todo
/// upgrade de WebSocket, e sem esta conferência qualquer página aberta podia
/// abrir `ws://127.0.0.1:<porta>/ws/match` e subir partidas e JVMs do Forge.
///
/// Passam: a própria máquina (`localhost`, `127.0.0.1`, `[::1]`, qualquer
/// porta, http ou https — o Vite em desenvolvimento e o app desktop, que
/// abre a janela em `http://127.0.0.1:<porta>`), os esquemas do Tauri, e
/// pedido SEM `Origin`, que é cliente fora de navegador (teste, `mesa-manual`)
/// — esse não é o vetor, porque página web não consegue omitir o cabeçalho.
fn origem_permitida(origem: Option<&HeaderValue>) -> bool {
    let Some(valor) = origem else { return true };
    let Ok(texto) = valor.to_str() else { return false };
    if matches!(texto, "tauri://localhost" | "http://tauri.localhost" | "https://tauri.localhost") {
        return true;
    }
    let Some(resto) = texto.strip_prefix("http://").or_else(|| texto.strip_prefix("https://")) else {
        return false;
    };
    // Porta só de dígitos; qualquer outra coisa depois do `:` faz o resto
    // inteiro ser tratado como host, e aí não casa com nenhum nome abaixo.
    let host = match resto.rsplit_once(':') {
        Some((h, porta)) if !porta.is_empty() && porta.bytes().all(|b| b.is_ascii_digit()) => h,
        _ => resto,
    };
    matches!(host, "localhost" | "127.0.0.1" | "[::1]")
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
    let mut respostas: Option<std::sync::mpsc::SyncSender<Resposta>> = None;
    // Assento do humano nesta mesa, ao lado de `respostas` pela mesma razão:
    // `None` quando não há humano (ou a mesa ainda não começou), e troca a
    // cada `start`. Sem isto, `ArmStop` não teria como recusar o pedido de
    // parada de um assento que não é o do próprio cliente (defeito 11,
    // cuidado c — entrada de cliente é hostil).
    let mut assento_humano: Option<usize> = None;

    while let Some(Ok(msg)) = ws_rx.next().await {
        let Message::Text(text) = msg else { continue };
        match serde_json::from_str::<ClientMessage>(text.as_str()) {
            Ok(ClientMessage::Start {
                deck_a,
                deck_b,
                format,
                seats,
                seed,
                speed,
                perspective,
                engine,
            }) => {
                if playback.as_ref().is_some_and(|h| !h.is_finished()) {
                    send_error(&out_tx, "partida já em andamento nesta conexão").await;
                    continue;
                }
                // O relógio de parede da partida, para o `Done` do Forge
                // (`com_duracao_de_parede`): conta deste `start`.
                let inicio_da_partida = Instant::now();
                let observer = perspective.observer();
                let db = state.db.clone();
                let (sim_tx, sim_rx) = mpsc::channel::<ServerFrame>(64);

                // Thread bloqueante dedicada nos três caminhos: o motor roda a
                // partida inteira numa chamada só e não pode compartilhar a
                // runtime async — e a JVM do Forge é lida por pipe bloqueante.
                if engine == Engine::Forge {
                    // Fases 2 e 4 da ponte: duelo construído ou Commander de
                    // 2 a 4, com ou sem humano, com os baralhos do lobby por
                    // nome de carta (ver `forge/mesa.rs`). Mesa fora disso é
                    // recusada aqui, antes de gastar uma JVM.
                    let pedido = match montar_partida_forge(
                        &state,
                        &seats,
                        deck_a.as_deref(),
                        deck_b.as_deref(),
                        format.as_deref(),
                        perspective,
                        seed,
                    ) {
                        Ok(p) => p,
                        Err(message) => {
                            send_error(&out_tx, &message).await;
                            continue;
                        }
                    };
                    // Mesma fila e mesmo teto do assento humano do motor
                    // MTGPRO: `choice`/`declareAttack`/`declareBlock`/
                    // `concede`/`armStop` chegam pelos mesmos braços abaixo, e
                    // a partida do Forge os escreve no stdin da JVM.
                    let ligacao = pedido.humano.map(|_| {
                        let (tx, rx) =
                            std::sync::mpsc::sync_channel::<Resposta>(crate::human::MAX_RESPOSTAS_NA_FILA);
                        respostas = Some(tx);
                        rx
                    });
                    if ligacao.is_none() {
                        respostas = None;
                    }
                    assento_humano = pedido.humano;
                    tokio::task::spawn_blocking(move || forge::run_partida_forge(pedido, sim_tx, ligacao));
                } else if seats.is_empty() {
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
                        // Com teto: cliente mandando `choice` em laço não
                        // cresce a fila sem fim (ver `encaminhar_resposta`).
                        let (tx, rx) =
                            std::sync::mpsc::sync_channel::<Resposta>(crate::human::MAX_RESPOSTAS_NA_FILA);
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
                let speed = velocidade_de_reproducao(speed);
                let ritmo_no_servidor = assento_humano.is_none();
                // Só o Forge: o motor MTGPRO já mede a partida no ritmo da
                // reprodução (ver `com_duracao_de_parede`).
                let inicio_de_parede = (engine == Engine::Forge).then_some(inicio_da_partida);
                // A partida conta até a reprodução acabar (ou ser abortada
                // quando o cliente sai): o motor MTGPRO calcula tudo antes, e
                // o usuário ainda está jogando. Enquanto isso, as cartas novas
                // não sobem a JVM de validação (`atualiza_cartas::orquestrador`).
                let partida = PartidaEmAndamento::comecar();
                playback = Some(tokio::spawn(async move {
                    let _partida = partida;
                    playback_loop(
                        sim_rx,
                        out_for_playback,
                        control_for_playback,
                        speed,
                        ritmo_no_servidor,
                        inicio_de_parede,
                    )
                    .await;
                }));
            }
            Ok(ClientMessage::Pause) => {
                if reproducao_pode_pausar(assento_humano) {
                    control.pause();
                } else {
                    // Sem `send_error`: o cliente fecha a mesa ao receber
                    // `error`. A tela já pausa a própria fila; aqui só não
                    // seguramos a pergunta do jogador atrás dos eventos.
                    tracing::debug!("pause com humano na mesa ignorado no servidor");
                }
            }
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
                    &respostas,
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
                    &respostas,
                    Resposta::Ataque { seq, assignments },
                )
                .await;
            }
            Ok(ClientMessage::DeclareBlock { seq, assignments }) => {
                encaminhar_resposta(
                    &out_tx,
                    &respostas,
                    Resposta::Bloqueio { seq, assignments },
                )
                .await;
            }
            // Fase 3 da ponte do Forge: dividir e reordenar. Mesma regra do
            // combate — quem confere a jogada é o motor —, mais o teto de
            // tamanho, que aqui é só forma: lista maior que qualquer pergunta
            // real não segue para a JVM. Recusa como `Rejected`, não `Error`:
            // a pergunta continua aberta e o cliente pode mandar de novo.
            Ok(ClientMessage::Divide { seq, amounts }) => {
                if amounts.len() > MAX_ITENS_POR_RESPOSTA {
                    send_frame(&out_tx, &ServerFrame::Rejected { seq, message: lista_longa(amounts.len()) }).await;
                } else {
                    encaminhar_resposta(&out_tx, &respostas, Resposta::Divisao { seq, quantias: amounts }).await;
                }
            }
            Ok(ClientMessage::Order { seq, top, bottom }) => {
                if top.len().saturating_add(bottom.len()) > MAX_ITENS_POR_RESPOSTA {
                    let n = top.len().saturating_add(bottom.len());
                    send_frame(&out_tx, &ServerFrame::Rejected { seq, message: lista_longa(n) }).await;
                } else {
                    encaminhar_resposta(&out_tx, &respostas, Resposta::Ordem { seq, topo: top, fundo: bottom }).await;
                }
            }
            // Pedidos de ESTADO por assento (parada armada, desistência): não
            // respondem pergunta nenhuma e chegam a qualquer momento. A guarda
            // de assento mora em `tratar_pedido_de_assento`, onde os testes
            // alcançam o mesmo caminho do socket.
            Ok(pedido @ (ClientMessage::ArmStop { .. } | ClientMessage::Concede { .. })) => {
                tratar_pedido_de_assento(&out_tx, &respostas, assento_humano, pedido).await;
            }
            // A divisão do dano de combate (motor do Forge): igual a
            // `DeclareAttack`, só encaminha — a regra é da ponte, que devolve
            // `Rejected` com o motivo quando a divisão não vale.
            Ok(ClientMessage::AssignCombatDamage { seq, assignments, to_defender }) => {
                encaminhar_resposta(
                    &out_tx,
                    &respostas,
                    Resposta::DanoDeCombate { seq, assignments, to_defender },
                )
                .await;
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
/// Pausar com humano na mesa seguraria o `Choice` atrás dos `Events` parados
/// enquanto o prazo da pergunta corre; por isso `handle_socket` só pausa mesa
/// sem humano (`reproducao_pode_pausar`).
///
/// `ritmo_no_servidor` é falso quando há humano na mesa. Aí a tela já toca
/// cada evento no ritmo dela, e dormir aqui também fazia o jogador esperar a
/// mesma animação DUAS vezes — medido em 11/10/2026: 1,7 s de sono no servidor
/// somados a 4,4 s de animação entre o fim do turno do oponente e a sua vez.
/// Sem humano a simulação não para para ninguém, e é este sono que impede a
/// partida inteira de chegar de uma vez.
///
/// `inicio_de_parede`, quando vem, troca a duração do `Done` pelo tempo de
/// PAREDE desde o `start` até este `Done` sair para o cliente — ver
/// [`com_duracao_de_parede`].
async fn playback_loop(
    mut rx: mpsc::Receiver<ServerFrame>,
    out: mpsc::Sender<Message>,
    control: Arc<PlaybackControl>,
    speed: f64,
    ritmo_no_servidor: bool,
    inicio_de_parede: Option<Instant>,
) {
    while let Some(frame) = rx.recv().await {
        let frame = com_duracao_de_parede(frame, inicio_de_parede);
        let is_final = matches!(frame, ServerFrame::Done { .. } | ServerFrame::Error { .. });

        if let ServerFrame::Events { ref events, .. } = frame {
            control.gate().await;
            if ritmo_no_servidor {
                let total_ms: f64 = events.iter().map(|e| e.suggested_duration_ms() as f64).sum();
                let delay_ms = (total_ms / speed).round() as u64;
                if delay_ms > 0 {
                    tokio::time::sleep(Duration::from_millis(delay_ms)).await;
                }
            }
        }

        if !send_frame(&out, &frame).await || is_final {
            return;
        }
    }
    // O canal fechou sem `Done` nem `Error`: a thread da partida morreu no
    // meio (pânico, saída antecipada). Sem este aviso o cliente ficava
    // esperando para sempre uma partida que já não existe.
    warn!("simulação encerrou sem frame final; avisando o cliente");
    let aviso = ServerFrame::Error {
        message: "a partida foi interrompida no servidor antes de terminar".to_string(),
    };
    send_frame(&out, &aviso).await;
}

/// O `Done` com a duração de parede, do `start` até agora.
///
/// Existe pelo motor do Forge: a duração que a ponte manda é a do motor, e
/// numa partida entre bots a JVM termina a partida inteira em segundos
/// enquanto a mesa a reproduz no ritmo da animação — medido em 12/10/2026, o
/// fim dizia 0:06 numa partida assistida por ~1 min. No motor MTGPRO isso não
/// acontece porque o canal de 64 frames segura a simulação no ritmo da
/// reprodução (um `events` por decisão); a ponte manda poucos `events`
/// grandes, a partida cabe inteira no canal e nada a segura. Chamado logo
/// antes do `Done` sair, depois do sono dos `events` que o antecedem, é o
/// tempo que o jogador de fato viu passar.
///
/// `None` deixa o frame como veio (o motor MTGPRO continua com a dele), e
/// qualquer frame que não seja `Done` passa igual.
fn com_duracao_de_parede(frame: ServerFrame, inicio: Option<Instant>) -> ServerFrame {
    match (frame, inicio) {
        (ServerFrame::Done { outcome, turns, summary, status, .. }, Some(inicio)) => ServerFrame::Done {
            outcome,
            turns,
            duration_ms: u64::try_from(inicio.elapsed().as_millis()).unwrap_or(u64::MAX),
            summary,
            status,
        },
        (frame, _) => frame,
    }
}

/// Faixa aceita de `speed` no `start`. Abaixo de 0,1 cada lote dormiria mais
/// de dez vezes a própria duração (com `1e-9`, para sempre); acima de 100 o
/// sono some e a partida chega de rajada.
const VELOCIDADE_MIN: f64 = 0.1;
const VELOCIDADE_MAX: f64 = 100.0;

/// `speed` do cliente dentro da faixa. Zero, negativo e não-finito não têm
/// sentido como velocidade e voltam ao padrão (1x), não ao teto.
fn velocidade_de_reproducao(speed: f64) -> f64 {
    if speed.is_finite() && speed > 0.0 {
        speed.clamp(VELOCIDADE_MIN, VELOCIDADE_MAX)
    } else {
        1.0
    }
}

/// Pausar a REPRODUÇÃO só vale com mesa sem humano.
///
/// Com humano, `gate()` segurava os `Events` e o `Choice` ficava preso atrás
/// deles no canal — mas o prazo da pergunta (`human::LIMITE_PADRAO`) já
/// corria desde que ela entrou no canal, e a reprodução pausada consumia os
/// 600 s do jogador sem a pergunta ter chegado à tela. Sem humano não há
/// prazo nenhum correndo, e pausar é só assistir mais devagar.
fn reproducao_pode_pausar(assento_humano: Option<usize>) -> bool {
    assento_humano.is_none()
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

        // Exatamente uma origem de baralho por assento — ver o comentário de
        // `SeatRequest` em `protocol.rs`. As duas juntas, ou nenhuma das
        // duas, são entrada hostil e não ambiguidade que valha adivinhar.
        let resolved = match (request.deck.as_deref(), request.deck_list.as_deref()) {
            (Some(_), Some(_)) => {
                problems.push(format!(
                    "Assento {position}: manda deck OU deckList, nunca os dois"
                ));
                None
            }
            (None, None) => {
                problems.push(format!("Assento {position}: sem deck nem deckList"));
                None
            }
            (Some(id), None) => {
                resolve_catalog_seat(state, position, id, request.commander.as_deref(), format, &mut problems)
            }
            (None, Some(entries)) => resolve_embedded_seat(
                state,
                position,
                entries,
                request.commander.clone(),
                request.deck_name.as_deref(),
                format,
                &mut problems,
            ),
        };
        let Some((nome, cartas, commander)) = resolved else { continue };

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
        let mut seat = Seat::new(unique_name(&nome, &mut taken), cartas).with_bot(bot);
        if let Some(id) = commander {
            seat = seat.with_commander(id);
        }
        built.push(seat);
    }

    if !problems.is_empty() {
        return Err(relatar_problemas(problems));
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

/// Os problemas de uma mesa numa mensagem só, com teto de linhas
/// ([`MAX_PROBLEMS_REPORTED`]) para a caixa da tela continuar legível.
fn relatar_problemas(mut problems: Vec<String>) -> String {
    let extra = problems.len().saturating_sub(MAX_PROBLEMS_REPORTED);
    problems.truncate(MAX_PROBLEMS_REPORTED);
    if extra > 0 {
        problems.push(format!("\u{2026} e mais {extra} problema(s)"));
    }
    problems.join("\n")
}

/// Monta a partida do motor do Forge (Fases 2 e 4 da ponte) a partir do `start`.
///
/// Mesmos assentos e mesmas duas origens de baralho do motor MTGPRO, mas os
/// baralhos seguem por NOME de carta (o Forge não sabe o que é `CardDefId`) e
/// sem exigir que a carta exista no nosso catálogo jogável — esse é o ponto
/// do motor do Forge. A forma do baralho embutido passa pelos mesmos tetos
/// hostis (`somar_baralho_embutido`); quem diz se a carta existe é a própria
/// ponte, que devolve `error` com `unknownCards` (comandante incluído).
///
/// Commander (Fase 4): de 2 a 4 assentos, um comandante por assento — o do
/// `start` (`SeatRequest::commander`) vence o declarado pelo deck do catálogo,
/// como em `resolve_catalog_seat`; o baralho do editor só tem o do `start`.
///
/// O que fica de fora: legalidade de formato (banimento, cópias, tamanho,
/// identidade de cor). `validate_with` (mtg-format) recusa toda carta fora do
/// nosso catálogo (`UnknownCard`), o que anularia o motor; em Commander a
/// ponte confere pelo próprio Forge (`DeckFormat.Commander`) e avisa o
/// humano por `notice`, sem recusar.
pub(crate) fn montar_partida_forge(
    state: &AppState,
    seats: &[SeatRequest],
    deck_a: Option<&str>,
    deck_b: Option<&str>,
    format: Option<&str>,
    perspective: Perspective,
    seed: u64,
) -> Result<PedidoForge, String> {
    /// Um assento como o `start` o pediu, nas duas formas do frame.
    struct Pedido<'a> {
        humano: bool,
        deck: Option<&'a str>,
        deck_list: Option<&'a [EmbeddedCard]>,
        deck_name: Option<&'a str>,
        commander: Option<&'a str>,
    }

    let commander = PedidoForge::validar_mesa(seats, deck_a.is_some() && deck_b.is_some(), format)?;
    // A forma antiga (`deckA`/`deckB`) vira dois assentos de bot do catálogo.
    let pedidos: Vec<Pedido> = if seats.is_empty() {
        [deck_a, deck_b]
            .into_iter()
            .map(|deck| Pedido { humano: false, deck, deck_list: None, deck_name: None, commander: None })
            .collect()
    } else {
        seats
            .iter()
            .map(|s| Pedido {
                humano: s.human,
                deck: s.deck.as_deref(),
                deck_list: s.deck_list.as_deref(),
                deck_name: s.deck_name.as_deref(),
                commander: s.commander.as_deref(),
            })
            .collect()
    };

    let mut problems: Vec<String> = Vec::new();
    let mut assentos: Vec<AssentoForge> = Vec::new();
    let mut taken: Vec<String> = Vec::new();
    for (index, pedido) in pedidos.into_iter().enumerate() {
        let position = index + 1;
        let pedido_cmd = match pedido.commander.map(|c| comandante_por_nome(position, c)).transpose() {
            Ok(c) => c,
            Err(msg) => {
                problems.push(msg);
                continue;
            }
        };
        let resolvido = match (pedido.deck, pedido.deck_list) {
            (Some(_), Some(_)) => Err(vec![format!("Assento {position}: manda deck OU deckList, nunca os dois")]),
            (None, None) => Err(vec![format!("Assento {position}: sem deck nem deckList")]),
            (Some(id), None) => baralho_do_catalogo_por_nome(state, position, id),
            (None, Some(entries)) => {
                baralho_embutido_por_nome(position, entries, pedido.deck_name, pedido_cmd.as_deref())
            }
        };
        match resolvido {
            Ok((nome, cartas, do_deck)) => {
                let comandante = pedido_cmd.or(do_deck);
                if commander && comandante.is_none() {
                    problems.push(format!("Assento {position}: Commander precisa de um comandante por assento"));
                    continue;
                }
                assentos.push(AssentoForge {
                    nome: unique_name(&nome, &mut taken),
                    humano: pedido.humano,
                    cartas,
                    comandantes: comandante.into_iter().collect(),
                });
            }
            Err(msgs) => problems.extend(msgs),
        }
    }
    if !problems.is_empty() {
        return Err(relatar_problemas(problems));
    }
    Ok(PedidoForge::montar(assentos, perspective, seed, commander))
}

/// O nome de comandante que o cliente mandou, aparado e com os mesmos tetos
/// de `resolve_embedded_deck` (vazio, longo demais). Se a carta existe quem
/// diz é o Forge.
fn comandante_por_nome(position: usize, bruto: &str) -> Result<String, String> {
    let nome = bruto.trim();
    if nome.is_empty() {
        return Err(format!("Assento {position}: nome de comandante vazio"));
    }
    if nome.len() > MAX_NAME_BYTES {
        return Err(format!(
            "Assento {position}: nome de comandante longo demais ({} bytes, teto {MAX_NAME_BYTES})",
            nome.len()
        ));
    }
    Ok(nome.to_string())
}

/// Um baralho resolvido para o Forge: nome do assento, linhas por nome e o
/// comandante que o próprio baralho declara (só o do catálogo declara).
type BaralhoForge = (String, Vec<LinhaPonte>, Option<String>);

/// Um baralho do catálogo (`deck` id) por nome de carta: cada `CardDefId` da
/// biblioteca vira o nome canônico do `db`, somado por nome na ordem da
/// primeira aparição. O comandante declarado pela lista vem à parte (num deck
/// de Commander a biblioteca tem 99: ele começa na zona de comando).
fn baralho_do_catalogo_por_nome(state: &AppState, position: usize, id: &str) -> Result<BaralhoForge, Vec<String>> {
    let Some(deck) = state.deck(id) else {
        return Err(vec![format!("Assento {position}: deck desconhecido: {id}")]);
    };
    let mut linhas: Vec<LinhaPonte> = Vec::new();
    for card_id in &deck.cards {
        // `DeckInfo::cards` sai de `DeckList::expand` contra este mesmo `db`;
        // um id sem carta é bug de carga, não entrada do cliente.
        let Some(def) = state.db.get(*card_id) else {
            return Err(vec![format!("Assento {position} ({}): carta interna sem nome no catálogo", deck.name)]);
        };
        match linhas.iter_mut().find(|l| l.name == def.name) {
            Some(linha) => {
                linha.count = linha.count.checked_add(1).ok_or_else(|| {
                    vec![format!("Assento {position} ({}): cópias demais de {}", deck.name, def.name)]
                })?;
            }
            None => linhas.push(LinhaPonte { name: def.name.clone(), count: 1 }),
        }
    }
    Ok((deck.name.clone(), linhas, deck.commander.clone()))
}

/// Um baralho embutido (`deckList`) por nome de carta, com os mesmos tetos
/// hostis do motor MTGPRO e nenhuma consulta ao nosso catálogo. O comandante
/// (já validado em `comandante_por_nome`) só dá nome ao assento quando o
/// editor não deu um; quem o leva à ponte é `montar_partida_forge`.
fn baralho_embutido_por_nome(
    position: usize,
    entries: &[EmbeddedCard],
    deck_name: Option<&str>,
    commander: Option<&str>,
) -> Result<BaralhoForge, Vec<String>> {
    let (linhas, mut problems) = somar_baralho_embutido(position, entries, |_| None)?;
    let mut cartas: Vec<LinhaPonte> = Vec::with_capacity(linhas.len());
    for (name, soma) in linhas {
        // A soma inteira do baralho já passou por `MAX_EMBEDDED_LIBRARY`.
        match u32::try_from(soma) {
            Ok(count) => cartas.push(LinhaPonte { name, count }),
            Err(_) => problems.push(format!("Assento {position}: {name}: {soma} cópias somadas")),
        }
    }
    if !problems.is_empty() {
        return Err(problems);
    }
    Ok((nome_do_baralho_embutido(deck_name, commander), cartas, None))
}

/// Resolve um assento do caminho ANTIGO: deck do catálogo por id.
///
/// Empurra toda violação achada em `problems` e devolve `None` só quando o
/// id não existe — não há nada para montar. Comandante pedido e inexistente
/// vira problema mas NÃO devolve `None`: o assento monta assim mesmo (sem
/// comandante), porque o único efeito de `problems` não estar vazio é
/// `build_table` recusar a mesa inteira ao final — o mesmo contrato de antes
/// desta função existir, preservado à risca (requisito duro 2).
fn resolve_catalog_seat(
    state: &AppState,
    position: usize,
    id: &str,
    commander_override: Option<&str>,
    format: Format,
    problems: &mut Vec<String>,
) -> Option<(String, Vec<CardDefId>, Option<CardDefId>)> {
    let Some(deck) = state.deck(id) else {
        problems.push(format!("Assento {position}: deck desconhecido: {id}"));
        return None;
    };
    for violation in state.violations(&deck.list, format) {
        problems.push(format!("Assento {position} ({}): {violation}", deck.name));
    }

    // Comandante pedido pelo cliente ganha do declarado pela lista — é o
    // que permite trocar o comandante sem editar `decks.rs`.
    let commander = match commander_override {
        Some(name) => match state.db.id_by_name(name) {
            Some(id) => Some(id),
            None => {
                problems.push(format!("Assento {position}: comandante desconhecido: {name}"));
                None
            }
        },
        None => deck.commander_id,
    };
    Some((deck.name.clone(), deck.cards.clone(), commander))
}

/// Teto de linhas distintas num baralho embutido (defeito "o Editor de Deck
/// não pode ser jogado"). Um Commander real tem no máximo 99 linhas na
/// biblioteca — é singleton — e o triplo é folga generosa para Casual, sem
/// abrir espaço para um corpo hostil de milhares de entradas forçar uma
/// varredura por nome (`CardDatabase::id_by_name` é busca linear) contra o
/// catálogo inteiro, uma vez por entrada.
const MAX_EMBEDDED_ENTRIES: usize = 300;

/// Teto do total de cartas que a biblioteca de um baralho embutido pode
/// somar. Commander pede 99; dez vezes isso cobre até o Casual mais inchado
/// sem deixar uma "biblioteca" de milhares de cópias virar `Vec` real.
const MAX_EMBEDDED_LIBRARY: u64 = 1000;

/// `None` quando `name` resolve no catálogo que a mesa usa para jogar
/// (`state.db` — curada em Lua + jogável do SQLite, ver
/// `catalog::catalogo_de_partida`). Do contrário, o motivo em português.
///
/// Distingue duas causas bem diferentes para quem está montando deck
/// (requisito duro 3): "nunca ouvi falar" (nome errado, ou carta que nem o
/// Scryfall conhece) de "conheço, mas não sei jogar" (a carta é real — tem
/// `legalities` no índice do Scryfall — mas o importador não conseguiu
/// compilar as habilidades dela para o motor). Confundir as duas esconderia
/// qual é o problema de verdade: a primeira é erro de digitação; a segunda
/// não tem correção nenhuma do lado de quem monta o baralho.
fn unknown_card_reason(state: &AppState, name: &str) -> Option<&'static str> {
    if state.db.id_by_name(name).is_some() {
        return None;
    }
    match &state.legality {
        Some(index) if index.rarity(name).is_some() => {
            Some("existe no catálogo, mas o motor não sabe jogar esta carta")
        }
        _ => Some("não existe no catálogo"),
    }
}

/// Linhas de um baralho embutido somadas por nome: `(nome como a primeira
/// linha escreveu, soma)`, na ordem da primeira aparição.
type LinhasSomadas = Vec<(String, u64)>;

/// A forma hostil de um baralho embutido, comum aos dois motores: lista
/// vazia, linhas demais, nome vazio ou gigante, quantidade zero e soma da
/// biblioteca. Linhas do MESMO nome (sem diferenciar caixa) viram uma só,
/// com a soma — ver `resolve_embedded_deck` para o porquê.
///
/// `Err` só nos dois casos que nem deixam começar (vazio, linhas demais); o
/// resto vai na lista de problemas ao lado das linhas. `motivo_do_nome` é
/// chamado uma vez por nome novo: o motor MTGPRO confere ali se sabe jogar a
/// carta; o do Forge não confere nada (quem sabe é a JVM).
fn somar_baralho_embutido(
    position: usize,
    entries: &[EmbeddedCard],
    motivo_do_nome: impl Fn(&str) -> Option<&'static str>,
) -> Result<(LinhasSomadas, Vec<String>), Vec<String>> {
    if entries.is_empty() {
        return Err(vec![format!("Assento {position}: baralho embutido sem cartas")]);
    }
    if entries.len() > MAX_EMBEDDED_ENTRIES {
        return Err(vec![format!(
            "Assento {position}: {} cartas distintas na lista, teto {MAX_EMBEDDED_ENTRIES}",
            entries.len()
        )]);
    }

    let mut problems: Vec<String> = Vec::new();
    // Chave = nome em minúsculas; valor = (nome como a primeira linha
    // escreveu, soma corrente). A soma é `u64` — `entries.len()` linhas de
    // até `u8::MAX` cada uma passam de `u8` fácil antes mesmo de chegar no
    // teto da biblioteca — para o estouro virar erro nomeado em quem chama em
    // vez de truncar em silêncio num `as u8`.
    let mut somas: HashMap<String, (String, u64)> = HashMap::new();
    let mut ordem: Vec<String> = Vec::with_capacity(entries.len());
    let mut total: u64 = 0;
    for entry in entries {
        let name = entry.name.trim();
        if name.is_empty() {
            problems.push(format!("Assento {position}: nome de carta vazio na lista"));
            continue;
        }
        if name.len() > MAX_NAME_BYTES {
            problems.push(format!(
                "Assento {position}: nome de carta longo demais ({} bytes, teto {MAX_NAME_BYTES})",
                name.len()
            ));
            continue;
        }
        if entry.count == 0 {
            problems.push(format!("Assento {position}: {name}: quantidade zero"));
            continue;
        }
        total += u64::from(entry.count);
        if total > MAX_EMBEDDED_LIBRARY {
            problems.push(format!(
                "Assento {position}: baralho passa de {MAX_EMBEDDED_LIBRARY} cartas somadas"
            ));
            break;
        }
        let chave = name.to_lowercase();
        match somas.entry(chave.clone()) {
            Entry::Occupied(mut linha) => linha.get_mut().1 += u64::from(entry.count),
            Entry::Vacant(linha) => {
                // Checado só na primeira linha de cada nome: repetir por
                // linha duplicaria a mesma mensagem uma vez por cópia hostil.
                if let Some(motivo) = motivo_do_nome(name) {
                    problems.push(format!("Assento {position}: {name}: {motivo}"));
                }
                ordem.push(chave);
                linha.insert((name.to_string(), u64::from(entry.count)));
            }
        }
    }
    let linhas = ordem.iter().filter_map(|chave| somas.remove(chave)).collect();
    Ok((linhas, problems))
}

/// Resolve o baralho embutido de um assento (`SeatRequest::deck_list`) numa
/// `DeckList`, pronta para `AppState::violations` — a MESMA checagem de CR
/// 100.2/903 que um deck do catálogo recebe (requisito duro 1: nenhum
/// caminho paralelo mais frouxo para o baralho embutido).
///
/// Confere forma hostil primeiro (lista vazia, contagem de linhas, nome
/// vazio ou gigante, quantidade zero, soma da biblioteca) e SÓ DEPOIS resolve
/// cada nome contra o catálogo — na ordem inversa, um corpo com dez mil
/// linhas forçaria dez mil buscas lineares antes de sermos recusados por
/// simplesmente ter dez mil linhas.
///
/// Antes de virar `DeckList::cards`, linhas do MESMO nome (comparação
/// insensível a caixa, igual `CardDatabase::by_name`) são somadas numa linha
/// só. Sem isto, `validate_with` (mtg-format) checa singleton/teto de cópias
/// POR LINHA (`*count > 1`), e um corpo hostil que espalha a mesma carta em
/// N linhas de contagem 1 nunca dispararia a violação — CR 903.5b furado em
/// silêncio, com a validação devolvendo `Ok`.
fn resolve_embedded_deck(
    state: &AppState,
    position: usize,
    format: Format,
    entries: &[EmbeddedCard],
    commander: Option<String>,
    deck_name: Option<&str>,
) -> Result<DeckList, Vec<String>> {
    let (linhas, mut problems) =
        somar_baralho_embutido(position, entries, |name| unknown_card_reason(state, name))?;

    // Uma linha só por nome agora, com a soma de todas as ocorrências —
    // é isto que fecha o furo do singleton (ver doc da função). Estourar
    // `u8` aqui é código de bug alheio (`resolve_catalog_seat`/`decks.rs`
    // nunca produzem isto), mas para um baralho embutido é entrada hostil
    // plausível (muitas linhas pequenas da mesma carta) e vira problema
    // nomeado, nunca `as u8` truncando a contagem real.
    let mut cards: Vec<(String, u8)> = Vec::with_capacity(linhas.len());
    for (nome_original, soma) in linhas {
        match u8::try_from(soma) {
            Ok(count) => cards.push((nome_original, count)),
            Err(_) => problems.push(format!(
                "Assento {position}: {nome_original}: {soma} cópias somadas, não cabem numa carta (teto 255)"
            )),
        }
    }

    if let Some(nome_bruto) = commander.as_deref() {
        let nome = nome_bruto.trim();
        if nome.is_empty() {
            problems.push(format!("Assento {position}: nome de comandante vazio"));
        } else if nome.len() > MAX_NAME_BYTES {
            problems.push(format!(
                "Assento {position}: nome de comandante longo demais ({} bytes, teto {MAX_NAME_BYTES})",
                nome.len()
            ));
        } else if let Some(motivo) = unknown_card_reason(state, nome) {
            problems.push(format!("Assento {position}: comandante {nome}: {motivo}"));
        }
    }

    if !problems.is_empty() {
        return Err(problems);
    }

    let nome_assento = nome_do_baralho_embutido(deck_name, commander.as_deref());
    Ok(DeckList {
        name: nome_assento,
        description: String::new(),
        colors: Vec::new(),
        format,
        commander,
        cards,
    })
}

/// Resolve um assento do caminho NOVO: baralho embutido na mensagem.
///
/// Mesmo contrato de `resolve_catalog_seat` (empurra em `problems`, `None`
/// só quando não há nada montável) para o laço de `build_table` tratar os
/// dois caminhos iguais. Ao contrário do catálogo, aqui NÃO há atalho: sem
/// `DeckInfo` pré-carregado, expandir por nome (`DeckList::expand`) é a
/// única forma de chegar num `Vec<CardDefId>` para o motor.
fn resolve_embedded_seat(
    state: &AppState,
    position: usize,
    entries: &[EmbeddedCard],
    commander: Option<String>,
    deck_name: Option<&str>,
    format: Format,
    problems: &mut Vec<String>,
) -> Option<(String, Vec<CardDefId>, Option<CardDefId>)> {
    let list = match resolve_embedded_deck(state, position, format, entries, commander, deck_name) {
        Ok(list) => list,
        Err(msgs) => {
            problems.extend(msgs);
            return None;
        }
    };
    for violation in state.violations(&list, format) {
        problems.push(format!("Assento {position} (baralho embutido): {violation}"));
    }
    let Some(cards) = list.expand(&state.db) else {
        // Cinto e suspensório: `resolve_embedded_deck` já confirmou toda
        // carta contra `state.db` acima. Chegar aqui é bug de código, não
        // entrada hostil — e a mesa não pode nascer com uma biblioteca
        // menor que a pedida.
        problems.push(format!("Assento {position}: falha interna ao expandir o baralho embutido"));
        return None;
    };
    let commander_id = list.commander.as_deref().and_then(|_| list.commander_id(&state.db));
    Some((list.name.clone(), cards, commander_id))
}

/// O nome do assento de um baralho embutido (`deckList`), nos dois motores.
///
/// O nome que o jogador deu no Editor (`SeatRequest::deck_name`) vence; sem
/// ele, o comandante (como sempre foi); sem os dois, "Baralho personalizado".
/// Antes deste campo a mesa e o fim de partida chamavam todo baralho do
/// Editor de "Baralho personalizado" (achado jogando em 12/10/2026).
///
/// Entrada do cliente é hostil: caractere de controle sai, e o nome é
/// cortado em `MAX_NAME_BYTES` na fronteira de caractere — nome comprido não
/// recusa a partida (é só rótulo), mas também não vira uma etiqueta do
/// tamanho da tela. Vazio ou só espaço conta como ausente.
fn nome_do_baralho_embutido(deck_name: Option<&str>, commander: Option<&str>) -> String {
    let limpo: String = deck_name
        .unwrap_or("")
        .chars()
        .filter(|c| !c.is_control())
        .collect::<String>()
        .trim()
        .to_string();
    if !limpo.is_empty() {
        let mut fim = limpo.len().min(MAX_NAME_BYTES);
        // Termina antes de passar de 0: o índice 0 é sempre fronteira.
        while !limpo.is_char_boundary(fim) {
            fim -= 1;
        }
        return limpo[..fim].trim_end().to_string();
    }
    match commander {
        Some(c) => c.to_string(),
        None => "Baralho personalizado".to_string(),
    }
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

/// O motivo da recusa de um `divide`/`order` maior que o teto.
fn lista_longa(n: usize) -> String {
    format!("resposta com {n} itens; o teto é {MAX_ITENS_POR_RESPOSTA}")
}

/// Braço `ArmStop`/`Concede` do laço de `handle_socket`, fora do `match`
/// para o teste passar a `ClientMessage` pelo mesmo caminho do socket (achado
/// V21: o teste da concessão só chamava a função pura, e o braço podia perder
/// a guarda sem ficar vermelho).
///
/// - `ArmStop` (defeito 11): arma ou desarma uma parada persistente num
///   passo. Paradas são POR ASSENTO, e um cliente só controla a própria
///   (cuidado c: entrada de cliente é hostil).
/// - `Concede` (defeito "concede-nao-concede", `docs/partidas/interface.md`,
///   achado 3): só o assento humano desta mesa pode desistir de si mesmo.
///
/// `seat` que não é o assento humano desta mesa (incluindo mesa sem humano
/// nenhum) é recusado aqui e nunca chega à fila do agente.
async fn tratar_pedido_de_assento(
    out: &mpsc::Sender<Message>,
    respostas: &Option<std::sync::mpsc::SyncSender<Resposta>>,
    assento_humano: Option<usize>,
    pedido: ClientMessage,
) {
    let (seat, resposta, recusa) = match pedido {
        ClientMessage::ArmStop { seat, step, armed } => (
            seat,
            Resposta::ArmarParada { passo: step, armar: armed },
            "parada armada só vale para o seu próprio assento",
        ),
        ClientMessage::Concede { seat } => (seat, Resposta::Conceder, "concessão só vale para o seu próprio assento"),
        // O laço só chama com `ArmStop`/`Concede` (o or-pattern do braço).
        // Sem payload no log: `Start` pode trazer listas de deck inteiras.
        _ => {
            warn!("tratar_pedido_de_assento chamado com mensagem que não é pedido de assento");
            return;
        }
    };
    if assento_pertence_ao_humano(assento_humano, seat) {
        encaminhar_resposta(out, respostas, resposta).await;
    } else {
        send_error(out, recusa).await;
    }
}

async fn encaminhar_resposta(
    out: &mpsc::Sender<Message>,
    respostas: &Option<std::sync::mpsc::SyncSender<Resposta>>,
    resposta: Resposta,
) {
    match respostas.as_ref() {
        // `try_send`, nunca `send`: este é o laço async do socket, e um `send`
        // bloqueante numa fila cheia travaria a thread do executor.
        Some(tx) => match tx.try_send(resposta) {
            Ok(()) => {}
            // Fila cheia: o agente está atrás de `MAX_RESPOSTAS_NA_FILA`
            // respostas que ainda nem leu. A excedente é lixo ou repetição
            // — um clique legítimo nunca chega aqui —, e guardá-la só
            // faria a fila crescer sem fim.
            Err(std::sync::mpsc::TrySendError::Full(_)) => {
                warn!("fila de respostas do humano cheia; resposta descartada");
            }
            Err(std::sync::mpsc::TrySendError::Disconnected(_)) => {
                // A partida acabou e o agente foi dropado. Não é erro do
                // cliente — ele respondeu tarde — então continua sem
                // `ServerFrame::Error`. Mas DEIXA RASTRO: sem o log, uma
                // resposta que evapora aqui é indistinguível de uma que o
                // agente ignorou por `seq`, e as duas exigem investigações
                // completamente diferentes.
                //
                // O `Sender` morto fica guardado de propósito (achado V8):
                // zerá-lo mandava a PRÓXIMA resposta atrasada para o braço
                // `None`, que responde `Error` — e o cliente, ao receber
                // `error`, fecha a mesa e descarta o `done` que ainda
                // esperava a fila de eventos. O próximo `start` troca o canal.
                warn!("resposta do cliente chegou depois do fim da partida; descartada");
            }
        },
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

    /// Defeito "concede-nao-concede", achado V21: o teste antigo só chamava
    /// `assento_pertence_ao_humano`, com os mesmos asserts da parada, e o
    /// braço `Concede` do socket podia perder a guarda sem nada ficar
    /// vermelho. Este manda a `ClientMessage` pela mesma função que o laço
    /// de `handle_socket` chama. A fila fica viva nos três casos de
    /// propósito: a recusa tem de vir da guarda de assento, não do braço
    /// `None` de `encaminhar_resposta`.
    #[tokio::test]
    async fn concessao_de_outro_assento_e_recusada() {
        let (out_tx, mut out_rx) = mpsc::channel::<Message>(8);
        let (tx, rx) = std::sync::mpsc::sync_channel::<Resposta>(4);
        let respostas = Some(tx);
        let recusa = "concessão só vale para o seu próprio assento";

        // Sentado no 0 de uma mesa de quatro, pedindo a desistência do 1; e
        // mesa sem humano nenhum, onde não existe assento próprio.
        for (assento_humano, seat) in [(Some(0), 1), (None, 0)] {
            tratar_pedido_de_assento(&out_tx, &respostas, assento_humano, ClientMessage::Concede { seat }).await;
            let Ok(Message::Text(frame)) = out_rx.try_recv() else {
                panic!("concessão de {seat} com humano {assento_humano:?} devia responder com `error`");
            };
            assert!(frame.as_str().contains(recusa), "frame inesperado: {}", frame.as_str());
            assert!(rx.try_recv().is_err(), "concessão recusada chegou à fila do agente");
        }

        // O próprio assento passa: `Conceder` na fila e nenhum frame.
        tratar_pedido_de_assento(&out_tx, &respostas, Some(0), ClientMessage::Concede { seat: 0 }).await;
        assert!(matches!(rx.try_recv(), Ok(Resposta::Conceder)), "concessão do próprio assento devia chegar à fila");
        assert!(out_rx.try_recv().is_err(), "concessão aceita não manda frame");

        // Mensagem que não é pedido de assento não vira nada, nem na fila.
        tratar_pedido_de_assento(&out_tx, &respostas, Some(0), ClientMessage::Pause).await;
        assert!(out_rx.try_recv().is_err() && rx.try_recv().is_err(), "`pause` não é pedido de assento");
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

    /// Carta do catálogo amplo com o `layout` do Scryfall — o que o lookup
    /// lê da linha. Só nome e layout importam aqui.
    fn importada(oracle_id: &str, nome: &str, layout: &str) -> mtg_db::ImportedCard {
        let mut type_line = mtg_core::TypeLine::default();
        type_line.types.push(CardType::Creature);
        let def = CardDef {
            id: CardDefId(0),
            name: nome.to_string(),
            mana_cost: mtg_core::ManaCost::FREE,
            type_line,
            color_override: None,
            power: Some(1),
            toughness: Some(1),
            loyalty: None,
            abilities: Vec::new(),
            spell_effect: None,
            spell_targets: Vec::new(),
            oracle_text: String::new(),
            flavor_text: None,
            rarity: mtg_core::Rarity::Common,
            set_code: "TST".to_string(),
            collector_number: "1".to_string(),
            artist: None,
            art_key: None,
        };
        mtg_db::ImportedCard {
            oracle_id: oracle_id.to_string(),
            def,
            playable: false,
            unsupported_reason: None,
            unsupported_pattern: None,
            image_art_crop: Some(format!("https://img.example/{oracle_id}/crop.jpg")),
            image_normal: Some(format!("https://img.example/{oracle_id}/normal.jpg")),
            legalities: None,
            color_identity: None,
            keywords: None,
            layout: Some(layout.to_string()),
            faces: None,
            behavior_source: None,
            forge_recusa: None,
            mana_cost_cru: None,
            mana_value_cru: None,
        }
    }

    /// Achado IMG-FACE-SERVIDOR: o nome da face de trás ("Insectile
    /// Aberration", a aventura "Petty Theft") chega sozinho à mesa quando a
    /// frente nunca apareceu (reconexão, aventura conjurada da mão oculta,
    /// carta transformada no campo). O lookup devolvia esse nome em
    /// `missing`, e a mesa caía no Scryfall nome a nome. Sem `layout` no
    /// item, a mesa também não sabe que a carta transforma.
    #[tokio::test]
    async fn lookup_acha_a_carta_pela_face_de_tras_e_diz_o_layout() {
        let store = CardStore::open_in_memory().expect("banco em memória");
        store
            .import_cards(&[
                importada("o-delver", "Delver of Secrets // Insectile Aberration", "transform"),
                importada("o-borrower", "Brazen Borrower // Petty Theft", "adventure"),
                importada("o-forest", "Forest", "normal"),
            ])
            .expect("importar");
        let state = Arc::new(CatalogState {
            store: Some(CatalogPool::new(store, Vec::new())),
            curated: Arc::new(CardDatabase::new(Vec::new())),
        });

        let pedido = LookupBody {
            names: vec![
                "Insectile Aberration".to_string(),
                // Caixa diferente, como no lookup pela frente.
                "petty theft".to_string(),
                "Forest".to_string(),
                // Pedaço do nome da face não é a face.
                "Aberration".to_string(),
            ],
        };
        let Json(resposta) = lookup_cards(State(state), Json(pedido)).await.expect("lookup");

        let nomes: Vec<&str> = resposta.items.iter().map(|c| c.summary.name.as_str()).collect();
        assert_eq!(
            nomes,
            vec![
                "Brazen Borrower // Petty Theft",
                "Delver of Secrets // Insectile Aberration",
                "Forest",
            ],
            "a face de trás devia trazer a carta inteira"
        );
        assert_eq!(resposta.missing, vec!["Aberration".to_string()]);

        // O layout vai no JSON que a mesa lê: é ele que diz que a carta tem
        // outra face impressa para mostrar.
        let json = serde_json::to_value(&resposta).expect("resposta serializa");
        let layouts: Vec<Option<&str>> = json["items"]
            .as_array()
            .expect("items é lista")
            .iter()
            .map(|item| item["layout"].as_str())
            .collect();
        assert_eq!(layouts, vec![Some("adventure"), Some("transform"), Some("normal")]);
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

    /// Achado R4: `offset` cabe em `usize` mas não em `i64` (o tipo do SQLite)
    /// e o `as i64` do banco virava negativo — página errada, calada.
    #[test]
    fn offset_que_nao_cabe_no_sqlite_e_400() {
        let mut p = params();
        p.offset = Some(u64::MAX.to_string());
        assert!(matches!(build_query(&p), Err(ApiFailure::BadRequest(_))), "u64::MAX");
        p.offset = Some((1u64 << 63).to_string());
        assert!(matches!(build_query(&p), Err(ApiFailure::BadRequest(_))), "i64::MAX + 1");
        // Borda que cabe: i64::MAX é aceito (a página só vem vazia).
        p.offset = Some(i64::MAX.to_string());
        assert_eq!(build_query(&p).expect("i64::MAX cabe").offset, usize::try_from(i64::MAX).expect("64 bits"));
    }

    /// Achado R4: `speed` sem teto — `1e-9` congelava a reprodução (cada lote
    /// dormia bilhões de vezes a duração) e `1e9` a transformava em rajada.
    #[test]
    fn velocidade_fica_entre_um_decimo_e_cem() {
        assert_eq!(velocidade_de_reproducao(1.0), 1.0);
        assert_eq!(velocidade_de_reproducao(2.5), 2.5);
        assert_eq!(velocidade_de_reproducao(1e-9), 0.1);
        assert_eq!(velocidade_de_reproducao(1e9), 100.0);
        // Valor sem sentido volta ao padrão, não ao teto.
        for lixo in [0.0, -3.0, f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            assert_eq!(velocidade_de_reproducao(lixo), 1.0, "{lixo}");
        }
    }

    /// Achado R4: com humano na mesa, pausar a reprodução segurava o `Choice`
    /// atrás dos eventos parados, e o prazo de 600 s corria sem a pergunta
    /// ter chegado à tela.
    #[test]
    fn pause_so_vale_sem_humano_na_mesa() {
        assert!(reproducao_pode_pausar(None), "mesa só de bots pausa");
        assert!(!reproducao_pode_pausar(Some(0)), "com humano a reprodução não para");
        assert!(!reproducao_pode_pausar(Some(3)));
    }

    /// Achado R4: o upgrade do `/ws/match` não conferia o `Origin`, e qualquer
    /// página aberta no navegador podia abrir partidas (e JVMs do Forge).
    #[test]
    fn origem_do_upgrade_so_local_ou_tauri() {
        let aceita = |o: Option<&str>| origem_permitida(o.map(|s| HeaderValue::from_str(s).expect("header")).as_ref());
        for ok in [
            None,
            Some("http://localhost:5173"),
            Some("http://127.0.0.1:8787"),
            Some("https://localhost:443"),
            Some("http://localhost"),
            Some("http://[::1]:8787"),
            Some("tauri://localhost"),
            Some("http://tauri.localhost"),
            Some("https://tauri.localhost"),
        ] {
            assert!(aceita(ok), "{ok:?} devia passar");
        }
        for ruim in [
            "https://evil.example",
            "http://localhost.evil.example",
            "http://127.0.0.1.evil.example:80",
            "http://localhost:80@evil.example",
            "http://localhost:",
            "http://localhost:5173/x",
            "null",
            "file://",
            "ftp://localhost:21",
            "tauri://evil",
        ] {
            assert!(!aceita(Some(ruim)), "{ruim} não podia passar");
        }
    }

    /// Achado R4: canal de respostas sem limite — um cliente mandando `choice`
    /// em laço crescia a fila sem fim. Fila cheia descarta, sem bloquear.
    #[tokio::test]
    async fn resposta_com_fila_cheia_e_descartada_sem_bloquear() {
        let (out_tx, _out_rx) = mpsc::channel::<Message>(4);
        let (tx, rx) = std::sync::mpsc::sync_channel::<Resposta>(2);
        let respostas = Some(tx);
        for seq in 0..50 {
            encaminhar_resposta(&out_tx, &respostas, Resposta::Escolha { seq, index: 0 }).await;
        }
        assert!(respostas.is_some(), "fila cheia não é partida acabada");
        assert_eq!(rx.try_iter().count(), 2, "só cabe o que a fila comporta");
    }

    /// Achado V8: o `done` já saiu e o agente soltou a fila, mas o cliente
    /// ainda anima os últimos eventos e o jogador clica duas vezes na trilha
    /// de fases. Nenhuma das respostas atrasadas pode virar `Error`: o
    /// cliente fecha a mesa ao receber `error` e perde o `done` pendente.
    #[tokio::test]
    async fn respostas_depois_do_fim_nunca_viram_error() {
        let (out_tx, mut out_rx) = mpsc::channel::<Message>(8);
        let (tx, rx) = std::sync::mpsc::sync_channel::<Resposta>(2);
        let respostas = Some(tx);
        drop(rx);
        let parada = || Resposta::ArmarParada { passo: mtg_core::event::Step::Upkeep, armar: true };
        encaminhar_resposta(&out_tx, &respostas, parada()).await;
        encaminhar_resposta(&out_tx, &respostas, parada()).await;
        encaminhar_resposta(&out_tx, &respostas, Resposta::Conceder).await;
        assert!(out_rx.try_recv().is_err(), "resposta atrasada não pode mandar frame nenhum");

        // Sem humano nenhum na mesa continua sendo erro de protocolo.
        let sem_humano: Option<std::sync::mpsc::SyncSender<Resposta>> = None;
        encaminhar_resposta(&out_tx, &sem_humano,Resposta::Escolha { seq: 0, index: 0 }).await;
        let Ok(Message::Text(frame)) = out_rx.try_recv() else {
            panic!("mesa sem humano devia responder com `error`");
        };
        assert!(frame.as_str().contains("\"error\""), "frame inesperado: {}", frame.as_str());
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
        SeatRequest {
            deck: Some(deck.to_string()),
            deck_list: None,
            bot: None,
            commander: None,
            deck_name: None,
            human: false,
        }
    }

    fn seat_embutido(cards: Vec<(&str, u8)>, commander: Option<&str>) -> SeatRequest {
        SeatRequest {
            deck: None,
            deck_list: Some(
                cards
                    .into_iter()
                    .map(|(name, count)| EmbeddedCard { name: name.to_string(), count })
                    .collect(),
            ),
            bot: None,
            commander: commander.map(str::to_string),
            deck_name: None,
            human: false,
        }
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

    /// Campo `engine` (ponte com o Forge, Fase 1): omitido é `mtgpro`, para
    /// todo cliente publicado antes dele; valor desconhecido é erro, não
    /// `mtgpro` em silêncio.
    #[test]
    fn start_le_o_motor_e_omitido_cai_no_mtgpro() {
        let motor = |raw: &str| match serde_json::from_str::<ClientMessage>(raw) {
            Ok(ClientMessage::Start { engine, .. }) => Ok(engine),
            Ok(_) => panic!("start virou outra variante"),
            Err(err) => Err(err.to_string()),
        };
        assert_eq!(motor(r#"{"type":"start","deckA":"a","deckB":"b","seed":1}"#), Ok(Engine::Mtgpro));
        assert_eq!(motor(r#"{"type":"start","seats":[],"seed":1,"engine":"forge"}"#), Ok(Engine::Forge));
        assert_eq!(motor(r#"{"type":"start","seats":[],"seed":1,"engine":"mtgpro"}"#), Ok(Engine::Mtgpro));
        let desconhecido = motor(r#"{"type":"start","seats":[],"seed":1,"engine":"xmage"}"#);
        assert!(desconhecido.is_err_and(|e| e.contains("xmage")));
    }

    /// A forma de `GET /api/engines`: o MTGPRO está sempre pronto. O estado
    /// do Forge depende da máquina (Java, jar, clone), então aqui só se
    /// confere a forma: `ok` falso sempre vem com motivo. Com o estado sem
    /// reserva, para o teste nunca subir JVM numa máquina que tem o Forge.
    #[tokio::test]
    async fn engines_responde_os_dois_motores() {
        let Json(resposta) = motores(forge::estado_do_motor).await;
        let json = serde_json::to_value(&resposta).unwrap();
        assert_eq!(json["mtgpro"], serde_json::json!({ "ok": true }));
        let forge = &json["forge"];
        match forge["ok"].as_bool() {
            Some(true) => assert!(forge.get("motivo").is_none(), "{forge}"),
            Some(false) => assert!(forge["motivo"].as_str().is_some_and(|m| !m.is_empty()), "{forge}"),
            None => panic!("forge.ok ausente: {forge}"),
        }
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

    // -----------------------------------------------------------------
    // Baralho embutido (`SeatRequest::deck_list`): o Editor de Deck monta o
    // baralho no navegador e não existe rota nenhuma para salvá-lo no
    // servidor, então a mesa precisa aceitar o baralho inteiro dentro da
    // própria mensagem `start`. Ver o comentário grande de `SeatRequest`.
    // -----------------------------------------------------------------

    /// Requisito duro 1: o MESMO deck do catálogo, mandado como lista
    /// embutida, tem de montar exatamente igual — mesmo tamanho de
    /// biblioteca, mesmo comandante. Prova que não existe caminho paralelo
    /// mais frouxo: as duas origens passam pela mesma `AppState::violations`.
    #[test]
    fn baralho_embutido_do_mesmo_deck_do_catalogo_monta_igual() {
        let state = table_state();
        let catalogo = state.deck("conclave-of-emmara").expect("deck do catálogo tem de existir");
        let cartas: Vec<(&str, u8)> =
            catalogo.list.cards.iter().map(|(n, c)| (n.as_str(), *c)).collect();
        let embutido = seat_embutido(cartas, catalogo.commander.as_deref());
        let (mesa, humano) = build_table(
            &state,
            &[seat("conclave-of-emmara"), embutido],
            Some("commander"),
            Observer::Spectator,
            7,
        )
        .expect("mesa com baralho embutido idêntico ao do catálogo devia montar");
        assert_eq!(humano, None);
        assert_eq!(
            mesa.seats[0].deck.len(),
            mesa.seats[1].deck.len(),
            "as duas origens têm de expandir para o mesmo tamanho de biblioteca"
        );
        assert!(mesa.seats[1].commander.is_some(), "baralho embutido perdeu o comandante");
        assert_eq!(
            mesa.seats[0].commander, mesa.seats[1].commander,
            "mesmo comandante nas duas origens"
        );
    }

    /// Requisito duro 1, lado da recusa: um baralho embutido com o tamanho
    /// errado (60 cartas, sem comandante) tem de disparar as MESMAS
    /// violações de CR 903.5a/903.3 que o deck de 60 do catálogo já dispara
    /// (`deck_de_sessenta_em_commander_devolve_as_violacoes_de_uma_vez`).
    #[test]
    fn baralho_embutido_passa_pela_mesma_validacao_de_legalidade() {
        let state = table_state();
        let sessenta = state.deck("goblin-onslaught").expect("deck de 60 tem de existir");
        let cartas: Vec<(&str, u8)> =
            sessenta.list.cards.iter().map(|(n, c)| (n.as_str(), *c)).collect();
        let embutido = seat_embutido(cartas, None);
        let Err(message) = build_table(
            &state,
            &[embutido, seat("conclave-of-emmara")],
            Some("commander"),
            Observer::Spectator,
            1,
        ) else {
            panic!("baralho embutido de 60 cartas sem comandante passou em Commander");
        };
        assert!(message.contains("100"), "violação de tamanho não apareceu: {message}");
        assert!(message.contains("comandante"), "violação de comandante não apareceu: {message}");
    }

    /// Requisito duro 3: carta que não existe em lugar nenhum do catálogo
    /// produz um erro que cita O NOME dela, e não um genérico "deck
    /// inválido" nem uma carta trocada em silêncio.
    #[test]
    fn carta_embutida_inexistente_produz_erro_nomeado() {
        let state = table_state();
        let embutido = seat_embutido(
            vec![("Ornitorrinco Voador de Marte", 1)],
            Some("Emmara, Soul of the Accord"),
        );
        let Err(message) = build_table(
            &state,
            &[embutido, seat("conclave-of-emmara")],
            Some("commander"),
            Observer::Spectator,
            1,
        ) else {
            panic!("carta inexistente no baralho embutido foi aceita");
        };
        assert!(
            message.contains("Ornitorrinco Voador de Marte"),
            "erro não cita a carta: {message}"
        );
        assert!(message.contains("não existe no catálogo"), "erro não diz o motivo: {message}");
    }

    /// Requisito duro 3, a outra metade: uma carta REAL (o Scryfall conhece
    /// as legalidades dela) mas que o motor não sabe simular tem de dizer
    /// isso — não pode virar a MESMA mensagem de "nome digitado errado".
    /// Unitário e não passa pela mesa inteira de propósito: a distinção
    /// depende só de `state.legality`, e construir o índice à mão aqui é o
    /// que torna o teste determinístico em qualquer máquina, tenha ou não o
    /// catálogo real do Scryfall em disco.
    #[test]
    fn motivo_de_carta_desconhecida_distingue_inexistente_de_nao_jogavel() {
        let (db, _) = crate::catalog::load().expect("catálogo Lua tem de carregar");
        let legalidade = ScryfallLegality::from_rows([(
            "Carta Real Sem Motor",
            "rare",
            r#"{"commander":"legal"}"#,
        )]);
        let db = Arc::new(db);
        let state = AppState {
            curadas: Arc::clone(&db),
            db,
            decks: Vec::new(),
            legality: Some(legalidade),
        };

        assert_eq!(
            unknown_card_reason(&state, "Carta Real Sem Motor"),
            Some("existe no catálogo, mas o motor não sabe jogar esta carta"),
        );
        assert_eq!(
            unknown_card_reason(&state, "Carta Que Nao Existe Em Lugar Nenhum"),
            Some("não existe no catálogo"),
        );
    }

    /// Requisito duro 4: lista vazia é entrada hostil, não um baralho de
    /// zero cartas válido.
    #[test]
    fn baralho_embutido_vazio_e_recusado() {
        let state = table_state();
        let embutido = seat_embutido(vec![], None);
        let Err(message) = build_table(
            &state,
            &[embutido, seat("conclave-of-emmara")],
            Some("commander"),
            Observer::Spectator,
            1,
        ) else {
            panic!("baralho embutido vazio foi aceito");
        };
        assert!(message.contains("sem cartas"), "erro não explica a lista vazia: {message}");
    }

    /// Requisito duro 4: milhares de entradas não podem forçar o servidor a
    /// varrer o catálogo inteiro uma vez por linha — o teto tem de recusar
    /// ANTES de resolver nome nenhum.
    #[test]
    fn baralho_embutido_com_entradas_demais_e_recusado() {
        let state = table_state();
        let cartas: Vec<(&str, u8)> =
            std::iter::repeat_n(("Forest", 1), MAX_EMBEDDED_ENTRIES + 1).collect();
        let embutido = seat_embutido(cartas, None);
        let Err(message) = build_table(
            &state,
            &[embutido, seat("conclave-of-emmara")],
            Some("commander"),
            Observer::Spectator,
            1,
        ) else {
            panic!("baralho embutido com entradas demais foi aceito");
        };
        assert!(
            message.contains(&format!("teto {MAX_EMBEDDED_ENTRIES}")),
            "erro não cita o teto de entradas: {message}"
        );
    }

    /// Requisito duro 4: nome gigante (corpo hostil tentando inflar a
    /// mensagem ou explorar algum limite de string por aí) é recusado com
    /// mensagem própria, não um erro de desserialização genérico.
    #[test]
    fn nome_de_carta_embutida_gigante_e_recusado() {
        let state = table_state();
        let nome_gigante = "a".repeat(MAX_NAME_BYTES + 1);
        let embutido = seat_embutido(vec![(nome_gigante.as_str(), 1)], None);
        let Err(message) = build_table(
            &state,
            &[embutido, seat("conclave-of-emmara")],
            Some("commander"),
            Observer::Spectator,
            1,
        ) else {
            panic!("nome de carta gigante foi aceito");
        };
        assert!(message.contains("longo demais"), "erro não fala do nome gigante: {message}");
    }

    /// Requisito duro 4: quantidade absurda (sozinha, ou somada entre
    /// linhas) não pode virar uma alocação gigante — `DeckList::expand`
    /// materializa uma cópia por unidade.
    #[test]
    fn soma_de_copias_embutidas_acima_do_teto_e_recusada() {
        let state = table_state();
        let cartas = vec![
            ("Carta Fictícia 1", u8::MAX),
            ("Carta Fictícia 2", u8::MAX),
            ("Carta Fictícia 3", u8::MAX),
            ("Carta Fictícia 4", u8::MAX),
        ];
        let embutido = seat_embutido(cartas, None);
        let Err(message) = build_table(
            &state,
            &[embutido, seat("conclave-of-emmara")],
            Some("commander"),
            Observer::Spectator,
            1,
        ) else {
            panic!("baralho embutido com soma de cópias absurda foi aceito");
        };
        assert!(
            message.contains("cartas somadas"),
            "erro não cita o teto de soma da biblioteca: {message}"
        );
    }

    /// Achado 1 (revisão da ponte deckList): a mesma carta espalhada em
    /// várias linhas de `count` 1 tem de somar ANTES de `validate_with`
    /// checar singleton — sem a soma, cada linha isolada tem `count == 1` e
    /// CR 903.5b nunca dispara. Reproduz o exemplo do achado: 40 linhas de
    /// "Sol Ring" (count 1 cada) mais 59 outras cartas do próprio deck de
    /// Commander real do catálogo, 99 no total — mesmo tamanho de biblioteca
    /// que o deck original, então a ÚNICA violação nova é o singleton.
    #[test]
    fn linhas_repetidas_de_uma_carta_embutida_somam_para_o_teto_de_singleton() {
        let state = table_state();
        let catalogo = state.deck("conclave-of-emmara").expect("deck do catálogo tem de existir");
        let mut cartas: Vec<(&str, u8)> = catalogo
            .list
            .cards
            .iter()
            .filter(|(nome, count)| nome.as_str() != "Sol Ring" && *count == 1)
            .take(59)
            .map(|(nome, count)| (nome.as_str(), *count))
            .collect();
        assert_eq!(cartas.len(), 59, "catálogo de teste mudou de forma — ajuste a contagem");
        for _ in 0..40 {
            cartas.push(("Sol Ring", 1));
        }
        let embutido = seat_embutido(cartas, catalogo.commander.as_deref());
        let Err(message) = build_table(
            &state,
            &[embutido, seat("conclave-of-emmara")],
            Some("commander"),
            Observer::Spectator,
            1,
        ) else {
            panic!("baralho com Sol Ring espalhado em 40 linhas de count 1 foi aceito em Commander");
        };
        assert!(
            message.contains("Sol Ring") && message.contains("singleton"),
            "violação de singleton não aparece nomeada: {message}"
        );
        assert!(
            message.contains("40 cópias"),
            "a soma das 40 linhas não chegou inteira na violação: {message}"
        );
    }

    /// Requisito duro 4: `deck` e `deckList` juntos são ambiguidade, não uma
    /// preferência implícita por um dos dois.
    #[test]
    fn deck_e_deck_list_juntos_sao_recusados() {
        let state = table_state();
        let mut embutido = seat_embutido(vec![("Forest", 1)], None);
        embutido.deck = Some("conclave-of-emmara".to_string());
        let Err(message) = build_table(
            &state,
            &[embutido, seat("conclave-of-emmara")],
            Some("commander"),
            Observer::Spectator,
            1,
        ) else {
            panic!("assento com deck e deckList juntos foi aceito");
        };
        assert!(message.contains("deck OU deckList"), "erro não explica a ambiguidade: {message}");
    }

    /// Requisito duro 4, o oposto: assento sem origem nenhuma de baralho.
    #[test]
    fn assento_sem_deck_e_sem_deck_list_e_recusado() {
        let state = table_state();
        let mut vazio = seat_embutido(vec![("Forest", 1)], None);
        vazio.deck_list = None;
        let Err(message) = build_table(
            &state,
            &[vazio, seat("conclave-of-emmara")],
            Some("commander"),
            Observer::Spectator,
            1,
        ) else {
            panic!("assento sem deck nem deckList foi aceito");
        };
        assert!(message.contains("sem deck nem deckList"), "erro não explica a ausência: {message}");
    }

    #[test]
    fn nome_de_assento_repetido_ganha_sufixo() {
        let mut taken: Vec<String> = Vec::new();
        assert_eq!(unique_name("Emmara", &mut taken), "Emmara");
        assert_eq!(unique_name("Emmara", &mut taken), "Emmara #2");
        assert_eq!(unique_name("Emmara", &mut taken), "Emmara #3");
        assert_eq!(unique_name("Adeliz", &mut taken), "Adeliz");
    }

    /// Único teste que mexe em `MTG_DB_PATH` — o arquivo vai para o diretório
    /// temporário do sistema, nunca para a árvore do repositório.
    ///
    /// Cobre DUAS coisas, de propósito na mesma função: um segundo teste
    /// tocando a mesma variável global seria corrida entre threads, não
    /// cobertura a mais.
    ///
    /// 1. O router monta (rota duplicada viraria pânico aqui, não 404 em
    ///    produção).
    /// 2. `build_router` semeia o SQLite com as cartas CURADAS, nunca com o
    ///    catálogo fundido. Achado JOGANDO em 30/08/2026, lendo o log da
    ///    subida: desde `catalogo_de_partida`, `state.db` virou o catálogo
    ///    fundido (~11 mil), e `open_store` **semeia** o banco com o que
    ///    recebe. Semear com o fundido regrava as linhas importadas por cima
    ///    com dados de carta curada — e carta curada não tem `oracle_id`. O
    ///    efeito medido no banco real foi **11.307 cartas perdendo o
    ///    `oracle_id`**, em silêncio, só por subir o servidor.
    #[test]
    fn router_semeia_com_as_curadas_e_nao_com_o_catalogo_fundido() {
        let caminho = std::env::temp_dir().join("mtgpro-teste-semeadura.db");
        let _ = std::fs::remove_file(&caminho);
        std::env::set_var("MTG_DB_PATH", &caminho);

        let curadas = match mtg_cards::build_database() {
            Ok(db) => db,
            Err(err) => panic!("catálogo não carregou: {err}"),
        };
        let quantas_curadas = curadas.cards.len() as u64;

        // Um "fundido" sintético: as curadas mais cartas que só existiriam
        // vindas do SQLite. É o formato que `catalogo_de_partida` produz.
        let mut fundido = curadas.clone();
        let molde = match fundido.cards.first() {
            Some(c) => c.clone(),
            None => panic!("catálogo curado vazio"),
        };
        for i in 0..25 {
            let mut extra = molde.clone();
            extra.name = format!("Carta Importada {i}");
            fundido.cards.push(extra);
        }
        fundido.reindex();
        assert!(
            fundido.cards.len() > curadas.cards.len(),
            "o fundido precisa ser maior que o curado para o teste valer"
        );

        let state = Arc::new(AppState::com_curadas(
            Arc::new(fundido),
            Vec::new(),
            Arc::new(curadas),
        ));
        let _router = build_router(Arc::clone(&state));

        let store = match mtg_db::CardStore::open(&caminho) {
            Ok(s) => s,
            Err(err) => panic!("banco de teste não abriu: {err}"),
        };
        let stats = match store.stats() {
            Ok(s) => s,
            Err(err) => panic!("stats falhou: {err}"),
        };
        assert_eq!(
            stats.total, quantas_curadas,
            "o router semeou o catálogo FUNDIDO no SQLite; \
             semear com o fundido apaga o oracle_id das cartas importadas"
        );

        drop(store);
        let _ = std::fs::remove_file(&caminho);
    }

    /// Catálogo de teste num arquivo de verdade, semeado com as curadas. Por
    /// caminho explícito, sem `MTG_DB_PATH`: a variável é global e outro teste
    /// já mexe nela.
    fn catalogo_em_arquivo(caminho: &std::path::Path, curadas: CardDatabase) -> CatalogState {
        let store = crate::catalog::open_pool_em(&curadas, caminho);
        let conexoes = store.as_ref().map(CatalogPool::conexoes).unwrap_or(0);
        assert!(conexoes > 1, "catálogo em arquivo abriu {conexoes} conexão(ões), sem leitor");
        CatalogState { store, curated: Arc::new(curadas) }
    }

    /// Toda conexão envenenada: a rota responde 503, não propaga o pânico nem
    /// fica esperando uma conexão que nunca mais vai servir.
    #[tokio::test]
    async fn fila_do_catalogo_sem_conexao_sa_responde_503() {
        let pool = CatalogPool::new(CardStore::open_in_memory().expect("banco em memória"), Vec::new());
        let envenenou = std::thread::scope(|s| {
            s.spawn(|| pool.com_conexao::<()>(|_| panic!("consulta que entra em pânico"))).join()
        });
        assert!(envenenou.is_err(), "o pânico da consulta devia ter chegado ao join");
        let state = Arc::new(CatalogState {
            store: Some(pool),
            curated: Arc::new(CardDatabase::new(Vec::new())),
        });

        let resposta = blocking_query(state, |store| store.stats()).await;
        assert!(
            matches!(resposta, Err(ApiFailure::Unavailable(_))),
            "sem conexão sã a rota tem de dar 503: {resposta:?}"
        );
    }

    /// Achado SQLITE-FILA: toda rota de catálogo passava pela MESMA conexão,
    /// uma de cada vez. Medido: lookup de 3 nomes levava 7 ms sozinho e
    /// 988 ms com três `/api/stats` em andamento — e enquanto o lookup não
    /// volta, nenhuma imagem do editor começa a baixar.
    ///
    /// A consulta lenta segura a conexão até o teste mandar soltar, sem
    /// relógio no meio: com fila única o lookup não volta antes disso e o
    /// `timeout` estoura; com conexões de leitura ele volta na hora.
    #[tokio::test]
    async fn fila_do_catalogo_lookup_nao_espera_consulta_lenta() {
        let caminho =
            std::env::temp_dir().join(format!("mtgpro-teste-fila-{}.db", std::process::id()));
        let _ = std::fs::remove_file(&caminho);
        let curadas = match mtg_cards::build_database() {
            Ok(db) => db,
            Err(err) => panic!("catálogo não carregou: {err}"),
        };
        let nome = curadas.cards.first().map(|c| c.name.clone()).expect("catálogo curado vazio");
        let state = Arc::new(catalogo_em_arquivo(&caminho, curadas));

        let (pegou_tx, pegou_rx) = tokio::sync::oneshot::channel::<()>();
        let (soltar_tx, soltar_rx) = std::sync::mpsc::channel::<()>();
        let lenta = tokio::spawn(blocking_query(Arc::clone(&state), move |store| {
            let _ = pegou_tx.send(());
            // O papel do `/api/stats` de 0,42 s: a conexão fica presa aqui.
            let _ = soltar_rx.recv_timeout(Duration::from_secs(10));
            store.stats()
        }));
        pegou_rx.await.expect("a consulta lenta começou");

        let pedido = vec![nome.clone()];
        let rapida = tokio::time::timeout(
            Duration::from_secs(2),
            blocking_query(Arc::clone(&state), move |store| store.find_by_names(&pedido)),
        )
        .await;
        let _ = soltar_tx.send(());
        let stats = lenta.await.expect("tarefa da consulta lenta").expect("stats");

        let achadas = rapida
            .expect("o lookup esperou a consulta lenta soltar a conexão")
            .expect("lookup");
        assert_eq!(achadas.len(), 1, "{nome} devia voltar no lookup: {achadas:?}");
        assert!(stats.total >= 1, "a consulta lenta viu o catálogo vazio");

        drop(state);
        let _ = std::fs::remove_file(&caminho);
    }

    /// Achado R4: a thread da partida morreu (pânico, `return` sem `Done`) e o
    /// canal fechou sem frame final. O `playback_loop` saía calado e o cliente
    /// ficava esperando para sempre uma partida que já não existia.
    #[tokio::test]
    async fn playback_sem_frame_final_avisa_o_cliente_com_error() {
        for frames_antes in [0usize, 1] {
            let (sim_tx, sim_rx) = mpsc::channel::<ServerFrame>(4);
            let (out_tx, mut out_rx) = mpsc::channel::<Message>(8);
            if frames_antes == 1 {
                let aviso = ServerFrame::Notice { player: 0, message: "x".to_string(), cards: Vec::new() };
                sim_tx.send(aviso).await.expect("canal da simulação vivo");
            }
            drop(sim_tx);
            playback_loop(sim_rx, out_tx, Arc::new(PlaybackControl::new()), 1.0, true, None).await;

            let mut textos = Vec::new();
            while let Some(Message::Text(t)) = out_rx.recv().await {
                textos.push(t.to_string());
            }
            assert_eq!(textos.len(), frames_antes + 1, "{frames_antes} frame(s) e um aviso: {textos:?}");
            let ultimo = textos.last().cloned().unwrap_or_default();
            assert!(ultimo.contains(r#""type":"error""#), "último frame tem de ser error: {ultimo}");
        }

        // Contraprova: com `Done`, nada é acrescentado depois dele.
        let (sim_tx, sim_rx) = mpsc::channel::<ServerFrame>(4);
        let (out_tx, mut out_rx) = mpsc::channel::<Message>(8);
        let fim = ServerFrame::Done {
            outcome: mtg_core::state::GameOutcome::Draw,
            turns: 1,
            duration_ms: 0,
            summary: None,
            status: None,
        };
        sim_tx.send(fim).await.expect("canal da simulação vivo");
        drop(sim_tx);
        playback_loop(sim_rx, out_tx, Arc::new(PlaybackControl::new()), 1.0, true, None).await;
        let mut textos = Vec::new();
        while let Some(Message::Text(t)) = out_rx.recv().await {
            textos.push(t.to_string());
        }
        assert_eq!(textos.len(), 1, "Done fecha a reprodução sozinho: {textos:?}");
        assert!(textos[0].contains(r#""type":"done""#), "{}", textos[0]);
    }

    /// Ponta a ponta do `Origin`: página de outro site não troca de protocolo.
    #[tokio::test]
    async fn upgrade_de_origem_estranha_e_recusado() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        use tokio::net::{TcpListener, TcpStream};

        let state = table_state();
        let router = Router::new().route("/ws/match", get(ws_match)).with_state(state);
        let listener = TcpListener::bind("127.0.0.1:0").await.expect("abrir porta efêmera");
        let addr = listener.local_addr().expect("endereço local do listener");
        tokio::spawn(async move {
            let _ = axum::serve(listener, router).await;
        });

        for (origem, esperado) in [("https://evil.example", "HTTP/1.1 403"), ("http://127.0.0.1:5173", "HTTP/1.1 101")] {
            let mut stream = TcpStream::connect(addr).await.expect("conectar no servidor de teste");
            let handshake = format!(
                "GET /ws/match HTTP/1.1\r\nHost: 127.0.0.1\r\nOrigin: {origem}\r\nUpgrade: websocket\r\n\
                 Connection: Upgrade\r\nSec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\nSec-WebSocket-Version: 13\r\n\r\n"
            );
            stream.write_all(handshake.as_bytes()).await.expect("mandar handshake");
            let mut cabecalho = Vec::new();
            let mut byte = [0u8; 1];
            while !cabecalho.ends_with(b"\r\n\r\n") {
                stream.read_exact(&mut byte).await.expect("ler resposta do upgrade");
                cabecalho.push(byte[0]);
            }
            let texto = String::from_utf8_lossy(&cabecalho);
            assert!(texto.starts_with(esperado), "{origem}: {texto}");
        }
    }

    /// Achado 3 (revisão da ponte deckList): sem `max_message_size`, o teto
    /// real de mensagem do WebSocket era o padrão do `axum` (64 MiB) — uma
    /// mensagem grande demais chegava inteira em `serde_json::from_str`
    /// ANTES de qualquer checagem própria (`MAX_EMBEDDED_ENTRIES`/
    /// `MAX_EMBEDDED_LIBRARY`) rejeitar o `deckList`.
    ///
    /// Roteador mínimo (só `/ws/match`, sem `build_router`) de propósito:
    /// `build_router` chama `catalog::open_store`, que abre o SQLite real do
    /// caminho de `MTG_DB_PATH` — `router_builds_with_all_catalog_routes`
    /// (acima) já é o único teste que mexe nessa variável global, e um
    /// segundo teste tocando nela é corrida entre threads de teste, não
    /// cobertura a mais.
    #[tokio::test]
    async fn mensagem_ws_acima_do_teto_e_recusada_antes_de_processar() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        use tokio::net::{TcpListener, TcpStream};

        let state = table_state();
        let router = Router::new().route("/ws/match", get(ws_match)).with_state(state);
        let listener = TcpListener::bind("127.0.0.1:0").await.expect("abrir porta efêmera");
        let addr = listener.local_addr().expect("endereço local do listener");
        tokio::spawn(async move {
            let _ = axum::serve(listener, router).await;
        });

        let mut stream = TcpStream::connect(addr).await.expect("conectar no servidor de teste");
        let handshake = "GET /ws/match HTTP/1.1\r\nHost: 127.0.0.1\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\nSec-WebSocket-Version: 13\r\n\r\n";
        stream.write_all(handshake.as_bytes()).await.expect("mandar handshake");

        let mut cabecalho = Vec::new();
        let mut byte = [0u8; 1];
        loop {
            stream.read_exact(&mut byte).await.expect("ler resposta do upgrade");
            cabecalho.push(byte[0]);
            if cabecalho.ends_with(b"\r\n\r\n") {
                break;
            }
        }
        assert!(
            String::from_utf8_lossy(&cabecalho).starts_with("HTTP/1.1 101"),
            "servidor não trocou de protocolo para WebSocket: {}",
            String::from_utf8_lossy(&cabecalho)
        );

        // Frame de texto acima do teto, mascarado (RFC 6455 exige máscara em
        // todo frame cliente->servidor). Comprimento > 65535 usa o marcador
        // 127 e 8 bytes de tamanho estendido.
        let tamanho = MAX_WS_MESSAGE_BYTES + 1024;
        let mascara: [u8; 4] = [0x37, 0xfa, 0x21, 0x3d];
        let mut frame = Vec::with_capacity(tamanho + 14);
        frame.push(0x81); // FIN=1, opcode=texto
        frame.push(0xFF); // bit de máscara + comprimento estendido de 8 bytes
        frame.extend_from_slice(&(tamanho as u64).to_be_bytes());
        frame.extend_from_slice(&mascara);
        for i in 0..tamanho {
            frame.push(b'a' ^ mascara[i % 4]);
        }
        stream.write_all(&frame).await.expect("mandar frame acima do teto");
        stream.flush().await.expect("flush do frame");

        // Sem o teto, o corpo chegaria inteiro em `serde_json::from_str`,
        // falharia o parse (não é JSON) e o servidor devolveria
        // `ServerFrame::Error` com "mensagem inválida" — é essa resposta que
        // a asserção abaixo prova que nunca chega. Com o teto, a conexão
        // fecha antes de qualquer desserialização, e por isso o timeout aqui
        // não é falha: é exatamente o que "recusou sem responder" parece.
        let mut resto = Vec::new();
        let _ = tokio::time::timeout(
            std::time::Duration::from_secs(5),
            stream.read_to_end(&mut resto),
        )
        .await;
        let texto = String::from_utf8_lossy(&resto);
        assert!(
            !texto.contains("mensagem inv"),
            "servidor processou a mensagem acima do teto em vez de recusar por tamanho \
             ({} bytes de volta): {texto}",
            resto.len()
        );
    }

    // -----------------------------------------------------------------
    // Motor do Forge (Fase 2): baralhos por nome, humano liberado
    // -----------------------------------------------------------------

    fn humano(mut s: SeatRequest) -> SeatRequest {
        s.human = true;
        s
    }

    /// Deck do catálogo vira nomes canônicos do `db`, somados por nome, com a
    /// biblioteca inteira; o humano é o assento 0 e a transmissão é dele.
    #[test]
    fn forge_resolve_deck_do_catalogo_por_nome_com_humano() {
        let state = table_state();
        let seats = vec![humano(seat("goblin-onslaught")), seat("azorius-control")];
        let pedido = montar_partida_forge(&state, &seats, None, None, Some("casual"), Perspective::Player1, 3)
            .unwrap_or_else(|e| panic!("duelo com humano devia montar: {e}"));
        assert_eq!(pedido.humano, Some(0));
        assert_eq!(pedido.start.observer.as_deref(), Some("0"));
        let goblins = state.deck("goblin-onslaught").unwrap();
        let assento = &pedido.start.seats[0];
        assert!(assento.human && assento.ai_profile.is_none());
        assert_eq!(assento.name, goblins.name);
        let total: u64 = assento.cards.iter().map(|l| u64::from(l.count)).sum();
        assert_eq!(total, u64::try_from(goblins.cards.len()).unwrap(), "a biblioteca inteira, sem perder cópia");
        let nomes: HashSet<&str> = assento.cards.iter().map(|l| l.name.as_str()).collect();
        assert_eq!(nomes.len(), assento.cards.len(), "uma linha por nome");
        for linha in &assento.cards {
            assert!(state.db.by_name(&linha.name).is_some_and(|c| c.name == linha.name), "nome canônico: {}", linha.name);
        }
        assert_eq!(pedido.start.seats[1].ai_profile.as_deref(), Some("Default"));
    }

    /// O baralho embutido segue por nome SEM consultar o nosso catálogo —
    /// carta que o motor MTGPRO não sabe jogar é justamente o caso do Forge —
    /// e linhas repetidas viram uma só.
    #[test]
    fn forge_aceita_carta_fora_do_catalogo_e_soma_linhas_repetidas() {
        let state = table_state();
        let embutido = humano(seat_embutido(
            vec![("Mountain", 20), ("Carta Que O MTGPRO Nao Conhece", 4), ("mountain", 4), ("Shock", 32)],
            None,
        ));
        let pedido = montar_partida_forge(&state, &[embutido, seat("azorius-control")], None, None, None, Perspective::Player0, 1)
            .unwrap_or_else(|e| panic!("embutido devia montar: {e}"));
        let cartas = &pedido.start.seats[0].cards;
        assert_eq!(
            cartas,
            &vec![
                LinhaPonte { name: "Mountain".to_string(), count: 24 },
                LinhaPonte { name: "Carta Que O MTGPRO Nao Conhece".to_string(), count: 4 },
                LinhaPonte { name: "Shock".to_string(), count: 32 },
            ]
        );
        assert_eq!(pedido.start.seats[0].name, "Baralho personalizado");
    }

    /// Defeito 6 (jogando em 12/10/2026): o baralho do Editor aparecia como
    /// "Baralho personalizado" no Forge. Com `deckName`, o assento leva o
    /// nome que o jogador deu.
    #[test]
    fn forge_usa_o_nome_do_baralho_do_editor() {
        let state = table_state();
        let mut embutido = humano(seat_embutido(vec![("Mountain", 24), ("Shock", 36)], None));
        embutido.deck_name = Some("  Goblins do Gedásio ".to_string());
        let pedido = montar_partida_forge(&state, &[embutido, seat("azorius-control")], None, None, None, Perspective::Player0, 1)
            .unwrap_or_else(|e| panic!("embutido devia montar: {e}"));
        assert_eq!(pedido.start.seats[0].name, "Goblins do Gedásio");
    }

    /// O mesmo nome no motor MTGPRO, que também chamava todo baralho do
    /// Editor de "Baralho personalizado".
    #[test]
    fn mtgpro_usa_o_nome_do_baralho_do_editor() {
        let state = table_state();
        let sessenta = state.deck("goblin-onslaught").expect("deck de 60 tem de existir");
        let cartas: Vec<(&str, u8)> = sessenta.list.cards.iter().map(|(n, c)| (n.as_str(), *c)).collect();
        let mut embutido = seat_embutido(cartas.clone(), None);
        embutido.deck_name = Some("Vermelho do Editor".to_string());
        let (req, _) = build_table(&state, &[embutido, seat("azorius-control")], Some("casual"), Observer::Spectator, 1)
            .unwrap_or_else(|e| panic!("embutido devia montar: {e}"));
        assert_eq!(req.player_names()[0], "Vermelho do Editor");
        // Sem o nome (cliente antigo), o de sempre.
        let (req, _) = build_table(&state, &[seat_embutido(cartas, None), seat("azorius-control")], Some("casual"), Observer::Spectator, 1)
            .unwrap_or_else(|e| panic!("embutido devia montar: {e}"));
        assert_eq!(req.player_names()[0], "Baralho personalizado");
    }

    #[test]
    fn nome_do_baralho_embutido_limpa_entrada_hostil() {
        assert_eq!(nome_do_baralho_embutido(Some("Elfos"), Some("Ezuri")), "Elfos", "o nome do Editor vence");
        assert_eq!(nome_do_baralho_embutido(None, Some("Ezuri")), "Ezuri", "sem nome, o comandante");
        assert_eq!(nome_do_baralho_embutido(None, None), "Baralho personalizado");
        // Bordas: vazio, só espaço e só controle contam como ausente.
        assert_eq!(nome_do_baralho_embutido(Some(""), None), "Baralho personalizado");
        assert_eq!(nome_do_baralho_embutido(Some("   "), None), "Baralho personalizado");
        assert_eq!(nome_do_baralho_embutido(Some("\n\t\u{7}"), None), "Baralho personalizado");
        assert_eq!(nome_do_baralho_embutido(Some("A\u{0}B\nC"), None), "ABC");
        // Comprido: cortado no teto, na fronteira de caractere (é é 2 bytes).
        let longo = "é".repeat(MAX_NAME_BYTES);
        let cortado = nome_do_baralho_embutido(Some(&longo), None);
        assert!(cortado.len() <= MAX_NAME_BYTES && !cortado.is_empty(), "{}", cortado.len());
        assert!(cortado.chars().all(|c| c == 'é'));
    }

    /// Defeito 7: o fim do Forge mostrava o tempo do motor (0:06) numa partida
    /// assistida por ~1 min. Com `inicio`, o `Done` leva o tempo de parede.
    #[test]
    fn done_do_forge_leva_a_duracao_de_parede() {
        let done = ServerFrame::Done {
            outcome: mtg_core::state::GameOutcome::Draw,
            turns: 7,
            duration_ms: 6_000,
            summary: None,
            status: None,
        };
        let inicio = Instant::now().checked_sub(Duration::from_secs(60)).expect("relógio com folga de 60 s");
        let ServerFrame::Done { duration_ms, turns, .. } = com_duracao_de_parede(done.clone(), Some(inicio)) else {
            panic!("Done tem de continuar Done");
        };
        assert!(duration_ms >= 60_000, "duração de parede: {duration_ms} ms");
        assert_eq!(turns, 7);
        // Sem início (motor MTGPRO), a duração do motor fica como veio.
        let ServerFrame::Done { duration_ms, .. } = com_duracao_de_parede(done, None) else {
            panic!("Done tem de continuar Done");
        };
        assert_eq!(duration_ms, 6_000);
        // Outro frame passa igual.
        let erro = com_duracao_de_parede(ServerFrame::Error { message: "x".to_string() }, Some(inicio));
        assert!(matches!(erro, ServerFrame::Error { ref message } if message == "x"));
    }

    /// Entrada hostil no baralho embutido: os mesmos tetos do motor MTGPRO.
    #[test]
    fn forge_recusa_baralho_embutido_hostil_com_os_mesmos_tetos() {
        let state = table_state();
        let bot = seat("azorius-control");
        let recusa = |cartas: Vec<(&str, u8)>| {
            montar_partida_forge(&state, &[humano(seat_embutido(cartas, None)), bot.clone()], None, None, None, Perspective::Player0, 1)
                .unwrap_err()
        };
        assert!(recusa(vec![]).contains("sem cartas"));
        assert!(recusa(vec![("", 4)]).contains("nome de carta vazio"));
        assert!(recusa(vec![("Shock", 0)]).contains("quantidade zero"));
        let longo = "x".repeat(MAX_NAME_BYTES + 1);
        assert!(recusa(vec![(longo.as_str(), 1)]).contains("longo demais"));
        let muitas: Vec<(&str, u8)> = (0..5).map(|_| ("Shock", 255u8)).collect();
        assert!(recusa(muitas).contains("passa de 1000"));
        let nomes: Vec<String> = (0..=MAX_EMBEDDED_ENTRIES).map(|i| format!("Carta {i}")).collect();
        let distintas: Vec<(&str, u8)> = nomes.iter().map(|n| (n.as_str(), 1u8)).collect();
        assert!(recusa(distintas).contains("teto"));
    }

    /// Fase 4: Commander de 2 a 4 no Forge, com o comandante do deck do
    /// catálogo em cada assento, vida e zona de comando por conta da ponte.
    #[test]
    fn forge_monta_commander_de_quatro_com_o_comandante_do_catalogo() {
        let state = table_state();
        let quatro = vec![
            seat("conclave-of-emmara"),
            humano(seat("storm-of-adeliz")),
            seat("conclave-of-emmara"),
            seat("storm-of-adeliz"),
        ];
        let pedido = montar_partida_forge(&state, &quatro, None, None, Some("commander"), Perspective::Spectator, 9)
            .unwrap_or_else(|e| panic!("commander de 4 devia montar: {e}"));
        assert_eq!(pedido.start.format, "commander");
        assert_eq!(pedido.humano, Some(1));
        assert_eq!(pedido.start.observer.as_deref(), Some("1"), "a transmissão é do humano");
        let comandantes: Vec<&[String]> = pedido.start.seats.iter().map(|s| s.commanders.as_slice()).collect();
        assert_eq!(
            comandantes,
            vec![
                &["Emmara, Soul of the Accord".to_string()][..],
                &["Adeliz, the Cinder Wind".to_string()][..],
                &["Emmara, Soul of the Accord".to_string()][..],
                &["Adeliz, the Cinder Wind".to_string()][..],
            ]
        );
        for s in &pedido.start.seats {
            let total: u32 = s.cards.iter().map(|l| l.count).sum();
            assert_eq!(total, 99, "{}: a biblioteca tem 99, o comandante vai à parte", s.name);
            assert!(!s.cards.iter().any(|l| s.commanders.contains(&l.name)), "{}: comandante na biblioteca", s.name);
        }
        assert_ne!(pedido.start.seats[0].name, pedido.start.seats[2].name, "nomes únicos na mesa");

        // Três assentos e dois também valem.
        for n in [2, 3] {
            let mesa = montar_partida_forge(&state, &quatro[..n], None, None, Some("commander"), Perspective::Spectator, 9);
            assert_eq!(mesa.map(|p| p.start.seats.len()), Ok(n));
        }
    }

    /// O comandante do `start` vence o do deck do catálogo; o baralho do
    /// editor só tem o do `start`, e sem ele o Commander é recusado com a
    /// frase pronta. Nome de comandante hostil cai nos tetos de sempre.
    #[test]
    fn forge_commander_usa_o_comandante_pedido_e_exige_um_por_assento() {
        let state = table_state();
        let mut trocado = seat("conclave-of-emmara");
        trocado.commander = Some("  Titania, Protector of Argoth ".to_string());
        let editor = humano(seat_embutido(vec![("Forest", 60), ("Carta Fora Do Catalogo", 39)], Some("Omnath, Locus of Mana")));
        let pedido = montar_partida_forge(&state, &[trocado, editor], None, None, Some("commander"), Perspective::Player0, 1)
            .unwrap_or_else(|e| panic!("devia montar: {e}"));
        assert_eq!(pedido.start.seats[0].commanders, vec!["Titania, Protector of Argoth".to_string()]);
        assert_eq!(pedido.start.seats[1].commanders, vec!["Omnath, Locus of Mana".to_string()]);
        assert_eq!(pedido.start.seats[1].name, "Omnath, Locus of Mana", "sem deckName, o comandante dá nome");

        let sem = humano(seat_embutido(vec![("Forest", 99)], None));
        let erro = montar_partida_forge(&state, &[seat("conclave-of-emmara"), sem], None, None, Some("commander"), Perspective::Player0, 1)
            .unwrap_err();
        assert!(erro.contains("Assento 2: Commander precisa de um comandante por assento"), "{erro}");

        let mut vazio = seat("conclave-of-emmara");
        vazio.commander = Some("   ".to_string());
        let erro = montar_partida_forge(&state, &[vazio, seat("storm-of-adeliz")], None, None, Some("commander"), Perspective::Player0, 1)
            .unwrap_err();
        assert!(erro.contains("Assento 1: nome de comandante vazio"), "{erro}");
        let mut longo = seat("conclave-of-emmara");
        longo.commander = Some("x".repeat(MAX_NAME_BYTES + 1));
        let erro = montar_partida_forge(&state, &[longo, seat("storm-of-adeliz")], None, None, Some("commander"), Perspective::Player0, 1)
            .unwrap_err();
        assert!(erro.contains("longo demais"), "{erro}");

        // Fora de Commander, o comandante do editor não vai à ponte (só dá nome).
        let editor = humano(seat_embutido(vec![("Mountain", 24), ("Shock", 36)], Some("Krenko, Mob Boss")));
        let pedido = montar_partida_forge(&state, &[editor, seat("azorius-control")], None, None, Some("casual"), Perspective::Player0, 1)
            .unwrap_or_else(|e| panic!("devia montar: {e}"));
        assert_eq!(pedido.start.format, "constructed");
        assert!(pedido.start.seats.iter().all(|s| s.commanders.is_empty()));
    }

    /// O que a mesa não joga é recusado ANTES de gastar uma JVM, com a frase
    /// pronta para a tela.
    #[test]
    fn forge_recusa_mesa_fora_da_faixa_e_deck_inexistente() {
        let state = table_state();
        let cinco: Vec<SeatRequest> = (0..5).map(|_| seat("conclave-of-emmara")).collect();
        let commander = montar_partida_forge(&state, &cinco, None, None, Some("commander"), Perspective::Player0, 1);
        assert!(commander.unwrap_err().contains("aceita de 2 a 4 jogadores, e vieram 5"));
        let um = montar_partida_forge(&state, &cinco[..1], None, None, Some("commander"), Perspective::Player0, 1);
        assert!(um.unwrap_err().contains("e vieram 1"));
        let tres: Vec<SeatRequest> = (0..3).map(|_| seat("goblin-onslaught")).collect();
        let mesa = montar_partida_forge(&state, &tres, None, None, None, Perspective::Player0, 1);
        assert!(mesa.unwrap_err().contains("é formato de duelo: pede 2 jogadores, e vieram 3"));
        let sumido = montar_partida_forge(
            &state,
            &[seat("goblin-onslaught"), seat("deck-que-nao-existe")],
            None,
            None,
            None,
            Perspective::Player0,
            1,
        );
        assert!(sumido.unwrap_err().contains("Assento 2: deck desconhecido: deck-que-nao-existe"));
        let dois = vec![humano(seat("goblin-onslaught")), humano(seat("azorius-control"))];
        let dois = montar_partida_forge(&state, &dois, None, None, None, Perspective::Player0, 1);
        assert!(dois.unwrap_err().contains("só um assento"));
    }

    /// A forma antiga (`deckA`/`deckB`) continua montando, como dois bots.
    #[test]
    fn forge_forma_antiga_vira_dois_bots_do_catalogo() {
        let state = table_state();
        let pedido = montar_partida_forge(
            &state,
            &[],
            Some("goblin-onslaught"),
            Some("goblin-onslaught"),
            None,
            Perspective::Spectator,
            4,
        )
        .unwrap();
        assert_eq!(pedido.humano, None);
        assert_eq!(pedido.start.observer.as_deref(), Some("espectador"));
        assert_ne!(pedido.start.seats[0].name, pedido.start.seats[1].name, "nomes únicos na mesa");
        assert!(pedido.start.seats.iter().all(|s| !s.human));
    }
}
