//! Diferença com o Forge oficial (`Card-Forge/forge` no GitHub): os scripts
//! novos de carta, edição e token que a base do instalador não tem.
//!
//! - Desce a árvore do git por hash, sem a árvore recursiva (corta em 7 MB)
//!   nem o compare (corta em 300 arquivos): ramo → raiz → `forge-gui` →
//!   `res` → `cardsfolder`, `editions`, `tokenscripts` → `cardsfolder/<a-z>`.
//!   Subárvore com o mesmo hash do `res-manifest.json` da base não é aberta.
//!   No pior caso são 33 chamadas, contra 60 por hora por IP sem login.
//! - O ramo vai com `If-None-Match`; no 304 valem o commit e a árvore que
//!   vieram junto com aquele ETag ([`EstadoGithub`]).
//! - Limite (403, 429 ou `x-ratelimit-remaining: 0`): para em silêncio e
//!   guarda até quando esperar em `atualizacao.json`; nenhuma chamada até lá.
//! - Baixa pelo raw, que não conta no limite da API, no commit lido (não no
//!   ramo, que pode andar no meio), e confere o SHA-1 do blob do git
//!   (`blob <tamanho>\0<conteúdo>`) contra o da árvore.
//! - Lista branca ([`caminho_permitido`]): só `.txt` direto em
//!   `cardsfolder/<a-z>/`, `editions/` e `tokenscripts/`, com nome sem `..`,
//!   separador ou nome reservado do Windows, e só os que a base não tem.
//!   Arquivo que a base já tem nunca é trocado.
//! - Endereço trocável por [`ENV_FORGE_UPSTREAM`] (o GitHub falso do teste).
//!
//! Bloqueante (`ureq` + disco): quem chama roda fora do executor async.
use std::collections::{BTreeMap, HashSet};
use std::fmt::Write as _;
use std::fs;
use std::io::{self, Write as _};
use std::path::Path;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use sha1::{Digest, Sha1};

use super::ambiente::{gravar_e_trocar, sufixo_unico, PastasForge, VERSAO_DO_FORMATO};
use crate::fontes::rede::ler_com_teto;

/// Base de um GitHub falso: a API fica em `<base>/api` e o raw em
/// `<base>/raw`. Só `https://` ou `http://` na própria máquina.
pub const ENV_FORGE_UPSTREAM: &str = "MTG_FORGE_UPSTREAM";
/// O manifesto da base: `{v:1, commit, blobs:{caminho:sha1}, subarvores:{caminho:sha1}}`,
/// com caminhos relativos a `res` e a própria `res` na chave `"."`.
pub const ARQUIVO_MANIFESTO: &str = "res-manifest.json";
/// Mais scripts novos que isto numa checagem quer dizer manifesto errado (a
/// base inteira tem ~35 mil): melhor não baixar nada. Um set grande traz
/// ~400 cartas.
pub const MAXIMO_ARQUIVOS_NOVOS: usize = 3_000;
/// Uma checagem por dia: a descida custa até 33 das 60 chamadas por hora.
pub const INTERVALO_ENTRE_CHECAGENS: u64 = 24 * 3_600;

const API_OFICIAL: &str = "https://api.github.com/repos/Card-Forge/forge";
const RAW_OFICIAL: &str = "https://raw.githubusercontent.com/Card-Forge/forge";
const RAMO: &str = "master";
/// Onde fica `res` no repositório do Forge.
const CAMINHO_DO_RES: [&str; 2] = ["forge-gui", "res"];
const CHAVE_DO_RES: &str = ".";
const PASTA_CARTAS: &str = "cardsfolder";
/// Pastas de `res` com scripts direto nelas.
const PASTAS_DIRETAS: [&str; 2] = ["editions", "tokenscripts"];

const USER_AGENT: &str = "MTGPRO";
const TIMEOUT: Duration = Duration::from_secs(30);
const MIB: u64 = 1024 * 1024;
/// Resposta do ramo. Medido em 04/12/2026: 5,2 KB.
const TETO_RAMO: u64 = MIB;
/// Uma árvore. A maior é `cardsfolder/s`: 4.495 entradas de ~240 bytes,
/// ~1,1 MB. 8 MiB é ~7x.
const TETO_ARVORE: u64 = 8 * MIB;
/// Um script. O maior é `editions/The List.txt`, 226 KB. 4 MiB é ~18x.
const TETO_SCRIPT: u64 = 4 * MIB;
/// O maior nome de script medido tem 67 caracteres.
const NOME_MAXIMO: usize = 150;
const TAMANHO_SHA: usize = 40;
/// Espera quando o GitHub recusa sem dizer até quando.
const ESPERA_SEM_RESET: u64 = 3_600;
const ESPERA_MINIMA: u64 = 60;
/// Um reset absurdo (relógio errado) não trava a checagem por mais que isto.
const ESPERA_MAXIMA: u64 = 24 * 3_600;

/// Nomes de dispositivo do Windows: `con.txt` abre o console, não um arquivo.
const RESERVADOS_DO_WINDOWS: [&str; 22] = [
    "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8", "COM9", "LPT1",
    "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
];

// ---------------------------------------------------------------------------
// Manifesto da base e atualizacao.json
// ---------------------------------------------------------------------------

