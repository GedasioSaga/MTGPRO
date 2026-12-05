//! A JVM da ponte do Forge como processo filho: achar, subir, ler e matar.
//!
//! Seção 4.3 do plano (`data/ponte-forge/plano-motor-forge.md`). Uma JVM por
//! partida. O `Drop` de [`ProcessoForge`] mata o filho: nenhum caminho de
//! saída deste módulo — erro, pânico na thread da partida, cliente que fecha
//! a aba — deixa `java.exe` órfão rodando. E se o próprio servidor morrer
//! sem `Drop`, o Job Object de [`prender_ao_processo_atual`] leva a JVM junto.
//!
//! Duas threads por processo, as duas bloqueantes e fora da runtime async:
//! - **stdout**: cada linha vira [`QuadroPonte`] e vai por um canal. Linha que
//!   não desserializa encerra a leitura (contrato quebrado não se tolera).
//! - **stderr**: tudo o que o Forge imprime. Vai para o `tracing` (alvo
//!   `forge`, nível `debug`; o stack trace de thread da ponte que morreu, em
//!   `error`) e as últimas linhas ficam guardadas para a mensagem de erro,
//!   que sem elas diria "caiu" sem dizer por quê.
//!
//! Ler o stdout numa thread à parte, e não direto na thread da partida, é o
//! que permite um prazo: `read` num pipe não tem timeout, `recv_timeout` tem.
use std::collections::{HashMap, VecDeque};
use std::ffi::OsString;
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, ExitStatus, Stdio};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex, OnceLock};
use std::thread;
use std::time::{Duration, Instant};

use super::fio::{InfoReady, QuadroPonte};
use crate::atualiza_cartas::ambiente::{assets_do_atual, PastasForge, ENV_FORGE_BASE_RES};

/// Caminho do executável do Java. Sem ela: o Java do instalador
/// ([`ENV_JAVA_PACOTE`]), `JAVA_HOME`, o `PATH` e, por último, os JDK 17 das
/// pastas de instalação padrão ([`PASTAS_DE_JDK`]).
pub const ENV_JAVA: &str = "MTG_JAVA";
/// O `java` que veio no instalador (`jre/` do app desktop). Quem define é o
/// app, não o usuário: entra logo depois de [`ENV_JAVA`] e, ao contrário
/// dela, não tira os outros candidatos — um `jre` do pacote que não roda não
/// pode esconder o JDK 17 instalado na máquina.
pub const ENV_JAVA_PACOTE: &str = "MTG_JAVA_PACOTE";
/// Menor versão do Java em que o Forge roda.
pub const JAVA_MINIMO: u32 = 17;
/// Onde os instaladores do JDK costumam pôr o Java, dentro de `%ProgramFiles%`.
/// Último recurso: o JDK 17 pode estar instalado sem que nada aponte para ele
/// (um `JAVA_HOME` de sistema num Java 8 é o caso real que motivou isto), e o
/// app instalado não tem PowerShell para alguém definir variável antes.
const PASTAS_DE_JDK: [&str; 2] = ["Java", "Eclipse Adoptium"];
/// Prefixo das pastas de JDK aceitas em [`PASTAS_DE_JDK`].
const PREFIXO_DO_JDK: &str = "jdk-17";
/// Caminho do `forge-ponte.jar`.
pub const ENV_JAR: &str = "MTG_FORGE_JAR";
/// Pasta `forge-gui` do clone do Forge (a que tem `res/cardsfolder`).
pub const ENV_ASSETS: &str = "MTG_FORGE_ASSETS";
/// Raiz do clone do Forge; o `forge-gui` é procurado dentro dela.
pub const ENV_FORGE_DIR: &str = "MTG_FORGE_DIR";

/// Onde o jar costuma estar, relativo à raiz do repositório: o `mvn package`
/// de `tools/forge-ponte` (Fase 1) e o destino que o plano previa (4.1).
const JARS_PADRAO: [&str; 2] =
    ["tools/forge-ponte/target/forge-ponte.jar", "data/forge-ponte/forge-ponte.jar"];

/// Heap da JVM. Fase 0: pico de heap ~175 MB, `-Xmx512m` sem OOM; 768 é o
/// provisório de duelo (`fase0-ponte.md`, "Decisões que a Fase 0 manda").
pub const HEAP_PADRAO_MB: u32 = 768;

/// Todo aviso da própria JVM no stderr, nunca no stdout (o fio). Ver [`ConfigForge::comando`].
const FLAGS_DO_LOG_DA_JVM: [&str; 3] = ["-Xlog:disable", "-Xlog:all=warning:stderr", "-XX:+DisplayVMOutputToStderr"];

/// Prazo do `ready`. Pior caso medido: 14 s com disco frio; 60 s dá 4x.
pub const PRAZO_READY: Duration = Duration::from_secs(60);

/// Quantas linhas do stderr ficam guardadas para diagnóstico.
const CAUDA_GUARDADA: usize = 50;
/// Quantas delas entram na mensagem que vai à tela.
const CAUDA_NA_MENSAGEM: usize = 8;
/// Teto de uma linha do stdout. Um `events` de duelo tem ~30 KB (p95 da
/// Fase 0); 16 MiB é folga de duas ordens de grandeza para a mesa de quatro,
/// e impede que uma JVM descontrolada sem `'\n'` cresça o buffer sem fim.
const MAX_LINHA_BYTES: u64 = 16 * 1024 * 1024;
/// Teto de uma linha do stderr: linha maior é cortada, não é erro.
const MAX_LINHA_STDERR: u64 = 64 * 1024;
/// Começo da linha com que a ponte abre o stack trace de uma thread que
/// morreu (`Falha.MARCA` em `tools/forge-ponte`); as linhas seguintes do
/// bloco começam com TAB. O bloco vai ao log em `error`, e não em `debug`:
/// com o filtro `info` padrão, um crash do Forge chegava sem stack trace.
const MARCA_FALHA: &str = "[ponte] FALHA";
/// Quanto do texto de uma linha quebrada entra na mensagem de erro.
const TRECHO_CHARS: usize = 200;

/// Sem esta flag, cada partida abre uma janela de console no app desktop
/// (`web/src-tauri`), que não tem console próprio para o `java.exe` herdar.
#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;
/// Classe de prioridade "abaixo do normal" do `CreateProcess`.
#[cfg(windows)]
const BELOW_NORMAL_PRIORITY_CLASS: u32 = 0x0000_4000;

/// Por que o motor do Forge não pôde jogar. A mensagem vai para a tela
/// (`ServerFrame::Error`), por isso em português e com a causa.
#[derive(Debug, thiserror::Error)]
pub enum ErroForge {
    #[error("motor do Forge indisponível: {0}")]
    Indisponivel(String),
    #[error("não consegui iniciar a JVM do Forge ({programa}): {fonte}")]
    Spawn {
        programa: String,
        #[source]
        fonte: std::io::Error,
    },
    #[error("o motor do Forge não ficou pronto em {segundos} s{cauda}")]
    SemReady { segundos: u64, cauda: String },
    #[error("o motor do Forge recusou: {mensagem}{cauda}")]
    Recusou { mensagem: String, cauda: String },
    #[error("o motor do Forge saiu antes de terminar a partida{cauda}")]
    Caiu { cauda: String },
    #[error("o motor do Forge mandou uma linha fora do contrato ({erro}): {trecho}")]
    FioQuebrado { erro: String, trecho: String },
    #[error("o motor do Forge ficou {segundos} s sem mandar nada")]
    Silencio { segundos: u64 },
    /// O `start` citou carta que o Forge não tem. Diferente dos outros, os
    /// nomes VÃO para a tela: vieram do baralho do próprio jogador, e sem
    /// eles não há o que corrigir.
    #[error("o motor do Forge não conhece {} carta(s): {}", .cartas.len(), .cartas.join(", "))]
    CartasDesconhecidas { cartas: Vec<String> },
    /// Não deu para escrever o `start` no stdin da JVM.
    #[error("não consegui mandar o pedido de partida ao motor do Forge: {0}")]
    Escrita(String),
}

impl ErroForge {
    /// A frase que vai para a TELA (`ServerFrame::Error`): curta, sem caminho
    /// do disco, sem o fim do stderr da JVM e sem trecho do fio. O `Display`
    /// completo continua indo para o log (`warn!(%erro, ...)`), que é onde
    /// quem investiga olha.
    pub fn para_tela(&self) -> String {
        match self {
            ErroForge::Indisponivel(_) => {
                "motor do Forge indisponível nesta máquina (o motivo está no log do servidor)".to_string()
            }
            ErroForge::Spawn { .. } => "não consegui iniciar o motor do Forge".to_string(),
            ErroForge::SemReady { segundos, .. } => {
                format!("o motor do Forge não ficou pronto em {segundos} s")
            }
            ErroForge::Recusou { .. } => "o motor do Forge recusou a partida".to_string(),
            ErroForge::Caiu { .. } => "o motor do Forge saiu antes de terminar a partida".to_string(),
            ErroForge::FioQuebrado { .. } => "o motor do Forge respondeu fora do contrato".to_string(),
            ErroForge::Silencio { segundos } => {
                format!("o motor do Forge ficou {segundos} s sem responder")
            }
            ErroForge::CartasDesconhecidas { cartas } => super::fio::tela_de_cartas_desconhecidas(cartas),
            ErroForge::Escrita(_) => "não consegui mandar o pedido de partida ao motor do Forge".to_string(),
        }
    }
}

/// Prazo do `java -version` que acha o Java de verdade. JVM com disco frio
/// sobe em segundos; travada, sem prazo, segurava a thread para sempre — e é
/// a thread do `/api/engines` e a do `start`.
const PRAZO_JAVA_VERSION: Duration = Duration::from_secs(15);

// ---------------------------------------------------------------------------
// Onde estão o Java, o jar e o Forge
// ---------------------------------------------------------------------------

/// O que é preciso para subir a ponte. Montado por [`ConfigForge::resolver`],
/// que só devolve `Ok` quando os três caminhos existem de fato.
#[derive(Debug, Clone)]
pub struct ConfigForge {
    pub java: PathBuf,
    pub jar: PathBuf,
    pub assets: PathBuf,
    pub heap_mb: u32,
}

impl ConfigForge {
    /// Lê as variáveis do processo, com caminhos relativos à pasta atual —
    /// a mesma convenção de `MTG_WEB_DIST` (`routes.rs`): o servidor roda da
    /// raiz do repositório.
    pub fn do_ambiente() -> Result<ConfigForge, String> {
        ConfigForge::do_ambiente_em(Path::new("."))
    }

    /// Como [`ConfigForge::do_ambiente`], com os caminhos padrão relativos a
    /// `raiz`, e com o Java trocado pelo executável de verdade por trás de
    /// um lançador ([`java_de_verdade`]). Roda o Java uma vez (~0,2 s) na
    /// primeira chamada; as seguintes saem do cache.
    ///
    /// O Java é o primeiro candidato ([`candidatos_de_java`]) que roda e é
    /// [`JAVA_MINIMO`] ou mais novo; um `JAVA_HOME` velho não esconde o JDK 17
    /// instalado na pasta padrão.
    pub fn do_ambiente_em(raiz: &Path) -> Result<ConfigForge, String> {
        let env = |chave: &str| std::env::var_os(chave);
        let mut cfg = ConfigForge::resolver(env, raiz)?;
        cfg.java = escolher_java(&candidatos_de_java(&env)?, inspecionar_java)?;
        Ok(cfg)
    }

    /// Resolve Java, jar e assets. `env` é injetável para teste; `raiz` é de
    /// onde saem os caminhos padrão do jar.
    ///
    /// O `Err` é o motivo pronto para a tela (`GET /api/engines` e o `start`).
    pub fn resolver(
        env: impl Fn(&str) -> Option<OsString>,
        raiz: &Path,
    ) -> Result<ConfigForge, String> {
        let java = localizar_java(&env)?;
        let jar = localizar_jar(&env, raiz)?;
        let assets = localizar_assets(&env, raiz)?;
        Ok(ConfigForge { java, jar, assets, heap_mb: HEAP_PADRAO_MB })
    }

