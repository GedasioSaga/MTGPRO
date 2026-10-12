//! As tabelas por CARTA do portão, versionadas em `mapa/` e embutidas aqui.
//!
//! | Arquivo | Quem escreve | O que barra ou decide |
//! |---|---|---|
//! | `bloqueadas.txt` | gente (achado jogando ou na auditoria) | o sync recusa a carta com o motivo escrito |
//! | `quarentena-java.txt` | só o portão (varredura do Java do Forge) | o sync recusa: a regra da carta mora no Java, não no script |
//! | `triagem.tsv` | auditor | divergente `forge-certo` sai do denominador da regra |
//!
//! Só nome de carta, peça, veredito e texto escrito por nós: nada do Forge.
//! Linha malformada é ERRO, não linha ignorada — uma carta bloqueada que some
//! por um TAB a menos voltaria a jogar em silêncio.
use std::collections::{BTreeMap, BTreeSet};

pub const BLOQUEADAS: &str = include_str!("../mapa/bloqueadas.txt");
pub const QUARENTENA_JAVA: &str = include_str!("../mapa/quarentena-java.txt");
pub const TRIAGEM: &str = include_str!("../mapa/triagem.tsv");

/// Caminho nos fontes, para o portão saber onde escrever a quarentena.
pub const CAMINHO_QUARENTENA_JAVA: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/mapa/quarentena-java.txt");

/// Uma carta barrada à mão.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Bloqueio<'a> {
    pub nome: &'a str,
    pub motivo: &'a str,
    pub data: &'a str,
}

/// Veredito de um divergente do gabarito (plano §6.3).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Veredito {
    /// O Forge (e a tradução) está certo; o erro é do NOSSO compilador. A
    /// carta sai do denominador da regra e vira achado para o compilador.
    ForgeCerto,
    /// A referência está certa e a tradução errada: conta contra a regra.
    TradutorErrado,
    /// Os dois erram: conta contra a regra.
    AmbosErrados,
}

impl Veredito {
    pub fn de_texto(s: &str) -> Option<Veredito> {
        match s {
            "forge-certo" => Some(Veredito::ForgeCerto),
            "tradutor-errado" => Some(Veredito::TradutorErrado),
            "ambos-errados" => Some(Veredito::AmbosErrados),
            _ => None,
        }
    }

    pub fn texto(self) -> &'static str {
        match self {
            Veredito::ForgeCerto => "forge-certo",
            Veredito::TradutorErrado => "tradutor-errado",
            Veredito::AmbosErrados => "ambos-errados",
        }
    }

    /// Só o `forge-certo` deixa de contar contra a regra.
    pub fn conta_contra(self) -> bool {
        !matches!(self, Veredito::ForgeCerto)
    }
}

/// Uma linha de `triagem.tsv`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Triagem<'a> {
    pub nome: &'a str,
    /// Peça em que a divergência aparece (informativo: o veredito vale para a
    /// carta inteira).
    pub peca: &'a str,
    pub veredito: Veredito,
    pub data: &'a str,
    pub nota: &'a str,
}

/// Uma carta da quarentena automática do Java.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QuarentenaJava<'a> {
    pub nome: &'a str,
    /// Módulos do Forge em que o nome apareceu (`forge-game,forge-gui`).
    pub modulos: &'a str,
}

/// Linhas de dados (sem comentário `#` e sem linha vazia), com o número
/// (1-based) para a mensagem de erro.
fn dados(texto: &str) -> impl Iterator<Item = (usize, &str)> {
    texto
        .lines()
        .enumerate()
        .map(|(i, l)| (i + 1, l.trim_end_matches('\r')))
        .filter(|(_, l)| !l.trim().is_empty() && !l.starts_with('#'))
}

/// Exatamente `N` campos separados por TAB, nenhum vazio.
fn campos<'a, const N: usize>(linha: &'a str, numero: usize, arquivo: &str) -> Result<[&'a str; N], String> {
    let c: Vec<&'a str> = linha.split('\t').map(str::trim).collect();
    match <[&'a str; N]>::try_from(c) {
        Ok(arr) if arr.iter().all(|x| !x.is_empty()) => Ok(arr),
        _ => Err(format!("{arquivo}, linha {numero}: esperava {N} campos não vazios separados por TAB, veio '{linha}'")),
    }
}

/// Data no formato `AAAA-MM-DD` (só a forma; o calendário não importa aqui).
fn data_valida(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() == 10
        && b[4] == b'-'
        && b[7] == b'-'
        && b.iter().enumerate().all(|(i, c)| i == 4 || i == 7 || c.is_ascii_digit())
}

/// `nome<TAB>motivo<TAB>AAAA-MM-DD`.
pub fn ler_bloqueadas(texto: &str) -> Result<Vec<Bloqueio<'_>>, String> {
    let mut out = Vec::new();
    for (numero, linha) in dados(texto) {
        let [nome, motivo, data] = campos::<3>(linha, numero, "bloqueadas.txt")?;
        if !data_valida(data) {
            return Err(format!("bloqueadas.txt, linha {numero}: data '{data}' fora do formato AAAA-MM-DD"));
        }
        out.push(Bloqueio { nome, motivo, data });
    }
    Ok(out)
}

