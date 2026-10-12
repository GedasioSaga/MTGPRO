//! `mtg-import` — baixa o catálogo do Scryfall, compila o texto para o IR e grava.
//!
//! Grava na tabela `cards` do MESMO arquivo SQLite que o `mtg-server` lê —
//! o caminho sai de `mtg_db::default_db_path()` (variável `MTG_DB_PATH`, e na
//! falta dela `data/catalog.db`). Não existe banco separado do importador.
//!
//! ```text
//! mtg-import sync --cache .cache/scryfall
//! mtg-import sync --db data/catalog.db --limit 5000
//! mtg-import catalog
//! ```
#![forbid(unsafe_code)]

use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::Instant;

use mtg_core::card::CardDef;
use mtg_forge_ir::recusa::desfecho_do_resumo;
use mtg_import::compile::forge::Barreiras;
use mtg_import::compile::{compile_card_with, FonteComportamento, Fontes};
use mtg_import::forge_fonte::{self, ForgeIndice, Origem};
use mtg_import::{amostra, bancada, forge_java, portao};
use mtg_import::report::{self, CoverageHeader, CoverageReport};
use mtg_oracle::coverage::{self, PoolMask};
use mtg_import::scryfall::{self, reject_reason, PaperOracles, PRINTINGS_BULK};
use mtg_import::store::{imported_card, ImportStore};
use mtg_import::{ImportError, ImportStats};

const DEFAULT_BULK: &str = "oracle_cards";
/// Duas cartas de nome igual e `oracle_id` diferente existem — as seis
/// versões de "Everythingamajig", as faces-frente de Jumpstart. A tabela
/// `cards` tem `name UNIQUE` (é o que dá paginação estável e busca por nome
/// sem ambiguidade), então a segunda em diante é descartada aqui, contada e
/// dita em voz alta, em vez de sumir dentro de um `INSERT OR IGNORE`.
const DUPLICATE_NAME: &str = "nome repetido no bulk (variante de mesmo nome)";
const DEFAULT_REPORT_LINES: usize = 15;
const DEFAULT_COVERAGE_TOP: usize = 50;

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("mtg-import: {e}");
            ExitCode::FAILURE
        }
    }
}

struct SyncArgs {
    cache: PathBuf,
    db: PathBuf,
    bulk: String,
    limit: Option<u64>,
    offline: bool,
    report_lines: usize,
    /// Onde gravar o relatório de padrões não suportados. `None` não grava.
    coverage: Option<PathBuf>,
    coverage_top: usize,
    /// Clone do Forge (`--forge-dir`); sem a flag, `MTG_FORGE_DIR` ou `data/forge`.
    forge_dir: Option<PathBuf>,
    /// `--sem-forge`: ignora o Forge mesmo que exista (prova de que ele nunca
    /// passa na frente: os dois syncs têm de dar o mesmo `compilador`).
    sem_forge: bool,
    /// Arquivo do índice único; sem a flag, `%LOCALAPPDATA%\mtgpro\forge-indice.txt`.
    indice: Option<PathBuf>,
}

fn run() -> Result<(), ImportError> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("sync") => sync(parse_sync_args(&args[1..])?),
        Some("printings") => printings(parse_sync_args(&args[1..])?),
        Some("catalog") => catalog(),
        Some("forge-indice") => forge_indice(&args[1..]),
        Some("forge-portao") => forge_portao(&args[1..]),
        Some("forge-amostra") => forge_amostra(&args[1..]),
        _ => {
            eprintln!("uso:");
            eprintln!("  mtg-import sync [--cache <dir>] [--db <arquivo.db>] [--bulk oracle_cards]");
            eprintln!("      [--limit N] [--offline] [--coverage <arquivo.md>] [--coverage-top 50]");
            eprintln!("      [--forge-dir <clone>] [--indice <arquivo>] [--sem-forge]");
            eprintln!("      Forge: --forge-dir, senão ${FORGE_DIR_ENV}, senão {FORGE_DIR_PADRAO}; ausente = só o compilador.");
            eprintln!("  mtg-import printings [--cache <dir>] [--db <arquivo.db>] [--limit N] [--offline]");
            eprintln!("      Carrega as ARTES (bulk default_cards, ~74 MB). Não toca em regra.");
            eprintln!("  mtg-import catalog");
            eprintln!("  mtg-import forge-indice [--forge-dir <clone>] [--indice <arquivo>] [--db <arquivo.db>]");
            eprintln!("      Gera/lê o índice único dos scripts do Forge e mede quantas cartas têm script.");
            eprintln!("  mtg-import forge-portao [--db <arquivo.db>] [--forge-dir <clone>] [--indice <arquivo>]");
            eprintln!("      [--regras A,B] [--relatorio <arquivo.md>] [--liberadas <arquivo>] [--escrever-liberadas]");
            eprintln!("      [--sem-java] [--fumaca N]");
            eprintln!("      Mede o tradutor do Forge contra o gabarito (N0, N1, N2 na bancada, triagem), varre o Java");
            eprintln!("      do Forge atrás de carta tratada por nome e libera regras por número. --escrever-liberadas");
            eprintln!("      grava mapa/liberadas.txt E mapa/quarentena-java.txt. --fumaca N joga N partidas com");
            eprintln!("      decks das cartas traduzidas.");
            eprintln!("  mtg-import forge-amostra [--db <arquivo.db>] [--forge-dir <clone>] [--n 40] [--semente S]");
            eprintln!("      --saida <arquivo.md> [--chave <arquivo.md>] [--base <liberadas já auditadas>]");
            eprintln!("      Oráculo + IR de N cartas para auditoria cega: toda carta que joga pelo Forge e, se faltar,");
            eprintln!("      sorteio do gabarito com regras liberadas (com --base, só carta com regra fora da base).");
            eprintln!("      A chave (qual é qual) vai num arquivo à parte.");
            eprintln!();
            eprintln!("  --db  arquivo SQLite do catálogo. É o MESMO que o mtg-server lê.");
            eprintln!("        Padrão: ${{{env}}} se definida, senão {default}.",
                env = mtg_db::DB_PATH_ENV, default = mtg_db::DEFAULT_DB_PATH);
            eprintln!("        As cartas importadas convivem com as curadas em Lua na");
            eprintln!("        tabela `cards`; em colisão de nome, a curada é a que vale.");
            Err(ImportError::Api("comando não reconhecido".into()))
        }
    }
}

