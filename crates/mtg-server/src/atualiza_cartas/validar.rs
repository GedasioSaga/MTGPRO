//! A ponte do Forge julgando as cartas novas: o `--validar` (com a partida de
//! fumaça IA x IA) no staging e o smoke de `ready` no ambiente montado.
//!
//! Contrato da saída: `data/ponte-forge/validar.md` da trilha da ponte
//! (`Validar.java`), `v` = 1:
//!
//! ```text
//! {"v":1, "ok":true, "lote":null, "forge":"<commit>", "cartasNaBase":33563,
//!  "aceitas":[{"arquivo","nome","set","tipo"}],
//!  "recusadas":[{"arquivo","nome","set","tipo","motivo"}],
//!  "edicoes":[{"arquivo","codigo","nome"}],
//!  "fumaca":null | {"segundos","semente","partidas","turnos","ms","excecoes","jogadas":[nome],"status"}}
//! ```
//!
//! Código de saída: 0 validou (mesmo com recusadas), 2 erro de uso sem JSON,
//! 3 lote recusado (`ok=false`). Lido com tolerância: campo a mais é
//! ignorado e campo que falta vira vazio; só `v` diferente de 1 recusa.
use std::fmt;
use std::fs;
use std::path::Path;
use std::process::Command;
use std::thread;
use std::time::{Duration, Instant};

use serde::Deserialize;

use crate::forge::processo::{ConfigForge, ProcessoForge, PRAZO_READY};

/// Versão do JSON do `--validar` que este servidor entende.
pub const VERSAO_DO_CONTRATO: u32 = 1;
pub const SAIDA_OK: i32 = 0;
pub const SAIDA_LOTE_RECUSADO: i32 = 3;
/// Valor de `tipo` de uma carta (o outro é `token`).
const TIPO_CARTA: &str = "carta";
const PASTA_CARTAS: &str = "cardsfolder/";
/// Começo do `status` da fumaça quando uma exceção não teve carta culpada.
const FUMACA_QUEBRADA: &str = "excecao";
/// Começo do `motivo` de um script que o leitor de cartas do Forge nem
/// consegue ler (o `ilegiveis()` do `Validar.java`): em geral script novo
/// que pede um Forge mais novo que o embutido no app.
const MOTIVO_ILEGIVEL: &str = "o Forge nao leu o script:";
/// Motivo de lote recusado sem o campo `lote` (ou sem JSON).
const LOTE_RECUSADO: &str = "lote recusado pelo Forge";

/// Prazo do `--validar`: a subida do Forge (14 s no pior caso medido), a
/// fumaça (90 s) e a checagem de até 3 mil scripts, com folga.
const PRAZO_VALIDAR: Duration = Duration::from_secs(6 * 60);
/// Depois do `ready`, quanto a ponte tem para sair sozinha no EOF do stdin.
const CARENCIA_PARA_SAIR: Duration = Duration::from_secs(5);
/// De quanto em quanto tempo se olha se a JVM saiu ou se uma partida começou.
const PASSO: Duration = Duration::from_millis(100);

/// Por que a ponte não deu resposta.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ErroPonte {
    /// Uma partida começou: a JVM foi morta e a etapa fica para depois.
    Interrompida,
    Falhou(String),
}

impl fmt::Display for ErroPonte {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ErroPonte::Interrompida => f.write_str("interrompida por uma partida"),
            ErroPonte::Falhou(motivo) => f.write_str(motivo),
        }
    }
}

/// Como o `--validar` terminou: o código de saída e o fim do stderr.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SaidaDaPonte {
    pub codigo: i32,
    pub cauda: String,
}