/// `nome<TAB>peça<TAB>veredito<TAB>AAAA-MM-DD<TAB>nota`. Carta repetida é erro:
/// dois vereditos para a mesma divergência não têm leitura.
pub fn ler_triagem(texto: &str) -> Result<Vec<Triagem<'_>>, String> {
    let mut out: Vec<Triagem<'_>> = Vec::new();
    for (numero, linha) in dados(texto) {
        let [nome, peca, v, data, nota] = campos::<5>(linha, numero, "triagem.tsv")?;
        let veredito = Veredito::de_texto(v).ok_or_else(|| {
            format!("triagem.tsv, linha {numero}: veredito '{v}' (use forge-certo, tradutor-errado ou ambos-errados)")
        })?;
        if !data_valida(data) {
            return Err(format!("triagem.tsv, linha {numero}: data '{data}' fora do formato AAAA-MM-DD"));
        }
        if out.iter().any(|t| t.nome == nome) {
            return Err(format!("triagem.tsv, linha {numero}: '{nome}' já tem veredito"));
        }
        out.push(Triagem { nome, peca, veredito, data, nota });
    }
    Ok(out)
}

/// `nome<TAB>módulos`.
pub fn ler_quarentena_java(texto: &str) -> Result<Vec<QuarentenaJava<'_>>, String> {
    let mut out = Vec::new();
    for (numero, linha) in dados(texto) {
        let [nome, modulos] = campos::<2>(linha, numero, "quarentena-java.txt")?;
        out.push(QuarentenaJava { nome, modulos });
    }
    Ok(out)
}

/// Texto de `quarentena-java.txt` como o portão o escreve: cabeçalho e uma
/// carta por linha, em ordem de nome. Determinístico (sem data), para que
/// rodar o portão de novo sobre o mesmo commit não produza diff.
pub fn formatar_quarentena_java(cartas: &BTreeMap<String, BTreeSet<String>>, cabecalho: &[String]) -> String {
    let mut out = String::new();
    for linha in cabecalho {
        out.push_str("# ");
        out.push_str(linha);
        out.push('\n');
    }
    for (nome, modulos) in cartas {
        out.push_str(nome);
        out.push('\t');
        out.push_str(&modulos.iter().map(String::as_str).collect::<Vec<_>>().join(","));
        out.push('\n');
    }
    out
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]
    use super::*;

    #[test]
    fn arquivos_embutidos_sao_legiveis() {
        // Um TAB a menos num commit não pode derrubar uma barreira em silêncio:
        // o teste pega antes do sync.
        ler_bloqueadas(BLOQUEADAS).unwrap();
        ler_quarentena_java(QUARENTENA_JAVA).unwrap();
        let t = ler_triagem(TRIAGEM).unwrap();
        assert!(t.iter().all(|x| !x.nome.is_empty()));
    }

    #[test]
    fn bloqueadas_le_e_recusa_linha_malformada() {
        let b = ler_bloqueadas("# x\n\nCarta Inventada\tjoga errado na mesa\t2026-10-12\n").unwrap();
        assert_eq!(b, vec![Bloqueio { nome: "Carta Inventada", motivo: "joga errado na mesa", data: "2026-10-12" }]);
        assert!(ler_bloqueadas("Carta Inventada\tsem data\n").is_err(), "campo faltando");
        assert!(ler_bloqueadas("Carta Inventada\tmotivo\t12/10/2026\n").is_err(), "data fora do formato");
        assert!(ler_bloqueadas("Carta Inventada\t\t2026-10-12\n").is_err(), "motivo vazio");
    }

    #[test]
    fn triagem_le_vereditos_e_recusa_repetida_ou_desconhecida() {
        let t = ler_triagem("Pacto Inventado\tDef:Targeted\tforge-certo\t2026-10-12\tcompilador manda a perda para You\n")
            .unwrap();
        assert_eq!(t[0].veredito, Veredito::ForgeCerto);
        assert!(!t[0].veredito.conta_contra());
        assert!(Veredito::TradutorErrado.conta_contra() && Veredito::AmbosErrados.conta_contra());
        assert!(ler_triagem("A\tP\tquase-certo\t2026-10-12\tn\n").is_err());
        assert!(ler_triagem("A\tP\tforge-certo\t2026-10-12\tn\nA\tP\ttradutor-errado\t2026-10-12\tn\n").is_err());
        for v in [Veredito::ForgeCerto, Veredito::TradutorErrado, Veredito::AmbosErrados] {
            assert_eq!(Veredito::de_texto(v.texto()), Some(v), "ida e volta");
        }
    }

    #[test]
    fn quarentena_faz_ida_e_volta() {
        let mut cartas = BTreeMap::new();
        cartas.insert("Pó Inventado".to_string(), ["forge-gui".to_string()].into_iter().collect());
        cartas.insert("Elmo Inventado".to_string(), ["forge-game".to_string(), "forge-ai".to_string()].into_iter().collect());
        let texto = formatar_quarentena_java(&cartas, &["gerado pelo portão".to_string()]);
        assert!(texto.starts_with("# gerado pelo portão\nElmo Inventado\tforge-ai,forge-game\n"));
        let lidas = ler_quarentena_java(&texto).unwrap();
        assert_eq!(lidas.len(), 2);
        assert_eq!(lidas[1], QuarentenaJava { nome: "Pó Inventado", modulos: "forge-gui" });
        assert!(ler_quarentena_java("so o nome\n").is_err());
    }
}