fn parse_sync_args(args: &[String]) -> Result<SyncArgs, ImportError> {
    let mut out = SyncArgs {
        cache: PathBuf::from(".cache/scryfall"),
        db: mtg_db::default_db_path(),
        bulk: DEFAULT_BULK.to_string(),
        limit: None,
        offline: false,
        report_lines: DEFAULT_REPORT_LINES,
        coverage: None,
        coverage_top: DEFAULT_COVERAGE_TOP,
        forge_dir: None,
        sem_forge: false,
        indice: None,
    };
    let mut i = 0;
    while i < args.len() {
        let flag = args[i].as_str();
        let value = || -> Result<String, ImportError> {
            args.get(i + 1)
                .cloned()
                .ok_or_else(|| ImportError::Api(format!("faltou o valor de {flag}")))
        };
        match flag {
            "--cache" => {
                out.cache = PathBuf::from(value()?);
                i += 2;
            }
            "--db" => {
                out.db = PathBuf::from(value()?);
                i += 2;
            }
            "--bulk" => {
                out.bulk = value()?;
                i += 2;
            }
            "--limit" => {
                let raw = value()?;
                out.limit = Some(
                    raw.parse::<u64>()
                        .map_err(|_| ImportError::Api(format!("--limit inválido: {raw}")))?,
                );
                i += 2;
            }
            "--report" => {
                let raw = value()?;
                out.report_lines = raw
                    .parse::<usize>()
                    .map_err(|_| ImportError::Api(format!("--report inválido: {raw}")))?;
                i += 2;
            }
            "--coverage" => {
                out.coverage = Some(PathBuf::from(value()?));
                i += 2;
            }
            "--coverage-top" => {
                let raw = value()?;
                out.coverage_top = raw
                    .parse::<usize>()
                    .map_err(|_| ImportError::Api(format!("--coverage-top inválido: {raw}")))?;
                i += 2;
            }
            "--offline" => {
                out.offline = true;
                i += 1;
            }
            "--forge-dir" => {
                out.forge_dir = Some(PathBuf::from(value()?));
                i += 2;
            }
            "--indice" => {
                out.indice = Some(PathBuf::from(value()?));
                i += 2;
            }
            "--sem-forge" => {
                out.sem_forge = true;
                i += 1;
            }
            other => return Err(ImportError::Api(format!("opção desconhecida: {other}"))),
        }
    }
    Ok(out)
}

/// Variável que aponta o clone do Forge quando `--forge-dir` não vem.
const FORGE_DIR_ENV: &str = "MTG_FORGE_DIR";
const FORGE_DIR_PADRAO: &str = "data/forge";

/// Clone do Forge: `--forge-dir`, senão `MTG_FORGE_DIR`, senão `data/forge`.
fn forge_dir_escolhido(flag: Option<PathBuf>) -> PathBuf {
    flag.or_else(|| std::env::var_os(FORGE_DIR_ENV).map(PathBuf::from))
        .unwrap_or_else(|| PathBuf::from(FORGE_DIR_PADRAO))
}

/// Carrega o índice do Forge imprimindo o que o usuário precisa ver.
fn carregar_forge(dir: &Path, indice: Option<PathBuf>) -> Result<ForgeIndice, ImportError> {
    let cache = indice.or_else(forge_fonte::caminho_cache_padrao);
    let carga = ForgeIndice::carregar(dir, cache.as_deref(), |m| println!("{m}"))?;
    let origem = match &carga.origem {
        Origem::Cache => "lido do índice único".to_string(),
        Origem::Gerado { motivo } => format!("GERADO agora ({motivo})"),
        Origem::SemCache { motivo } => format!("lido do clone, sem índice ({motivo})"),
    };
    println!("fonte Forge ........... {} (commit {})", dir.display(), carga.indice.commit);
    println!("    índice ............ {origem} em {:.1}s", carga.segundos);
    println!(
        "    scripts ........... {} cartas, {} fichas",
        carga.indice.total_cartas(),
        carga.indice.total_fichas()
    );
    Ok(carga.indice)
}

/// `mtg-import forge-indice` — gera ou lê o índice e mede a paridade de nomes.
fn forge_indice(args: &[String]) -> Result<(), ImportError> {
    let mut forge_dir = None;
    let mut indice = None;
    let mut db = None;
    let mut i = 0;
    while i < args.len() {
        let valor = || args.get(i + 1).cloned().ok_or_else(|| ImportError::Api(format!("faltou o valor de {}", args[i])));
        match args[i].as_str() {
            "--forge-dir" => forge_dir = Some(PathBuf::from(valor()?)),
            "--indice" => indice = Some(PathBuf::from(valor()?)),
            "--db" => db = Some(PathBuf::from(valor()?)),
            outra => return Err(ImportError::Api(format!("opção desconhecida: {outra}"))),
        }
        i += 2;
    }
    let dir = forge_dir_escolhido(forge_dir);
    if !dir.is_dir() {
        return Err(ImportError::Forge(format!("fonte Forge ausente: {}", dir.display())));
    }
    let idx = carregar_forge(&dir, indice)?;
    if let Some(db) = db {
        let store = mtg_db::CardStore::open(&db)?;
        let nomes = store.nomes()?;
        let com = nomes.iter().filter(|n| idx.script(n).is_some()).count();
        println!("catálogo com script ... {com} de {} cartas ({})", nomes.len(), db.display());
    }
    Ok(())
}

/// Opções de `forge-portao`.
struct PortaoArgs {
    db: PathBuf,
    forge_dir: Option<PathBuf>,
    indice: Option<PathBuf>,
    /// Só filtra a TABELA impressa; a liberação é sempre sobre tudo.
    regras: Option<BTreeSet<String>>,
    relatorio: Option<PathBuf>,
    liberadas: Option<PathBuf>,
    escrever_liberadas: bool,
    /// `--sem-java`: pula a varredura (e não regrava a quarentena).
    sem_java: bool,
    /// `--fumaca N`: N partidas com decks das cartas traduzidas (0 = não roda).
    fumaca: u64,
}

fn parse_portao_args(args: &[String]) -> Result<PortaoArgs, ImportError> {
    let mut out = PortaoArgs {
        db: mtg_db::default_db_path(),
        forge_dir: None,
        indice: None,
        regras: None,
        relatorio: None,
        liberadas: None,
        escrever_liberadas: false,
        sem_java: false,
        fumaca: 0,
    };
    let mut i = 0;
    while i < args.len() {
        let flag = args[i].as_str();
        match flag {
            "--escrever-liberadas" | "--sem-java" => {
                out.escrever_liberadas |= flag == "--escrever-liberadas";
                out.sem_java |= flag == "--sem-java";
                i += 1;
                continue;
            }
            _ => {}
        }
        let valor = args.get(i + 1).cloned().ok_or_else(|| ImportError::Api(format!("faltou o valor de {flag}")))?;
        match flag {
            "--db" => out.db = PathBuf::from(valor),
            "--forge-dir" => out.forge_dir = Some(PathBuf::from(valor)),
            "--indice" => out.indice = Some(PathBuf::from(valor)),
            "--regras" => out.regras = Some(valor.split(',').map(|s| s.trim().to_string()).collect()),
            "--relatorio" => out.relatorio = Some(PathBuf::from(valor)),
            "--liberadas" => out.liberadas = Some(PathBuf::from(valor)),
            "--fumaca" => {
                out.fumaca = valor.parse().map_err(|_| ImportError::Api(format!("--fumaca inválido: {valor}")))?;
            }
            outra => return Err(ImportError::Api(format!("opção desconhecida: {outra}"))),
        }
        i += 2;
    }
    if out.escrever_liberadas && out.sem_java {
        // Liberar sem medir a quarentena gravaria liberadas novas com a
        // quarentena velha: as duas saem da MESMA rodada ou nenhuma sai.
        return Err(ImportError::Forge("--escrever-liberadas exige a varredura do Java (tire --sem-java)".into()));
    }
    Ok(out)
}