    /// A linha de comando da JVM. `-Dsun.stderr.encoding=UTF-8` porque o
    /// `System.err` do JDK 17 escreve Cp1252 no Windows (Fase 0, seção 4); o
    /// stdout a ponte já abre em UTF-8 explícito. O perfil isolado do Forge
    /// vem do `forge.profile.properties` dentro de `--assets`, conferido em
    /// [`validar_assets`] e de novo pela própria ponte. Jar e assets passam
    /// por [`caminho_para_a_jvm`]; caminho dentro de `args_ponte` é de quem
    /// chama. O `java.exe` vai longo: ver [`caminho_para_a_jvm`].
    ///
    /// `-Xlog:disable -Xlog:all=warning:stderr` e `DisplayVMOutputToStderr`:
    /// o log unificado da JVM manda aviso para o STDOUT por padrão, e o stdout
    /// é o fio. Um "CodeCache is full" no meio da partida virava linha que não
    /// é JSON e a mesa morria com "fora do contrato" (reproduzido em 05/12 com
    /// `-XX:ReservedCodeCacheSize=3m`: 8 linhas no stdout sem estes flags, 0
    /// com eles). O aviso continua existindo, só que no stderr.
    pub fn comando(&self, args_ponte: &[String]) -> Command {
        let mut cmd = Command::new(&self.java);
        cmd.arg(format!("-Xmx{}m", self.heap_mb))
            .arg("-Djava.awt.headless=true")
            .arg("-Dsun.stderr.encoding=UTF-8")
            .args(FLAGS_DO_LOG_DA_JVM)
            .arg("-jar")
            .arg(caminho_para_a_jvm(&self.jar))
            .arg("--assets")
            .arg(caminho_para_a_jvm(&self.assets))
            .args(args_ponte);
        cmd
    }
}

fn nao_vazio(valor: Option<OsString>) -> Option<OsString> {
    valor.filter(|v| !v.is_empty())
}

fn nome_do_java() -> &'static str {
    if cfg!(windows) {
        "java.exe"
    } else {
        "java"
    }
}

/// O primeiro candidato, sem rodar nada: é o Java de [`ConfigForge::resolver`].
fn localizar_java(env: &impl Fn(&str) -> Option<OsString>) -> Result<PathBuf, String> {
    candidatos_de_java(env)?.into_iter().next().ok_or_else(java_nao_encontrado)
}

fn java_nao_encontrado() -> String {
    format!("Java não encontrado: instale o JDK {JAVA_MINIMO}, ou defina {ENV_JAVA} ou JAVA_HOME")
}

/// Os `java` que existem, na ordem de preferência: `MTG_JAVA` (sozinho — quem
/// escolheu, escolheu), o do instalador (`MTG_JAVA_PACOTE`), `JAVA_HOME`,
/// `PATH` e os `jdk-17*` de `%ProgramFiles%\Java` e
/// `%ProgramFiles%\Eclipse Adoptium`, o mais novo primeiro. Nenhum: o motivo
/// pronto para a tela.
fn candidatos_de_java(env: &impl Fn(&str) -> Option<OsString>) -> Result<Vec<PathBuf>, String> {
    if let Some(valor) = nao_vazio(env(ENV_JAVA)) {
        let caminho = PathBuf::from(valor);
        return if caminho.is_file() {
            Ok(vec![caminho])
        } else {
            Err(format!("{ENV_JAVA} aponta para {}, que não existe", caminho.display()))
        };
    }
    let mut achados: Vec<PathBuf> = Vec::new();
    if let Some(pacote) = nao_vazio(env(ENV_JAVA_PACOTE)) {
        achados.push(PathBuf::from(pacote));
    }
    if let Some(home) = nao_vazio(env("JAVA_HOME")) {
        achados.push(PathBuf::from(home).join("bin").join(nome_do_java()));
    }
    if let Some(path) = nao_vazio(env("PATH")) {
        achados.extend(std::env::split_paths(&path).map(|dir| dir.join(nome_do_java())).find(|p| p.is_file()));
    }
    if let Some(programas) = nao_vazio(env("ProgramFiles")) {
        achados.extend(jdks_instalados(Path::new(&programas)));
    }
    let mut vistos = std::collections::HashSet::new();
    achados.retain(|p| p.is_file() && vistos.insert(p.clone()));
    if achados.is_empty() {
        Err(java_nao_encontrado())
    } else {
        Ok(achados)
    }
}

/// `bin/java` de cada `jdk-17*` nas [`PASTAS_DE_JDK`], em ordem decrescente
/// de nome (só para ser determinístico: qualquer 17 serve).
fn jdks_instalados(programas: &Path) -> Vec<PathBuf> {
    let mut achados = Vec::new();
    for pasta in PASTAS_DE_JDK {
        let Ok(entradas) = std::fs::read_dir(programas.join(pasta)) else { continue };
        let mut nomes: Vec<PathBuf> = entradas
            .filter_map(Result::ok)
            .filter(|e| e.file_name().to_string_lossy().starts_with(PREFIXO_DO_JDK))
            .map(|e| e.path().join("bin").join(nome_do_java()))
            .collect();
        nomes.sort_by(|a, b| b.cmp(a));
        achados.extend(nomes);
    }
    achados
}

/// O que rodar um `java` revelou: o executável de verdade e a versão.
#[derive(Debug, Clone)]
struct JavaAchado {
    real: PathBuf,
    /// `None` quando a saída não disse; aí o Java é aceito, como antes.
    versao: Option<u32>,
}

/// O primeiro candidato que roda e tem [`JAVA_MINIMO`] ou mais. `inspecionar`
/// é injetável para teste; em produção é [`inspecionar_java`].
fn escolher_java(
    candidatos: &[PathBuf],
    inspecionar: impl Fn(&Path) -> Result<JavaAchado, String>,
) -> Result<PathBuf, String> {
    let mut recusados = Vec::new();
    for candidato in candidatos {
        match inspecionar(candidato) {
            Ok(JavaAchado { versao: Some(v), .. }) if v < JAVA_MINIMO => {
                recusados.push(format!("Java {v} em {}", candidato.display()));
            }
            Ok(achado) => return Ok(achado.real),
            Err(motivo) => recusados.push(motivo),
        }
    }
    Err(format!(
        "Java {JAVA_MINIMO} ou mais novo não encontrado ({}): instale o JDK {JAVA_MINIMO}, \
         ou defina {ENV_JAVA} ou JAVA_HOME",
        recusados.join("; ")
    ))
}

/// Já resolvidos nesta execução do servidor: lançador -> java de verdade.
/// Só sucesso entra: um Java que não rodou pode ser instalado com o servidor
/// no ar, e o erro guardado diria "indisponível" até reiniciar.
static JAVA_REAL: OnceLock<Mutex<HashMap<PathBuf, JavaAchado>>> = OnceLock::new();

/// O `java.exe` de verdade por trás de `java`.
///
/// O `java.exe` que o `PATH` acha no Windows costuma ser o lançador da Oracle
/// (`...\Common Files\Oracle\Java\javapath\java.exe`): ele sobe o `java.exe`
/// do JDK como OUTRO processo e fica esperando. `Child::kill` mata só o
/// lançador e a JVM continua viva, órfã, segurando os pipes — medido em
/// 12/10/2026 fechando o socket logo depois do `init`: o lançador (9,7 MB)
/// sumiu e a JVM (676 MB) seguiu rodando. Perguntar à própria JVM onde ela
/// mora (`java.home`) e usar o executável de lá tira o lançador do caminho.
///
/// Também é a prova de que o Java roda: `Err` vira o motivo no
/// `/api/engines`, em vez de a falha só aparecer no `start`.
pub fn java_de_verdade(java: &Path) -> Result<PathBuf, String> {
    inspecionar_java(java).map(|achado| achado.real)
}

/// [`java_de_verdade`] com a versão que a própria JVM declarou.
fn inspecionar_java(java: &Path) -> Result<JavaAchado, String> {
    let cache = JAVA_REAL.get_or_init(|| Mutex::new(HashMap::new()));
    if let Some(achado) = cache.lock().ok().and_then(|c| c.get(java).cloned()) {
        return Ok(achado);
    }
    let mut cmd = Command::new(java);
    cmd.args(["-XshowSettings:properties", "-version"]);
    let saida = saida_com_prazo(cmd, PRAZO_JAVA_VERSION)
        .map_err(|err| format!("o Java em {} não roda: {err}", java.display()))?
        .ok_or_else(|| {
            format!(
                "o Java em {} não respondeu em {} s ao -version",
                java.display(),
                PRAZO_JAVA_VERSION.as_secs()
            )
        })?;
    let texto = String::from_utf8_lossy(&saida.stderr);
    if !saida.status.success() {
        let primeira = texto.lines().find(|l| !l.trim().is_empty()).unwrap_or("").trim();
        return Err(format!("o Java em {} falhou ({}): {primeira}", java.display(), saida.status));
    }
    let real = java_home_da_saida(&texto)
        .map(|home| home.join("bin").join(nome_do_java()))
        .filter(|p| p.is_file())
        .unwrap_or_else(|| java.to_path_buf());
    let achado = JavaAchado { real, versao: versao_da_saida(&texto) };
    if let Ok(mut c) = cache.lock() {
        c.insert(java.to_path_buf(), achado.clone());
    }
    Ok(achado)
}

/// A versão principal em `java.specification.version` (`17`; `1.8` vira 8).
fn versao_da_saida(texto: &str) -> Option<u32> {
    let valor = texto.lines().find_map(|l| l.trim().strip_prefix("java.specification.version = "))?.trim();
    let valor = valor.strip_prefix("1.").unwrap_or(valor);
    let digitos: String = valor.chars().take_while(char::is_ascii_digit).collect();
    digitos.parse().ok()
}

/// Roda `cmd` até o fim, com prazo. `Ok(None)`: estourou, e o processo (com
/// a árvore) foi morto. stdout e stderr são lidos em threads próprias:
/// esperar o fim com o pipe cheio e ninguém lendo travaria o filho no `write`.
fn saida_com_prazo(mut cmd: Command, prazo: Duration) -> std::io::Result<Option<std::process::Output>> {
    const PASSO: Duration = Duration::from_millis(25);
    cmd.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    sem_janela(&mut cmd);
    let mut filho = cmd.spawn()?;
    let leitores = coletar_em_thread(filho.stdout.take())
        .and_then(|out| coletar_em_thread(filho.stderr.take()).map(|err| (out, err)));
    let (leitor_out, leitor_err) = match leitores {
        Ok(par) => par,
        Err(err) => {
            matar_e_recolher(&mut filho);
            return Err(err);
        }
    };
    let limite = Instant::now() + prazo;
    let status = loop {
        match filho.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if Instant::now() < limite => thread::sleep(PASSO),
            Ok(None) => {
                matar_e_recolher(&mut filho);
                return Ok(None);
            }
            Err(err) => {
                matar_e_recolher(&mut filho);
                return Err(err);
            }
        }
    };
    // Thread de leitura que entrou em pânico perde só a saída, não o status.
    let stdout = leitor_out.join().unwrap_or_default();
    let stderr = leitor_err.join().unwrap_or_default();
    Ok(Some(std::process::Output { status, stdout, stderr }))
}

/// Lê `fonte` até o fim numa thread. `None` vira saída vazia.
fn coletar_em_thread<R: Read + Send + 'static>(
    fonte: Option<R>,
) -> std::io::Result<thread::JoinHandle<Vec<u8>>> {
    thread::Builder::new().name("forge-saida".into()).spawn(move || {
        let mut buf = Vec::new();
        if let Some(mut f) = fonte {
            let _ = f.read_to_end(&mut buf);
        }
        buf
    })
}

