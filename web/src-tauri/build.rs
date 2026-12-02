/// Comandos do app que a página pode chamar. Declará-los aqui faz o
/// `tauri-build` gerar as permissões `allow-<comando>`, que a capability da
/// página (`atualizacao::capacidade_da_pagina`) concede uma a uma. Sem esta
/// lista, comando nenhum é alcançável pela página, que é remota para o Tauri
/// (`http://127.0.0.1:<porta>`).
const COMANDOS_DA_PAGINA: &[&str] =
    &["atualizacao_procurar", "atualizacao_baixar", "atualizacao_instalar"];

fn main() {
    let manifesto = tauri_build::AppManifest::new().commands(COMANDOS_DA_PAGINA);
    if let Err(err) = tauri_build::try_build(tauri_build::Attributes::new().app_manifest(manifesto)) {
        // Build script: falhar alto é o único jeito de o erro aparecer.
        panic!("tauri-build falhou: {err:#}");
    }
}