/// Escreve um arquivo, criando a pasta.
fn gravar(caminho: &Path, texto: &str) -> Result<(), ImportError> {
    if let Some(pasta) = caminho.parent().filter(|p| !p.as_os_str().is_empty()) {
        std::fs::create_dir_all(pasta).map_err(|e| ImportError::Io { path: pasta.display().to_string(), source: e })?;
    }
    std::fs::write(caminho, texto).map_err(|e| ImportError::Io { path: caminho.display().to_string(), source: e })
}

/// `mtg-import forge-portao` — mede o tradutor do Forge contra o gabarito
/// (cartas que já jogam por Lua ou pelo compilador) e libera regras por número.
fn forge_portao(args: &[String]) -> Result<(), ImportError> {
    let a = parse_portao_args(args)?;
    let dir = forge_dir_escolhido(a.forge_dir.clone());
    if !dir.is_dir() {
        return Err(ImportError::Forge(format!("fonte Forge ausente: {}", dir.display())));
    }
    let inicio_total = Instant::now();
    let idx = carregar_forge(&dir, a.indice.clone())?;
    let store = mtg_db::CardStore::open(&a.db)?;
    let gabarito = store.gabarito_forge()?;
    let triagens = portao::Triagens::embutida().map_err(ImportError::Forge)?;
    let inicio = Instant::now();
    let res = portao::rodar(&idx, &gabarito, &triagens, 400);
    let segundos = inicio.elapsed().as_secs_f64();

    println!("banco ................. {}", a.db.display());
    println!("gabarito .............. {} cartas (lua + compilador + compilador-2a)", res.gabarito);
    println!("    N0 aceitas ........ {} ({:.1}% do gabarito)", res.aceitas(), percent(res.aceitas(), res.gabarito));
    println!("    N0 recusadas ...... {}", res.recusadas_total());
    for (d, n) in res.recusas_por_desfecho() {
        println!("        {n:>6}  {}", d.rotulo());
    }
    println!("    N1 iguais ......... {}", res.iguais);
    println!("    N2 equivalentes ... {} (de {} que chegaram à bancada)", res.equivalentes, res.n2.len());
    println!("    forge-certo ....... {} (triagem: fora do denominador)", res.forge_certo);
    println!("    divergentes ....... {} ({} sem triagem)", res.divergentes, res.sem_triagem.len());
    println!("    PANIC ............. {}", res.panics);
    println!("    definition ilegível {}", res.ilegiveis);
    println!(
        "    concordância global {:.2}% (trava {:.0}%: {})",
        res.concordancia_global() * 100.0,
        portao::CONCORDANCIA_GLOBAL * 100.0,
        if res.trava_global_ok() { "ok" } else { "NÃO passa: nada é liberado" }
    );
    println!(
        "tempo do portão ....... {segundos:.1}s (N0+N1 {:.1}s, N2 {:.1}s)",
        res.segundos_n0_n1, res.segundos_n2
    );
    for (nome, d) in &res.n2 {
        // 160 cortava a ação escolhida: sem ela não se vê onde dois rastros se separam.
        println!("    N2 {nome}: {}", corta_linha(d, 3200));
    }
    for (nome, m) in &res.panics_detalhe {
        println!("    PANIC {nome}: {m}");
    }
    println!();
    for linha in portao::tabela(&res, a.regras.as_ref()) {
        println!("{linha}");
    }

    let java = if a.sem_java {
        println!();
        println!("quarentena do Java .... pulada (--sem-java)");
        None
    } else {
        Some(varrer_java(&dir, &idx, &store)?)
    };

    let liberadas = res.liberadas();
    let fumaca = if a.fumaca > 0 {
        let mut pool = res.traduzidas_liberadas(&liberadas);
        let ja: BTreeSet<String> = pool.iter().map(|d| d.name.clone()).collect();
        let do_banco = defs_da_fonte(&store, "forge")?;
        let do_banco_total = do_banco.len();
        pool.extend(do_banco.into_iter().filter(|d| !ja.contains(&d.name)));
        println!();
        println!(
            "fumaça ................ pool de {} cartas ({} traduzidas do gabarito com regras liberadas + {} do banco via Forge)",
            pool.len(),
            ja.len(),
            do_banco_total
        );
        let f = bancada::fumaca(&pool, a.fumaca);
        imprimir_fumaca(&f);
        Some(f)
    } else {
        None
    };

    let relatorio = a.relatorio.clone().or_else(|| {
        forge_fonte::caminho_cache_padrao().and_then(|p| p.parent().map(|d| d.join("forge-portao.md")))
    });
    if let Some(caminho) = relatorio {
        let mut md = portao::markdown(&res, &idx.commit, segundos);
        if let Some(v) = &java {
            md.push_str(&markdown_java(v));
        }
        if let Some(f) = &fumaca {
            md.push_str(&markdown_fumaca(f));
        }
        gravar(&caminho, &md)?;
        println!();
        println!("relatório ............. {}", caminho.display());
    }

    if a.escrever_liberadas {
        let caminho = a.liberadas.clone().unwrap_or_else(|| PathBuf::from(mtg_forge_ir::liberacao::CAMINHO_LIBERADAS));
        gravar(&caminho, &portao::texto_liberadas(&res, &idx.commit))?;
        println!("liberadas gravadas .... {} regras em {} (recompile para valer no sync)", liberadas.len(), caminho.display());
        if let Some(v) = &java {
            let caminho = PathBuf::from(mtg_forge_ir::mapa::CAMINHO_QUARENTENA_JAVA);
            gravar(&caminho, &texto_quarentena(v, &idx.commit))?;
            println!("quarentena gravada .... {} cartas em {}", v.cartas.len(), caminho.display());
        }
    } else {
        println!("liberadas (não gravadas; use --escrever-liberadas): {} regras", liberadas.len());
    }
    println!("tempo total ........... {:.1}s", inicio_total.elapsed().as_secs_f64());
    Ok(())
}

fn corta_linha(s: &str, max: usize) -> String {
    match s.char_indices().nth(max) {
        Some((i, _)) => format!("{}…", s.get(..i).unwrap_or_default()),
        None => s.to_string(),
    }
}

/// `CardDef` das linhas jogáveis de uma fonte (as ilegíveis são contadas e
/// ditas em voz alta, não somem).
fn defs_da_fonte(store: &mtg_db::CardStore, fonte: &str) -> Result<Vec<CardDef>, ImportError> {
    let mut out = Vec::new();
    let mut ilegiveis = 0u64;
    for l in store.jogaveis_da_fonte(fonte)? {
        match serde_json::from_str::<CardDef>(&l.definition) {
            Ok(d) => out.push(d),
            Err(_) => ilegiveis += 1,
        }
    }
    if ilegiveis > 0 {
        println!("aviso: {ilegiveis} linhas de fonte '{fonte}' com definition ilegível ficaram de fora");
    }
    Ok(out)
}

