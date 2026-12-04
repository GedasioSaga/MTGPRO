//! Gravação do catálogo importado — **no mesmo banco que o servidor lê**.
//!
//! Este módulo já teve tabela própria (`scryfall_cards`) em arquivo próprio
//! (`./catalog.sqlite`), enquanto o servidor lia `cards` em `data/catalog.db`.
//! Importava-se 32 mil cartas para um arquivo que ninguém abria, e `/api/stats`
//! seguia respondendo as 174 curadas. Agora existe uma tabela só, `cards` de
//! `mtg-db`, e um caminho só, `mtg_db::default_db_path()`.
//!
//! O que sobrou aqui é a fina camada de adaptação: converter a saída do
//! compilador (`Compiled`) para o registro que `mtg-db` aceita
//! (`ImportedCard`), e agrupar a escrita em lotes transacionais.
use std::path::Path;

use mtg_db::{CardStore, ImportedCard, Printing};

use crate::compile::Compiled;
use crate::scryfall::ScryfallCard;
use crate::ImportError;

/// Quantas cartas por transação. Uma transação só para o bulk inteiro seria
/// mais rápida ainda, mas mantém 32 mil registros vivos na memória do SQLite
/// e não deixa nada gravado se a carga cair no meio; 2 mil fecha o commit a
/// cada poucos décimos de segundo e o custo de fsync some no WAL.
pub const BATCH_SIZE: usize = 2_000;

pub struct ImportStore {
    inner: CardStore,
    pending: Vec<ImportedCard>,
    written: usize,
    /// Fila separada porque impressão e carta vêm de bulks diferentes e nunca
    /// são carregadas na mesma passada: `oracle_cards` traz regra,
    /// `default_cards` traz arte.
    pending_printings: Vec<Printing>,
    printings_written: usize,
}

impl ImportStore {
    /// Abre (e cria, se preciso) o banco do catálogo, já migrado.
    pub fn open(path: &Path) -> Result<ImportStore, ImportError> {
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent)
                    .map_err(|e| ImportError::Io { path: parent.display().to_string(), source: e })?;
            }
        }
        ImportStore::from_store(CardStore::open(path)?)
    }

    pub fn open_in_memory() -> Result<ImportStore, ImportError> {
        ImportStore::from_store(CardStore::open_in_memory()?)
    }

    fn from_store(inner: CardStore) -> Result<ImportStore, ImportError> {
        inner.tune_for_bulk_write()?;
        Ok(ImportStore {
            inner,
            pending: Vec::with_capacity(BATCH_SIZE),
            written: 0,
            pending_printings: Vec::new(),
            printings_written: 0,
        })
    }

    /// Enfileira uma impressão; grava sozinho quando o lote enche.
    pub fn push_printing(&mut self, printing: Printing) -> Result<(), ImportError> {
        self.pending_printings.push(printing);
        if self.pending_printings.len() >= BATCH_SIZE {
            self.flush_printings()?;
        }
        Ok(())
    }

    pub fn flush_printings(&mut self) -> Result<(), ImportError> {
        if self.pending_printings.is_empty() {
            return Ok(());
        }
        self.printings_written += self.inner.import_printings(&self.pending_printings)?;
        self.pending_printings.clear();
        Ok(())
    }

    pub fn printings_written(&self) -> usize {
        self.printings_written
    }

    /// Ver [`mtg_db::CardStore::prune_printings_except`] — só vale para carga
    /// completa, nunca depois de `--limit`.
    pub fn prune_printings_stale(&self, seen: &[String]) -> Result<usize, ImportError> {
        Ok(self.inner.prune_printings_except(seen)?)
    }

    /// Quantas impressões o banco guarda no total, incluindo cargas anteriores.
    pub fn printing_count(&self) -> Result<u64, ImportError> {
        Ok(self.inner.printing_count()?)
    }

    /// Enfileira uma carta; grava sozinho quando o lote enche.
    pub fn push(&mut self, card: ImportedCard) -> Result<(), ImportError> {
        self.pending.push(card);
        if self.pending.len() >= BATCH_SIZE {
            self.flush()?;
        }
        Ok(())
    }

    /// Grava o lote pendente em UMA transação e esvazia a fila.
    pub fn flush(&mut self) -> Result<(), ImportError> {
        if self.pending.is_empty() {
            return Ok(());
        }
        self.written += self.inner.import_cards(&self.pending)?;
        self.pending.clear();
        Ok(())
    }

    /// Linhas de fato escritas até agora. A diferença para o número de cartas
    /// enfileiradas são as homônimas de carta curada em Lua, que `mtg-db`
    /// recusa de propósito para não estragar a IR escrita à mão.
    pub fn written(&self) -> usize {
        self.written
    }

    pub fn set_meta(&self, key: &str, value: &str) -> Result<(), ImportError> {
        self.inner.set_meta(key, value)?;
        Ok(())
    }

    pub fn meta(&self, key: &str) -> Result<Option<String>, ImportError> {
        Ok(self.inner.meta(key)?)
    }

    /// Remove do banco as cartas importadas que esta carga não trouxe. Ver
    /// [`mtg_db::CardStore::prune_imported_except`] — só vale para carga
    /// completa, e nunca toca carta curada em Lua.
    pub fn prune_stale(&self, seen: &[String]) -> Result<usize, ImportError> {
        Ok(self.inner.prune_imported_except(seen)?)
    }

    pub fn checkpoint(&self) -> Result<(), ImportError> {
        self.inner.checkpoint()?;
        Ok(())
    }

    /// Ver [`mtg_db::CardStore::oracle_ids_via_forge`] — lido ANTES da carga.
    pub fn oracle_ids_via_forge(&self) -> Result<std::collections::HashSet<String>, ImportError> {
        Ok(self.inner.oracle_ids_via_forge()?)
    }

    /// Jogáveis por `behavior_source`, no banco inteiro (inclui Lua).
    pub fn jogaveis_por_fonte(&self) -> Result<Vec<(Option<String>, u64)>, ImportError> {
        Ok(self.inner.jogaveis_por_fonte()?)
    }

    /// Total e jogáveis no banco inteiro — inclui as cartas curadas em Lua,
    /// que compartilham a tabela. É de propósito: é este o número que o
    /// servidor vai reportar em `/api/stats`.
    pub fn counts(&self) -> Result<(u64, u64), ImportError> {
        let stats = self.inner.stats()?;
        Ok((stats.total, stats.playable))
    }
}

