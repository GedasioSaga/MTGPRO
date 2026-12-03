//! Onde o app instalado acha o banco do Scryfall e o jar da ponte do Forge.
//!
//! Os dois vão como recursos do bundle (`bundle.resources` em
//! `tauri.conf.json`). Nenhuma variável é sobrescrita: quem roda com
//! `MTG_DB_PATH` ou `MTG_FORGE_JAR` definidos continua mandando.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use mtg_server::forge::processo::ENV_JAR;
use tauri::Manager;

/// Destinos dentro da pasta de recursos. Casam com `bundle.resources`.
pub const BANCO_EMBUTIDO: &str = "dados/catalog.db";
pub const JAR_EMBUTIDO: &str = "forge/forge-ponte.jar";

/// Nome da cópia de trabalho do banco, em `%LOCALAPPDATA%\com.mtgpro.desktop`.
const COPIA_DO_BANCO: &str = "catalog.db";

/// Aponta `MTG_FORGE_JAR` para o jar que veio no instalador.
///
/// Sem isto, `mtg-server` procura o jar relativo ao diretório de trabalho
/// (`tools/forge-ponte/target`), que no app instalado não existe, e o lobby
/// mostraria o Forge indisponível numa máquina que tem tudo.
pub fn apontar_jar_do_forge(app: &tauri::AppHandle) {
    if std::env::var_os(ENV_JAR).is_some() {
        return;
    }
    let embutido = app.path().resource_dir().ok().map(|dir| dir.join(JAR_EMBUTIDO));
    match embutido.filter(|p| p.is_file()) {
        Some(jar) => {
            let jar = sem_prefixo_verbatim(&jar);
            tracing::info!(path = %jar.display(), "jar da ponte do Forge embutido");
            std::env::set_var(ENV_JAR, jar);
        }
        None => tracing::info!("sem jar embutido: o Forge procura o jar pelos caminhos do repositório"),
    }
}

/// Tira o prefixo `\\?\` (caminho "verbatim") que o `resource_dir` do Tauri
/// devolve no Windows. O Rust abre esses caminhos, mas o `java -jar` não abre:
/// "An unexpected error occurred while trying to open file \\?\C:\...", e
/// nenhuma mesa do Forge começava no app instalado.
fn sem_prefixo_verbatim(caminho: &Path) -> PathBuf {
    let Some(texto) = caminho.to_str() else {
        return caminho.to_path_buf();
    };
    if let Some(resto) = texto.strip_prefix(r"\\?\UNC\") {
        return PathBuf::from(format!(r"\\{resto}"));
    }
    match texto.strip_prefix(r"\\?\") {
        Some(resto) if resto.as_bytes().get(1) == Some(&b':') => PathBuf::from(resto),
        _ => caminho.to_path_buf(),
    }
}

/// O banco embutido, se houver, vira uma CÓPIA DE TRABALHO na pasta local do
/// app, e é ela que o servidor abre.
///
/// Por que copiar em vez de abrir o arquivo da pasta de instalação: o banco
/// está em modo WAL e o servidor escreve nele ao subir (semeia as cartas
/// curadas). O updater encerra o app com `process::exit`, sem fechar o
/// SQLite, então o `-wal` pode ficar com páginas. Se o instalador da versão
/// nova trocasse o `.db` e deixasse aquele `-wal` ao lado, o SQLite aplicaria
/// páginas velhas em cima do banco novo. A cópia é refeita (e o `-wal`/`-shm`
/// dela apagados) quando o banco embutido muda; a pasta de instalação nunca é
/// escrita.
pub fn banco_embutido(app: &tauri::AppHandle) -> Option<PathBuf> {
    let modelo = app.path().resource_dir().ok()?.join(BANCO_EMBUTIDO);
    if !modelo.is_file() {
        return None;
    }
    let versao = app.package_info().version.to_string();
    let destino = match app.path().app_local_data_dir() {
        Ok(dir) => dir.join(COPIA_DO_BANCO),
        Err(err) => {
            tracing::warn!(%err, "sem pasta local do app: usando o banco embutido direto");
            return Some(modelo);
        }
    };
    match preparar_copia(&modelo, &destino, &versao) {
        Ok(()) => Some(destino),
        Err(err) => {
            tracing::warn!(%err, path = %destino.display(), "cópia do banco falhou: usando o banco embutido direto");
            Some(modelo)
        }
    }
}

