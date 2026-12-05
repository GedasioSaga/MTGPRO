//! O que a tela lê das cartas novas: as aceitas que o usuário ainda não viu
//! e as recusadas, que esperam atualização do app.
//!
//! Tudo sai do `MARCA.json` do ambiente em que ESTA abertura subiu, e não do
//! que o `atual.json` aponta: o orquestrador troca o ponteiro no meio da
//! sessão, mas as cartas só entram na próxima abertura, junto com o aviso.
//! O que já foi visto fica em `cartas-vistas.json`
//! (`{"v":1,"vistas":["nome",...]}`), ao lado do `atual.json`.
use std::collections::BTreeSet;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use axum::extract::State;
use axum::http::StatusCode;
use axum::routing::{get, post};
use axum::{Json, Router};
use serde::{Deserialize, Serialize};

use super::ambiente::{gravar_e_trocar, sufixo_unico, Marca, PastasForge, Recusada, ARQUIVO_MARCA, VERSAO_DO_FORMATO};
use crate::forge::processo::ENV_ASSETS;

/// As cartas que o usuário já viu no aviso.
pub const ARQUIVO_VISTAS: &str = "cartas-vistas.json";

/// O que `GET /api/cartas-novas` devolve.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CartasNovas {
    /// O ambiente desta abertura; `None` no clone do Forge (quem programa).
    pub ambiente: Option<String>,
    /// Aceitas que ainda não foram vistas, na ordem da marca.
    pub novas: Vec<String>,
    /// Quantas cartas novas o ambiente tem ao todo, vistas ou não.
    pub aceitas: usize,
    /// As que o Forge recusou: ficam esperando atualização do app.
    pub recusadas: Vec<Recusada>,
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct Vistas {
    v: u32,
    #[serde(default)]
    vistas: BTreeSet<String>,
}

/// O ambiente desta abertura: o app fixa em `MTG_FORGE_ASSETS` ao abrir.
/// `None` fora de um ambiente com marca (o clone do Forge).
pub fn ambiente_da_sessao() -> Option<PathBuf> {
    std::env::var_os(ENV_ASSETS)
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .filter(|dir| dir.join(ARQUIVO_MARCA).is_file())
}

/// As cartas novas do `ambiente` da sessão. Sem ambiente ou sem marca
/// legível, nada: a tela não mostra aviso.
pub fn ler(pastas: &PastasForge, ambiente: Option<&Path>) -> CartasNovas {
    let Some(marca) = ambiente.and_then(|dir| Marca::ler(&dir.join(ARQUIVO_MARCA)).ok()) else {
        return CartasNovas::default();
    };
    let vistas = ler_vistas(pastas);
    CartasNovas {
        ambiente: marca.id().ok(),
        novas: marca.aceitas.iter().filter(|nome| !vistas.vistas.contains(*nome)).cloned().collect(),
        aceitas: marca.aceitas.len(),
        recusadas: marca.recusadas,
    }
}

/// Marca como vistas as aceitas do `ambiente` (`POST /api/cartas-novas/visto`).
/// Troca a lista inteira: as aceitas de um ambiente já são todas as novas
/// desde a base, então a lista não cresce de versão em versão.
pub fn marcar_vistas(pastas: &PastasForge, ambiente: Option<&Path>) -> io::Result<()> {
    let Some(marca) = ambiente.and_then(|dir| Marca::ler(&dir.join(ARQUIVO_MARCA)).ok()) else {
        return Ok(());
    };
    let vistas = Vistas { v: VERSAO_DO_FORMATO, vistas: marca.aceitas.into_iter().collect() };
    let texto = serde_json::to_vec(&vistas).map_err(io::Error::other)?;
    fs::create_dir_all(pastas.raiz())?;
    let temporario = pastas.raiz().join(format!("{ARQUIVO_VISTAS}.{}.tmp", sufixo_unico()));
    let gravado = gravar_e_trocar(&temporario, &pastas.raiz().join(ARQUIVO_VISTAS), &texto);
    if gravado.is_err() {
        let _ = fs::remove_file(&temporario);
    }
    gravado
}

/// Ausente, ilegível ou de outro formato conta como nada visto: o pior que
/// acontece é o aviso aparecer de novo.
fn ler_vistas(pastas: &PastasForge) -> Vistas {
    let caminho = pastas.raiz().join(ARQUIVO_VISTAS);
    let Ok(texto) = fs::read_to_string(&caminho) else { return Vistas::default() };
    match serde_json::from_str::<Vistas>(texto.trim_start_matches('\u{feff}')) {
        Ok(vistas) if vistas.v == VERSAO_DO_FORMATO => vistas,
        Ok(_) | Err(_) => {
            tracing::warn!(path = %caminho.display(), "cartas-vistas.json ilegível: ignorado");
            Vistas::default()
        }
    }
}

// ---------------------------------------------------------------------------
// Rotas
// ---------------------------------------------------------------------------

/// De onde as rotas leem: as pastas do Forge e o ambiente desta abertura.
struct Onde {
    pastas: Option<PastasForge>,
    ambiente: Option<PathBuf>,
}

/// `GET /api/cartas-novas` ([`CartasNovas`]) e `POST /api/cartas-novas/visto`
/// (204). Sem pastas (`LOCALAPPDATA`) ou sem ambiente com marca, a leitura é
/// vazia e o visto não grava nada.
pub fn rotas(pastas: Option<PastasForge>, ambiente: Option<PathBuf>) -> Router {
    Router::new()
        .route("/api/cartas-novas", get(cartas_novas))
        .route("/api/cartas-novas/visto", post(visto))
        .with_state(Arc::new(Onde { pastas, ambiente }))
}

/// As rotas com as pastas e o ambiente do processo, lidos uma vez: o
/// ambiente da sessão não muda depois de o app abrir.
pub fn rotas_do_processo() -> Router {
    rotas(PastasForge::do_processo(), ambiente_da_sessao())
}

/// Em `spawn_blocking`: lê arquivo.
async fn cartas_novas(State(onde): State<Arc<Onde>>) -> Json<CartasNovas> {
    let lido = tokio::task::spawn_blocking(move || match &onde.pastas {
        Some(pastas) => ler(pastas, onde.ambiente.as_deref()),
        None => CartasNovas::default(),
    })
    .await;
    Json(lido.unwrap_or_default())
}

async fn visto(State(onde): State<Arc<Onde>>) -> StatusCode {
    let gravado = tokio::task::spawn_blocking(move || match &onde.pastas {
        Some(pastas) => marcar_vistas(pastas, onde.ambiente.as_deref()).map_err(|err| err.to_string()),
        None => Ok(()),
    })
    .await
    .map_err(|err| err.to_string())
    .and_then(|gravado| gravado);
    match gravado {
        Ok(()) => StatusCode::NO_CONTENT,
        Err(err) => {
            tracing::warn!(%err, "não consegui marcar as cartas novas como vistas");
            StatusCode::INTERNAL_SERVER_ERROR
        }
    }
}
