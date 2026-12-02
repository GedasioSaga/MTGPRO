//! Leitura das páginas JSON do EDHREC: a do comandante
//! (`pages/commanders/<slug>.json`) e a do deck médio
//! (`pages/average-decks/<slug>.json`). Sem I/O.
//!
//! Formato real (conferido em 02/12/2026 com Krenko, Mob Boss, Esika e o par
//! Thrasios + Tymna):
//!
//! - Comandante: `container.json_dict.card` (`name`, `num_decks`) e
//!   `container.json_dict.cardlists`: seções com `header` ("Creatures",
//!   "Top Cards", "Utility Lands"...) e `cardviews`, cada carta com `name`,
//!   `synergy` (-1..1), `num_decks` (decks do comandante com a carta) e
//!   `potential_decks` (decks do comandante que podiam tê-la). A inclusão é
//!   `num_decks / potential_decks`. As seções quase não se repetem; a
//!   exceção vista é MDFC (Valakut Awakening em Instants e em Lands), e a
//!   primeira seção ganha.
//! - Deck médio: `deck.commander` (nomes), `deck.cards` = `{"Land":
//!   [["Mountain", 30], ...], "Creature": [...]}` com as 99 cartas sem o
//!   comandante. Na falta dele, `container.json_dict.cardlists`, em que a
//!   quantidade vem no `label` ("30 Mountain").
//! - Slug errado de parceiros: `{"redirect": "/commanders/<slug-certo>"}`.
//!
//! Tolerante: campo que falta ou tem tipo errado vira vazio. Só a página sem
//! `container.json_dict` (nem `deck`, no deck médio) é recusada: aí o formato
//! mudou, e gravar uma lista vazia no cache por 7 dias seria pior que usar a
//! cópia velha.
use std::collections::HashSet;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::rede::PaginaEdhrec;
use super::slug::Slug;
use super::{texto, CartaComQuantidade, Somador};

