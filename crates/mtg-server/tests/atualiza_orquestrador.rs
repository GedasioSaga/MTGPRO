#![allow(clippy::unwrap_used, clippy::expect_used)]
//! Orquestrador das cartas novas com um GitHub e uma ponte de mentira: trava,
//! espera de partida, validação, recusadas fora, smoke de `ready`, troca do
//! `atual.json` para a próxima abertura e quarentena. O teste que mata o
//! processo entre cada etapa sobe este mesmo binário como filho
//! ([`filho_do_orquestrador_que_vai_ser_morto`]) e o derruba com
//! `TerminateProcess`, sem `Drop` nem limpeza.
use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use mtg_server::atualiza_cartas::ambiente::{
    assets_do_atual, ler_atual, preparar_base, Atual, Marca, PastasForge, Recusada,
};
use mtg_server::atualiza_cartas::estado;
use mtg_server::atualiza_cartas::github::{
    sha_do_blob, ArquivoNovo, Atualizacao, Baixados, Checagem, Diferenca, EstadoGithub, Manifesto, Recusa,
};
use mtg_server::atualiza_cartas::orquestrador::{
    travar, ErroPonte, Etapa, Fonte, Orquestrador, Ponte, PonteProcesso, Quarentena, Resultado, SaidaDaPonte,
    RODADAS_DE_ILEGIVEIS,
};
use serde_json::json;

/// 2026-12-04T00:00:00Z
const AGORA: u64 = 1_796_342_400;
const HORA: u64 = 3_600;
const FORGE: &str = "abc1234def5678abc1234def5678abc1234def56";
const COMMIT_NOVO: &str = "fed9876543210fed9876543210fed9876543210f";
const ID_BASE: &str = "0.2.6-abc1234";
const ID_NOVO: &str = "0.2.6-abc1234+fed9876";

const CARTA_BOA: (&str, &str) = ("cardsfolder/c/carta_boa.txt", "Name:Carta Boa\nManaCost:1 G\nTypes:Creature Elf\nPT:1/1\n");
const CARTA_RUIM: (&str, &str) = ("cardsfolder/c/carta_ruim.txt", "Name:Carta Ruim\nManaCost:R\nK:Voar Torto\n");
const EDICAO: (&str, &str) = ("editions/Novo Set.txt", "[metadata]\nCode=NSP\n[cards]\n1 C Carta Boa\n2 C Carta Ruim\n");

/// Scripts novos que pedem um Forge mais novo que o embutido: o leitor de
/// cartas lança exceção (o caso real de 05/12/2026, a Hela com o
/// `CardSplitType.Vengeance` que o motor do app ainda não conhece).
const ILEGIVEL: (&str, &str) = (
    "cardsfolder/h/hela_mistress_of_darkness_dark_tutor.txt",
    "Name:Hela, Mistress of Darkness\nManaCost:3 B B\nTypes:Legendary Creature God\nAlternateMode:Vengeance\n",
);
const ILEGIVEL_2: (&str, &str) = ("cardsfolder/o/odin_allfather.txt", "Name:Odin, Allfather\nAlternateMode:Vengeance\n");
const ILEGIVEL_3: (&str, &str) = ("cardsfolder/l/loki_trickster.txt", "Name:Loki, Trickster\nAlternateMode:Vengeance\n");
const MOTIVO_ILEGIVEL: &str = "o Forge nao leu o script: No enum constant forge.card.CardSplitType.Vengeance";
/// A versão do app no `MARCA.json` da base de teste ([`marca_json`]).
const VERSAO_DO_APP: &str = "0.2.6";

// Filho do teste de morte: diretório da base e etapa em que ele para.
const ENV_FILHO_DIR: &str = "MTGPRO_ORQ_FILHO_DIR";
const ENV_FILHO_ETAPA: &str = "MTGPRO_ORQ_FILHO_ETAPA";
const MARCADOR_DO_FILHO: &str = "filho-parou.txt";

// ---------------------------------------------------------------------------
// Pastas, base e fakes
// ---------------------------------------------------------------------------