/// Copia `modelo` para `destino` quando a marca guardada ao lado não bate com
/// a deste modelo (versão do app, tamanho e data). Mesma marca: nada a fazer.
pub fn preparar_copia(modelo: &Path, destino: &Path, versao: &str) -> io::Result<()> {
    let marca = marca_do_modelo(modelo, versao)?;
    let arquivo_da_marca = com_sufixo(destino, ".origem");
    if destino.is_file() && fs::read_to_string(&arquivo_da_marca).ok().as_deref() == Some(marca.as_str()) {
        return Ok(());
    }
    if let Some(pasta) = destino.parent() {
        fs::create_dir_all(pasta)?;
    }
    tracing::info!(de = %modelo.display(), para = %destino.display(), "copiando o banco embutido");
    let temporario = com_sufixo(destino, ".copiando");
    fs::copy(modelo, &temporario)?;
    // O WAL e o índice compartilhado são do banco ANTERIOR: precisam sair
    // antes de o novo tomar o lugar.
    for sufixo in ["-wal", "-shm"] {
        apagar_se_existe(&com_sufixo(destino, sufixo))?;
    }
    fs::rename(&temporario, destino)?;
    fs::write(&arquivo_da_marca, marca)
}

fn marca_do_modelo(modelo: &Path, versao: &str) -> io::Result<String> {
    let meta = fs::metadata(modelo)?;
    let data = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_secs());
    Ok(format!("{versao}|{}|{data}", meta.len()))
}

fn com_sufixo(caminho: &Path, sufixo: &str) -> PathBuf {
    let mut nome = caminho.as_os_str().to_owned();
    nome.push(sufixo);
    PathBuf::from(nome)
}

fn apagar_se_existe(caminho: &Path) -> io::Result<()> {
    match fs::remove_file(caminho) {
        Err(err) if err.kind() != io::ErrorKind::NotFound => Err(err),
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]
    use super::*;

    struct Temp(PathBuf);
    impl Temp {
        fn nova(nome: &str) -> Temp {
            let dir = std::env::temp_dir().join(format!("mtgpro-desktop-{nome}-{}", std::process::id()));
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

    #[test]
    fn copia_uma_vez_e_refaz_quando_a_versao_muda_apagando_o_wal_velho() {
        let t = Temp::nova("banco");
        let modelo = t.0.join("recursos").join("catalog.db");
        fs::create_dir_all(modelo.parent().unwrap()).unwrap();
        fs::write(&modelo, b"banco v1").unwrap();
        let destino = t.0.join("local").join("catalog.db");

        preparar_copia(&modelo, &destino, "0.2.0").unwrap();
        assert_eq!(fs::read(&destino).unwrap(), b"banco v1");

        // Mesma versão e mesmo modelo: a cópia de trabalho (já escrita pelo
        // servidor) fica como está.
        fs::write(&destino, b"banco v1 + escrita do servidor").unwrap();
        fs::write(com_sufixo(&destino, "-wal"), b"paginas").unwrap();
        preparar_copia(&modelo, &destino, "0.2.0").unwrap();
        assert_eq!(fs::read(&destino).unwrap(), b"banco v1 + escrita do servidor");
        assert!(com_sufixo(&destino, "-wal").is_file(), "WAL do próprio banco fica");

        // Versão nova: copia de novo, e o WAL do banco anterior some.
        fs::write(com_sufixo(&destino, "-shm"), b"indice").unwrap();
        preparar_copia(&modelo, &destino, "0.3.0").unwrap();
        assert_eq!(fs::read(&destino).unwrap(), b"banco v1");
        assert!(!com_sufixo(&destino, "-wal").exists());
        assert!(!com_sufixo(&destino, "-shm").exists());
        assert!(!com_sufixo(&destino, ".copiando").exists());
    }

    #[test]
    fn caminho_verbatim_vira_caminho_que_o_java_abre() {
        let casos = [
            (r"\\?\C:\Users\x\AppData\Local\mtgpro\forge\forge-ponte.jar", r"C:\Users\x\AppData\Local\mtgpro\forge\forge-ponte.jar"),
            (r"\\?\UNC\servidor\pasta\forge-ponte.jar", r"\\servidor\pasta\forge-ponte.jar"),
            (r"C:\Dev\forge-ponte.jar", r"C:\Dev\forge-ponte.jar"),
            (r"\\?\Volume{abc}\forge-ponte.jar", r"\\?\Volume{abc}\forge-ponte.jar"),
        ];
        for (entrada, esperado) in casos {
            assert_eq!(sem_prefixo_verbatim(Path::new(entrada)), PathBuf::from(esperado), "entrada {entrada}");
        }
    }

    #[test]
    fn modelo_que_nao_existe_e_erro_e_nao_cria_nada() {
        let t = Temp::nova("sem-modelo");
        let destino = t.0.join("local").join("catalog.db");
        assert!(preparar_copia(&t.0.join("nao-existe.db"), &destino, "0.2.0").is_err());
        assert!(!destino.exists());
    }
}