/// A ponte, trocável no teste. `parar` é conferido enquanto a JVM roda:
/// `true` mata a JVM e devolve [`ErroPonte::Interrompida`].
pub trait Ponte {
    /// Roda a ponte em `assets` com `args` (que começam por `--validar`) e
    /// espera ela sair. Quem chama lê o JSON de `--saida`.
    fn validar(&self, assets: &Path, args: &[String], parar: &dyn Fn() -> bool) -> Result<SaidaDaPonte, ErroPonte>;
    /// Sobe a ponte em `assets` até o `ready`, encerra e devolve quantas
    /// cartas o Forge carregou.
    fn ready(&self, assets: &Path, parar: &dyn Fn() -> bool) -> Result<u32, ErroPonte>;
}

/// Monta a linha de comando da ponte para `assets` com `args` depois de
/// `--assets`.
pub type MontarComando = Box<dyn Fn(&Path, &[String]) -> Command + Send + Sync>;

/// A ponte como processo: a JVM de verdade ([`PonteProcesso::java`]) ou
/// qualquer comando que se comporte como ela (o teste usa PowerShell).
pub struct PonteProcesso {
    montar: MontarComando,
}

impl PonteProcesso {
    /// O Java e o jar de `cfg`; o `--assets` é trocado a cada chamada.
    pub fn java(cfg: ConfigForge) -> PonteProcesso {
        PonteProcesso::de_comando(Box::new(move |assets: &Path, args: &[String]| {
            let mut cfg = cfg.clone();
            cfg.assets = assets.to_path_buf();
            cfg.comando(args)
        }))
    }

    pub fn de_comando(montar: MontarComando) -> PonteProcesso {
        PonteProcesso { montar }
    }

    fn subir(&self, assets: &Path, args: &[String]) -> Result<ProcessoForge, ErroPonte> {
        ProcessoForge::de_comando_em_segundo_plano((self.montar)(assets, args))
            .map_err(|err| ErroPonte::Falhou(err.to_string()))
    }
}

impl Ponte for PonteProcesso {
    fn validar(&self, assets: &Path, args: &[String], parar: &dyn Fn() -> bool) -> Result<SaidaDaPonte, ErroPonte> {
        let mut jvm = self.subir(assets, args)?;
        // O `--validar` não lê o stdin; fechado, um jar velho que não conhece
        // a opção cai no laço de comandos e sai no EOF, em vez de esperar o
        // prazo inteiro.
        drop(jvm.tomar_stdin());
        let limite = Instant::now() + PRAZO_VALIDAR;
        while jvm.viva() {
            if parar() {
                jvm.encerrar(Duration::ZERO);
                return Err(ErroPonte::Interrompida);
            }
            if Instant::now() >= limite {
                jvm.encerrar(Duration::ZERO);
                return Err(ErroPonte::Falhou(format!(
                    "o --validar passou de {} s{}",
                    PRAZO_VALIDAR.as_secs(),
                    jvm.cauda_formatada()
                )));
            }
            thread::sleep(PASSO);
        }
        let status = jvm.encerrar(Duration::ZERO);
        let cauda = jvm.cauda_formatada();
        match status.and_then(|s| s.code()) {
            Some(codigo) => Ok(SaidaDaPonte { codigo, cauda }),
            None => Err(ErroPonte::Falhou(format!("a ponte saiu sem código de saída{cauda}"))),
        }
    }

    fn ready(&self, assets: &Path, parar: &dyn Fn() -> bool) -> Result<u32, ErroPonte> {
        let mut jvm = self.subir(assets, &[])?;
        match jvm.esperar_ready(PRAZO_READY, parar) {
            Ok(Some(info)) => {
                jvm.encerrar(CARENCIA_PARA_SAIR);
                Ok(info.cards)
            }
            // O `Drop` mata a JVM.
            Ok(None) => Err(ErroPonte::Interrompida),
            Err(err) => Err(ErroPonte::Falhou(err.to_string())),
        }
    }
}