/// Pasta temporária com espaço e acento, como o `C:\Teste Ção\` do aceite.
struct Temp(PathBuf);
impl Temp {
    fn nova(nome: &str) -> Temp {
        let dir = std::env::temp_dir().join(format!("mtgpro Orq Ção {nome}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        Temp(dir)
    }
}
impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn escrever(caminho: &Path, conteudo: &str) {
    fs::create_dir_all(caminho.parent().unwrap()).unwrap();
    fs::write(caminho, conteudo).unwrap();
}

fn marca_json() -> String {
    format!(
        r#"{{"v":1,"appVersao":"0.2.6","forgeCodigo":"{FORGE}","patches":{{"res/ai/Default.ai":"aa11"}},"aceitas":[],"recusadas":[]}}"#
    )
}

/// A base como o instalador traz (`forge/res-base`) com o manifesto, e as
/// pastas do Forge em `<dir>/local`.
fn montar_base(dir: &Path) -> (PastasForge, PathBuf) {
    let res_base = dir.join("instalado").join("forge").join("res-base");
    escrever(&res_base.join("cardsfolder").join("cardsfolder.zip"), "zip de mentira");
    escrever(&res_base.join("editions").join("Alpha.txt"), "[metadata]\nCode=LEA");
    escrever(&res_base.join("tokenscripts").join("w_1_1_soldier.txt"), "Name:Soldier");
    escrever(&res_base.join("MARCA.json"), &marca_json());
    escrever(
        &res_base.join("res-manifest.json"),
        &format!(r#"{{"v":1,"commit":"{FORGE}","blobs":{{}},"subarvores":{{}}}}"#),
    );
    (PastasForge::em(&dir.join("local")), res_base)
}

/// O GitHub de mentira: sempre os mesmos scripts novos no [`COMMIT_NOVO`]
/// (por padrão os três de sempre), a não ser que já estejam aplicados.
struct FonteFalsa {
    checagens: AtomicUsize,
    sem_rede: bool,
    scripts: Vec<(&'static str, &'static str)>,
}

impl FonteFalsa {
    fn nova() -> FonteFalsa {
        FonteFalsa::com(&[CARTA_BOA, CARTA_RUIM, EDICAO])
    }

    fn com(scripts: &[(&'static str, &'static str)]) -> FonteFalsa {
        FonteFalsa { checagens: AtomicUsize::new(0), sem_rede: false, scripts: scripts.to_vec() }
    }
}

impl Fonte for FonteFalsa {
    fn checar(&self, manifesto: &Manifesto, ja_aplicado: Option<&str>, estado: &mut EstadoGithub, agora: u64) -> Checagem {
        self.checagens.fetch_add(1, Ordering::SeqCst);
        assert_eq!(manifesto.commit, FORGE, "o manifesto vem da base");
        if self.sem_rede {
            return Checagem::Indisponivel("sem rede".to_string());
        }
        estado.ultima_checagem = Some(agora);
        estado.commit = Some(COMMIT_NOVO.to_string());
        if ja_aplicado == Some(COMMIT_NOVO) {
            return Checagem::SemNovidade;
        }
        let arquivos = self
            .scripts
            .iter()
            .map(|(caminho, conteudo)| ArquivoNovo {
                caminho: (*caminho).to_string(),
                sha: sha_do_blob(conteudo.as_bytes()),
                tamanho: u64::try_from(conteudo.len()).unwrap(),
            })
            .collect();
        Checagem::Novos(Diferenca { commit: COMMIT_NOVO.to_string(), arquivos, recusados: Vec::new() })
    }

    fn baixar(&self, diferenca: &Diferenca, destino: &Path) -> Result<Baixados, String> {
        let mut baixados = Baixados::default();
        for arquivo in &diferenca.arquivos {
            let conteudo = self
                .scripts
                .iter()
                .find(|(c, _)| *c == arquivo.caminho)
                .map(|(_, conteudo)| *conteudo)
                .ok_or("fora do upstream falso")?;
            let alvo = destino.join(&arquivo.caminho);
            if alvo.exists() {
                baixados.recusados.push(Recusa { caminho: arquivo.caminho.clone(), motivo: "já existe".into() });
                continue;
            }
            escrever(&alvo, conteudo);
            baixados.gravados.push(arquivo.caminho.clone());
        }
        Ok(baixados)
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Modo {
    /// Aceita a carta boa, recusa a ruim (palavra-chave inventada).
    Normal,
    /// Lote recusado: edição quebrada, código 3.
    LoteRecusado,
    /// A fumaça quebrou sem culpada.
    FumacaSemCulpada,
    /// Lote recusado apontando como ilegível um arquivo que não foi baixado:
    /// nada a tirar, o mesmo lote voltaria recusado.
    IlegivelDeFora,
    /// Sai com 2 sem gravar nada (jar velho, erro de uso).
    ErroDeUso,
}

/// A ponte de mentira: grava o JSON do `--validar` no formato do contrato
/// (`Validar.java`), e o `ready` confere o que o ambiente tem de verdade.
struct PonteFalsa {
    modo: Modo,
    ready_ok: bool,
    /// A primeira validação é interrompida (uma partida começou no meio).
    interromper_primeira: AtomicBool,
    /// Scripts que o Forge embutido não lê. Lista com algum deles: lote
    /// recusado apontando o primeiro (um por rodada, para o teste ver
    /// rodadas seguidas), como o `ilegiveis()` do `Validar.java`.
    ilegiveis: Vec<&'static str>,
    validacoes: Mutex<Vec<(Instant, Vec<String>)>>,
    readys: AtomicUsize,
}

impl PonteFalsa {
    fn nova(modo: Modo) -> PonteFalsa {
        PonteFalsa {
            modo,
            ready_ok: true,
            interromper_primeira: AtomicBool::new(false),
            ilegiveis: Vec::new(),
            validacoes: Mutex::new(Vec::new()),
            readys: AtomicUsize::new(0),
        }
    }

    fn validacoes(&self) -> usize {
        self.validacoes.lock().unwrap().len()
    }
}

fn valor_de<'a>(args: &'a [String], chave: &str) -> &'a str {
    let i = args.iter().position(|a| a == chave).unwrap_or_else(|| panic!("falta {chave} em {args:?}"));
    &args[i + 1]
}

impl Ponte for PonteFalsa {
    fn validar(&self, assets: &Path, args: &[String], _parar: &dyn Fn() -> bool) -> Result<SaidaDaPonte, ErroPonte> {
        self.validacoes.lock().unwrap().push((Instant::now(), args.to_vec()));
        if self.interromper_primeira.swap(false, Ordering::SeqCst) {
            return Err(ErroPonte::Interrompida);
        }
        assert_eq!(args[0], "--validar");
        let lista = fs::read_to_string(valor_de(args, "--novas")).unwrap();
        let listados: BTreeSet<&str> = lista.lines().filter(|l| !l.trim().is_empty()).collect();
        for arquivo in &listados {
            assert!(assets.join("res").join(arquivo).is_file(), "{arquivo} solto na res do staging");
        }
        if let Some(ilegivel) = self.ilegiveis.iter().find(|i| listados.contains(*i)) {
            return Ok(lote_com_ilegivel(&assets.join("res"), &listados, ilegivel, valor_de(args, "--saida")));
        }
        assert_eq!(listados, BTreeSet::from([CARTA_BOA.0, CARTA_RUIM.0, EDICAO.0]), "a lista leva os baixados");
        assert!(assets.join("res").join("cardsfolder").join("cardsfolder.zip").is_file(), "a base está junto");
        assert!(assets.join("forge.profile.properties").is_file() && assets.join("MARCA.json").is_file());
        let saida = valor_de(args, "--saida");
        let (codigo, json) = match self.modo {
            Modo::Normal | Modo::FumacaSemCulpada => {
                let status = if self.modo == Modo::Normal { "ok" } else { "excecao sem culpada: NullPointerException" };
                (0, format!(
                    r#"{{
  "v": 1, "ok": true, "lote": null, "forge": "{FORGE}", "cartasNaBase": 33565, "campoNovo": [1, 2],
  "aceitas": [{{"arquivo": "{boa}", "nome": "Carta Boa", "set": "NSP", "tipo": "carta"}}],
  "recusadas": [{{"arquivo": "{ruim}", "nome": "Carta Ruim", "set": "NSP", "tipo": "carta", "motivo": "palavra-chave desconhecida: Voar Torto"}}],
  "edicoes": [{{"arquivo": "{edicao}", "codigo": "NSP", "nome": "Novo Set"}}],
  "fumaca": {{"segundos": 90, "semente": 7, "partidas": 1, "turnos": 12, "ms": 900, "excecoes": 0, "jogadas": ["Carta Boa"], "status": "{status}"}}
}}"#,
                    boa = CARTA_BOA.0,
                    ruim = CARTA_RUIM.0,
                    edicao = EDICAO.0,
                ))
            }
            Modo::LoteRecusado => (3, format!(
                r#"{{"v":1,"ok":false,"lote":"edição quebrada: {}","forge":null,"cartasNaBase":null,"aceitas":[],"recusadas":[],"edicoes":[],"fumaca":null}}"#,
                EDICAO.0
            )),
            Modo::IlegivelDeFora => (
                3,
                json!({
                    "v": 1, "ok": false, "lote": "o Forge nao leu o lote: 1 script(s) ilegivel(is)",
                    "recusadas": [{"arquivo": "../../fora.txt", "tipo": "carta", "motivo": MOTIVO_ILEGIVEL}]
                })
                .to_string(),
            ),
            Modo::ErroDeUso => return Ok(SaidaDaPonte { codigo: 2, cauda: "argumento desconhecido".into() }),
        };
        fs::write(saida, json).unwrap();
        Ok(SaidaDaPonte { codigo, cauda: String::new() })
    }

    fn ready(&self, assets: &Path, _parar: &dyn Fn() -> bool) -> Result<u32, ErroPonte> {
        self.readys.fetch_add(1, Ordering::SeqCst);
        if !self.ready_ok {
            return Err(ErroPonte::Falhou("o Forge caiu ao subir".to_string()));
        }
        let res = assets.join("res");
        if res.join(CARTA_RUIM.0).exists() {
            return Err(ErroPonte::Falhou("a recusada continua no ambiente".to_string()));
        }
        if let Some(ilegivel) = self.ilegiveis.iter().find(|i| res.join(i).exists()) {
            return Err(ErroPonte::Falhou(format!("o Forge não lê {ilegivel}")));
        }
        assert!(res.join(CARTA_BOA.0).is_file() && res.join(EDICAO.0).is_file());
        Ok(33_564)
    }
}

/// O que o `Validar.java` grava quando o Forge não lê scripts do lote:
/// código 3, `ok=false` e, nas recusadas, o ilegível com o motivo `o Forge
/// nao leu o script: ...`, ao lado de recusada de outro motivo (as do
/// `ler()`), que não é culpa de leitura e não pode sair do lote.
fn lote_com_ilegivel(res: &Path, listados: &BTreeSet<&str>, ilegivel: &str, saida: &str) -> SaidaDaPonte {
    let script = fs::read_to_string(res.join(ilegivel)).unwrap();
    let nome = script.lines().find_map(|l| l.strip_prefix("Name:")).unwrap();
    let mut recusadas = Vec::new();
    if listados.contains(CARTA_RUIM.0) {
        recusadas.push(json!({
            "arquivo": CARTA_RUIM.0, "nome": "Carta Ruim", "set": null, "tipo": "carta",
            "motivo": "arquivo ilegivel: acesso negado"
        }));
    }
    recusadas.push(json!({"arquivo": ilegivel, "nome": nome, "set": null, "tipo": "carta", "motivo": MOTIVO_ILEGIVEL}));
    let relatorio = json!({
        "v": 1, "ok": false, "lote": "o Forge nao leu o lote: 1 script(s) ilegivel(is)", "forge": FORGE,
        "cartasNaBase": null, "aceitas": [], "recusadas": recusadas, "edicoes": [], "fumaca": null
    });
    fs::write(saida, relatorio.to_string()).unwrap();
    SaidaDaPonte { codigo: 3, cauda: String::new() }
}

fn sem_partida() -> bool {
    false
}

fn nada(_: Etapa) {}

fn orquestrador<'a>(
    pastas: &PastasForge,
    res_base: &Path,
    fonte: &'a FonteFalsa,
    ponte: &'a PonteFalsa,
    agora: u64,
) -> Orquestrador<'a> {
    let mut orq = Orquestrador::novo(pastas.clone(), res_base.to_path_buf(), fonte, ponte, agora);
    orq.partida_em_andamento = &sem_partida;
    orq.ao_chegar = &nada;
    orq.passo_da_espera = Duration::from_millis(20);
    orq
}