/// Varre o Java do Forge e imprime o resumo da quarentena automática.
fn varrer_java(dir: &Path, idx: &ForgeIndice, store: &mtg_db::CardStore) -> Result<forge_java::Varredura, ImportError> {
    let mut nomes: HashSet<String> = idx.nomes_de_scripts().into_iter().collect();
    for n in store.nomes()? {
        nomes.extend(n.split(" // ").map(str::to_string));
        nomes.insert(n);
    }
    let v = forge_java::varrer(dir, &nomes)?;
    println!();
    println!(
        "quarentena do Java .... {} cartas ({} arquivos, {} linhas em {:.1}s; {} só em {} ignoradas)",
        v.cartas.len(),
        v.arquivos,
        v.linhas,
        v.segundos,
        v.ignoradas.len(),
        forge_java::METODO_IGNORADO
    );
    for (m, n) in v.por_modulo() {
        println!("    {n:>5}  {m}");
    }
    Ok(v)
}

fn texto_quarentena(v: &forge_java::Varredura, commit: &str) -> String {
    let cabecalho = vec![
        "Cartas que o Java do Forge trata por NOME (plano-tradutor.md §6.4 item 5): o sync as recusa.".to_string(),
        "Escrito SÓ pelo portão (mtg-import forge-portao --escrever-liberadas); não editar à mão.".to_string(),
        format!("commit {commit}"),
        format!(
            "varridos: {} | ignorado: corpo de {} (só previsão de dano da IA) | {} cartas",
            forge_java::MODULOS.join(", "),
            forge_java::METODO_IGNORADO,
            v.cartas.len()
        ),
        "Formato: nome<TAB>módulos.".to_string(),
    ];
    mtg_forge_ir::mapa::formatar_quarentena_java(&v.cartas, &cabecalho)
}

fn markdown_java(v: &forge_java::Varredura) -> String {
    let mut md = format!(
        "\n## Quarentena automática do Java\n\n{} cartas; {} arquivos, {} linhas, {:.1} s.\n\n",
        v.cartas.len(),
        v.arquivos,
        v.linhas,
        v.segundos
    );
    for (nome, modulos) in &v.cartas {
        md.push_str(&format!("- {nome} ({})\n", modulos.iter().map(String::as_str).collect::<Vec<_>>().join(", ")));
    }
    md.push_str(&format!("\nIgnoradas (só dentro de `{}`): {}\n", forge_java::METODO_IGNORADO, v.ignoradas.len()));
    for nome in &v.ignoradas {
        md.push_str(&format!("- {nome}\n"));
    }
    md
}

fn imprimir_fumaca(f: &bancada::Fumaca) {
    println!(
        "    {} partidas em {:.1}s: {} vitórias, {} empates por teto de turnos, {} por trava, {} panic, {} em andamento",
        f.partidas,
        f.segundos,
        f.vitorias,
        f.empates_teto,
        f.empates_trava.len(),
        f.panics.len(),
        f.em_andamento.len()
    );
    println!(
        "    cartas do pool lançadas/jogadas ao menos uma vez: {} de {} ({} lançamentos)",
        f.cartas_lancadas, f.cartas_no_pool, f.lancamentos
    );
    println!(
        "    empate {:.1}% (teto 50%) → {}",
        f.taxa_empate(),
        if f.passou() { "PASSOU" } else { "NÃO PASSOU" }
    );
    for p in f.panics.iter().chain(&f.empates_trava).take(10) {
        println!("    {p}");
    }
}

fn markdown_fumaca(f: &bancada::Fumaca) -> String {
    let mut md = format!(
        "\n## Fumaça em partida\n\n{} partidas em {:.1} s: {} vitórias, {} empates por teto, {} por trava, {} panic. \
         Empate {:.1}% (teto 50%): {}. Cartas do pool lançadas: {} de {} ({} lançamentos).\n\n",
        f.partidas,
        f.segundos,
        f.vitorias,
        f.empates_teto,
        f.empates_trava.len(),
        f.panics.len(),
        f.taxa_empate(),
        if f.passou() { "PASSOU" } else { "NÃO PASSOU" },
        f.cartas_lancadas,
        f.cartas_no_pool,
        f.lancamentos
    );
    for p in f.panics.iter().chain(&f.empates_trava) {
        md.push_str(&format!("- {p}\n"));
    }
    md
}