/// Mata o filho com a árvore e recolhe. Erro de `kill` é o filho já ter
/// saído; o `wait` recolhe do mesmo jeito.
fn matar_e_recolher(filho: &mut Child) {
    if matches!(filho.try_wait(), Ok(None)) {
        matar_arvore(filho.id());
        let _ = filho.kill();
    }
    let _ = filho.wait();
}

/// `java.home` na saída de `-XshowSettings:properties` (vai para o stderr).
fn java_home_da_saida(texto: &str) -> Option<PathBuf> {
    texto
        .lines()
        .find_map(|linha| linha.trim().strip_prefix("java.home = "))
        .map(|valor| PathBuf::from(valor.trim()))
}

/// Sem janela de console para os processos que o servidor sobe.
fn sem_janela(cmd: &mut Command) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    #[cfg(not(windows))]
    let _ = cmd;
}

/// O caminho de um ARGUMENTO como a JVM vai lê-lo. O lançador do Java 17 no
/// Windows lê a linha de comando pela API ANSI: letra fora da code page do
/// sistema (o 'ễ' de um usuário 'Nguyễn' num Windows em cp1252) chega como
/// '?'. Medido em 04/12/2026 com o JDK 17.0.12: pelo caminho longo,
/// "Unable to access jarfile ...\Nguy?n\forge-ponte.jar"; pelo curto 8.3,
/// que é ASCII, a ponte abre o jar e lê o `--assets`.
///
/// Não serve para o próprio `java.exe`: pelo curto o lançador sobe, mas o
/// JDK 17 troca o caminho das DLLs nativas pelo longo e as carrega pela API
/// ANSI ("...\Nguy?n\jre\bin\net.dll: Can't find dependent libraries", com
/// `java.home` curto). Pelo longo ele falha já no `-version` ("could not
/// find java.dll") e [`escolher_java`] passa ao próximo candidato.
///
/// Caminho que chega inteiro (ASCII, ou só letras da code page) vai como
/// está. O que ainda não existe (o `--saida`) sai da pasta dele. Sem nome
/// curto (8.3 desligado no volume), vai o original e o log avisa: não há
/// outro jeito de a JVM o ler.
pub fn caminho_para_a_jvm(caminho: &Path) -> PathBuf {
    #[cfg(windows)]
    {
        linha_ansi::caminho_para_a_jvm(caminho)
    }
    #[cfg(not(windows))]
    {
        caminho.to_path_buf()
    }
}

/// A code page ANSI e o caminho curto, pelo `kernel32` direto (mesmo molde
/// de `atualiza_cartas::orquestrador::prioridade_baixa`).
#[cfg(windows)]
mod linha_ansi {
    use std::ffi::OsString;
    use std::io;
    use std::os::windows::ffi::{OsStrExt, OsStringExt};
    use std::path::{Path, PathBuf};

    const CP_UTF8: u32 = 65_001;
    /// Sem ele, 'ễ' vira 'e' pelo "best fit": outra pasta, sem erro nenhum.
    const WC_NO_BEST_FIT_CHARS: u32 = 0x0000_0400;
    /// O caminho curto pode mudar de tamanho entre duas chamadas (alguém
    /// renomeou a pasta); três tentativas bastam.
    const TENTATIVAS: usize = 3;

    #[link(name = "kernel32")]
    extern "system" {
        fn GetACP() -> u32;
        fn WideCharToMultiByte(
            pagina: u32,
            flags: u32,
            largo: *const u16,
            n_largo: i32,
            estreito: *mut u8,
            n_estreito: i32,
            padrao: *const u8,
            usou_padrao: *mut i32,
        ) -> i32;
        fn GetShortPathNameW(longo: *const u16, curto: *mut u16, tamanho: u32) -> u32;
    }

    pub(super) fn caminho_para_a_jvm(caminho: &Path) -> PathBuf {
        let largo: Vec<u16> = caminho.as_os_str().encode_wide().collect();
        if chega_inteiro(&largo) {
            return caminho.to_path_buf();
        }
        if !caminho.exists() {
            if let (Some(pasta), Some(nome)) = (caminho.parent(), caminho.file_name()) {
                return caminho_para_a_jvm(pasta).join(nome);
            }
        }
        match curto(&largo) {
            Ok(curto) if chega_inteiro(&curto) => PathBuf::from(OsString::from_wide(&curto)),
            Ok(_) => {
                tracing::warn!(path = %caminho.display(), "caminho fora da code page do Windows e sem nome curto 8.3: a JVM não vai achá-lo");
                caminho.to_path_buf()
            }
            Err(err) => {
                tracing::warn!(%err, path = %caminho.display(), "sem o caminho curto 8.3: a JVM não vai achá-lo");
                caminho.to_path_buf()
            }
        }
    }

    /// Se cada letra existe, tal e qual, na code page ANSI do sistema.
    pub(super) fn chega_inteiro(unidades: &[u16]) -> bool {
        if unidades.iter().all(|&u| u < 0x80) {
            return true;
        }
        // SAFETY: sem argumentos; só lê a configuração do sistema.
        let pagina = unsafe { GetACP() };
        if pagina == CP_UTF8 {
            return true;
        }
        let Ok(n) = i32::try_from(unidades.len()) else {
            return false;
        };
        let mut usou_padrao: i32 = 0;
        // SAFETY: `unidades` tem `n` u16 vivos durante a chamada; destino
        // nulo com tamanho 0 só mede, sem escrever; `usou_padrao` é um i32
        // nosso, vivo até o fim. `WC_NO_BEST_FIT_CHARS` vale para as code
        // pages ANSI (o UTF-8, que não o aceita, saiu acima).
        let medido = unsafe {
            WideCharToMultiByte(
                pagina,
                WC_NO_BEST_FIT_CHARS,
                unidades.as_ptr(),
                n,
                std::ptr::null_mut(),
                0,
                std::ptr::null(),
                &mut usou_padrao,
            )
        };
        medido > 0 && usou_padrao == 0
    }

    /// `GetShortPathNameW`: o caminho tem de existir.
    pub(super) fn curto(largo: &[u16]) -> io::Result<Vec<u16>> {
        let mut entrada = largo.to_vec();
        entrada.push(0);
        let mut saida = vec![0u16; entrada.len()];
        for _ in 0..TENTATIVAS {
            let cabe = u32::try_from(saida.len()).map_err(io::Error::other)?;
            // SAFETY: `entrada` termina em NUL; `saida` tem `cabe` u16 e a
            // função escreve no máximo isso (NUL incluído); os dois vivem
            // até o fim da chamada.
            let escrito = unsafe { GetShortPathNameW(entrada.as_ptr(), saida.as_mut_ptr(), cabe) };
            let escrito = usize::try_from(escrito).map_err(io::Error::other)?;
            if escrito == 0 {
                return Err(io::Error::last_os_error());
            }
            if escrito < saida.len() {
                saida.truncate(escrito);
                return Ok(saida);
            }
            // Não coube: `escrito` é o tamanho pedido, com o NUL.
            saida = vec![0u16; escrito];
        }
        Err(io::Error::other("o caminho curto mudou de tamanho a cada tentativa"))
    }
}

/// [`sem_janela`] e abaixo do normal. As duas juntas porque
/// `creation_flags` troca o valor inteiro, não soma.
fn sem_janela_em_segundo_plano(cmd: &mut Command) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(CREATE_NO_WINDOW | BELOW_NORMAL_PRIORITY_CLASS);
    }
    #[cfg(not(windows))]
    let _ = cmd;
}

fn localizar_jar(env: &impl Fn(&str) -> Option<OsString>, raiz: &Path) -> Result<PathBuf, String> {
    if let Some(valor) = nao_vazio(env(ENV_JAR)) {
        let caminho = PathBuf::from(valor);
        return if caminho.is_file() {
            Ok(caminho)
        } else {
            Err(format!("{ENV_JAR} aponta para {}, que não existe", caminho.display()))
        };
    }
    JARS_PADRAO.iter().map(|relativo| raiz.join(relativo)).find(|p| p.is_file()).ok_or_else(|| {
        format!(
            "jar da ponte não encontrado (procurei {}): rode 'mvn package' em tools/forge-ponte \
             ou defina {ENV_JAR}",
            JARS_PADRAO.join(" e ")
        )
    })
}

fn localizar_assets(env: &impl Fn(&str) -> Option<OsString>, raiz: &Path) -> Result<PathBuf, String> {
    let assets = if let Some(valor) = nao_vazio(env(ENV_ASSETS)) {
        PathBuf::from(valor)
    } else if let Some(clone) = nao_vazio(env(ENV_FORGE_DIR)) {
        PathBuf::from(clone).join("forge-gui")
    } else {
        // No app (que define a base embutida), primeiro o ambiente que o
        // `atual.json` aponta (a base do instalador, ou ela com cartas novas),
        // relido a cada JVM: a partida que já subiu segue no ambiente dela.
        // Sem ambiente inteiro, ou fora do app, o clone de antes — fora do
        // OneDrive desde a Fase 0 (cache e log do Forge sincronizando a cada
        // partida); `data/forge` era o lugar do plano. O servidor do
        // repositório nunca lê o `atual.json`: o clone mora na mesma pasta em
        // que o app grava os ambientes, e o jar do repositório é do commit do
        // clone, não do da base do instalador.
        let pastas = nao_vazio(env("LOCALAPPDATA")).map(|base| PastasForge::em(Path::new(&base)));
        let do_app = nao_vazio(env(ENV_FORGE_BASE_RES)).is_some();
        let pastas_do_app = pastas.as_ref().filter(|_| do_app);
        let ativo = pastas_do_app.and_then(assets_do_atual);
        let clone = pastas.as_ref().map(|p| p.raiz().join("forge-gui"));
        let candidatos: Vec<PathBuf> =
            ativo.into_iter().chain(clone).chain([raiz.join("data").join("forge").join("forge-gui")]).collect();
        match candidatos.iter().find(|p| p.is_dir()) {
            Some(achado) => achado.clone(),
            None => {
                let lista: Vec<String> = pastas_do_app
                    .map(|p| p.atual_json())
                    .into_iter()
                    .chain(candidatos.iter().cloned())
                    .map(|p| p.display().to_string())
                    .collect();
                return Err(format!(
                    "clone do Forge não encontrado (procurei {}): defina {ENV_ASSETS} ou {ENV_FORGE_DIR}",
                    lista.join(" e ")
                ));
            }
        }
    };
    validar_assets(&assets)?;
    Ok(assets)
}

/// As mesmas duas checagens que a ponte faz ao subir (`Principal.validarAssets`),
/// feitas antes para o lobby saber o motivo sem gastar uma JVM. A ponte
/// continua conferindo — inclusive se o perfil aponta para o `%APPDATA%\Forge`
/// do Forge desktop, que ela nunca pode tocar.
fn validar_assets(assets: &Path) -> Result<(), String> {
    if !assets.join("res").join("cardsfolder").is_dir() {
        return Err(format!(
            "{} não parece a pasta forge-gui do Forge (sem res/cardsfolder)",
            assets.display()
        ));
    }
    if !assets.join("forge.profile.properties").is_file() {
        return Err(format!(
            "falta {} (perfil isolado do Forge, fora do %APPDATA%\\Forge)",
            assets.join("forge.profile.properties").display()
        ));
    }
    Ok(())
}

/// O commit do clone do Forge (`.git/HEAD` ao lado de `forge-gui`), sem
/// chamar o `git`. Mesmo método da ponte (`Principal.VersaoForge.doClone`).
/// `None` quando não há como saber — é informativo, nunca motivo de recusa.
pub fn commit_do_clone(assets: &Path) -> Option<String> {
    let git = assets.parent()?.join(".git");
    let head = std::fs::read_to_string(git.join("HEAD")).ok()?;
    let head = head.trim();
    let Some(referencia) = head.strip_prefix("ref: ") else {
        return Some(head.to_string());
    };
    if let Ok(solto) = std::fs::read_to_string(git.join(referencia)) {
        return Some(solto.trim().to_string());
    }
    let empacotadas = std::fs::read_to_string(git.join("packed-refs")).ok()?;
    empacotadas.lines().find_map(|linha| {
        let (hash, nome) = linha.split_once(' ')?;
        (nome == referencia).then(|| hash.to_string())
    })
}

