//! Ambiente do Forge: a pasta que a ponte recebe em `--assets`.
//!
//! Em `%LOCALAPPDATA%\mtgpro\forge\`:
//!
//! - `ambientes\<appVer>-<forge7>[+<upstream7>]\`: `res\`, o
//!   `forge.profile.properties` e o `MARCA.json`. Imutáveis depois de prontos:
//!   uma partida em andamento segue no ambiente em que a JVM subiu, mesmo que
//!   o ponteiro mude no meio. Ficam só o atual e o anterior.
//! - `atual.json`: `{"v":1,"ambiente":"<id>","anterior":"<id>"|null}`,
//!   gravado num temporário e trocado por `rename` — quem lê nunca vê um
//!   arquivo pela metade.
//! - `staging\`: onde um ambiente é montado antes de ganhar o nome final.
//!
//! O ambiente da base sai de `forge/res-base` do instalador
//! ([`ENV_FORGE_BASE_RES`]) e só é copiado quando a marca muda: a cópia é
//! cara (dezenas de MB) e o app abre muitas vezes por versão.
use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::fs;
use std::io::{self, Write as _};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

/// Pasta da base de cartas que veio no instalador (`forge/res-base`): o
/// conteúdo de `res` mais o `MARCA.json`. Quem define é o app desktop.
pub const ENV_FORGE_BASE_RES: &str = "MTG_FORGE_BASE_RES";
/// A marca de uma base ou de um ambiente ([`Marca`]).
pub const ARQUIVO_MARCA: &str = "MARCA.json";
/// O perfil isolado do Forge, na raiz de cada ambiente.
pub const ARQUIVO_PERFIL: &str = "forge.profile.properties";
/// Versão do formato de `atual.json` e do `MARCA.json`.
pub const VERSAO_DO_FORMATO: u32 = 1;
/// O catálogo das cartas novas do Scryfall, em `<local>\mtgpro`.
pub const ARQUIVO_CATALOGO_EXTRA: &str = "catalogo-extra.db";

const PASTA_AMBIENTES: &str = "ambientes";
const PASTA_STAGING: &str = "staging";
const PASTA_RES: &str = "res";
/// Começo do nome do que [`jogar_fora`] deixa no staging: lixo por definição.
pub(super) const PREFIXO_LIXO: &str = "lixo-";
const PASTA_CARTAS: &str = "cardsfolder";
/// Tamanho do commit curto no nome do ambiente.
const COMMIT_CURTO: usize = 7;
/// Teto do nome de um ambiente lido do `atual.json`: o nome vira pasta.
const ID_MAXIMO: usize = 80;

/// Por que o ambiente não pôde ser preparado. Vai para o log do app; a ponte
/// continua no ambiente anterior ou no clone.
#[derive(Debug, thiserror::Error)]
pub enum ErroAmbiente {
    #[error("{contexto}: {fonte}")]
    Io {
        contexto: String,
        #[source]
        fonte: io::Error,
    },
    #[error("marca inválida em {caminho}: {motivo}")]
    Marca { caminho: String, motivo: String },
    #[error("a base de cartas em {0} não tem cardsfolder")]
    BaseIncompleta(String),
    #[error("LOCALAPPDATA não definida: sem onde guardar os ambientes do Forge")]
    SemPastaLocal,
}

fn erro_io(contexto: String) -> impl FnOnce(io::Error) -> ErroAmbiente {
    move |fonte| ErroAmbiente::Io { contexto, fonte }
}

/// As pastas do Forge no PC: `<local>\mtgpro\forge` (ambientes, `atual.json`,
/// staging) e o perfil (`userDir`/`cacheDir`) em `<local>\mtgpro\forge-perfil`,
/// o mesmo do clone de hoje — preferências e cache do Forge seguem de um
/// ambiente para o outro.
#[derive(Debug, Clone)]
pub struct PastasForge {
    raiz: PathBuf,
    perfil: PathBuf,
}

impl PastasForge {
    /// `pasta_local` é o `%LOCALAPPDATA%`.
    pub fn em(pasta_local: &Path) -> PastasForge {
        let mtgpro = pasta_local.join("mtgpro");
        PastasForge { raiz: mtgpro.join("forge"), perfil: mtgpro.join("forge-perfil") }
    }

    /// Pelo `LOCALAPPDATA` do processo.
    pub fn do_processo() -> Option<PastasForge> {
        std::env::var_os("LOCALAPPDATA").filter(|v| !v.is_empty()).map(|local| PastasForge::em(Path::new(&local)))
    }

    pub fn raiz(&self) -> &Path {
        &self.raiz
    }

    pub fn atual_json(&self) -> PathBuf {
        self.raiz.join("atual.json")
    }