/// Um script da lista no JSON do `--validar`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
pub struct ScriptValidado {
    /// Relativo a `res`, com barra normal (`cardsfolder/m/x.txt`).
    #[serde(default)]
    pub arquivo: Option<String>,
    #[serde(default)]
    pub nome: Option<String>,
    #[serde(default)]
    pub set: Option<String>,
    /// `carta` ou `token`.
    #[serde(default)]
    pub tipo: Option<String>,
    #[serde(default)]
    pub motivo: Option<String>,
}

impl ScriptValidado {
    /// Carta, e não token nem edição. Sem `tipo`, decide a pasta.
    pub fn e_carta(&self) -> bool {
        match self.tipo.as_deref() {
            Some(tipo) => tipo == TIPO_CARTA,
            None => self.arquivo.as_deref().is_some_and(|a| a.starts_with(PASTA_CARTAS)),
        }
    }

    /// O nome da carta; sem ele, o nome do arquivo sem `.txt`.
    pub fn nome_para_tela(&self) -> String {
        if let Some(nome) = self.nome.as_deref().filter(|n| !n.trim().is_empty()) {
            return nome.to_string();
        }
        let arquivo = self.arquivo.as_deref().unwrap_or_default();
        let base = arquivo.rsplit('/').next().unwrap_or(arquivo);
        base.strip_suffix(".txt").unwrap_or(base).to_string()
    }
}

/// O resumo da fumaça. Só o `status` decide alguma coisa.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
pub struct ResumoFumaca {
    /// `ok`, `prazo`, `sem-cartas` ou `excecao sem culpada: ...`.
    #[serde(default)]
    pub status: Option<String>,
    #[serde(default)]
    pub partidas: Option<u32>,
    #[serde(default)]
    pub excecoes: Option<u32>,
}

/// O JSON do `--validar`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SaidaValidar {
    pub v: u32,
    #[serde(default)]
    pub ok: Option<bool>,
    /// Por que o lote inteiro foi recusado (`ok=false`).
    #[serde(default)]
    pub lote: Option<String>,
    /// Cartas únicas que o Forge carregou no staging, novas inclusive.
    #[serde(default)]
    pub cartas_na_base: Option<u32>,
    #[serde(default)]
    pub aceitas: Vec<ScriptValidado>,
    #[serde(default)]
    pub recusadas: Vec<ScriptValidado>,
    #[serde(default)]
    pub fumaca: Option<ResumoFumaca>,
}

impl SaidaValidar {
    /// Lê e confere a versão. Tolera o BOM.
    pub fn ler(caminho: &Path) -> Result<SaidaValidar, String> {
        let texto =
            fs::read_to_string(caminho).map_err(|err| format!("sem a saída do --validar em {}: {err}", caminho.display()))?;
        let saida: SaidaValidar = serde_json::from_str(texto.trim_start_matches('\u{feff}'))
            .map_err(|err| format!("saída do --validar fora do contrato: {err}"))?;
        if saida.v != VERSAO_DO_CONTRATO {
            return Err(format!("saída do --validar no formato v{}, este app entende v{VERSAO_DO_CONTRATO}", saida.v));
        }
        Ok(saida)
    }
}

/// O que fazer com o lote, pelo código de saída e pelo JSON.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Veredito {
    /// Validou: as aceitas entram, as recusadas saem.
    Lote(SaidaValidar),
    /// O Forge recusou o lote inteiro, ou a fumaça quebrou sem culpada. Culpa
    /// das cartas. `ilegiveis` são os scripts que o Forge não leu: saindo
    /// eles, o resto do lote pode passar. Sem eles, o commit fica de
    /// quarentena.
    Recusado { motivo: String, ilegiveis: Vec<ScriptValidado> },
    /// A ponte não cumpriu o contrato (jar velho, erro de uso, JSON
    /// ilegível). Culpa do app, não das cartas.
    Erro(String),
}