/// `mtg-import forge-amostra` — amostra para a auditoria cega das cartas que
/// jogam pelo Forge. Toda carta nova entra; se não chegar a `--n`, completa
/// com cartas do gabarito cuja tradução só usa regras liberadas (a CHAVE diz
/// qual é qual; o arquivo do auditor não).
fn forge_amostra(args: &[String]) -> Result<(), ImportError> {
    let mut db = mtg_db::default_db_path();
    let mut forge_dir = None;
    let mut indice = None;
    let mut n: usize = 40;
    let mut semente = amostra::SEMENTE_PADRAO;
    let mut saida: Option<PathBuf> = None;
    let mut chave: Option<PathBuf> = None;
    let mut base: Option<PathBuf> = None;
    let mut i = 0;
    while i < args.len() {
        let flag = args[i].as_str();
        let valor = args.get(i + 1).cloned().ok_or_else(|| ImportError::Api(format!("faltou o valor de {flag}")))?;
        match flag {
            "--db" => db = PathBuf::from(valor),
            "--forge-dir" => forge_dir = Some(PathBuf::from(valor)),
            "--indice" => indice = Some(PathBuf::from(valor)),
            "--n" => n = valor.parse().map_err(|_| ImportError::Api(format!("--n inválido: {valor}")))?,
            "--semente" => semente = valor.parse().map_err(|_| ImportError::Api(format!("--semente inválida: {valor}")))?,
            "--saida" => saida = Some(PathBuf::from(valor)),
            "--chave" => chave = Some(PathBuf::from(valor)),
            "--base" => base = Some(PathBuf::from(valor)),
            outra => return Err(ImportError::Api(format!("opção desconhecida: {outra}"))),
        }
        i += 2;
    }
    let saida = saida.ok_or_else(|| ImportError::Api("faltou --saida <arquivo.md>".into()))?;
    let chave = chave.unwrap_or_else(|| saida.with_extension("chave.md"));
    // `--base`: liberadas de um lote JÁ auditado; o complemento do gabarito só
    // pega carta que usa ao menos uma regra fora dela.
    let base_texto = match &base {
        Some(p) => Some(std::fs::read_to_string(p).map_err(|e| ImportError::Io { path: p.display().to_string(), source: e })?),
        None => None,
    };
    let base_pecas: Option<BTreeSet<String>> =
        base_texto.as_deref().map(|t| mtg_forge_ir::liberacao::ler(t).into_iter().map(str::to_string).collect());
    let store = mtg_db::CardStore::open(&db)?;
    let novas = store.jogaveis_da_fonte("forge")?;
    let mut gabarito_liberado: Vec<mtg_db::LinhaGabarito> = Vec::new();
    if novas.len() < n {
        let dir = forge_dir_escolhido(forge_dir);
        if !dir.is_dir() {
            return Err(ImportError::Forge(format!(
                "só {} cartas novas e fonte Forge ausente ({}) para completar a amostra",
                novas.len(),
                dir.display()
            )));
        }
        let idx = carregar_forge(&dir, indice)?;
        let gabarito = store.gabarito_forge()?;
        let oraculo: std::collections::HashMap<&str, &str> =
            gabarito.iter().map(|l| (l.name.as_str(), l.oracle_text.as_str())).collect();
        let res = portao::rodar(&idx, &gabarito, &portao::Triagens::default(), 0);
        let liberadas: BTreeSet<String> = mtg_forge_ir::liberacao::liberadas().iter().map(|s| s.to_string()).collect();
        // Carta sem peça nenhuma (criatura baunilha) não exercita regra do
        // tradutor: entraria na amostra só para diluir a auditoria.
        let com_regra =
            res.traduzidas.into_iter().filter(|(_, p)| amostra::entra_no_complemento(p, &liberadas, base_pecas.as_ref()));
        for (d, _) in com_regra {
            gabarito_liberado.push(mtg_db::LinhaGabarito {
                oracle_text: oraculo.get(d.name.as_str()).copied().unwrap_or_default().to_string(),
                behavior_source: "gabarito".into(),
                definition: serde_json::to_string(&d)?,
                faces: false,
                name: d.name,
            });
        }
        gabarito_liberado.sort_by(|a, b| a.name.cmp(&b.name));
    }
    let sel = amostra::compor(&novas, &gabarito_liberado, n, semente);
    if sel.linhas.is_empty() {
        return Err(ImportError::Forge(format!("nada para auditar em {}: rode o sync com o Forge antes", db.display())));
    }
    gravar(&saida, &amostra::markdown(&sel, semente))?;
    let mut md_chave = amostra::markdown_chave(&sel, semente);
    if let (Some(p), Some(b)) = (&base, &base_pecas) {
        md_chave.push_str(&format!(
            "\nComplemento restrito a cartas com ao menos uma regra fora de `{}` ({} regras já auditadas).\n",
            p.display(),
            b.len()
        ));
    }
    gravar(&chave, &md_chave)?;
    let n_novas = sel.chave.iter().filter(|(_, g)| *g == amostra::Grupo::Nova).count();
    println!(
        "amostra ............... {} cartas (semente {semente}): {n_novas} novas de {} + {} do gabarito liberado de {}",
        sel.linhas.len(),
        sel.total_novas,
        sel.linhas.len().saturating_sub(n_novas),
        sel.total_gabarito
    );
    println!("    para o auditor .... {}", saida.display());
    println!("    chave (não enviar)  {}", chave.display());
    Ok(())
}

fn catalog() -> Result<(), ImportError> {
    for item in scryfall::fetch_catalog()? {
        println!(
            "{:<16} {:<30} {}",
            item.kind,
            item.updated_at.as_deref().unwrap_or("-"),
            item.best_uri().unwrap_or("-")
        );
    }
    Ok(())
}

/// Só aceita URL de imagem em `https://`.
///
/// A URL vem de JSON de terceiro e termina num `<img src>` da interface.
/// Nenhum esquema exótico é explorável pelo caminho de hoje — React escapa
/// atributo e navegador não roda `javascript:` em `img` —, mas barrar na
/// ingestão elimina a classe inteira na fonte, em vez de depender do
/// comportamento atual do navegador continuar valendo.
fn imagem_https(url: Option<&str>) -> Option<String> {
    url.filter(|u| u.starts_with("https://")).map(str::to_string)
}

/// Lista do Scryfall na forma que `printings` guarda: separada por vírgula, e
/// `None` quando vem vazia ou ausente — lista vazia gravada como `""` faria a
/// interface ler "existe, mas sem acabamento nenhum", que é outra afirmação.
fn lista_em_texto(lista: Option<&[String]>) -> Option<String> {
    lista.filter(|v| !v.is_empty()).map(|v| v.join(","))
}