    /// Última checagem de cartas novas, ETag e limite do GitHub
    /// ([`super::github::Atualizacao`]).
    pub fn atualizacao_json(&self) -> PathBuf {
        self.raiz.join("atualizacao.json")
    }

    pub fn ambiente(&self, id: &str) -> PathBuf {
        self.raiz.join(PASTA_AMBIENTES).join(id)
    }

    /// `<local>\mtgpro\catalogo-extra.db`: as cartas dos sets novos do
    /// Scryfall ([`super::scryfall`]). Fora da pasta do app de propósito, para
    /// sobreviver à troca de versão.
    pub fn catalogo_extra(&self) -> PathBuf {
        self.raiz.with_file_name(ARQUIVO_CATALOGO_EXTRA)
    }

    pub(super) fn ambientes(&self) -> PathBuf {
        self.raiz.join(PASTA_AMBIENTES)
    }

    pub(super) fn staging(&self) -> PathBuf {
        self.raiz.join(PASTA_STAGING)
    }

    /// Ambientes que não passaram no `ready`: fora de `ambientes\`, só para
    /// diagnóstico. Fica o último.
    pub(super) fn quarentena(&self) -> PathBuf {
        self.raiz.join("quarentena")
    }
}

/// O `MARCA.json` de uma base ou de um ambiente:
/// `{v:1, appVersao, forgeCodigo, scriptsAte, patches:{caminho:sha}, aceitas:[], recusadas:[{nome,set,motivo}]}`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Marca {
    pub v: u32,
    pub app_versao: String,
    /// Commit do Forge em que o jar e a base foram gerados.
    pub forge_codigo: String,
    /// Até que commit do Forge oficial vieram os scripts novos. Ausente, ou
    /// igual a `forgeCodigo`, na base do instalador.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scripts_ate: Option<String>,
    #[serde(default)]
    pub patches: BTreeMap<String, String>,
    /// Nomes das cartas novas que o Forge aceitou neste ambiente.
    #[serde(default)]
    pub aceitas: Vec<String>,
    #[serde(default)]
    pub recusadas: Vec<Recusada>,
}

/// Carta nova que o Forge recusou: fica esperando atualização do app.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Recusada {
    pub nome: String,
    pub set: String,
    pub motivo: String,
}

impl Marca {
    /// Lê e confere o formato. Tolera o BOM que editor do Windows põe.
    pub fn ler(caminho: &Path) -> Result<Marca, ErroAmbiente> {
        let invalida = |motivo: String| ErroAmbiente::Marca { caminho: caminho.display().to_string(), motivo };
        let texto = fs::read_to_string(caminho).map_err(|err| invalida(err.to_string()))?;
        let marca: Marca =
            serde_json::from_str(texto.trim_start_matches('\u{feff}')).map_err(|err| invalida(err.to_string()))?;
        if marca.v != VERSAO_DO_FORMATO {
            return Err(invalida(format!("formato v{} desconhecido", marca.v)));
        }
        Ok(marca)
    }

    /// `<appVersao>-<forge7>`, mais `+<upstream7>` quando os scripts vieram
    /// de um commit do Forge oficial depois do da base. Vira nome de pasta:
    /// versão e commits são conferidos caractere a caractere.
    pub fn id(&self) -> Result<String, ErroAmbiente> {
        let invalida = |motivo: &str| ErroAmbiente::Marca { caminho: ARQUIVO_MARCA.to_string(), motivo: motivo.into() };
        let versao_ok = !self.app_versao.is_empty()
            && !self.app_versao.starts_with('.')
            && self.app_versao.chars().all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-');
        if !versao_ok {
            return Err(invalida("appVersao fora de [A-Za-z0-9.-]"));
        }
        let forge = commit_curto(&self.forge_codigo).ok_or_else(|| invalida("forgeCodigo não é um commit"))?;
        let mut id = format!("{}-{forge}", self.app_versao);
        if let Some(ate) = &self.scripts_ate {
            let upstream = commit_curto(ate).ok_or_else(|| invalida("scriptsAte não é um commit"))?;
            if upstream != forge {
                id.push('+');
                id.push_str(&upstream);
            }
        }
        Ok(id)
    }

    /// Mesma base do instalador: mesma versão do app, mesmo Forge e mesmos
    /// patches. Um ambiente com cartas novas por cima dela também é.
    pub fn mesma_base(&self, outra: &Marca) -> bool {
        self.app_versao == outra.app_versao
            && commit_curto(&self.forge_codigo) == commit_curto(&outra.forge_codigo)
            && self.patches == outra.patches
    }
}

/// Os 7 primeiros caracteres de um commit, em minúsculas. `None` se não for
/// hexadecimal ou for curto demais.
pub(super) fn commit_curto(commit: &str) -> Option<String> {
    let commit = commit.trim();
    (commit.len() >= COMMIT_CURTO && commit.chars().all(|c| c.is_ascii_hexdigit()))
        .then(|| commit.chars().take(COMMIT_CURTO).collect::<String>().to_ascii_lowercase())
}