/// Converte a saída do compilador no registro que `mtg-db` grava.
///
/// **Carta não compilada entra no catálogo, mas sem habilidade nenhuma.** O
/// metadado (nome, custo, linha de tipo, P/T, raridade, coleção, texto de
/// oráculo, arte) é fiel e serve para busca e navegação; a IR parcial que o
/// compilador conseguiu extrair é descartada. Meia habilidade é pior que
/// habilidade nenhuma: uma carta que faz metade do que o texto promete quebra
/// a partida em silêncio, enquanto uma sem comportamento simplesmente não é
/// escalada — `playable = false` a mantém fora de qualquer deck.
pub fn imported_card(card: &ScryfallCard, compiled: Compiled) -> ImportedCard {
    let Compiled {
        mut def,
        playable,
        reason,
        pattern,
        color_identity,
        colors,
        second_pass: _,
        source,
        forge_recusa,
        compiler_reason: _,
        compiler_pattern: _,
        faces,
        custo_cru,
    } = compiled;
    let _ = colors; // já está em `def` (custo de mana + `color_override`).
    // Só faz sentido ler o `cmc` quando o custo não foi lido: no caso normal o
    // valor de mana sai do custo, que é a fonte da verdade.
    let mana_value_cru = custo_cru.as_ref().and(card.cmc).and_then(cmc_gravavel);

    if !playable {
        def.abilities.clear();
        def.spell_effect = None;
        def.spell_targets.clear();
    }

    ImportedCard {
        // `oracle_id` é a chave de identidade da carta no Scryfall. Sem ele a
        // linha não é reimportável de forma idempotente, então o nome serve de
        // último recurso — colide com a carta curada homônima, e nesse caso a
        // curada ganha, que é o comportamento desejado.
        oracle_id: card.oracle_id.clone().unwrap_or_else(|| def.name.clone()),
        def,
        playable,
        unsupported_reason: reason,
        unsupported_pattern: pattern,
        image_art_crop: card.image("art_crop").map(str::to_string),
        image_normal: card.image("normal").map(str::to_string),
        legalities: card
            .legalities
            .as_ref()
            .and_then(|l| serde_json::to_string(l).ok()),
        color_identity: Some(color_identity),
        keywords: card.keywords.as_ref().map(|k| k.join(",")),
        layout: card.layout.clone(),
        // Carta reprovada entra sem face nenhuma, pela mesma razão que perde as
        // habilidades acima: meia carta de duas faces é o mesmo erro silencioso
        // que meia habilidade. O motor lançaria a frente e não saberia o que
        // fazer com o verso, e a partida seguiria como se nada faltasse.
        faces: if playable { faces } else { None },
        // A fonte só existe para quem joga; a recusa do Forge só para quem não.
        behavior_source: playable.then(|| source.rotulo().to_string()),
        forge_recusa: if playable { None } else { forge_recusa },
        mana_cost_cru: custo_cru,
        mana_value_cru,
    }
}