// ---------------------------------------------------------------------------
// O processo
// ---------------------------------------------------------------------------

/// O que a thread do stdout entrega. O quadro vai em `Box` porque carrega um
/// `GameView` inteiro (~300 bytes só de cabeçalhos de `Vec`) e atravessa um
/// canal; os outros casos são pequenos.
enum LinhaLida {
    Quadro(Box<QuadroPonte>),
    Quebrada { erro: String, trecho: String },
}

/// Resultado de uma leitura com prazo.
#[derive(Debug)]
pub enum Leitura {
    Quadro(Box<QuadroPonte>),
    /// O prazo passou sem linha nova. Não é erro: é a hora de conferir se o
    /// cliente ainda está lá.
    Nada,
    /// O stdout fechou: a JVM saiu.
    Fim,
}

type Cauda = Arc<Mutex<VecDeque<String>>>;

/// Uma JVM da ponte viva. Morre no `Drop`.
pub struct ProcessoForge {
    filho: Child,
    /// Mantido aberto enquanto a partida corre. Fechar é o sinal de fim para
    /// a ponte sem `--selftest` (ela sai no EOF, seção 4.3).
    stdin: Option<ChildStdin>,
    linhas: Receiver<LinhaLida>,
    cauda: Cauda,
}

impl ProcessoForge {
    /// Sobe a ponte com `args_ponte` depois de `--assets`.
    pub fn iniciar(cfg: &ConfigForge, args_ponte: &[String]) -> Result<ProcessoForge, ErroForge> {
        ProcessoForge::de_comando(cfg.comando(args_ponte))
    }

    /// Sobe qualquer comando que fale o fio. Existe separado de `iniciar`
    /// para o teste trocar a JVM por um processo que só imprime uma fixture.
    pub fn de_comando(cmd: Command) -> Result<ProcessoForge, ErroForge> {
        ProcessoForge::abrir(cmd, false)
    }

    /// Como [`ProcessoForge::de_comando`], abaixo da prioridade normal: a
    /// validação das cartas novas (`atualiza_cartas::orquestrador`) roda com
    /// o app aberto e não pode disputar CPU com a janela.
    pub fn de_comando_em_segundo_plano(cmd: Command) -> Result<ProcessoForge, ErroForge> {
        ProcessoForge::abrir(cmd, true)
    }

    fn abrir(mut cmd: Command, segundo_plano: bool) -> Result<ProcessoForge, ErroForge> {
        cmd.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
        if segundo_plano {
            sem_janela_em_segundo_plano(&mut cmd);
        } else {
            sem_janela(&mut cmd);
        }
        let programa = cmd.get_program().to_string_lossy().into_owned();
        let mut filho = cmd.spawn().map_err(|fonte| ErroForge::Spawn { programa: programa.clone(), fonte })?;
        prender_ao_processo_atual(&filho);
        let stdout = filho.stdout.take();
        let stderr = filho.stderr.take();
        let stdin = filho.stdin.take();

        // A partir daqui o filho está DENTRO da struct: qualquer `return` com
        // erro abaixo passa pelo `Drop`, que o mata.
        let (tx, linhas) = mpsc::channel();
        let cauda: Cauda = Arc::new(Mutex::new(VecDeque::with_capacity(CAUDA_GUARDADA)));
        let processo = ProcessoForge { filho, stdin, linhas, cauda: Arc::clone(&cauda) };

        let falha_de_pipe = |qual: &str| ErroForge::Spawn {
            programa: programa.clone(),
            fonte: std::io::Error::other(format!("{qual} do filho não veio como pipe")),
        };
        let stdout = stdout.ok_or_else(|| falha_de_pipe("stdout"))?;
        let stderr = stderr.ok_or_else(|| falha_de_pipe("stderr"))?;
        let falha_de_thread = |fonte| ErroForge::Spawn { programa: programa.clone(), fonte };
        thread::Builder::new()
            .name("forge-stdout".into())
            .spawn(move || ler_stdout(stdout, &tx))
            .map_err(falha_de_thread)?;
        thread::Builder::new()
            .name("forge-stderr".into())
            .spawn(move || ler_stderr(stderr, &cauda))
            .map_err(falha_de_thread)?;
        Ok(processo)
    }

    /// Espera o `ready`, que tem de ser a PRIMEIRA linha. Estourou o prazo:
    /// mata a JVM e devolve o erro com o fim do stderr.
    ///
    /// `cancelado` é conferido a cada tique: o cliente que fecha a aba durante
    /// a subida da JVM devolve `Ok(None)` na hora, em vez de deixar o Java
    /// vivo até o fim do prazo (60 s). Quem chama solta o processo, e o
    /// `Drop` o mata.
    pub fn esperar_ready(
        &mut self,
        prazo: Duration,
        cancelado: impl Fn() -> bool,
    ) -> Result<Option<InfoReady>, ErroForge> {
        const TIQUE_READY: Duration = Duration::from_millis(250);
        let limite = Instant::now() + prazo;
        loop {
            let resta = limite.saturating_duration_since(Instant::now());
            match self.linhas.recv_timeout(resta.min(TIQUE_READY)) {
                Err(RecvTimeoutError::Timeout) if cancelado() => return Ok(None),
                Err(RecvTimeoutError::Timeout) if Instant::now() < limite => continue,
                outro => return self.primeira_linha(outro, prazo).map(Some),
            }
        }
    }

    /// O que a primeira linha (ou a falta dela) diz sobre a subida da ponte.
    fn primeira_linha(
        &mut self,
        lida: Result<LinhaLida, RecvTimeoutError>,
        prazo: Duration,
    ) -> Result<InfoReady, ErroForge> {
        match lida {
            Ok(LinhaLida::Quadro(quadro)) => match *quadro {
                QuadroPonte::Ready(info) => Ok(info),
                QuadroPonte::Error { message, .. } => {
                    // A ponte sai logo depois de um `error`; esperar um pouco
                    // deixa o stderr dela chegar à cauda.
                    self.esperar_saida(Duration::from_secs(2));
                    Err(ErroForge::Recusou { mensagem: message, cauda: self.cauda_formatada() })
                }
                outro => Err(ErroForge::FioQuebrado {
                    erro: "a primeira linha tem de ser ready".to_string(),
                    trecho: format!("{outro:?}").chars().take(TRECHO_CHARS).collect(),
                }),
            },
            Ok(LinhaLida::Quebrada { erro, trecho }) => Err(ErroForge::FioQuebrado { erro, trecho }),
            Err(RecvTimeoutError::Timeout) => {
                self.matar();
                Err(ErroForge::SemReady { segundos: prazo.as_secs(), cauda: self.cauda_formatada() })
            }
            Err(RecvTimeoutError::Disconnected) => {
                self.esperar_saida(Duration::from_secs(2));
                Err(ErroForge::Caiu { cauda: self.cauda_formatada() })
            }
        }
    }

    /// A próxima linha, esperando no máximo `espera`.
    pub fn ler(&mut self, espera: Duration) -> Result<Leitura, ErroForge> {
        match self.linhas.recv_timeout(espera) {
            Ok(LinhaLida::Quadro(quadro)) => Ok(Leitura::Quadro(quadro)),
            Ok(LinhaLida::Quebrada { erro, trecho }) => Err(ErroForge::FioQuebrado { erro, trecho }),
            Err(RecvTimeoutError::Timeout) => Ok(Leitura::Nada),
            Err(RecvTimeoutError::Disconnected) => Ok(Leitura::Fim),
        }
    }

    /// Escreve uma linha no stdin da JVM (o `'\n'` é posto aqui) e descarrega.
    ///
    /// Erro aqui quase sempre é a JVM ter saído (pipe fechado). Quem chama
    /// decide o que fazer: o motivo de verdade aparece na leitura seguinte,
    /// que vê o `done` que já estava no pipe ou o fim do stdout.
    pub fn escrever(&mut self, linha: &str) -> std::io::Result<()> {
        let Some(stdin) = self.stdin.as_mut() else {
            return Err(std::io::Error::new(std::io::ErrorKind::BrokenPipe, "stdin da JVM já fechado"));
        };
        escrever_linha(stdin, linha)
    }

    /// Se o processo ainda roda. A JVM reserva que morreu parada (crash,
    /// alguém a matou) não pode ir para a mesa: a partida cairia no `start`.
    pub fn viva(&mut self) -> bool {
        matches!(self.filho.try_wait(), Ok(None))
    }

    /// Tira o stdin para outra thread escrever (as respostas do humano). Daí
    /// em diante [`ProcessoForge::escrever`] devolve erro, e o EOF que encerra
    /// a ponte é quem tirou soltar o que tirou.
    pub fn tomar_stdin(&mut self) -> Option<ChildStdin> {
        self.stdin.take()
    }

    /// O fim do stderr, pronto para anexar a uma mensagem de erro.
    pub fn cauda_formatada(&self) -> String {
        let linhas: Vec<String> = match self.cauda.lock() {
            Ok(cauda) => {
                let pular = cauda.len().saturating_sub(CAUDA_NA_MENSAGEM);
                cauda.iter().skip(pular).cloned().collect()
            }
            // Só as threads deste módulo seguram o lock, e nenhuma entra em
            // pânico com ele na mão; envenenado, perde-se só o diagnóstico.
            Err(_) => Vec::new(),
        };
        if linhas.is_empty() {
            String::new()
        } else {
            format!("\nÚltimas linhas do Forge:\n{}", linhas.join("\n"))
        }
    }

    /// Fim normal: fecha o stdin, dá `carencia` para a JVM sair sozinha e
    /// mata se ela não sair. Devolve o status, se houve.
    pub fn encerrar(&mut self, carencia: Duration) -> Option<ExitStatus> {
        self.stdin = None;
        if let Some(status) = self.esperar_saida(carencia) {
            return Some(status);
        }
        self.matar();
        self.filho.try_wait().ok().flatten()
    }

    fn esperar_saida(&mut self, carencia: Duration) -> Option<ExitStatus> {
        const PASSO: Duration = Duration::from_millis(50);
        let limite = Instant::now() + carencia;
        loop {
            match self.filho.try_wait() {
                Ok(Some(status)) => return Some(status),
                Ok(None) if Instant::now() < limite => thread::sleep(PASSO),
                Ok(None) | Err(_) => return None,
            }
        }
    }

    /// Mata (com a árvore, ver [`matar_arvore`]) e recolhe. Erro de `kill` é
    /// ignorado de propósito: o caso comum é a JVM já ter saído, e aí não há
    /// nada a matar; o `wait` recolhe do mesmo jeito (e devolve o status
    /// guardado se já tiver recolhido antes).
    fn matar(&mut self) {
        self.stdin = None;
        if matches!(self.filho.try_wait(), Ok(None)) {
            matar_arvore(self.filho.id());
            let _ = self.filho.kill();
        }
        let _ = self.filho.wait();
    }
}

/// Segunda trava contra JVM órfã, para o que [`java_de_verdade`] não pega
/// (um `.cmd` ou outro lançador em `MTG_JAVA` cujo `java.home` não resolve):
/// no Windows `Child::kill` mata só o filho direto, e `taskkill /T` derruba
/// a árvore inteira. O PID ainda é do filho: ele não foi recolhido (`try_wait`
/// acabou de dizer que está vivo), e o Windows não reusa PID com handle aberto.
#[cfg(windows)]
fn matar_arvore(pid: u32) {
    let taskkill = std::env::var_os("SystemRoot")
        .map(|raiz| PathBuf::from(raiz).join("System32").join("taskkill.exe"))
        .filter(|p| p.is_file())
        .unwrap_or_else(|| PathBuf::from("taskkill"));
    let mut cmd = Command::new(taskkill);
    cmd.args(["/F", "/T", "/PID", &pid.to_string()])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    sem_janela(&mut cmd);
    let _ = cmd.status();
}