/// O `res-manifest.json` da base do instalador, tirado do `git ls-tree` no
/// commit do Forge em que ela foi gerada.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Manifesto {
    pub v: u32,
    /// Commit do Forge da base (o `forgeCodigo` da marca).
    pub commit: String,
    /// `cardsfolder/a/abc.txt` → SHA-1 do blob.
    #[serde(default)]
    pub blobs: BTreeMap<String, String>,
    /// `.` (a própria `res`), `cardsfolder`, `cardsfolder/a`…, `editions`,
    /// `tokenscripts` → SHA-1 da árvore.
    #[serde(default)]
    pub subarvores: BTreeMap<String, String>,
}

#[derive(Debug, thiserror::Error)]
#[error("manifesto da base inválido em {caminho}: {motivo}")]
pub struct ManifestoInvalido {
    pub caminho: String,
    pub motivo: String,
}

impl Manifesto {
    /// Lê e confere o formato. Tolera o BOM que editor do Windows põe.
    pub fn ler(caminho: &Path) -> Result<Manifesto, ManifestoInvalido> {
        let invalido = |motivo: String| ManifestoInvalido { caminho: caminho.display().to_string(), motivo };
        let texto = fs::read_to_string(caminho).map_err(|err| invalido(err.to_string()))?;
        let manifesto: Manifesto =
            serde_json::from_str(texto.trim_start_matches('\u{feff}')).map_err(|err| invalido(err.to_string()))?;
        if manifesto.v != VERSAO_DO_FORMATO {
            return Err(invalido(format!("formato v{} desconhecido", manifesto.v)));
        }
        if !sha_valido(&manifesto.commit) {
            return Err(invalido("commit não é um SHA-1".to_string()));
        }
        Ok(manifesto)
    }

    fn mesma_subarvore(&self, chave: &str, sha: &str) -> bool {
        self.subarvores.get(chave).is_some_and(|da_base| da_base.eq_ignore_ascii_case(sha))
    }
}

/// O estado do GitHub em `atualizacao.json`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EstadoGithub {
    /// Unix (s) da última checagem que foi até o fim.
    #[serde(default)]
    pub ultima_checagem: Option<u64>,
    /// ETag da resposta do ramo, e o commit e a árvore raiz que vieram com ela.
    #[serde(default)]
    pub etag: Option<String>,
    #[serde(default)]
    pub commit: Option<String>,
    #[serde(default)]
    pub arvore: Option<String>,
    /// Unix (s) até quando o GitHub mandou esperar.
    #[serde(default)]
    pub limite_ate: Option<u64>,
    /// A versão do app (`appVersao` do `MARCA.json` da base) que fez a
    /// `ultimaChecagem`. Ausente nos `atualizacao.json` de antes do campo.
    #[serde(default)]
    pub app_versao: Option<String>,
}

impl EstadoGithub {
    /// Fora do limite e com [`INTERVALO_ENTRE_CHECAGENS`] desde a última.
    pub fn checagem_devida(&self, agora: u64) -> bool {
        if self.limitado(agora) {
            return false;
        }
        match self.ultima_checagem {
            None => true,
            // Relógio que voltou para trás não prende a checagem no futuro.
            Some(ultima) if ultima > agora => true,
            Some(ultima) => agora - ultima >= INTERVALO_ENTRE_CHECAGENS,
        }
    }

    /// [`checagem_devida`](Self::checagem_devida) para o app `app_versao`.
    /// Outra versão (ou nenhuma, de antes do campo) checa já, sem esperar
    /// as 24 h: o Forge da versão nova pode ler scripts que o da velha não
    /// lia. Só o limite do GitHub segura.
    pub fn checagem_devida_para(&self, app_versao: &str, agora: u64) -> bool {
        if self.app_versao.as_deref() == Some(app_versao) {
            self.checagem_devida(agora)
        } else {
            !self.limitado(agora)
        }
    }

    /// O GitHub mandou esperar e o prazo ainda não passou.
    fn limitado(&self, agora: u64) -> bool {
        self.limite_ate.is_some_and(|ate| ate > agora)
    }
}

/// O `atualizacao.json`: `{v:1, github:{...}, ...}`. O que não é do GitHub
/// (os sets vistos do Scryfall) passa intacto em `outros`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Atualizacao {
    pub v: u32,
    #[serde(default)]
    pub github: EstadoGithub,
    #[serde(flatten)]
    pub outros: serde_json::Map<String, serde_json::Value>,
}

impl Default for Atualizacao {
    fn default() -> Self {
        Atualizacao { v: VERSAO_DO_FORMATO, github: EstadoGithub::default(), outros: serde_json::Map::new() }
    }
}

impl Atualizacao {
    /// Ausente, ilegível ou de outro formato conta como nunca checado: o
    /// pior que acontece é uma checagem a mais.
    pub fn ler(pastas: &PastasForge) -> Atualizacao {
        let caminho = pastas.atualizacao_json();
        let Ok(texto) = fs::read_to_string(&caminho) else {
            return Atualizacao::default();
        };
        match serde_json::from_str::<Atualizacao>(texto.trim_start_matches('\u{feff}')) {
            Ok(atualizacao) if atualizacao.v == VERSAO_DO_FORMATO => atualizacao,
            Ok(atualizacao) => {
                let v = atualizacao.v;
                tracing::warn!(v, path = %caminho.display(), "atualizacao.json de outro formato: ignorado");
                Atualizacao::default()
            }
            Err(err) => {
                tracing::warn!(%err, path = %caminho.display(), "atualizacao.json ilegível: ignorado");
                Atualizacao::default()
            }
        }
    }