/// Nome de ambiente que pode virar pasta dentro de `ambientes\`: sem
/// separador, sem `..` e sem começar por ponto. O `atual.json` é lido do
/// disco e não é confiável.
fn id_valido(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= ID_MAXIMO
        && !id.starts_with('.')
        && id.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '+' | '_'))
}

/// O `atual.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Atual {
    pub v: u32,
    pub ambiente: String,
    pub anterior: Option<String>,
}

/// O ponteiro, se existir e estiver bem formado. Corrompido conta como
/// ausente: a ponte cai no clone e a próxima abertura refaz o ponteiro.
pub fn ler_atual(pastas: &PastasForge) -> Option<Atual> {
    let texto = fs::read_to_string(pastas.atual_json()).ok()?;
    let atual: Atual = match serde_json::from_str(texto.trim_start_matches('\u{feff}')) {
        Ok(atual) => atual,
        Err(err) => {
            tracing::warn!(%err, path = %pastas.atual_json().display(), "atual.json ilegível: ignorado");
            return None;
        }
    };
    let anterior_ok = atual.anterior.as_deref().is_none_or(id_valido);
    (atual.v == VERSAO_DO_FORMATO && id_valido(&atual.ambiente) && anterior_ok).then_some(atual)
}

/// Grava o ponteiro num temporário e troca pelo `rename`, que no Windows
/// substitui o destino (`MoveFileExW` com `REPLACE_EXISTING`). O nome do
/// temporário leva o processo: dois apps abertos não escrevem no mesmo.
pub fn gravar_atual(pastas: &PastasForge, atual: &Atual) -> Result<(), ErroAmbiente> {
    let destino = pastas.atual_json();
    fs::create_dir_all(pastas.raiz()).map_err(erro_io(format!("criar {}", pastas.raiz().display())))?;
    let texto = serde_json::to_string(atual).map_err(|err| ErroAmbiente::Io {
        contexto: "serializar atual.json".to_string(),
        fonte: io::Error::other(err),
    })?;
    let temporario = pastas.raiz().join(format!("atual.json.{}.tmp", sufixo_unico()));
    let gravado = gravar_e_trocar(&temporario, &destino, texto.as_bytes());
    if gravado.is_err() {
        let _ = fs::remove_file(&temporario);
    }
    gravado.map_err(erro_io(format!("gravar {}", destino.display())))
}

pub(super) fn gravar_e_trocar(temporario: &Path, destino: &Path, conteudo: &[u8]) -> io::Result<()> {
    let mut arquivo = fs::File::create(temporario)?;
    arquivo.write_all(conteudo)?;
    // Sem o flush no disco, uma queda de energia logo depois do rename pode
    // deixar o atual.json novo vazio.
    arquivo.sync_all()?;
    drop(arquivo);
    fs::rename(temporario, destino)
}

/// Pasta do ambiente que o `atual.json` aponta, se ela estiver inteira.
/// No app (com [`ENV_FORGE_BASE_RES`]), é o que a ponte recebe em `--assets`
/// ([`crate::forge::processo`]), lido de novo a cada JVM; o servidor do
/// repositório fica no clone.
pub fn assets_do_atual(pastas: &PastasForge) -> Option<PathBuf> {
    let atual = ler_atual(pastas)?;
    let dir = pastas.ambiente(&atual.ambiente);
    ambiente_inteiro(&dir).then_some(dir)
}

/// Tem o que a ponte confere ao subir (`res/cardsfolder` e o perfil) e a marca.
pub(super) fn ambiente_inteiro(dir: &Path) -> bool {
    dir.join(PASTA_RES).join(PASTA_CARTAS).is_dir()
        && dir.join(ARQUIVO_PERFIL).is_file()
        && dir.join(ARQUIVO_MARCA).is_file()
}

/// O `forge.profile.properties` que manda `userDir` e `cacheDir` do Forge
/// para dentro de `pasta_do_perfil`, longe do `%APPDATA%\Forge` do Forge
/// desktop.
///
/// O `Properties.load(InputStream)` do Java lê ISO-8859-1 e trata `\` como
/// escape: tudo fora do ASCII vai como `\uXXXX` (por unidade UTF-16, como a
/// `String` do Java guarda) e a barra invertida do Windows vira `/`.
pub fn perfil_do_forge(pasta_do_perfil: &Path) -> String {
    let base = caminho_para_properties(pasta_do_perfil);
    let base = base.trim_end_matches('/');
    format!(
        "# MTGPRO: perfil isolado do Forge, gerado pelo app. Fora do APPDATA/Forge do Forge desktop.\n\
         userDir={base}/data/\n\
         cacheDir={base}/cache/\n"
    )
}