fn nomes_em(dir: &Path) -> Vec<String> {
    let mut nomes: Vec<String> = fs::read_dir(dir)
        .map(|it| it.filter_map(Result::ok).map(|e| e.file_name().to_string_lossy().into_owned()).collect())
        .unwrap_or_default();
    nomes.sort();
    nomes
}

/// O estado que a próxima abertura tem de achar: `atual.json` legível e
/// apontando para um ambiente inteiro, e só ambientes inteiros em `ambientes\`.
fn conferir_coerente(pastas: &PastasForge, contexto: &str) -> PathBuf {
    let atual = ler_atual(pastas).unwrap_or_else(|| panic!("{contexto}: atual.json ilegível"));
    let ativo = assets_do_atual(pastas).unwrap_or_else(|| panic!("{contexto}: {atual:?} sem ambiente inteiro"));
    for nome in nomes_em(&pastas.raiz().join("ambientes")) {
        let dir = pastas.ambiente(&nome);
        assert!(
            dir.join("res").join("cardsfolder").is_dir()
                && dir.join("forge.profile.properties").is_file()
                && Marca::ler(&dir.join("MARCA.json")).is_ok(),
            "{contexto}: ambiente pela metade com nome final: {nome}"
        );
        assert!(!dir.join("res").join(CARTA_RUIM.0).exists(), "{contexto}: recusada dentro de {nome}");
    }
    ativo
}

/// O fim feliz: o novo no `atual.json`, a base como anterior, nada sobrando.
fn conferir_final(pastas: &PastasForge) {
    assert_eq!(
        ler_atual(pastas).unwrap(),
        Atual { v: 1, ambiente: ID_NOVO.to_string(), anterior: Some(ID_BASE.to_string()) }
    );
    assert_eq!(nomes_em(&pastas.raiz().join("ambientes")), [ID_BASE, ID_NOVO]);
    assert_eq!(nomes_em(&pastas.raiz().join("staging")), Vec::<String>::new(), "staging limpo");
    let sobras: Vec<String> = nomes_em(pastas.raiz()).into_iter().filter(|n| n.ends_with(".tmp")).collect();
    assert!(sobras.is_empty(), "{sobras:?}");

    let novo = pastas.ambiente(ID_NOVO);
    let res = novo.join("res");
    assert!(res.join(CARTA_BOA.0).is_file() && res.join(EDICAO.0).is_file());
    assert!(!res.join(CARTA_RUIM.0).exists(), "a recusada sai do ambiente");
    assert!(res.join("cardsfolder").join("cardsfolder.zip").is_file());
    assert_eq!(nomes_em(&novo), ["MARCA.json", "forge.profile.properties", "res"], "sem lista nem saída da ponte");
    let marca = Marca::ler(&novo.join("MARCA.json")).unwrap();
    assert_eq!(marca.scripts_ate.as_deref(), Some(COMMIT_NOVO));
    assert_eq!(marca.aceitas, ["Carta Boa"]);
    assert_eq!(
        marca.recusadas,
        [Recusada {
            nome: "Carta Ruim".into(),
            set: "NSP".into(),
            motivo: "palavra-chave desconhecida: Voar Torto".into()
        }]
    );
    assert_eq!(marca.patches.get("res/ai/Default.ai").map(String::as_str), Some("aa11"), "patches da base");
    assert_eq!(marca.id().unwrap(), ID_NOVO);
}

// ---------------------------------------------------------------------------
// Caminho feliz, intervalo e o que a tela lê
// ---------------------------------------------------------------------------

#[test]
fn prepara_o_ambiente_novo_sem_as_recusadas_para_a_proxima_abertura() {
    let t = Temp::nova("feliz");
    let (pastas, res_base) = montar_base(&t.0);
    let base = preparar_base(&pastas, &res_base).unwrap();
    let fonte = FonteFalsa::nova();
    let ponte = PonteFalsa::nova(Modo::Normal);

    let resultado = orquestrador(&pastas, &res_base, &fonte, &ponte, AGORA).rodar();
    assert_eq!(resultado, Resultado::Preparado { ambiente: ID_NOVO.to_string(), aceitas: 1, recusadas: 1 });
    conferir_final(&pastas);

    let validacoes = ponte.validacoes.lock().unwrap().clone();
    assert_eq!(validacoes.len(), 1);
    let args = &validacoes[0].1;
    assert!(valor_de(args, "--fumaca").parse::<u32>().unwrap() > 0, "fumaça ligada: {args:?}");
    assert!(valor_de(args, "--seed").parse::<u64>().is_ok(), "semente fixa: {args:?}");
    assert_eq!(ponte.readys.load(Ordering::SeqCst), 1, "smoke de ready no ambiente novo");
    let atualizacao = Atualizacao::ler(&pastas);
    assert_eq!(atualizacao.github.ultima_checagem, Some(AGORA));

    // A sessão que já abriu continua na base: a tela não mostra nada ainda.
    let tela = estado::ler(&pastas, Some(&base));
    assert!(tela.novas.is_empty() && tela.recusadas.is_empty(), "{tela:?}");

    // Próxima abertura: a base é a mesma, o ambiente novo continua ativo e a
    // tela mostra a carta nova e a que espera atualização do app.
    let ativo = preparar_base(&pastas, &res_base).unwrap();
    assert_eq!(ativo, pastas.ambiente(ID_NOVO));
    let tela = estado::ler(&pastas, Some(&ativo));
    assert_eq!(tela.ambiente.as_deref(), Some(ID_NOVO));
    assert_eq!(tela.novas, ["Carta Boa"]);
    assert_eq!(tela.aceitas, 1);
    assert_eq!(tela.recusadas.len(), 1);
    assert_eq!(tela.recusadas[0].nome, "Carta Ruim");

    estado::marcar_vistas(&pastas, Some(&ativo)).unwrap();
    let tela = estado::ler(&pastas, Some(&ativo));
    assert!(tela.novas.is_empty(), "vista não volta: {tela:?}");
    assert_eq!(tela.aceitas, 1);
    assert_eq!(tela.recusadas.len(), 1, "recusada continua esperando atualização");
    assert!(estado::ler(&pastas, None).novas.is_empty(), "sem ambiente da sessão (clone): nada");

    // Mesmo dia: não checa. Dia seguinte: o GitHub diz que já está aplicado.
    let resultado = orquestrador(&pastas, &res_base, &fonte, &ponte, AGORA + HORA).rodar();
    assert_eq!(resultado, Resultado::NaoDevida);
    assert_eq!(fonte.checagens.load(Ordering::SeqCst), 1);
    let resultado = orquestrador(&pastas, &res_base, &fonte, &ponte, AGORA + 25 * HORA).rodar();
    assert_eq!(resultado, Resultado::SemNovidade);
    assert_eq!(ponte.validacoes(), 1, "nada a validar");
    conferir_final(&pastas);
}

