//! Atualização pelo GitHub Releases, com o plugin falando só com o Rust.
//!
//! A página é servida pelo nosso axum em `http://127.0.0.1:<porta>`, e para o
//! Tauri isso é conteúdo REMOTO. Havia dois caminhos para ela atualizar o app:
//!
//! 1. dar à página as permissões do plugin (`updater:allow-check`,
//!    `updater:allow-download-and-install`, `process:allow-restart`) numa
//!    capability `remote` para `http://127.0.0.1:*`;
//! 2. três comandos nossos, de parâmetros fixos, e uma capability só para eles,
//!    presa à porta exata desta execução.
//!
//! Este arquivo é o caminho 2. O 1 entregaria a qualquer página em qualquer
//! porta do loopback (outro servidor local, um dev server esquecido) a API do
//! plugin com as opções que ela aceita do JavaScript — cabeçalhos, proxy,
//! `target` e `allowDowngrades`, que deixaria um XSS instalar uma versão
//! ANTIGA assinada, com falha conhecida. Aqui a página só pode "procurar",
//! "baixar o que foi achado" e "instalar o que foi baixado"; endpoint, chave
//! pública e regra de versão vêm do `tauri.conf.json`, e a assinatura do pacote
//! é conferida pelo plugin antes de qualquer byte virar instalador.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::Duration;

use serde::Serialize;
use tauri::ipc::{CapabilityBuilder, Channel};
use tauri::{AppHandle, State, Webview};
use tauri_plugin_updater::{Update, UpdaterExt};

/// Rótulo da única janela do app. Casa com o `WebviewWindowBuilder` de `main.rs`.
pub const JANELA: &str = "main";

/// A procura não pode pendurar a tela: rede ruim vira "não deu" em 15 s.
const PRAZO_DA_PROCURA: Duration = Duration::from_secs(15);

/// Prazo do download inteiro. O `timeout` do reqwest conta o corpo também, e o
/// `Update` herda o prazo da procura: com 15 s, um instalador de 100 MB nunca
/// terminaria. 30 min cobre ~0,5 Mbit/s.
const PRAZO_DO_DOWNLOAD: Duration = Duration::from_secs(30 * 60);

/// Sem tamanho anunciado, avisa a página a cada 1 MiB.
const PASSO_SEM_TOTAL: u64 = 1024 * 1024;

/// O que a página recebe de uma procura.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RespostaDaProcura {
    versao_atual: String,
    /// `None`: o servidor respondeu e não há versão mais nova.
    achada: Option<VersaoAchada>,
}

#[derive(Debug, Serialize)]
pub struct VersaoAchada {
    versao: String,
    notas: String,
}

/// Progresso do download, para a barra.
#[derive(Debug, Clone, Serialize)]
pub struct Progresso {
    baixado: u64,
    total: Option<u64>,
}

/// A versão achada e, depois do download, os bytes já conferidos.
#[derive(Default)]
pub struct EstadoDaAtualizacao {
    achada: Mutex<Option<Update>>,
    baixada: Mutex<Option<(Update, Vec<u8>)>>,
    baixando: AtomicBool,
}

/// Tudo o que a página pode chamar: os três comandos da atualização e o
/// `close` da janela, que o "Sair" do menu usa (`menu/exitApp.ts`). Do plugin
/// `window` só o `close`: nada de `destroy`, mover, redimensionar ou abrir.
pub const PERMISSOES_DA_PAGINA: [&str; 4] = [
    "allow-atualizacao-procurar",
    "allow-atualizacao-baixar",
    "allow-atualizacao-instalar",
    "core:window:allow-close",
];

/// A capability da página: a porta exata desta execução, só a janela `main`,
/// só [`PERMISSOES_DA_PAGINA`]. `local(false)` porque nada aqui vem de `tauri://`.
pub fn capacidade_da_pagina(porta: u16) -> CapabilityBuilder {
    PERMISSOES_DA_PAGINA.iter().fold(
        CapabilityBuilder::new("pagina-do-servidor-embutido")
            .remote(origem_da_pagina(porta))
            .local(false)
            .window(JANELA),
        |capacidade, permissao| capacidade.permission(*permissao),
    )
}

/// A origem que o próprio `main.rs` abre na janela. Sem caminho no padrão, o
/// Tauri aceita qualquer caminho, busca e âncora — mas nunca outra porta.
pub fn origem_da_pagina(porta: u16) -> String {
    format!("http://127.0.0.1:{porta}")
}

/// Segunda trava, além da capability: só a janela principal.
fn garantir_janela(webview: &Webview) -> Result<(), String> {
    if webview.label() == JANELA {
        Ok(())
    } else {
        Err("atualização só pela janela principal".into())
    }
}

fn travar<T>(m: &Mutex<T>) -> Result<std::sync::MutexGuard<'_, T>, String> {
    m.lock().map_err(|_| "estado da atualização corrompido; reinicie o app".to_string())
}

/// Procura no endpoint do `tauri.conf.json`. Achando, guarda para o download.
#[tauri::command]
pub async fn atualizacao_procurar(
    app: AppHandle,
    webview: Webview,
    estado: State<'_, EstadoDaAtualizacao>,
) -> Result<RespostaDaProcura, String> {
    garantir_janela(&webview)?;
    let versao_atual = app.package_info().version.to_string();
    let updater = app.updater_builder().timeout(PRAZO_DA_PROCURA).build().map_err(|e| e.to_string())?;
    let achada = updater.check().await.map_err(|e| e.to_string())?;
    let resposta = achada.as_ref().map(|u| VersaoAchada {
        versao: u.version.clone(),
        notas: u.body.clone().unwrap_or_default(),
    });
    *travar(&estado.achada)? = achada;
    Ok(RespostaDaProcura { versao_atual, achada: resposta })
}

