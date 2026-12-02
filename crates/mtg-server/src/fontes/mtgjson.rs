//! Leitura dos JSON do MTGJSON: a lista de decks (`DeckList.json`) e um deck
//! (`decks/<arquivo>.json`). Sem I/O: recebe os bytes, devolve o modelo.
//!
//! Formato real (conferido em 02/12/2026, versão `5.3.0+20261202`):
//!
//! - `DeckList.json`: `{"meta", "data": [{"code", "fileName", "name",
//!   "releaseDate", "type"}]}`; o deck de Commander tem
//!   `type: "Commander Deck"` (206 de 3.164).
//! - `decks/<arquivo>.json`: `{"data": {"name", "commander": [carta],
//!   "displayCommander": [carta], "mainBoard": [carta], "sideBoard", ...}}`.
//!   Cada carta traz `name` e `count`. Carta de duas faces (split, adventure,
//!   transform, MDFC) vem **uma vez só**, com `name` já completo
//!   ("Experimental Lab // Staff Room"), `faceName` da frente e `side: "a"`.
//!   O mesmo nome pode vir em mais de uma linha (Island de duas artes): as
//!   quantidades são somadas.
//!
//! Tolerante: campo que falta ou tem tipo errado vira vazio, nunca pânico.
//! Só a lista sem nenhum deck de Commander e o deck sem nenhuma carta são
//! recusados (formato mudou: vale a cópia velha, não uma lista vazia).
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::{texto, Somador, CartaComQuantidade};

/// Tipo do deck de Commander na lista do MTGJSON.
pub const TIPO_COMMANDER: &str = "Commander Deck";

/// Teto do nome de arquivo: o maior visto tem 74 caracteres.
pub const ARQUIVO_MAX: usize = 120;

/// Um `fileName` do MTGJSON com só `[A-Za-z0-9_]`, de 1 a [`ARQUIVO_MAX`]
/// caracteres. Todo deck de Commander da lista tem nome assim (os poucos com
/// acento são de Secret Lair, que não entram na lista). Sem ponto nem barra,
/// o nome não sai da pasta do cache nem muda a URL.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct Arquivo(String);

impl Arquivo {
    pub fn novo(texto: &str) -> Option<Arquivo> {
        let valido = !texto.is_empty()
            && texto.len() <= ARQUIVO_MAX
            && texto.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_');
        valido.then(|| Arquivo(texto.to_string()))
    }

    pub fn como_str(&self) -> &str {
        &self.0
    }
}

impl TryFrom<String> for Arquivo {
    type Error = String;
    fn try_from(texto: String) -> Result<Self, Self::Error> {
        Arquivo::novo(&texto).ok_or_else(|| format!("nome de arquivo inválido: {texto:?}"))
    }
}

impl From<Arquivo> for String {
    fn from(arquivo: Arquivo) -> String {
        arquivo.0
    }
}

/// Um deck de Commander da lista.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PreconResumo {
    pub arquivo: Arquivo,
    pub nome: String,
    /// Código da coleção (`TRC`, `DSC`...).
    pub colecao: String,
    /// `releaseDate` (`AAAA-MM-DD`), ou vazio quando o MTGJSON não diz.
    pub data: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ListaDePrecons {
    pub decks: Vec<PreconResumo>,
}