#[test]
fn sem_rede_nada_muda_e_tenta_na_proxima_abertura() {
    let t = Temp::nova("sem rede");
    let (pastas, res_base) = montar_base(&t.0);
    preparar_base(&pastas, &res_base).unwrap();
    let fonte = FonteFalsa { sem_rede: true, ..FonteFalsa::nova() };
    let ponte = PonteFalsa::nova(Modo::Normal);

    let resultado = orquestrador(&pastas, &res_base, &fonte, &ponte, AGORA).rodar();
    assert!(matches!(resultado, Resultado::Indisponivel(_)), "{resultado:?}");
    assert_eq!(ler_atual(&pastas).unwrap().ambiente, ID_BASE);
    assert_eq!(nomes_em(&pastas.raiz().join("ambientes")), [ID_BASE]);
    assert_eq!(Atualizacao::ler(&pastas).github.ultima_checagem, None, "sem rede não conta como checado");
    assert_eq!(ponte.validacoes(), 0);
}

#[test]
fn sem_ambiente_ativo_ou_sem_manifesto_nao_faz_nada() {
    let t = Temp::nova("sem base");
    let (pastas, res_base) = montar_base(&t.0);
    let fonte = FonteFalsa::nova();
    let ponte = PonteFalsa::nova(Modo::Normal);
    let resultado = orquestrador(&pastas, &res_base, &fonte, &ponte, AGORA).rodar();
    assert!(matches!(resultado, Resultado::Falhou(_)), "sem atual.json: {resultado:?}");

    preparar_base(&pastas, &res_base).unwrap();
    fs::remove_file(res_base.join("res-manifest.json")).unwrap();
    let resultado = orquestrador(&pastas, &res_base, &fonte, &ponte, AGORA).rodar();
    assert!(matches!(resultado, Resultado::Falhou(_)), "sem manifesto: {resultado:?}");
    assert_eq!(fonte.checagens.load(Ordering::SeqCst), 0, "nada de rede sem manifesto");
    assert_eq!(ler_atual(&pastas).unwrap().ambiente, ID_BASE);
}

/// `%LOCALAPPDATA%` de um usuário 'Nguyễn' (letra fora do cp1252): a lista e
/// a saída do `--validar` vão pelo caminho que o lançador ANSI do Java lê, e
/// são os mesmos arquivos que o orquestrador grava e lê pelo caminho longo.
#[test]
fn validar_recebe_lista_e_saida_que_a_jvm_le_com_usuario_fora_do_cp1252() {
    let t = Temp::nova("Nguy\u{1EC5}n");
    let (pastas, res_base) = montar_base(&t.0);
    preparar_base(&pastas, &res_base).unwrap();
    let fonte = FonteFalsa::nova();
    let ponte = PonteFalsa::nova(Modo::Normal);

    let resultado = orquestrador(&pastas, &res_base, &fonte, &ponte, AGORA).rodar();
    assert_eq!(resultado, Resultado::Preparado { ambiente: ID_NOVO.to_string(), aceitas: 1, recusadas: 1 });
    let validacoes = ponte.validacoes.lock().unwrap();
    let args = &validacoes[0].1;
    let tem_8_3 = mtg_server::forge::processo::caminho_para_a_jvm(&t.0).to_string_lossy().is_ascii();
    for chave in ["--novas", "--saida"] {
        let valor = valor_de(args, chave);
        if cfg!(windows) && tem_8_3 {
            assert!(valor.is_ascii(), "{chave} {valor} chegaria com '?' na JVM");
        }
        assert!(Path::new(valor).ends_with(if chave == "--novas" { "novas.txt" } else { "validar.json" }));
    }
}

/// O instalador leva o manifesto em `<app>/forge/meta`, ao lado da
/// `res-base` e fora dela (a `res-base` vira o `res` do ambiente).
#[test]
fn manifesto_em_forge_meta_ao_lado_da_res_base_vale() {
    let t = Temp::nova("meta");
    let (pastas, res_base) = montar_base(&t.0);
    let meta = res_base.parent().unwrap().join("meta").join("res-manifest.json");
    fs::create_dir_all(meta.parent().unwrap()).unwrap();
    fs::rename(res_base.join("res-manifest.json"), &meta).unwrap();
    preparar_base(&pastas, &res_base).unwrap();
    let fonte = FonteFalsa::nova();
    let ponte = PonteFalsa::nova(Modo::Normal);

    let resultado = orquestrador(&pastas, &res_base, &fonte, &ponte, AGORA).rodar();
    assert_eq!(resultado, Resultado::Preparado { ambiente: ID_NOVO.to_string(), aceitas: 1, recusadas: 1 });
    assert_eq!(fonte.checagens.load(Ordering::SeqCst), 1);
    assert!(!pastas.ambiente(ID_BASE).join("res").join("res-manifest.json").exists(), "o manifesto não vai para a res");
}

// ---------------------------------------------------------------------------
// Recusa, quarentena e erro da ponte
// ---------------------------------------------------------------------------

#[test]
fn ready_que_falha_poe_em_quarentena_e_fica_no_anterior() {
    let t = Temp::nova("quarentena");
    let (pastas, res_base) = montar_base(&t.0);
    preparar_base(&pastas, &res_base).unwrap();
    let fonte = FonteFalsa::nova();
    let ponte = PonteFalsa { ready_ok: false, ..PonteFalsa::nova(Modo::Normal) };

    let resultado = orquestrador(&pastas, &res_base, &fonte, &ponte, AGORA).rodar();
    let Resultado::Quarentena { ambiente, motivo } = &resultado else { panic!("{resultado:?}") };
    assert_eq!(ambiente, ID_NOVO);
    assert!(motivo.contains("caiu ao subir"), "{motivo}");
    assert_eq!(ler_atual(&pastas).unwrap(), Atual { v: 1, ambiente: ID_BASE.to_string(), anterior: None });
    assert_eq!(nomes_em(&pastas.raiz().join("ambientes")), [ID_BASE], "o novo saiu de ambientes");
    assert_eq!(nomes_em(&pastas.raiz().join("quarentena")), [ID_NOVO]);
    assert_eq!(nomes_em(&pastas.raiz().join("staging")), Vec::<String>::new());
    conferir_coerente(&pastas, "quarentena");

    // Dia seguinte, mesmo commit no oficial: não remonta o que já quebrou.
    let resultado = orquestrador(&pastas, &res_base, &fonte, &ponte, AGORA + 25 * HORA).rodar();
    assert_eq!(resultado, Resultado::SemNovidade);
    assert_eq!(ponte.validacoes(), 1);
    assert_eq!(ponte.readys.load(Ordering::SeqCst), 1);
}

