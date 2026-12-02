//! O limite de cópias que a PRÓPRIA carta declara no texto de regras.
//!
//! CR 100.2a e CR 903.5b fixam o limite por formato (quatro, ou um no
//! singleton) para toda carta que não seja terreno básico — e algumas cartas
//! dizem outra coisa no próprio texto:
//!
//! - "A deck can have any number of cards named Relentless Rats." — sem limite;
//! - "A deck can have up to seven cards named Seven Dwarves." — esse número,
//!   no lugar do limite do formato (sete em Modern, sete em Commander).
//!
//! O texto vem de `CardDef::oracle_text`, que o validador já recebe no
//! `CardDatabase`: este módulo não sabe se a carta veio do Lua ou do SQLite,
//! e não abre banco nenhum.

/// O que a carta diz sobre quantas cópias dela um deck pode ter.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CopyLimit {
    /// "A deck can have any number of cards named X."
    Unlimited,
    /// "A deck can have up to N cards named X."
    UpTo(u8),
}

/// O começo da frase, igual em todas as cartas que a têm.
const FRASE: &str = "A deck can have ";
/// Entre a quantidade e o nome. No singular ("only one card named", a
/// restrição antiga de Once More with Feeling) a frase não casa, de propósito:
/// não é nenhuma das duas formas desta regra, e o limite do formato vale.
const NOMEADAS: &str = " cards named ";

/// Números por extenso que a frase usa ("up to seven", "up to nine").
const POR_EXTENSO: [&str; 20] = [
    "one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten", "eleven",
    "twelve", "thirteen", "fourteen", "fifteen", "sixteen", "seventeen", "eighteen", "nineteen",
    "twenty",
];

/// O limite que a carta `name` declara no `oracle_text`, ou `None` quando ela
/// não declara nenhum (vale o do formato).
///
/// Só conta a frase que fala da própria carta ("cards named <name>"): uma
/// carta não muda o limite de outra. Número que não se entende ("up to
/// umpteen") também é `None` — o limite do formato é o lado seguro.
pub fn copy_limit_from_oracle(name: &str, oracle_text: &str) -> Option<CopyLimit> {
    oracle_text.lines().find_map(|linha| limite_da_linha(name, linha))
}

fn limite_da_linha(name: &str, linha: &str) -> Option<CopyLimit> {
    let (_, resto) = linha.split_once(FRASE)?;
    let (quantidade, nomeada) = resto.split_once(NOMEADAS)?;
    let nomeada = nomeada.trim().trim_end_matches('.').trim_end();
    if !nomeada.eq_ignore_ascii_case(name.trim()) {
        return None;
    }
    if quantidade == "any number of" {
        return Some(CopyLimit::Unlimited);
    }
    numero(quantidade.strip_prefix("up to ")?).map(CopyLimit::UpTo)
}

/// "seven" -> 7, "7" -> 7. Nada além de `u8`: é o tipo da contagem no deck.
fn numero(texto: &str) -> Option<u8> {
    let texto = texto.trim();
    if let Ok(n) = texto.parse::<u8>() {
        return Some(n);
    }
    let posicao = POR_EXTENSO.iter().position(|n| n.eq_ignore_ascii_case(texto))?;
    // `posicao` < 20, então `posicao + 1` cabe em `u8`; o `try_from` só
    // existe para não haver `as` sem prova.
    u8::try_from(posicao + 1).ok()
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]
    use super::*;

    #[test]
    fn as_duas_formas_da_frase() {
        assert_eq!(
            copy_limit_from_oracle(
                "Relentless Rats",
                "This creature gets +1/+1 for each other creature on the battlefield named Relentless Rats.\n\
                 A deck can have any number of cards named Relentless Rats."
            ),
            Some(CopyLimit::Unlimited)
        );
        assert_eq!(
            copy_limit_from_oracle("Seven Dwarves", "A deck can have up to seven cards named Seven Dwarves."),
            Some(CopyLimit::UpTo(7))
        );
        assert_eq!(
            copy_limit_from_oracle("Nazgûl", "Deathtouch\nA deck can have up to nine cards named Nazgûl."),
            Some(CopyLimit::UpTo(9))
        );
        assert_eq!(copy_limit_from_oracle("X", "A deck can have up to 12 cards named X."), Some(CopyLimit::UpTo(12)));
    }

    #[test]
    fn sem_a_frase_vale_o_limite_do_formato() {
        // Borda: texto vazio, carta comum, e a restrição no singular.
        assert_eq!(copy_limit_from_oracle("Sol Ring", ""), None);
        assert_eq!(copy_limit_from_oracle("Sol Ring", "{T}: Add {C}{C}."), None);
        assert_eq!(
            copy_limit_from_oracle(
                "Once More with Feeling",
                "DCI ruling — A deck can have only one card named Once More with Feeling."
            ),
            None
        );
        // Número que não se entende e número fora de `u8`.
        assert_eq!(copy_limit_from_oracle("X", "A deck can have up to umpteen cards named X."), None);
        assert_eq!(copy_limit_from_oracle("X", "A deck can have up to 300 cards named X."), None);
        assert_eq!(copy_limit_from_oracle("X", "A deck can have up to  cards named X."), None);
        // A frase de OUTRA carta não muda o limite desta.
        assert_eq!(copy_limit_from_oracle("Rat Colony", "A deck can have any number of cards named Relentless Rats."), None);
        // Frase cortada no meio.
        assert_eq!(copy_limit_from_oracle("X", "A deck can have any number of"), None);
    }
}