/// Fora do Windows o lançador do `PATH` é link simbólico (`exec`, mesmo
/// processo): `Child::kill` já alcança a JVM.
#[cfg(not(windows))]
fn matar_arvore(_pid: u32) {}

/// Terceira trava, para quando este processo morre sem `Drop`: o app fechado
/// pelo instalador da atualização (`process::exit`), pelo Gerenciador de
/// Tarefas ou a thread `cartas-novas` cortada no meio. A JVM do `--validar`
/// não tem stdin aberto para sair no EOF e ficaria viva até 6 min segurando
/// `jre\bin\java.exe` e o jar da pasta de instalação — o instalador não
/// conseguiria gravá-los. Todo filho entra num Job Object com
/// `JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE` cujo único handle é deste processo e
/// nunca é fechado: o Windows o fecha quando o processo morre, de qualquer
/// jeito, e mata o que estiver no job (e os filhos que nasceram dentro dele).
fn prender_ao_processo_atual(filho: &Child) {
    #[cfg(windows)]
    {
        static TRABALHO: OnceLock<Option<trabalho::Trabalho>> = OnceLock::new();
        let unico = TRABALHO.get_or_init(|| match trabalho::Trabalho::novo() {
            Ok(trabalho) => Some(trabalho),
            Err(err) => {
                tracing::warn!(%err, "sem Job Object: a JVM pode sobreviver ao app se ele cair");
                None
            }
        });
        if let Some(trabalho) = unico {
            if let Err(err) = trabalho.prender(filho) {
                tracing::warn!(%err, pid = filho.id(), "JVM fora do Job Object: pode sobreviver ao app se ele cair");
            }
        }
    }
    #[cfg(not(windows))]
    let _ = filho;
}

/// O Job Object do Windows, pelo `kernel32` direto (mesmo molde de
/// `atualiza_cartas::orquestrador::prioridade_baixa`).
#[cfg(windows)]
mod trabalho {
    use std::ffi::c_void;
    use std::io;
    use std::os::windows::io::AsRawHandle;
    use std::process::Child;

    /// `HANDLE` guardado como inteiro do tamanho de ponteiro, como o
    /// `windows-sys` 0.48 fazia: atravessa threads sem `unsafe impl`.
    type Handle = isize;

    const JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE: u32 = 0x0000_2000;
    /// `JobObjectExtendedLimitInformation` do `JOBOBJECTINFOCLASS`.
    const CLASSE_LIMITE_ESTENDIDO: i32 = 9;

    /// `JOBOBJECT_BASIC_LIMIT_INFORMATION`.
    #[repr(C)]
    #[derive(Default)]
    struct LimiteBasico {
        per_process_user_time_limit: i64,
        per_job_user_time_limit: i64,
        limit_flags: u32,
        minimum_working_set_size: usize,
        maximum_working_set_size: usize,
        active_process_limit: u32,
        affinity: usize,
        priority_class: u32,
        scheduling_class: u32,
    }

    /// `JOBOBJECT_EXTENDED_LIMIT_INFORMATION` (os seis `ULONGLONG` do
    /// `IO_COUNTERS` em `io`).
    #[repr(C)]
    #[derive(Default)]
    struct LimiteEstendido {
        basico: LimiteBasico,
        io: [u64; 6],
        process_memory_limit: usize,
        job_memory_limit: usize,
        peak_process_memory_used: usize,
        peak_job_memory_used: usize,
    }

    #[link(name = "kernel32")]
    extern "system" {
        fn CreateJobObjectW(atributos: *const c_void, nome: *const u16) -> Handle;
        fn SetInformationJobObject(job: Handle, classe: i32, info: *const c_void, tamanho: u32) -> i32;
        fn AssignProcessToJobObject(job: Handle, processo: *mut c_void) -> i32;
        fn CloseHandle(handle: Handle) -> i32;
    }

    /// Um job que mata os processos dele quando o último handle fecha.
    pub(super) struct Trabalho(Handle);

    impl Trabalho {
        pub(super) fn novo() -> io::Result<Trabalho> {
            // SAFETY: atributos nulos (handle não herdável: filho nenhum
            // segura o job e o impede de fechar com este processo) e nome
            // nulo (job anônimo). Nada é lido de ponteiro nosso.
            let handle = unsafe { CreateJobObjectW(std::ptr::null(), std::ptr::null()) };
            if handle == 0 {
                return Err(io::Error::last_os_error());
            }
            let trabalho = Trabalho(handle);
            let mut limite = LimiteEstendido::default();
            limite.basico.limit_flags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            let tamanho = u32::try_from(std::mem::size_of::<LimiteEstendido>()).map_err(io::Error::other)?;
            // SAFETY: `limite` vive até o fim da chamada, é `repr(C)` no
            // formato de `JOBOBJECT_EXTENDED_LIMIT_INFORMATION` e `tamanho` é
            // o dele; a função só lê esses bytes (tamanho errado vira
            // `ERROR_BAD_LENGTH`, não leitura fora). O handle é o que acabou
            // de ser criado.
            let ok = unsafe {
                SetInformationJobObject(
                    trabalho.0,
                    CLASSE_LIMITE_ESTENDIDO,
                    std::ptr::from_ref(&limite).cast::<c_void>(),
                    tamanho,
                )
            };
            if ok == 0 {
                return Err(io::Error::last_os_error());
            }
            Ok(trabalho)
        }

        /// Põe `filho` no job. Os filhos que ele criar depois nascem dentro.
        pub(super) fn prender(&self, filho: &Child) -> io::Result<()> {
            // SAFETY: o handle do job é válido enquanto `self` vive, e o do
            // processo enquanto `filho` vive (o `Child` só o fecha no `Drop`);
            // a função não guarda nenhum dos dois.
            let ok = unsafe { AssignProcessToJobObject(self.0, filho.as_raw_handle()) };
            if ok == 0 {
                Err(io::Error::last_os_error())
            } else {
                Ok(())
            }
        }
    }

    impl Drop for Trabalho {
        fn drop(&mut self) {
            // SAFETY: o handle é deste `Trabalho`, que é o único dono e só o
            // fecha aqui, uma vez.
            unsafe {
                CloseHandle(self.0);
            }
        }
    }
}

impl Drop for ProcessoForge {
    fn drop(&mut self) {
        self.matar();
    }
}

/// Uma linha do fio no stdin da JVM: o texto, o `'\n'` e o descarregamento.
pub fn escrever_linha(destino: &mut impl Write, linha: &str) -> std::io::Result<()> {
    destino.write_all(linha.as_bytes())?;
    destino.write_all(b"\n")?;
    destino.flush()
}

/// Thread do stdout: uma linha, um quadro. Para no EOF, no primeiro erro
/// (avisado pelo canal) ou quando ninguém mais escuta.
fn ler_stdout<R: Read>(fonte: R, saida: &Sender<LinhaLida>) {
    let mut leitor = BufReader::new(fonte);
    let mut buf = Vec::new();
    loop {
        buf.clear();
        let lida = match (&mut leitor).take(MAX_LINHA_BYTES).read_until(b'\n', &mut buf) {
            Ok(0) => return, // EOF: a JVM fechou o stdout
            Ok(_) => interpretar(&buf),
            Err(err) => Some(LinhaLida::Quebrada { erro: format!("falha ao ler o stdout: {err}"), trecho: String::new() }),
        };
        let Some(lida) = lida else { continue };
        let quebrou = matches!(lida, LinhaLida::Quebrada { .. });
        if saida.send(lida).is_err() || quebrou {
            return;
        }
    }
}

/// `None` para linha em branco (ignorada), senão o quadro ou o defeito.
fn interpretar(buf: &[u8]) -> Option<LinhaLida> {
    let completa = buf.ends_with(b"\n");
    let estourou = !completa && u64::try_from(buf.len()).map_or(true, |n| n >= MAX_LINHA_BYTES);
    if estourou {
        return Some(LinhaLida::Quebrada {
            erro: format!("linha passou de {MAX_LINHA_BYTES} bytes"),
            trecho: String::from_utf8_lossy(&buf[..buf.len().min(TRECHO_CHARS)]).into_owned(),
        });
    }
    let texto = match std::str::from_utf8(buf) {
        Ok(t) => t,
        Err(err) => {
            return Some(LinhaLida::Quebrada {
                erro: format!("linha não é UTF-8 ({err})"),
                trecho: String::from_utf8_lossy(&buf[..buf.len().min(TRECHO_CHARS)]).into_owned(),
            })
        }
    };
    if texto.trim().is_empty() {
        return None;
    }
    Some(match QuadroPonte::ler(texto) {
        Ok(quadro) => LinhaLida::Quadro(Box::new(quadro)),
        Err(err) => LinhaLida::Quebrada { erro: err.to_string(), trecho: texto.chars().take(TRECHO_CHARS).collect() },
    })
}