#[test]
fn lote_recusado_ou_fumaca_sem_culpada_nao_cria_ambiente() {
    for modo in [Modo::LoteRecusado, Modo::FumacaSemCulpada, Modo::IlegivelDeFora] {
        let t = Temp::nova("lote");
        let (pastas, res_base) = montar_base(&t.0);
        preparar_base(&pastas, &res_base).unwrap();
        let fonte = FonteFalsa::nova();
        let ponte = PonteFalsa::nova(modo);

        let resultado = orquestrador(&pastas, &res_base, &fonte, &ponte, AGORA).rodar();
        let Resultado::LoteRecusado(motivo) = &resultado else { panic!("{resultado:?}") };
        let esperado = match modo {
            Modo::LoteRecusado => "edição quebrada",
            Modo::FumacaSemCulpada => "sem culpada",
            _ => "ilegivel",
        };
        assert!(motivo.contains(esperado), "{motivo}");
        assert_eq!(ponte.validacoes(), 1, "sem ilegível que dê para tirar, não há segunda rodada");
        assert_eq!(ler_atual(&pastas).unwrap().ambiente, ID_BASE);
        assert_eq!(nomes_em(&pastas.raiz().join("ambientes")), [ID_BASE]);
        assert_eq!(nomes_em(&pastas.raiz().join("staging")), Vec::<String>::new());
        assert_eq!(ponte.readys.load(Ordering::SeqCst), 0, "sem ready de lote recusado");

        let resultado = orquestrador(&pastas, &res_base, &fonte, &ponte, AGORA + 25 * HORA).rodar();
        assert_eq!(resultado, Resultado::SemNovidade, "o mesmo commit não é validado de novo");
        assert_eq!(ponte.validacoes(), 1);
    }
}

#[test]
fn ponte_sem_contrato_falha_sem_quarentena() {
    let t = Temp::nova("uso");
    let (pastas, res_base) = montar_base(&t.0);
    preparar_base(&pastas, &res_base).unwrap();
    let fonte = FonteFalsa::nova();
    let ponte = PonteFalsa::nova(Modo::ErroDeUso);

    let resultado = orquestrador(&pastas, &res_base, &fonte, &ponte, AGORA).rodar();
    let Resultado::Falhou(motivo) = &resultado else { panic!("{resultado:?}") };
    assert!(motivo.contains('2') && motivo.contains("argumento desconhecido"), "{motivo}");
    assert_eq!(ler_atual(&pastas).unwrap().ambiente, ID_BASE);
    assert_eq!(nomes_em(&pastas.raiz().join("staging")), Vec::<String>::new());
    assert!(!pastas.raiz().join("quarentena").exists(), "jar velho não é culpa das cartas");
}

// ---------------------------------------------------------------------------
// Script que o Forge embutido não lê
// ---------------------------------------------------------------------------

#[test]
fn ilegivel_sai_do_lote_e_a_segunda_rodada_aceita_o_resto() {
    let t = Temp::nova("ilegivel");
    let (pastas, res_base) = montar_base(&t.0);
    preparar_base(&pastas, &res_base).unwrap();
    let fonte = FonteFalsa::com(&[CARTA_BOA, CARTA_RUIM, EDICAO, ILEGIVEL]);
    let ponte = PonteFalsa { ilegiveis: vec![ILEGIVEL.0], ..PonteFalsa::nova(Modo::Normal) };

    let resultado = orquestrador(&pastas, &res_base, &fonte, &ponte, AGORA).rodar();
    assert_eq!(resultado, Resultado::Preparado { ambiente: ID_NOVO.to_string(), aceitas: 1, recusadas: 2 });
    assert_eq!(ponte.validacoes(), 2, "a segunda rodada vai sem o ilegível");
    assert_eq!(ponte.readys.load(Ordering::SeqCst), 1);
    assert_eq!(ler_atual(&pastas).unwrap().ambiente, ID_NOVO);
    assert_eq!(nomes_em(&pastas.raiz().join("staging")), Vec::<String>::new());
    conferir_coerente(&pastas, "ilegível");

    let novo = pastas.ambiente(ID_NOVO);
    let res = novo.join("res");
    assert!(!res.join(ILEGIVEL.0).exists(), "o ilegível fica fora do ambiente");
    assert!(res.join(CARTA_BOA.0).is_file() && res.join(EDICAO.0).is_file());
    assert_eq!(nomes_em(&novo), ["MARCA.json", "forge.profile.properties", "res"], "sem lista nem saída da ponte");
    let marca = Marca::ler(&novo.join("MARCA.json")).unwrap();
    assert_eq!(marca.aceitas, ["Carta Boa"]);
    assert_eq!(
        marca.recusadas,
        [
            Recusada {
                nome: "Carta Ruim".into(),
                set: "NSP".into(),
                motivo: "palavra-chave desconhecida: Voar Torto".into()
            },
            Recusada { nome: "Hela, Mistress of Darkness".into(), set: String::new(), motivo: MOTIVO_ILEGIVEL.into() },
        ]
    );
    let atualizacao = Atualizacao::ler(&pastas);
    assert_eq!(Quarentena::ler(&atualizacao), None, "não é culpa do lote inteiro");
    assert_eq!(atualizacao.github.ultima_checagem, Some(AGORA));

    // Próxima abertura: a Hela aparece esperando atualização do app.
    let ativo = preparar_base(&pastas, &res_base).unwrap();
    let tela = estado::ler(&pastas, Some(&ativo));
    assert_eq!(tela.novas, ["Carta Boa"]);
    assert!(
        tela.recusadas.iter().any(|r| r.nome == "Hela, Mistress of Darkness" && r.motivo == MOTIVO_ILEGIVEL),
        "{tela:?}"
    );
}

#[test]
fn ilegivel_em_todas_as_rodadas_poe_o_commit_em_quarentena() {
    let t = Temp::nova("ilegivel sempre");
    let (pastas, res_base) = montar_base(&t.0);
    preparar_base(&pastas, &res_base).unwrap();
    let fonte = FonteFalsa::com(&[CARTA_BOA, CARTA_RUIM, EDICAO, ILEGIVEL, ILEGIVEL_2, ILEGIVEL_3]);
    let ponte =
        PonteFalsa { ilegiveis: vec![ILEGIVEL.0, ILEGIVEL_2.0, ILEGIVEL_3.0], ..PonteFalsa::nova(Modo::Normal) };

    let resultado = orquestrador(&pastas, &res_base, &fonte, &ponte, AGORA).rodar();
    let Resultado::LoteRecusado(motivo) = &resultado else { panic!("{resultado:?}") };
    assert!(motivo.contains("ilegivel"), "{motivo}");
    assert_eq!(ponte.validacoes(), RODADAS_DE_ILEGIVEIS, "uma rodada por ilegível, até o limite");
    assert_eq!(ponte.readys.load(Ordering::SeqCst), 0, "sem ready de lote recusado");
    assert_eq!(ler_atual(&pastas).unwrap().ambiente, ID_BASE);
    assert_eq!(nomes_em(&pastas.raiz().join("ambientes")), [ID_BASE]);
    assert_eq!(nomes_em(&pastas.raiz().join("staging")), Vec::<String>::new());
    let quarentena = Quarentena::ler(&Atualizacao::ler(&pastas)).expect("commit de quarentena");
    assert_eq!(quarentena.commit, COMMIT_NOVO);
    let json = ler_atualizacao_json(&pastas);
    assert_eq!(json["quarentena"]["appVersao"], VERSAO_DO_APP, "a quarentena diz de que versão é: {json}");

    let resultado = orquestrador(&pastas, &res_base, &fonte, &ponte, AGORA + 25 * HORA).rodar();
    assert_eq!(resultado, Resultado::SemNovidade, "a mesma versão não valida o mesmo commit de novo");
    assert_eq!(ponte.validacoes(), RODADAS_DE_ILEGIVEIS);
}