    /// Grava num temporário e troca pelo `rename`, como o `atual.json`.
    pub fn gravar(&self, pastas: &PastasForge) -> io::Result<()> {
        let texto = serde_json::to_vec_pretty(self).map_err(io::Error::other)?;
        fs::create_dir_all(pastas.raiz())?;
        let temporario = pastas.raiz().join(format!("atualizacao.json.{}.tmp", sufixo_unico()));
        let gravado = gravar_e_trocar(&temporario, &pastas.atualizacao_json(), &texto);
        if gravado.is_err() {
            let _ = fs::remove_file(&temporario);
        }
        gravado
    }
}

// ---------------------------------------------------------------------------
// Resultado
// ---------------------------------------------------------------------------

/// Script novo no Forge oficial, relativo a `res` (`cardsfolder/a/abc.txt`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArquivoNovo {
    pub caminho: String,
    /// SHA-1 do blob na árvore.
    pub sha: String,
    pub tamanho: u64,
}

/// O que ficou de fora, e por quê.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Recusa {
    pub caminho: String,
    pub motivo: String,
}

/// Os scripts que o Forge oficial tem no `commit` e a base não.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Diferenca {
    pub commit: String,
    /// Em ordem de caminho.
    pub arquivos: Vec<ArquivoNovo>,
    pub recusados: Vec<Recusa>,
}

/// Como terminou uma checagem. Só [`Checagem::Novos`] pede ação; nas
/// outras nada muda e nada aparece para o usuário.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Checagem {
    /// Nada novo desde a base ou desde o que já foi aplicado.
    SemNovidade,
    Novos(Diferenca),
    /// Limite do GitHub: só tentar de novo depois de `ate` (unix, s).
    Adiada { ate: u64 },
    /// Sem rede, timeout, erro do servidor ou resposta fora do esperado.
    Indisponivel(String),
}

/// O que [`Upstream::baixar`] gravou e o que recusou.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Baixados {
    pub gravados: Vec<String>,
    pub recusados: Vec<Recusa>,
}

// ---------------------------------------------------------------------------
// Upstream
// ---------------------------------------------------------------------------

/// O Forge oficial, ou o que [`ENV_FORGE_UPSTREAM`] mandar.
pub struct Upstream {
    api: String,
    raw: String,
    agente: ureq::Agent,
}

impl Upstream {
    pub fn oficial() -> Upstream {
        Upstream::novo(API_OFICIAL.to_string(), RAW_OFICIAL.to_string(), true)
    }

    /// Um GitHub falso em `base` (API em `<base>/api`, raw em `<base>/raw`).
    /// `None` fora de `https://` ou de `http://` na própria máquina.
    pub fn em(base: &str) -> Option<Upstream> {
        let base = base.trim().trim_end_matches('/');
        let https = base.strip_prefix("https://").and_then(host_de).is_some();
        let local = base
            .strip_prefix("http://")
            .and_then(host_de)
            .is_some_and(|host| matches!(host, "127.0.0.1" | "localhost" | "[::1]"));
        (https || local).then(|| Upstream::novo(format!("{base}/api"), format!("{base}/raw"), https))
    }

    /// [`ENV_FORGE_UPSTREAM`], se definida, senão o oficial. `None` (e nada
    /// de checagem) se a variável estiver errada: cair no oficial em
    /// silêncio esconderia o erro de quem testa.
    pub fn do_processo() -> Option<Upstream> {
        match std::env::var(ENV_FORGE_UPSTREAM) {
            Ok(base) if !base.trim().is_empty() => {
                let upstream = Upstream::em(&base);
                if upstream.is_none() {
                    tracing::warn!(%base, "MTG_FORGE_UPSTREAM recusada: só https ou http na própria máquina");
                }
                upstream
            }
            _ => Some(Upstream::oficial()),
        }
    }

    fn novo(api: String, raw: String, so_https: bool) -> Upstream {
        let config = ureq::Agent::config_builder()
            .timeout_global(Some(TIMEOUT))
            .https_only(so_https)
            // 0 = não segue redirecionamento: nenhuma resposta leva a outro host.
            .max_redirects(0)
            // 304, 403, 404 e 429 são tratados aqui.
            .http_status_as_error(false)
            .user_agent(USER_AGENT)
            .build();
        Upstream { api, raw, agente: config.into() }
    }

