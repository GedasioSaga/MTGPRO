#![allow(clippy::unwrap_used, clippy::expect_used)]
//! Diferença com o Forge oficial contra um GitHub falso em 127.0.0.1
//! (`MTG_FORGE_UPSTREAM` aponta para ele): descida por hash, ETag, limite,
//! lista branca e conferência do SHA-1 do blob.
use std::collections::{BTreeMap, HashMap};
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use mtg_server::atualiza_cartas::ambiente::PastasForge;
use mtg_server::atualiza_cartas::github::{
    sha_do_blob, ArquivoNovo, Atualizacao, Checagem, Diferenca, EstadoGithub, Manifesto, Upstream,
    ENV_FORGE_UPSTREAM, MAXIMO_ARQUIVOS_NOVOS,
};
use serde_json::json;

/// 2026-12-04T00:00:00Z
const AGORA: u64 = 1_796_342_400;
const HORA: u64 = 3_600;

const COMMIT_BASE: &str = "2222222222222222222222222222222222222222";
const COMMIT_NOVO: &str = "1111111111111111111111111111111111111111";

const NOVA_CARTA: &str = "Name:Nova Carta\nManaCost:1 G\nTypes:Creature Elf\nPT:1/1\nOracle:\n";
const NOVA_EDICAO: &str = "[metadata]\nCode=NSP\nName=New Set, Part 2\n[cards]\n1 C Nova Carta\n";

// ---------------------------------------------------------------------------
// GitHub falso
// ---------------------------------------------------------------------------

#[derive(Clone)]
struct Resposta {
    status: u16,
    cabecalhos: Vec<(String, String)>,
    corpo: Vec<u8>,
    etag: Option<String>,
}

impl Resposta {
    fn json(valor: &serde_json::Value) -> Resposta {
        Resposta { status: 200, cabecalhos: Vec::new(), corpo: valor.to_string().into_bytes(), etag: None }
    }
    fn texto(corpo: &str) -> Resposta {
        Resposta { status: 200, cabecalhos: Vec::new(), corpo: corpo.as_bytes().to_vec(), etag: None }
    }
    fn status(status: u16, cabecalhos: &[(&str, String)]) -> Resposta {
        Resposta {
            status,
            cabecalhos: cabecalhos.iter().map(|(k, v)| ((*k).to_string(), v.clone())).collect(),
            corpo: b"{\"message\":\"API rate limit exceeded\"}".to_vec(),
            etag: None,
        }
    }
    fn com(mut self, cabecalho: &str, valor: String) -> Resposta {
        self.cabecalhos.push((cabecalho.to_string(), valor));
        self
    }
}

#[derive(Debug, Clone)]
struct Pedido {
    caminho: String,
    if_none_match: Option<String>,
}

#[derive(Clone)]
struct Servidor {
    base: String,
    rotas: Arc<Mutex<HashMap<String, Resposta>>>,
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

    fn rota(&self, caminho: &str, resposta: Resposta) {
        self.rotas.lock().unwrap().insert(caminho.to_string(), resposta);
    }

    fn arvore(&self, sha: &str, entradas: &[serde_json::Value]) {
        self.arvore_marcada(sha, entradas, false);
    }

    fn arvore_marcada(&self, sha: &str, entradas: &[serde_json::Value], truncated: bool) {
        let corpo = json!({ "sha": sha, "url": "x", "tree": entradas, "truncated": truncated });
        self.rota(&format!("/api/git/trees/{sha}"), Resposta::json(&corpo));
    }

    fn pedidos(&self) -> Vec<Pedido> {
        self.pedidos.lock().unwrap().clone()
    }

    fn chamadas_api(&self) -> usize {
        self.pedidos().iter().filter(|p| p.caminho.starts_with("/api/")).count()
    }

    fn pediu(&self, caminho: &str) -> bool {
        self.pedidos().iter().any(|p| p.caminho == caminho)
    }

