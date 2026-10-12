//! Quais regras do tradutor o portão liberou.
//!
//! `mapa/liberadas.txt` é escrito SÓ pelo portão (`mtg-import forge-portao
//! --escrever-liberadas`) e embutido aqui na compilação. Uma tradução só vira
//! carta jogável se TODAS as peças que ela usou estão na lista: regra nova
//! nasce em quarentena e sai dela por número medido, não por confiança.
use std::collections::BTreeSet;
use std::sync::OnceLock;

use crate::recusa::Recusa;

const LIBERADAS: &str = include_str!("../mapa/liberadas.txt");

/// Caminho do arquivo nos fontes, para o portão saber onde escrever.
pub const CAMINHO_LIBERADAS: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/mapa/liberadas.txt");

/// Peça que toda face com `Loyalty:` usa.
pub const PECA_LEALDADE: &str = "Loyalty";
/// Peças que o MOTOR ainda não prova (plano §6.3): nenhuma carta jogável do
/// compilador ou da Lua as usa, então a bancada não tem com o que comparar e
/// auditoria de leitura não basta. Só saem por número medido (n ≥ 30), o que
/// só acontece quando o motor passar a jogar cartas assim.
pub const QUARENTENA_FIXA: &[&str] = &[PECA_LEALDADE, "Type:Battle"];

fn conjunto() -> &'static BTreeSet<&'static str> {
    static SET: OnceLock<BTreeSet<&'static str>> = OnceLock::new();
    SET.get_or_init(|| ler(LIBERADAS))
}

/// Peças de um texto no formato de `liberadas.txt` (uma por linha, `#` é
/// comentário).
pub fn ler(texto: &str) -> BTreeSet<&str> {
    texto.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')).collect()
}

pub fn liberadas() -> &'static BTreeSet<&'static str> {
    conjunto()
}

/// Commit do Forge em que o portão mediu a lista (linha `# commit <hash>`).
pub fn commit_medido() -> Option<&'static str> {
    commit_do_cabecalho(LIBERADAS)
}

pub fn commit_do_cabecalho(texto: &str) -> Option<&str> {
    texto.lines().find_map(|l| l.strip_prefix("# commit ")).map(str::trim)
}

/// A primeira peça fora da lista recusa a carta.
pub fn exigir_liberadas<'a>(pecas: impl IntoIterator<Item = &'a String>) -> Result<(), Recusa> {
    let lib = conjunto();
    for p in pecas {
        if !lib.contains(p.as_str()) {
            return Err(Recusa::new(p.clone(), "regra em quarentena (não liberada pelo portão)"));
        }
    }
    Ok(())
}

/// Versão da lista embutida (FNV-1a 64 do texto), para `catalog_meta`.
pub fn versao() -> String {
    format!("{:016x}", fnv1a(LIBERADAS.as_bytes()))
}

pub fn fnv1a(bytes: &[u8]) -> u64 {
    const BASE: u64 = 0xcbf2_9ce4_8422_2325;
    const PRIMO: u64 = 0x0100_0000_01b3;
    bytes.iter().fold(BASE, |h, b| (h ^ u64::from(*b)).wrapping_mul(PRIMO))
}

/// Texto do arquivo como o portão o escreve: cabeçalho e peças ordenadas.
pub fn formatar(pecas: &BTreeSet<String>, cabecalho: &[String]) -> String {
    let mut out = String::new();
    for linha in cabecalho {
        out.push_str("# ");
        out.push_str(linha);
        out.push('\n');
    }
    for p in pecas {
        out.push_str(p);
        out.push('\n');
    }
    out
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]
    use super::*;

    #[test]
    fn leitura_ignora_comentario_e_vazio() {
        let s = ler("# cabeçalho\n\nAPI:Draw\n  K:Flying  \n");
        assert_eq!(s.into_iter().collect::<Vec<_>>(), vec!["API:Draw", "K:Flying"]);
    }

    #[test]
    fn peca_fora_da_lista_recusa() {
        let pecas = vec!["Peça:QueNuncaSeráLiberada".to_string()];
        let r = exigir_liberadas(&pecas).unwrap_err();
        assert_eq!(r.peca, "Peça:QueNuncaSeráLiberada");
    }

    #[test]
    fn formatar_e_ler_fazem_ida_e_volta() {
        let pecas: BTreeSet<String> = ["K:Flying", "API:Draw"].iter().map(|s| s.to_string()).collect();
        let texto = formatar(&pecas, &["gerado pelo portão".to_string()]);
        assert!(texto.starts_with("# gerado pelo portão\nAPI:Draw\nK:Flying\n"));
        assert_eq!(ler(&texto).len(), 2);
        assert_eq!(commit_do_cabecalho("# x\n# commit abc123\nAPI:Draw\n"), Some("abc123"));
        assert_eq!(commit_do_cabecalho("API:Draw\n"), None);
    }

    #[test]
    fn fnv_e_estavel() {
        assert_eq!(fnv1a(b""), 0xcbf2_9ce4_8422_2325);
        assert_ne!(fnv1a(b"a"), fnv1a(b"b"));
    }
}