/// Categoria de carta sem `header` nem `tag` na seção.
const CATEGORIA_PADRAO: &str = "Outras";
/// Sufixo do `header` da página do comandante.
const SUFIXO_DO_CABECALHO: &str = " (Commander)";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CartaPopular {
    pub nome: String,
    /// Fração dos decks do comandante que jogam a carta, de 0 a 1.
    pub inclusao: f64,
    /// De -1 a 1; `None` quando o EDHREC não deu.
    pub sinergia: Option<f64>,
    /// Rótulo da seção no EDHREC ("Creatures", "Lands", "Top Cards"...).
    pub categoria: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PaginaComandante {
    pub comandante: String,
    pub slug: String,
    /// Decks do comandante no EDHREC.
    pub decks: Option<u64>,
    pub cartas: Vec<CartaPopular>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DeckMedio {
    pub comandante: String,
    pub cartas: Vec<CartaComQuantidade>,
}

pub fn ler(bytes: &[u8]) -> Result<Value, String> {
    serde_json::from_slice(bytes).map_err(|e| format!("página do EDHREC ilegível: {e}"))
}

/// O destino de `{"redirect": "/commanders/<slug>"}`, quando a página é só
/// isso. `Some(None)` = redireciona para algo que não é um slug desta mesma
/// pasta (não é seguido).
pub fn redirecionamento(pagina: &Value, tipo: PaginaEdhrec) -> Option<Option<Slug>> {
    let destino = pagina.get("redirect")?.as_str().unwrap_or_default();
    let prefixo = format!("/{}/", tipo.pasta());
    Some(destino.strip_prefix(prefixo.as_str()).and_then(Slug::novo))
}

fn dicionario(pagina: &Value) -> Option<&Value> {
    pagina.pointer("/container/json_dict").filter(|v| v.is_object())
}

/// Nome do comandante como o EDHREC escreve: `json_dict.card.name`, ou o
/// cabeçalho da página, ou (sem nenhum dos dois) o nome pedido.
fn nome_do_comandante(pagina: &Value, alternativa: &str) -> String {
    let do_cartao = pagina.pointer("/container/json_dict/card/name").and_then(Value::as_str);
    let do_cabecalho = pagina
        .get("header")
        .and_then(Value::as_str)
        .map(|h| h.strip_suffix(SUFIXO_DO_CABECALHO).unwrap_or(h));
    let nome = do_cartao.or(do_cabecalho).map(str::trim).unwrap_or_default();
    if nome.is_empty() {
        alternativa.trim().to_string()
    } else {
        nome.to_string()
    }
}

fn secoes(pagina: &Value) -> &[Value] {
    pagina
        .pointer("/container/json_dict/cardlists")
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or_default()
}

fn cartas_da_secao(secao: &Value) -> &[Value] {
    secao.get("cardviews").and_then(Value::as_array).map(Vec::as_slice).unwrap_or_default()
}

pub fn interpretar_comandante(
    pagina: &Value,
    slug: &Slug,
    nome_pedido: &str,
) -> Result<PaginaComandante, String> {
    if dicionario(pagina).is_none() {
        return Err("página do comandante no EDHREC sem container.json_dict".to_string());
    }
    let comandante = nome_do_comandante(pagina, nome_pedido);
    let cartao = pagina.pointer("/container/json_dict/card");
    let decks = cartao.and_then(|c| c.get("num_decks")).and_then(Value::as_u64);
    let decks_f64 = cartao.and_then(|c| c.get("num_decks")).and_then(Value::as_f64);

    let mut vistas: HashSet<String> = HashSet::new();
    let mut cartas: Vec<CartaPopular> = Vec::new();
    for secao in secoes(pagina) {
        let categoria = match (texto(secao, "header"), texto(secao, "tag")) {
            ("", "") => CATEGORIA_PADRAO,
            ("", tag) => tag,
            (cabecalho, _) => cabecalho,
        };
        for carta in cartas_da_secao(secao) {
            let nome = texto(carta, "name");
            if nome.is_empty() || !vistas.insert(nome.to_string()) {
                continue;
            }
            cartas.push(CartaPopular {
                nome: nome.to_string(),
                inclusao: inclusao(carta, decks_f64),
                sinergia: carta.get("synergy").and_then(Value::as_f64).map(|s| s.clamp(-1.0, 1.0)),
                categoria: categoria.to_string(),
            });
        }
    }
    Ok(PaginaComandante { comandante, slug: slug.como_str().to_string(), decks, cartas })
}

/// `num_decks / potential_decks`, limitado a 0..1. Sem `potential_decks`,
/// divide pelos decks do comandante; sem divisor positivo, 0.
fn inclusao(carta: &Value, decks_do_comandante: Option<f64>) -> f64 {
    let usam = carta.get("num_decks").or_else(|| carta.get("inclusion")).and_then(Value::as_f64);
    let podiam = carta.get("potential_decks").and_then(Value::as_f64).or(decks_do_comandante);
    match (usam, podiam) {
        (Some(usam), Some(podiam)) if podiam > 0.0 => (usam / podiam).clamp(0.0, 1.0),
        _ => 0.0,
    }
}

pub fn interpretar_deck_medio(pagina: &Value, nome_pedido: &str) -> Result<DeckMedio, String> {
    let deck = pagina.get("deck").filter(|d| d.is_object());
    if deck.is_none() && dicionario(pagina).is_none() {
        return Err("página do deck médio no EDHREC sem deck nem container.json_dict".to_string());
    }

    let do_deck: Vec<&str> = deck
        .and_then(|d| d.get("commander"))
        .and_then(Value::as_array)
        .map(|nomes| nomes.iter().filter_map(Value::as_str).map(str::trim).collect())
        .unwrap_or_default();
    let comandante = match pagina.pointer("/container/json_dict/card/name").and_then(Value::as_str) {
        Some(nome) if !nome.trim().is_empty() => nome.trim().to_string(),
        _ if !do_deck.is_empty() => do_deck.join(" // "),
        _ => nome_do_comandante(pagina, nome_pedido),
    };

    let mut soma = Somador::default();
    let por_tipo = deck.and_then(|d| d.get("cards")).and_then(Value::as_object);
    for linhas in por_tipo.into_iter().flat_map(|mapa| mapa.values()) {
        for linha in linhas.as_array().map(Vec::as_slice).unwrap_or_default() {
            if let Some((nome, quantidade)) = linha_do_deck(linha) {
                if !do_deck.contains(&nome) {
                    soma.somar(nome, quantidade);
                }
            }
        }
    }
    if soma.vazio() {
        // Sem `deck.cards`: as seções da página, com a quantidade no rótulo.
        for carta in secoes(pagina).iter().flat_map(cartas_da_secao) {
            let nome = texto(carta, "name");
            if !do_deck.contains(&nome) {
                soma.somar(nome, quantidade_do_rotulo(texto(carta, "label")));
            }
        }
    }
    Ok(DeckMedio { comandante, cartas: soma.cartas() })
}

/// `["Mountain", 30]` → (`Mountain`, 30); `"Sol Ring"` → (`Sol Ring`, 1).
fn linha_do_deck(linha: &Value) -> Option<(&str, u32)> {
    match linha {
        Value::String(nome) => Some((nome.as_str(), 1)),
        Value::Array(par) => {
            let nome = par.first()?.as_str()?;
            let quantidade = match par.get(1) {
                None => 1,
                Some(n) => u32::try_from(n.as_u64()?).ok()?,
            };
            Some((nome, quantidade))
        }
        _ => None,
    }
}

/// "30 Mountain" → 30; rótulo sem número na frente → 1.
fn quantidade_do_rotulo(rotulo: &str) -> u32 {
    let digitos: String = rotulo.chars().take_while(char::is_ascii_digit).collect();
    digitos.parse().ok().filter(|n| *n > 0).unwrap_or(1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rotulo_do_deck_medio() {
        assert_eq!(quantidade_do_rotulo("30 Mountain"), 30);
        assert_eq!(quantidade_do_rotulo("Sol Ring"), 1);
        assert_eq!(quantidade_do_rotulo(""), 1);
        assert_eq!(quantidade_do_rotulo("0 Island"), 1);
        // Não cabe em u32: vira 1, não pânico.
        assert_eq!(quantidade_do_rotulo("99999999999999999999 Plains"), 1);
    }

    #[test]
    fn linha_do_deck_tolera_formatos() {
        assert_eq!(linha_do_deck(&serde_json::json!(["Mountain", 30])), Some(("Mountain", 30)));
        assert_eq!(linha_do_deck(&serde_json::json!(["Sol Ring"])), Some(("Sol Ring", 1)));
        assert_eq!(linha_do_deck(&serde_json::json!("Sol Ring")), Some(("Sol Ring", 1)));
        assert_eq!(linha_do_deck(&serde_json::json!(["X", -1])), None);
        assert_eq!(linha_do_deck(&serde_json::json!(["X", 5_000_000_000u64])), None);
        assert_eq!(linha_do_deck(&serde_json::json!([])), None);
        assert_eq!(linha_do_deck(&serde_json::json!(7)), None);
    }
}
