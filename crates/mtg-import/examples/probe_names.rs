//! Sonda ad-hoc: recebe nomes de carta por argv e imprime motivo de rejeicao
//! (ou "OK") para cada uma, buscando no bulk real. Ferramenta de diagnostico,
//! nao faz parte do pipeline de import.
use std::collections::HashSet;

use mtg_import::compile::compile_card;
use mtg_import::scryfall::{self, reject_reason};

fn main() {
    let wanted: HashSet<String> = std::env::args().skip(1).map(|s| s.to_lowercase()).collect();
    if wanted.is_empty() {
        eprintln!("uso: probe_names <nome1> <nome2> ...");
        return;
    }
    let path = std::path::Path::new(".cache/scryfall/oracle_cards.jsonl.gz");
    let stream = match scryfall::stream_cards(path) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("sem bulk: {e}");
            return;
        }
    };
    let paper = scryfall::cached_paper_oracles(std::path::Path::new(".cache/scryfall")).ok().flatten();
    let mut found: HashSet<String> = HashSet::new();
    let mut index = 0u32;
    for entry in stream {
        let Ok(card) = entry else { continue };
        let name = card.name.clone().unwrap_or_default();
        if !wanted.contains(&name.to_lowercase()) {
            continue;
        }
        if !found.insert(name.to_lowercase()) {
            continue;
        }
        if let Some(reason) = reject_reason(&card, paper.as_ref()) {
            println!("{name}: REJEITADA na entrada ({reason:?})");
            continue;
        }
        let c = compile_card(&card, index);
        index = index.saturating_add(1);
        println!("=== {name} ===");
        println!("texto: {}", card.oracle_text.clone().unwrap_or_default().replace('\n', " | "));
        println!("playable: {}", c.playable);
        println!("motivo: {:?}", c.reason);
        println!("padrao: {:?}", c.pattern);
    }
    for w in &wanted {
        if !found.contains(w) {
            println!("(nao encontrada no bulk: {w})");
        }
    }
}