    fn upstream(&self) -> Upstream {
        Upstream::em(&self.base).expect("base local aceita")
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
        let texto = String::from_utf8_lossy(&lido).into_owned();
        let mut linhas = texto.split("\r\n");
        let primeira = linhas.next().unwrap_or_default();
        let caminho = decodificar(primeira.split(' ').nth(1).unwrap_or_default());
        let if_none_match = linhas
            .filter_map(|l| l.split_once(':'))
            .find(|(k, _)| k.eq_ignore_ascii_case("if-none-match"))
            .map(|(_, v)| v.trim().to_string());
        self.pedidos.lock().unwrap().push(Pedido { caminho: caminho.clone(), if_none_match: if_none_match.clone() });

        let resposta = self.rotas.lock().unwrap().get(&caminho).cloned();
        let resposta = match resposta {
            Some(r) if r.etag.is_some() && r.etag == if_none_match => Resposta {
                status: 304,
                cabecalhos: vec![("ETag".into(), r.etag.clone().unwrap_or_default())],
                corpo: Vec::new(),
                etag: None,
            },
            Some(mut r) => {
                if let Some(etag) = r.etag.clone() {
                    r.cabecalhos.push(("ETag".into(), etag));
                }
                r
            }
            None => Resposta { status: 404, cabecalhos: Vec::new(), corpo: b"Not Found".to_vec(), etag: None },
        };
        let mut saida = format!("HTTP/1.1 {} X\r\nContent-Length: {}\r\nConnection: close\r\n", resposta.status, resposta.corpo.len());
        for (k, v) in &resposta.cabecalhos {
            saida.push_str(&format!("{k}: {v}\r\n"));
        }
        saida.push_str("\r\n");
        let _ = conexao.write_all(saida.as_bytes());
        let _ = conexao.write_all(&resposta.corpo);
    }
}

/// `%XX` → byte: o servidor guarda o caminho como o cliente quis dizer.
fn decodificar(caminho: &str) -> String {
    let bytes = caminho.as_bytes();
    let mut saida = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Ok(b) = u8::from_str_radix(&caminho[i + 1..i + 3], 16) {
                saida.push(b);
                i += 3;
                continue;
            }
        }
        saida.push(bytes[i]);
        i += 1;
    }
    String::from_utf8(saida).unwrap()
}

fn sha(n: u32) -> String {
    format!("{n:040x}")
}

fn pasta(nome: &str, sha: &str) -> serde_json::Value {
    json!({ "path": nome, "mode": "040000", "type": "tree", "sha": sha, "url": "x" })
}

fn arquivo(nome: &str, sha: &str, tamanho: usize) -> serde_json::Value {
    json!({ "path": nome, "mode": "100644", "type": "blob", "sha": sha, "size": tamanho, "url": "x" })
}

fn arquivo_com(nome: &str, conteudo: &str) -> serde_json::Value {
    arquivo(nome, &sha_do_blob(conteudo.as_bytes()), conteudo.len())
}

fn letras() -> impl Iterator<Item = (char, u32)> {
    ('a'..='z').zip(0u32..)
}

fn sha_letra(letra_indice: u32) -> String {
    sha(1_000 + letra_indice)
}

/// O ramo `master` aponta para `COMMIT_NOVO`, com a árvore raiz `sha(1)`.
fn ramo(servidor: &Servidor, etag: Option<&str>) {
    let corpo = json!({
        "name": "master",
        "commit": { "sha": COMMIT_NOVO, "commit": { "tree": { "sha": sha(1), "url": "x" } } }
    });
    let mut resposta = Resposta::json(&corpo);
    resposta.etag = etag.map(str::to_string);
    servidor.rota("/api/branches/master", resposta);
}

/// Raiz → `forge-gui` → `res`, com `cardsfolder` `sha(10)`, `editions`
/// `sha(11)` e `tokenscripts` `sha(12)`.
fn caminho_ate_res(servidor: &Servidor) {
    servidor.arvore(&sha(1), &[pasta("forge-gui", &sha(2)), arquivo("README.md", &sha(3), 10), pasta("forge-core", &sha(4))]);
    servidor.arvore(&sha(2), &[pasta("src", &sha(5)), pasta("res", &sha(6))]);
    servidor.arvore(
        &sha(6),
        &[
            pasta("cardsfolder", &sha(10)),
            pasta("editions", &sha(11)),
            pasta("tokenscripts", &sha(12)),
            pasta("ai", &sha(13)),
            arquivo("howto.txt", &sha(14), 10),
        ],
    );
}

