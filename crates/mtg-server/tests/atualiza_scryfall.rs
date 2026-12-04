#![allow(clippy::unwrap_used, clippy::expect_used)]
//! Cartas novas do Scryfall contra um Scryfall falso em 127.0.0.1: `/sets`,
//! `cards/search` paginado, o `catalogo-extra.db`, a reaplicação na cópia de
//! trabalho do catálogo e as rotas `/api/cartas-novas`.
use std::collections::HashMap;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use mtg_db::{CardStore, Printing, SetExtra};
use mtg_server::atualiza_cartas::ambiente::{PastasForge, ARQUIVO_MARCA};
use mtg_server::atualiza_cartas::github::Atualizacao;
use mtg_server::atualiza_cartas::scryfall::{
    checar, reaplicar_extras, ResultadoScryfall, Scryfall, CHAVE_SCRYFALL, FORGE_ACEITA, FORGE_PENDENTE,
    FORGE_RECUSADA, INTERVALO_ENTRE_CHAMADAS, USER_AGENT,
};
use serde_json::json;

/// 2026-12-04T00:00:00Z
const AGORA: u64 = 1_796_342_400;
const HORA: u64 = 3_600;
/// Data do bulk que gerou o catálogo do instalador.
const DATA_DA_BASE: &str = "2026-11-01T10:00:00.000+00:00";

// ---------------------------------------------------------------------------
// Scryfall falso
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
struct Pedido {
    caminho: String,
    user_agent: Option<String>,
    chegou: Instant,
}

#[derive(Clone)]
struct Servidor {
    base: String,
    rotas: Arc<Mutex<HashMap<String, (u16, String)>>>,
    pedidos: Arc<Mutex<Vec<Pedido>>>,
}

impl Servidor {
    fn novo() -> Servidor {
        let ouvinte = TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}", ouvinte.local_addr().unwrap());
        let servidor = Servidor { base, rotas: Arc::default(), pedidos: Arc::default() };
        let atende = servidor.clone();
        std::thread::spawn(move || {
            for conexao in ouvinte.incoming().flatten() {
                atende.atender(conexao);
            }
        });
        servidor
    }

    fn rota(&self, caminho: &str, status: u16, corpo: &serde_json::Value) {
        self.rotas.lock().unwrap().insert(caminho.to_string(), (status, corpo.to_string()));
    }

    fn pedidos(&self) -> Vec<Pedido> {
        self.pedidos.lock().unwrap().clone()
    }

    fn caminhos(&self) -> Vec<String> {
        self.pedidos().into_iter().map(|p| p.caminho).collect()
    }

    fn scryfall(&self) -> Scryfall {
        Scryfall::em(&self.base).expect("base local aceita")
    }

    fn atender(&self, mut conexao: TcpStream) {
        let mut lido = Vec::new();
        let mut pedaco = [0u8; 4096];
        while !lido.windows(4).any(|j| j == b"\r\n\r\n") {
            match conexao.read(&mut pedaco) {
                Ok(0) | Err(_) => return,
                Ok(n) => lido.extend_from_slice(&pedaco[..n]),
            }
        }
        let chegou = Instant::now();
        let texto = String::from_utf8_lossy(&lido).into_owned();
        let mut linhas = texto.split("\r\n");
        let caminho = linhas.next().unwrap_or_default().split(' ').nth(1).unwrap_or_default().to_string();
        let user_agent = linhas
            .filter_map(|l| l.split_once(':'))
            .find(|(k, _)| k.eq_ignore_ascii_case("user-agent"))
            .map(|(_, v)| v.trim().to_string());
        self.pedidos.lock().unwrap().push(Pedido { caminho: caminho.clone(), user_agent, chegou });
        let (status, corpo) = self
            .rotas
            .lock()
            .unwrap()
            .get(&caminho)
            .cloned()
            .unwrap_or((404, json!({"object": "error", "code": "not_found"}).to_string()));
        let resposta = format!(
            "HTTP/1.1 {status} X\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{corpo}",
            corpo.len()
        );
        let _ = conexao.write_all(resposta.as_bytes());
    }
}

fn set(code: &str, set_type: &str, lancado: &str, cartas: u32, digital: bool) -> serde_json::Value {
    json!({
        "object": "set", "code": code, "name": format!("Set {code}"), "set_type": set_type,
        "released_at": lancado, "card_count": cartas, "digital": digital,
    })
}