/// `mtg-import printings` — carrega as artes e edições.
///
/// Separado de `sync` de propósito, e a separação é a decisão inteira: `sync`
/// compila texto para a IR que o motor executa, e uma carta só precisa disso
/// UMA vez, por `oracle_id`. Aqui não se compila nada — impressão é dado de
/// apresentação, e as ~110 mil linhas do `default_cards` passariam pelo
/// compilador em vão, produzindo 110 mil vezes a mesma regra.
///
/// Ver `docs/DECK_EDITOR.md`: "o motor nunca vê impressão".
fn printings(mut args: SyncArgs) -> Result<(), ImportError> {
    // Quem não pediu `--bulk` quer o das impressões: o padrão de `sync` aqui
    // carregaria uma arte por carta, que é justamente o que já temos.
    if args.bulk == DEFAULT_BULK {
        args.bulk = PRINTINGS_BULK.to_string();
    }

    let (path, updated_at) = if args.offline {
        let path = args.cache.join(format!("{}.jsonl.gz", args.bulk));
        if !path.is_file() {
            return Err(ImportError::Api(format!(
                "modo offline mas {} não está em cache",
                path.display()
            )));
        }
        let updated_at = scryfall::cached_meta(&args.cache, &args.bulk)
            .map(|m| m.updated_at)
            .unwrap_or_else(|| "cache sem metadado".to_string());
        (path, updated_at)
    } else {
        let outcome = scryfall::download_bulk(&args.bulk, &args.cache)?;
        println!(
            "bulk {} de {} ({:.1} MB) — {}",
            args.bulk,
            outcome.updated_at,
            outcome.bytes as f64 / 1_048_576.0,
            if outcome.downloaded { "baixado agora" } else { "cache em dia, sem download" }
        );
        (outcome.path, outcome.updated_at)
    };

    let mut store = ImportStore::open(&args.db)?;
    println!("banco do catálogo ..... {} (o mesmo que o mtg-server lê)", args.db.display());

    let started = Instant::now();
    let stream = scryfall::stream_cards(&path)?;
    let mut lidas = 0u64;
    let mut sem_id = 0u64;
    let mut sem_arte = 0u64;
    let mut ilegiveis = 0u64;
    // Só para carga completa. Com `--limit` a lista fica parcial e podar por ela
    // apagaria tudo que o limite não alcançou.
    let mut vistos: Vec<String> = Vec::new();

    for entry in stream {
        // Uma linha ilegível não pode derrubar as outras 116 mil. `sync` já
        // trata assim (ver `import_file`); replicar aqui é o mínimo para uma
        // carga que lê JSON de terceiro.
        let card = match entry {
            Ok(c) => c,
            Err(_) => {
                ilegiveis += 1;
                continue;
            }
        };
        if let Some(limite) = args.limit {
            if lidas >= limite {
                break;
            }
        }
        lidas += 1;

        let Some(printing_id) = card.id.clone() else {
            // Sem `id` a linha não tem identidade de impressão. É a chave
            // primária: sem ela não há o que gravar nem o que atualizar depois.
            sem_id += 1;
            continue;
        };
        let Some(name) = card.name.clone() else {
            sem_id += 1;
            continue;
        };

        let art_crop = imagem_https(card.image("art_crop"));
        let normal = imagem_https(card.image("normal"));
        if art_crop.is_none() && normal.is_none() {
            // Impressão sem imagem nenhuma não serve a uma galeria de artes.
            // Existe (tokens digitais, cartas de placeholder), e gravá-la
            // renderia um buraco na grade.
            sem_arte += 1;
            continue;
        }

        vistos.push(printing_id.clone());
        store.push_printing(mtg_db::Printing {
            printing_id,
            oracle_id: card.oracle_id.clone(),
            name,
            set_code: card.set.clone().unwrap_or_default().to_uppercase(),
            set_name: card.set_name.clone().unwrap_or_default(),
            collector_num: card.collector_number.clone().unwrap_or_default(),
            released_at: card.released_at.clone(),
            frame_effects: lista_em_texto(card.frame_effects.as_deref()),
            promo: card.promo.unwrap_or(false),
            image_art_crop: art_crop,
            image_normal: normal,
            artist: card.effective_artist().map(str::to_string),
            finishes: lista_em_texto(card.finishes.as_deref()),
            promo_types: lista_em_texto(card.promo_types.as_deref()),
        })?;
    }
    store.flush_printings()?;
    let removidas = match args.limit {
        None => store.prune_printings_stale(&vistos)?,
        Some(_) => 0,
    };

    let elapsed = started.elapsed();
    store.set_meta("printings_bulk_updated_at", &updated_at)?;
    store.set_meta("printings_total", &store.printing_count()?.to_string())?;
    store.checkpoint()?;

    println!("linhas lidas .......... {lidas}");
    println!("impressões gravadas ... {}", store.printings_written());
    if sem_id > 0 {
        println!("    sem id ou nome ....... {sem_id} (linha sem identidade de impressão)");
    }
    if sem_arte > 0 {
        println!("    sem imagem ........... {sem_arte} (não renderizáveis numa galeria)");
    }
    if ilegiveis > 0 {
        println!("    linha JSON ilegível .. {ilegiveis}");
    }
    if removidas > 0 {
        println!("    removidas ............ {removidas} (saíram do bulk do Scryfall)");
    }
    println!("no banco, no total .... {}", store.printing_count()?);
    println!("tempo ................. {:.1}s", elapsed.as_secs_f64());
    let db_bytes = std::fs::metadata(&args.db).map(|m| m.len()).unwrap_or(0);
    println!("banco ................. {:.1} MB", db_bytes as f64 / 1_048_576.0);
    Ok(())
}

fn sync(args: SyncArgs) -> Result<(), ImportError> {
    let (path, updated_at, downloaded) = if args.offline {
        let path = args.cache.join(format!("{}.jsonl.gz", args.bulk));
        if !path.is_file() {
            return Err(ImportError::Api(format!(
                "modo offline mas {} não está em cache",
                path.display()
            )));
        }
        // O carimbo vem do metadado gravado no download, não da palavra
        // "cache": o relatório precisa dizer de quando são os números.
        let updated_at = scryfall::cached_meta(&args.cache, &args.bulk)
            .map(|m| m.updated_at)
            .unwrap_or_else(|| "cache sem metadado".to_string());
        (path, updated_at, false)
    } else {
        let outcome = scryfall::download_bulk(&args.bulk, &args.cache)?;
        println!(
            "bulk {} de {} ({:.1} MB) — {}",
            args.bulk,
            outcome.updated_at,
            outcome.bytes as f64 / 1_048_576.0,
            if outcome.downloaded { "baixado agora" } else { "cache em dia, sem download" }
        );
        (outcome.path, outcome.updated_at, outcome.downloaded)
    };
    let _ = downloaded;

    let paper = paper_oracles(&args)?;
    let forge = fonte_forge(&args)?;
    let fontes = match forge.as_ref() {
        Some(f) => {
            // Arquivo de barreira malformado derruba o sync: barreira vazia em
            // silêncio deixaria jogar a carta que ela existe para barrar.
            let barreiras = Barreiras::embutidas().map_err(ImportError::Forge)?;
            println!(
                "    barreiras ......... {} bloqueadas à mão, {} na quarentena do Java",
                barreiras.total_bloqueadas(),
                barreiras.total_java()
            );
            Fontes::com_forge(f, barreiras)
        }
        None => Fontes::nenhuma(),
    };

    let mut store = ImportStore::open(&args.db)?;
    println!("banco do catálogo ..... {} (o mesmo que o mtg-server lê)", args.db.display());
    // Lido ANTES de gravar: é contra isto que o resumo diz quantas cartas o
    // compilador tomou do Forge nesta carga.
    let antes_forge = store.oracle_ids_via_forge()?;
    let mut coverage = CoverageReport::new();
    let started = Instant::now();
    let mut seen_ids: Vec<String> = Vec::new();
    let entrada = Entrada { limit: args.limit, paper: paper.as_ref(), fontes, antes_forge: &antes_forge };
    let stats = import_file(&path, &mut store, &entrada, &mut coverage, &mut seen_ids)?;
    // Carga parcial não pode podar: `--limit 500` apagaria as outras 32 mil.
    let pruned = match args.limit {
        None => store.prune_stale(&seen_ids)?,
        Some(_) => 0,
    };
    let elapsed = started.elapsed();
    store.set_meta("bulk_kind", &args.bulk)?;
    store.set_meta("bulk_updated_at", &updated_at)?;
    store.set_meta("cards_total", &stats.total_lines.to_string())?;
    store.set_meta("cards_playable", &stats.playable.to_string())?;
    match &forge {
        Some(f) => {
            store.set_meta("forge_commit", &f.commit)?;
            store.set_meta("forge_jogaveis", &stats.playable_forge.to_string())?;
            store.set_meta("forge_liberadas_versao", &mtg_forge_ir::liberacao::versao())?;
        }
        None => {
            store.set_meta("forge_commit", "ausente")?;
            store.set_meta("forge_jogaveis", "0")?;
        }
    }
    // Sem o checkpoint o grosso do dado fica no `-wal` e o tamanho medido do
    // arquivo principal mentiria.
    store.checkpoint()?;

    print_summary(&stats, &store, args.report_lines)?;
    print_forge_summary(&stats, &store, forge.as_ref(), args.report_lines)?;
    if pruned > 0 {
        println!("    removidas de carga anterior  {pruned} (cartas que a entrada agora recusa)");
    }
    println!("tempo de importação ... {:.1}s", elapsed.as_secs_f64());
    let db_bytes = std::fs::metadata(&args.db).map(|m| m.len()).unwrap_or(0);
    println!("banco ................. {:.1} MB ({})", db_bytes as f64 / 1_048_576.0, args.db.display());

    if let Some(target) = &args.coverage {
        // O relatório de cobertura mede o COMPILADOR: carta que só joga pelo
        // Forge conta como não jogável aqui, com o motivo do compilador.
        let header = CoverageHeader {
            total_lines: stats.total_lines,
            rejected: stats.total_rejected(),
            playable: stats.playable.saturating_sub(stats.playable_forge),
            unplayable: stats.unplayable + stats.playable_forge,
            elapsed_secs: elapsed.as_secs_f64(),
            db_bytes,
        };
        let markdown = report::to_markdown(&coverage, &header, &updated_at, args.coverage_top);
        if let Some(dir) = target.parent() {
            if !dir.as_os_str().is_empty() {
                std::fs::create_dir_all(dir)
                    .map_err(|e| ImportError::Io { path: dir.display().to_string(), source: e })?;
            }
        }
        std::fs::write(target, markdown)
            .map_err(|e| ImportError::Io { path: target.display().to_string(), source: e })?;
        println!("relatório de padrões .. {}", target.display());
    }
    Ok(())
}

