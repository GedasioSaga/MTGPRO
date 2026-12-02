//! Leitura dos baralhos que o usuário tem no Forge de mesa, para
//! `GET /api/forge/decks` (o botão de importar da tela de baralhos).
//!
//! A pasta é FIXA: `%APPDATA%/Forge/decks` no Windows, `~/.forge/decks` fora
//! dele, e só a variável de ambiente do servidor [`ENV_PASTA`] a troca (teste,
//! ou Forge instalado fora do padrão). A rota não tem parâmetro, então não há
//! caminho vindo do cliente para sanear. O que é tratado como hostil é o
//! CONTEÚDO da pasta: link ou junção apontando para fora dela, arquivo
//! gigante, milhares de arquivos, nome e texto fora de UTF-8.
//!
//! Tudo aqui é síncrono e sem estado; o handler roda em `spawn_blocking`.

use std::ffi::OsString;
use std::fs::{self, File};
use std::io::{ErrorKind, Read};
use std::path::{Path, PathBuf};

use crate::protocol::{ForgeDeckArquivo, ForgeDeckIgnorado, ForgeDecksResponse};

/// Sobrepõe a pasta de decks. Variável do SERVIDOR, nunca do pedido.
pub const ENV_PASTA: &str = "MTG_FORGE_DECKS";

/// Teto por arquivo (1 MiB). Um `.dck` de Commander tem uns poucos KB; o teto
/// existe para um arquivo errado (ou plantado) não virar resposta gigante.
pub const LIMITE_BYTES: u64 = 1024 * 1024;

/// Teto de arquivos lidos por pedido. Passou disso, lê os primeiros na mesma
/// ordem da resposta e avisa quantos havia.
pub const LIMITE_ARQUIVOS: usize = 500;

const EXTENSAO: &str = "dck";

const MOTIVO_FORA: &str = "aponta para fora da pasta de decks do Forge (link ou junção)";

/// Resolve a pasta pelo ambiente dado e lê. O handler passa
/// `std::env::var_os`; os testes passam um ambiente montado à mão.
pub fn ler_decks_do_forge(env: impl Fn(&str) -> Option<OsString>) -> ForgeDecksResponse {
    match resolver_pasta(&env) {
        Ok(pasta) => ler_decks(&pasta),
        Err(motivo) => ForgeDecksResponse {
            pasta: String::new(),
            decks: Vec::new(),
            aviso: Some(format!("Pasta de decks do Forge não encontrada: {motivo}")),
            ignorados: Vec::new(),
        },
    }
}

/// Onde o Forge de mesa guarda os decks. `Err` só quando nem a variável base
/// do sistema existe: aí não há caminho nenhum para mostrar.
pub fn resolver_pasta(env: &impl Fn(&str) -> Option<OsString>) -> Result<PathBuf, String> {
    if let Some(pasta) = nao_vazio(env(ENV_PASTA)) {
        return Ok(PathBuf::from(pasta));
    }
    if cfg!(windows) {
        nao_vazio(env("APPDATA"))
            .map(|base| PathBuf::from(base).join("Forge").join("decks"))
            .ok_or_else(|| format!("variável APPDATA não definida (defina {ENV_PASTA})"))
    } else {
        nao_vazio(env("HOME"))
            .map(|casa| PathBuf::from(casa).join(".forge").join("decks"))
            .ok_or_else(|| format!("variável HOME não definida (defina {ENV_PASTA})"))
    }
}