/// Junta o código de saída e o JSON gravado em `arquivo`.
pub fn veredito(saida: &SaidaDaPonte, arquivo: &Path) -> Veredito {
    match saida.codigo {
        SAIDA_OK => match SaidaValidar::ler(arquivo) {
            Err(motivo) => Veredito::Erro(format!("{motivo}{}", saida.cauda)),
            Ok(lote) if lote.ok == Some(false) => lote_recusado(lote),
            Ok(lote) => {
                let quebrada = lote.fumaca.as_ref().and_then(|f| f.status.as_deref()).filter(|s| s.starts_with(FUMACA_QUEBRADA));
                match quebrada {
                    Some(status) => {
                        Veredito::Recusado { motivo: format!("partida de fumaça: {status}"), ilegiveis: Vec::new() }
                    }
                    None => Veredito::Lote(lote),
                }
            }
        },
        // Sem JSON legível ainda é lote recusado, só que sem dizer quem.
        SAIDA_LOTE_RECUSADO => match SaidaValidar::ler(arquivo) {
            Ok(lote) => lote_recusado(lote),
            Err(_) => Veredito::Recusado { motivo: LOTE_RECUSADO.to_string(), ilegiveis: Vec::new() },
        },
        codigo => Veredito::Erro(format!("a ponte saiu com {codigo} no --validar{}", saida.cauda)),
    }
}