fn caminho_para_properties(caminho: &Path) -> String {
    let mut saida = String::new();
    for unidade in unidades_utf16(caminho) {
        if unidade == u16::from(b'\\') {
            saida.push('/');
            continue;
        }
        match u8::try_from(unidade) {
            Ok(byte) if (0x20..0x7f).contains(&byte) => saida.push(char::from(byte)),
            _ => {
                // `write!` numa `String` não falha.
                let _ = write!(saida, "\\u{unidade:04X}");
            }
        }
    }
    saida
}

/// O caminho como o Windows guarda (UTF-16, inclusive o que não é Unicode
/// válido); fora do Windows, o texto do caminho.
fn unidades_utf16(caminho: &Path) -> Vec<u16> {
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStrExt;
        caminho.as_os_str().encode_wide().collect()
    }
    #[cfg(not(windows))]
    {
        caminho.to_string_lossy().encode_utf16().collect()
    }
}

/// Com [`ENV_FORGE_BASE_RES`] definida (o app desktop define), garante o
/// ambiente da base e devolve a pasta ativa. Sem ela, `Ok(None)`: quem roda
/// do repositório usa o clone do Forge.
pub fn preparar_do_processo() -> Result<Option<PathBuf>, ErroAmbiente> {
    let Some(base) = std::env::var_os(ENV_FORGE_BASE_RES).filter(|v| !v.is_empty()) else {
        return Ok(None);
    };
    let pastas = PastasForge::do_processo().ok_or(ErroAmbiente::SemPastaLocal)?;
    preparar_base(&pastas, Path::new(&base)).map(Some)
}

/// Garante que o ambiente ativo venha da base `res_base` e devolve a pasta
/// dele.
///
/// - O ativo já é desta base (inclusive com cartas novas por cima): fica.
/// - Senão, o ambiente da base é montado em `staging\` (se ainda não existir
///   com a mesma marca), ganha o nome final por `rename` e vira o atual; o
///   ativo de antes vira o anterior, e os outros ambientes saem.
///
/// Qualquer erro deixa o `atual.json` como estava.
pub fn preparar_base(pastas: &PastasForge, res_base: &Path) -> Result<PathBuf, ErroAmbiente> {
    let marca = Marca::ler(&res_base.join(ARQUIVO_MARCA))?;
    let id = marca.id()?;
    if !res_base.join(PASTA_CARTAS).is_dir() {
        return Err(ErroAmbiente::BaseIncompleta(res_base.display().to_string()));
    }

    let ativo = ler_atual(pastas).filter(|a| ambiente_inteiro(&pastas.ambiente(&a.ambiente)));
    if let Some(atual) = &ativo {
        let dir = pastas.ambiente(&atual.ambiente);
        if Marca::ler(&dir.join(ARQUIVO_MARCA)).is_ok_and(|m| m.mesma_base(&marca)) {
            return Ok(dir);
        }
    }

    let destino = pastas.ambiente(&id);
    let pronto = ambiente_inteiro(&destino) && Marca::ler(&destino.join(ARQUIVO_MARCA)).is_ok_and(|m| m == marca);
    if !pronto {
        montar_ambiente(pastas, res_base, &id)?;
    }
    let anterior = ativo.map(|a| a.ambiente).filter(|a| *a != id);
    gravar_atual(pastas, &Atual { v: VERSAO_DO_FORMATO, ambiente: id.clone(), anterior: anterior.clone() })?;
    tracing::info!(ambiente = %id, anterior = ?anterior, "ambiente do Forge ativo");

    let mut manter = vec![id.as_str()];
    manter.extend(anterior.as_deref());
    let removidos = limpar_ambientes(pastas, &manter);
    if !removidos.is_empty() {
        tracing::info!(?removidos, "ambientes antigos do Forge apagados");
    }
    Ok(destino)
}

/// Monta o ambiente `id` em `staging\` e só então o põe em `ambientes\`:
/// uma cópia interrompida nunca aparece com o nome final.
fn montar_ambiente(pastas: &PastasForge, res_base: &Path, id: &str) -> Result<(), ErroAmbiente> {
    let staging = pastas.staging().join(format!("{id}-{}", sufixo_unico()));
    fs::create_dir_all(pastas.staging()).map_err(erro_io(format!("criar {}", pastas.staging().display())))?;
    fs::create_dir(&staging).map_err(erro_io(format!("criar {}", staging.display())))?;
    tracing::info!(de = %res_base.display(), para = %pastas.ambiente(id).display(), "copiando a base de cartas do Forge");
    let montado = preencher_ambiente(pastas, res_base, &staging).and_then(|()| {
        let destino = pastas.ambiente(id);
        fs::create_dir_all(pastas.ambientes()).map_err(erro_io(format!("criar {}", pastas.ambientes().display())))?;
        if destino.exists() {
            // Mesmo nome com marca diferente (build refeito na mesma versão)
            // ou pela metade: sai inteiro antes, para o rename caber.
            jogar_fora(pastas, &destino).map_err(erro_io(format!("tirar {} do caminho", destino.display())))?;
        }
        fs::rename(&staging, &destino).map_err(erro_io(format!("ativar {}", destino.display())))
    });
    if montado.is_err() {
        let _ = fs::remove_dir_all(&staging);
    }
    montado
}