/// Thread do stderr: log de depuração e cauda para diagnóstico. O stack
/// trace de uma thread da ponte que morreu ([`MARCA_FALHA`] e as linhas com
/// TAB logo depois) sobe para `error`.
fn ler_stderr<R: Read>(fonte: R, cauda: &Cauda) {
    let mut leitor = BufReader::new(fonte);
    let mut buf = Vec::new();
    let mut em_falha = false;
    loop {
        buf.clear();
        match (&mut leitor).take(MAX_LINHA_STDERR).read_until(b'\n', &mut buf) {
            Ok(0) | Err(_) => return,
            Ok(_) => {}
        }
        let texto = String::from_utf8_lossy(&buf);
        let linha = texto.trim_end_matches(['\r', '\n']);
        if linha.trim().is_empty() {
            continue;
        }
        em_falha = linha.starts_with(MARCA_FALHA) || (em_falha && linha.starts_with('\t'));
        if em_falha {
            tracing::error!(target: "forge", "{linha}");
        } else {
            tracing::debug!(target: "forge", "{linha}");
        }
        if let Ok(mut guardadas) = cauda.lock() {
            if guardadas.len() >= CAUDA_GUARDADA {
                guardadas.pop_front();
            }
            guardadas.push_back(linha.to_string());
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]
    use super::*;
    use std::collections::HashMap;
    use std::io::Cursor;

    /// Pasta temporária própria do teste, apagada no fim.
    struct Temp(PathBuf);
    impl Temp {
        fn nova(nome: &str) -> Temp {
            let dir = std::env::temp_dir().join(format!("mtgpro-forge-{nome}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            Temp(dir)
        }
        fn arquivo(&self, relativo: &str, conteudo: &str) -> PathBuf {
            let caminho = self.0.join(relativo);
            std::fs::create_dir_all(caminho.parent().unwrap()).unwrap();
            std::fs::write(&caminho, conteudo).unwrap();
            caminho
        }
    }
    impl Drop for Temp {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn env_de(pares: &[(&str, &PathBuf)]) -> impl Fn(&str) -> Option<OsString> {
        let mapa: HashMap<String, OsString> =
            pares.iter().map(|(k, v)| ((*k).to_string(), v.as_os_str().to_owned())).collect();
        move |chave| mapa.get(chave).cloned()
    }

    /// Um "Forge" completo de mentira: java, jar e clone com perfil.
    fn forge_falso(t: &Temp) -> (PathBuf, PathBuf, PathBuf) {
        let java = t.arquivo(&format!("jdk/bin/{}", nome_do_java()), "");
        let jar = t.arquivo("repo/tools/forge-ponte/target/forge-ponte.jar", "");
        t.arquivo("forge/forge-gui/res/cardsfolder/a/abc.txt", "Name:ABC");
        t.arquivo("forge/forge-gui/forge.profile.properties", "userDir=C:/x/\ncacheDir=C:/y/\n");
        (java, jar, t.0.join("forge").join("forge-gui"))
    }

    #[test]
    fn resolve_com_as_variaveis_e_com_os_padroes() {
        let t = Temp::nova("resolve");
        let (java, jar, assets) = forge_falso(&t);
        let jdk = java.parent().unwrap().parent().unwrap().to_path_buf();
        let raiz = t.0.join("repo");

        // Tudo por variável explícita.
        let cfg = ConfigForge::resolver(
            env_de(&[(ENV_JAVA, &java), (ENV_JAR, &jar), (ENV_ASSETS, &assets)]),
            Path::new("/nao/existe"),
        )
        .unwrap();
        assert_eq!((cfg.java, cfg.jar, cfg.assets.clone()), (java.clone(), jar.clone(), assets.clone()));
        assert_eq!(cfg.heap_mb, HEAP_PADRAO_MB);

        // Padrões: JAVA_HOME, jar relativo à raiz, clone por MTG_FORGE_DIR.
        let clone = t.0.join("forge");
        let cfg = ConfigForge::resolver(env_de(&[("JAVA_HOME", &jdk), (ENV_FORGE_DIR, &clone)]), &raiz).unwrap();
        assert_eq!(cfg.java, java);
        assert_eq!(cfg.jar, raiz.join(JARS_PADRAO[0]));
        assert_eq!(cfg.assets, assets);

        // Java pelo PATH, clone pelo LOCALAPPDATA.
        let bin = java.parent().unwrap().to_path_buf();
        t.arquivo("local/mtgpro/forge/forge-gui/res/cardsfolder/x.txt", "");
        t.arquivo("local/mtgpro/forge/forge-gui/forge.profile.properties", "");
        let local = t.0.join("local");
        let cfg = ConfigForge::resolver(env_de(&[("PATH", &bin), ("LOCALAPPDATA", &local)]), &raiz).unwrap();
        assert_eq!(cfg.java, java);
        assert_eq!(cfg.assets, local.join("mtgpro").join("forge").join("forge-gui"));
    }

    /// O app instalado (que define a base embutida): o `atual.json` aponta o
    /// ambiente preparado da base do instalador, e ele ganha do clone. Sem
    /// ambiente válido, o clone de hoje (`forge-gui`) continua servindo.
    #[test]
    fn assets_saem_do_ambiente_ativo_e_caem_no_clone() {
        use crate::atualiza_cartas::ambiente::{gravar_atual, Atual};
        let t = Temp::nova("ambiente-ativo");
        let (java, jar, _) = forge_falso(&t);
        let local = t.0.join("local");
        let base = t.0.join("instalado").join("forge").join("res-base");
        t.arquivo("local/mtgpro/forge/forge-gui/res/cardsfolder/x.txt", "");
        t.arquivo("local/mtgpro/forge/forge-gui/forge.profile.properties", "");
        let clone = local.join("mtgpro").join("forge").join("forge-gui");
        let env = env_de(&[(ENV_JAVA, &java), (ENV_JAR, &jar), ("LOCALAPPDATA", &local), (ENV_FORGE_BASE_RES, &base)]);
        assert_eq!(ConfigForge::resolver(&env, &t.0).unwrap().assets, clone, "sem atual.json: o clone");

        let pastas = PastasForge::em(&local);
        let atual = Atual { v: 1, ambiente: "0.2.6-abc1234".to_string(), anterior: None };
        gravar_atual(&pastas, &atual).unwrap();
        assert_eq!(ConfigForge::resolver(&env, &t.0).unwrap().assets, clone, "ambiente que não existe: o clone");

        t.arquivo("local/mtgpro/forge/ambientes/0.2.6-abc1234/res/cardsfolder/cardsfolder.zip", "");
        t.arquivo("local/mtgpro/forge/ambientes/0.2.6-abc1234/forge.profile.properties", "userDir=a/\ncacheDir=b/\n");
        t.arquivo("local/mtgpro/forge/ambientes/0.2.6-abc1234/MARCA.json", "{}");
        assert_eq!(ConfigForge::resolver(&env, &t.0).unwrap().assets, pastas.ambiente("0.2.6-abc1234"));

        // Variável explícita continua mandando.
        let env = env_de(&[
            (ENV_JAVA, &java),
            (ENV_JAR, &jar),
            ("LOCALAPPDATA", &local),
            (ENV_FORGE_BASE_RES, &base),
            (ENV_ASSETS, &clone),
        ]);
        assert_eq!(ConfigForge::resolver(&env, &t.0).unwrap().assets, clone);
    }

    /// O PC de quem programa: o clone mora na mesma `%LOCALAPPDATA%\mtgpro\forge`
    /// em que o app instalado grava o `atual.json` e os ambientes. O servidor
    /// do repositório (sem base embutida) segue no clone, que é o que o jar do
    /// repositório foi compilado para ler, mesmo com um ambiente inteiro ali.
    #[test]
    fn sem_base_embutida_o_clone_ganha_do_ambiente_do_app() {
        use crate::atualiza_cartas::ambiente::{gravar_atual, Atual};
        let t = Temp::nova("dev-clone");
        let (java, jar, _) = forge_falso(&t);
        let local = t.0.join("local");
        t.arquivo("local/mtgpro/forge/forge-gui/res/cardsfolder/x.txt", "");
        t.arquivo("local/mtgpro/forge/forge-gui/forge.profile.properties", "");
        t.arquivo("local/mtgpro/forge/ambientes/0.2.6-abc1234/res/cardsfolder/cardsfolder.zip", "");
        t.arquivo("local/mtgpro/forge/ambientes/0.2.6-abc1234/forge.profile.properties", "userDir=a/\ncacheDir=b/\n");
        t.arquivo("local/mtgpro/forge/ambientes/0.2.6-abc1234/MARCA.json", "{}");
        let pastas = PastasForge::em(&local);
        gravar_atual(&pastas, &Atual { v: 1, ambiente: "0.2.6-abc1234".to_string(), anterior: None }).unwrap();
        let clone = local.join("mtgpro").join("forge").join("forge-gui");

        let env = env_de(&[(ENV_JAVA, &java), (ENV_JAR, &jar), ("LOCALAPPDATA", &local)]);
        assert_eq!(ConfigForge::resolver(&env, &t.0).unwrap().assets, clone);

        // Sem o clone, o ambiente do app não serve de reserva: o motivo diz
        // que falta o clone, e não manda o servidor de dev rodar na base do
        // instalador sem avisar.
        std::fs::remove_dir_all(&clone).unwrap();
        let erro = ConfigForge::resolver(&env, &t.0).unwrap_err();
        assert!(erro.contains("clone do Forge não encontrado"), "{erro}");
        assert!(!erro.contains("atual.json"), "{erro}");
    }

    #[test]
    fn cada_peca_faltando_vira_motivo_legivel() {
        let t = Temp::nova("motivos");
        let (java, jar, assets) = forge_falso(&t);
        let vazio = t.0.join("vazio");
        std::fs::create_dir_all(&vazio).unwrap();
        let fantasma = t.0.join("nao-existe.exe");

        let sem_java = ConfigForge::resolver(env_de(&[("PATH", &vazio)]), &vazio).unwrap_err();
        assert!(sem_java.contains("Java não encontrado"), "{sem_java}");

        let java_errado = ConfigForge::resolver(env_de(&[(ENV_JAVA, &fantasma)]), &vazio).unwrap_err();
        assert!(java_errado.contains(ENV_JAVA) && java_errado.contains("não existe"), "{java_errado}");

        let sem_jar = ConfigForge::resolver(env_de(&[(ENV_JAVA, &java)]), &vazio).unwrap_err();
        assert!(sem_jar.contains("jar da ponte") && sem_jar.contains(ENV_JAR), "{sem_jar}");

        let sem_clone =
            ConfigForge::resolver(env_de(&[(ENV_JAVA, &java), (ENV_JAR, &jar)]), &vazio).unwrap_err();
        assert!(sem_clone.contains("clone do Forge"), "{sem_clone}");

        // Clone sem o perfil isolado: o Forge cairia no %APPDATA%\Forge.
        std::fs::remove_file(assets.join("forge.profile.properties")).unwrap();
        let sem_perfil =
            ConfigForge::resolver(env_de(&[(ENV_JAVA, &java), (ENV_JAR, &jar), (ENV_ASSETS, &assets)]), &vazio)
                .unwrap_err();
        assert!(sem_perfil.contains("forge.profile.properties"), "{sem_perfil}");

        let sem_cartas = ConfigForge::resolver(
            env_de(&[(ENV_JAVA, &java), (ENV_JAR, &jar), (ENV_ASSETS, &vazio)]),
            &vazio,
        )
        .unwrap_err();
        assert!(sem_cartas.contains("res/cardsfolder"), "{sem_cartas}");
    }

    #[test]
    fn comando_leva_heap_encoding_jar_e_assets() {
        let cfg = ConfigForge {
            java: PathBuf::from("java"),
            jar: PathBuf::from("p.jar"),
            assets: PathBuf::from("fg"),
            heap_mb: 768,
        };
        let cmd = cfg.comando(&["--selftest".to_string()]);
        let args: Vec<String> = cmd.get_args().map(|a| a.to_string_lossy().into_owned()).collect();
        assert_eq!(
            args,
            [
                "-Xmx768m",
                "-Djava.awt.headless=true",
                "-Dsun.stderr.encoding=UTF-8",
                "-Xlog:disable",
                "-Xlog:all=warning:stderr",
                "-XX:+DisplayVMOutputToStderr",
                "-jar",
                "p.jar",
                "--assets",
                "fg",
                "--selftest"
            ]
        );
    }

    /// Usuário do Windows com letra fora do cp1252 ('Nguyễn'): o lançador do
    /// Java 17 lê a linha de comando pela API ANSI. Jar e assets saem só com
    /// letras que chegam e apontam para os mesmos arquivos; o `java.exe` vai
    /// como está (pelo curto ele passaria no `-version` e cairia no `net.dll`).
    #[cfg(windows)]
    #[test]
    fn comando_leva_jar_e_assets_que_o_lancador_ansi_le() {
        let t = Temp::nova("ansi");
        let java = t.arquivo("Nguy\u{1EC5}n/jre/bin/java.exe", "o java");
        let jar = t.arquivo("Nguy\u{1EC5}n/forge/forge-ponte.jar", "o jar");
        t.arquivo("Nguy\u{1EC5}n/ambientes/0.2.6-abc1234/MARCA.json", "a marca");
        let assets = t.0.join("Nguy\u{1EC5}n").join("ambientes").join("0.2.6-abc1234");
        let cfg = ConfigForge { java, jar, assets, heap_mb: 768 };

        let cmd = cfg.comando(&["--selftest".to_string()]);
        assert_eq!(PathBuf::from(cmd.get_program()), cfg.java);
        let args: Vec<PathBuf> = cmd.get_args().map(PathBuf::from).collect();
        let (jar, assets) = (&args[7], &args[9]);
        let sem_8_3 = !tem_nome_curto(&t.0.join("Nguy\u{1EC5}n"));
        for (caminho, original) in [(jar, &cfg.jar), (assets, &cfg.assets)] {
            if sem_8_3 {
                assert_eq!(caminho, original, "sem 8.3 no volume, vai o original");
            } else {
                assert!(linha_ansi::chega_inteiro(&largo(caminho)), "{} chegaria com '?' na JVM", caminho.display());
            }
        }
        assert_eq!(std::fs::read_to_string(jar).unwrap(), "o jar");
        assert_eq!(std::fs::read_to_string(assets.join("MARCA.json")).unwrap(), "a marca");
    }

    #[cfg(windows)]
    fn largo(caminho: &Path) -> Vec<u16> {
        use std::os::windows::ffi::OsStrExt;
        caminho.as_os_str().encode_wide().collect()
    }

    /// O volume dá nome curto ASCII para `pasta` (8.3 ligado).
    #[cfg(windows)]
    fn tem_nome_curto(pasta: &Path) -> bool {
        linha_ansi::curto(&largo(pasta)).is_ok_and(|curto| curto.iter().all(|&u| u < 0x80))
    }

    #[cfg(windows)]
    #[test]
    fn caminho_para_a_jvm_so_troca_o_que_nao_chega_e_aguenta_o_que_nao_existe() {
        let t = Temp::nova("ansi-bordas");
        // ASCII, mesmo inexistente: como está, sem chamar o Windows.
        let ascii = t.0.join("nao-existe").join("validar.json");
        assert_eq!(caminho_para_a_jvm(&ascii), ascii);
        assert!(linha_ansi::chega_inteiro(&[]));

        // O `--saida` ainda não existe: a pasta vai curta e o nome fica.
        let pasta = t.0.join("staging Nguy\u{1EC5}n");
        std::fs::create_dir_all(&pasta).unwrap();
        let saida = pasta.join("validar.json");
        let convertido = caminho_para_a_jvm(&saida);
        assert_eq!(convertido.file_name(), saida.file_name());
        if tem_nome_curto(&pasta) {
            assert!(linha_ansi::chega_inteiro(&largo(&convertido)), "{}", convertido.display());
        }
        std::fs::write(&convertido, "o json").unwrap();
        assert_eq!(std::fs::read_to_string(&saida).unwrap(), "o json", "é o mesmo arquivo");

        // Caminho curto de quem não existe é erro, não pânico; e o caminho
        // inteiro que não existe em lugar nenhum volta como veio.
        let fantasma = t.0.join("Nguy\u{1EC5}n fantasma");
        assert!(linha_ansi::curto(&largo(&fantasma)).is_err());
        assert_eq!(caminho_para_a_jvm(&fantasma.join("x")), t.0.join("Nguy\u{1EC5}n fantasma").join("x"));

        // Letra que a code page tem (o 'Ç' do 'C:\Teste Ção\' no cp1252)
        // segue longa: a partida nessa pasta já rodava assim.
        let cedilha = t.0.join("Teste \u{C7}\u{E3}o");
        std::fs::create_dir_all(&cedilha).unwrap();
        if linha_ansi::chega_inteiro(&largo(&cedilha)) {
            assert_eq!(caminho_para_a_jvm(&cedilha), cedilha);
        }

        // Nome curto maior que o longo ('x y' vira 'XY~1', 40 vezes): não
        // cabe no primeiro buffer, e a segunda chamada traz o caminho inteiro.
        let fundo = (0..40).fold(t.0.join("fundo"), |p, _| p.join("x y"));
        std::fs::create_dir_all(&fundo).unwrap();
        if tem_nome_curto(&pasta) {
            use std::os::windows::ffi::OsStringExt;
            let curto = linha_ansi::curto(&largo(&fundo)).unwrap();
            assert!(curto.len() > largo(&fundo).len(), "o curto devia ser maior aqui");
            assert!(PathBuf::from(OsString::from_wide(&curto)).is_dir());
        }
    }

    #[test]
    fn commit_do_clone_le_ref_solta_empacotada_e_head_destacado() {
        let t = Temp::nova("commit");
        let assets = t.0.join("forge-gui");
        std::fs::create_dir_all(&assets).unwrap();
        assert_eq!(commit_do_clone(&assets), None, "sem .git não há commit");

        t.arquivo(".git/HEAD", "ref: refs/heads/master\n");
        t.arquivo(".git/packed-refs", "# pack-refs with: peeled\nabc123 refs/heads/master\n");
        assert_eq!(commit_do_clone(&assets).as_deref(), Some("abc123"));

        t.arquivo(".git/refs/heads/master", "def456\n");
        assert_eq!(commit_do_clone(&assets).as_deref(), Some("def456"), "ref solta ganha da empacotada");

        t.arquivo(".git/HEAD", "0123abcd\n");
        assert_eq!(commit_do_clone(&assets).as_deref(), Some("0123abcd"));
    }

    #[test]
    fn java_home_sai_da_saida_do_show_settings() {
        let saida = "Property settings:\r\n    file.encoding = Cp1252\r\n    java.home = C:\\Program Files\\Java\\jdk-17\r\n    java.vendor = Oracle\r\n";
        assert_eq!(java_home_da_saida(saida), Some(PathBuf::from("C:\\Program Files\\Java\\jdk-17")));
        assert_eq!(java_home_da_saida("java version \"17\"\n"), None);
    }

    #[test]
    fn versao_sai_da_especificacao_do_show_settings() {
        let saida = "Property settings:\r\n    java.specification.version = 17\r\n    java.version = 17.0.12\r\n";
        assert_eq!(versao_da_saida(saida), Some(17));
        assert_eq!(versao_da_saida("    java.specification.version = 1.8\n"), Some(8));
        assert_eq!(versao_da_saida("    java.specification.version = 21\n"), Some(21));
        assert_eq!(versao_da_saida("java version \"17\"\n"), None);
    }

    /// O `JAVA_HOME` de sistema num Java 8 e o JDK 17 instalado na pasta
    /// padrão, sem nada apontando para ele: o 17 entra como candidato.
    #[test]
    fn jdk_17_da_pasta_padrao_entra_depois_de_java_home_e_path() {
        let t = Temp::nova("jdks");
        let java8 = t.arquivo(&format!("jre8/bin/{}", nome_do_java()), "");
        let oracle = t.arquivo(&format!("pf/Java/jdk-17.0.12/bin/{}", nome_do_java()), "");
        t.arquivo(&format!("pf/Java/jdk1.8.0_401/bin/{}", nome_do_java()), "");
        t.arquivo(&format!("pf/Java/jdk-21/bin/{}", nome_do_java()), "");
        let adoptium = t.arquivo(&format!("pf/Eclipse Adoptium/jdk-17.0.9.9-hotspot/bin/{}", nome_do_java()), "");
        std::fs::create_dir_all(t.0.join("pf/Java/jdk-17-sem-bin")).unwrap();
        let jre8 = t.0.join("jre8");
        let pf = t.0.join("pf");

        let candidatos = candidatos_de_java(&env_de(&[("JAVA_HOME", &jre8), ("ProgramFiles", &pf)])).unwrap();
        assert_eq!(candidatos, vec![java8.clone(), oracle.clone(), adoptium.clone()]);

        // O mesmo java por dois caminhos entra uma vez só.
        let bin8 = java8.parent().unwrap().to_path_buf();
        let candidatos =
            candidatos_de_java(&env_de(&[("JAVA_HOME", &jre8), ("PATH", &bin8), ("ProgramFiles", &pf)])).unwrap();
        assert_eq!(candidatos, vec![java8.clone(), oracle.clone(), adoptium]);

        // MTG_JAVA é escolha explícita: nada mais entra.
        let so = candidatos_de_java(&env_de(&[(ENV_JAVA, &java8), ("ProgramFiles", &pf)])).unwrap();
        assert_eq!(so, vec![java8]);
    }

    /// O `jre` do instalador entra logo depois do `MTG_JAVA`, sem tirar os
    /// outros: se ele não rodar, o JDK da máquina ainda serve.
    #[test]
    fn java_do_pacote_entra_logo_depois_do_mtg_java() {
        let t = Temp::nova("java-pacote");
        let pacote = t.arquivo(&format!("MTGPRO Ção/jre/bin/{}", nome_do_java()), "");
        let java8 = t.arquivo(&format!("jre8/bin/{}", nome_do_java()), "");
        let oracle = t.arquivo(&format!("pf/Java/jdk-17.0.12/bin/{}", nome_do_java()), "");
        let jre8 = t.0.join("jre8");
        let pf = t.0.join("pf");

        let env = env_de(&[(ENV_JAVA_PACOTE, &pacote), ("JAVA_HOME", &jre8), ("ProgramFiles", &pf)]);
        assert_eq!(candidatos_de_java(&env).unwrap(), vec![pacote.clone(), java8.clone(), oracle.clone()]);
        let jar = t.arquivo("repo/tools/forge-ponte/target/forge-ponte.jar", "");
        t.arquivo("forge/forge-gui/res/cardsfolder/a/abc.txt", "Name:ABC");
        t.arquivo("forge/forge-gui/forge.profile.properties", "userDir=C:/x/\ncacheDir=C:/y/\n");
        let clone = t.0.join("forge");
        let cfg = ConfigForge::resolver(
            env_de(&[(ENV_JAVA_PACOTE, &pacote), ("JAVA_HOME", &jre8), (ENV_FORGE_DIR, &clone)]),
            &t.0.join("repo"),
        )
        .unwrap();
        assert_eq!((cfg.java, cfg.jar), (pacote.clone(), jar));

        // MTG_JAVA do usuário ganha do pacote, sozinho.
        let env = env_de(&[(ENV_JAVA, &java8), (ENV_JAVA_PACOTE, &pacote), ("ProgramFiles", &pf)]);
        assert_eq!(candidatos_de_java(&env).unwrap(), vec![java8.clone()]);

        // Pacote apontando para o que não existe: some da lista, sem erro.
        let fantasma = t.0.join("sem-jre").join("java.exe");
        let env = env_de(&[(ENV_JAVA_PACOTE, &fantasma), ("JAVA_HOME", &jre8)]);
        assert_eq!(candidatos_de_java(&env).unwrap(), vec![java8]);
        let vazio = t.0.join("vazio");
        let sem_nada = candidatos_de_java(&env_de(&[(ENV_JAVA_PACOTE, &fantasma), ("PATH", &vazio)])).unwrap_err();
        assert!(sem_nada.contains("Java não encontrado"), "{sem_nada}");
    }

    #[test]
    fn escolhe_o_primeiro_java_17_e_explica_os_velhos() {
        let velho = PathBuf::from("velho/java");
        let quebrado = PathBuf::from("quebrado/java");
        let novo = PathBuf::from("novo/java");
        let inspecionar = |p: &Path| -> Result<JavaAchado, String> {
            match p.to_str().unwrap() {
                "velho/java" => Ok(JavaAchado { real: p.to_path_buf(), versao: Some(8) }),
                "quebrado/java" => Err("o Java em quebrado/java não roda".to_string()),
                _ => Ok(JavaAchado { real: PathBuf::from("real/java"), versao: Some(17) }),
            }
        };
        let escolhido = escolher_java(&[velho.clone(), quebrado.clone(), novo], inspecionar).unwrap();
        assert_eq!(escolhido, PathBuf::from("real/java"), "o executável de verdade, não o lançador");

        let motivo = escolher_java(&[velho, quebrado], inspecionar).unwrap_err();
        assert!(motivo.contains("Java 17 ou mais novo não encontrado"), "{motivo}");
        assert!(motivo.contains("Java 8 em velho"), "{motivo}");
        assert!(motivo.contains("não roda"), "{motivo}");

        // Versão desconhecida é aceita, como sempre foi.
        let sem_versao = |p: &Path| Ok(JavaAchado { real: p.to_path_buf(), versao: None });
        assert_eq!(escolher_java(&[PathBuf::from("x/java")], sem_versao).unwrap(), PathBuf::from("x/java"));
    }

    /// Um "java" que não é executável: o motivo diz que o Java não roda, e o
    /// erro não entra no cache (instalar o Java depois tem de funcionar).
    #[test]
    fn java_que_nao_roda_vira_motivo() {
        let t = Temp::nova("java-quebrado");
        let falso = t.arquivo(&format!("bin/{}", nome_do_java()), "isto não é um executável");
        let motivo = java_de_verdade(&falso).unwrap_err();
        assert!(motivo.contains("não roda") || motivo.contains("falhou"), "{motivo}");
        let em_cache = JAVA_REAL.get().and_then(|c| c.lock().ok().map(|c| c.contains_key(&falso)));
        assert_ne!(em_cache, Some(true), "erro não pode ficar guardado");
    }

    /// Achado R4: a frase da tela não leva caminho, stderr nem trecho de fio.
    #[test]
    fn para_tela_nao_vaza_caminho_nem_stderr() {
        let caminho = "C:\\Users\\fulano\\jdk\\bin\\java.exe";
        let erros = [
            ErroForge::Indisponivel(format!("MTG_JAVA aponta para {caminho}, que não existe")),
            ErroForge::Spawn { programa: caminho.to_string(), fonte: std::io::Error::other("negado") },
            ErroForge::SemReady { segundos: 60, cauda: format!("\nÚltimas linhas do Forge:\n{caminho}") },
            ErroForge::Recusou { mensagem: format!("falta {caminho}"), cauda: String::new() },
            ErroForge::Caiu { cauda: format!("\n{caminho}") },
            ErroForge::FioQuebrado { erro: "json".to_string(), trecho: caminho.to_string() },
            ErroForge::Silencio { segundos: 120 },
        ];
        for erro in &erros {
            let tela = erro.para_tela();
            assert!(!tela.contains("C:\\") && !tela.contains("fulano"), "{erro:?} vazou: {tela}");
            assert!(tela.contains("Forge"), "{tela}");
            assert!(erro.to_string().contains("C:\\") || matches!(erro, ErroForge::Silencio { .. }), "o log continua completo");
        }
    }

    /// Achado R4: `java -version` sem prazo segurava a thread para sempre se
    /// o Java travasse. Com prazo, o processo é morto e a resposta é `None`.
    #[test]
    fn processo_com_prazo_e_morto_quando_estoura() {
        #[cfg(windows)]
        let cmd = {
            let mut c = Command::new("powershell");
            c.args(["-NoProfile", "-NonInteractive", "-Command", "Start-Sleep -Seconds 30"]);
            c
        };
        #[cfg(not(windows))]
        let cmd = {
            let mut c = Command::new("sleep");
            c.arg("30");
            c
        };
        let t0 = Instant::now();
        let saida = saida_com_prazo(cmd, Duration::from_millis(500)).expect("o processo sobe");
        assert!(saida.is_none(), "estourou o prazo: não há saída");
        assert!(t0.elapsed() < Duration::from_secs(10), "esperou o processo inteiro: {:?}", t0.elapsed());

        // Caminho feliz: o processo acaba dentro do prazo e a saída vem.
        #[cfg(windows)]
        let cmd = {
            let mut c = Command::new("cmd");
            c.args(["/C", "echo oi 1>&2"]);
            c
        };
        #[cfg(not(windows))]
        let cmd = {
            let mut c = Command::new("sh");
            c.args(["-c", "echo oi 1>&2"]);
            c
        };
        let saida = saida_com_prazo(cmd, Duration::from_secs(10)).expect("o processo sobe").expect("terminou no prazo");
        assert!(saida.status.success());
        assert!(String::from_utf8_lossy(&saida.stderr).contains("oi"));
    }

    /// O defeito do lançador `javapath`, reproduzido sem Java: `cmd` sobe um
    /// `powershell` (o neto) que herda o stdout e dorme. Só quando o NETO
    /// morre o pipe fecha e a leitura vê `Fim`; com `Child::kill` sozinho,
    /// o neto seguraria o pipe pelos 30 s inteiros.
    #[cfg(windows)]
    #[test]
    fn matar_derruba_a_arvore_e_nao_so_o_filho() {
        let mut cmd = Command::new("cmd");
        cmd.args(["/C", "powershell", "-NoProfile", "-NonInteractive", "-Command", "Start-Sleep -Seconds 30"]);
        let mut p = ProcessoForge::de_comando(cmd).unwrap();
        thread::sleep(Duration::from_millis(1500)); // deixa o neto nascer
        let t0 = Instant::now();
        p.matar();
        let viu_o_fim = loop {
            match p.ler(Duration::from_millis(200)).unwrap() {
                Leitura::Fim => break true,
                Leitura::Nada if t0.elapsed() < Duration::from_secs(10) => continue,
                _ => break false,
            }
        };
        assert!(viu_o_fim, "o neto continuou vivo segurando o stdout ({:?})", t0.elapsed());
    }

    /// O job fechado mata o que está nele, neto incluído (nasceu dentro);
    /// processo que já saiu não entra, e o erro volta em vez de pânico.
    #[cfg(windows)]
    #[test]
    fn job_fechado_mata_a_arvore_e_processo_que_ja_saiu_nao_entra() {
        let job = trabalho::Trabalho::novo().unwrap();
        let mut filho = Command::new("cmd")
            .args(["/C", "ping -n 30 127.0.0.1 >NUL"])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        job.prender(&filho).unwrap();
        // O `ping` (neto) herda o stderr: o pipe só fecha quando ele morrer.
        let mut stderr = filho.stderr.take().unwrap();
        let (tx, fim_do_pipe) = mpsc::channel();
        thread::spawn(move || {
            let mut resto = Vec::new();
            let _ = stderr.read_to_end(&mut resto);
            let _ = tx.send(());
        });
        thread::sleep(Duration::from_millis(500)); // deixa o neto nascer
        assert!(matches!(filho.try_wait(), Ok(None)));

        drop(job);
        let neto_morreu = fim_do_pipe.recv_timeout(Duration::from_secs(5)).is_ok();
        if !neto_morreu {
            matar_e_recolher(&mut filho);
        }
        assert!(neto_morreu, "o neto ficou vivo depois que o job fechou");
        assert!(filho.wait().is_ok());

        let mut rapido = Command::new("cmd").args(["/C", "exit 0"]).spawn().unwrap();
        rapido.wait().unwrap();
        let job = trabalho::Trabalho::novo().unwrap();
        assert!(job.prender(&rapido).is_err(), "processo que já saiu não entra no job");
    }

    fn ler_tudo(bytes: Vec<u8>) -> Vec<LinhaLida> {
        let (tx, rx) = mpsc::channel();
        ler_stdout(Cursor::new(bytes), &tx);
        drop(tx);
        rx.into_iter().collect()
    }

    #[test]
    fn stdout_apara_crlf_pula_linha_em_branco_e_le_a_ultima_sem_quebra() {
        let texto = "{\"type\":\"error\",\"message\":\"a\"}\r\n\r\n\n{\"type\":\"error\",\"message\":\"b\"}";
        let lidas = ler_tudo(texto.as_bytes().to_vec());
        let mensagens: Vec<String> = lidas
            .into_iter()
            .map(|l| match l {
                LinhaLida::Quadro(q) => match *q {
                    QuadroPonte::Error { message, .. } => message,
                    outro => panic!("esperava error, veio {outro:?}"),
                },
                LinhaLida::Quebrada { erro, .. } => panic!("linha quebrada: {erro}"),
            })
            .collect();
        assert_eq!(mensagens, ["a", "b"]);
    }

    #[test]
    fn stdout_para_na_primeira_linha_quebrada() {
        let texto = "Exception in thread \"main\" java.lang.Error\n{\"type\":\"error\",\"message\":\"nunca lida\"}\n";
        let lidas = ler_tudo(texto.as_bytes().to_vec());
        assert_eq!(lidas.len(), 1, "a leitura tem de parar no defeito");
        let LinhaLida::Quebrada { trecho, .. } = &lidas[0] else { panic!("esperava Quebrada") };
        assert!(trecho.starts_with("Exception in thread"), "{trecho}");
    }

    #[test]
    fn stdout_recusa_bytes_que_nao_sao_utf8() {
        // `adversários` em Cp1252: o defeito de encoding que a Fase 0 mediu
        // no stderr do JDK 17. No fio ele tem de ser erro, não texto torto.
        let mut bytes = b"{\"type\":\"error\",\"message\":\"advers".to_vec();
        bytes.push(0xE1);
        bytes.extend_from_slice(b"rios\"}\n");
        let lidas = ler_tudo(bytes);
        assert!(matches!(&lidas[..], [LinhaLida::Quebrada { erro, .. }] if erro.contains("UTF-8")));
    }

    #[test]
    fn linha_sem_fim_no_teto_e_recusada_pelo_tamanho() {
        // `read_until` com `take(MAX)` devolve exatamente o teto quando a
        // linha não acaba; é esse buffer que `interpretar` recebe.
        let teto = usize::try_from(MAX_LINHA_BYTES).unwrap();
        let no_teto = vec![b'x'; teto];
        assert!(matches!(interpretar(&no_teto), Some(LinhaLida::Quebrada { erro, .. }) if erro.contains("passou de")));
        // Um byte a menos, sem `'\n'`, é só a última linha do arquivo: o
        // defeito, se houver, é de JSON, não de tamanho.
        let quase = vec![b'x'; teto - 1];
        assert!(matches!(interpretar(&quase), Some(LinhaLida::Quebrada { erro, .. }) if !erro.contains("passou de")));
    }

    #[test]
    fn stderr_guarda_so_as_ultimas_linhas() {
        let cauda: Cauda = Arc::new(Mutex::new(VecDeque::new()));
        let texto: String = (0..(CAUDA_GUARDADA + 10)).map(|i| format!("linha {i}\r\n")).collect();
        ler_stderr(Cursor::new(texto.into_bytes()), &cauda);
        let guardadas = cauda.lock().unwrap();
        assert_eq!(guardadas.len(), CAUDA_GUARDADA);
        assert_eq!(guardadas.front().map(String::as_str), Some("linha 10"));
        assert_eq!(guardadas.back().map(String::as_str), Some(format!("linha {}", CAUDA_GUARDADA + 9).as_str()));
    }

    /// O log do servidor recebido em memória, com o filtro `info` padrão do `main`.
    #[derive(Clone, Default)]
    struct LogEmMemoria(Arc<Mutex<Vec<u8>>>);
    impl Write for LogEmMemoria {
        fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
            self.0.lock().unwrap().extend_from_slice(bytes);
            Ok(bytes.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }
    impl<'a> tracing_subscriber::fmt::MakeWriter<'a> for LogEmMemoria {
        type Writer = LogEmMemoria;
        fn make_writer(&'a self) -> Self::Writer {
            self.clone()
        }
    }

    /// O crash da partida real (arraycopy com length -1 na thread de jogo):
    /// o bloco da `Falha` da ponte chega ao log inteiro, e o ruído do Forge
    /// em volta continua fora do `info`.
    #[test]
    fn stack_trace_de_thread_que_morreu_chega_ao_log_em_error() {
        let stderr = "\
Forge: carregando cartas\r\n\
[ponte] FALHA a thread de jogo morreu: java.lang.ArrayIndexOutOfBoundsException: arraycopy: length -1 is negative\r\n\
\tat java.base/java.lang.System.arraycopy(Native Method)\r\n\
\tat java.base/java.util.ArrayList.remove(ArrayList.java:536)\r\n\
\tat forge.game.trigger.TriggerHandler.runWaitingTriggers(TriggerHandler.java:300)\r\n\
\tCaused by: java.lang.IllegalStateException: causa\r\n\
\tat forge.game.GameAction.checkStateEffects(GameAction.java:1200)\r\n\
[ponte] partida: eventos do Forge=10\r\n\
\tat ruido.SemMarca.linha(SemMarca.java:1)\r\n";
        let log = LogEmMemoria::default();
        let assinante = tracing_subscriber::fmt()
            .with_max_level(tracing::Level::INFO)
            .with_ansi(false)
            .with_writer(log.clone())
            .finish();
        let cauda: Cauda = Arc::new(Mutex::new(VecDeque::new()));
        tracing::subscriber::with_default(assinante, || ler_stderr(Cursor::new(stderr.as_bytes()), &cauda));

        let texto = String::from_utf8(log.0.lock().unwrap().clone()).unwrap();
        let linhas: Vec<&str> = texto.lines().collect();
        assert_eq!(linhas.len(), 6, "o bloco inteiro e só ele:\n{texto}");
        assert!(linhas.iter().all(|l| l.contains("ERROR") && l.contains("forge")), "{texto}");
        assert!(linhas[0].contains("[ponte] FALHA a thread de jogo morreu: java.lang.ArrayIndexOutOfBoundsException"));
        assert!(texto.contains("at java.base/java.lang.System.arraycopy(Native Method)"));
        assert!(texto.contains("Caused by: java.lang.IllegalStateException: causa"));
        assert!(texto.contains("GameAction.checkStateEffects"));
        assert!(!texto.contains("carregando cartas") && !texto.contains("eventos do Forge") && !texto.contains("SemMarca"));
        // A cauda guarda tudo, como antes.
        assert_eq!(cauda.lock().unwrap().len(), 9);
    }
}