/// Lê os `.dck` da pasta e das subpastas DIRETAS dela. Nunca falha: pasta
/// ausente ou ilegível vira `aviso`, arquivo ilegível vira `ignorados`.
pub fn ler_decks(pasta: &Path) -> ForgeDecksResponse {
    let absoluta = std::path::absolute(pasta).unwrap_or_else(|_| pasta.to_path_buf());
    let mut resposta = ForgeDecksResponse {
        pasta: absoluta.display().to_string(),
        decks: Vec::new(),
        aviso: None,
        ignorados: Vec::new(),
    };

    // Forma canônica (links resolvidos): é contra ela que cada subpasta e cada
    // arquivo é conferido depois de também ter os links resolvidos.
    let raiz = match fs::canonicalize(&absoluta) {
        Ok(raiz) if raiz.is_dir() => raiz,
        Ok(_) => {
            resposta.aviso = Some(format!("Pasta de decks do Forge não encontrada: {}", resposta.pasta));
            return resposta;
        }
        Err(err) if err.kind() == ErrorKind::NotFound => {
            resposta.aviso = Some(format!("Pasta de decks do Forge não encontrada: {}", resposta.pasta));
            return resposta;
        }
        Err(err) => {
            resposta.aviso = Some(aviso_ilegivel(&resposta.pasta, &err));
            return resposta;
        }
    };

    let mut candidatos = match listar(&raiz, &mut resposta.ignorados) {
        Ok(candidatos) => candidatos,
        Err(err) => {
            resposta.aviso = Some(aviso_ilegivel(&resposta.pasta, &err));
            return resposta;
        }
    };
    candidatos.sort_by(|a, b| a.grupo.cmp(&b.grupo).then_with(|| a.arquivo.cmp(&b.arquivo)));
    if candidatos.len() > LIMITE_ARQUIVOS {
        resposta.aviso = Some(format!(
            "{} arquivos .dck na pasta; só os {LIMITE_ARQUIVOS} primeiros (por grupo e nome) foram lidos",
            candidatos.len()
        ));
        candidatos.truncate(LIMITE_ARQUIVOS);
    }

    for candidato in candidatos {
        match ler_arquivo(&raiz, &candidato.caminho) {
            Ok(texto) => resposta.decks.push(ForgeDeckArquivo {
                arquivo: candidato.arquivo,
                grupo: candidato.grupo,
                texto,
            }),
            Err(motivo) => resposta.ignorados.push(ForgeDeckIgnorado {
                arquivo: rotulo(&candidato.grupo, &candidato.arquivo),
                motivo,
            }),
        }
    }
    resposta.ignorados.sort_by(|a, b| a.arquivo.cmp(&b.arquivo));
    resposta
}

/// Um `.dck` achado na listagem e ainda não lido.
struct Candidato {
    grupo: String,
    arquivo: String,
    caminho: PathBuf,
}

/// Os `.dck` soltos na raiz e os das subpastas diretas. `Err` só quando a
/// própria raiz não lista.
fn listar(raiz: &Path, ignorados: &mut Vec<ForgeDeckIgnorado>) -> std::io::Result<Vec<Candidato>> {
    let mut candidatos = Vec::new();
    for entrada in fs::read_dir(raiz)? {
        let entrada = match entrada {
            Ok(entrada) => entrada,
            Err(err) => {
                ignorados.push(ignorado("(entrada ilegível)", format!("falha ao listar a pasta: {err}")));
                continue;
            }
        };
        let nome = entrada.file_name().to_string_lossy().into_owned();
        let caminho = entrada.path();
        // `fs::metadata` SEGUE o link: quem decide se é grupo ou deck é o
        // alvo. Se o alvo fica dentro da raiz é conferido depois, já canônico.
        match fs::metadata(&caminho) {
            Ok(meta) if meta.is_dir() => listar_grupo(raiz, nome, &caminho, &mut candidatos, ignorados),
            Ok(meta) if meta.is_file() && e_dck(&caminho) => {
                candidatos.push(Candidato { grupo: String::new(), arquivo: nome, caminho });
            }
            Ok(_) => {}
            Err(err) if e_dck(&caminho) => ignorados.push(ignorado(nome, format!("falha ao ler: {err}"))),
            Err(_) => {}
        }
    }
    Ok(candidatos)
}