/// O Forge oficial de mentira: só a letra `a` e `editions` mudaram desde a
/// base, e a letra `a` traz uma carta nova e um punhado de nomes hostis.
fn upstream_com_novidades(servidor: &Servidor) {
    ramo(servidor, Some("W/\"e1\""));
    caminho_ate_res(servidor);
    let mut cardsfolder: Vec<serde_json::Value> = letras().map(|(l, i)| pasta(&l.to_string(), &sha_letra(i))).collect();
    cardsfolder.push(pasta("upcoming", &sha(20)));
    cardsfolder.push(pasta("rebalanced", &sha(21)));
    cardsfolder.push(arquivo("mkzip.sh", &sha(22), 10));
    cardsfolder.push(arquivo("solta.txt", &sha(23), 10));
    servidor.arvore(&sha(10), &cardsfolder);
    servidor.arvore(
        &sha_letra(0),
        &[
            arquivo("antiga.txt", &sha(30), 10),
            // Nome que a lista branca recusaria, mas a base já tem: só é pulado.
            arquivo("velha ção.txt", &sha(39), 10),
            arquivo("Antiga.txt", &sha(31), 10),
            arquivo_com("nova_carta.txt", NOVA_CARTA),
            arquivo("..", &sha(32), 10),
            arquivo("../fora.txt", &sha(33), 10),
            arquivo("a/b.txt", &sha(34), 10),
            arquivo("con.txt", &sha(35), 10),
            arquivo("imagem.png", &sha(36), 10),
            json!({ "path": "link.txt", "mode": "120000", "type": "blob", "sha": sha(37), "size": 8, "url": "x" }),
            pasta("sub", &sha(38)),
        ],
    );
    servidor.arvore(&sha(11), &[arquivo("Base Antiga.txt", &sha(40), 10), arquivo_com("New Set, Part 2.txt", NOVA_EDICAO)]);
}

/// A base: mesma árvore do oficial em tudo, menos `res`, `cardsfolder`,
/// `cardsfolder/a` e `editions`.
fn manifesto_da_base() -> Manifesto {
    let mut subarvores = BTreeMap::new();
    subarvores.insert(".".to_string(), sha(900));
    subarvores.insert("cardsfolder".to_string(), sha(901));
    subarvores.insert("editions".to_string(), sha(902));
    subarvores.insert("tokenscripts".to_string(), sha(12));
    for (letra, i) in letras() {
        let hash = if letra == 'a' { sha(903) } else { sha_letra(i) };
        subarvores.insert(format!("cardsfolder/{letra}"), hash);
    }
    let mut blobs = BTreeMap::new();
    blobs.insert("cardsfolder/a/antiga.txt".to_string(), sha(30));
    blobs.insert("cardsfolder/a/velha ção.txt".to_string(), sha(39));
    blobs.insert("editions/Base Antiga.txt".to_string(), sha(40));
    Manifesto { v: 1, commit: COMMIT_BASE.to_string(), blobs, subarvores }
}

fn novos(checagem: Checagem) -> Diferenca {
    match checagem {
        Checagem::Novos(diferenca) => diferenca,
        outra => panic!("esperava Novos, veio {outra:?}"),
    }
}