/// O motivo do lote recusado e, das recusadas, só as que o Forge não leu:
/// as de outro motivo (caminho fora, arquivo que não abriu) não derrubam o
/// lote e não podem sair dele por isso.
fn lote_recusado(lote: SaidaValidar) -> Veredito {
    let ilegiveis = lote
        .recusadas
        .into_iter()
        .filter(|s| s.motivo.as_deref().is_some_and(|m| m.starts_with(MOTIVO_ILEGIVEL)))
        .collect();
    Veredito::Recusado { motivo: lote.lote.unwrap_or_else(|| LOTE_RECUSADO.to_string()), ilegiveis }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]
    use super::*;

    struct Arquivo(std::path::PathBuf);
    impl Arquivo {
        fn com(nome: &str, conteudo: &str) -> Arquivo {
            let caminho = std::env::temp_dir().join(format!("mtgpro-validar-{nome}-{}.json", std::process::id()));
            fs::write(&caminho, conteudo).unwrap();
            Arquivo(caminho)
        }
    }
    impl Drop for Arquivo {
        fn drop(&mut self) {
            let _ = fs::remove_file(&self.0);
        }
    }

    fn ok(codigo: i32) -> SaidaDaPonte {
        SaidaDaPonte { codigo, cauda: String::new() }
    }

    #[test]
    fn le_o_contrato_com_tolerancia() {
        let a = Arquivo::com(
            "tolerante",
            "\u{feff}{\"v\":1,\"ok\":true,\"novo\":{\"x\":1},\"aceitas\":[{\"arquivo\":\"cardsfolder/a/x.txt\",\"nome\":null,\"set\":null,\"tipo\":null,\"extra\":2}]}",
        );
        let Veredito::Lote(lote) = veredito(&ok(0), &a.0) else { panic!() };
        assert_eq!(lote.aceitas.len(), 1);
        assert!(lote.aceitas[0].e_carta(), "sem tipo, a pasta decide");
        assert_eq!(lote.aceitas[0].nome_para_tela(), "x");
        assert_eq!(lote.cartas_na_base, None);
        assert!(lote.recusadas.is_empty() && lote.fumaca.is_none());

        let token = ScriptValidado { arquivo: Some("tokenscripts/t.txt".into()), ..ScriptValidado::default() };
        assert!(!token.e_carta());
        let token = ScriptValidado { tipo: Some("token".into()), ..token };
        assert!(!token.e_carta());
    }

    #[test]
    fn codigo_e_json_viram_veredito() {
        let v2 = Arquivo::com("v2", "{\"v\":2,\"ok\":true}");
        assert!(matches!(veredito(&ok(0), &v2.0), Veredito::Erro(m) if m.contains("v2")));
        let quebrado = Arquivo::com("quebrado", "{ nao e json");
        assert!(matches!(veredito(&ok(0), &quebrado.0), Veredito::Erro(_)));
        let nao_existe = std::env::temp_dir().join("mtgpro-validar-nao-existe.json");
        assert!(matches!(veredito(&ok(0), &nao_existe), Veredito::Erro(_)));
        let sem_json = Veredito::Recusado { motivo: LOTE_RECUSADO.into(), ilegiveis: Vec::new() };
        assert_eq!(veredito(&ok(3), &nao_existe), sem_json, "3 sem JSON ainda é lote recusado");
        let uso = SaidaDaPonte { codigo: 2, cauda: "\nÚltimas linhas: uso".into() };
        assert!(matches!(veredito(&uso, &nao_existe), Veredito::Erro(m) if m.contains('2') && m.contains("uso")));

        let lote = Arquivo::com("lote", "{\"v\":1,\"ok\":false,\"lote\":\"o Forge nao subiu\"}");
        let recusado = Veredito::Recusado { motivo: "o Forge nao subiu".into(), ilegiveis: Vec::new() };
        assert_eq!(veredito(&ok(3), &lote.0), recusado);
        assert_eq!(veredito(&ok(0), &lote.0), recusado, "ok=false manda");

        for (status, recusa) in [("ok", false), ("prazo", false), ("sem-cartas", false), ("excecao sem culpada: NPE", true)] {
            let a = Arquivo::com("fumaca", &format!("{{\"v\":1,\"ok\":true,\"fumaca\":{{\"status\":\"{status}\"}}}}"));
            let v = veredito(&ok(0), &a.0);
            assert_eq!(matches!(&v, Veredito::Recusado { ilegiveis, .. } if ilegiveis.is_empty()), recusa, "{status}: {v:?}");
        }
    }

    /// O caso real: um script novo pede um Forge mais novo (`CardSplitType`
    /// que o embutido não tem) e o lote inteiro volta recusado.
    #[test]
    fn lote_recusado_traz_os_scripts_que_o_forge_nao_leu() {
        let a = Arquivo::com(
            "ilegiveis",
            r#"{"v":1,"ok":false,"lote":"o Forge nao leu o lote: 1 script(s) ilegivel(is)","recusadas":[
              {"arquivo":"tokenscripts/x.txt","tipo":"token","motivo":"caminho fora de cardsfolder, editions e tokenscripts"},
              {"arquivo":"cardsfolder/h/hela.txt","nome":"Hela","set":null,"tipo":"carta",
               "motivo":"o Forge nao leu o script: No enum constant forge.card.CardSplitType.Vengeance"},
              {"arquivo":"cardsfolder/s/sem_motivo.txt"}]}"#,
        );
        for codigo in [SAIDA_OK, SAIDA_LOTE_RECUSADO] {
            let v = veredito(&ok(codigo), &a.0);
            let Veredito::Recusado { motivo, ilegiveis } = &v else { panic!("{codigo}: {v:?}") };
            assert_eq!(motivo, "o Forge nao leu o lote: 1 script(s) ilegivel(is)");
            let arquivos: Vec<&str> = ilegiveis.iter().filter_map(|s| s.arquivo.as_deref()).collect();
            assert_eq!(arquivos, ["cardsfolder/h/hela.txt"], "só os que o Forge não leu");
            assert_eq!(ilegiveis[0].nome_para_tela(), "Hela");
        }
        // Recusadas sem nenhum ilegível: lote recusado sem ninguém para tirar.
        let b = Arquivo::com("sem-ilegiveis", r#"{"v":1,"ok":false,"lote":null,"recusadas":[]}"#);
        assert_eq!(veredito(&ok(3), &b.0), Veredito::Recusado { motivo: LOTE_RECUSADO.into(), ilegiveis: Vec::new() });
    }
}