    /// Compara o Forge oficial com a base do `manifesto`.
    ///
    /// `ja_aplicado` é o commit cujos scripts já estão no ambiente ativo (o
    /// `scriptsAte` da marca): se o oficial ainda está nele, não há o que
    /// descer. `estado` sai atualizado (ETag, limite, última checagem) para
    /// quem chama gravar em `atualizacao.json`. `agora` em unix (s).
    pub fn checar(
        &self,
        manifesto: &Manifesto,
        ja_aplicado: Option<&str>,
        estado: &mut EstadoGithub,
        agora: u64,
    ) -> Checagem {
        if let Some(ate) = estado.limite_ate.filter(|ate| *ate > agora) {
            return Checagem::Adiada { ate };
        }
        let mut sessao = Sessao { upstream: self, agora, esgotado_ate: None, chamadas: 0 };
        let resultado = descer(&mut sessao, manifesto, ja_aplicado, estado);
        let chamadas = sessao.chamadas;
        match resultado {
            Ok(checagem) => {
                estado.limite_ate = None;
                estado.ultima_checagem = Some(agora);
                match &checagem {
                    Checagem::Novos(d) => tracing::info!(
                        commit = %d.commit,
                        chamadas,
                        novos = d.arquivos.len(),
                        recusados = d.recusados.len(),
                        "scripts novos no Forge oficial"
                    ),
                    _ => tracing::info!(chamadas, "Forge oficial sem scripts novos"),
                }
                checagem
            }
            Err(Interrupcao::Limite(ate)) => {
                estado.limite_ate = Some(ate);
                tracing::info!(ate, chamadas, "limite do GitHub: checagem adiada");
                Checagem::Adiada { ate }
            }
            Err(Interrupcao::Indisponivel(motivo)) => {
                tracing::info!(%motivo, chamadas, "Forge oficial indisponível: nada muda");
                Checagem::Indisponivel(motivo)
            }
        }
    }

    /// Baixa os scripts da `diferenca` para `destino` (a `res` em montagem),
    /// cada um no caminho relativo dele, e grava só os que conferem com o
    /// SHA-1 da árvore. Caminho fora da lista branca, arquivo que já existe
    /// em `destino`, 404 e SHA-1 divergente viram [`Recusa`]. Sem rede, erro
    /// do servidor ou falha de disco interrompem tudo (`Err`): o lote pela
    /// metade não serve.
    pub fn baixar(&self, diferenca: &Diferenca, destino: &Path) -> Result<Baixados, String> {
        if !sha_valido(&diferenca.commit) {
            return Err(format!("commit inválido: {:?}", diferenca.commit));
        }
        let mut baixados = Baixados::default();
        for arquivo in &diferenca.arquivos {
            let mut recusar = |motivo: String| {
                tracing::warn!(caminho = %arquivo.caminho, %motivo, "script do Forge oficial recusado");
                baixados.recusados.push(Recusa { caminho: arquivo.caminho.clone(), motivo });
            };
            if let Err(motivo) = caminho_permitido(&arquivo.caminho) {
                recusar(motivo.to_string());
                continue;
            }
            if !sha_valido(&arquivo.sha) {
                recusar("SHA-1 da árvore inválido".to_string());
                continue;
            }
            // Pedaço a pedaço: com `destino` em `\\?\`, o Windows não troca
            // `/` por `\` e o arquivo não abriria.
            let alvo = destino.join(&arquivo.caminho);
            if fs::symlink_metadata(&alvo).is_ok() {
                recusar("já existe no destino: arquivo existente nunca é trocado".to_string());
                continue;
            }
            let url = format!(
                "{}/{}/{}/{}",
                self.raw,
                diferenca.commit,
                CAMINHO_DO_RES.join("/"),
                codificar_caminho(&arquivo.caminho)
            );
            let Some(corpo) = self.baixar_do_raw(&url)? else {
                recusar("não existe no commit (404)".to_string());
                continue;
            };
            if !sha_do_blob(&corpo).eq_ignore_ascii_case(&arquivo.sha) {
                recusar("SHA-1 do conteúdo diferente do da árvore".to_string());
                continue;
            }
            gravar_novo(&alvo, &corpo).map_err(|err| format!("gravar {}: {err}", alvo.display()))?;
            baixados.gravados.push(arquivo.caminho.clone());
        }
        Ok(baixados)
    }

    /// `Ok(None)` no 404.
    fn baixar_do_raw(&self, url: &str) -> Result<Option<Vec<u8>>, String> {
        let mut resposta =
            self.agente.get(url).call().map_err(|err| format!("raw do GitHub não respondeu ({err})"))?;
        match resposta.status().as_u16() {
            200 => {
                let leitor = resposta.body_mut().with_config().limit(TETO_SCRIPT).reader();
                ler_com_teto(leitor, TETO_SCRIPT).map(Some)
            }
            404 => Ok(None),
            status => Err(format!("raw do GitHub respondeu HTTP {status}")),
        }
    }
}

/// O host de `resto` (o que vem depois de `esquema://`), sem a porta. `None`
/// se vazio ou com `@` (usuário na URL esconde o host de verdade).
pub(super) fn host_de(resto: &str) -> Option<&str> {
    let autoridade = resto.split(['/', '?', '#']).next().unwrap_or_default();
    if autoridade.is_empty() || autoridade.contains('@') {
        return None;
    }
    let host = if autoridade.starts_with('[') {
        autoridade.split_inclusive(']').next().unwrap_or_default()
    } else {
        autoridade.split(':').next().unwrap_or_default()
    };
    (!host.is_empty()).then_some(host)
}