fn carta(id: &str, oracle: &str, nome: &str, set: &str, numero: &str) -> serde_json::Value {
    json!({
        "object": "card", "id": id, "oracle_id": oracle, "name": nome, "set": set,
        "set_name": format!("Set {set}"), "collector_number": numero, "released_at": "2026-11-20",
        "mana_cost": "{1}{G}", "cmc": 2.0, "type_line": "Creature — Elf Druid",
        "oracle_text": "Trample", "power": "2", "toughness": "2", "colors": ["G"],
        "color_identity": ["G"], "keywords": ["Trample"], "rarity": "common", "layout": "normal",
        "games": ["paper", "arena"], "legalities": {"commander": "legal"},
        "image_uris": {
            "normal": format!("https://cards.scryfall.io/normal/{id}.jpg"),
            "art_crop": format!("https://cards.scryfall.io/art_crop/{id}.jpg"),
        },
    })
}

const BUSCA_NOV: &str = "/cards/search?q=e%3Anov&unique=prints";
const BUSCA_NOV_2: &str = "/cards/search?page=2&q=e%3Anov&unique=prints";

/// `/sets` com um set da base, o novo, um digital, um futuro e um de fichas;
/// o novo vem em duas páginas, com duas artes da mesma carta.
fn servidor_com_set_novo() -> Servidor {
    let s = Servidor::novo();
    s.rota(
        "/sets",
        200,
        &json!({"object": "list", "has_more": false, "data": [
            set("old", "expansion", "2026-01-10", 2, false),
            set("nov", "expansion", "2026-11-20", 3, false),
            set("dig", "alchemy", "2026-11-21", 30, true),
            set("fut", "expansion", "2027-02-01", 10, false),
            set("tnov", "token", "2026-11-20", 5, false),
        ]}),
    );
    s.rota(
        BUSCA_NOV,
        200,
        &json!({"object": "list", "has_more": true, "next_page": format!("{}{BUSCA_NOV_2}", s.base), "data": [
            carta("p-a1", "o-a", "Nova Criatura", "nov", "1"),
            carta("p-a2", "o-a", "Nova Criatura", "nov", "1b"),
        ]}),
    );
    s.rota(
        BUSCA_NOV_2,
        200,
        &json!({"object": "list", "has_more": false, "data": [
            carta("p-b1", "o-b", "Novo Elfo", "nov", "2"),
        ]}),
    );
    s
}

// ---------------------------------------------------------------------------
// Disco
// ---------------------------------------------------------------------------

struct Temp(PathBuf);