pub(super) fn preencher_ambiente(pastas: &PastasForge, res_base: &Path, staging: &Path) -> Result<(), ErroAmbiente> {
    let res = staging.join(PASTA_RES);
    copiar_pasta(res_base, &res, &[ARQUIVO_MARCA]).map_err(erro_io(format!(
        "copiar {} para {}",
        res_base.display(),
        res.display()
    )))?;
    fs::copy(res_base.join(ARQUIVO_MARCA), staging.join(ARQUIVO_MARCA))
        .map_err(erro_io(format!("copiar a marca de {}", res_base.display())))?;
    fs::write(staging.join(ARQUIVO_PERFIL), perfil_do_forge(&pastas.perfil))
        .map_err(erro_io(format!("gravar o perfil em {}", staging.display())))
}

/// Copia `de` para `para`, recursivo, pulando os nomes de `pular_na_raiz` no
/// primeiro nível. Só arquivos e pastas: link simbólico não vem do instalador,
/// e segui-lo poderia copiar o que está fora da base.
fn copiar_pasta(de: &Path, para: &Path, pular_na_raiz: &[&str]) -> io::Result<()> {
    fs::create_dir_all(para)?;
    for entrada in fs::read_dir(de)? {
        let entrada = entrada?;
        let nome = entrada.file_name();
        if nome.to_str().is_some_and(|n| pular_na_raiz.contains(&n)) {
            continue;
        }
        let tipo = entrada.file_type()?;
        if tipo.is_dir() {
            copiar_pasta(&entrada.path(), &para.join(&nome), &[])?;
        } else if tipo.is_file() {
            fs::copy(entrada.path(), para.join(&nome))?;
        }
    }
    Ok(())
}

/// Apaga os ambientes fora de `manter`. Cada um é renomeado para `staging\`
/// antes de apagar: no Windows o `rename` falha se a JVM de uma partida (de
/// outro app aberto) ainda segura arquivo lá dentro, e aí o ambiente fica
/// inteiro para a próxima abertura, em vez de meio apagado. Devolve os que
/// saíram.
pub(super) fn limpar_ambientes(pastas: &PastasForge, manter: &[&str]) -> Vec<String> {
    let Ok(entradas) = fs::read_dir(pastas.ambientes()) else {
        return Vec::new();
    };
    let mut removidos = Vec::new();
    for entrada in entradas.filter_map(Result::ok) {
        let nome = entrada.file_name().to_string_lossy().into_owned();
        if manter.contains(&nome.as_str()) || !entrada.path().is_dir() {
            continue;
        }
        match jogar_fora(pastas, &entrada.path()) {
            Ok(()) => removidos.push(nome),
            Err(err) => tracing::warn!(%err, ambiente = %nome, "ambiente antigo em uso: fica para a próxima"),
        }
    }
    removidos
}

/// Tira `dir` do lugar com um `rename` para `staging\` e apaga de lá. Só o
/// `rename` decide o sucesso: o que sobrar no staging não é usado por ninguém.
pub(super) fn jogar_fora(pastas: &PastasForge, dir: &Path) -> io::Result<()> {
    fs::create_dir_all(pastas.staging())?;
    let lixo = pastas.staging().join(format!("{PREFIXO_LIXO}{}", sufixo_unico()));
    fs::rename(dir, &lixo)?;
    if let Err(err) = fs::remove_dir_all(&lixo) {
        tracing::warn!(%err, path = %lixo.display(), "sobrou lixo no staging");
    }
    Ok(())
}

