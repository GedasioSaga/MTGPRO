//! Onde o app instalado acha o banco do Scryfall, o jar da ponte do Forge, o
//! Java 17 e a base de cartas do Forge.
//!
//! Todos vão como recursos do bundle (`bundle.resources` em
//! `tauri.conf.json`). Nenhuma variável é sobrescrita: quem roda com
//! `MTG_DB_PATH`, `MTG_FORGE_JAR`, `MTG_JAVA_PACOTE` ou `MTG_FORGE_BASE_RES`
//! definidos continua mandando (e `MTG_JAVA` ganha do Java do pacote).

use std::ffi::OsString;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use mtg_server::atualiza_cartas::ambiente::{PastasForge, ENV_FORGE_BASE_RES};
use mtg_server::atualiza_cartas::estado::ambiente_da_sessao;
use mtg_server::atualiza_cartas::scryfall::{reaplicar_extras, ExtrasReaplicados};
use mtg_server::forge::processo::{ENV_ASSETS, ENV_JAR, ENV_JAVA_PACOTE};
use tauri::Manager;

/// Destinos dentro da pasta de recursos. Casam com `bundle.resources`.
pub const BANCO_EMBUTIDO: &str = "dados/catalog.db";
pub const JAR_EMBUTIDO: &str = "forge/forge-ponte.jar";
pub const JAVA_EMBUTIDO: &str = if cfg!(windows) { "jre/bin/java.exe" } else { "jre/bin/java" };
pub const RES_BASE_EMBUTIDA: &str = "forge/res-base";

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

/// Aponta o Java 17 e a base de cartas do Forge que vieram no instalador
/// (`MTG_JAVA_PACOTE` e `MTG_FORGE_BASE_RES`), no mesmo molde do jar.
///
/// Sem isto, uma máquina sem JDK 17 instalado veria o Forge indisponível, e
/// a ponte dependeria do clone do Forge que só existe no PC de quem programa.
pub fn apontar_forge_embutido(app: &tauri::AppHandle) {
    let recursos = match app.path().resource_dir() {
        Ok(dir) => dir,
        Err(err) => {
            tracing::warn!(%err, "sem pasta de recursos: o Forge procura Java e cartas pela máquina");
            return;
        }
    };
    for (chave, caminho) in forge_embutido(&recursos, |chave| std::env::var_os(chave)) {
        tracing::info!(chave, path = %caminho.display(), "recurso do Forge embutido");
        std::env::set_var(chave, caminho);
    }
}

/// As variáveis do Forge embutido: só o que existe no pacote e que ninguém
/// definiu antes. `env` é injetável para teste.
fn forge_embutido(recursos: &Path, env: impl Fn(&str) -> Option<OsString>) -> Vec<(&'static str, PathBuf)> {
    let java = recursos.join(JAVA_EMBUTIDO);
    let base = recursos.join(RES_BASE_EMBUTIDA);
    [(ENV_JAVA_PACOTE, java.is_file().then_some(java)), (ENV_FORGE_BASE_RES, base.is_dir().then_some(base))]
        .into_iter()
        .filter(|(chave, _)| env(chave).is_none())
        .filter_map(|(chave, caminho)| caminho.map(|c| (chave, sem_prefixo_verbatim(&c))))
        .collect()
}

/// Garante o ambiente do Forge a partir da base embutida antes de o servidor
/// subir: na primeira abertura de cada versão a base é copiada para
/// `%LOCALAPPDATA%\mtgpro\forge\ambientes` (como a cópia do banco, só quando
/// a marca muda). Falhar não impede o app de abrir: a ponte segue no
/// ambiente anterior ou no clone, e o motivo fica no log.
pub fn preparar_ambiente_do_forge() {
    match mtg_server::atualiza_cartas::ambiente::preparar_do_processo() {
        Ok(Some(dir)) => {
            tracing::info!(path = %dir.display(), "ambiente do Forge pronto");
            if let Some((chave, caminho)) = fixar_ambiente_da_sessao(&dir, |chave| std::env::var_os(chave)) {
                std::env::set_var(chave, caminho);
            }
        }
        Ok(None) => tracing::info!("sem base de cartas embutida: o Forge usa o clone"),
        Err(err) => tracing::warn!(%err, "não consegui preparar o ambiente do Forge"),
    }
}