/// Quem existe em papel, lido do bulk por impressão.
///
/// O `oracle_cards` sozinho não sabe responder isso: ele traz UMA impressão por
/// carta, e quando o Scryfall escolhe a de MTGO a carta parece digital. Sem
/// esta varredura, Tundra, Wheel of Fortune e Goblin Lackey não entram no
/// catálogo.
///
/// A varredura não respeita `--limit` de propósito: o limite corta quantas
/// cartas se compila, não altera a verdade sobre quais existem em papel. Um
/// conjunto parcial recusaria carta boa que o limite alcançasse.
fn paper_oracles(args: &SyncArgs) -> Result<Option<PaperOracles>, ImportError> {
    if !args.offline {
        // `download_bulk` valida por `updated_at`: com o cache em dia isto não
        // baixa nada, e é por isso que o caminho online pode pedir sempre.
        scryfall::download_bulk(PRINTINGS_BULK, &args.cache)?;
    }

    let started = Instant::now();
    let Some(paper) = scryfall::cached_paper_oracles(&args.cache)? else {
        // Recusar a carga inteira por causa de um bulk auxiliar seria pior que
        // seguir; recuar em silêncio, também. Então diz o preço em voz alta.
        eprintln!("aviso: {PRINTINGS_BULK} não está em cache e o modo é --offline — cerca de mil");
        eprintln!("       cartas com impressão em papel (Tundra, Wheel of Fortune, Goblin Lackey)");
        eprintln!("       ficarão de fora. Rode `mtg-import printings` uma vez, sem --offline.");
        return Ok(None);
    };
    println!(
        "cartas com papel ...... {} (de {PRINTINGS_BULK}, {:.1}s)",
        paper.len(),
        started.elapsed().as_secs_f64()
    );
    if paper.unreadable > 0 {
        println!("    linha JSON ilegível .. {}", paper.unreadable);
    }
    Ok(Some(paper))
}

/// Fonte Forge desta carga: `None` com `--sem-forge` ou clone ausente.
fn fonte_forge(args: &SyncArgs) -> Result<Option<ForgeIndice>, ImportError> {
    if args.sem_forge {
        println!("fonte Forge ........... desligada (--sem-forge): só o compilador");
        return Ok(None);
    }
    let dir = forge_dir_escolhido(args.forge_dir.clone());
    if !dir.is_dir() {
        // Sem erro: o jogo funciona sem o Forge. Mas em voz alta.
        println!("fonte Forge ........... ausente ({}): só o compilador", dir.display());
        return Ok(None);
    }
    let indice = carregar_forge(&dir, args.indice.clone())?;
    let liberadas = mtg_forge_ir::liberacao::liberadas().len();
    println!(
        "    regras liberadas .. {liberadas} (versão {})",
        mtg_forge_ir::liberacao::versao()
    );
    if let Some(medido) = mtg_forge_ir::liberacao::commit_medido() {
        if medido != indice.commit {
            println!(
                "aviso: liberadas medidas no commit {medido}, Forge agora em {}: rode mtg-import forge-portao",
                indice.commit
            );
        }
    }
    Ok(Some(indice))
}

/// O que a carga recebe além do arquivo: limite, quem existe em papel e as
/// fontes de comportamento.
struct Entrada<'a> {
    limit: Option<u64>,
    paper: Option<&'a PaperOracles>,
    fontes: Fontes<'a>,
    /// `oracle_id` das linhas que eram do Forge antes desta carga.
    antes_forge: &'a HashSet<String>,
}

/// Lê o JSONL, compila e enfileira. A gravação sai em lotes de
/// `store::BATCH_SIZE`, cada lote numa transação — 32 mil `INSERT` soltos
/// levariam minutos só de `fsync`.
fn import_file(
    path: &Path,
    store: &mut ImportStore,
    entrada: &Entrada,
    coverage: &mut CoverageReport,
    // `oracle_id` de tudo que esta carga aceitou. É o que sobrevive à poda.
    seen_ids: &mut Vec<String>,
) -> Result<ImportStats, ImportError> {
    let Entrada { limit, paper, fontes, antes_forge } = entrada;
    let (limit, paper) = (*limit, *paper);
    let mut stats = ImportStats::default();
    let stream = scryfall::stream_cards(path)?;
    let mut index = 0u32;
    let mut seen_names: HashSet<String> = HashSet::new();

    for entry in stream {
        stats.total_lines += 1;
        if let Some(max) = limit {
            if stats.total_lines > max {
                stats.total_lines -= 1;
                break;
            }
        }
        let card = match entry {
            Ok(c) => c,
            Err(_) => {
                stats.reject("linha JSON ilegível");
                continue;
            }
        };
        if let Some(reason) = reject_reason(&card, paper) {
            stats.reject(reason.label());
            continue;
        }
        // `reject_reason` já garantiu nome não vazio; `compile_card` usa este
        // mesmo campo como `def.name`, que é a chave única da tabela.
        if !seen_names.insert(card.name.clone().unwrap_or_default()) {
            stats.reject(DUPLICATE_NAME);
            continue;
        }
        let compiled = compile_card_with(&card, index, fontes);
        index = index.saturating_add(1);
        if fontes.forge.is_some_and(|f| f.script(card.name.as_deref().unwrap_or_default()).is_some()) {
            stats.com_script_forge += 1;
        }
        // O pool sai do `legalities` e da raridade do bulk, nao do IR: e o
        // denominador que diz quanto de um pool JOGAVEL esta coberto, e ele
        // precisa contar tambem a carta que nao compilou.
        let pools = pool_mask_of(&card);
        let has_legalities = card.legalities.as_ref().is_some_and(|m| !m.is_empty());
        let via_forge = compiled.playable && compiled.source == FonteComportamento::Forge;
        // A cobertura observa o COMPILADOR: carta jogável só pelo Forge entra
        // como bloqueada, com o motivo e o trecho em que o compilador parou.
        coverage.observe_card(&compiled.def.type_line, pools, compiled.playable && !via_forge, has_legalities);
        let (motivo, trecho) = if via_forge {
            (compiled.compiler_reason.as_deref(), compiled.compiler_pattern.as_deref())
        } else {
            (compiled.reason.as_deref(), compiled.pattern.as_deref())
        };
        if compiled.playable {
            stats.playable += 1;
            if compiled.second_pass {
                stats.playable_second_pass += 1;
            }
            if via_forge {
                stats.playable_forge += 1;
            } else if card.oracle_id.as_ref().is_some_and(|id| antes_forge.contains(id)) {
                stats.forge_para_compilador += 1;
            }
        } else {
            stats.note_unplayable(compiled.reason.as_deref().unwrap_or("motivo não registrado"));
            if let Some(r) = compiled.forge_recusa.as_deref() {
                *stats.forge_recusas.entry(r.to_string()).or_insert(0) += 1;
            }
        }
        if !compiled.playable || via_forge {
            match trecho {
                Some(text) => coverage.add_text_block(text, &compiled.def.name, pools),
                // Sem trecho de texto o que classifica é o MOTIVO. Sem ele,
                // layout e vocabulário faltando viravam o mesmo número.
                None => coverage.add_blocked_without_snippet(motivo.unwrap_or_default(), &compiled.def.name, pools),
            }
        }
        if let Some(id) = card.oracle_id.clone() {
            seen_ids.push(id);
        }
        store.push(imported_card(&card, compiled))?;
    }
    store.flush()?;
    Ok(stats)
}

