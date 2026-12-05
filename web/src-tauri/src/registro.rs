//! O log do app em arquivo, além do console.
//!
//! O build de release não tem console (`windows_subsystem = "windows"`), então
//! tudo que o servidor registra — inclusive o trecho exato quando o motor do
//! Forge "responde fora do contrato" — sumia. Agora vai também para
//! `%LOCALAPPDATA%\mtgpro\logs\mtgpro.log`, que quem investiga (ou um amigo
//! com problema) consegue abrir e mandar.
//!
//! Um arquivo por instalação, acrescentado a cada abertura. Passou de
//! [`TAMANHO_MAXIMO`] na abertura, o atual vira `mtgpro.1.log` (o anterior
//! desse nome some): no máximo dois arquivos, sem crescer para sempre.
//! Falhar ao abrir o arquivo não impede o app de abrir: fica só o console.

use std::fs::{self, File, OpenOptions};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use tracing_subscriber::layer::SubscriberExt;
use tracing_subscriber::util::SubscriberInitExt;
use tracing_subscriber::{fmt, EnvFilter};

/// Acima disto, na abertura, o log atual é girado.
const TAMANHO_MAXIMO: u64 = 5 * 1024 * 1024;
const NOME_ATUAL: &str = "mtgpro.log";
const NOME_ANTERIOR: &str = "mtgpro.1.log";

/// `%LOCALAPPDATA%\mtgpro\logs`, a mesma raiz dos ambientes do Forge.
fn pasta_de_logs() -> Option<PathBuf> {
    std::env::var_os("LOCALAPPDATA").map(|raiz| PathBuf::from(raiz).join("mtgpro").join("logs"))
}

fn abrir_arquivo(pasta: &Path) -> std::io::Result<File> {
    fs::create_dir_all(pasta)?;
    let atual = pasta.join(NOME_ATUAL);
    let grande = fs::metadata(&atual).map(|m| m.len() > TAMANHO_MAXIMO).unwrap_or(false);
    if grande {
        // No Windows o rename substitui o destino que já existe.
        fs::rename(&atual, pasta.join(NOME_ANTERIOR))?;
    }
    OpenOptions::new().create(true).append(true).open(atual)
}

/// Liga o log: console sempre, arquivo quando der. Chamar uma vez, no início do `main`.
pub fn iniciar() {
    let filtro = EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info"));
    let arquivo = pasta_de_logs().and_then(|pasta| abrir_arquivo(&pasta).ok());
    let tem_arquivo = arquivo.is_some();
    let em_arquivo = arquivo.map(|f| fmt::layer().with_ansi(false).with_writer(Mutex::new(f)));
    tracing_subscriber::registry()
        .with(filtro)
        .with(fmt::layer())
        .with(em_arquivo)
        .init();
    if tem_arquivo {
        tracing::info!(versao = env!("CARGO_PKG_VERSION"), "MTGPRO aberto; log também em arquivo");
    } else {
        tracing::warn!("não consegui abrir o arquivo de log; o log fica só no console");
    }
}