/// O ambiente desta abertura vira `MTG_FORGE_ASSETS`, se ninguém definiu
/// antes. O orquestrador das cartas novas troca o `atual.json` no meio da
/// sessão, e as cartas novas só valem na próxima abertura, junto com o
/// catálogo e o aviso. `env` é injetável para teste.
fn fixar_ambiente_da_sessao(dir: &Path, env: impl Fn(&str) -> Option<OsString>) -> Option<(&'static str, PathBuf)> {
    env(ENV_ASSETS).is_none().then(|| (ENV_ASSETS, sem_prefixo_verbatim(dir)))
}

/// Sobe a checagem de cartas novas do Forge, em thread de fundo. Só com a
/// base embutida: quem roda do repositório usa o clone e não checa nada.
pub fn checar_cartas_novas() {
    if mtg_server::atualiza_cartas::orquestrador::iniciar_ao_abrir().is_none() {
        tracing::info!("sem base de cartas embutida: sem checagem de cartas novas");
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
    let preparada = match PastasForge::do_processo() {
        Some(pastas) => {
            let ambiente = ambiente_da_sessao();
            preparar_copia_com_extras(&modelo, &destino, &versao, &pastas.catalogo_extra(), ambiente.as_deref())
        }
        None => preparar_copia(&modelo, &destino, &versao).map(|_| ()),
    };
    match preparada {
        Ok(()) => Some(destino),
        Err(err) => {
            tracing::warn!(%err, path = %destino.display(), "cópia do banco falhou: usando o banco embutido direto");
            Some(modelo)
        }
    }
}

/// [`preparar_copia`] e depois o catálogo extra (as cartas dos sets novos do
/// Scryfall, em `%LOCALAPPDATA%\mtgpro\catalogo-extra.db`) reaplicado na
/// cópia. É o que faz o extra sobreviver à troca de versão: a cópia sai do
/// instalador de novo e o extra volta por cima, sem trocar linha da base; set
/// que a base nova já tem sai do extra. `ambiente` é o ambiente do Forge desta
/// abertura, que dá o veredito de cada set. Extra que falha não impede o app
/// de abrir: fica só a base, e o motivo vai para o log.
fn preparar_copia_com_extras(
    modelo: &Path,
    destino: &Path,
    versao: &str,
    extra: &Path,
    ambiente: Option<&Path>,
) -> io::Result<()> {
    let copia_nova = preparar_copia(modelo, destino, versao)?;
    match reaplicar_extras(extra, destino, copia_nova, ambiente) {
        Ok(feito) if feito == ExtrasReaplicados::default() => {}
        Ok(feito) => tracing::info!(
            sets_limpos = ?feito.sets_limpos,
            cartas = feito.cartas,
            impressoes = feito.impressoes,
            "catálogo extra reaplicado na cópia do banco"
        ),
        Err(err) => tracing::warn!(%err, path = %extra.display(), "catálogo extra não reaplicado: só a base"),
    }
    Ok(())
}

/// Copia `modelo` para `destino` quando a marca guardada ao lado não bate com
/// a deste modelo (versão do app, tamanho e data). Mesma marca: nada a fazer.
/// `true` quando copiou agora: a cópia é a base do instalador, pura.
pub fn preparar_copia(modelo: &Path, destino: &Path, versao: &str) -> io::Result<bool> {
    let marca = marca_do_modelo(modelo, versao)?;
    let arquivo_da_marca = com_sufixo(destino, ".origem");
    if destino.is_file() && fs::read_to_string(&arquivo_da_marca).ok().as_deref() == Some(marca.as_str()) {
        return Ok(false);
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
    fs::write(&arquivo_da_marca, marca)?;
    Ok(true)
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

        assert!(preparar_copia(&modelo, &destino, "0.2.0").unwrap(), "primeira cópia");
        assert_eq!(fs::read(&destino).unwrap(), b"banco v1");

        // Mesma versão e mesmo modelo: a cópia de trabalho (já escrita pelo
        // servidor) fica como está.
        fs::write(&destino, b"banco v1 + escrita do servidor").unwrap();
        fs::write(com_sufixo(&destino, "-wal"), b"paginas").unwrap();
        assert!(!preparar_copia(&modelo, &destino, "0.2.0").unwrap(), "nada copiado");
        assert_eq!(fs::read(&destino).unwrap(), b"banco v1 + escrita do servidor");
        assert!(com_sufixo(&destino, "-wal").is_file(), "WAL do próprio banco fica");

        // Versão nova: copia de novo, e o WAL do banco anterior some.
        fs::write(com_sufixo(&destino, "-shm"), b"indice").unwrap();
        assert!(preparar_copia(&modelo, &destino, "0.3.0").unwrap(), "versão nova copia");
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

    /// Pasta de instalação com espaço e acento: o caminho sai inteiro, e só
    /// entra o que existe no pacote e ninguém definiu antes.
    #[test]
    fn forge_embutido_aponta_so_o_que_existe_e_ninguem_definiu() {
        let t = Temp::nova("forge-embutido");
        let recursos = t.0.join("MTGPRO Ção");
        let nada = |_: &str| None;
        assert_eq!(forge_embutido(&recursos, nada), Vec::new(), "instalador sem jre nem base");

        let java = recursos.join(JAVA_EMBUTIDO);
        fs::create_dir_all(java.parent().unwrap()).unwrap();
        fs::write(&java, b"").unwrap();
        let base = recursos.join(RES_BASE_EMBUTIDA);
        fs::create_dir_all(&base).unwrap();
        assert_eq!(
            forge_embutido(&recursos, nada),
            vec![(ENV_JAVA_PACOTE, java.clone()), (ENV_FORGE_BASE_RES, base.clone())]
        );

        let definido = |chave: &str| (chave == ENV_JAVA_PACOTE).then(|| std::ffi::OsString::from("C:/meu/java.exe"));
        assert_eq!(forge_embutido(&recursos, definido), vec![(ENV_FORGE_BASE_RES, base)]);
    }

    /// O ambiente da abertura fica fixo, sem o `\\?\` que o Java não abre;
    /// quem já apontou `MTG_FORGE_ASSETS` (o clone) continua mandando.
    #[test]
    fn ambiente_da_sessao_fica_fixo_a_menos_que_alguem_tenha_definido() {
        let dir = Path::new(r"\\?\C:\Users\Ção\AppData\Local\mtgpro\forge\ambientes\0.2.6-abc1234");
        assert_eq!(
            fixar_ambiente_da_sessao(dir, |_| None),
            Some((ENV_ASSETS, PathBuf::from(r"C:\Users\Ção\AppData\Local\mtgpro\forge\ambientes\0.2.6-abc1234")))
        );
        let clone = |chave: &str| (chave == ENV_ASSETS).then(|| std::ffi::OsString::from("C:/forge/forge-gui"));
        assert_eq!(fixar_ambiente_da_sessao(dir, clone), None);
    }

    fn impressao(id: &str, set: &str) -> mtg_db::Printing {
        mtg_db::Printing {
            printing_id: id.to_string(),
            oracle_id: Some(format!("o-{id}")),
            name: format!("Carta {id}"),
            set_code: set.to_string(),
            set_name: format!("Set {set}"),
            collector_num: "1".to_string(),
            released_at: None,
            frame_effects: None,
            promo: false,
            image_art_crop: None,
            image_normal: Some(format!("https://cards.scryfall.io/normal/{id}.jpg")),
            artist: None,
            finishes: None,
            promo_types: None,
        }
    }

    fn banco(caminho: &Path, impressoes: &[mtg_db::Printing]) -> mtg_db::CardStore {
        fs::create_dir_all(caminho.parent().unwrap()).unwrap();
        let mut store = mtg_db::CardStore::open(caminho).unwrap();
        store.import_printings(impressoes).unwrap();
        store
    }

    fn sets(caminho: &Path) -> Vec<String> {
        mtg_db::CardStore::open_read_only(caminho).unwrap().sets_presentes().unwrap().into_iter().collect()
    }

    /// O catálogo extra (sets novos do Scryfall) volta para a cópia depois de
    /// cada troca de versão, e o set que a base do instalador passou a ter sai
    /// dele: a base manda.
    #[test]
    fn extras_do_catalogo_sobrevivem_a_troca_de_versao_e_set_da_base_sai_do_extra() {
        let t = Temp::nova("extras");
        let modelo = t.0.join("recursos").join("catalog.db");
        drop(banco(&modelo, &[impressao("velha", "OLD")]));
        let extra = t.0.join("mtgpro").join("catalogo-extra.db");
        let store = banco(&extra, &[impressao("nova", "NOV")]);
        store.migrar_extra().unwrap();
        let nov = mtg_db::SetExtra { set_code: "NOV".to_string(), ambiente: None, forge_status: "pendente".to_string() };
        store.gravar_set_extra(&nov).unwrap();
        drop(store);
        let destino = t.0.join("local").join("catalog.db");

        preparar_copia_com_extras(&modelo, &destino, "0.2.0", &extra, None).unwrap();
        assert_eq!(sets(&destino), vec!["NOV", "OLD"]);
        // Mesma versão: a cópia fica, e reaplicar não duplica.
        preparar_copia_com_extras(&modelo, &destino, "0.2.0", &extra, None).unwrap();
        assert_eq!(mtg_db::CardStore::open_read_only(&destino).unwrap().printing_count().unwrap(), 2);

        // Versão nova sem o NOV: a cópia sai do instalador e o extra volta.
        fs::remove_file(&modelo).unwrap();
        drop(banco(&modelo, &[impressao("velha", "OLD"), impressao("outra", "OLD")]));
        preparar_copia_com_extras(&modelo, &destino, "0.3.0", &extra, None).unwrap();
        assert_eq!(sets(&destino), vec!["NOV", "OLD"]);

        // Versão que traz o NOV: sai do extra, e a cópia fica com o da base.
        fs::remove_file(&modelo).unwrap();
        drop(banco(&modelo, &[impressao("velha", "OLD"), impressao("nova-da-base", "NOV")]));
        preparar_copia_com_extras(&modelo, &destino, "0.4.0", &extra, None).unwrap();
        let sobra = mtg_db::CardStore::open_read_only(&extra).unwrap();
        assert_eq!(sobra.sets_extra().unwrap(), Vec::new());
        assert_eq!(sobra.printing_count().unwrap(), 0);
        drop(sobra);
        assert_eq!(mtg_db::CardStore::open_read_only(&destino).unwrap().printing_count().unwrap(), 2, "velha e a da base");

        // Sem extra (primeira abertura): só a cópia, e nenhum extra criado.
        let sem = t.0.join("sem-extra.db");
        preparar_copia_com_extras(&modelo, &t.0.join("outra").join("catalog.db"), "0.4.0", &sem, None).unwrap();
        assert!(!sem.exists());
    }

    #[test]
    fn modelo_que_nao_existe_e_erro_e_nao_cria_nada() {
        let t = Temp::nova("sem-modelo");
        let destino = t.0.join("local").join("catalog.db");
        assert!(preparar_copia(&t.0.join("nao-existe.db"), &destino, "0.2.0").is_err());
        assert!(!destino.exists());
    }
}