struct Temp(PathBuf);
impl Temp {
    fn nova(nome: &str) -> Temp {
        let dir = std::env::temp_dir().join(format!("mtgpro github Ção {nome}-{}", std::process::id()));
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

// ---------------------------------------------------------------------------
// Descida e lista branca
// ---------------------------------------------------------------------------

#[test]
fn desce_so_pelas_subarvores_que_mudaram_e_acha_os_scripts_novos() {
    let servidor = Servidor::novo();
    upstream_com_novidades(&servidor);
    let mut estado = EstadoGithub::default();

    let diferenca = novos(servidor.upstream().checar(&manifesto_da_base(), None, &mut estado, AGORA));

    assert_eq!(diferenca.commit, COMMIT_NOVO);
    let caminhos: Vec<&str> = diferenca.arquivos.iter().map(|a| a.caminho.as_str()).collect();
    assert_eq!(caminhos, ["cardsfolder/a/nova_carta.txt", "editions/New Set, Part 2.txt"]);
    assert_eq!(diferenca.arquivos[0].sha, sha_do_blob(NOVA_CARTA.as_bytes()));

    // Ramo, raiz, forge-gui, res, cardsfolder, a, editions. Letra igual à da
    // base, tokenscripts, upcoming e rebalanced nunca são abertos.
    assert_eq!(servidor.chamadas_api(), 7, "{:?}", servidor.pedidos());
    assert!(!servidor.pediu(&format!("/api/git/trees/{}", sha_letra(1))));
    assert!(!servidor.pediu(&format!("/api/git/trees/{}", sha(12))));
    assert!(!servidor.pediu(&format!("/api/git/trees/{}", sha(20))));

    // Os hostis e os fora da lista branca ficam de fora, com motivo.
    let recusados: Vec<&str> = diferenca.recusados.iter().map(|r| r.caminho.as_str()).collect();
    for hostil in [
        "cardsfolder/a/..",
        "cardsfolder/a/../fora.txt",
        "cardsfolder/a/a/b.txt",
        "cardsfolder/a/con.txt",
        "cardsfolder/a/imagem.png",
        "cardsfolder/a/link.txt",
        "cardsfolder/a/Antiga.txt",
    ] {
        assert!(recusados.contains(&hostil), "{hostil} devia ser recusado: {recusados:?}");
    }
    assert!(diferenca.recusados.iter().all(|r| !r.motivo.is_empty()));
    assert!(!recusados.iter().any(|c| c.contains("velha")), "o que a base tem não é recusado: {recusados:?}");
    assert!(!caminhos.iter().any(|c| c.contains("solta") || c.contains("sub")));

    assert_eq!(estado.commit.as_deref(), Some(COMMIT_NOVO));
    assert_eq!(estado.arvore.as_deref(), Some(sha(1).as_str()));
    assert_eq!(estado.etag.as_deref(), Some("W/\"e1\""));
    assert_eq!(estado.ultima_checagem, Some(AGORA));
    assert_eq!(estado.limite_ate, None);
}

#[test]
fn pior_caso_com_tudo_mudado_fica_dentro_de_40_chamadas() {
    let servidor = Servidor::novo();
    upstream_com_novidades(&servidor);
    for (_, i) in letras().skip(1) {
        servidor.arvore(&sha_letra(i), &[arquivo("x.txt", &sha(5_000 + i), 10)]);
    }
    servidor.arvore(&sha(12), &[]);
    // Manifesto sem nenhuma subárvore: tudo é aberto.
    let manifesto = Manifesto { v: 1, commit: COMMIT_BASE.into(), blobs: BTreeMap::new(), subarvores: BTreeMap::new() };

    let diferenca = novos(servidor.upstream().checar(&manifesto, None, &mut EstadoGithub::default(), AGORA));

    // 1 ramo + raiz + forge-gui + res + 3 pastas + 26 letras.
    assert_eq!(servidor.chamadas_api(), 33, "{:?}", servidor.pedidos());
    assert!(servidor.chamadas_api() <= 40);
    // Sem blobs na base: em `a`, antiga.txt e nova_carta.txt (Antiga.txt é a
    // mesma no Windows e sai); 25 x.txt; as duas edições.
    assert_eq!(diferenca.arquivos.len(), 2 + 25 + 2, "{:?}", diferenca.arquivos);
}

#[test]
fn commit_igual_ao_da_base_ou_ao_aplicado_nao_desce() {
    let servidor = Servidor::novo();
    upstream_com_novidades(&servidor);
    let mut manifesto = manifesto_da_base();
    manifesto.commit = COMMIT_NOVO.to_string();
    let checagem = servidor.upstream().checar(&manifesto, None, &mut EstadoGithub::default(), AGORA);
    assert!(matches!(checagem, Checagem::SemNovidade), "{checagem:?}");
    assert_eq!(servidor.chamadas_api(), 1);

    let checagem = servidor.upstream().checar(&manifesto_da_base(), Some(COMMIT_NOVO), &mut EstadoGithub::default(), AGORA);
    assert!(matches!(checagem, Checagem::SemNovidade), "{checagem:?}");
    assert_eq!(servidor.chamadas_api(), 2);
}

#[test]
fn res_com_o_hash_da_base_nao_abre_nada_abaixo() {
    let servidor = Servidor::novo();
    upstream_com_novidades(&servidor);
    let mut manifesto = manifesto_da_base();
    manifesto.subarvores.insert(".".into(), sha(6));
    let checagem = servidor.upstream().checar(&manifesto, None, &mut EstadoGithub::default(), AGORA);
    assert!(matches!(checagem, Checagem::SemNovidade), "{checagem:?}");
    // Ramo, raiz e forge-gui: o hash de res já vem na árvore de forge-gui.
    assert_eq!(servidor.chamadas_api(), 3, "{:?}", servidor.pedidos());
}

#[test]
fn etag_manda_if_none_match_e_304_usa_o_commit_guardado() {
    let servidor = Servidor::novo();
    upstream_com_novidades(&servidor);
    let upstream = servidor.upstream();
    let manifesto = manifesto_da_base();
    let mut estado = EstadoGithub::default();
    novos(upstream.checar(&manifesto, None, &mut estado, AGORA));
    let antes = servidor.chamadas_api();

    // Já aplicado: o 304 encerra na primeira chamada.
    let checagem = upstream.checar(&manifesto, Some(COMMIT_NOVO), &mut estado, AGORA + 25 * HORA);
    assert!(matches!(checagem, Checagem::SemNovidade), "{checagem:?}");
    assert_eq!(servidor.chamadas_api(), antes + 1);
    let ultimo = servidor.pedidos().last().cloned().unwrap();
    assert_eq!(ultimo.if_none_match.as_deref(), Some("W/\"e1\""));
    assert_eq!(estado.ultima_checagem, Some(AGORA + 25 * HORA));

    // Não aplicado (a abertura anterior morreu no meio): o 304 desce pela
    // árvore guardada e acha os mesmos novos.
    let diferenca = novos(upstream.checar(&manifesto, None, &mut estado, AGORA + 50 * HORA));
    assert_eq!(diferenca.commit, COMMIT_NOVO);
    assert_eq!(diferenca.arquivos.len(), 2);
}

// ---------------------------------------------------------------------------
// Limite do GitHub
// ---------------------------------------------------------------------------

#[test]
fn limite_403_adia_em_silencio_guarda_o_reset_e_nao_chama_ate_la() {
    let servidor = Servidor::novo();
    upstream_com_novidades(&servidor);
    servidor.rota(
        &format!("/api/git/trees/{}", sha(2)),
        Resposta::status(403, &[("X-RateLimit-Remaining", "0".into()), ("X-RateLimit-Reset", (AGORA + 1_800).to_string())]),
    );
    let upstream = servidor.upstream();
    let mut estado = EstadoGithub::default();

    let checagem = upstream.checar(&manifesto_da_base(), None, &mut estado, AGORA);
    assert!(matches!(checagem, Checagem::Adiada { ate } if ate == AGORA + 1_800), "{checagem:?}");
    assert_eq!(estado.limite_ate, Some(AGORA + 1_800));
    assert_eq!(estado.ultima_checagem, None, "checagem que não foi até o fim não conta");
    assert!(!estado.checagem_devida(AGORA + 60));

    // Antes do reset: nenhuma chamada.
    let chamadas = servidor.chamadas_api();
    let checagem = upstream.checar(&manifesto_da_base(), None, &mut estado, AGORA + 60);
    assert!(matches!(checagem, Checagem::Adiada { ate } if ate == AGORA + 1_800), "{checagem:?}");
    assert_eq!(servidor.chamadas_api(), chamadas);

    // Depois do reset (e com o GitHub de volta): segue e limpa o limite.
    caminho_ate_res(&servidor);
    novos(upstream.checar(&manifesto_da_base(), None, &mut estado, AGORA + 1_800));
    assert_eq!(estado.limite_ate, None);
}

#[test]
fn restante_zero_para_antes_da_chamada_seguinte() {
    let servidor = Servidor::novo();
    upstream_com_novidades(&servidor);
    let raiz = json!({ "sha": sha(1), "url": "x", "truncated": false, "tree": [pasta("forge-gui", &sha(2))] });
    servidor.rota(
        &format!("/api/git/trees/{}", sha(1)),
        Resposta::json(&raiz).com("X-RateLimit-Remaining", "0".into()).com("X-RateLimit-Reset", (AGORA + 900).to_string()),
    );
    let mut estado = EstadoGithub::default();

    let checagem = servidor.upstream().checar(&manifesto_da_base(), None, &mut estado, AGORA);

    assert!(matches!(checagem, Checagem::Adiada { ate } if ate == AGORA + 900), "{checagem:?}");
    assert!(!servidor.pediu(&format!("/api/git/trees/{}", sha(2))), "não gasta a chamada que daria 403");
    assert_eq!(estado.limite_ate, Some(AGORA + 900));
}

#[test]
fn limite_429_com_retry_after_e_403_sem_cabecalho_adiam() {
    let servidor = Servidor::novo();
    servidor.rota("/api/branches/master", Resposta::status(429, &[("Retry-After", "120".into())]));
    let mut estado = EstadoGithub::default();
    let checagem = servidor.upstream().checar(&manifesto_da_base(), None, &mut estado, AGORA);
    assert!(matches!(checagem, Checagem::Adiada { ate } if ate == AGORA + 120), "{checagem:?}");

    let servidor = Servidor::novo();
    servidor.rota("/api/branches/master", Resposta::status(403, &[]));
    let mut estado = EstadoGithub::default();
    let checagem = servidor.upstream().checar(&manifesto_da_base(), None, &mut estado, AGORA);
    assert!(matches!(checagem, Checagem::Adiada { ate } if ate == AGORA + HORA), "{checagem:?}");

    // Reset absurdo (dias à frente) não trava a checagem por mais de um dia.
    let servidor = Servidor::novo();
    servidor.rota("/api/branches/master", Resposta::status(403, &[("X-RateLimit-Reset", (AGORA + 90 * 24 * HORA).to_string())]));
    let mut estado = EstadoGithub::default();
    let checagem = servidor.upstream().checar(&manifesto_da_base(), None, &mut estado, AGORA);
    assert!(matches!(checagem, Checagem::Adiada { ate } if ate == AGORA + 24 * HORA), "{checagem:?}");
}

// ---------------------------------------------------------------------------
// Sem rede e respostas estranhas
// ---------------------------------------------------------------------------

#[test]
fn sem_rede_nao_muda_o_estado() {
    // Porta que acabou de ser liberada: ninguém escuta.
    let porta = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
    let upstream = Upstream::em(&format!("http://127.0.0.1:{porta}")).unwrap();
    let mut estado = EstadoGithub::default();
    let checagem = upstream.checar(&manifesto_da_base(), None, &mut estado, AGORA);
    assert!(matches!(checagem, Checagem::Indisponivel(_)), "{checagem:?}");
    assert_eq!(estado, EstadoGithub::default());
}

#[test]
fn arvore_truncada_ou_sem_res_ou_grande_demais_fica_indisponivel() {
    let servidor = Servidor::novo();
    upstream_com_novidades(&servidor);
    servidor.arvore_marcada(&sha(6), &[pasta("cardsfolder", &sha(10))], true);
    let checagem = servidor.upstream().checar(&manifesto_da_base(), None, &mut EstadoGithub::default(), AGORA);
    assert!(matches!(checagem, Checagem::Indisponivel(_)), "{checagem:?}");

    let servidor = Servidor::novo();
    upstream_com_novidades(&servidor);
    servidor.arvore(&sha(2), &[pasta("src", &sha(5))]);
    let checagem = servidor.upstream().checar(&manifesto_da_base(), None, &mut EstadoGithub::default(), AGORA);
    assert!(matches!(checagem, Checagem::Indisponivel(_)), "{checagem:?}");

    // Manifesto errado (ou vazio) faria baixar a base inteira de novo.
    let servidor = Servidor::novo();
    upstream_com_novidades(&servidor);
    let muitos: Vec<serde_json::Value> =
        (0..=MAXIMO_ARQUIVOS_NOVOS).map(|i| arquivo(&format!("c{i}.txt"), &sha(100_000 + u32::try_from(i).unwrap()), 10)).collect();
    servidor.arvore(&sha_letra(0), &muitos);
    let checagem = servidor.upstream().checar(&manifesto_da_base(), None, &mut EstadoGithub::default(), AGORA);
    assert!(matches!(checagem, Checagem::Indisponivel(_)), "{checagem:?}");
}

// ---------------------------------------------------------------------------
// Download pelo raw
// ---------------------------------------------------------------------------

#[test]
fn baixa_pelo_raw_no_commit_e_recusa_sha_divergente_e_caminho_hostil() {
    let servidor = Servidor::novo();
    upstream_com_novidades(&servidor);
    let raw = |caminho: &str| format!("/raw/{COMMIT_NOVO}/forge-gui/res/{caminho}");
    servidor.rota(&raw("cardsfolder/a/nova_carta.txt"), Resposta::texto(NOVA_CARTA));
    servidor.rota(&raw("editions/New Set, Part 2.txt"), Resposta::texto("[metadata]\nCode=MAL\n"));
    let upstream = servidor.upstream();
    let mut diferenca = novos(upstream.checar(&manifesto_da_base(), None, &mut EstadoGithub::default(), AGORA));
    diferenca.arquivos.push(ArquivoNovo { caminho: "cardsfolder/a/../../../fora.txt".into(), sha: sha_do_blob(b"x"), tamanho: 1 });
    diferenca.arquivos.push(ArquivoNovo { caminho: "ai/Default.ai".into(), sha: sha_do_blob(b"x"), tamanho: 1 });
    let destino = Temp::nova("baixar");
    // Destino com o prefixo `\\?\` (como sai do canonicalize): o caminho
    // relativo com `/` tem que abrir lá também.
    let verbatim = std::fs::canonicalize(&destino.0).unwrap();

    let baixados = upstream.baixar(&diferenca, &verbatim).unwrap();

    assert_eq!(baixados.gravados, ["cardsfolder/a/nova_carta.txt"]);
    assert_eq!(std::fs::read_to_string(destino.0.join("cardsfolder/a/nova_carta.txt")).unwrap(), NOVA_CARTA);
    let recusados: Vec<(&str, &str)> = baixados.recusados.iter().map(|r| (r.caminho.as_str(), r.motivo.as_str())).collect();
    assert_eq!(recusados.len(), 3, "{recusados:?}");
    assert!(recusados.iter().any(|(c, m)| *c == "editions/New Set, Part 2.txt" && m.contains("SHA-1")), "{recusados:?}");
    assert!(!destino.0.join("editions").join("New Set, Part 2.txt").exists());
    assert!(!destino.0.parent().unwrap().join("fora.txt").exists());
    assert!(!servidor.pedidos().iter().any(|p| p.caminho.contains("fora") || p.caminho.contains("Default.ai")));
}

#[test]
fn baixar_nunca_troca_arquivo_que_ja_existe_e_para_sem_rede() {
    let servidor = Servidor::novo();
    upstream_com_novidades(&servidor);
    servidor.rota(&format!("/raw/{COMMIT_NOVO}/forge-gui/res/cardsfolder/a/nova_carta.txt"), Resposta::texto(NOVA_CARTA));
    let upstream = servidor.upstream();
    let mut diferenca = novos(upstream.checar(&manifesto_da_base(), None, &mut EstadoGithub::default(), AGORA));
    diferenca.arquivos.truncate(1);
    let destino = Temp::nova("existente");
    std::fs::create_dir_all(destino.0.join("cardsfolder/a")).unwrap();
    std::fs::write(destino.0.join("cardsfolder/a/nova_carta.txt"), "local").unwrap();

    let baixados = upstream.baixar(&diferenca, &destino.0).unwrap();
    assert!(baixados.gravados.is_empty());
    assert_eq!(baixados.recusados.len(), 1);
    assert_eq!(std::fs::read_to_string(destino.0.join("cardsfolder/a/nova_carta.txt")).unwrap(), "local");

    let porta = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
    let sem_rede = Upstream::em(&format!("http://127.0.0.1:{porta}")).unwrap();
    let outro = Temp::nova("sem-rede");
    assert!(sem_rede.baixar(&diferenca, &outro.0).is_err());

    // O commit vira pedaço da URL: só SHA-1.
    let hostil = Diferenca { commit: "../../outro-repo".into(), ..diferenca };
    let antes = servidor.pedidos().len();
    assert!(upstream.baixar(&hostil, &outro.0).is_err());
    assert_eq!(servidor.pedidos().len(), antes);
}

// ---------------------------------------------------------------------------
// atualizacao.json, base trocável e intervalo
// ---------------------------------------------------------------------------

#[test]
fn atualizacao_json_guarda_o_github_e_preserva_o_resto() {
    let local = Temp::nova("atualizacao");
    let pastas = PastasForge::em(&local.0);
    assert_eq!(Atualizacao::ler(&pastas), Atualizacao::default());

    let mut atualizacao = Atualizacao::ler(&pastas);
    atualizacao.github.limite_ate = Some(AGORA + 1_800);
    atualizacao.github.etag = Some("W/\"e1\"".into());
    atualizacao.outros.insert("setsVistos".into(), json!(["abc"]));
    atualizacao.gravar(&pastas).unwrap();

    let texto = std::fs::read_to_string(pastas.atualizacao_json()).unwrap();
    assert!(texto.contains("\"limiteAte\"") && texto.contains("\"setsVistos\""), "{texto}");
    assert_eq!(Atualizacao::ler(&pastas), atualizacao);

    std::fs::write(pastas.atualizacao_json(), "{ quebrado").unwrap();
    assert_eq!(Atualizacao::ler(&pastas), Atualizacao::default());
    std::fs::write(pastas.atualizacao_json(), "{\"v\":2,\"github\":{\"limiteAte\":5}}").unwrap();
    assert_eq!(Atualizacao::ler(&pastas), Atualizacao::default());
}

#[test]
fn manifesto_le_o_formato_do_publicar_e_recusa_o_resto() {
    let dir = Temp::nova("manifesto");
    let caminho = dir.0.join("res-manifest.json");
    let valor = json!({
        "v": 1,
        "commit": COMMIT_BASE,
        "blobs": { "cardsfolder/a/antiga.txt": sha(30) },
        "subarvores": { ".": sha(900), "cardsfolder/a": sha(903) }
    });
    // Com o BOM que editor do Windows põe.
    std::fs::write(&caminho, format!("\u{feff}{valor}")).unwrap();
    let manifesto = Manifesto::ler(&caminho).unwrap();
    assert_eq!(manifesto.commit, COMMIT_BASE);
    assert_eq!(manifesto.blobs.get("cardsfolder/a/antiga.txt"), Some(&sha(30)));
    assert_eq!(manifesto.subarvores.len(), 2);

    for ruim in [
        format!("{{\"v\":2,\"commit\":\"{COMMIT_BASE}\"}}"),
        "{\"v\":1,\"commit\":\"../x\"}".to_string(),
        "{\"v\":1}".to_string(),
        "nao e json".to_string(),
    ] {
        std::fs::write(&caminho, &ruim).unwrap();
        assert!(Manifesto::ler(&caminho).is_err(), "{ruim}");
    }
    assert!(Manifesto::ler(&dir.0.join("nao-existe.json")).is_err());
}

#[test]
fn base_trocavel_so_aceita_https_ou_a_propria_maquina() {
    assert!(Upstream::em("https://espelho.exemplo/forge").is_some());
    assert!(Upstream::em("http://127.0.0.1:8080").is_some());
    assert!(Upstream::em("http://localhost:8080/").is_some());
    assert!(Upstream::em("http://exemplo.com").is_none());
    assert!(Upstream::em("http://127.0.0.1.exemplo.com").is_none());
    assert!(Upstream::em("ftp://exemplo.com").is_none());
    assert!(Upstream::em("").is_none());
}

#[test]
fn do_processo_le_mtg_forge_upstream() {
    // Só este teste mexe nesta variável neste binário de teste.
    std::env::remove_var(ENV_FORGE_UPSTREAM);
    assert!(Upstream::do_processo().is_some(), "sem a variável vale o oficial");
    std::env::set_var(ENV_FORGE_UPSTREAM, "http://exemplo.com");
    assert!(Upstream::do_processo().is_none(), "variável errada não cai no oficial em silêncio");

    let servidor = Servidor::novo();
    servidor.rota("/api/branches/master", Resposta::status(503, &[]));
    std::env::set_var(ENV_FORGE_UPSTREAM, format!("{}/", servidor.base));
    let upstream = Upstream::do_processo().unwrap();
    std::env::remove_var(ENV_FORGE_UPSTREAM);
    let checagem = upstream.checar(&manifesto_da_base(), None, &mut EstadoGithub::default(), AGORA);
    assert!(matches!(checagem, Checagem::Indisponivel(_)), "{checagem:?}");
    assert!(servidor.pediu("/api/branches/master"), "{:?}", servidor.pedidos());
}

#[test]
fn checagem_devida_a_cada_24_horas_e_fora_do_limite() {
    let mut estado = EstadoGithub::default();
    assert!(estado.checagem_devida(AGORA));
    estado.ultima_checagem = Some(AGORA - HORA);
    assert!(!estado.checagem_devida(AGORA));
    estado.ultima_checagem = Some(AGORA - 24 * HORA);
    assert!(estado.checagem_devida(AGORA));
    estado.limite_ate = Some(AGORA + 1);
    assert!(!estado.checagem_devida(AGORA));
    // Relógio voltou para trás: checa (não fica preso esperando o futuro).
    let estado = EstadoGithub { ultima_checagem: Some(AGORA + 10 * 24 * HORA), ..EstadoGithub::default() };
    assert!(estado.checagem_devida(AGORA));
}