#[test]
fn lote_so_com_ilegivel_fica_sem_novidade_e_sem_quarentena() {
    let t = Temp::nova("so ilegivel");
    let (pastas, res_base) = montar_base(&t.0);
    preparar_base(&pastas, &res_base).unwrap();
    let fonte = FonteFalsa::com(&[ILEGIVEL]);
    let ponte = PonteFalsa { ilegiveis: vec![ILEGIVEL.0], ..PonteFalsa::nova(Modo::Normal) };

    let resultado = orquestrador(&pastas, &res_base, &fonte, &ponte, AGORA).rodar();
    assert_eq!(resultado, Resultado::SemNovidade);
    assert_eq!(ponte.validacoes(), 1, "sem script sobrando, não há segunda rodada");
    assert_eq!(ponte.readys.load(Ordering::SeqCst), 0);
    assert_eq!(ler_atual(&pastas).unwrap().ambiente, ID_BASE);
    assert_eq!(nomes_em(&pastas.raiz().join("ambientes")), [ID_BASE]);
    assert_eq!(nomes_em(&pastas.raiz().join("staging")), Vec::<String>::new());
    let atualizacao = Atualizacao::ler(&pastas);
    assert_eq!(Quarentena::ler(&atualizacao), None, "nenhuma carta boa ficou presa");
    assert!(!pastas.raiz().join("quarentena").exists());
    assert_eq!(atualizacao.github.ultima_checagem, Some(AGORA), "a checagem conta");
}

fn ler_atualizacao_json(pastas: &PastasForge) -> serde_json::Value {
    serde_json::from_str(&fs::read_to_string(pastas.atualizacao_json()).unwrap()).unwrap()
}

/// Um `atualizacao.json` como uma abertura anterior deixou: checou há uma
/// hora, o [`COMMIT_NOVO`] de quarentena e o Scryfall ao lado. `versao` é a
/// do app que gravou; `None` é o de antes de o campo existir (os 0.2.6).
fn gravar_atualizacao_de(pastas: &PastasForge, versao: Option<&str>) {
    let mut github = json!({
        "ultimaChecagem": AGORA - HORA, "etag": "W/\"e1\"", "commit": COMMIT_NOVO, "arvore": null, "limiteAte": null
    });
    let mut quarentena = json!({
        "ambiente": null, "commit": COMMIT_NOVO, "motivo": "o Forge nao leu o lote: 1 script(s) ilegivel(is)",
        "quando": AGORA - HORA
    });
    if let Some(versao) = versao {
        github["appVersao"] = json!(versao);
        quarentena["appVersao"] = json!(versao);
    }
    let atualizacao = json!({"v": 1, "github": github, "quarentena": quarentena, "scryfall": {"setsVistos": ["NSP"]}});
    fs::write(pastas.atualizacao_json(), atualizacao.to_string()).unwrap();
}

#[test]
fn versao_nova_do_app_checa_ja_e_ignora_a_quarentena_da_outra() {
    for gravada in [None, Some("0.2.5")] {
        let t = Temp::nova("versao nova");
        let (pastas, res_base) = montar_base(&t.0);
        preparar_base(&pastas, &res_base).unwrap();
        gravar_atualizacao_de(&pastas, gravada);
        let fonte = FonteFalsa::nova();
        let ponte = PonteFalsa::nova(Modo::Normal);

        let resultado = orquestrador(&pastas, &res_base, &fonte, &ponte, AGORA).rodar();
        let preparado = Resultado::Preparado { ambiente: ID_NOVO.to_string(), aceitas: 1, recusadas: 1 };
        assert_eq!(resultado, preparado, "gravada {gravada:?}");
        conferir_final(&pastas);
        let json = ler_atualizacao_json(&pastas);
        assert_eq!(json["github"]["appVersao"], VERSAO_DO_APP, "{json}");
        assert_eq!(json["github"]["ultimaChecagem"], AGORA, "{json}");
        assert!(json.get("quarentena").is_none(), "a quarentena da outra versão sai: {json}");
        assert_eq!(json["scryfall"], json!({"setsVistos": ["NSP"]}), "o do Scryfall passa intacto");

        // Agora a versão gravada é a que roda: as 24 h voltam a valer.
        let resultado = orquestrador(&pastas, &res_base, &fonte, &ponte, AGORA + HORA).rodar();
        assert_eq!(resultado, Resultado::NaoDevida, "gravada {gravada:?}");
        assert_eq!(fonte.checagens.load(Ordering::SeqCst), 1);
    }

    // Versão nova não fura o limite do GitHub.
    let t = Temp::nova("versao nova limite");
    let (pastas, res_base) = montar_base(&t.0);
    preparar_base(&pastas, &res_base).unwrap();
    gravar_atualizacao_de(&pastas, None);
    let mut json = ler_atualizacao_json(&pastas);
    json["github"]["limiteAte"] = json!(AGORA + HORA);
    fs::write(pastas.atualizacao_json(), json.to_string()).unwrap();
    let fonte = FonteFalsa::nova();
    let ponte = PonteFalsa::nova(Modo::Normal);
    assert_eq!(orquestrador(&pastas, &res_base, &fonte, &ponte, AGORA).rodar(), Resultado::NaoDevida);
    assert_eq!(fonte.checagens.load(Ordering::SeqCst), 0);
}

#[test]
fn mesma_versao_respeita_as_24_horas_e_a_quarentena() {
    let t = Temp::nova("mesma versao");
    let (pastas, res_base) = montar_base(&t.0);
    preparar_base(&pastas, &res_base).unwrap();
    gravar_atualizacao_de(&pastas, Some(VERSAO_DO_APP));
    let fonte = FonteFalsa::nova();
    let ponte = PonteFalsa::nova(Modo::Normal);

    let resultado = orquestrador(&pastas, &res_base, &fonte, &ponte, AGORA).rodar();
    assert_eq!(resultado, Resultado::NaoDevida, "checou há uma hora");
    assert_eq!(fonte.checagens.load(Ordering::SeqCst), 0);
    let resultado = orquestrador(&pastas, &res_base, &fonte, &ponte, AGORA + 25 * HORA).rodar();
    assert_eq!(resultado, Resultado::SemNovidade, "o commit de quarentena espera o próximo");
    assert_eq!(fonte.checagens.load(Ordering::SeqCst), 1);
    assert_eq!(ponte.validacoes(), 0);
    assert_eq!(ler_atual(&pastas).unwrap().ambiente, ID_BASE);
    let json = ler_atualizacao_json(&pastas);
    assert_eq!(json["github"]["appVersao"], VERSAO_DO_APP, "{json}");
    assert_eq!(json["github"]["ultimaChecagem"], AGORA + 25 * HORA, "{json}");
    assert_eq!(json["quarentena"]["commit"], COMMIT_NOVO, "{json}");
    assert_eq!(json["quarentena"]["appVersao"], VERSAO_DO_APP, "{json}");
}