impl Temp {
    fn nova(nome: &str) -> Temp {
        let dir = std::env::temp_dir().join(format!("mtgpro-scryfall-{nome}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        Temp(dir)
    }
}

impl Drop for Temp {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn impressao(id: &str, oracle: &str, nome: &str, set: &str) -> Printing {
    Printing {
        printing_id: id.to_string(),
        oracle_id: Some(oracle.to_string()),
        name: nome.to_string(),
        set_code: set.to_uppercase(),
        set_name: format!("Set {set}"),
        collector_num: "1".to_string(),
        released_at: Some("2026-01-10".to_string()),
        frame_effects: None,
        promo: false,
        image_art_crop: Some(format!("https://cards.scryfall.io/art_crop/{id}.jpg")),
        image_normal: Some(format!("https://cards.scryfall.io/normal/{id}.jpg")),
        artist: None,
        finishes: None,
        promo_types: None,
    }
}

/// Uma cópia de trabalho do catálogo com as impressões dadas e a data do bulk.
fn catalogo(caminho: &Path, impressoes: &[Printing]) {
    let mut store = CardStore::open(caminho).unwrap();
    store.import_printings(impressoes).unwrap();
    store.set_meta("bulk_updated_at", DATA_DA_BASE).unwrap();
}

fn base_antiga(caminho: &Path) {
    catalogo(caminho, &[impressao("p-velha", "o-velha", "Carta Velha", "old")]);
}

fn pastas(t: &Temp) -> PastasForge {
    PastasForge::em(&t.0.join("local"))
}

fn estado_scryfall(pastas: &PastasForge) -> serde_json::Value {
    Atualizacao::ler(pastas).outros.get(CHAVE_SCRYFALL).cloned().unwrap_or_default()
}

// ---------------------------------------------------------------------------
// Checagem
// ---------------------------------------------------------------------------

#[test]
fn set_novo_entra_no_extra_paginado_com_pausa_e_user_agent_generico() {
    let t = Temp::nova("novo");
    let pastas = pastas(&t);
    let copia = t.0.join("catalog.db");
    base_antiga(&copia);
    // O que o GitHub já gravou no atualizacao.json fica intacto.
    let mut antes = Atualizacao::default();
    antes.github.etag = Some("\"etag-do-github\"".to_string());
    antes.gravar(&pastas).unwrap();

    let s = servidor_com_set_novo();
    let resultado = checar(&mut s.scryfall(), &pastas, &copia, AGORA);
    assert_eq!(resultado, ResultadoScryfall::Importados { sets: vec!["NOV".to_string()], cartas: 2, impressoes: 3 });

    assert_eq!(s.caminhos(), vec!["/sets".to_string(), BUSCA_NOV.to_string(), BUSCA_NOV_2.to_string()]);
    let pedidos = s.pedidos();
    for p in &pedidos {
        assert_eq!(p.user_agent.as_deref(), Some(USER_AGENT), "{}: User-Agent genérico", p.caminho);
    }
    assert_eq!(USER_AGENT, "MTGPRO", "nenhum dado do usuário no User-Agent");
    // Margem de 10 ms para o relógio do servidor; a pausa é do cliente.
    let piso = INTERVALO_ENTRE_CHAMADAS - Duration::from_millis(10);
    for par in pedidos.windows(2) {
        let entre = par[1].chegou.duration_since(par[0].chegou);
        assert!(entre >= piso, "{} -> {}: só {entre:?} entre chamadas", par[0].caminho, par[1].caminho);
    }

    let extra = CardStore::open_read_only(&pastas.catalogo_extra()).unwrap();
    let nova = extra.find_by_oracle_id("o-a").unwrap().expect("carta nova no extra");
    assert_eq!(nova.summary.name, "Nova Criatura");
    assert!(extra.find_by_oracle_id("o-b").unwrap().is_some());
    assert_eq!(extra.printing_count().unwrap(), 3, "as duas artes e o elfo");
    assert_eq!(
        extra.sets_extra().unwrap(),
        vec![SetExtra { set_code: "NOV".to_string(), ambiente: None, forge_status: FORGE_PENDENTE.to_string() }]
    );

    let estado = estado_scryfall(&pastas);
    assert_eq!(estado["ultimaChecagem"], json!(AGORA));
    assert_eq!(estado["sets"], json!({"nov": 3}));
    assert_eq!(Atualizacao::ler(&pastas).github.etag.as_deref(), Some("\"etag-do-github\""));

    // Menos de 24 h: nenhuma chamada.
    let antes = s.pedidos().len();
    assert_eq!(checar(&mut s.scryfall(), &pastas, &copia, AGORA + HORA), ResultadoScryfall::NaoDevida);
    assert_eq!(s.pedidos().len(), antes);

    // Um dia depois, o set já visto com a mesma contagem: só o /sets.
    assert_eq!(checar(&mut s.scryfall(), &pastas, &copia, AGORA + 25 * HORA), ResultadoScryfall::SemNovidade);
    assert_eq!(s.caminhos()[antes..].to_vec(), vec!["/sets".to_string()]);
}

#[test]
fn set_que_cresceu_e_buscado_de_novo_e_pagina_de_outro_host_e_recusada() {
    let t = Temp::nova("cresceu");
    let pastas = pastas(&t);
    let copia = t.0.join("catalog.db");
    base_antiga(&copia);
    let s = servidor_com_set_novo();
    assert!(matches!(checar(&mut s.scryfall(), &pastas, &copia, AGORA), ResultadoScryfall::Importados { .. }));

    // O Scryfall diz que o set ganhou carta; a página aponta para outro host.
    s.rota(
        "/sets",
        200,
        &json!({"object": "list", "has_more": false, "data": [set("nov", "expansion", "2026-11-20", 4, false)]}),
    );
    s.rota(
        BUSCA_NOV,
        200,
        &json!({"object": "list", "has_more": true, "next_page": "https://evil.example/cards/search?page=2", "data": [
            carta("p-c1", "o-c", "Terceira Carta", "nov", "3"),
        ]}),
    );
    let resultado = checar(&mut s.scryfall(), &pastas, &copia, AGORA + 25 * HORA);
    assert!(matches!(resultado, ResultadoScryfall::Indisponivel(_)), "{resultado:?}");
    assert!(!s.caminhos().iter().any(|c| c.contains("evil")));
    // O set pela metade não conta como visto: volta na próxima checagem.
    assert_eq!(estado_scryfall(&pastas)["sets"], json!({"nov": 3}));
}

#[test]
fn set_sem_carta_erro_do_scryfall_e_outro_app_checando() {
    let t = Temp::nova("bordas");
    let pastas = pastas(&t);
    let copia = t.0.join("catalog.db");
    base_antiga(&copia);
    let s = Servidor::novo();

    // HTTP 500 no /sets: indisponível, nada gravado.
    s.rota("/sets", 500, &json!({"object": "error"}));
    let resultado = checar(&mut s.scryfall(), &pastas, &copia, AGORA);
    assert!(matches!(resultado, ResultadoScryfall::Indisponivel(_)), "{resultado:?}");
    assert!(!pastas.atualizacao_json().exists());

    // Outro app com a trava: nem pergunta ao Scryfall.
    let antes = s.pedidos().len();
    let trava = mtg_server::atualiza_cartas::orquestrador::travar(&pastas).unwrap().expect("trava livre");
    assert_eq!(checar(&mut s.scryfall(), &pastas, &copia, AGORA), ResultadoScryfall::Ocupado);
    drop(trava);
    assert_eq!(s.pedidos().len(), antes);

    // Set novo cuja busca dá 404 (nenhuma carta): visto, sem extra criado.
    s.rota(
        "/sets",
        200,
        &json!({"object": "list", "data": [set("vaz", "expansion", "2026-11-20", 7, false)]}),
    );
    assert_eq!(checar(&mut s.scryfall(), &pastas, &copia, AGORA), ResultadoScryfall::SemNovidade);
    assert!(s.caminhos().contains(&"/cards/search?q=e%3Avaz&unique=prints".to_string()));
    assert_eq!(estado_scryfall(&pastas)["sets"], json!({"vaz": 7}));
    assert!(!pastas.catalogo_extra().exists(), "set vazio não cria o extra");
}

/// Pega tudo que sair no log de `info` para cima enquanto `f` roda.
fn log_acima_de_debug(f: impl FnOnce()) -> String {
    #[derive(Clone, Default)]
    struct Buffer(Arc<Mutex<Vec<u8>>>);
    impl Write for Buffer {
        fn write(&mut self, dados: &[u8]) -> std::io::Result<usize> {
            self.0.lock().unwrap().extend_from_slice(dados);
            Ok(dados.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }
    let buffer = Buffer::default();
    let escreve = buffer.clone();
    let assinante = tracing_subscriber::fmt()
        .with_max_level(tracing::Level::INFO)
        .with_writer(move || escreve.clone())
        .finish();
    tracing::subscriber::with_default(assinante, f);
    let texto = String::from_utf8_lossy(&buffer.0.lock().unwrap()).into_owned();
    texto
}

#[test]
fn offline_nao_muda_nada_e_nao_loga_acima_de_debug() {
    let t = Temp::nova("offline");
    let pastas = pastas(&t);
    let copia = t.0.join("catalog.db");
    base_antiga(&copia);
    let porta_fechada = {
        let ouvinte = TcpListener::bind("127.0.0.1:0").unwrap();
        ouvinte.local_addr().unwrap().port()
    };
    let mut scryfall = Scryfall::em(&format!("http://127.0.0.1:{porta_fechada}")).unwrap();

    let mut resultado = None;
    let log = log_acima_de_debug(|| resultado = Some(checar(&mut scryfall, &pastas, &copia, AGORA)));
    assert!(matches!(resultado, Some(ResultadoScryfall::Indisponivel(_))), "{resultado:?}");
    assert_eq!(log, "", "offline não aparece no log acima de debug");
    assert!(!pastas.catalogo_extra().exists(), "nada criado");
    assert!(!pastas.atualizacao_json().exists(), "nada gravado");
}

#[test]
fn endereco_do_scryfall_so_https_ou_maquina_local() {
    assert!(Scryfall::em("https://api.scryfall.com").is_some());
    assert!(Scryfall::em("http://127.0.0.1:9").is_some());
    assert!(Scryfall::em("http://localhost:9/").is_some());
    assert!(Scryfall::em("http://api.scryfall.com").is_none());
    assert!(Scryfall::em("http://127.0.0.1@evil.example").is_none());
    assert!(Scryfall::em("ftp://127.0.0.1").is_none());
}

// ---------------------------------------------------------------------------
// Reaplicação na cópia de trabalho
// ---------------------------------------------------------------------------

/// Um extra com o set NOV, como a checagem deixa.
fn extra_com_nov(t: &Temp, pastas: &PastasForge) -> PathBuf {
    let copia = t.0.join("para-checar.db");
    base_antiga(&copia);
    let s = servidor_com_set_novo();
    assert!(matches!(checar(&mut s.scryfall(), pastas, &copia, AGORA), ResultadoScryfall::Importados { .. }));
    pastas.catalogo_extra()
}

#[test]
fn extras_sobrevivem_a_troca_de_versao_e_set_que_chegou_na_base_sai_do_extra() {
    let t = Temp::nova("reaplica");
    let pastas = pastas(&t);
    let extra = extra_com_nov(&t, &pastas);

    // Versão 1: a base não tem o NOV; a cópia nova recebe o extra.
    let v1 = t.0.join("v1.db");
    base_antiga(&v1);
    let aplicado = reaplicar_extras(&extra, &v1, true, None).unwrap();
    assert_eq!((aplicado.cartas, aplicado.impressoes), (2, 3));
    let copia = CardStore::open_read_only(&v1).unwrap();
    assert!(copia.find_by_oracle_id("o-a").unwrap().is_some());
    assert!(copia.find_by_oracle_id("o-velha").unwrap().is_none(), "base só com impressão");
    drop(copia);
    // Reaplicar na mesma cópia não duplica nem falha.
    let de_novo = reaplicar_extras(&extra, &v1, false, None).unwrap();
    assert_eq!((de_novo.cartas, de_novo.impressoes), (0, 0));

    // Versão 2 ainda sem o NOV: o extra continua valendo.
    let v2 = t.0.join("v2.db");
    base_antiga(&v2);
    reaplicar_extras(&extra, &v2, true, None).unwrap();
    assert!(CardStore::open_read_only(&v2).unwrap().find_by_oracle_id("o-b").unwrap().is_some());

    // Versão 3 traz o NOV na base: ele sai do extra e a base manda.
    let v3 = t.0.join("v3.db");
    catalogo(&v3, &[impressao("p-velha", "o-velha", "Carta Velha", "old"), impressao("p-a1", "o-a", "Nova Criatura", "nov")]);
    let aplicado = reaplicar_extras(&extra, &v3, true, None).unwrap();
    assert_eq!(aplicado.sets_limpos, vec!["NOV".to_string()]);
    let sobra = CardStore::open_read_only(&extra).unwrap();
    assert_eq!(sobra.sets_extra().unwrap(), Vec::new());
    assert!(sobra.find_by_oracle_id("o-a").unwrap().is_none());
    assert_eq!(sobra.printing_count().unwrap(), 0);
    drop(sobra);
    assert!(CardStore::open_read_only(&v3).unwrap().find_by_oracle_id("o-b").unwrap().is_none());

    // Sem extra (primeira abertura, ou apagado): nada a fazer.
    let nada = reaplicar_extras(&t.0.join("nao-existe.db"), &v3, true, None).unwrap();
    assert_eq!((nada.cartas, nada.impressoes), (0, 0));
    assert!(!t.0.join("nao-existe.db").exists());
}

fn ambiente_com_marca(t: &Temp, aceitas: &[&str], recusadas: &[(&str, &str)]) -> PathBuf {
    let dir = t.0.join("ambiente");
    std::fs::create_dir_all(&dir).unwrap();
    let marca = json!({
        "v": 1, "appVersao": "0.2.6", "forgeCodigo": "abcdef1234567", "scriptsAte": "1111111222222",
        "patches": {}, "aceitas": aceitas,
        "recusadas": recusadas.iter().map(|(nome, set)| json!({"nome": nome, "set": set, "motivo": "UNDEFINED"})).collect::<Vec<_>>(),
    });
    std::fs::write(dir.join(ARQUIVO_MARCA), marca.to_string()).unwrap();
    dir
}

#[test]
fn status_do_forge_sai_da_marca_do_ambiente_da_sessao() {
    let t = Temp::nova("status");
    let pastas = pastas(&t);
    let extra = extra_com_nov(&t, &pastas);
    let copia = t.0.join("copia.db");
    base_antiga(&copia);

    let aceito = ambiente_com_marca(&t, &["Nova Criatura", "Novo Elfo"], &[]);
    reaplicar_extras(&extra, &copia, true, Some(&aceito)).unwrap();
    let status = |extra: &Path| CardStore::open_read_only(extra).unwrap().sets_extra().unwrap()[0].clone();
    assert_eq!(status(&extra).forge_status, FORGE_ACEITA);
    assert_eq!(status(&extra).ambiente.as_deref(), Some("0.2.6-abcdef1+1111111"));

    let recusado = ambiente_com_marca(&t, &["Nova Criatura"], &[("Novo Elfo", "NOV")]);
    reaplicar_extras(&extra, &copia, false, Some(&recusado)).unwrap();
    assert_eq!(status(&extra).forge_status, FORGE_RECUSADA);

    // Ambiente sem marca legível: o Forge ainda não disse nada.
    std::fs::write(recusado.join(ARQUIVO_MARCA), "{").unwrap();
    reaplicar_extras(&extra, &copia, false, Some(&recusado)).unwrap();
    assert_eq!(status(&extra).forge_status, FORGE_PENDENTE);
    assert_eq!(status(&extra).ambiente, None);
}

// ---------------------------------------------------------------------------
// Rotas
// ---------------------------------------------------------------------------

#[tokio::test(flavor = "multi_thread")]
async fn rotas_de_cartas_novas_leem_e_marcam_vistas() {
    let t = Temp::nova("rotas");
    let pastas = pastas(&t);
    let ambiente = ambiente_com_marca(&t, &["Nova Criatura", "Novo Elfo"], &[("Carta Quebrada", "NOV")]);
    let rotas = mtg_server::atualiza_cartas::estado::rotas(Some(pastas.clone()), Some(ambiente));
    let ouvinte = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", ouvinte.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(ouvinte, rotas).await });

    let pedir = |metodo: &'static str, caminho: &str| {
        let url = format!("{base}{caminho}");
        tokio::task::spawn_blocking(move || {
            let mut resposta = match metodo {
                "POST" => ureq::post(&url).send_empty().unwrap(),
                _ => ureq::get(&url).call().unwrap(),
            };
            let status = resposta.status().as_u16();
            (status, resposta.body_mut().read_to_string().unwrap())
        })
    };

    let (status, corpo) = pedir("GET", "/api/cartas-novas").await.unwrap();
    assert_eq!(status, 200);
    let lido: serde_json::Value = serde_json::from_str(&corpo).unwrap();
    assert_eq!(lido["novas"], json!(["Nova Criatura", "Novo Elfo"]));
    assert_eq!(lido["aceitas"], json!(2));
    assert_eq!(lido["recusadas"][0]["nome"], json!("Carta Quebrada"));

    let (status, _) = pedir("POST", "/api/cartas-novas/visto").await.unwrap();
    assert_eq!(status, 204);
    let (_, corpo) = pedir("GET", "/api/cartas-novas").await.unwrap();
    let lido: serde_json::Value = serde_json::from_str(&corpo).unwrap();
    assert_eq!(lido["novas"], json!([]), "vistas não voltam");
    assert_eq!(lido["recusadas"][0]["nome"], json!("Carta Quebrada"), "recusada segue esperando o app");
}

#[tokio::test(flavor = "multi_thread")]
async fn rotas_sem_ambiente_respondem_vazio() {
    let rotas = mtg_server::atualiza_cartas::estado::rotas(None, None);
    let ouvinte = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", ouvinte.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(ouvinte, rotas).await });
    let (status, corpo) = tokio::task::spawn_blocking(move || {
        let mut r = ureq::post(&format!("{base}/api/cartas-novas/visto")).send_empty().unwrap();
        let status = r.status().as_u16();
        let _ = r.body_mut().read_to_string();
        let mut r = ureq::get(&format!("{base}/api/cartas-novas")).call().unwrap();
        (status, r.body_mut().read_to_string().unwrap())
    })
    .await
    .unwrap();
    assert_eq!(status, 204);
    let lido: serde_json::Value = serde_json::from_str(&corpo).unwrap();
    assert_eq!(lido, json!({"ambiente": null, "novas": [], "aceitas": 0, "recusadas": []}));
}