/// Baixa a versão achada e confere a assinatura. NÃO instala: instalar fecha
/// o app, e quem decide a hora é a tela (nunca no meio de uma partida).
#[tauri::command]
pub async fn atualizacao_baixar(
    webview: Webview,
    estado: State<'_, EstadoDaAtualizacao>,
    progresso: Channel<Progresso>,
) -> Result<String, String> {
    garantir_janela(&webview)?;
    let mut update = travar(&estado.achada)?.clone().ok_or("procure a atualização antes de baixar")?;
    if estado.baixando.swap(true, Ordering::SeqCst) {
        return Err("a atualização já está baixando".into());
    }
    update.timeout = Some(PRAZO_DO_DOWNLOAD);
    let mut baixado: u64 = 0;
    let mut avisado: Option<u64> = None;
    let resultado = update
        .download(
            |pedaco, total| {
                baixado += pedaco as u64;
                let marca = marca_de_progresso(baixado, total);
                if avisado != Some(marca) {
                    avisado = Some(marca);
                    // Página fechada no meio: o download continua, e só a barra perde.
                    let _ = progresso.send(Progresso { baixado, total });
                }
            },
            || {},
        )
        .await;
    estado.baixando.store(false, Ordering::SeqCst);
    let bytes = resultado.map_err(|e| e.to_string())?;
    let versao = update.version.clone();
    *travar(&estado.baixada)? = Some((update, bytes));
    Ok(versao)
}

/// Roda o instalador baixado. No Windows o plugin abre o NSIS (modo
/// `passive`, do `tauri.conf.json`) e encerra o processo; o instalador reabre
/// o app no fim.
#[tauri::command]
pub fn atualizacao_instalar(
    app: AppHandle,
    webview: Webview,
    estado: State<'_, EstadoDaAtualizacao>,
) -> Result<(), String> {
    garantir_janela(&webview)?;
    let (update, bytes) = travar(&estado.baixada)?.take().ok_or("baixe a atualização antes de instalar")?;
    update.install(bytes).map_err(|e| e.to_string())?;
    // Só chega aqui fora do Windows, onde o plugin não reinicia sozinho.
    app.restart()
}

/// Avisar a cada pedaço de 16 KB seria uma mensagem por pedaço; a barra só
/// precisa saber quando o número que ela mostra muda.
fn marca_de_progresso(baixado: u64, total: Option<u64>) -> u64 {
    match total {
        Some(t) if t > 0 => baixado.saturating_mul(100) / t,
        _ => baixado / PASSO_SEM_TOTAL,
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]
    use super::*;
    // Em tauri-utils 2.11 o tipo virou `url::UrlPattern`; ao subir o Tauri,
    // trocar aqui (o nome antigo fica como alias obsoleto).
    use tauri::utils::acl::RemoteUrlPattern;

    /// O mesmo tipo com que o Tauri confere a `remote.urls` da capability.
    fn casa(padrao: &str, url: &str) -> bool {
        let padrao: RemoteUrlPattern = padrao.parse().unwrap();
        padrao.test(&url.parse().unwrap())
    }

    #[test]
    fn a_capability_vale_so_para_a_porta_desta_execucao() {
        let origem = origem_da_pagina(8787);
        assert!(casa(&origem, "http://127.0.0.1:8787/"));
        assert!(casa(&origem, "http://127.0.0.1:8787/qualquer/rota?x=1#y"));
        assert!(!casa(&origem, "http://127.0.0.1:8788/"), "outra porta do loopback");
        assert!(!casa(&origem, "http://localhost:8787/"), "outro nome para o mesmo lugar");
        assert!(!casa(&origem, "https://127.0.0.1:8787/"), "outro esquema");
        assert!(!casa(&origem, "http://127.0.0.1.evil.com:8787/"));
    }

    /// O "Sair" fecha a janela; o resto do plugin `window` e o plugin do
    /// updater continuam fora do alcance da página.
    #[test]
    fn a_pagina_so_ganha_os_comandos_da_atualizacao_e_o_fechar_da_janela() {
        assert!(PERMISSOES_DA_PAGINA.contains(&"core:window:allow-close"));
        for p in PERMISSOES_DA_PAGINA {
            let permitida = p.starts_with("allow-atualizacao-") || p == "core:window:allow-close";
            assert!(permitida, "permissão a mais para a página: {p}");
            assert!(!p.ends_with(":default"), "conjunto padrão é largo demais: {p}");
        }
    }

    #[test]
    fn progresso_so_muda_quando_o_numero_da_barra_muda() {
        assert_eq!(marca_de_progresso(0, Some(1000)), 0);
        assert_eq!(marca_de_progresso(9, Some(1000)), 0);
        assert_eq!(marca_de_progresso(10, Some(1000)), 1);
        assert_eq!(marca_de_progresso(1000, Some(1000)), 100);
        assert_eq!(marca_de_progresso(5, Some(0)), 0, "total zero não divide");
        assert_eq!(marca_de_progresso(PASSO_SEM_TOTAL * 3 + 1, None), 3);
    }
}