// ---------------------------------------------------------------------------
// Partida em andamento e trava
// ---------------------------------------------------------------------------

#[test]
fn espera_a_partida_acabar_antes_de_validar() {
    static PARTIDA: AtomicBool = AtomicBool::new(true);
    fn partida() -> bool {
        PARTIDA.load(Ordering::SeqCst)
    }
    let t = Temp::nova("partida");
    let (pastas, res_base) = montar_base(&t.0);
    preparar_base(&pastas, &res_base).unwrap();
    let fonte = FonteFalsa::nova();
    let ponte = PonteFalsa::nova(Modo::Normal);
    ponte.interromper_primeira.store(true, Ordering::SeqCst);

    let fim_da_partida = std::thread::spawn(|| {
        std::thread::sleep(Duration::from_millis(400));
        let fim = Instant::now();
        PARTIDA.store(false, Ordering::SeqCst);
        fim
    });
    let mut orq = orquestrador(&pastas, &res_base, &fonte, &ponte, AGORA);
    orq.partida_em_andamento = &partida;
    let resultado = orq.rodar();
    let fim = fim_da_partida.join().unwrap();

    assert_eq!(resultado, Resultado::Preparado { ambiente: ID_NOVO.to_string(), aceitas: 1, recusadas: 1 });
    let validacoes = ponte.validacoes.lock().unwrap().clone();
    assert_eq!(validacoes.len(), 2, "a interrompida é refeita");
    assert!(validacoes[0].0 >= fim, "a ponte só sobe depois da partida acabar");
    conferir_final(&pastas);
}

#[test]
fn outro_app_com_a_trava_devolve_ocupado() {
    let t = Temp::nova("trava");
    let (pastas, res_base) = montar_base(&t.0);
    preparar_base(&pastas, &res_base).unwrap();
    let fonte = FonteFalsa::nova();
    let ponte = PonteFalsa::nova(Modo::Normal);

    let trava = travar(&pastas).unwrap().expect("ninguém segura a trava");
    assert!(travar(&pastas).unwrap().is_none(), "a segunda trava não vem");
    assert_eq!(orquestrador(&pastas, &res_base, &fonte, &ponte, AGORA).rodar(), Resultado::Ocupado);
    assert_eq!(fonte.checagens.load(Ordering::SeqCst), 0);
    drop(trava);
    assert!(matches!(
        orquestrador(&pastas, &res_base, &fonte, &ponte, AGORA).rodar(),
        Resultado::Preparado { .. }
    ));
}

// ---------------------------------------------------------------------------
// Matar o processo entre cada etapa
// ---------------------------------------------------------------------------

/// Só age como filho de [`matar_o_processo_entre_cada_etapa_deixa_o_estado_coerente`]:
/// roda o orquestrador e, na etapa pedida, avisa por arquivo e dorme até ser
/// morto. Sem as variáveis, não faz nada.
#[test]
fn filho_do_orquestrador_que_vai_ser_morto() {
    let (Some(dir), Some(alvo)) = (std::env::var_os(ENV_FILHO_DIR), std::env::var(ENV_FILHO_ETAPA).ok()) else {
        return;
    };
    let dir = PathBuf::from(dir);
    let (pastas, res_base) = montar_base_sem_escrever(&dir);
    let fonte = FonteFalsa::nova();
    let ponte = PonteFalsa::nova(Modo::Normal);
    let marcador = dir.join(MARCADOR_DO_FILHO);
    let parar_aqui = move |etapa: Etapa| {
        if etapa.nome() == alvo {
            fs::write(&marcador, etapa.nome()).unwrap();
            loop {
                std::thread::sleep(Duration::from_secs(1));
            }
        }
    };
    let mut orq = orquestrador(&pastas, &res_base, &fonte, &ponte, AGORA);
    orq.ao_chegar = &parar_aqui;
    let resultado = orq.rodar();
    panic!("o filho devia ter parado em {:?}: {resultado:?}", std::env::var(ENV_FILHO_ETAPA));
}

fn montar_base_sem_escrever(dir: &Path) -> (PastasForge, PathBuf) {
    (PastasForge::em(&dir.join("local")), dir.join("instalado").join("forge").join("res-base"))
}

#[test]
fn matar_o_processo_entre_cada_etapa_deixa_o_estado_coerente() {
    let exe = std::env::current_exe().unwrap();
    for etapa in Etapa::TODAS {
        let t = Temp::nova(&format!("morte {}", etapa.nome()));
        let (pastas, res_base) = montar_base(&t.0);
        let base = preparar_base(&pastas, &res_base).unwrap();
        assert_eq!(base, pastas.ambiente(ID_BASE));

        let mut filho = Command::new(&exe)
            .args(["filho_do_orquestrador_que_vai_ser_morto", "--exact", "--nocapture", "--test-threads", "1"])
            .env(ENV_FILHO_DIR, &t.0)
            .env(ENV_FILHO_ETAPA, etapa.nome())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .unwrap();
        let marcador = t.0.join(MARCADOR_DO_FILHO);
        let limite = Instant::now() + Duration::from_secs(60);
        while !marcador.is_file() {
            if let Some(status) = filho.try_wait().unwrap() {
                panic!("{}: o filho saiu antes de parar ({status})", etapa.nome());
            }
            assert!(Instant::now() < limite, "{}: o filho não chegou à etapa", etapa.nome());
            std::thread::sleep(Duration::from_millis(20));
        }
        filho.kill().unwrap();
        filho.wait().unwrap();

        // A abertura seguinte: o ponteiro aponta para um ambiente inteiro, e
        // só para o novo depois de ele ter passado no ready.
        let contexto = format!("morto em {}", etapa.nome());
        let ativo = conferir_coerente(&pastas, &contexto);
        let ja_ativou = matches!(etapa, Etapa::Ativado | Etapa::Fim);
        assert_eq!(ativo, pastas.ambiente(if ja_ativou { ID_NOVO } else { ID_BASE }), "{contexto}");
        assert_eq!(preparar_base(&pastas, &res_base).unwrap(), ativo, "{contexto}");

        // E o orquestrador dessa abertura termina o serviço.
        let fonte = FonteFalsa::nova();
        let ponte = PonteFalsa::nova(Modo::Normal);
        let resultado = orquestrador(&pastas, &res_base, &fonte, &ponte, AGORA + HORA).rodar();
        let esperado = match etapa {
            Etapa::Fim => Resultado::NaoDevida,
            Etapa::Ativado => Resultado::SemNovidade,
            _ => Resultado::Preparado { ambiente: ID_NOVO.to_string(), aceitas: 1, recusadas: 1 },
        };
        assert_eq!(resultado, esperado, "{contexto}");
        conferir_final(&pastas);
    }
}

// ---------------------------------------------------------------------------
// A ponte como processo de verdade (PowerShell no lugar da JVM)
// ---------------------------------------------------------------------------

