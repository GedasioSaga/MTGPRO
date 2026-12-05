//! `validar-fio` — passa cada linha do stdin pelo mesmo decodificador que o
//! servidor usa no fio da ponte (`QuadroPonte::ler`) e lista as que ele
//! recusaria.
//!
//! Existe porque "o motor do Forge respondeu fora do contrato" no
//! Laboratório pode vir de duas coisas: uma linha que nem é JSON (aviso da
//! JVM no stdout, já tratado em `processo.rs`) ou um JSON válido que o tipo
//! do Rust não aceita (campo com valor inesperado num estado raro de jogo).
//! Um executor externo em Node só enxerga o primeiro caso; este enxerga os
//! dois, porque usa o tipo de verdade.
//!
//!   java -jar forge-ponte.jar ... | cargo run -q -p mtg-server --bin validar-fio
//!
//! Saída: uma linha JSON por linha recusada (`n`, `erro`, `trecho` em volta
//! da coluna do erro) e, no fim, `{"fim":true,"linhas":N,"quebradas":M}`.
use std::io::{self, BufRead, Write};

use mtg_server::forge::fio::QuadroPonte;

/// Bytes antes e depois da coluna do erro que entram no trecho.
const ANTES_DO_ERRO: usize = 200;
const DEPOIS_DO_ERRO: usize = 120;

/// O pedaço da linha em volta da coluna do erro (1-based, em bytes).
fn trecho_em_volta(texto: &str, coluna: usize) -> String {
    let bytes = texto.as_bytes();
    let meio = coluna.saturating_sub(1).min(bytes.len());
    let de = meio.saturating_sub(ANTES_DO_ERRO);
    let ate = (meio + DEPOIS_DO_ERRO).min(bytes.len());
    String::from_utf8_lossy(&bytes[de..ate]).into_owned()
}

fn main() -> io::Result<()> {
    let entrada = io::stdin().lock();
    let mut saida = io::stdout().lock();
    let mut linhas: u64 = 0;
    let mut quebradas: u64 = 0;
    for (indice, lida) in entrada.split(b'\n').enumerate() {
        let bytes = lida?;
        linhas += 1;
        let numero = indice + 1;
        let texto = match std::str::from_utf8(&bytes) {
            Ok(t) => t.trim_end_matches('\r'),
            Err(err) => {
                quebradas += 1;
                let trecho = String::from_utf8_lossy(&bytes[..bytes.len().min(ANTES_DO_ERRO)]).into_owned();
                writeln!(saida, "{}", serde_json::json!({ "n": numero, "erro": format!("não é UTF-8: {err}"), "trecho": trecho }))?;
                continue;
            }
        };
        if texto.trim().is_empty() {
            continue;
        }
        if let Err(err) = QuadroPonte::ler(texto) {
            quebradas += 1;
            let trecho = trecho_em_volta(texto, err.column());
            // O enum com `tag` do serde perde a posição do erro (coluna 0), então a
            // linha inteira vai junto para achar o campo; linha recusada é rara.
            let linha = if err.column() == 0 { Some(texto) } else { None };
            writeln!(saida, "{}", serde_json::json!({ "n": numero, "erro": err.to_string(), "trecho": trecho, "linha": linha }))?;
        }
    }
    writeln!(saida, "{}", serde_json::json!({ "fim": true, "linhas": linhas, "quebradas": quebradas }))?;
    saida.flush()
}