/// Os `.dck` de uma subpasta direta. Subpasta dentro dela (segundo nível) não
/// entra: o Forge não grava deck ali, e descer mais abriria a porta para
/// árvore funda ou ciclo de links.
fn listar_grupo(
    raiz: &Path,
    grupo: String,
    caminho: &Path,
    candidatos: &mut Vec<Candidato>,
    ignorados: &mut Vec<ForgeDeckIgnorado>,
) {
    let real = match fs::canonicalize(caminho) {
        Ok(real) if dentro_da_raiz(raiz, &real) => real,
        Ok(_) => {
            ignorados.push(ignorado(format!("{grupo}/"), MOTIVO_FORA.to_string()));
            return;
        }
        Err(err) => {
            ignorados.push(ignorado(format!("{grupo}/"), format!("falha ao resolver a subpasta: {err}")));
            return;
        }
    };
    // Lista o caminho JÁ conferido, e não o original: se o link fosse trocado
    // entre a conferência e a listagem, o original poderia apontar para fora.
    let entradas = match fs::read_dir(&real) {
        Ok(entradas) => entradas,
        Err(err) => {
            ignorados.push(ignorado(format!("{grupo}/"), format!("falha ao listar a subpasta: {err}")));
            return;
        }
    };
    for entrada in entradas {
        let entrada = match entrada {
            Ok(entrada) => entrada,
            Err(err) => {
                ignorados.push(ignorado(format!("{grupo}/"), format!("falha ao listar a subpasta: {err}")));
                continue;
            }
        };
        let caminho = entrada.path();
        if !e_dck(&caminho) {
            continue;
        }
        let arquivo = entrada.file_name().to_string_lossy().into_owned();
        match fs::metadata(&caminho) {
            // Cada deck carrega o próprio `grupo` na resposta: a cópia é do
            // formato de saída, não contorno de empréstimo.
            Ok(meta) if meta.is_file() => {
                candidatos.push(Candidato { grupo: grupo.clone(), arquivo, caminho });
            }
            // Pasta chamada `x.dck`: segundo nível, não entra.
            Ok(_) => {}
            Err(err) => ignorados.push(ignorado(rotulo(&grupo, &arquivo), format!("falha ao ler: {err}"))),
        }
    }
}

/// Lê um `.dck` já listado: resolve links de novo, confere que continua dentro
/// da raiz e respeita [`LIMITE_BYTES`]. `Err` traz o motivo pronto para a tela.
fn ler_arquivo(raiz: &Path, caminho: &Path) -> Result<String, String> {
    let real = fs::canonicalize(caminho).map_err(|err| format!("falha ao resolver o caminho: {err}"))?;
    if !dentro_da_raiz(raiz, &real) {
        return Err(MOTIVO_FORA.to_string());
    }
    let arquivo = File::open(&real).map_err(|err| format!("falha ao abrir: {err}"))?;
    let meta = arquivo.metadata().map_err(|err| format!("falha ao ler: {err}"))?;
    if !meta.is_file() {
        return Err("não é um arquivo comum".to_string());
    }
    if meta.len() > LIMITE_BYTES {
        return Err(motivo_grande(meta.len()));
    }
    let mut bytes = Vec::new();
    // `take` segura o teto mesmo se o arquivo crescer entre o `metadata` e a
    // leitura: lê no máximo um byte além, o bastante para saber que passou.
    arquivo
        .take(LIMITE_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|err| format!("falha ao ler: {err}"))?;
    // `usize` que não cabe em `u64` não existe nas plataformas suportadas; se
    // existisse, seria maior que o teto de qualquer jeito.
    let lidos = u64::try_from(bytes.len()).unwrap_or(u64::MAX);
    if lidos > LIMITE_BYTES {
        return Err(motivo_grande(lidos));
    }
    let texto = String::from_utf8_lossy(&bytes);
    // O BOM do Bloco de Notas quebraria quem procura `[metadata]` na linha 1.
    Ok(texto.strip_prefix('\u{feff}').unwrap_or(&texto).to_string())
}