fn gravar_novo(alvo: &Path, conteudo: &[u8]) -> io::Result<()> {
    if let Some(pasta) = alvo.parent() {
        fs::create_dir_all(pasta)?;
    }
    // `create_new`: se alguém criou o arquivo depois da conferência, falha
    // em vez de trocar.
    let mut arquivo = fs::OpenOptions::new().write(true).create_new(true).open(alvo)?;
    arquivo.write_all(conteudo)
}

// ---------------------------------------------------------------------------
// Descida pela árvore
// ---------------------------------------------------------------------------

enum Interrupcao {
    Limite(u64),
    Indisponivel(String),
}

enum RespostaApi {
    Corpo { corpo: Vec<u8>, etag: Option<String> },
    NaoModificado,
}

#[derive(Deserialize)]
struct RamoGit {
    commit: CommitDoRamo,
}

#[derive(Deserialize)]
struct CommitDoRamo {
    sha: String,
    commit: DadosDoCommit,
}

#[derive(Deserialize)]
struct DadosDoCommit {
    tree: Referencia,
}

#[derive(Deserialize)]
struct Referencia {
    sha: String,
}

#[derive(Deserialize)]
struct ArvoreGit {
    #[serde(default)]
    truncated: bool,
    tree: Vec<EntradaGit>,
}

#[derive(Deserialize)]
struct EntradaGit {
    path: String,
    mode: String,
    #[serde(rename = "type")]
    tipo: String,
    sha: String,
    #[serde(default)]
    size: Option<u64>,
}

impl ArvoreGit {
    fn pasta(&self, nome: &str) -> Option<&str> {
        self.tree.iter().find(|e| e.tipo == "tree" && e.path == nome).map(|e| e.sha.as_str())
    }

    fn pasta_obrigatoria(&self, nome: &str) -> Result<&str, Interrupcao> {
        self.pasta(nome).ok_or_else(|| {
            Interrupcao::Indisponivel(format!("a árvore do Forge oficial não tem {nome}: estrutura mudou"))
        })
    }
}

/// Uma checagem: conta as chamadas e lembra do `x-ratelimit-remaining`.
struct Sessao<'a> {
    upstream: &'a Upstream,
    agora: u64,
    /// A última resposta disse que não sobrou chamada: a próxima seria 403.
    esgotado_ate: Option<u64>,
    chamadas: u32,
}

impl Sessao<'_> {
    fn api(&mut self, caminho: &str, if_none_match: Option<&str>, teto: u64) -> Result<RespostaApi, Interrupcao> {
        if let Some(ate) = self.esgotado_ate {
            return Err(Interrupcao::Limite(ate));
        }
        let url = format!("{}/{caminho}", self.upstream.api);
        let mut pedido = self
            .upstream
            .agente
            .get(&url)
            .header("Accept", "application/vnd.github+json")
            .header("X-GitHub-Api-Version", "2022-11-28");
        if let Some(etag) = if_none_match {
            pedido = pedido.header("If-None-Match", etag);
        }
        self.chamadas = self.chamadas.saturating_add(1);
        let mut resposta =
            pedido.call().map_err(|err| Interrupcao::Indisponivel(format!("GitHub não respondeu ({err})")))?;

        let cabecalho = |nome: &str| resposta.headers().get(nome).and_then(|v| v.to_str().ok()).map(str::trim);
        let numero = |nome: &str| cabecalho(nome).and_then(|v| v.parse::<u64>().ok());
        let status = resposta.status().as_u16();
        let fim = fim_da_espera(numero("retry-after"), numero("x-ratelimit-reset"), self.agora);
        if status == 403 || status == 429 {
            return Err(Interrupcao::Limite(fim));
        }
        if numero("x-ratelimit-remaining") == Some(0) {
            self.esgotado_ate = Some(fim);
        }
        let etag = cabecalho("etag").map(str::to_string);
        match status {
            304 => Ok(RespostaApi::NaoModificado),
            200 => {
                let leitor = resposta.body_mut().with_config().limit(teto).reader();
                let corpo = ler_com_teto(leitor, teto).map_err(Interrupcao::Indisponivel)?;
                Ok(RespostaApi::Corpo { corpo, etag })
            }
            outro => Err(Interrupcao::Indisponivel(format!("GitHub respondeu HTTP {outro} em {caminho}"))),
        }
    }

    /// Commit e árvore raiz do ramo. O ETag só vai junto com o commit e a
    /// árvore que vieram com ele: no 304 são eles que valem.
    fn ramo(&mut self, estado: &mut EstadoGithub) -> Result<(String, String), Interrupcao> {
        let guardado = match (&estado.etag, &estado.commit, &estado.arvore) {
            (Some(etag), Some(commit), Some(arvore)) if sha_valido(commit) && sha_valido(arvore) => {
                Some((etag.clone(), commit.clone(), arvore.clone()))
            }
            _ => None,
        };
        let resposta = self.api(&format!("branches/{RAMO}"), guardado.as_ref().map(|g| g.0.as_str()), TETO_RAMO)?;
        let (corpo, etag) = match resposta {
            RespostaApi::NaoModificado => {
                return guardado
                    .map(|(_, commit, arvore)| (commit, arvore))
                    .ok_or_else(|| Interrupcao::Indisponivel("304 sem ETag enviado".to_string()));
            }
            RespostaApi::Corpo { corpo, etag } => (corpo, etag),
        };
        let ramo: RamoGit = serde_json::from_slice(&corpo)
            .map_err(|err| Interrupcao::Indisponivel(format!("ramo do GitHub ilegível: {err}")))?;
        let commit = ramo.commit.sha.to_ascii_lowercase();
        let arvore = ramo.commit.commit.tree.sha.to_ascii_lowercase();
        if !sha_valido(&commit) || !sha_valido(&arvore) {
            return Err(Interrupcao::Indisponivel("ramo do GitHub sem commit ou árvore".to_string()));
        }
        estado.etag = etag;
        estado.commit = Some(commit.clone());
        estado.arvore = Some(arvore.clone());
        Ok((commit, arvore))
    }

    fn arvore(&mut self, sha: &str) -> Result<ArvoreGit, Interrupcao> {
        // O hash vem da resposta anterior e vira URL: só hexadecimal.
        if !sha_valido(sha) {
            return Err(Interrupcao::Indisponivel(format!("hash de árvore inválido: {sha:?}")));
        }
        let corpo = match self.api(&format!("git/trees/{sha}"), None, TETO_ARVORE)? {
            RespostaApi::Corpo { corpo, .. } => corpo,
            RespostaApi::NaoModificado => {
                return Err(Interrupcao::Indisponivel("304 numa árvore pedida sem ETag".to_string()))
            }
        };
        let arvore: ArvoreGit = serde_json::from_slice(&corpo)
            .map_err(|err| Interrupcao::Indisponivel(format!("árvore {sha} ilegível: {err}")))?;
        if arvore.truncated {
            return Err(Interrupcao::Indisponivel(format!("árvore {sha} veio truncada")));
        }
        Ok(arvore)
    }
}