/// Por que uma linha do Scryfall não vira impressão.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SemImpressao {
    /// Sem `id` ou sem nome: não há o que gravar nem o que atualizar depois.
    SemIdentidade,
    /// Sem imagem em `https://`: renderizaria um buraco na galeria de artes.
    SemArte,
}

/// A linha do Scryfall como impressão (`printings`), para a galeria de artes.
/// É a mesma conversão do `mtg-import printings` e das cartas novas do app.
pub fn impressao(card: &ScryfallCard) -> Result<Printing, SemImpressao> {
    let (Some(printing_id), Some(name)) = (card.id.clone(), card.name.clone()) else {
        return Err(SemImpressao::SemIdentidade);
    };
    let image_art_crop = imagem_https(card.image("art_crop"));
    let image_normal = imagem_https(card.image("normal"));
    if image_art_crop.is_none() && image_normal.is_none() {
        return Err(SemImpressao::SemArte);
    }
    Ok(Printing {
        printing_id,
        oracle_id: card.oracle_id.clone(),
        name,
        set_code: card.set.clone().unwrap_or_default().to_uppercase(),
        set_name: card.set_name.clone().unwrap_or_default(),
        collector_num: card.collector_number.clone().unwrap_or_default(),
        released_at: card.released_at.clone(),
        frame_effects: lista_em_texto(card.frame_effects.as_deref()),
        promo: card.promo.unwrap_or(false),
        image_art_crop,
        image_normal,
        artist: card.effective_artist().map(str::to_string),
        finishes: lista_em_texto(card.finishes.as_deref()),
        promo_types: lista_em_texto(card.promo_types.as_deref()),
    })
}

/// Só aceita URL de imagem em `https://`.
///
/// A URL vem de JSON de terceiro e termina num `<img src>` da interface.
/// Nenhum esquema exótico é explorável pelo caminho de hoje — React escapa
/// atributo e navegador não roda `javascript:` em `img` —, mas barrar na
/// ingestão elimina a classe inteira na fonte, em vez de depender do
/// comportamento atual do navegador continuar valendo.
fn imagem_https(url: Option<&str>) -> Option<String> {
    url.filter(|u| u.starts_with("https://")).map(str::to_string)
}

/// Lista do Scryfall na forma que `printings` guarda: separada por vírgula, e
/// `None` quando vem vazia ou ausente — lista vazia gravada como `""` faria a
/// interface ler "existe, mas sem acabamento nenhum", que é outra afirmação.
fn lista_em_texto(lista: Option<&[String]>) -> Option<String> {
    lista.filter(|v| !v.is_empty()).map(|v| v.join(","))
}

