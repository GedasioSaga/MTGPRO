//! Cópia em disco do que foi baixado, já interpretada.
//!
//! Guarda o modelo (`PaginaComandante`, `ListaDePrecons`...), não o JSON cru:
//! um deck do MTGJSON tem ~600 KB cru e ~5 KB interpretado. O envelope leva
//! [`VERSAO`] e a hora do download; mudar o formato do modelo é subir a
//! versão, e a cópia antiga passa a ser ignorada (vira "sem cópia").
//!
//! A validade (7 dias para o EDHREC, 30 para o MTGJSON) é contada a partir de
//! `baixadoEm`, gravado dentro do arquivo, e não da data do arquivo no disco.
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

/// Versão do formato do envelope e dos modelos guardados.
pub const VERSAO: u32 = 1;

const SEGUNDOS_POR_DIA: u64 = 86_400;

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Envelope<T> {
    versao: u32,
    /// Segundos desde 1970 (UTC) do download.
    baixado_em: u64,
    dados: T,
}

/// Uma cópia lida do disco.
#[derive(Debug, Clone, PartialEq)]
pub struct Copia<T> {
    pub dados: T,
    pub baixado_em: u64,
}

impl<T> Copia<T> {
    /// `true` enquanto a cópia tem menos de `validade_em_dias`.
    ///
    /// Hora de download no futuro (relógio voltou) conta idade 0: saturar
    /// em 0 é a resposta certa para "quanto tempo faz", não um número errado.
    pub fn fresca(&self, validade_em_dias: u64, agora: u64) -> bool {
        let idade = agora.saturating_sub(self.baixado_em);
        idade < validade_em_dias.saturating_mul(SEGUNDOS_POR_DIA)
    }
}

/// A cópia em `caminho`, de qualquer idade. `None` quando não existe, está
/// corrompida ou é de outra [`VERSAO`]: para quem chama, tudo isso é "sem
/// cópia".
pub fn ler<T: DeserializeOwned>(caminho: &Path) -> Option<Copia<T>> {
    let bytes = std::fs::read(caminho).ok()?;
    let envelope: Envelope<T> = serde_json::from_slice(&bytes).ok()?;
    (envelope.versao == VERSAO).then_some(Copia { dados: envelope.dados, baixado_em: envelope.baixado_em })
}

/// Grava a cópia. Escreve num arquivo temporário e renomeia: uma gravação
/// interrompida não deixa no lugar um JSON pela metade parecendo cópia.
pub fn gravar<T: Serialize>(caminho: &Path, dados: &T, baixado_em: u64) -> Result<(), String> {
    static SEQUENCIA: AtomicU64 = AtomicU64::new(0);

    let erro = |e: std::io::Error| format!("{}: {e}", caminho.display());
    if let Some(pasta) = caminho.parent() {
        std::fs::create_dir_all(pasta).map_err(erro)?;
    }
    let envelope = Envelope { versao: VERSAO, baixado_em, dados };
    let json = serde_json::to_vec(&envelope).map_err(|e| format!("{}: {e}", caminho.display()))?;
    // Nome único por gravação: duas requisições gravando a mesma cópia ao
    // mesmo tempo não escrevem no mesmo temporário.
    let n = SEQUENCIA.fetch_add(1, Ordering::Relaxed);
    let temporario = caminho.with_extension(format!("json.{}-{n}.part", std::process::id()));
    std::fs::write(&temporario, json).map_err(erro)?;
    std::fs::rename(&temporario, caminho).map_err(|e| {
        let _ = std::fs::remove_file(&temporario);
        erro(e)
    })
}

/// Segundos desde 1970 (UTC). Relógio antes de 1970 vira 0.
pub fn agora() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

/// `AAAA-MM-DDTHH:MM:SSZ` de segundos desde 1970, sem crate de data.
///
/// Algoritmo `civil_from_days` de Howard Hinnant, só com sem-sinal: o dia 0 é
/// 1970-01-01, e a era começa em 0000-03-01 para o dia bissexto cair no fim
/// do ciclo. Nenhuma subtração abaixo fica negativa: `doe < 146_097`,
/// `yoe < 400`, `doy < 366` e `mp < 12` pela construção.
pub fn iso8601(segundos: u64) -> String {
    let dias = segundos / SEGUNDOS_POR_DIA;
    let resto = segundos % SEGUNDOS_POR_DIA;
    let (hora, minuto, segundo) = (resto / 3600, resto % 3600 / 60, resto % 60);

    let z = dias + 719_468;
    let era = z / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let dia = doy - (153 * mp + 2) / 5 + 1;
    let mes = if mp < 10 { mp + 3 } else { mp - 9 };
    let ano = yoe + era * 400 + u64::from(mes <= 2);
    format!("{ano:04}-{mes:02}-{dia:02}T{hora:02}:{minuto:02}:{segundo:02}Z")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn iso8601_de_datas_conhecidas() {
        assert_eq!(iso8601(0), "1970-01-01T00:00:00Z");
        assert_eq!(iso8601(951_782_400), "2000-02-29T00:00:00Z");
        assert_eq!(iso8601(951_868_799), "2000-02-29T23:59:59Z");
        assert_eq!(iso8601(951_868_800), "2000-03-01T00:00:00Z");
        assert_eq!(iso8601(1_798_761_599), "2026-12-31T23:59:59Z");
        assert_eq!(iso8601(4_107_542_400), "2100-03-01T00:00:00Z");
        // Não entra em pânico no extremo.
        assert!(!iso8601(u64::MAX).is_empty());
    }

    #[test]
    fn validade_conta_dias_inteiros() {
        let copia = Copia { dados: (), baixado_em: 1_000_000 };
        let sete_dias = 7 * SEGUNDOS_POR_DIA;
        assert!(copia.fresca(7, 1_000_000 + sete_dias - 1));
        assert!(!copia.fresca(7, 1_000_000 + sete_dias));
        // Relógio voltou: a cópia "do futuro" continua fresca.
        assert!(copia.fresca(7, 0));
        assert!(!copia.fresca(0, 1_000_000));
    }
}