/// Até quando esperar: o `retry-after` (s), senão o `x-ratelimit-reset`
/// (unix), senão [`ESPERA_SEM_RESET`]; sempre entre [`ESPERA_MINIMA`] e
/// [`ESPERA_MAXIMA`] a partir de `agora`. Saturar é o certo aqui: é um teto
/// de horário, e o `clamp` põe de volta na faixa.
fn fim_da_espera(retry_after: Option<u64>, reset: Option<u64>, agora: u64) -> u64 {
    let ate = retry_after
        .map(|segundos| agora.saturating_add(segundos))
        .or(reset)
        .unwrap_or_else(|| agora.saturating_add(ESPERA_SEM_RESET));
    // `saturating_add` é monótona e ESPERA_MINIMA < ESPERA_MAXIMA: o mínimo
    // nunca passa do máximo, que é a condição de pânico do `clamp`.
    ate.clamp(agora.saturating_add(ESPERA_MINIMA), agora.saturating_add(ESPERA_MAXIMA))
}

fn descer(
    sessao: &mut Sessao<'_>,
    manifesto: &Manifesto,
    ja_aplicado: Option<&str>,
    estado: &mut EstadoGithub,
) -> Result<Checagem, Interrupcao> {
    let (commit, raiz) = sessao.ramo(estado)?;
    let ja_tem = |outro: &str| outro.trim().eq_ignore_ascii_case(&commit);
    if ja_tem(&manifesto.commit) || ja_aplicado.is_some_and(ja_tem) {
        return Ok(Checagem::SemNovidade);
    }

    let mut sha = raiz;
    for nome in CAMINHO_DO_RES {
        sha = sessao.arvore(&sha)?.pasta_obrigatoria(nome)?.to_string();
    }
    if manifesto.mesma_subarvore(CHAVE_DO_RES, &sha) {
        return Ok(Checagem::SemNovidade);
    }
    let res = sessao.arvore(&sha)?;

    let mut coletor = Coletor::novo(manifesto);
    let cartas = res.pasta_obrigatoria(PASTA_CARTAS)?;
    if !manifesto.mesma_subarvore(PASTA_CARTAS, cartas) {
        let cardsfolder = sessao.arvore(cartas)?;
        for letra in 'a'..='z' {
            let chave = format!("{PASTA_CARTAS}/{letra}");
            // Letra que sumiu do oficial não traz nada novo.
            let Some(sha) = cardsfolder.pasta(&letra.to_string()) else { continue };
            if !manifesto.mesma_subarvore(&chave, sha) {
                coletor.juntar(&chave, &sessao.arvore(sha)?)?;
            }
        }
    }
    for pasta in PASTAS_DIRETAS {
        let sha = res.pasta_obrigatoria(pasta)?;
        if !manifesto.mesma_subarvore(pasta, sha) {
            coletor.juntar(pasta, &sessao.arvore(sha)?)?;
        }
    }
    Ok(coletor.resultado(commit))
}

/// Junta os scripts novos das árvores abertas.
struct Coletor<'m> {
    manifesto: &'m Manifesto,
    /// Os caminhos da base em minúsculas: no Windows `Abc.txt` é `abc.txt`.
    da_base: HashSet<String>,
    /// Os novos já aceitos, em minúsculas.
    vistos: HashSet<String>,
    arquivos: Vec<ArquivoNovo>,
    recusados: Vec<Recusa>,
}