/// `cmc` do Scryfall como inteiro gravável em `mana_value`.
///
/// O valor vem de arquivo externo: `NaN`, negativo e absurdo viram `None` (e
/// a coluna fica com o valor do custo lido, 0). A fração some para baixo — a
/// meia-mana das cartas Un ({HW}, cmc 0.5) vale 0 na coluna inteira.
fn cmc_gravavel(cmc: f64) -> Option<i64> {
    if !cmc.is_finite() || cmc < 0.0 || cmc > f64::from(u32::MAX) {
        return None;
    }
    // `as` seguro: o valor é finito e está em [0, u32::MAX], que cabe em i64
    // sem perda; `floor` já tirou a fração, então nada é truncado em silêncio.
    Some(cmc.floor() as i64)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]
    use super::*;
    use crate::compile::compile_card;

    /// JSON mínimo de carta do Scryfall. Entrada hostil de propósito: campo
    /// faltando não pode virar panic em lugar nenhum do caminho.
    fn scryfall(name: &str, oracle_id: &str, text: &str) -> ScryfallCard {
        let json = serde_json::json!({
            "oracle_id": oracle_id,
            "name": name,
            "mana_cost": "{1}{G}",
            "cmc": 2.0,
            "type_line": "Creature — Elf Druid",
            "oracle_text": text,
            "power": "1",
            "toughness": "1",
            "colors": ["G"],
            "color_identity": ["G"],
            "keywords": ["Trample"],
            "rarity": "common",
            "set": "tst",
            "collector_number": "1",
            "layout": "normal",
            "legalities": {"standard": "legal"},
        });
        serde_json::from_value(json).expect("carta de teste tem de desserializar")
    }

    #[test]
    fn nao_jogavel_entra_no_catalogo_sem_habilidade() {
        // Texto que o compilador não sabe traduzir.
        let card = scryfall(
            "Coisa Estranha",
            "oracle-1",
            "Whenever a player casts a spell with a converted mana cost equal to \
             the number of cards in your graveyard, scry 7 and then rearrange fate.",
        );
        let record = imported_card(&card, compile_card(&card, 0));

        assert!(!record.playable, "texto sem IR não pode virar carta jogável");
        assert!(record.unsupported_reason.is_some(), "motivo tem de ser preenchido");
        assert!(record.def.abilities.is_empty(), "IR parcial não pode ficar na carta");
        assert!(record.def.spell_effect.is_none());
        // ... mas o metadado continua fiel, que é o que faz a carta navegável.
        assert_eq!(record.def.name, "Coisa Estranha");
        assert_eq!(record.def.set_code, "tst");
        assert_eq!(record.def.power, Some(1));
        assert_eq!(record.def.mana_value(), 2);
        assert!(!record.def.oracle_text.is_empty());
        assert_eq!(record.color_identity.as_deref(), Some("G"));
        assert_eq!(record.keywords.as_deref(), Some("Trample"));
        assert_eq!(record.layout.as_deref(), Some("normal"));
    }

    /// Carta cujo custo o léxico não lê. Antes ela ia para o banco com custo
    /// vazio e valor de mana 0, calada; agora vai com o texto cru do Scryfall.
    fn custo_ilegivel(oracle_id: &str, cost: &str, cmc: serde_json::Value) -> ScryfallCard {
        let json = serde_json::json!({
            "oracle_id": oracle_id,
            "name": format!("Carta {oracle_id}"),
            "mana_cost": cost,
            "cmc": cmc,
            "type_line": "Creature — Human",
            "oracle_text": "",
            "power": "1",
            "toughness": "1",
            "rarity": "common",
            "set": "tst",
            "collector_number": "1",
            "layout": "normal",
        });
        serde_json::from_value(json).expect("carta de teste tem de desserializar")
    }

    #[test]
    fn custo_que_o_lexico_nao_le_grava_o_custo_cru_e_o_cmc() {
        let mut store = ImportStore::open_in_memory().expect("abrir");
        let casos = [
            // Entrada típica: um custo que o léxico não sabe ler.
            ("o-gleemax", "{1000000}", serde_json::json!(1000000.0), 1_000_000),
            // Bordas: meia-mana (cmc fracionário) e cmc ausente ou negativo.
            ("o-meia", "{HW}", serde_json::json!(0.5), 0),
            ("o-sem-cmc", "{HW}", serde_json::Value::Null, 0),
            ("o-negativo", "{HW}", serde_json::json!(-3.0), 0),
        ];
        for (id, cost, cmc, _) in &casos {
            let card = custo_ilegivel(id, cost, cmc.clone());
            let record = imported_card(&card, compile_card(&card, 0));
            assert!(!record.playable, "{id}: custo ilegível não pode virar jogável");
            assert!(record.unsupported_reason.is_some(), "{id}: o motivo tem de ficar gravado");
            store.push(record).expect("push");
        }
        store.flush().expect("flush");
        for (id, cost, _, mv) in &casos {
            let detail = store.inner.find_by_oracle_id(id).expect("ler").expect("existe");
            assert_eq!(detail.summary.mana_cost, *cost, "{id}: custo cru, não vazio");
            assert_eq!(detail.summary.mana_value, *mv, "{id}: valor de mana do cmc");
        }
    }

    #[test]
    fn lote_grava_no_banco_do_servidor() {
        let mut store = ImportStore::open_in_memory().expect("abrir");
        for i in 0..(BATCH_SIZE + 5) {
            let card = scryfall(&format!("Carta {i:05}"), &format!("oracle-{i:05}"), "Trample");
            store.push(imported_card(&card, compile_card(&card, i as u32))).expect("push");
        }
        // O lote cheio já foi gravado sozinho; o resto sai no flush.
        assert_eq!(store.written(), BATCH_SIZE, "lote cheio tem de gravar sozinho");
        store.flush().expect("flush");
        assert_eq!(store.written(), BATCH_SIZE + 5);

        let (total, _playable) = store.counts().expect("contar");
        assert_eq!(total, BATCH_SIZE as u64 + 5);
    }

    #[test]
    fn reimportar_nao_duplica() {
        let mut store = ImportStore::open_in_memory().expect("abrir");
        for _ in 0..2 {
            for i in 0..10 {
                let card = scryfall(&format!("Carta {i}"), &format!("oracle-{i}"), "Trample");
                store.push(imported_card(&card, compile_card(&card, i))).expect("push");
            }
            store.flush().expect("flush");
        }
        assert_eq!(store.counts().expect("contar").0, 10, "oracle_id repetido é update");
    }

    #[test]
    fn meta_round_trip() {
        let store = ImportStore::open_in_memory().expect("abrir");
        assert_eq!(store.meta("bulk_updated_at").expect("ler"), None);
        store.set_meta("bulk_updated_at", "2026-08-18").expect("gravar");
        assert_eq!(
            store.meta("bulk_updated_at").expect("ler"),
            Some("2026-08-18".to_string())
        );
    }
}