/// Faz o papel do `java -jar forge-ponte.jar`: no `--validar` aceita cada
/// carta da lista pelo nome do arquivo e grava o JSON do contrato; sem ele,
/// manda o `ready` e espera o stdin fechar. `--dorme` simula a JVM ocupada.
#[cfg(windows)]
const PONTE_POWERSHELL: &str = r#"
$a = @($args)
if ($a -contains '--dorme') { Start-Sleep -Seconds 30; exit 0 }
if ($a -contains '--dorme-com-pid') {
  $as = $a[[Array]::IndexOf($a, '--assets') + 1]
  [IO.File]::WriteAllText((Join-Path $as 'ponte.pid'), "$PID")
  Start-Sleep -Seconds 60
  exit 0
}
if ($a -contains '--validar') {
  $saida = $a[[Array]::IndexOf($a, '--saida') + 1]
  $lista = $a[[Array]::IndexOf($a, '--novas') + 1]
  $aceitas = @()
  $edicoes = @()
  foreach ($l in [IO.File]::ReadAllLines($lista)) {
    if ($l.StartsWith('cardsfolder/')) { $aceitas += @{ arquivo = $l; nome = [IO.Path]::GetFileNameWithoutExtension($l); set = $null; tipo = 'carta' } }
    elseif ($l.StartsWith('editions/')) { $edicoes += @{ arquivo = $l; codigo = 'NSP'; nome = 'Novo Set' } }
  }
  $r = @{ v = 1; ok = $true; lote = $null; forge = $null; cartasNaBase = 33565; aceitas = $aceitas; recusadas = @(); edicoes = $edicoes; fumaca = $null }
  [IO.File]::WriteAllText($saida, (ConvertTo-Json -Depth 5 -Compress $r))
  [Console]::Error.WriteLine('[ponte] validar: ok')
  exit 0
}
[Console]::Out.WriteLine('{"type":"ready","cards":33565,"initMs":1}')
[Console]::Out.Flush()
$null = [Console]::In.ReadToEnd()
exit 0
"#;

#[cfg(windows)]
fn ponte_powershell(script: &Path, extra: &'static [&'static str]) -> PonteProcesso {
    let script = script.to_path_buf();
    PonteProcesso::de_comando(Box::new(move |assets: &Path, args: &[String]| {
        let mut cmd = Command::new("powershell");
        cmd.args(["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-File"])
            .arg(&script)
            .arg("--assets")
            .arg(assets)
            .args(args)
            .args(extra);
        cmd
    }))
}

#[cfg(windows)]
#[test]
fn ponte_de_processo_valida_sobe_o_ready_e_morre_quando_a_partida_comeca() {
    let t = Temp::nova("processo");
    let script = t.0.join("ponte falsa.ps1");
    fs::write(&script, PONTE_POWERSHELL).unwrap();
    let (pastas, res_base) = montar_base(&t.0);
    preparar_base(&pastas, &res_base).unwrap();
    let fonte = FonteFalsa::nova();
    let ponte = ponte_powershell(&script, &[]);

    let mut orq = Orquestrador::novo(pastas.clone(), res_base.clone(), &fonte, &ponte, AGORA);
    orq.partida_em_andamento = &sem_partida;
    // Com a ponte de verdade, as duas cartas passam (o script aceita tudo).
    assert_eq!(orq.rodar(), Resultado::Preparado { ambiente: ID_NOVO.to_string(), aceitas: 2, recusadas: 0 });
    let marca = Marca::ler(&pastas.ambiente(ID_NOVO).join("MARCA.json")).unwrap();
    assert_eq!(marca.aceitas, ["carta_boa", "carta_ruim"]);
    assert_eq!(ler_atual(&pastas).unwrap().ambiente, ID_NOVO);

    // Partida começando no meio: a ponte morre na hora, sem esperar o prazo.
    let dorminhoca = ponte_powershell(&script, &["--dorme"]);
    let t0 = Instant::now();
    let parar = || t0.elapsed() > Duration::from_millis(1_500);
    let erro = dorminhoca.validar(&pastas.ambiente(ID_NOVO), &["--validar".to_string()], &parar).unwrap_err();
    assert!(matches!(erro, ErroPonte::Interrompida), "{erro:?}");
    assert!(t0.elapsed() < Duration::from_secs(10), "{:?}", t0.elapsed());
    let erro = dorminhoca.ready(&pastas.ambiente(ID_NOVO), &parar).unwrap_err();
    assert!(matches!(erro, ErroPonte::Interrompida), "{erro:?}");
}

// Filho do teste da JVM órfã: a pasta com o script da ponte falsa.
#[cfg(windows)]
const ENV_APP_DIR: &str = "MTGPRO_ORQ_APP_DIR";

/// Só age como filho de [`ponte_do_validar_morre_junto_com_o_app`]: faz o
/// papel do app com o `--validar` rodando (stdin da ponte já fechado) até
/// ser morto. Sem a variável, não faz nada.
#[cfg(windows)]
#[test]
fn app_com_validar_rodando_que_vai_ser_morto() {
    let Some(dir) = std::env::var_os(ENV_APP_DIR).map(PathBuf::from) else {
        return;
    };
    let ponte = ponte_powershell(&dir.join("ponte falsa.ps1"), &["--dorme-com-pid"]);
    let resultado = ponte.validar(&dir, &["--validar".to_string()], &|| false);
    panic!("o app devia ter sido morto antes de a ponte sair: {resultado:?}");
}

/// Se o processo `pid` ainda roda, pelo `tasklist`.
#[cfg(windows)]
fn processo_vivo(pid: u32) -> bool {
    let saida = Command::new("tasklist")
        .args(["/FI", &format!("PID eq {pid}"), "/NH", "/FO", "CSV"])
        .output()
        .unwrap();
    String::from_utf8_lossy(&saida.stdout).contains(&format!("\"{pid}\""))
}

/// O app fechado (ou derrubado pelo instalador da atualização) no meio do
/// `--validar`: sem `Drop`, sem stdin aberto para dar EOF. A ponte não pode
/// ficar viva segurando o `java.exe` e o jar da pasta de instalação.
#[cfg(windows)]
#[test]
fn ponte_do_validar_morre_junto_com_o_app() {
    let t = Temp::nova("app morto");
    fs::write(t.0.join("ponte falsa.ps1"), PONTE_POWERSHELL).unwrap();
    let mut app = Command::new(std::env::current_exe().unwrap())
        .args(["app_com_validar_rodando_que_vai_ser_morto", "--exact", "--nocapture", "--test-threads", "1"])
        .env(ENV_APP_DIR, &t.0)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .unwrap();
    let arquivo_pid = t.0.join("ponte.pid");
    let limite = Instant::now() + Duration::from_secs(60);
    let pid = loop {
        if let Some(pid) = fs::read_to_string(&arquivo_pid).ok().and_then(|p| p.trim().parse::<u32>().ok()) {
            break pid;
        }
        if let Some(status) = app.try_wait().unwrap() {
            panic!("o app saiu antes de a ponte subir ({status})");
        }
        assert!(Instant::now() < limite, "a ponte falsa não subiu");
        std::thread::sleep(Duration::from_millis(50));
    };
    assert!(processo_vivo(pid), "a ponte {pid} devia estar rodando");

    app.kill().unwrap();
    app.wait().unwrap();
    let limite = Instant::now() + Duration::from_secs(10);
    while processo_vivo(pid) && Instant::now() < limite {
        std::thread::sleep(Duration::from_millis(100));
    }
    let sobrou = processo_vivo(pid);
    if sobrou {
        let _ = Command::new("taskkill").args(["/F", "/T", "/PID", &pid.to_string()]).output();
    }
    assert!(!sobrou, "a ponte {pid} ficou órfã depois que o app morreu");
}