impl<'m> Coletor<'m> {
    fn novo(manifesto: &'m Manifesto) -> Coletor<'m> {
        Coletor {
            manifesto,
            da_base: manifesto.blobs.keys().map(|c| c.to_lowercase()).collect(),
            vistos: HashSet::new(),
            arquivos: Vec::new(),
            recusados: Vec::new(),
        }
    }

    fn juntar(&mut self, pasta: &str, arvore: &ArvoreGit) -> Result<(), Interrupcao> {
        for entrada in &arvore.tree {
            // Subpasta abaixo das da lista branca não é lida pelo Forge como
            // carta nova nossa; nem é aberta.
            if entrada.tipo == "tree" {
                continue;
            }
            let caminho = format!("{pasta}/{}", entrada.path);
            // O que a base já tem não é novo, mesmo que o oficial tenha
            // mudado o conteúdo: correção de carta antiga só vem no updater.
            if self.manifesto.blobs.contains_key(&caminho) {
                continue;
            }
            if let Err(motivo) = self.conferir(&caminho, entrada) {
                tracing::warn!(%caminho, %motivo, "script do Forge oficial recusado");
                self.recusados.push(Recusa { caminho, motivo });
                continue;
            }
            self.vistos.insert(caminho.to_lowercase());
            self.arquivos.push(ArquivoNovo {
                caminho,
                sha: entrada.sha.to_ascii_lowercase(),
                tamanho: entrada.size.unwrap_or_default(),
            });
            if self.arquivos.len() > MAXIMO_ARQUIVOS_NOVOS {
                return Err(Interrupcao::Indisponivel(format!(
                    "mais de {MAXIMO_ARQUIVOS_NOVOS} scripts novos: o manifesto da base não confere"
                )));
            }
        }
        Ok(())
    }

    /// `Ok` para arquivo comum, permitido e que não briga com a base nem com
    /// outro novo no Windows.
    fn conferir(&self, caminho: &str, entrada: &EntradaGit) -> Result<(), String> {
        if entrada.tipo != "blob" || !matches!(entrada.mode.as_str(), "100644" | "100755") {
            return Err(format!("não é arquivo comum (tipo {}, modo {})", entrada.tipo, entrada.mode));
        }
        caminho_permitido(caminho).map_err(str::to_string)?;
        if !sha_valido(&entrada.sha) {
            return Err("SHA-1 da árvore inválido".to_string());
        }
        if entrada.size.is_some_and(|tamanho| tamanho > TETO_SCRIPT) {
            return Err(format!("maior que {TETO_SCRIPT} bytes"));
        }
        let minusculo = caminho.to_lowercase();
        if self.da_base.contains(&minusculo) {
            return Err("a base já tem um arquivo com este nome (só muda maiúscula)".to_string());
        }
        if self.vistos.contains(&minusculo) {
            return Err("outro script novo já tem este nome (só muda maiúscula)".to_string());
        }
        Ok(())
    }

    fn resultado(mut self, commit: String) -> Checagem {
        if self.arquivos.is_empty() {
            return Checagem::SemNovidade;
        }
        self.arquivos.sort_by(|a, b| a.caminho.cmp(&b.caminho));
        Checagem::Novos(Diferenca { commit, arquivos: self.arquivos, recusados: self.recusados })
    }
}

// ---------------------------------------------------------------------------
// Lista branca, hash e URL
// ---------------------------------------------------------------------------

/// A lista branca: `cardsfolder/<a-z>/<nome>`, `editions/<nome>` ou
/// `tokenscripts/<nome>`, com [`nome_seguro`].
pub fn caminho_permitido(caminho: &str) -> Result<(), &'static str> {
    let partes: Vec<&str> = caminho.split('/').collect();
    let nome = match partes.as_slice() {
        [PASTA_CARTAS, letra, nome] if letra.len() == 1 && letra.bytes().all(|b| b.is_ascii_lowercase()) => nome,
        [pasta, nome] if PASTAS_DIRETAS.contains(pasta) => nome,
        _ => return Err("fora das pastas permitidas (cardsfolder/<a-z>, editions, tokenscripts)"),
    };
    nome_seguro(nome)
}

/// Nome de script que pode virar arquivo no Windows sem surpresa: `.txt`,
/// só os caracteres que os nomes do Forge usam, sem `..`, sem começar por
/// ponto, sem terminar em ponto ou espaço (o Windows apaga) e sem nome de
/// dispositivo.
fn nome_seguro(nome: &str) -> Result<(), &'static str> {
    if nome.is_empty() || nome.len() > NOME_MAXIMO {
        return Err("nome vazio ou longo demais");
    }
    if nome.contains("..") || nome.starts_with('.') {
        return Err("nome com '..' ou começando por ponto");
    }
    let permitido = |c: char| {
        c.is_ascii_alphanumeric() || matches!(c, ' ' | '&' | '\'' | '+' | ',' | '-' | '.' | '_' | '(' | ')' | '!')
    };
    if !nome.chars().all(permitido) {
        return Err("caractere fora dos que os nomes do Forge usam");
    }
    let Some(tronco) = nome.strip_suffix(".txt") else {
        return Err("não é .txt");
    };
    if tronco.is_empty() || tronco.ends_with(['.', ' ']) {
        return Err("nome termina em ponto ou espaço");
    }
    let dispositivo = tronco.split('.').next().unwrap_or_default().trim_end().to_ascii_uppercase();
    if RESERVADOS_DO_WINDOWS.contains(&dispositivo.as_str()) {
        return Err("nome reservado do Windows");
    }
    Ok(())
}