/// De que pools a carta participa, lido direto do bulk.
///
/// `legalities` ausente não é o mesmo que ilegal: `pools_of` recebe `None` e a
/// carta fica só no catálogo, fora das linhas de formato. Contar ausência como
/// ilegalidade derrubaria a porcentagem por um buraco de dado, e o relatório
/// mostraria queda de cobertura onde não houve nenhuma.
fn pool_mask_of(card: &scryfall::ScryfallCard) -> PoolMask {
    let rarity = card.rarity.as_deref().unwrap_or_default();
    coverage::pools_of(rarity, |format| {
        card.legalities.as_ref().and_then(|m| m.get(format)).map(String::as_str)
    })
}

fn print_summary(
    stats: &ImportStats,
    store: &ImportStore,
    report_lines: usize,
) -> Result<(), ImportError> {
    let (db_total, db_playable) = store.counts()?;
    let kept = stats.playable + stats.unplayable;
    println!();
    println!("lido do bulk .......... {}", stats.total_lines);
    println!("descartado na entrada . {}", stats.total_rejected());
    for (reason, n) in &stats.rejected {
        println!("    {n:>7}  {reason}");
    }
    println!("no catálogo ........... {kept}");
    println!(
        "    jogável ........... {} ({:.1}%)",
        stats.playable,
        percent(stats.playable, kept)
    );
    println!(
        "        pela 2a passada  {} ({} do compilador deste crate)",
        stats.playable_second_pass,
        stats.playable.saturating_sub(stats.playable_second_pass).saturating_sub(stats.playable_forge)
    );
    println!(
        "    não jogável ....... {} ({:.1}%)",
        stats.unplayable,
        percent(stats.unplayable, kept)
    );
    if report_lines > 0 && !stats.unplayable_reasons.is_empty() {
        println!();
        println!("o que mais impede a compilação:");
        for (reason, n) in stats.top_unplayable(report_lines) {
            println!("    {n:>7}  {reason}");
        }
    }
    println!();
    println!("no banco .............. {db_total} linhas, {db_playable} jogáveis");
    println!("    gravadas agora .... {}", store.written());
    let blocked = kept.saturating_sub(store.written() as u64);
    if blocked > 0 {
        // Homônima de carta curada em Lua: `mtg-db` recusa para não estragar
        // IR escrita à mão. Contar em silêncio esconderia carta ausente.
        println!("    barradas por carta curada de mesmo nome ... {blocked}");
    }
    assert_no_silent_loss(kept, store.written() as u64, blocked);
    Ok(())
}

/// O bloco do Forge no resumo: quantas jogam por ele, quantas o compilador
/// tomou dele, e o ranking das recusas (o que construir a seguir).
fn print_forge_summary(
    stats: &ImportStats,
    store: &ImportStore,
    forge: Option<&ForgeIndice>,
    report_lines: usize,
) -> Result<(), ImportError> {
    println!();
    println!("jogáveis via Forge: {}", stats.playable_forge);
    println!("Forge para compilador: {}", stats.forge_para_compilador);
    if forge.is_some() {
        println!("cartas com script do Forge: {}", stats.com_script_forge);
        let total: u64 = stats.forge_recusas.values().sum();
        let mut por_desfecho: BTreeMap<mtg_forge_ir::recusa::Desfecho, u64> = BTreeMap::new();
        for (motivo, n) in &stats.forge_recusas {
            *por_desfecho.entry(desfecho_do_resumo(motivo)).or_insert(0) += n;
        }
        if total > 0 {
            println!("recusas do tradutor por desfecho (§5.4):");
            for (d, n) in &por_desfecho {
                println!("    {n:>7}  {}", d.rotulo());
            }
        }
        if report_lines > 0 && total > 0 {
            println!("o que mais o tradutor do Forge recusa ({total} cartas consultadas e recusadas):");
            let mut v: Vec<(&String, &u64)> = stats.forge_recusas.iter().collect();
            v.sort_by(|a, b| b.1.cmp(a.1).then(a.0.cmp(b.0)));
            for (motivo, n) in v.into_iter().take(report_lines) {
                println!("    {n:>7}  {motivo}");
            }
        }
    }
    println!("jogáveis no banco por fonte de comportamento:");
    for (fonte, n) in store.jogaveis_por_fonte()? {
        println!("    {n:>7}  {}", fonte.as_deref().unwrap_or("(sem fonte: carga anterior à coluna)"));
    }
    Ok(())
}

/// A soma tem de fechar: tudo que foi compilado ou virou linha no banco, ou
/// foi barrado por carta curada homônima. Se sobrar diferença, alguma carta
/// sumiu sem explicação — e carta ausente em silêncio é o bug que este
/// importador existe para não ter.
fn assert_no_silent_loss(kept: u64, written: u64, blocked: u64) {
    if written + blocked != kept {
        eprintln!(
            "aviso: {kept} compiladas, {written} gravadas, {blocked} barradas —              {} cartas sumiram sem motivo registrado",
            kept.saturating_sub(written + blocked)
        );
    }
}

fn percent(part: u64, total: u64) -> f64 {
    if total == 0 {
        return 0.0;
    }
    part as f64 * 100.0 / total as f64
}