impl ListaDePrecons {
    pub fn contem(&self, arquivo: &Arquivo) -> bool {
        self.decks.iter().any(|d| d.arquivo == *arquivo)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DeckPronto {
    pub nome: String,
    pub comandantes: Vec<String>,
    pub cartas: Vec<CartaComQuantidade>,
}

/// A lista de decks de Commander, mais recentes primeiro (empate: por nome).
pub fn interpretar_lista(bytes: &[u8]) -> Result<ListaDePrecons, String> {
    let raiz: Value = serde_json::from_slice(bytes)
        .map_err(|e| format!("lista de decks do MTGJSON ilegível: {e}"))?;
    let itens = raiz.get("data").and_then(Value::as_array).map(Vec::as_slice).unwrap_or_default();

    let mut decks: Vec<PreconResumo> = itens
        .iter()
        .filter(|d| texto(d, "type") == TIPO_COMMANDER)
        .filter_map(|d| {
            let arquivo = Arquivo::novo(texto(d, "fileName"))?;
            let nome = match texto(d, "name") {
                "" => arquivo.como_str().to_string(),
                nome => nome.to_string(),
            };
            Some(PreconResumo {
                nome,
                colecao: texto(d, "code").to_string(),
                data: texto(d, "releaseDate").to_string(),
                arquivo,
            })
        })
        .collect();
    if decks.is_empty() {
        // Lista de verdade tem ~200; nenhum é formato novo, e gravar a lista
        // vazia no cache por 30 dias seria pior que usar a cópia velha.
        return Err(format!("lista de decks do MTGJSON sem nenhum \"{TIPO_COMMANDER}\""));
    }
    // `AAAA-MM-DD` ordena como texto; data vazia cai no fim.
    decks.sort_by(|a, b| b.data.cmp(&a.data).then_with(|| a.nome.cmp(&b.nome)));
    Ok(ListaDePrecons { decks })
}

/// Um deck pronto: comandante(s) de `commander` (ou de `displayCommander`,
/// quando o primeiro vem vazio) e o resto de `mainBoard`.
pub fn interpretar_deck(bytes: &[u8], arquivo: &Arquivo) -> Result<DeckPronto, String> {
    let raiz: Value = serde_json::from_slice(bytes)
        .map_err(|e| format!("deck {} do MTGJSON ilegível: {e}", arquivo.como_str()))?;
    let Some(deck) = raiz.get("data") else {
        return Err(format!("deck {} do MTGJSON sem o campo data", arquivo.como_str()));
    };

    let nome = match texto(deck, "name") {
        "" => arquivo.como_str().to_string(),
        nome => nome.to_string(),
    };

    let mut comandantes: Vec<String> = Vec::new();
    for campo in ["commander", "displayCommander"] {
        for carta in cartas_do_bloco(deck, campo).cartas() {
            if !comandantes.contains(&carta.nome) {
                comandantes.push(carta.nome);
            }
        }
        if !comandantes.is_empty() {
            break;
        }
    }

    let cartas = cartas_do_bloco(deck, "mainBoard").cartas();
    if cartas.is_empty() {
        // Mesmo motivo da lista: deck pronto sem carta é formato mudado.
        return Err(format!("deck {} do MTGJSON sem cartas em mainBoard", arquivo.como_str()));
    }
    Ok(DeckPronto { nome, comandantes, cartas })
}

/// As cartas de um bloco (`commander`, `mainBoard`...), somadas por nome.
///
/// Linha de face de trás (`side` diferente de `"a"`) é pulada: a carta de
/// duas faces vem uma vez com o nome completo, e uma linha extra da outra face
/// contaria a mesma carta duas vezes.
fn cartas_do_bloco(deck: &Value, campo: &str) -> Somador {
    let mut soma = Somador::default();
    let linhas = deck.get(campo).and_then(Value::as_array).map(Vec::as_slice).unwrap_or_default();
    for linha in linhas {
        if !matches!(texto(linha, "side"), "" | "a") {
            continue;
        }
        let nome = match texto(linha, "name") {
            "" => texto(linha, "faceName"),
            nome => nome,
        };
        // `count` ausente é uma cópia; número que não cabe em u32 ou negativo
        // não é quantidade de carta, e a linha é descartada.
        let quantidade = match linha.get("count") {
            None | Some(Value::Null) => Some(1),
            Some(valor) => valor.as_u64().and_then(|n| u32::try_from(n).ok()),
        };
        if let Some(quantidade) = quantidade {
            soma.somar(nome, quantidade);
        }
    }
    soma
}
