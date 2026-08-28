//! `validar-decks` — roda `mtg-format::validate_with` (CR 100.2 / CR 903) contra
//! o catálogo real (o mesmo que `mesa-manual` usa: curadas em Lua + tudo que
//! o importador marcou `playable` no SQLite) sobre um ou mais arquivos de
//! decklist em texto.
//!
//! Existe porque `mtg-format` valida (`crates/mtg-format/src/validate.rs`),
//! mas as duas chamadas reais dele hoje são o `/api/decks` do servidor HTTP
//! (só sobre os decks embutidos do catálogo Lua) e os testes sintéticos de
//! `mtg-format/tests/validate.rs` — nenhum dos dois valida uma decklist em
//! ARQUIVO contra o catálogo de verdade. `mesa-manual` chega perto
//! (`ler_decklist`) mas só confere se cada carta existe; não confere tamanho,
//! singleton nem identidade de cor.
//!
//!   cargo run -q -p mtg-server --bin validar-decks -- <arquivo1.txt> [...]
//!
//! Sai com código 1 se algum arquivo tiver violação.
use std::io;
use std::path::Path;

use mtg_core::card::CardDatabase;
use mtg_format::{validate_with, CatalogLegality, DeckList, Format};
use mtg_server::catalog;
use tracing_subscriber::EnvFilter;

/// Mesma junção Lua + SQLite que `mesa-manual` usa para montar a mesa — ver o
/// comentário grande na função homônima em `bin/mesa-manual.rs`. Duplicada
/// aqui (não extraída para `catalog.rs`) porque é pequena e este binário é
/// ferramenta de teste, não caminho de produção.
fn catalogo_de_partida(lua: CardDatabase) -> CardDatabase {
    let Some(store) = catalog::open_store(&lua) else {
        return lua;
    };
    let do_banco = match store.load_playable() {
        Ok(d) => d,
        Err(_) => return lua,
    };
    let mut cards = lua.cards;
    let ja_tem: std::collections::HashSet<String> =
        cards.iter().map(|c| c.name.to_ascii_lowercase()).collect();
    for carta in do_banco.cards {
        if !ja_tem.contains(&carta.name.to_ascii_lowercase()) {
            cards.push(carta);
        }
    }
    let mut db = CardDatabase::new(cards);
    db.reindex();
    db
}

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
enum Secao {
    Comandante,
    Biblioteca,
    Ignorada,
}

fn secao_de(linha: &str) -> Option<Secao> {
    match linha {
        "Commander" => Some(Secao::Comandante),
        "Deck" | "Library" | "Mainboard" => Some(Secao::Biblioteca),
        "Sideboard" | "Maybeboard" => Some(Secao::Ignorada),
        _ => None,
    }
}

/// `"3 Nome"`, `"3xNome"` ou só `"Nome"` (quantidade 1).
fn separar_quantidade(linha: &str) -> (u8, &str) {
    if let Some((qtd, resto)) = linha.split_once(['x', 'X']) {
        if let Ok(n) = qtd.trim().parse::<u8>() {
            return (n, resto.trim());
        }
    }
    if let Some((qtd, resto)) = linha.split_once(' ') {
        if let Ok(n) = qtd.trim().parse::<u8>() {
            return (n, resto.trim());
        }
    }
    (1, linha)
}

fn strip_prefixo_comandante(linha: &str) -> Option<&str> {
    let resto = linha.strip_prefix("Commander:").or_else(|| linha.strip_prefix("commander:"))?;
    Some(resto.trim())
}

/// Mesmos dois dialetos que `mesa-manual::ler_decklist` entende (ver o
/// comentário lá), só que devolvendo NOMES — `mtg-format` valida por nome, não
/// por id, porque legalidade real (Scryfall) é consultada por nome.
fn ler_decklist(caminho: &Path) -> Result<DeckList, String> {
    let texto = std::fs::read_to_string(caminho)
        .map_err(|err| format!("nao consegui ler {}: {err}", caminho.display()))?;
    let nome = caminho.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();

    let mut cards: Vec<(String, u8)> = Vec::new();
    let mut comandante = None;
    let mut secao = Secao::Biblioteca;
    for linha_bruta in texto.lines() {
        let linha = linha_bruta.trim();
        if linha.is_empty() || linha.starts_with('#') || linha.starts_with("//") {
            continue;
        }
        if let Some(nova) = secao_de(linha) {
            secao = nova;
            continue;
        }
        let (alvo, resto) = match strip_prefixo_comandante(linha) {
            Some(resto) => (Secao::Comandante, resto),
            None => (secao, linha),
        };
        if alvo == Secao::Ignorada {
            continue;
        }
        let (quantidade, nome_carta) = separar_quantidade(resto);
        match alvo {
            Secao::Comandante => comandante = Some(nome_carta.to_string()),
            _ => cards.push((nome_carta.to_string(), quantidade)),
        }
    }

    Ok(DeckList {
        name: nome,
        description: String::new(),
        colors: Vec::new(),
        format: Format::Commander,
        commander: comandante,
        cards,
    })
}

fn main() {
    tracing_subscriber::fmt()
        .with_env_filter(EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("warn")))
        .with_writer(io::stderr)
        .init();

    let arquivos: Vec<String> = std::env::args().skip(1).collect();
    if arquivos.is_empty() {
        eprintln!("uso: validar-decks <arquivo1.txt> [arquivo2.txt ...]");
        std::process::exit(2);
    }

    let (lua, _decks_catalogo) = match catalog::load() {
        Ok(v) => v,
        Err(err) => {
            eprintln!("erro: catalogo nao carregou: {err}");
            std::process::exit(1);
        }
    };
    let legality = catalog::load_legality(&lua);
    let db = catalogo_de_partida(lua);

    let mut algum_falhou = false;
    for caminho in &arquivos {
        let path = Path::new(caminho);
        let deck = match ler_decklist(path) {
            Ok(d) => d,
            Err(err) => {
                println!("{caminho}: ERRO AO LER — {err}");
                algum_falhou = true;
                continue;
            }
        };
        let resultado = match &legality {
            Some(index) => validate_with(&deck, &db, Format::Commander, index),
            None => validate_with(&deck, &db, Format::Commander, &CatalogLegality::new(&db)),
        };
        match resultado {
            Ok(()) => println!("{caminho}: OK ({} cartas na biblioteca + comandante)", deck.library_size()),
            Err(violacoes) => {
                algum_falhou = true;
                println!("{caminho}: {} violacao(oes)", violacoes.len());
                for v in violacoes {
                    println!("  - {v}");
                }
            }
        }
    }

    if algum_falhou {
        std::process::exit(1);
    }
}