fn sha_valido(sha: &str) -> bool {
    sha.len() == TAMANHO_SHA && sha.bytes().all(|b| b.is_ascii_hexdigit())
}

/// SHA-1 do blob do git (`git hash-object`): `blob <tamanho>\0` + conteúdo.
pub fn sha_do_blob(conteudo: &[u8]) -> String {
    let mut hash = Sha1::new();
    hash.update(format!("blob {}\0", conteudo.len()).as_bytes());
    hash.update(conteudo);
    hash.finalize().iter().fold(String::with_capacity(TAMANHO_SHA), |mut hex, byte| {
        // `write!` numa `String` não falha.
        let _ = write!(hex, "{byte:02x}");
        hex
    })
}

/// Cada pedaço do caminho em percent-encoding (espaço, vírgula, `&` e `+`
/// aparecem em nome de edição), mantendo as `/`.
fn codificar_caminho(caminho: &str) -> String {
    let mut saida = String::with_capacity(caminho.len());
    for byte in caminho.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_' | b'~' | b'/') {
            saida.push(char::from(byte));
        } else {
            // `write!` numa `String` não falha.
            let _ = write!(saida, "%{byte:02X}");
        }
    }
    saida
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sha_do_blob_bate_com_o_git_hash_object() {
        // `git hash-object` de um arquivo vazio e de "hello\n".
        assert_eq!(sha_do_blob(b""), "e69de29bb2d1d6434b8b29ae775ad8c2e48c5391");
        assert_eq!(sha_do_blob(b"hello\n"), "ce013625030ba8dba906f756967f9e9ca394464a");
    }

    #[test]
    fn lista_branca_de_caminhos() {
        for ok in [
            "cardsfolder/a/aether_vial.txt",
            "cardsfolder/z/zur_the_enchanter.txt",
            "editions/Duel Decks Anthology, Elves vs. Goblins.txt",
            "editions/15th Anniversary Cards.txt",
            "tokenscripts/w_1_1_soldier.txt",
            "editions/Magic + Friends & Co's (Promo)!.txt",
        ] {
            assert_eq!(caminho_permitido(ok), Ok(()), "{ok}");
        }
        for ruim in [
            "",
            "cardsfolder/a/../../x.txt",
            "cardsfolder/../editions/x.txt",
            "cardsfolder/upcoming/x.txt",
            "cardsfolder/A/x.txt",
            "cardsfolder/x.txt",
            "cardsfolder/a/b/x.txt",
            "ai/Default.ai",
            "editions/..",
            "editions/...txt",
            "editions/.oculto.txt",
            "editions/x.png",
            "editions/x.TXT",
            "editions/x .txt",
            "editions/x..txt",
            "editions/con.txt",
            "editions/Nul.txt",
            "editions/com1.algo.txt",
            "editions/a\\b.txt",
            "editions/c:x.txt",
            "editions/ação.txt",
            "/editions/x.txt",
            "editions/x.txt/",
        ] {
            assert!(caminho_permitido(ruim).is_err(), "{ruim:?} devia ser recusado");
        }
        let longo = format!("editions/{}.txt", "a".repeat(NOME_MAXIMO));
        assert!(caminho_permitido(&longo).is_err());
    }

    #[test]
    fn codifica_so_o_que_precisa() {
        assert_eq!(
            codificar_caminho("editions/New Set, Part 2 & Co+1's.txt"),
            "editions/New%20Set%2C%20Part%202%20%26%20Co%2B1%27s.txt"
        );
        assert_eq!(codificar_caminho("cardsfolder/a/aether_vial.txt"), "cardsfolder/a/aether_vial.txt");
    }

    #[test]
    fn espera_fica_entre_um_minuto_e_um_dia() {
        let agora = 1_000_000;
        assert_eq!(fim_da_espera(Some(120), Some(agora + 9_999), agora), agora + 120);
        assert_eq!(fim_da_espera(None, Some(agora + 1_800), agora), agora + 1_800);
        assert_eq!(fim_da_espera(None, None, agora), agora + ESPERA_SEM_RESET);
        assert_eq!(fim_da_espera(None, Some(agora - 5), agora), agora + ESPERA_MINIMA);
        assert_eq!(fim_da_espera(Some(u64::MAX), None, agora), agora + ESPERA_MAXIMA);
        assert_eq!(fim_da_espera(None, None, u64::MAX), u64::MAX);
    }

    #[test]
    fn host_da_base() {
        assert_eq!(host_de("127.0.0.1:8080/x"), Some("127.0.0.1"));
        assert_eq!(host_de("[::1]:80"), Some("[::1]"));
        assert_eq!(host_de("127.0.0.1@exemplo.com"), None);
        assert_eq!(host_de(""), None);
        assert_eq!(host_de("/x"), None);
    }
}