/// `true` para caminho canônico estritamente DENTRO da raiz canônica. A
/// própria raiz não conta: um link de subpasta para ela listaria a raiz de
/// novo como se fosse um grupo.
fn dentro_da_raiz(raiz: &Path, real: &Path) -> bool {
    real != raiz && real.starts_with(raiz)
}

fn e_dck(caminho: &Path) -> bool {
    caminho.extension().is_some_and(|ext| ext.eq_ignore_ascii_case(EXTENSAO))
}

fn rotulo(grupo: &str, arquivo: &str) -> String {
    if grupo.is_empty() {
        arquivo.to_string()
    } else {
        format!("{grupo}/{arquivo}")
    }
}

fn ignorado(arquivo: impl Into<String>, motivo: String) -> ForgeDeckIgnorado {
    ForgeDeckIgnorado { arquivo: arquivo.into(), motivo }
}

fn motivo_grande(tamanho: u64) -> String {
    format!("maior que o limite de 1 MB ({tamanho} bytes)")
}

fn aviso_ilegivel(pasta: &str, err: &std::io::Error) -> String {
    format!("Não foi possível ler a pasta de decks do Forge: {pasta} ({err})")
}

fn nao_vazio(valor: Option<OsString>) -> Option<OsString> {
    valor.filter(|v| !v.is_empty())
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]
    use super::*;

    /// Pasta temporária própria do teste, apagada no fim.
    struct Temp(PathBuf);
    impl Temp {
        fn nova(nome: &str) -> Temp {
            let dir = std::env::temp_dir().join(format!("mtgpro-decks-forge-{nome}-{}", std::process::id()));
            let _ = fs::remove_dir_all(&dir);
            fs::create_dir_all(&dir).unwrap();
            Temp(dir)
        }
        fn arquivo(&self, relativo: &str, conteudo: &[u8]) -> PathBuf {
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

    fn chaves(resposta: &ForgeDecksResponse) -> Vec<(String, String)> {
        resposta.decks.iter().map(|d| (d.grupo.clone(), d.arquivo.clone())).collect()
    }

    fn par(grupo: &str, arquivo: &str) -> (String, String) {
        (grupo.to_string(), arquivo.to_string())
    }

    const KRENKO: &str = "[metadata]\nName=Krenko\n[Commander]\n1 Krenko, Mob Boss|DDT\n[Main]\n99 Mountain\n";

    #[test]
    fn le_soltos_e_subpastas_em_ordem_de_grupo_e_nome() {
        let t = Temp::nova("ordem");
        t.arquivo("constructed/Burn.dck", b"[Main]\n4 Lightning Bolt\n");
        t.arquivo("commander/Krenko.dck", KRENKO.as_bytes());
        t.arquivo("commander/Atraxa.dck", b"[Main]\n1 Forest\n");
        t.arquivo("Solto.dck", b"[Main]\n60 Island\n");
        fs::create_dir_all(t.0.join("vazia")).unwrap();

        let r = ler_decks(&t.0);

        assert_eq!(
            chaves(&r),
            vec![par("", "Solto.dck"), par("commander", "Atraxa.dck"), par("commander", "Krenko.dck"), par("constructed", "Burn.dck")]
        );
        let krenko = r.decks.iter().find(|d| d.arquivo == "Krenko.dck").unwrap();
        assert_eq!(krenko.texto, KRENKO);
        assert_eq!(r.pasta, std::path::absolute(&t.0).unwrap().display().to_string());
        assert_eq!(r.aviso, None);
        assert!(r.ignorados.is_empty(), "{:?}", r.ignorados);
    }

    #[test]
    fn so_extensao_dck_entra_sem_diferenciar_caixa() {
        let t = Temp::nova("extensao");
        t.arquivo("commander/Bom.dck", b"x");
        t.arquivo("commander/Grito.DCK", b"y");
        t.arquivo("commander/notas.txt", b"z");
        t.arquivo("commander/Velho.dck.bak", b"z");
        t.arquivo("commander/semextensao", b"z");
        t.arquivo("commander/.dck", b"z");
        t.arquivo("leia.md", b"z");

        let r = ler_decks(&t.0);

        assert_eq!(chaves(&r), vec![par("commander", "Bom.dck"), par("commander", "Grito.DCK")]);
        assert!(r.ignorados.is_empty(), "extensão errada é pulada, não ignorada: {:?}", r.ignorados);
    }

    #[test]
    fn subpasta_de_segundo_nivel_nao_entra() {
        let t = Temp::nova("nivel");
        t.arquivo("commander/Raso.dck", b"x");
        t.arquivo("commander/arquivo-morto/Fundo.dck", b"x");
        t.arquivo("commander/arquivo-morto/mais/Fundissimo.dck", b"x");
        // Pasta com nome de deck no segundo nível também não entra.
        fs::create_dir_all(t.0.join("commander").join("Pasta.dck")).unwrap();

        let r = ler_decks(&t.0);

        assert_eq!(chaves(&r), vec![par("commander", "Raso.dck")]);
        assert!(r.ignorados.is_empty(), "{:?}", r.ignorados);
    }

    #[test]
    fn arquivo_acima_de_1_mb_vai_para_ignorados_e_o_do_limite_exato_entra() {
        let t = Temp::nova("tamanho");
        let limite = usize::try_from(LIMITE_BYTES).unwrap();
        t.arquivo("commander/Exato.dck", &vec![b'a'; limite]);
        t.arquivo("commander/Grande.dck", &vec![b'a'; limite + 1]);
        t.arquivo("Normal.dck", b"[Main]\n1 Plains\n");

        let r = ler_decks(&t.0);

        assert_eq!(chaves(&r), vec![par("", "Normal.dck"), par("commander", "Exato.dck")]);
        assert_eq!(r.decks[1].texto.len(), limite);
        assert_eq!(r.ignorados.len(), 1, "{:?}", r.ignorados);
        assert_eq!(r.ignorados[0].arquivo, "commander/Grande.dck");
        assert!(r.ignorados[0].motivo.contains("1 MB"), "{}", r.ignorados[0].motivo);
        assert!(r.ignorados[0].motivo.contains(&(limite + 1).to_string()), "{}", r.ignorados[0].motivo);
    }

    #[test]
    fn pasta_inexistente_responde_lista_vazia_com_aviso() {
        let t = Temp::nova("inexistente");
        let pasta = t.0.join("nao-existe");

        let r = ler_decks(&pasta);

        assert!(r.decks.is_empty());
        assert!(r.ignorados.is_empty());
        let esperado = std::path::absolute(&pasta).unwrap().display().to_string();
        assert_eq!(r.pasta, esperado);
        assert_eq!(r.aviso, Some(format!("Pasta de decks do Forge não encontrada: {esperado}")));
    }

    #[test]
    fn caminho_que_e_arquivo_e_nao_pasta_responde_aviso() {
        let t = Temp::nova("earquivo");
        let arquivo = t.arquivo("decks", b"nao sou pasta");

        let r = ler_decks(&arquivo);

        assert!(r.decks.is_empty());
        assert!(r.aviso.unwrap().starts_with("Pasta de decks do Forge não encontrada: "));
    }

    #[test]
    fn pasta_vazia_responde_lista_vazia_sem_aviso() {
        let t = Temp::nova("vazia");

        let r = ler_decks(&t.0);

        assert!(r.decks.is_empty());
        assert_eq!(r.aviso, None);
        assert!(r.ignorados.is_empty());
    }

    #[test]
    fn texto_fora_de_utf8_vira_lossy_e_o_bom_sai() {
        let t = Temp::nova("utf8");
        // "Jötun" em Latin-1: 0xF6 sozinho não é UTF-8 válido.
        t.arquivo("Latin1.dck", b"[Main]\n1 J\xf6tun\n");
        t.arquivo("Bom.dck", b"\xef\xbb\xbf[metadata]\nName=Com BOM\n");

        let r = ler_decks(&t.0);

        let latin = r.decks.iter().find(|d| d.arquivo == "Latin1.dck").unwrap();
        assert_eq!(latin.texto, "[Main]\n1 J\u{fffd}tun\n");
        let bom = r.decks.iter().find(|d| d.arquivo == "Bom.dck").unwrap();
        assert_eq!(bom.texto, "[metadata]\nName=Com BOM\n");
    }

    #[test]
    fn acima_de_500_arquivos_le_so_os_primeiros_com_aviso() {
        let t = Temp::nova("muitos");
        for i in 0..=LIMITE_ARQUIVOS {
            t.arquivo(&format!("constructed/d{i:04}.dck"), b"x");
        }

        let r = ler_decks(&t.0);

        assert_eq!(r.decks.len(), LIMITE_ARQUIVOS);
        assert_eq!(r.decks.first().unwrap().arquivo, "d0000.dck");
        assert_eq!(r.decks.last().unwrap().arquivo, format!("d{:04}.dck", LIMITE_ARQUIVOS - 1));
        let aviso = r.aviso.unwrap();
        assert!(aviso.contains(&(LIMITE_ARQUIVOS + 1).to_string()), "{aviso}");
        assert!(aviso.contains(&LIMITE_ARQUIVOS.to_string()), "{aviso}");
    }

    /// Junção no Windows (não exige privilégio, ao contrário de symlink),
    /// symlink no resto.
    #[cfg(windows)]
    fn link_de_pasta(alvo: &Path, link: &Path) -> bool {
        std::process::Command::new("cmd")
            .arg("/C")
            .arg("mklink")
            .arg("/J")
            .arg(link)
            .arg(alvo)
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .is_ok_and(|s| s.success())
    }

    #[cfg(unix)]
    fn link_de_pasta(alvo: &Path, link: &Path) -> bool {
        std::os::unix::fs::symlink(alvo, link).is_ok()
    }

    /// Symlink de arquivo. No Windows exige modo de desenvolvedor ou admin:
    /// `false` quando a máquina não deixa.
    #[cfg(windows)]
    fn link_de_arquivo(alvo: &Path, link: &Path) -> bool {
        std::os::windows::fs::symlink_file(alvo, link).is_ok()
    }

    #[cfg(unix)]
    fn link_de_arquivo(alvo: &Path, link: &Path) -> bool {
        std::os::unix::fs::symlink(alvo, link).is_ok()
    }

    #[test]
    fn link_para_fora_da_pasta_nao_e_seguido_e_para_dentro_e() {
        let fora = Temp::nova("link-fora");
        let segredo = fora.arquivo("Segredo.dck", b"nao pode vazar");
        let t = Temp::nova("link-raiz");
        t.arquivo("commander/Krenko.dck", KRENKO.as_bytes());

        assert!(link_de_pasta(&fora.0, &t.0.join("vazado")), "não criou o link de pasta para fora");
        assert!(link_de_pasta(&t.0.join("commander"), &t.0.join("atalho")), "não criou o link de pasta para dentro");
        let com_link_de_arquivo = link_de_arquivo(&segredo, &t.0.join("commander").join("Furo.dck"));
        if !com_link_de_arquivo {
            eprintln!("symlink de arquivo sem permissão nesta máquina: só a junção de pasta foi exercitada");
        }

        let r = ler_decks(&t.0);

        assert!(r.decks.iter().all(|d| !d.texto.contains("nao pode vazar")), "vazou: {:?}", r.decks);
        assert!(r.decks.iter().all(|d| d.grupo != "vazado"), "{:?}", r.decks);
        assert!(r.ignorados.contains(&ForgeDeckIgnorado { arquivo: "vazado/".into(), motivo: MOTIVO_FORA.into() }), "{:?}", r.ignorados);
        // Link que fica dentro da pasta é seguido normalmente.
        assert!(r.decks.iter().any(|d| d.grupo == "atalho" && d.arquivo == "Krenko.dck"), "{:?}", r.decks);
        if com_link_de_arquivo {
            assert!(r.ignorados.iter().any(|i| i.arquivo == "commander/Furo.dck" && i.motivo == MOTIVO_FORA), "{:?}", r.ignorados);
            assert!(r.ignorados.iter().any(|i| i.arquivo == "atalho/Furo.dck" && i.motivo == MOTIVO_FORA), "{:?}", r.ignorados);
        }
    }

    fn env_de(pares: &[(&str, &str)]) -> impl Fn(&str) -> Option<OsString> {
        let pares: Vec<(String, OsString)> = pares.iter().map(|(k, v)| (k.to_string(), OsString::from(v))).collect();
        move |chave| pares.iter().find(|(k, _)| k == chave).map(|(_, v)| v.clone())
    }

    #[test]
    fn variavel_do_servidor_sobrepoe_a_pasta_padrao() {
        let env = env_de(&[(ENV_PASTA, "/outra/pasta"), ("APPDATA", "/appdata"), ("HOME", "/casa")]);
        assert_eq!(resolver_pasta(&env).unwrap(), PathBuf::from("/outra/pasta"));
    }

    #[test]
    fn variavel_do_servidor_vazia_cai_no_padrao_do_sistema() {
        let env = env_de(&[(ENV_PASTA, ""), ("APPDATA", "/appdata"), ("HOME", "/casa")]);
        let esperado = if cfg!(windows) {
            PathBuf::from("/appdata").join("Forge").join("decks")
        } else {
            PathBuf::from("/casa").join(".forge").join("decks")
        };
        assert_eq!(resolver_pasta(&env).unwrap(), esperado);
    }

    #[test]
    fn sem_variavel_nenhuma_responde_aviso_e_pasta_vazia() {
        let r = ler_decks_do_forge(env_de(&[]));

        assert_eq!(r.pasta, "");
        assert!(r.decks.is_empty());
        let aviso = r.aviso.unwrap();
        assert!(aviso.starts_with("Pasta de decks do Forge não encontrada: variável "), "{aviso}");
        assert!(aviso.contains(ENV_PASTA), "{aviso}");
    }

    #[test]
    fn ler_decks_do_forge_usa_a_pasta_da_variavel() {
        let t = Temp::nova("env");
        t.arquivo("commander/Krenko.dck", KRENKO.as_bytes());
        let pasta = t.0.to_str().unwrap().to_string();

        let r = ler_decks_do_forge(env_de(&[(ENV_PASTA, &pasta)]));

        assert_eq!(chaves(&r), vec![par("commander", "Krenko.dck")]);
    }

    #[test]
    fn json_segue_o_contrato_e_omite_aviso_e_ignorados_vazios() {
        let t = Temp::nova("json");
        t.arquivo("commander/Krenko.dck", KRENKO.as_bytes());

        let valor = serde_json::to_value(ler_decks(&t.0)).unwrap();

        let objeto = valor.as_object().unwrap();
        let mut campos: Vec<&str> = objeto.keys().map(String::as_str).collect();
        campos.sort_unstable();
        assert_eq!(campos, vec!["decks", "pasta"]);
        assert_eq!(
            valor["decks"],
            serde_json::json!([{ "arquivo": "Krenko.dck", "grupo": "commander", "texto": KRENKO }])
        );

        let grande = usize::try_from(LIMITE_BYTES).unwrap() + 1;
        t.arquivo("Grande.dck", &vec![b'a'; grande]);
        let com_ignorado = serde_json::to_value(ler_decks(&t.0.join("nao-existe"))).unwrap();
        assert!(com_ignorado["aviso"].is_string());
        assert_eq!(com_ignorado["decks"], serde_json::json!([]));
        let com_ignorado = serde_json::to_value(ler_decks(&t.0)).unwrap();
        assert_eq!(com_ignorado["ignorados"][0]["arquivo"], "Grande.dck");
        assert!(com_ignorado["ignorados"][0]["motivo"].is_string());
    }
}