/// Único por processo e por chamada: pid, relógio e um contador (testes em
/// paralelo no mesmo processo).
pub(super) fn sufixo_unico() -> String {
    static CONTADOR: AtomicU64 = AtomicU64::new(0);
    let nanos = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_nanos());
    format!("{}-{nanos}-{}", std::process::id(), CONTADOR.fetch_add(1, Ordering::Relaxed))
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]
    use super::*;
    use std::fs;

    /// Pasta temporária com espaço e acento no nome, como o `C:\Teste Ção\`
    /// do aceite: é o caminho que quebra quem esquece o escape do perfil.
    struct Temp(PathBuf);
    impl Temp {
        fn nova(nome: &str) -> Temp {
            let dir = std::env::temp_dir().join(format!("mtgpro Teste Ção {nome}-{}", std::process::id()));
            let _ = fs::remove_dir_all(&dir);
            fs::create_dir_all(&dir).unwrap();
            Temp(dir)
        }
        fn arquivo(&self, relativo: &str, conteudo: &str) -> PathBuf {
            let caminho = self.0.join(relativo);
            fs::create_dir_all(caminho.parent().unwrap()).unwrap();
            fs::write(&caminho, conteudo).unwrap();
            caminho
        }
    }
    impl Drop for Temp {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    const FORGE: &str = "abc1234def5678abc1234def5678abc1234def56";

    fn marca_json(app: &str) -> String {
        format!(
            r#"{{"v":1,"appVersao":"{app}","forgeCodigo":"{FORGE}","patches":{{"res/ai/Default.ai":"aa11"}},"aceitas":[],"recusadas":[]}}"#
        )
    }

    /// Uma base como a do instalador: o zip das cartas, uma edição, um token
    /// e a marca.
    fn base(t: &Temp, app: &str) -> PathBuf {
        t.arquivo("instalado/forge/res-base/cardsfolder/cardsfolder.zip", "zip de mentira");
        t.arquivo("instalado/forge/res-base/editions/Alpha.txt", "[metadata]\nCode=LEA");
        t.arquivo("instalado/forge/res-base/tokenscripts/w_1_1_soldier.txt", "Name:Soldier");
        t.arquivo("instalado/forge/res-base/MARCA.json", &marca_json(app));
        t.0.join("instalado").join("forge").join("res-base")
    }

    fn arquivos_em(dir: &Path) -> Vec<String> {
        let mut nomes: Vec<String> = fs::read_dir(dir)
            .map(|it| it.filter_map(Result::ok).map(|e| e.file_name().to_string_lossy().into_owned()).collect())
            .unwrap_or_default();
        nomes.sort();
        nomes
    }

    #[test]
    fn perfil_escapa_acento_e_troca_barra_invertida() {
        let perfil = perfil_do_forge(Path::new(r"C:\Teste Ção\mtgpro\forge-perfil"));
        let linhas: Vec<&str> = perfil.lines().filter(|l| !l.starts_with('#')).collect();
        assert_eq!(
            linhas,
            [
                r"userDir=C:/Teste \u00C7\u00E3o/mtgpro/forge-perfil/data/",
                r"cacheDir=C:/Teste \u00C7\u00E3o/mtgpro/forge-perfil/cache/",
            ]
        );
        assert!(perfil.is_ascii(), "o Properties.load lê ISO-8859-1: nada fora do ASCII");

        // Fora do plano básico vira par substituto, como o Java guarda.
        let perfil = perfil_do_forge(Path::new("D:\\\u{1F0CF}\\"));
        assert!(perfil.contains(r"userDir=D:/\uD83C\uDCCF/data/"), "{perfil}");
    }

    #[test]
    fn id_junta_versao_do_app_e_commit_curto() {
        let mut marca: Marca = serde_json::from_str(&marca_json("0.2.6")).unwrap();
        assert_eq!(marca.id().unwrap(), "0.2.6-abc1234");

        marca.scripts_ate = Some(FORGE.to_string());
        assert_eq!(marca.id().unwrap(), "0.2.6-abc1234", "scripts no mesmo commit do Forge: sem sufixo");

        marca.scripts_ate = Some("FED9876aaaaaaa".to_string());
        assert_eq!(marca.id().unwrap(), "0.2.6-abc1234+fed9876");

        for ruim in ["../fora", "", "0.2.6\\x", "0.2.6+meta"] {
            let m = Marca { app_versao: ruim.to_string(), ..marca.clone() };
            assert!(m.id().is_err(), "versão {ruim:?} não pode virar nome de pasta");
        }
        let curto = Marca { forge_codigo: "abc12".to_string(), scripts_ate: None, ..marca.clone() };
        assert!(curto.id().is_err());
        let nao_hex = Marca { forge_codigo: "xyz1234567".to_string(), scripts_ate: None, ..marca };
        assert!(nao_hex.id().is_err());
    }

    #[test]
    fn prepara_a_base_copiando_res_e_aponta_o_atual() {
        let t = Temp::nova("base");
        let res_base = base(&t, "0.2.6");
        let pastas = PastasForge::em(&t.0.join("local"));

        let dir = preparar_base(&pastas, &res_base).unwrap();
        assert_eq!(dir, pastas.ambiente("0.2.6-abc1234"));
        assert_eq!(arquivos_em(&dir), ["MARCA.json", "forge.profile.properties", "res"]);
        assert_eq!(
            arquivos_em(&dir.join("res")),
            ["cardsfolder", "editions", "tokenscripts"],
            "a marca não vai para res"
        );
        assert_eq!(fs::read_to_string(dir.join("res/cardsfolder/cardsfolder.zip")).unwrap(), "zip de mentira");
        assert_eq!(fs::read_to_string(dir.join("MARCA.json")).unwrap(), marca_json("0.2.6"));
        assert_eq!(
            fs::read_to_string(dir.join("forge.profile.properties")).unwrap(),
            perfil_do_forge(&t.0.join("local").join("mtgpro").join("forge-perfil"))
        );

        let atual = ler_atual(&pastas).unwrap();
        assert_eq!(atual, Atual { v: 1, ambiente: "0.2.6-abc1234".to_string(), anterior: None });
        assert_eq!(assets_do_atual(&pastas), Some(dir));
        assert_eq!(arquivos_em(&pastas.raiz().join("staging")), Vec::<String>::new(), "staging limpo");
        assert_eq!(arquivos_em(pastas.raiz()).iter().filter(|n| n.ends_with(".tmp")).count(), 0);
    }

    #[test]
    fn mesma_marca_nao_copia_de_novo() {
        let t = Temp::nova("mesma");
        let res_base = base(&t, "0.2.6");
        let pastas = PastasForge::em(&t.0.join("local"));
        let dir = preparar_base(&pastas, &res_base).unwrap();
        // Testemunha: some se o ambiente for refeito.
        fs::write(dir.join("res").join("testemunha.txt"), "fico").unwrap();

        assert_eq!(preparar_base(&pastas, &res_base).unwrap(), dir);
        assert!(dir.join("res").join("testemunha.txt").is_file(), "ambiente imutável não é refeito");
    }

    #[test]
    fn versao_nova_cria_outro_ambiente_guarda_o_anterior_e_apaga_o_resto() {
        let t = Temp::nova("versoes");
        let pastas = PastasForge::em(&t.0.join("local"));
        let res_base = base(&t, "0.2.6");
        preparar_base(&pastas, &res_base).unwrap();

        t.arquivo("instalado/forge/res-base/MARCA.json", &marca_json("0.2.7"));
        let dir = preparar_base(&pastas, &res_base).unwrap();
        assert_eq!(dir, pastas.ambiente("0.2.7-abc1234"));
        assert_eq!(
            ler_atual(&pastas).unwrap(),
            Atual { v: 1, ambiente: "0.2.7-abc1234".to_string(), anterior: Some("0.2.6-abc1234".to_string()) }
        );
        assert!(pastas.ambiente("0.2.6-abc1234").is_dir(), "o anterior fica");

        t.arquivo("instalado/forge/res-base/MARCA.json", &marca_json("0.2.8"));
        preparar_base(&pastas, &res_base).unwrap();
        assert_eq!(
            arquivos_em(&pastas.raiz().join("ambientes")),
            ["0.2.7-abc1234", "0.2.8-abc1234"],
            "ficam só o atual e o anterior"
        );
        assert_eq!(arquivos_em(&pastas.raiz().join("staging")), Vec::<String>::new());
    }

    /// O ambiente que já ganhou cartas novas sobre esta mesma base continua
    /// ativo: reabrir o app não volta para a base.
    #[test]
    fn ambiente_com_cartas_novas_da_mesma_base_continua_ativo() {
        let t = Temp::nova("novas");
        let pastas = PastasForge::em(&t.0.join("local"));
        let res_base = base(&t, "0.2.6");
        preparar_base(&pastas, &res_base).unwrap();

        let id_novo = "0.2.6-abc1234+fed9876";
        let mut marca: Marca = serde_json::from_str(&marca_json("0.2.6")).unwrap();
        marca.scripts_ate = Some("fed9876000".to_string());
        marca.aceitas = vec!["Carta Nova".to_string()];
        let novo = pastas.ambiente(id_novo);
        fs::create_dir_all(novo.join("res").join("cardsfolder")).unwrap();
        fs::write(novo.join("MARCA.json"), serde_json::to_string(&marca).unwrap()).unwrap();
        fs::write(novo.join("forge.profile.properties"), "userDir=x\ncacheDir=y\n").unwrap();
        let atual = Atual { v: 1, ambiente: id_novo.to_string(), anterior: Some("0.2.6-abc1234".to_string()) };
        gravar_atual(&pastas, &atual).unwrap();

        assert_eq!(preparar_base(&pastas, &res_base).unwrap(), novo);
        assert_eq!(ler_atual(&pastas).unwrap(), atual);

        // Patch de IA diferente com a mesma versão (build refeito) já não é a
        // mesma base: volta para a base nova, e o com cartas vira o anterior.
        t.arquivo("instalado/forge/res-base/MARCA.json", &marca_json("0.2.6").replace("aa11", "bb22"));
        let dir = preparar_base(&pastas, &res_base).unwrap();
        assert_eq!(dir, pastas.ambiente("0.2.6-abc1234"));
        assert!(fs::read_to_string(dir.join("MARCA.json")).unwrap().contains("bb22"), "refeito com a marca nova");
        assert_eq!(ler_atual(&pastas).unwrap().anterior.as_deref(), Some(id_novo));
    }

    #[test]
    fn base_sem_marca_ou_sem_cartas_nao_troca_nada() {
        let t = Temp::nova("ruim");
        let pastas = PastasForge::em(&t.0.join("local"));
        let res_base = base(&t, "0.2.6");

        fs::remove_file(res_base.join("MARCA.json")).unwrap();
        assert!(preparar_base(&pastas, &res_base).is_err());
        assert_eq!(ler_atual(&pastas), None);

        t.arquivo("instalado/forge/res-base/MARCA.json", "{ isto não é json");
        let erro = preparar_base(&pastas, &res_base).unwrap_err();
        assert!(erro.to_string().contains("MARCA.json"), "{erro}");

        t.arquivo("instalado/forge/res-base/MARCA.json", &marca_json("0.2.6"));
        fs::remove_dir_all(res_base.join("cardsfolder")).unwrap();
        assert!(preparar_base(&pastas, &res_base).is_err());
        assert_eq!(ler_atual(&pastas), None);
        assert!(!pastas.ambiente("0.2.6-abc1234").exists());

        // Pasta que não existe.
        assert!(preparar_base(&pastas, &t.0.join("nao-existe")).is_err());
    }

    #[test]
    fn atual_corrompido_ou_fora_de_ambientes_e_ignorado() {
        let t = Temp::nova("atual");
        let pastas = PastasForge::em(&t.0.join("local"));
        assert_eq!(assets_do_atual(&pastas), None, "sem atual.json");

        // Um forge-gui de verdade ao lado: o atual não pode sair de ambientes/.
        t.arquivo("local/mtgpro/forge/forge-gui/res/cardsfolder/a/abc.txt", "Name:ABC");
        t.arquivo("local/mtgpro/forge/forge-gui/forge.profile.properties", "userDir=x\ncacheDir=y\n");
        t.arquivo("local/mtgpro/forge/forge-gui/MARCA.json", &marca_json("0.2.6"));
        for ruim in [
            "{ quebrado",
            r#"{"v":1,"ambiente":"../forge-gui","anterior":null}"#,
            r#"{"v":1,"ambiente":"..\\forge-gui","anterior":null}"#,
            r#"{"v":2,"ambiente":"0.2.6-abc1234","anterior":null}"#,
            r#"{"v":1,"ambiente":"","anterior":null}"#,
        ] {
            fs::write(pastas.atual_json(), ruim).unwrap();
            assert_eq!(ler_atual(&pastas), None, "{ruim}");
            assert_eq!(assets_do_atual(&pastas), None, "{ruim}");
        }

        // Válido, mas o ambiente não existe (ou está sem perfil): nada.
        let atual = Atual { v: 1, ambiente: "0.2.6-abc1234".to_string(), anterior: None };
        gravar_atual(&pastas, &atual).unwrap();
        assert_eq!(ler_atual(&pastas), Some(atual));
        assert_eq!(assets_do_atual(&pastas), None);
        t.arquivo("local/mtgpro/forge/ambientes/0.2.6-abc1234/res/cardsfolder/a.txt", "");
        t.arquivo("local/mtgpro/forge/ambientes/0.2.6-abc1234/MARCA.json", &marca_json("0.2.6"));
        assert_eq!(assets_do_atual(&pastas), None, "sem forge.profile.properties");
        t.arquivo("local/mtgpro/forge/ambientes/0.2.6-abc1234/forge.profile.properties", "");
        assert_eq!(assets_do_atual(&pastas), Some(pastas.ambiente("0.2.6-abc1234")));
    }

    #[test]
    fn gravar_atual_troca_o_arquivo_inteiro_sem_sobrar_temporario() {
        let t = Temp::nova("gravar");
        let pastas = PastasForge::em(&t.0.join("local"));
        let a = Atual { v: 1, ambiente: "0.2.6-abc1234".to_string(), anterior: None };
        gravar_atual(&pastas, &a).unwrap();
        let b = Atual { v: 1, ambiente: "0.2.7-abc1234".to_string(), anterior: Some(a.ambiente.clone()) };
        gravar_atual(&pastas, &b).unwrap();
        assert_eq!(ler_atual(&pastas), Some(b));
        assert_eq!(arquivos_em(pastas.raiz()), ["atual.json"]);
        let texto = fs::read_to_string(pastas.atual_json()).unwrap();
        assert!(texto.contains(r#""anterior":"0.2.6-abc1234""#), "{texto}");
    }
}
