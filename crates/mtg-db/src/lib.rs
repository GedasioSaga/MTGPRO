//! Persistência do catálogo de cartas e de decks.
//!
//! SQLite embutido (rusqlite "bundled") guarda duas cópias de cada carta:
//! colunas soltas (indexáveis, usadas por `search`) e uma coluna `definition`
//! com o `CardDef` inteiro em JSON, que é a fonte da verdade ao carregar —
//! assim um campo novo em `CardDef` nunca é perdido por esquecimento de
//! coluna. O schema evita sintaxe exclusiva do SQLite (além de
//! AUTOINCREMENT) para poder migrar para PostgreSQL depois.
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use mtg_core::{CardDatabase, CardDef, CardType, Color, ColorSet, FaceSet, ManaSymbol, Rarity};
use rusqlite::{params, params_from_iter, Connection, OpenFlags, OptionalExtension, ToSql};

mod extra;
pub use extra::{ExtraAplicado, SetExtra};

/// Variável que aponta o arquivo do catálogo. `:memory:` roda sem tocar disco.
pub const DB_PATH_ENV: &str = "MTG_DB_PATH";
/// Caminho usado quando `MTG_DB_PATH` não está definida.
pub const DEFAULT_DB_PATH: &str = "data/catalog.db";

/// Onde vive o catálogo — **a mesma resposta para o importador e para o
/// servidor**.
///
/// Existia um caminho por binário (`./catalog.sqlite` no importador,
/// `data/catalog.db` no servidor), e o resultado era importar 32 mil cartas
/// para um arquivo que ninguém lia. A resolução mora aqui, num crate do qual
/// os dois dependem, justamente para não haver duas respostas.
pub fn default_db_path() -> PathBuf {
    std::env::var(DB_PATH_ENV).map(PathBuf::from).unwrap_or_else(|_| PathBuf::from(DEFAULT_DB_PATH))
}

#[derive(Debug, thiserror::Error)]
pub enum DbError {
    #[error("erro de SQLite: {0}")]
    Sqlite(#[from] rusqlite::Error),
    #[error("erro de serialização JSON: {0}")]
    Serde(#[from] serde_json::Error),
    #[error("deck não encontrado: {0}")]
    DeckNotFound(String),
    /// Paginação com número que não cabe no `INTEGER` do SQLite.
    #[error("valor fora da faixa: {0}")]
    ForaDaFaixa(String),
    /// Caminho que o SQLite não recebe (fora de UTF-8).
    #[error("caminho inválido para o SQLite: {0}")]
    Caminho(String),
}

/// `usize` de paginação como o `INTEGER` (i64) do SQLite. Acima de `i64::MAX`
/// é erro: o `as i64` de antes virava negativo, e o SQLite lê OFFSET negativo
/// como zero e LIMIT negativo como "sem limite" — página errada, calada.
fn inteiro_sqlite(valor: usize, campo: &str) -> Result<i64, DbError> {
    i64::try_from(valor)
        .map_err(|_| DbError::ForaDaFaixa(format!("{campo} = {valor} não cabe num inteiro do SQLite")))
}

/// Como comparar as cores pedidas com a cor impressa da carta.
///
/// São os quatro modos do Scryfall, e a diferença entre eles é a única coisa
/// que separa "quero algo azul" de "quero exatamente Azul-Vermelho". Todos
/// saem de aritmética sobre `colors_mask`, que já é bitmask — nenhum índice
/// novo, nenhuma tabela nova.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ColorMode {
    /// A carta tem **alguma** das cores pedidas. É o padrão histórico.
    #[default]
    Intersects,
    /// A carta tem **exatamente** estas cores, nem mais nem menos.
    Exactly,
    /// A carta tem **todas** estas, e pode ter outras.
    Including,
    /// A carta não tem nenhuma cor **fora** desta lista (incolor entra).
    AtMost,
}

/// Filtro de busca no catálogo. Todo campo `None` é ignorado.
#[derive(Debug, Clone, Default)]
pub struct CardQuery {
    /// Casa contra nome ou texto de oráculo (substring, sem diferenciar caixa).
    pub text: Option<String>,
    /// Casa **só** contra o texto de regras, deixando o nome de fora.
    ///
    /// Existe separado de `text` porque as duas perguntas são diferentes:
    /// procurar "flying" em `text` traz *Flying Men* e *Flying Crane Technique*
    /// pelo nome, que não é o que quem procura habilidade quer. É a distinção
    /// entre a caixa de busca e o campo `o:` do Scryfall.
    pub oracle: Option<String>,
    /// Cores a casar. Como casar é decidido por [`ColorMode`].
    pub colors: Option<Vec<Color>>,
    /// Como comparar `colors` com a cor da carta.
    pub color_mode: ColorMode,
    /// Custo de mana impresso, casado por substring (`{W}{W}` acha `{2}{W}{W}`).
    pub mana_cost: Option<String>,
    /// Substring da linha de tipo — é o que alcança **subtipo** ("Dragon",
    /// "Equipment"), que não cabe em `types` porque `CardType` só tem os tipos
    /// maiores.
    pub type_text: Option<String>,
    /// Raridade exata, sem diferenciar caixa.
    pub rarity: Option<String>,
    /// Cartas que têm ao menos um destes tipos.
    pub types: Option<Vec<CardType>>,
    pub mana_value_max: Option<u32>,
    /// Custo de mana convertido exato.
    pub mana_value: Option<u32>,
    /// Código de coleção, sem diferenciar caixa.
    pub set_code: Option<String>,
    /// `Some(true)` = só o que o motor sabe jogar; `Some(false)` = só o resto.
    pub playable: Option<bool>,
    pub limit: usize,
    pub offset: usize,
}

/// Carta pronta para inserção em lote vinda de fonte externa (Scryfall).
///
/// `def` carrega sempre o metadado — nome, custo, tipos, raridade. As
/// habilidades dentro dele só são fiéis quando `playable` é verdadeiro; para
/// carta não compilada elas ficam vazias de propósito, porque IR parcial no
/// motor é pior que carta ausente.
#[derive(Debug, Clone)]
pub struct ImportedCard {
    pub oracle_id: String,
    pub def: CardDef,
    pub playable: bool,
    /// Por que não deu para compilar (frase legível, para a UI).
    pub unsupported_reason: Option<String>,
    /// Trecho do oracle text que derrubou a compilação — é o que agrupa o
    /// relatório de cobertura por padrão faltante.
    pub unsupported_pattern: Option<String>,
    pub image_art_crop: Option<String>,
    pub image_normal: Option<String>,
    /// JSON cru do mapa de legalidades do Scryfall.
    pub legalities: Option<String>,
    /// Identidade de cor em letras WUBRG. Não sai de `def`: identidade inclui
    /// cor citada no texto, que o custo de mana não revela.
    pub color_identity: Option<String>,
    /// Palavras-chave do Scryfall, separadas por vírgula. Vale para a carta
    /// não jogável também — é o que dá para filtrar sem IR compilada.
    pub keywords: Option<String>,
    /// Layout impresso (`normal`, `split`, `transform`, ...). É o que explica
    /// por que boa parte do catálogo não é jogável.
    pub layout: Option<String>,
    /// Faces alternativas compiladas, quando a carta tem mais de uma. `None`
    /// para carta de uma face — que é a esmagadora maioria.
    pub faces: Option<FaceSet>,
    /// De onde veio o comportamento (`compilador`, `compilador-2a`, `forge`);
    /// `None` quando a carta não é jogável. `lua` só `seed_from` grava.
    pub behavior_source: Option<String>,
    /// Motivo da recusa do tradutor do Forge, quando a carta continua não
    /// jogável e o Forge foi consultado.
    pub forge_recusa: Option<String>,
    /// Custo impresso cru do Scryfall, quando o importador não conseguiu ler
    /// o custo. Vai para `mana_cost_text` no lugar do custo vazio de `def`.
    pub mana_cost_cru: Option<String>,
    /// `cmc` do Scryfall no mesmo caso, para `mana_value`.
    pub mana_value_cru: Option<i64>,
}

/// Uma linha do gabarito do portão do Forge: carta jogável por Lua ou pelo
/// compilador, com o `definition` cru (o portão desserializa e compara).
#[derive(Debug, Clone)]
pub struct LinhaGabarito {
    pub name: String,
    pub oracle_text: String,
    pub behavior_source: String,
    pub definition: String,
    pub faces: bool,
}

/// Linha de catálogo para listagem — o que a UI precisa sem pagar o parse do
/// `CardDef` inteiro. Com página de 200 isso é a diferença entre KB e MB.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct CardSummary {
    pub oracle_id: Option<String>,
    pub name: String,
    pub mana_cost: String,
    pub mana_value: u32,
    pub colors: Vec<String>,
    pub type_line: String,
    pub power: Option<i32>,
    pub toughness: Option<i32>,
    pub rarity: String,
    pub set_code: String,
    pub oracle_text: String,
    pub playable: bool,
    pub unsupported_reason: Option<String>,
    pub unsupported_pattern: Option<String>,
    pub image_art_crop: Option<String>,
    pub image_normal: Option<String>,
}

/// Carta única: resumo mais o `CardDef` completo (a IR que o motor executa).
#[derive(Debug, Clone, serde::Serialize)]
pub struct CardDetail {
    #[serde(flatten)]
    pub summary: CardSummary,
    pub legalities: Option<String>,
    pub color_identity: Option<String>,
    pub keywords: Option<String>,
    pub layout: Option<String>,
    pub imported_at: Option<String>,
    pub definition: CardDef,
}

/// Carta resolvida por nome, com o que basta para validar um deck.
///
/// Existe entre `CardSummary` e `CardDetail` porque o editor de deck precisa de
/// duas colunas que a listagem não traz — `legalities` e `color_identity`, sem
/// as quais não dá para dizer se a lista é legal nem qual é a identidade de cor
/// do Commander — e não precisa de `definition`, que é a IR inteira do motor:
/// num lote de cem nomes aquilo seriam megabytes de JSON que ninguém lê.
#[derive(Debug, Clone, serde::Serialize)]
pub struct CardBrief {
    #[serde(flatten)]
    pub summary: CardSummary,
    pub legalities: Option<String>,
    pub color_identity: Option<String>,
    /// Layout impresso do Scryfall (`transform`, `adventure`, `split`...). É o
    /// que diz à mesa que a carta tem outra face para mostrar. `None` em carta
    /// curada em Lua, que não passou pelo importador. O catálogo guarda uma
    /// imagem só por carta (a da frente), então não há imagem por face aqui.
    pub layout: Option<String>,
}

/// Uma impressão: a mesma carta numa edição e arte específicas.
///
/// Só dado de apresentação. Nada aqui influencia regra — `mtg-core` não conhece
/// este tipo, e não deve passar a conhecer. Ver `docs/DECK_EDITOR.md`.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct Printing {
    /// `id` do Scryfall, que identifica a impressão física.
    pub printing_id: String,
    /// `None` para impressão ligada só por nome (catálogo curado em Lua).
    pub oracle_id: Option<String>,
    pub name: String,
    pub set_code: String,
    pub set_name: String,
    pub collector_num: String,
    pub released_at: Option<String>,
    /// `showcase`, `extendedart`, `borderless`… separados por vírgula.
    pub frame_effects: Option<String>,
    pub promo: bool,
    pub image_art_crop: Option<String>,
    pub image_normal: Option<String>,
    pub artist: Option<String>,
    /// Acabamentos em que esta impressão EXISTE no papel, na ordem do Scryfall:
    /// `nonfoil`, `foil`, `etched`, separados por vírgula. É o que a interface
    /// oferece na troca de arte — oferecer um foil que a impressão nunca teve
    /// seria inventar carta. `None` em banco carregado antes desta coluna (a
    /// interface trata como "não sei", não como "não tem").
    pub finishes: Option<String>,
    /// `promo_types` do Scryfall, separados por vírgula. Além de promo de
    /// evento, é AQUI que o Scryfall diz qual é o foil especial da impressão
    /// (`galaxyfoil`, `surgefoil`, `textured`…): o `foil` de `finishes` de uma
    /// impressão `galaxyfoil` É o galaxy foil. Vai cru porque o mapa de tipo
    /// para estilo é decisão visual do cliente, não do catálogo.
    pub promo_types: Option<String>,
}

/// Uma coleção onde a carta saiu, e quantas impressões ela tem lá.
///
/// É o índice que torna uma carta muito reimpressa navegável: Forest tem 948
/// impressões, e rolar 948 miniaturas para achar a arte de uma coleção
/// específica não é navegação, é sorte. Coleção e ano são a chave que o jogador
/// de fato lembra — é assim que a coleção do Magic Online é organizada.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct PrintingSet {
    pub set_code: String,
    pub set_name: String,
    /// Lançamento da coleção — a data da impressão mais antiga dela.
    pub released_at: Option<String>,
    pub count: u64,
}

/// As impressões devolvidas, quantas existem ao todo e o índice de coleções.
///
/// `total` conta o que casou com o **recorte pedido** (com `set_code`, só
/// aquela coleção). O total geral da carta é a soma de `sets`, que nunca é
/// recortado — é o que permite a interface dizer "60 de 948" em vez de fingir
/// que mostrou tudo. Galeria que corta em silêncio mente sobre a coleção.
#[derive(Debug, Clone, serde::Serialize)]
pub struct PrintingPage {
    pub total: u64,
    pub items: Vec<Printing>,
    pub sets: Vec<PrintingSet>,
}

/// Página de busca. `total` é a contagem sem `limit`/`offset` — é o que
/// permite ao cliente saber quantas páginas existem.
#[derive(Debug, Clone, serde::Serialize)]
pub struct CardPage {
    pub total: u64,
    pub limit: usize,
    pub offset: usize,
    pub items: Vec<CardSummary>,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct SetCount {
    pub set_code: String,
    pub total: u64,
    pub playable: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct CatalogStats {
    pub total: u64,
    pub playable: u64,
    pub unsupported: u64,
    /// Ordenado por `set_code` — saída determinística, nunca ordem de hash.
    pub by_set: Vec<SetCount>,
}

pub struct CardStore {
    conn: Connection,
}

impl CardStore {
    pub fn open(path: &Path) -> Result<CardStore, DbError> {
        let conn = Connection::open(path)?;
        let store = CardStore { conn };
        store.init_connection()?;
        store.migrate()?;
        Ok(store)
    }

    /// Abre um banco que JÁ existe só para leitura: não migra nem semeia, e
    /// qualquer escrita por esta conexão falha no SQLite em vez de passar.
    /// É o que deixa o servidor ter várias conexões de consulta no mesmo
    /// arquivo sem disputar o lock de escrita — quem migra e semeia é a
    /// conexão de [`CardStore::open`], aberta antes.
    pub fn open_read_only(path: &Path) -> Result<CardStore, DbError> {
        let conn = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        Ok(CardStore { conn })
    }

    pub fn open_in_memory() -> Result<CardStore, DbError> {
        let conn = Connection::open_in_memory()?;
        let store = CardStore { conn };
        store.init_connection()?;
        store.migrate()?;
        Ok(store)
    }

    fn init_connection(&self) -> Result<(), DbError> {
        // deck_cards referencia decks por nome — cascata evita registro órfão
        // quando um deck é reescrito.
        self.conn.pragma_update(None, "foreign_keys", true)?;
        Ok(())
    }

    /// Cria as tabelas e índices se ainda não existirem. Idempotente.
    pub fn migrate(&self) -> Result<(), DbError> {
        self.conn.execute_batch(
            r#"
            CREATE TABLE IF NOT EXISTS cards (
                id              INTEGER PRIMARY KEY AUTOINCREMENT,
                name            TEXT NOT NULL UNIQUE,
                mana_cost_text  TEXT NOT NULL,
                mana_value      INTEGER NOT NULL,
                colors_mask     INTEGER NOT NULL,
                types_mask      INTEGER NOT NULL,
                type_line_text  TEXT NOT NULL,
                power           INTEGER,
                toughness       INTEGER,
                rarity          TEXT NOT NULL,
                set_code        TEXT NOT NULL,
                art_key         TEXT,
                oracle_text     TEXT NOT NULL,
                definition      TEXT NOT NULL
            );
            CREATE INDEX IF NOT EXISTS idx_cards_name ON cards(name);
            CREATE INDEX IF NOT EXISTS idx_cards_mana_value ON cards(mana_value);
            CREATE INDEX IF NOT EXISTS idx_cards_colors_mask ON cards(colors_mask);
            CREATE INDEX IF NOT EXISTS idx_cards_types_mask ON cards(types_mask);
            CREATE INDEX IF NOT EXISTS idx_cards_oracle_text ON cards(oracle_text);

            CREATE TABLE IF NOT EXISTS decks (
                name        TEXT PRIMARY KEY,
                description TEXT,
                colors      TEXT
            );
            CREATE TABLE IF NOT EXISTS deck_cards (
                deck_name TEXT NOT NULL REFERENCES decks(name) ON DELETE CASCADE,
                card_name TEXT NOT NULL,
                quantity  INTEGER NOT NULL,
                PRIMARY KEY (deck_name, card_name)
            );

            -- Procedência da carga: qual bulk do Scryfall, de que data. Fica no
            -- mesmo arquivo do catálogo porque descreve exatamente as linhas
            -- deste arquivo; em banco separado envelheceria sem ninguém notar.
            CREATE TABLE IF NOT EXISTS catalog_meta (
                key   TEXT PRIMARY KEY,
                value TEXT NOT NULL
            );

            -- Impressões: a MESMA carta em edições e artes diferentes.
            --
            -- Existe separada de `cards` porque as duas respondem a perguntas
            -- diferentes. `cards` tem uma linha por REGRA (`oracle_id` único), e
            -- é dela que o motor vive: duas impressões de Lightning Bolt jogam
            -- idêntico, e contá-las como cartas distintas quebraria a regra de
            -- 4 cópias e o singleton do Commander. `printings` tem uma linha por
            -- ARTE, e é dela que a interface vive.
            --
            -- Nenhuma coluna de regra aqui, de propósito: `mtg-core` nunca lê
            -- esta tabela. Ver `docs/DECK_EDITOR.md`.
            CREATE TABLE IF NOT EXISTS printings (
                printing_id    TEXT PRIMARY KEY,
                oracle_id      TEXT,
                -- O nome duplica `cards.name` de propósito: carta curada em Lua
                -- entra sem `oracle_id`, e sem esta coluna as impressões dela
                -- ficariam inalcançáveis. É a única ponte que funciona para as
                -- duas origens do catálogo.
                name           TEXT NOT NULL,
                set_code       TEXT NOT NULL,
                set_name       TEXT NOT NULL,
                collector_num  TEXT NOT NULL,
                released_at    TEXT,
                frame_effects  TEXT,
                promo          INTEGER NOT NULL DEFAULT 0,
                image_art_crop TEXT,
                image_normal   TEXT,
                artist         TEXT
            );
            CREATE INDEX IF NOT EXISTS idx_printings_oracle ON printings(oracle_id);
            CREATE INDEX IF NOT EXISTS idx_printings_name ON printings(name);
            "#,
        )?;
        self.add_import_columns()?;
        self.add_printing_columns()?;
        // Índices criados depois das colunas — `oracle_id` e `playable` só
        // existem a partir de `add_import_columns`.
        self.conn.execute_batch(
            r#"
            CREATE UNIQUE INDEX IF NOT EXISTS idx_cards_oracle_id ON cards(oracle_id);
            CREATE INDEX IF NOT EXISTS idx_cards_playable ON cards(playable);
            CREATE INDEX IF NOT EXISTS idx_cards_set_code ON cards(set_code);
            CREATE INDEX IF NOT EXISTS idx_cards_playable_name ON cards(playable, name);
            "#,
        )?;
        // Linha sem `oracle_id` é carta curada em Lua por construção (é o que
        // `seed_from` grava). Bancos de antes da coluna `behavior_source`
        // ganham o rótulo aqui; idempotente porque só toca o NULL.
        self.conn.execute(
            "UPDATE cards SET behavior_source = 'lua'
             WHERE oracle_id IS NULL AND playable AND behavior_source IS NULL",
            [],
        )?;
        Ok(())
    }

    /// Colunas do catálogo amplo (Scryfall) acrescentadas à tabela original.
    ///
    /// `ALTER TABLE ADD COLUMN` não é idempotente no SQLite — repetir dá erro
    /// de coluna duplicada —, então a lista é filtrada pelo que `PRAGMA
    /// table_info` já reporta. Nenhum `DROP`, nenhum `CREATE TABLE ... AS`:
    /// o catálogo Lua já gravado tem de sobreviver à migração.
    ///
    /// `oracle_id` entra sem `UNIQUE` porque o SQLite proíbe restrição de
    /// unicidade em `ADD COLUMN`; a unicidade vem do índice criado em
    /// `migrate`, que trata NULLs como distintos — exatamente o que se quer,
    /// já que carta curada em Lua não tem `oracle_id`.
    fn add_import_columns(&self) -> Result<(), DbError> {
        const COLUMNS: [(&str, &str); 14] = [
            ("oracle_id", "TEXT"),
            ("playable", "BOOLEAN NOT NULL DEFAULT 1"),
            ("unsupported_reason", "TEXT"),
            ("unsupported_pattern", "TEXT"),
            ("image_art_crop", "TEXT"),
            ("image_normal", "TEXT"),
            ("legalities", "TEXT"),
            ("imported_at", "TEXT"),
            // As três abaixo vieram da tabela `scryfall_cards`, que o
            // importador mantinha em paralelo: são o único dado do Scryfall
            // que não se reconstrói a partir de `definition`.
            ("color_identity", "TEXT"),
            ("keywords", "TEXT"),
            ("layout", "TEXT"),
            // Faces alternativas em JSON. Separada de `definition` porque
            // `definition` é um `CardDef`, e um `CardDef` é UMA face: as outras
            // moram no catálogo, presas ao id da carta. Sem esta coluna a carta
            // de duas faces voltaria do banco só com a frente — jogando metade
            // do que está impresso, em silêncio.
            ("faces", "TEXT"),
            // De onde veio o comportamento da linha jogável: `lua`,
            // `compilador`, `compilador-2a` ou `forge`; NULL quando não é
            // jogável. É o que prova que o Forge nunca passa na frente.
            ("behavior_source", "TEXT"),
            // Por que o tradutor do Forge recusou, quando a carta continua não
            // jogável. Agregado, é o ranking vivo do que construir no IR.
            ("forge_recusa", "TEXT"),
        ];

        let existing = self.column_names("cards")?;
        for (name, decl) in COLUMNS {
            if existing.iter().any(|c| c == name) {
                continue;
            }
            // `name` e `decl` são literais desta constante, nunca entrada
            // externa — não há caminho de injeção aqui, e DDL do SQLite não
            // aceita placeholder para identificador.
            self.conn.execute_batch(&format!("ALTER TABLE cards ADD COLUMN {name} {decl}"))?;
        }
        Ok(())
    }

    /// Colunas acrescentadas a `printings` depois da primeira carga.
    ///
    /// Mesmo cuidado de `add_import_columns`: filtra pelo que `PRAGMA
    /// table_info` já reporta, porque `ADD COLUMN` repetido é erro no SQLite.
    /// Linhas antigas ficam com `NULL` até a próxima `mtg-import printings`, e
    /// `NULL` aqui quer dizer "o catálogo não sabe", nunca "não existe".
    fn add_printing_columns(&self) -> Result<(), DbError> {
        const COLUMNS: [(&str, &str); 2] = [("finishes", "TEXT"), ("promo_types", "TEXT")];
        let existing = self.column_names("printings")?;
        for (name, decl) in COLUMNS {
            if existing.iter().any(|c| c == name) {
                continue;
            }
            // Literais desta constante, nunca entrada externa (ver
            // `add_import_columns`).
            self.conn.execute_batch(&format!("ALTER TABLE printings ADD COLUMN {name} {decl}"))?;
        }
        Ok(())
    }

    fn column_names(&self, table: &str) -> Result<Vec<String>, DbError> {
        let mut stmt = self.conn.prepare("SELECT name FROM pragma_table_info(?1)")?;
        let rows = stmt.query_map(params![table], |row| row.get::<_, String>(0))?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r?);
        }
        Ok(out)
    }

    /// Insere ou atualiza cada carta do banco em memória. Idempotente por nome.
    ///
    /// **Colisão de nome: a carta curada em Lua ganha, sempre.** O servidor
    /// chama isto em toda subida, depois de o importador já ter gravado o
    /// Scryfall; as duas fontes convivem porque a chave é diferente (a curada
    /// não tem `oracle_id`, a importada tem), e só o nome pode colidir. Quem
    /// ganha é a curada porque ela tem IR escrita à mão e testada, enquanto a
    /// importada tem IR derivada de texto — e uma carta que se comporta
    /// diferente do que o teste espera quebra a partida em silêncio.
    ///
    /// Não apaga nada: `INSERT ... ON CONFLICT(name) DO UPDATE` toca só a
    /// linha homônima. As ~32 mil cartas importadas seguem no banco depois de
    /// semear — é o teste `seed_after_import_keeps_both_sources` que garante.
    pub fn seed_from(&self, db: &CardDatabase) -> Result<usize, DbError> {
        let tx = self.conn.unchecked_transaction()?;
        let mut count = 0usize;
        for card in &db.cards {
            let definition = serde_json::to_string(card)?;
            let faces = encode_faces(db.face_set(card.id))?;
            let colors_mask = card.colors().0 as i64;
            let types_mask = type_line_mask(card) as i64;
            tx.execute(
                r#"
                INSERT INTO cards (
                    name, mana_cost_text, mana_value, colors_mask, types_mask,
                    type_line_text, power, toughness, rarity, set_code, art_key,
                    oracle_text, definition, faces, behavior_source, forge_recusa
                ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, 'lua', NULL)
                ON CONFLICT(name) DO UPDATE SET
                    mana_cost_text = excluded.mana_cost_text,
                    mana_value     = excluded.mana_value,
                    colors_mask    = excluded.colors_mask,
                    types_mask     = excluded.types_mask,
                    type_line_text = excluded.type_line_text,
                    power          = excluded.power,
                    toughness      = excluded.toughness,
                    rarity         = excluded.rarity,
                    set_code       = excluded.set_code,
                    art_key        = excluded.art_key,
                    oracle_text    = excluded.oracle_text,
                    definition     = excluded.definition,
                    faces          = excluded.faces,
                    -- Carta curada ganha o nome: a linha volta a ser Lua pura,
                    -- mesmo que o import do Scryfall tenha chegado antes.
                    oracle_id           = NULL,
                    playable            = 1,
                    unsupported_reason  = NULL,
                    unsupported_pattern = NULL,
                    behavior_source     = 'lua',
                    forge_recusa        = NULL
                "#,
                params![
                    card.name,
                    mana_cost_text(card),
                    card.mana_value() as i64,
                    colors_mask,
                    types_mask,
                    card.type_line.render(),
                    card.power,
                    card.toughness,
                    rarity_text(card.rarity),
                    card.set_code,
                    card.art_key,
                    card.oracle_text,
                    definition,
                    faces,
                ],
            )?;
            count += 1;
        }
        tx.commit()?;
        Ok(count)
    }

    /// Grava um lote de cartas importadas em UMA transação.
    ///
    /// Chave de identidade é `oracle_id`, não `name`: reimportar o bulk do
    /// Scryfall atualiza a linha existente em vez de duplicar. Quando o nome
    /// já pertence a uma carta curada em Lua, o `INSERT OR IGNORE` deixa a
    /// carta curada de pé — é a regra de convivência das duas fontes, e ela
    /// vive aqui e não no chamador para não haver duas versões dela.
    ///
    /// Devolve quantas linhas foram de fato escritas (inseridas ou
    /// atualizadas); a diferença para `batch.len()` é o número de cartas do
    /// Scryfall ofuscadas por uma carta Lua de mesmo nome.
    /// Apaga as cartas IMPORTADAS cujo `oracle_id` não está em `keep`.
    ///
    /// Sem isto o catálogo só cresce: quando um filtro de entrada fica mais
    /// estrito, as cartas que ele passou a recusar continuam no banco de cargas
    /// anteriores, e `/api/stats` conta carta que a importação não contou.
    ///
    /// O critério é o conjunto de ids desta carga, não o relógio: `imported_at`
    /// tem resolução de segundo, e duas cargas dentro do mesmo segundo ficariam
    /// indistinguíveis. Conjunto não depende de relógio nenhum, e o resultado é
    /// o mesmo em qualquer máquina.
    ///
    /// **Carta curada em Lua nunca é apagada**: ela não tem `oracle_id`, e é
    /// exatamente esse o filtro. Chamar isto depois de uma carga PARCIAL
    /// (`--limit`) apagaria o resto do catálogo, então quem chama tem de
    /// garantir que a carga foi completa — o importador só chama sem `--limit`.
    pub fn prune_imported_except(&self, keep: &[String]) -> Result<usize, DbError> {
        let tx = self.conn.unchecked_transaction()?;
        tx.execute_batch(
            "CREATE TEMP TABLE IF NOT EXISTS keep_oracle_ids (oracle_id TEXT PRIMARY KEY);
             DELETE FROM keep_oracle_ids;",
        )?;
        {
            let mut ins =
                tx.prepare("INSERT OR IGNORE INTO keep_oracle_ids (oracle_id) VALUES (?1)")?;
            for id in keep {
                ins.execute(params![id])?;
            }
        }
        let removed = tx.execute(
            "DELETE FROM cards
             WHERE oracle_id IS NOT NULL AND oracle_id <> ''
               AND oracle_id NOT IN (SELECT oracle_id FROM keep_oracle_ids)",
            [],
        )?;
        tx.execute_batch("DROP TABLE keep_oracle_ids;")?;
        tx.commit()?;
        Ok(removed)
    }

    pub fn import_cards(&self, batch: &[ImportedCard]) -> Result<usize, DbError> {
        let tx = self.conn.unchecked_transaction()?;
        let mut written = 0usize;
        {
            let mut update = tx.prepare(
                r#"
                UPDATE cards SET
                    name = ?2, mana_cost_text = ?3, mana_value = ?4, colors_mask = ?5,
                    types_mask = ?6, type_line_text = ?7, power = ?8, toughness = ?9,
                    rarity = ?10, set_code = ?11, art_key = ?12, oracle_text = ?13,
                    definition = ?14, playable = ?15, unsupported_reason = ?16,
                    unsupported_pattern = ?17, image_art_crop = ?18, image_normal = ?19,
                    legalities = ?20, imported_at = ?21, color_identity = ?22,
                    keywords = ?23, layout = ?24, faces = ?25,
                    behavior_source = ?26, forge_recusa = ?27
                WHERE oracle_id = ?1
                "#,
            )?;
            let mut insert = tx.prepare(
                r#"
                INSERT OR IGNORE INTO cards (
                    oracle_id, name, mana_cost_text, mana_value, colors_mask,
                    types_mask, type_line_text, power, toughness, rarity, set_code,
                    art_key, oracle_text, definition, playable, unsupported_reason,
                    unsupported_pattern, image_art_crop, image_normal, legalities,
                    imported_at, color_identity, keywords, layout, faces,
                    behavior_source, forge_recusa
                ) VALUES (
                    ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12,
                    ?13, ?14, ?15, ?16, ?17, ?18, ?19, ?20, ?21, ?22, ?23, ?24, ?25,
                    ?26, ?27
                )
                "#,
            )?;

            let now = now_iso8601();
            for card in batch {
                let def = &card.def;
                let definition = serde_json::to_string(def)?;
                let faces = encode_faces(card.faces.as_ref())?;
                let values = params![
                    card.oracle_id,
                    def.name,
                    card.mana_cost_cru.clone().unwrap_or_else(|| mana_cost_text(def)),
                    card.mana_value_cru.unwrap_or_else(|| i64::from(def.mana_value())),
                    def.colors().0 as i64,
                    type_line_mask(def) as i64,
                    def.type_line.render(),
                    def.power,
                    def.toughness,
                    rarity_text(def.rarity),
                    def.set_code,
                    def.art_key,
                    def.oracle_text,
                    definition,
                    card.playable,
                    card.unsupported_reason,
                    card.unsupported_pattern,
                    card.image_art_crop,
                    card.image_normal,
                    card.legalities,
                    now,
                    card.color_identity,
                    card.keywords,
                    card.layout,
                    faces,
                    card.behavior_source,
                    card.forge_recusa,
                ];
                // Atualiza primeiro; só insere se o `oracle_id` ainda não
                // existe. Fazer o contrário exigiria upsert com dois alvos de
                // conflito (`name` e `oracle_id`), cuja ordem de disparo não é
                // garantida.
                let mut touched = update.execute(values)?;
                if touched == 0 {
                    touched = insert.execute(values)?;
                }
                written += touched;
            }
        }
        tx.commit()?;
        Ok(written)
    }

    /// Carrega o catálogo inteiro. `definition` é a fonte da verdade — as
    /// colunas indexáveis só existem para acelerar `search`.
    pub fn load_all(&self) -> Result<CardDatabase, DbError> {
        let mut stmt = self.conn.prepare("SELECT definition, faces FROM cards ORDER BY id")?;
        let rows = stmt.query_map([], row_definition_and_faces)?;
        build_database(rows, false)
    }

    /// Só o que o motor sabe executar. É este o catálogo que vira `Game` —
    /// `load_all` traria as ~35 mil linhas do Scryfall, incluindo as que não
    /// têm IR fiel, e carta sem comportamento em deck é bug silencioso.
    pub fn load_playable(&self) -> Result<CardDatabase, DbError> {
        let mut stmt = self
            .conn
            .prepare("SELECT definition, faces FROM cards WHERE playable ORDER BY name")?;
        let rows = stmt.query_map([], row_definition_and_faces)?;
        build_database(rows, true)
    }

    pub fn find_by_name(&self, name: &str) -> Result<Option<CardDef>, DbError> {
        let definition: Option<String> = self
            .conn
            .query_row(
                "SELECT definition FROM cards WHERE name = ?1 COLLATE NOCASE",
                params![name],
                |row| row.get(0),
            )
            .optional()?;
        match definition {
            Some(json) => Ok(Some(serde_json::from_str(&json)?)),
            None => Ok(None),
        }
    }

    /// Busca cartas por filtros combinados, devolvendo o `CardDef` completo.
    /// Continua existindo para quem precisa da IR (montagem de deck, testes);
    /// para listar catálogo use `search_page`, que não paga o parse do JSON.
    pub fn search(&self, q: &CardQuery) -> Result<Vec<CardDef>, DbError> {
        let (where_sql, filter_params) = build_filter(q);
        let sql = format!("SELECT definition FROM cards{where_sql} ORDER BY name LIMIT ? OFFSET ?");
        let mut params = filter_params;
        params.push(Box::new(inteiro_sqlite(q.limit, "limit")?));
        params.push(Box::new(inteiro_sqlite(q.offset, "offset")?));

        let mut stmt = self.conn.prepare(&sql)?;
        let param_refs: Vec<&dyn ToSql> = params.iter().map(|p| p.as_ref()).collect();
        let rows = stmt.query_map(params_from_iter(param_refs), |row| row.get::<_, String>(0))?;

        let mut out = Vec::new();
        for definition in rows {
            let json = definition?;
            out.push(serde_json::from_str(&json)?);
        }
        Ok(out)
    }

    /// Busca paginada para listagem. `total` vem de um `COUNT(*)` com o mesmo
    /// `WHERE`, então o cliente sabe quantas páginas existem sem baixar todas.
    ///
    /// A ordenação é `name`, que é UNIQUE na tabela: duas páginas seguidas
    /// nunca repetem nem pulam item, o que uma ordenação por coluna repetida
    /// (raridade, custo) não garantiria.
    pub fn search_page(&self, q: &CardQuery) -> Result<CardPage, DbError> {
        // Antes do COUNT: pedido impossível não paga a varredura.
        let limit = inteiro_sqlite(q.limit, "limit")?;
        let offset = inteiro_sqlite(q.offset, "offset")?;
        let (where_sql, filter_params) = build_filter(q);

        let count_sql = format!("SELECT COUNT(*) FROM cards{where_sql}");
        let total: i64 = {
            let mut stmt = self.conn.prepare(&count_sql)?;
            let refs: Vec<&dyn ToSql> = filter_params.iter().map(|p| p.as_ref()).collect();
            stmt.query_row(params_from_iter(refs), |row| row.get(0))?
        };

        let sql =
            format!("SELECT {SUMMARY_COLUMNS} FROM cards{where_sql} ORDER BY name LIMIT ? OFFSET ?");
        let mut params = filter_params;
        params.push(Box::new(limit));
        params.push(Box::new(offset));

        let mut stmt = self.conn.prepare(&sql)?;
        let refs: Vec<&dyn ToSql> = params.iter().map(|p| p.as_ref()).collect();
        let rows = stmt.query_map(params_from_iter(refs), row_to_summary)?;

        let mut items = Vec::new();
        for r in rows {
            items.push(r?);
        }
        Ok(CardPage { total: total.max(0) as u64, limit: q.limit, offset: q.offset, items })
    }

    /// Uma carta pelo `oracle_id` do Scryfall, com resumo e `CardDef`.
    pub fn find_by_oracle_id(&self, oracle_id: &str) -> Result<Option<CardDetail>, DbError> {
        let sql = format!(
            "SELECT {SUMMARY_COLUMNS}, legalities, color_identity, keywords, layout, \
             imported_at, definition FROM cards WHERE oracle_id = ?1"
        );
        let row = self
            .conn
            .query_row(&sql, params![oracle_id], |row| {
                let summary = row_to_summary(row)?;
                Ok(DetailColumns {
                    summary,
                    legalities: row.get(SUMMARY_COLUMN_COUNT)?,
                    color_identity: row.get(SUMMARY_COLUMN_COUNT + 1)?,
                    keywords: row.get(SUMMARY_COLUMN_COUNT + 2)?,
                    layout: row.get(SUMMARY_COLUMN_COUNT + 3)?,
                    imported_at: row.get(SUMMARY_COLUMN_COUNT + 4)?,
                    definition: row.get(SUMMARY_COLUMN_COUNT + 5)?,
                })
            })
            .optional()?;

        match row {
            Some(cols) => Ok(Some(CardDetail {
                summary: cols.summary,
                legalities: cols.legalities,
                color_identity: cols.color_identity,
                keywords: cols.keywords,
                layout: cols.layout,
                imported_at: cols.imported_at,
                definition: serde_json::from_str(&cols.definition)?,
            })),
            None => Ok(None),
        }
    }

    /// Cartas por nome exato, sem diferenciar caixa, num lote só.
    ///
    /// É o que a importação de decklist precisa: sem lote, resolver
    /// "4 Lightning Bolt" por linha custaria uma requisição por linha, e uma
    /// lista de Commander tem cem delas. Nome ausente não é erro — a resposta
    /// traz o que existe, e quem chamou compara com o que pediu para montar o
    /// relatório de linhas não reconhecidas.
    ///
    /// `COLLATE NOCASE` na coluna abre mão do índice de `name` e faz varredura,
    /// porque o índice é BINARY: a alternativa seria recusar "lightning bolt"
    /// escrito em caixa baixa, que é como quase toda lista colada vem.
    pub fn find_by_names(&self, names: &[String]) -> Result<Vec<CardBrief>, DbError> {
        if names.is_empty() {
            return Ok(Vec::new());
        }
        // Um placeholder por nome — nenhum valor entra na SQL por concatenação.
        let placeholders = vec!["?"; names.len()].join(",");
        let sql = format!(
            "SELECT {SUMMARY_COLUMNS}, {BRIEF_EXTRA_COLUMNS} FROM cards \
             WHERE name COLLATE NOCASE IN ({placeholders}) ORDER BY name"
        );
        let mut stmt = self.conn.prepare(&sql)?;
        let rows = stmt.query_map(params_from_iter(names.iter()), row_to_brief)?;

        let mut out = Vec::new();
        for r in rows {
            out.push(r?);
        }
        Ok(out)
    }

    /// Resolve pela face da frente os nomes que [`find_by_names`] não achou:
    /// `"Agadeem's Awakening"` devolve a carta `"Agadeem's Awakening //
    /// Agadeem, the Undercrypt"`. É como o `.dck` do Forge e o Arena escrevem
    /// carta de duas faces, e sem isto cada uma caía numa busca por texto
    /// (~1,2 s cada, medido em 02/12/2026).
    ///
    /// Devolve `(nome pedido, carta)` só para o que achou; o resto não é erro.
    ///
    /// Duas passadas, a barata primeiro:
    /// 1. faixa `name >= 'X // ' AND name < 'X //!'`, que usa `idx_cards_name`
    ///    (`!` é o caractere logo depois do espaço, então a faixa é exatamente
    ///    "começa com `X // `"). Acha o nome escrito com a caixa do banco;
    /// 2. o que sobrou, numa varredura só com `COLLATE NOCASE` — a mesma
    ///    comparação de [`find_by_names`], para `"agadeem's awakening"` achar
    ///    também. A varredura só roda quando a faixa não bastou.
    ///
    /// [`find_by_names`]: CardStore::find_by_names
    pub fn find_by_front_faces(&self, fronts: &[String]) -> Result<Vec<(String, CardBrief)>, DbError> {
        let pedidos: Vec<&str> = fronts.iter().map(|f| f.trim()).filter(|f| !f.is_empty()).collect();
        let mut out: Vec<(String, CardBrief)> = Vec::new();
        if pedidos.is_empty() {
            return Ok(out);
        }

        let mut pela_faixa = self.conn.prepare(&format!(
            "SELECT {SUMMARY_COLUMNS}, {BRIEF_EXTRA_COLUMNS} FROM cards \
             WHERE name >= ?1 AND name < ?2 ORDER BY name LIMIT 1"
        ))?;
        let mut sobra: Vec<&str> = Vec::new();
        for frente in &pedidos {
            let inicio = format!("{frente}{SEPARADOR_DE_FACES}");
            let fim = format!("{frente}{FIM_DA_FAIXA_DE_FACES}");
            let achada = pela_faixa.query_row(params![inicio, fim], row_to_brief).optional()?;
            match achada {
                Some(carta) => out.push(((*frente).to_string(), carta)),
                None => sobra.push(frente),
            }
        }
        if sobra.is_empty() {
            return Ok(out);
        }

        // Um placeholder por nome — nenhum valor entra na SQL por concatenação.
        let placeholders = vec!["?"; sobra.len()].join(",");
        let frente_sql = "substr(name, 1, instr(name, ' // ') - 1)";
        let mut pela_varredura = self.conn.prepare(&format!(
            "SELECT {SUMMARY_COLUMNS}, {BRIEF_EXTRA_COLUMNS} FROM cards \
             WHERE instr(name, ' // ') > 0 AND {frente_sql} COLLATE NOCASE IN ({placeholders}) \
             ORDER BY name"
        ))?;
        let candidatas = pela_varredura.query_map(params_from_iter(sobra.iter()), row_to_brief)?;
        let mut resolvidos: HashSet<String> = HashSet::new();
        for candidata in candidatas {
            let carta = candidata?;
            let frente_da_carta = carta.summary.name.split(SEPARADOR_DE_FACES).next().unwrap_or_default();
            // `NOCASE` do SQLite só dobra ASCII; `eq_ignore_ascii_case` é a
            // mesma regra, então o pareamento aqui casa com o que a SQL achou.
            for pedido in sobra.iter().filter(|p| p.eq_ignore_ascii_case(frente_da_carta)) {
                // `ORDER BY name`: com duas cartas na mesma frente, fica a
                // primeira, como na faixa (`LIMIT 1`).
                if resolvidos.insert(pedido.to_ascii_lowercase()) {
                    out.push(((*pedido).to_string(), carta.clone()));
                }
            }
        }
        Ok(out)
    }

    /// Resolve por uma face que não é a da frente os nomes que nem
    /// [`find_by_names`] nem [`find_by_front_faces`] acharam: `"Insectile
    /// Aberration"` devolve `"Delver of Secrets // Insectile Aberration"`, e a
    /// aventura `"Petty Theft"` devolve `"Brazen Borrower // Petty Theft"`. É o
    /// nome que a mesa recebe quando a carta já transformou no campo, ou a
    /// aventura saiu da mão oculta do oponente, sem a frente ter aparecido.
    ///
    /// Devolve `(nome pedido, carta)` na ordem dos pedidos, só para o que
    /// achou. A comparação é a de [`find_by_front_faces`]: face inteira, caixa
    /// ASCII ignorada, sem curinga. Duas cartas com a mesma face: fica a
    /// primeira por nome.
    ///
    /// Face de trás não tem faixa de índice que a ache, então é varredura,
    /// mas só da coluna `name` (que `idx_cards_name` cobre) e só quando ainda
    /// sobrou pedido. A carta inteira vem depois, por nome exato.
    ///
    /// [`find_by_names`]: CardStore::find_by_names
    /// [`find_by_front_faces`]: CardStore::find_by_front_faces
    pub fn find_by_back_faces(&self, faces: &[String]) -> Result<Vec<(String, CardBrief)>, DbError> {
        let pedidos: Vec<&str> = faces.iter().map(|f| f.trim()).filter(|f| !f.is_empty()).collect();
        if pedidos.is_empty() {
            return Ok(Vec::new());
        }
        // `to_ascii_lowercase` é a dobra do `NOCASE` do SQLite, a mesma do
        // lookup exato e do lookup pela frente.
        let procuradas: HashSet<String> = pedidos.iter().map(|p| p.to_ascii_lowercase()).collect();

        // Face procurada (em caixa baixa) -> nome inteiro da carta.
        let mut carta_da_face: HashMap<String, String> = HashMap::new();
        let mut por_nome = self
            .conn
            .prepare("SELECT name FROM cards WHERE instr(name, ' // ') > 0 ORDER BY name")?;
        let nomes = por_nome.query_map([], |row| row.get::<_, String>(0))?;
        for nome in nomes {
            let nome = nome?;
            // `skip(1)`: a frente é de `find_by_front_faces`.
            for face in nome.split(SEPARADOR_DE_FACES).skip(1) {
                let chave = face.to_ascii_lowercase();
                if procuradas.contains(&chave) {
                    carta_da_face.entry(chave).or_insert_with(|| nome.clone());
                }
            }
        }
        if carta_da_face.is_empty() {
            return Ok(Vec::new());
        }

        // Nome exato, como está no banco: comparação binária, que usa o índice.
        let inteiras: HashSet<&str> = carta_da_face.values().map(String::as_str).collect();
        let placeholders = vec!["?"; inteiras.len()].join(",");
        let mut exatas = self.conn.prepare(&format!(
            "SELECT {SUMMARY_COLUMNS}, {BRIEF_EXTRA_COLUMNS} FROM cards WHERE name IN ({placeholders})"
        ))?;
        let mut cartas: HashMap<String, CardBrief> = HashMap::new();
        for carta in exatas.query_map(params_from_iter(inteiras.iter()), row_to_brief)? {
            let carta = carta?;
            cartas.insert(carta.summary.name.clone(), carta);
        }

        let mut out: Vec<(String, CardBrief)> = Vec::new();
        for pedido in pedidos {
            let carta = carta_da_face.get(&pedido.to_ascii_lowercase()).and_then(|nome| cartas.get(nome));
            if let Some(carta) = carta {
                out.push((pedido.to_string(), carta.clone()));
            }
        }
        Ok(out)
    }

    /// Grava um lote de impressões. Idempotente por `printing_id`.
    ///
    /// Uma transação para o lote inteiro: o bulk `default_cards` tem ~110 mil
    /// linhas, e commit por linha levaria a carga de segundos para dezenas de
    /// minutos. `INSERT OR REPLACE` porque reimportar deve refletir o Scryfall
    /// de hoje, não somar linhas velhas.
    pub fn import_printings(&mut self, printings: &[Printing]) -> Result<usize, DbError> {
        let tx = self.conn.transaction()?;
        let mut gravados = 0usize;
        {
            let mut stmt = tx.prepare(
                "INSERT OR REPLACE INTO printings
                 (printing_id, oracle_id, name, set_code, set_name, collector_num,
                  released_at, frame_effects, promo, image_art_crop, image_normal, artist,
                  finishes, promo_types)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)",
            )?;
            for p in printings {
                stmt.execute(params![
                    p.printing_id,
                    p.oracle_id,
                    p.name,
                    p.set_code,
                    p.set_name,
                    p.collector_num,
                    p.released_at,
                    p.frame_effects,
                    p.promo as i32,
                    p.image_art_crop,
                    p.image_normal,
                    p.artist,
                    p.finishes,
                    p.promo_types,
                ])?;
                gravados += 1;
            }
        }
        tx.commit()?;
        Ok(gravados)
    }

    /// As impressões de uma carta, da mais recente para a mais antiga, **mais a
    /// original**, e o total que existe no banco.
    ///
    /// Casa por `oracle_id` quando existe e por `name` quando não — carta
    /// curada em Lua entra no catálogo sem `oracle_id`, e sem a queda por nome
    /// ela nunca mostraria arte alternativa nenhuma.
    ///
    /// **A original é garantida de propósito.** Ordenar só por data decrescente
    /// e cortar no teto joga fora exatamente a impressão mais icônica: medido no
    /// banco real, a Lightning Bolt de Alpha (1993) não aparecia entre as 60
    /// primeiras, porque a carta tem 71 reimpressões e a 60ª já era de 1996.
    /// Vinte cartas passam de 60 impressões (Forest tem 948). Quem abre a
    /// galeria de uma carta antiga quer justamente a original.
    ///
    /// `promo` desempata para que a impressão comum de um set apareça antes da
    /// promo do mesmo set: quem procura arte quer ver a padrão primeiro.
    ///
    /// `set_code` recorta numa coleção só. É o que dá acesso às impressões que
    /// o teto esconde sem mandar as 948 pela rede: o índice em `sets` diz onde
    /// a carta saiu, e o recorte busca só a coleção escolhida — dentro de uma
    /// coleção nenhuma carta chega perto do teto.
    pub fn printings_for(
        &self,
        oracle_id: Option<&str>,
        name: &str,
        set_code: Option<&str>,
        limit: usize,
    ) -> Result<PrintingPage, DbError> {
        const COLUNAS: &str =
            "printing_id, oracle_id, name, set_code, set_name, collector_num, \
             released_at, frame_effects, promo, image_art_crop, image_normal, artist, \
             finishes, promo_types";
        // `?3` é o recorte por coleção e `NULL` desliga o recorte, então a mesma
        // consulta serve à galeria inteira e a uma coleção só. `NOCASE` porque
        // o código chega por URL: o Scryfall escreve `lea`, o banco guarda
        // `LEA`, e um recorte vazio por causa de caixa seria um beco sem saída.
        const FILTRO: &str = "WHERE ((?1 IS NOT NULL AND oracle_id = ?1) \
             OR (?1 IS NULL AND name = ?2)) AND (?3 IS NULL OR set_code = ?3 COLLATE NOCASE)";

        let sets = self.printing_sets_for(oracle_id, name)?;

        let total: i64 = self.conn.query_row(
            &format!("SELECT COUNT(*) FROM printings {FILTRO}"),
            params![oracle_id, name, set_code],
            |r| r.get(0),
        )?;
        if total == 0 {
            return Ok(PrintingPage { total: 0, items: Vec::new(), sets });
        }

        let ler = |row: &rusqlite::Row<'_>| -> rusqlite::Result<Printing> {
            Ok(Printing {
                printing_id: row.get(0)?,
                oracle_id: row.get(1)?,
                name: row.get(2)?,
                set_code: row.get(3)?,
                set_name: row.get(4)?,
                collector_num: row.get(5)?,
                released_at: row.get(6)?,
                frame_effects: row.get(7)?,
                promo: row.get::<_, i64>(8)? != 0,
                image_art_crop: row.get(9)?,
                image_normal: row.get(10)?,
                artist: row.get(11)?,
                finishes: row.get(12)?,
                promo_types: row.get(13)?,
            })
        };

        let recentes = format!(
            "SELECT {COLUNAS} FROM printings {FILTRO} \
             ORDER BY released_at DESC, promo ASC, set_code ASC, collector_num ASC LIMIT ?4"
        );
        let mut stmt = self.conn.prepare(&recentes)?;
        let mut items: Vec<Printing> = stmt
            .query_map(params![oracle_id, name, set_code, inteiro_sqlite(limit, "limit")?], ler)?
            .collect::<Result<Vec<_>, _>>()?;

        // Sem isto o teto silenciosamente esconde a original. Uma consulta a
        // mais por carta é barato; descobrir meses depois que a galeria nunca
        // mostrou Alpha, não.
        let original_cortada = (total as usize) > items.len();
        if original_cortada {
            let mais_antiga = format!(
                "SELECT {COLUNAS} FROM printings {FILTRO} \
                 ORDER BY released_at ASC, promo ASC, set_code ASC, collector_num ASC LIMIT 1"
            );
            let mut stmt = self.conn.prepare(&mais_antiga)?;
            let original = stmt.query_row(params![oracle_id, name, set_code], ler)?;
            if !items.iter().any(|p| p.printing_id == original.printing_id) {
                // Substitui a última em vez de acrescentar: o teto é o teto.
                items.pop();
                items.push(original);
            }
        }

        Ok(PrintingPage { total: total as u64, items, sets })
    }

    /// Em quais coleções esta carta saiu, da mais recente para a mais antiga.
    ///
    /// Nunca é recortado por coleção: é o índice de navegação, e um índice que
    /// só lista o lugar onde você já está não serve para chegar a lugar nenhum.
    /// A soma de `count` é o total de impressões da carta.
    ///
    /// `MIN(released_at)` como data da coleção (e não `MAX`) porque uma coleção
    /// reimpressa em pré-venda tem impressões datadas dias antes do lançamento;
    /// o jogador associa a arte ao ano em que a coleção saiu.
    pub fn printing_sets_for(
        &self,
        oracle_id: Option<&str>,
        name: &str,
    ) -> Result<Vec<PrintingSet>, DbError> {
        let mut stmt = self.conn.prepare(
            "SELECT set_code, MAX(set_name), MIN(released_at), COUNT(*) FROM printings \
             WHERE (?1 IS NOT NULL AND oracle_id = ?1) OR (?1 IS NULL AND name = ?2) \
             GROUP BY set_code \
             ORDER BY MIN(released_at) DESC, set_code ASC",
        )?;
        let sets = stmt
            .query_map(params![oracle_id, name], |row| {
                Ok(PrintingSet {
                    set_code: row.get(0)?,
                    set_name: row.get::<_, Option<String>>(1)?.unwrap_or_default(),
                    released_at: row.get(2)?,
                    count: row.get::<_, i64>(3)?.max(0) as u64,
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(sets)
    }

    /// Remove impressões que a carga atual não trouxe.
    ///
    /// Espelha `prune_imported_except`, que a tabela `cards` já tinha. Sem isto
    /// `INSERT OR REPLACE` só atualiza o que continua existindo: uma impressão
    /// que o Scryfall retirou ou consolidou fica órfã para sempre, contando em
    /// `printing_count()` e aparecendo na galeria com URL de imagem morta.
    ///
    /// **Só para carga completa.** Rodar isto depois de `--limit` apagaria tudo
    /// que o limite não alcançou — a mesma armadilha que `sync` já documenta.
    pub fn prune_printings_except(&self, keep: &[String]) -> Result<usize, DbError> {
        let tx = self.conn.unchecked_transaction()?;
        tx.execute_batch(
            "CREATE TEMP TABLE IF NOT EXISTS keep_printing_ids (printing_id TEXT PRIMARY KEY);
             DELETE FROM keep_printing_ids;",
        )?;
        {
            let mut ins =
                tx.prepare("INSERT OR IGNORE INTO keep_printing_ids (printing_id) VALUES (?1)")?;
            for id in keep {
                ins.execute(params![id])?;
            }
        }
        let removed = tx.execute(
            "DELETE FROM printings
             WHERE printing_id NOT IN (SELECT printing_id FROM keep_printing_ids)",
            [],
        )?;
        tx.execute_batch("DROP TABLE keep_printing_ids;")?;
        tx.commit()?;
        Ok(removed)
    }

    /// Quantas impressões o banco guarda. É o número que denuncia, numa rota de
    /// estatística, que a carga de `default_cards` nunca rodou.
    pub fn printing_count(&self) -> Result<u64, DbError> {
        let n: i64 = self.conn.query_row("SELECT COUNT(*) FROM printings", [], |r| r.get(0))?;
        Ok(n as u64)
    }

    /// Prepara a conexão para carga em massa: WAL e `synchronous = NORMAL`
    /// tiram o `fsync` por commit, que é o gargalo real de 32 mil linhas.
    /// Só o importador chama — o servidor lê, e leitura não paga esse preço.
    pub fn tune_for_bulk_write(&self) -> Result<(), DbError> {
        self.conn.pragma_update(None, "journal_mode", "WAL")?;
        self.conn.pragma_update(None, "synchronous", "NORMAL")?;
        Ok(())
    }

    /// Passa o WAL para o arquivo principal e esvazia o log. Sem isso o `.db`
    /// fica pequeno e o dado real mora no `-wal`, ao lado.
    pub fn checkpoint(&self) -> Result<(), DbError> {
        self.conn.execute_batch("PRAGMA wal_checkpoint(TRUNCATE);")?;
        Ok(())
    }

    /// Procedência da carga (qual bulk, de que data). Chave livre, upsert.
    pub fn set_meta(&self, key: &str, value: &str) -> Result<(), DbError> {
        self.conn.execute(
            "INSERT INTO catalog_meta (key, value) VALUES (?1, ?2)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![key, value],
        )?;
        Ok(())
    }

    pub fn meta(&self, key: &str) -> Result<Option<String>, DbError> {
        let value = self
            .conn
            .query_row("SELECT value FROM catalog_meta WHERE key = ?1", params![key], |row| {
                row.get(0)
            })
            .optional()?;
        Ok(value)
    }

    /// Nome de toda carta do catálogo, em ordem — para medir quantas têm
    /// script do Forge (paridade com a Fase 0) sem pagar o parse do IR.
    pub fn nomes(&self) -> Result<Vec<String>, DbError> {
        let mut stmt = self.conn.prepare("SELECT name FROM cards ORDER BY name")?;
        let rows = stmt.query_map([], |row| row.get::<_, String>(0))?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r?);
        }
        Ok(out)
    }

    /// `oracle_id` das linhas cujo comportamento hoje vem do Forge — lido antes
    /// da carga para o resumo dizer quantas o compilador passou a cobrir.
    pub fn oracle_ids_via_forge(&self) -> Result<std::collections::HashSet<String>, DbError> {
        let mut stmt = self
            .conn
            .prepare("SELECT oracle_id FROM cards WHERE behavior_source = 'forge' AND oracle_id IS NOT NULL")?;
        let rows = stmt.query_map([], |row| row.get::<_, String>(0))?;
        let mut out = std::collections::HashSet::new();
        for r in rows {
            out.insert(r?);
        }
        Ok(out)
    }

    /// Jogáveis por fonte de comportamento, em ordem de fonte (NULL primeiro).
    pub fn jogaveis_por_fonte(&self) -> Result<Vec<(Option<String>, u64)>, DbError> {
        let mut stmt = self.conn.prepare(
            "SELECT behavior_source, COUNT(*) FROM cards WHERE playable GROUP BY behavior_source ORDER BY behavior_source",
        )?;
        let rows = stmt.query_map([], |row| Ok((row.get::<_, Option<String>>(0)?, row.get::<_, i64>(1)?)))?;
        let mut out = Vec::new();
        for r in rows {
            let (fonte, n) = r?;
            out.push((fonte, u64::try_from(n).unwrap_or(0)));
        }
        Ok(out)
    }

    /// Gabarito do portão do Forge: jogáveis cuja IR veio de Lua ou do
    /// compilador (nunca do próprio Forge — seria comparar consigo mesmo).
    pub fn gabarito_forge(&self) -> Result<Vec<LinhaGabarito>, DbError> {
        self.linhas_gabarito(
            "SELECT name, oracle_text, behavior_source, definition, faces IS NOT NULL FROM cards
             WHERE playable AND behavior_source IN ('lua', 'compilador', 'compilador-2a')
             ORDER BY name",
            [],
        )
    }

    /// Jogáveis cuja IR veio de UMA fonte (`forge` para a auditoria cega e a
    /// fumaça), em ordem de nome — a ordem é o que torna o sorteio com semente
    /// fixa reproduzível.
    pub fn jogaveis_da_fonte(&self, fonte: &str) -> Result<Vec<LinhaGabarito>, DbError> {
        self.linhas_gabarito(
            "SELECT name, oracle_text, behavior_source, definition, faces IS NOT NULL FROM cards
             WHERE playable AND behavior_source = ?1
             ORDER BY name",
            [fonte],
        )
    }

    fn linhas_gabarito<P: rusqlite::Params>(&self, sql: &str, params: P) -> Result<Vec<LinhaGabarito>, DbError> {
        let mut stmt = self.conn.prepare(sql)?;
        let rows = stmt.query_map(params, |row| {
            Ok(LinhaGabarito {
                name: row.get(0)?,
                oracle_text: row.get(1)?,
                behavior_source: row.get(2)?,
                definition: row.get(3)?,
                faces: row.get(4)?,
            })
        })?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r?);
        }
        Ok(out)
    }

    /// Totais do catálogo e recorte por coleção, para a tela de cobertura.
    pub fn stats(&self) -> Result<CatalogStats, DbError> {
        let (total, playable): (i64, i64) = self.conn.query_row(
            "SELECT COUNT(*), COALESCE(SUM(CASE WHEN playable THEN 1 ELSE 0 END), 0) FROM cards",
            [],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )?;

        let mut stmt = self.conn.prepare(
            "SELECT set_code, COUNT(*), COALESCE(SUM(CASE WHEN playable THEN 1 ELSE 0 END), 0) \
             FROM cards GROUP BY set_code ORDER BY set_code",
        )?;
        let rows = stmt.query_map([], |row| {
            let total: i64 = row.get(1)?;
            let playable: i64 = row.get(2)?;
            Ok(SetCount {
                set_code: row.get(0)?,
                total: total.max(0) as u64,
                playable: playable.max(0) as u64,
            })
        })?;
        let mut by_set = Vec::new();
        for r in rows {
            by_set.push(r?);
        }

        let total = total.max(0) as u64;
        let playable = playable.max(0) as u64;
        Ok(CatalogStats { total, playable, unsupported: total.saturating_sub(playable), by_set })
    }

    /// Substitui a lista de cartas de um deck (upsert por nome).
    pub fn save_deck(&self, name: &str, cards: &[(String, u8)]) -> Result<(), DbError> {
        let tx = self.conn.unchecked_transaction()?;
        tx.execute(
            "INSERT INTO decks (name) VALUES (?1) ON CONFLICT(name) DO NOTHING",
            params![name],
        )?;
        tx.execute("DELETE FROM deck_cards WHERE deck_name = ?1", params![name])?;
        for (card_name, quantity) in cards {
            tx.execute(
                "INSERT INTO deck_cards (deck_name, card_name, quantity) VALUES (?1, ?2, ?3)",
                params![name, card_name, *quantity as i64],
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    pub fn load_deck(&self, name: &str) -> Result<Vec<(String, u8)>, DbError> {
        let exists: Option<String> = self
            .conn
            .query_row("SELECT name FROM decks WHERE name = ?1", params![name], |row| row.get(0))
            .optional()?;
        if exists.is_none() {
            return Err(DbError::DeckNotFound(name.to_string()));
        }
        let mut stmt = self
            .conn
            .prepare("SELECT card_name, quantity FROM deck_cards WHERE deck_name = ?1 ORDER BY card_name")?;
        let rows = stmt.query_map(params![name], |row| {
            let quantity: i64 = row.get(1)?;
            Ok((row.get::<_, String>(0)?, quantity as u8))
        })?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r?);
        }
        Ok(out)
    }

    pub fn list_decks(&self) -> Result<Vec<String>, DbError> {
        let mut stmt = self.conn.prepare("SELECT name FROM decks ORDER BY name")?;
        let rows = stmt.query_map([], |row| row.get::<_, String>(0))?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r?);
        }
        Ok(out)
    }
}

/// Colunas de `CardSummary`, na ordem que `row_to_summary` espera. Uma lista
/// só, para índice e leitura nunca saírem de sincronia.
const SUMMARY_COLUMNS: &str = "oracle_id, name, mana_cost_text, mana_value, colors_mask, \
     type_line_text, power, toughness, rarity, set_code, oracle_text, playable, \
     unsupported_reason, unsupported_pattern, image_art_crop, image_normal";
const SUMMARY_COLUMN_COUNT: usize = 16;

/// Como o catálogo (e o Scryfall) separa as faces no nome: `"A // B"`.
const SEPARADOR_DE_FACES: &str = " // ";

/// O teto exclusivo da faixa de [`CardStore::find_by_front_faces`]: igual ao
/// separador com o espaço final trocado por `!`, o caractere seguinte em
/// qualquer collation binária. `name < 'X //!'` corta tudo que não começa
/// com `X // `.
const FIM_DA_FAIXA_DE_FACES: &str = " //!";

/// Colunas de `CardBrief` depois de [`SUMMARY_COLUMNS`], na ordem que
/// `row_to_brief` lê. Uma lista só para as consultas de lookup.
const BRIEF_EXTRA_COLUMNS: &str = "legalities, color_identity, layout";

/// Uma linha `SELECT {SUMMARY_COLUMNS}, {BRIEF_EXTRA_COLUMNS}` como
/// `CardBrief`.
fn row_to_brief(row: &rusqlite::Row<'_>) -> rusqlite::Result<CardBrief> {
    Ok(CardBrief {
        summary: row_to_summary(row)?,
        legalities: row.get(SUMMARY_COLUMN_COUNT)?,
        color_identity: row.get(SUMMARY_COLUMN_COUNT + 1)?,
        layout: row.get(SUMMARY_COLUMN_COUNT + 2)?,
    })
}

/// Colunas extras de `find_by_oracle_id`, lidas em bloco. Existe para o
/// `query_row` não devolver uma tupla de sete elementos, cuja posição ninguém
/// consegue conferir de olho.
struct DetailColumns {
    summary: CardSummary,
    legalities: Option<String>,
    color_identity: Option<String>,
    keywords: Option<String>,
    layout: Option<String>,
    imported_at: Option<String>,
    definition: String,
}

fn row_to_summary(row: &rusqlite::Row<'_>) -> rusqlite::Result<CardSummary> {
    let mana_value: i64 = row.get(3)?;
    let colors_mask: i64 = row.get(4)?;
    let colors = ColorSet(colors_mask.clamp(0, u8::MAX as i64) as u8)
        .iter()
        .map(|c| c.letter().to_string())
        .collect();
    Ok(CardSummary {
        oracle_id: row.get(0)?,
        name: row.get(1)?,
        mana_cost: row.get(2)?,
        mana_value: mana_value.max(0) as u32,
        colors,
        type_line: row.get(5)?,
        power: row.get(6)?,
        toughness: row.get(7)?,
        rarity: row.get(8)?,
        set_code: row.get(9)?,
        oracle_text: row.get(10)?,
        playable: row.get(11)?,
        unsupported_reason: row.get(12)?,
        unsupported_pattern: row.get(13)?,
        image_art_crop: row.get(14)?,
        image_normal: row.get(15)?,
    })
}

/// Monta a cláusula `WHERE` (já com o espaço à esquerda, ou vazia) e os
/// parâmetros na mesma ordem. Todo valor de usuário entra por placeholder —
/// nenhuma cláusula é montada por concatenação de valor.
fn build_filter(q: &CardQuery) -> (String, Vec<Box<dyn ToSql>>) {
    let mut clauses: Vec<&str> = Vec::new();
    let mut params: Vec<Box<dyn ToSql>> = Vec::new();

    if let Some(text) = &q.text {
        clauses.push("(name LIKE ? ESCAPE '\\' OR oracle_text LIKE ? ESCAPE '\\')");
        let pattern = like_pattern(text);
        params.push(Box::new(pattern.clone()));
        params.push(Box::new(pattern));
    }
    if let Some(oracle) = &q.oracle {
        clauses.push("oracle_text LIKE ? ESCAPE '\\'");
        params.push(Box::new(like_pattern(oracle)));
    }
    if let Some(colors) = &q.colors {
        // Lista vazia com modo `Exactly` é um pedido legítimo — "incolor" — e
        // por isso a guarda de vazio não vale para ele. Nos outros modos, lista
        // vazia não restringe nada e some.
        let mask = colors.iter().fold(ColorSet::COLORLESS, |acc, c| acc.union(ColorSet::single(*c)));
        let m = mask.0 as i64;
        match q.color_mode {
            ColorMode::Intersects if !colors.is_empty() => {
                clauses.push("(colors_mask & ?) != 0");
                params.push(Box::new(m));
            }
            ColorMode::Intersects => {}
            ColorMode::Exactly => {
                clauses.push("colors_mask = ?");
                params.push(Box::new(m));
            }
            ColorMode::Including if !colors.is_empty() => {
                clauses.push("(colors_mask & ?) = ?");
                params.push(Box::new(m));
                params.push(Box::new(m));
            }
            ColorMode::Including => {}
            ColorMode::AtMost => {
                // `& ~M = 0` em vez de `| M = M`: o SQLite faz o complemento em
                // 64 bits com sinal, e a máscara cabe em 5 bits, então a conta
                // fecha sem depender da largura da palavra.
                clauses.push("(colors_mask & ~?) = 0");
                params.push(Box::new(m));
            }
        }
    }
    if let Some(cost) = &q.mana_cost {
        clauses.push("mana_cost_text LIKE ? ESCAPE '\\'");
        params.push(Box::new(like_pattern(cost)));
    }
    if let Some(tipo) = &q.type_text {
        clauses.push("type_line_text LIKE ? ESCAPE '\\'");
        params.push(Box::new(like_pattern(tipo)));
    }
    if let Some(rarity) = &q.rarity {
        clauses.push("rarity = ? COLLATE NOCASE");
        params.push(Box::new(rarity.clone()));
    }
    if let Some(types) = &q.types {
        if !types.is_empty() {
            let mask: u16 = types.iter().fold(0u16, |acc, t| acc | card_type_bit(*t));
            clauses.push("(types_mask & ?) != 0");
            params.push(Box::new(mask as i64));
        }
    }
    if let Some(mv) = q.mana_value_max {
        clauses.push("mana_value <= ?");
        params.push(Box::new(mv as i64));
    }
    if let Some(mv) = q.mana_value {
        clauses.push("mana_value = ?");
        params.push(Box::new(mv as i64));
    }
    if let Some(set_code) = &q.set_code {
        clauses.push("set_code = ? COLLATE NOCASE");
        params.push(Box::new(set_code.clone()));
    }
    if let Some(playable) = q.playable {
        clauses.push("playable = ?");
        params.push(Box::new(playable));
    }

    let where_sql = if clauses.is_empty() {
        String::new()
    } else {
        format!(" WHERE {}", clauses.join(" AND "))
    };
    (where_sql, params)
}

/// Instante atual em ISO-8601 UTC, sem depender de crate de data.
/// Algoritmo civil-from-days de Howard Hinnant — a era começa em 0000-03-01
/// para que o ano bissexto caia no fim do ciclo e a aritmética feche sem
/// caso especial. Relógio antes de 1970 vira o próprio epoch.
/// JSON das faces, ou `NULL` quando a carta tem uma face só. `NULL` e não
/// `"null"`: a coluna existe para 732 cartas num catálogo de 33 mil, e uma
/// string em cada linha restante é peso morto no arquivo e no parse.
fn encode_faces(set: Option<&FaceSet>) -> Result<Option<String>, DbError> {
    match set {
        Some(set) => Ok(Some(serde_json::to_string(set)?)),
        None => Ok(None),
    }
}

/// Uma linha de catálogo: a definição da face 0 e, quando existem, as demais.
type CardRow = (String, Option<String>);

fn row_definition_and_faces(row: &rusqlite::Row<'_>) -> rusqlite::Result<CardRow> {
    Ok((row.get(0)?, row.get(1)?))
}

/// Monta o catálogo a partir das linhas lidas.
///
/// As faces são presas **depois** da renumeração, e pela posição: `set_faces`
/// é chaveado pelo id da carta, e aplicar antes prenderia as faces a um id que
/// `reindex` vai trocar — a carta seguinte herdaria a face da anterior, sem
/// erro nenhum aparecendo.
fn build_database(
    rows: impl Iterator<Item = rusqlite::Result<CardRow>>,
    reindex: bool,
) -> Result<CardDatabase, DbError> {
    let mut cards: Vec<CardDef> = Vec::new();
    let mut faces: Vec<(usize, FaceSet)> = Vec::new();
    for row in rows {
        let (definition, faces_json) = row?;
        cards.push(serde_json::from_str(&definition)?);
        if let Some(json) = faces_json {
            faces.push((cards.len() - 1, serde_json::from_str(&json)?));
        }
    }
    let mut db = CardDatabase::new(cards);
    if reindex {
        db.reindex();
    }
    for (position, set) in faces {
        let Some(id) = db.cards.get(position).map(|c| c.id) else { continue };
        db.set_faces(id, set.layout, set.alternates);
    }
    Ok(db)
}

fn now_iso8601() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);

    let days = secs.div_euclid(86_400);
    let rem = secs.rem_euclid(86_400);
    let (hour, minute, second) = (rem / 3600, (rem % 3600) / 60, rem % 60);

    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = era * 400 + yoe + i64::from(month <= 2);

    format!("{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}Z")
}

/// Escapa `%`, `_` e `\` do texto de busca antes de embutir em um `LIKE`,
/// para que caractere de usuário nunca vire coringa de padrão.
fn like_pattern(text: &str) -> String {
    let mut escaped = String::with_capacity(text.len() + 2);
    escaped.push('%');
    for c in text.chars() {
        match c {
            '%' | '_' | '\\' => {
                escaped.push('\\');
                escaped.push(c);
            }
            _ => escaped.push(c),
        }
    }
    escaped.push('%');
    escaped
}

/// Custo de mana na notação impressa (`{3}{G}{G}`), para exibição e índice —
/// `definition` (JSON) continua sendo a fonte da verdade estrutural.
///
/// Antes isto era `format!("{s:?}")`, que vazava `Generic(3) Colored(Green)`
/// para a API. A notação de chaves é a que o cliente sabe renderizar.
fn mana_cost_text(card: &CardDef) -> String {
    let mut out = String::new();
    for symbol in &card.mana_cost.symbols {
        match symbol {
            ManaSymbol::Generic(n) => out.push_str(&format!("{{{n}}}")),
            ManaSymbol::Colored(c) => out.push_str(&format!("{{{}}}", c.letter())),
            ManaSymbol::Colorless => out.push_str("{C}"),
            ManaSymbol::Hybrid(a, b) => {
                out.push_str(&format!("{{{}/{}}}", a.letter(), b.letter()))
            }
            ManaSymbol::MonoHybrid(c) => out.push_str(&format!("{{2/{}}}", c.letter())),
            ManaSymbol::Phyrexian(c) => out.push_str(&format!("{{{}/P}}", c.letter())),
            ManaSymbol::HybridPhyrexian(a, b) => {
                out.push_str(&format!("{{{}/{}/P}}", a.letter(), b.letter()))
            }
            ManaSymbol::Snow => out.push_str("{S}"),
            ManaSymbol::X => out.push_str("{X}"),
        }
    }
    out
}

fn rarity_text(r: Rarity) -> &'static str {
    match r {
        Rarity::Common => "common",
        Rarity::Uncommon => "uncommon",
        Rarity::Rare => "rare",
        Rarity::Mythic => "mythic",
        Rarity::Special => "special",
    }
}

/// Bitmask de `CardType` para permitir filtro indexado em `search`. Auxiliar
/// interno ao mtg-db — não faz parte do contrato de `mtg-core`.
fn card_type_bit(t: CardType) -> u16 {
    match t {
        CardType::Artifact => 1 << 0,
        CardType::Battle => 1 << 1,
        CardType::Creature => 1 << 2,
        CardType::Enchantment => 1 << 3,
        CardType::Instant => 1 << 4,
        CardType::Land => 1 << 5,
        CardType::Planeswalker => 1 << 6,
        CardType::Sorcery => 1 << 7,
        CardType::Kindred => 1 << 8,
    }
}

fn type_line_mask(card: &CardDef) -> u16 {
    card.type_line.types.iter().fold(0u16, |acc, t| acc | card_type_bit(*t))
}

#[cfg(test)]
mod tests {
    // `unwrap`/`expect` em teste e idiomatico: o teste PRECISA explodir quando
    // a premissa falha. O atributo e interno ao modulo de teste, e nao do
    // arquivo, para o codigo de producao acima seguir coberto pelo lint.
    #![allow(clippy::unwrap_used, clippy::expect_used)]
    use super::*;
    use mtg_core::{CardDefId, ManaCost, ManaSymbol, Supertype, TypeLine};

    fn creature(name: &str, cost: Vec<ManaSymbol>, colors: Vec<Color>, power: i32, toughness: i32) -> CardDef {
        let mut type_line = TypeLine::default();
        type_line.types.push(CardType::Creature);
        type_line.subtypes.push("Elf".to_string());
        let color_override = if colors.is_empty() {
            None
        } else {
            Some(colors.into_iter().fold(ColorSet::COLORLESS, |acc, c| acc.union(ColorSet::single(c))))
        };
        CardDef {
            id: CardDefId(0),
            name: name.to_string(),
            mana_cost: ManaCost { symbols: cost },
            type_line,
            color_override,
            power: Some(power),
            toughness: Some(toughness),
            loyalty: None,
            abilities: Vec::new(),
            spell_effect: None,
            spell_targets: Vec::new(),
            oracle_text: format!("{name} entra no campo de batalha."),
            flavor_text: None,
            rarity: Rarity::Common,
            set_code: "TST".to_string(),
            collector_number: "1".to_string(),
            artist: None,
            art_key: None,
        }
    }

    fn land(name: &str) -> CardDef {
        let mut type_line = TypeLine::default();
        type_line.supertypes.push(Supertype::Basic);
        type_line.types.push(CardType::Land);
        type_line.subtypes.push("Forest".to_string());
        CardDef {
            id: CardDefId(1),
            name: name.to_string(),
            mana_cost: ManaCost::FREE,
            type_line,
            color_override: None,
            power: None,
            toughness: None,
            loyalty: None,
            abilities: Vec::new(),
            spell_effect: None,
            spell_targets: Vec::new(),
            oracle_text: String::new(),
            flavor_text: None,
            rarity: Rarity::Common,
            set_code: "TST".to_string(),
            collector_number: "2".to_string(),
            artist: None,
            art_key: None,
        }
    }

    fn sample_db() -> CardDatabase {
        let mut db = CardDatabase::new(vec![
                creature("Elvish Mystic", vec![ManaSymbol::Colored(Color::Green)], vec![Color::Green], 1, 1),
                creature(
                    "Serra Angel",
                    vec![ManaSymbol::Generic(3), ManaSymbol::Colored(Color::White), ManaSymbol::Colored(Color::White)],
                    vec![Color::White],
                    4,
                    4,
                ),
                land("Forest"),
            ]);
        db.reindex();
        db
    }

    #[test]
    fn migrate_is_idempotent() {
        let store = CardStore::open_in_memory().expect("abrir banco em memória");
        store.migrate().expect("primeira migração");
        store.migrate().expect("segunda migração não deve falhar");
    }

    #[test]
    fn seed_and_load_round_trip() {
        let store = CardStore::open_in_memory().expect("abrir banco em memória");
        let db = sample_db();
        let inserted = store.seed_from(&db).expect("seed");
        assert_eq!(inserted, db.cards.len());

        let loaded = store.load_all().expect("load_all");
        assert_eq!(loaded.cards.len(), db.cards.len());
        assert!(!db.cards.is_empty(), "amostra vazia: o round-trip não compararia nada");
        for original in &db.cards {
            let found = loaded.cards.iter().find(|c| c.name == original.name).expect("carta carregada");
            assert_eq!(found, original, "round-trip deve preservar CardDef igual");
        }
    }

    #[test]
    fn seed_is_idempotent_by_name() {
        let store = CardStore::open_in_memory().expect("abrir banco em memória");
        let db = sample_db();
        store.seed_from(&db).expect("primeiro seed");
        let second = store.seed_from(&db).expect("segundo seed (upsert)");
        assert_eq!(second, db.cards.len());
        let loaded = store.load_all().expect("load_all");
        assert_eq!(loaded.cards.len(), db.cards.len(), "upsert não deve duplicar linha");
    }

    #[test]
    fn find_by_name_is_case_insensitive() {
        let store = CardStore::open_in_memory().expect("abrir banco em memória");
        store.seed_from(&sample_db()).expect("seed");
        let found = store.find_by_name("forest").expect("query").expect("Forest deve existir");
        assert_eq!(found.name, "Forest");
        assert!(store.find_by_name("Nao Existe").expect("query").is_none());
    }

    #[test]
    fn find_by_names_resolves_a_batch_ignoring_case_and_unknowns() {
        let store = CardStore::open_in_memory().expect("abrir banco em memória");
        store.seed_from(&sample_db()).expect("seed");

        let pedidos = vec![
            "forest".to_string(),
            "SERRA ANGEL".to_string(),
            "Carta Que Nao Existe".to_string(),
        ];
        let achadas = store.find_by_names(&pedidos).expect("lote");
        let nomes: Vec<&str> = achadas.iter().map(|c| c.summary.name.as_str()).collect();
        assert_eq!(nomes, vec!["Forest", "Serra Angel"]);

        // Lote vazio não vira SQL malformada ("IN ()") nem varredura inteira.
        assert!(store.find_by_names(&[]).expect("lote vazio").is_empty());
    }

    /// O catálogo de [`find_by_front_faces`]: duas cartas de duas faces e
    /// vizinhas de nome que a faixa não pode pegar.
    fn store_com_duas_faces() -> CardStore {
        let store = CardStore::open_in_memory().expect("abrir banco em memória");
        let mut db = CardDatabase::new(vec![
            land("Agadeem's Awakening // Agadeem, the Undercrypt"),
            creature("Fire // Ice", vec![ManaSymbol::Colored(Color::Red)], vec![Color::Red], 1, 1),
            creature("Fireball", vec![ManaSymbol::Colored(Color::Red)], vec![Color::Red], 1, 1),
            creature("Fire Giant", vec![ManaSymbol::Colored(Color::Red)], vec![Color::Red], 1, 1),
            land("Forest"),
        ]);
        db.reindex();
        store.seed_from(&db).expect("seed");
        store
    }

    #[test]
    fn find_by_front_faces_devolve_a_carta_inteira_pela_frente() {
        let store = store_com_duas_faces();
        let pedidos = vec!["Agadeem's Awakening".to_string(), "Fire".to_string()];
        let achadas = store.find_by_front_faces(&pedidos).expect("lote");
        let pares: Vec<(&str, &str)> =
            achadas.iter().map(|(p, c)| (p.as_str(), c.summary.name.as_str())).collect();
        assert_eq!(
            pares,
            vec![
                ("Agadeem's Awakening", "Agadeem's Awakening // Agadeem, the Undercrypt"),
                // `Fireball` e `Fire Giant` começam com "Fire" mas não com "Fire // ".
                ("Fire", "Fire // Ice"),
            ]
        );
        // A carta vem completa, como no lookup exato.
        assert_eq!(achadas[1].1.summary.mana_value, 1);
        assert_eq!(achadas[1].1.summary.oracle_text, "Fire // Ice entra no campo de batalha.");
    }

    #[test]
    fn find_by_front_faces_ignora_caixa_como_o_lookup_exato() {
        let store = store_com_duas_faces();
        let pedidos = vec!["AGADEEM'S AWAKENING".to_string(), "fire".to_string()];
        let achadas = store.find_by_front_faces(&pedidos).expect("lote");
        let pares: Vec<(&str, &str)> =
            achadas.iter().map(|(p, c)| (p.as_str(), c.summary.name.as_str())).collect();
        assert_eq!(
            pares,
            vec![
                ("AGADEEM'S AWAKENING", "Agadeem's Awakening // Agadeem, the Undercrypt"),
                ("fire", "Fire // Ice"),
            ]
        );
    }

    #[test]
    fn find_by_front_faces_nao_casa_prefixo_nem_nome_inteiro_nem_curinga() {
        let store = store_com_duas_faces();
        let pedidos = vec![
            // Prefixo da frente, sem o separador logo depois.
            "Agadeem".to_string(),
            // A segunda face não é a frente.
            "Ice".to_string(),
            // Nome inteiro é trabalho do lookup exato, não deste.
            "Fire // Ice".to_string(),
            // Sem LIKE: `%` e `_` são letras, não curinga.
            "Fi%".to_string(),
            "Fir_".to_string(),
            // Carta de uma face só.
            "Forest".to_string(),
            String::new(),
            "   ".to_string(),
        ];
        assert!(store.find_by_front_faces(&pedidos).expect("lote").is_empty());
        assert!(store.find_by_front_faces(&[]).expect("lote vazio").is_empty());
    }

    #[test]
    fn find_by_back_faces_acha_qualquer_face_depois_da_frente() {
        let store = store_com_duas_faces();
        let mut db = CardDatabase::new(vec![
            land("Who // What // When // Where // Why"),
            // Mesma face de trás em duas cartas: fica a primeira por nome.
            land("Zeta // Ice"),
        ]);
        db.reindex();
        store.seed_from(&db).expect("seed");

        let pedidos = vec![
            "agadeem, THE undercrypt".to_string(),
            "Ice".to_string(),
            // Face do meio de uma carta de cinco.
            "When".to_string(),
            "Why".to_string(),
        ];
        let achadas = store.find_by_back_faces(&pedidos).expect("lote");
        let pares: Vec<(&str, &str)> =
            achadas.iter().map(|(p, c)| (p.as_str(), c.summary.name.as_str())).collect();
        assert_eq!(
            pares,
            vec![
                ("agadeem, THE undercrypt", "Agadeem's Awakening // Agadeem, the Undercrypt"),
                ("Ice", "Fire // Ice"),
                ("When", "Who // What // When // Where // Why"),
                ("Why", "Who // What // When // Where // Why"),
            ]
        );
        // A carta vem completa, como no lookup exato.
        assert_eq!(achadas[1].1.summary.oracle_text, "Fire // Ice entra no campo de batalha.");
    }

    #[test]
    fn find_by_back_faces_nao_casa_frente_pedaco_nem_curinga() {
        let store = store_com_duas_faces();
        let pedidos = vec![
            // A frente é de `find_by_front_faces`.
            "Fire".to_string(),
            "Agadeem's Awakening".to_string(),
            // Pedaço da face de trás.
            "Agadeem".to_string(),
            "Ic".to_string(),
            // Nome inteiro é do lookup exato.
            "Fire // Ice".to_string(),
            // Sem LIKE: `%` e `_` são letras, não curinga.
            "I%".to_string(),
            "Ic_".to_string(),
            // Carta de uma face só não tem face de trás.
            "Forest".to_string(),
            String::new(),
            "   ".to_string(),
        ];
        assert!(store.find_by_back_faces(&pedidos).expect("lote").is_empty());
        assert!(store.find_by_back_faces(&[]).expect("lote vazio").is_empty());
    }

    /// O `layout` vai no `CardBrief`: é o que diz à mesa que a carta tem outra
    /// face. Carta curada em Lua não tem layout, e isso não é erro.
    #[test]
    fn card_brief_traz_o_layout_do_importador() {
        let store = CardStore::open_in_memory().expect("abrir banco em memória");
        store.seed_from(&sample_db()).expect("seed");
        let mut carta = imported(7, false);
        carta.layout = Some("transform".to_string());
        store.import_cards(&[carta]).expect("importar");

        let pedidos = vec!["Synthetic 000007".to_string(), "Forest".to_string()];
        let achadas = store.find_by_names(&pedidos).expect("lote");
        let layouts: Vec<(&str, Option<&str>)> =
            achadas.iter().map(|c| (c.summary.name.as_str(), c.layout.as_deref())).collect();
        assert_eq!(layouts, vec![("Forest", None), ("Synthetic 000007", Some("transform"))]);
    }

    #[test]
    fn search_filters_by_color() {
        let store = CardStore::open_in_memory().expect("abrir banco em memória");
        store.seed_from(&sample_db()).expect("seed");
        let results = store
            .search(&CardQuery { colors: Some(vec![Color::Green]), limit: 10, ..Default::default() })
            .expect("search");
        assert_eq!(results.len(), 1);
        assert_eq!(results[0].name, "Elvish Mystic");
    }

    #[test]
    fn search_filters_by_mana_value_and_types() {
        let store = CardStore::open_in_memory().expect("abrir banco em memória");
        store.seed_from(&sample_db()).expect("seed");

        let cheap = store
            .search(&CardQuery { mana_value_max: Some(1), limit: 10, ..Default::default() })
            .expect("search");
        // Elvish Mystic (CMC 1) e Forest (CMC 0) qualificam; Serra Angel (CMC 5) não.
        assert_eq!(cheap.len(), 2);

        let creatures_only = store
            .search(&CardQuery { types: Some(vec![CardType::Creature]), limit: 10, ..Default::default() })
            .expect("search");
        assert_eq!(creatures_only.len(), 2);
        assert!(creatures_only.iter().all(|c| c.type_line.has_type(CardType::Creature)));
    }

    #[test]
    fn search_text_matches_name_or_oracle_text() {
        let store = CardStore::open_in_memory().expect("abrir banco em memória");
        store.seed_from(&sample_db()).expect("seed");
        let results = store
            .search(&CardQuery { text: Some("Serra".to_string()), limit: 10, ..Default::default() })
            .expect("search");
        assert_eq!(results.len(), 1);
        assert_eq!(results[0].name, "Serra Angel");
    }

    #[test]
    fn search_text_escapes_like_wildcards() {
        let store = CardStore::open_in_memory().expect("abrir banco em memória");
        store.seed_from(&sample_db()).expect("seed");
        // "%" não deve virar coringa e casar tudo.
        let results = store
            .search(&CardQuery { text: Some("%".to_string()), limit: 10, ..Default::default() })
            .expect("search");
        assert!(results.is_empty());
    }

    #[test]
    fn deck_round_trip() {
        let store = CardStore::open_in_memory().expect("abrir banco em memória");
        assert!(store.list_decks().expect("list_decks").is_empty());

        let cards = vec![("Elvish Mystic".to_string(), 4u8), ("Forest".to_string(), 17u8)];
        store.save_deck("Mono Verde", &cards).expect("save_deck");

        let decks = store.list_decks().expect("list_decks");
        assert_eq!(decks, vec!["Mono Verde".to_string()]);

        let loaded = store.load_deck("Mono Verde").expect("load_deck");
        assert_eq!(loaded, cards);

        // Salvar de novo substitui a lista anterior em vez de acumular.
        let smaller = vec![("Forest".to_string(), 10u8)];
        store.save_deck("Mono Verde", &smaller).expect("save_deck (substituição)");
        assert_eq!(store.load_deck("Mono Verde").expect("load_deck"), smaller);
    }

    #[test]
    fn load_deck_missing_returns_error() {
        let store = CardStore::open_in_memory().expect("abrir banco em memória");
        let err = store.load_deck("Nao Existe").unwrap_err();
        assert!(matches!(err, DbError::DeckNotFound(_)));
    }

    // -----------------------------------------------------------------------
    // Catálogo amplo (Scryfall)
    // -----------------------------------------------------------------------

    /// Carta sintética de import. `index` gera nome único e ordenável, para os
    /// testes de paginação poderem conferir a ausência de repetição.
    fn imported(index: usize, playable: bool) -> ImportedCard {
        let name = format!("Synthetic {index:06}");
        let mut def = creature(&name, vec![ManaSymbol::Generic(index as u8 % 8)], Vec::new(), 2, 2);
        def.set_code = format!("S{:02}", index % 4);
        ImportedCard {
            oracle_id: format!("oracle-{index:06}"),
            def,
            playable,
            unsupported_reason: if playable { None } else { Some("efeito sem IR".into()) },
            unsupported_pattern: if playable { None } else { Some("whenever ~ dies".into()) },
            image_art_crop: Some(format!("https://img.example/{index}/crop.jpg")),
            image_normal: Some(format!("https://img.example/{index}/normal.jpg")),
            legalities: Some(r#"{"standard":"not_legal"}"#.to_string()),
            color_identity: Some("G".to_string()),
            keywords: Some("Trample".to_string()),
            layout: Some(if playable { "normal" } else { "split" }.to_string()),
            faces: None,
            behavior_source: playable.then(|| "compilador".to_string()),
            forge_recusa: None,
            mana_cost_cru: None,
            mana_value_cru: None,
        }
    }

    /// Carta de duas faces: o que o banco guarda tem de voltar inteiro.
    ///
    /// É o teste que separa "o modelo existe" de "o modelo chega à partida":
    /// sem a coluna `faces`, a carta volta só com a frente e joga metade do que
    /// está impresso, sem erro nenhum aparecendo.
    #[test]
    fn faces_survive_the_round_trip_through_the_catalog() {
        use mtg_core::FaceLayout;

        let store = CardStore::open_in_memory().expect("abrir banco em memória");
        store.migrate().expect("migrar");

        let mut db = CardDatabase::new(vec![
            creature("Fire // Ice", vec![ManaSymbol::Generic(1)], vec![Color::Red], 0, 0),
        ]);
        db.reindex();
        let whole = db.cards[0].id;
        let mut fire = creature("Fire", vec![ManaSymbol::Colored(Color::Red)], vec![Color::Red], 0, 0);
        fire.name = "Fire".to_string();
        let mut ice = creature("Ice", vec![ManaSymbol::Colored(Color::Blue)], vec![Color::Blue], 0, 0);
        ice.name = "Ice".to_string();
        db.set_faces(whole, FaceLayout::Split, vec![fire, ice]);

        store.seed_from(&db).expect("semear");
        let back = store.load_all().expect("carregar");

        let id = back.id_by_name("Fire // Ice").expect("a carta física está no catálogo");
        assert_eq!(back.layout(id), FaceLayout::Split);
        assert_eq!(
            back.hand_faces(id),
            vec![1, 2],
            "as duas metades voltaram lançáveis"
        );
        assert_eq!(back.face(id, 1).map(|f| f.name.clone()), Some("Fire".to_string()));
        assert_eq!(back.face(id, 2).map(|f| f.name.clone()), Some("Ice".to_string()));
        assert!(
            back.by_name("Fire").is_none(),
            "face não é carta: não pode ser achada por nome nem entrar em deck"
        );
    }

    fn migrated_columns(store: &CardStore) -> Vec<String> {
        store.column_names("cards").expect("pragma table_info")
    }

    #[test]
    fn migrate_adds_import_columns_and_is_idempotent() {
        let store = CardStore::open_in_memory().expect("abrir banco em memória");
        store.migrate().expect("segunda migração");
        store.migrate().expect("terceira migração");

        let columns = migrated_columns(&store);
        for expected in [
            "oracle_id",
            "playable",
            "unsupported_reason",
            "unsupported_pattern",
            "image_art_crop",
            "image_normal",
            "legalities",
            "imported_at",
        ] {
            assert!(columns.iter().any(|c| c == expected), "coluna ausente: {expected}");
        }
        // Rodar de novo não pode duplicar coluna.
        let unique: std::collections::BTreeSet<&String> = columns.iter().collect();
        assert_eq!(unique.len(), columns.len(), "coluna duplicada após migrar 3x");
    }

    #[test]
    fn migrate_preserves_lua_catalog() {
        let store = CardStore::open_in_memory().expect("abrir banco em memória");
        store.seed_from(&sample_db()).expect("seed");
        store.migrate().expect("migrar de novo sobre dado existente");

        let loaded = store.load_all().expect("load_all");
        assert_eq!(loaded.cards.len(), 3, "migração não pode apagar carta curada");
        // Carta Lua é sempre jogável e não tem oracle_id.
        let page = store
            .search_page(&CardQuery { playable: Some(true), limit: 10, ..Default::default() })
            .expect("search_page");
        assert_eq!(page.total, 3);
        assert!(page.items.iter().all(|c| c.oracle_id.is_none()));
    }

    #[test]
    fn bulk_import_of_ten_thousand_rows_is_fast() {
        let store = CardStore::open_in_memory().expect("abrir banco em memória");
        let batch: Vec<ImportedCard> = (0..10_000).map(|i| imported(i, i % 3 != 0)).collect();

        let started = std::time::Instant::now();
        let written = store.import_cards(&batch).expect("import_cards");
        let elapsed = started.elapsed();

        assert_eq!(written, 10_000);
        assert!(
            elapsed < std::time::Duration::from_secs(5),
            "inserção em lote levou {elapsed:?}, acima do teto de 5s"
        );

        let stats = store.stats().expect("stats");
        assert_eq!(stats.total, 10_000);
        assert_eq!(stats.playable + stats.unsupported, stats.total);
        assert_eq!(stats.by_set.len(), 4);
        let mut sorted = stats.by_set.clone();
        sorted.sort_by(|a, b| a.set_code.cmp(&b.set_code));
        assert_eq!(sorted, stats.by_set, "by_set tem de sair ordenado por set_code");
    }

    #[test]
    fn import_is_idempotent_by_oracle_id() {
        let store = CardStore::open_in_memory().expect("abrir banco em memória");
        let batch: Vec<ImportedCard> = (0..50).map(|i| imported(i, true)).collect();
        store.import_cards(&batch).expect("primeiro import");
        store.import_cards(&batch).expect("segundo import");
        assert_eq!(store.stats().expect("stats").total, 50, "reimportar não pode duplicar");
    }

    #[test]
    fn import_never_overwrites_curated_lua_card() {
        let store = CardStore::open_in_memory().expect("abrir banco em memória");
        store.seed_from(&sample_db()).expect("seed");

        // Mesmo nome de uma carta Lua, porém não jogável e vinda do Scryfall.
        let mut clash = imported(1, false);
        clash.def.name = "Forest".to_string();
        let written = store.import_cards(&[clash]).expect("import_cards");
        assert_eq!(written, 0, "a carta Lua tem de barrar a homônima do Scryfall");

        let forest = store.find_by_name("Forest").expect("query").expect("Forest existe");
        assert_eq!(forest.set_code, "TST", "carta curada foi sobrescrita");
        let page = store
            .search_page(&CardQuery { text: Some("Forest".into()), limit: 10, ..Default::default() })
            .expect("search_page");
        assert_eq!(page.total, 1);
        assert!(page.items[0].playable, "carta curada tem de continuar jogável");
    }

    #[test]
    fn seed_reclaims_row_previously_imported() {
        let store = CardStore::open_in_memory().expect("abrir banco em memória");
        let mut incoming = imported(7, false);
        incoming.def.name = "Forest".to_string();
        store.import_cards(&[incoming]).expect("import antes do seed");

        store.seed_from(&sample_db()).expect("seed depois do import");
        let page = store
            .search_page(&CardQuery { text: Some("Forest".into()), limit: 10, ..Default::default() })
            .expect("search_page");
        assert_eq!(page.total, 1);
        assert!(page.items[0].playable, "seed Lua tem de tornar a linha jogável");
        assert!(page.items[0].oracle_id.is_none(), "linha reclamada não é mais do Scryfall");
    }

    #[test]
    fn search_page_reports_total_and_never_repeats_across_pages() {
        let store = CardStore::open_in_memory().expect("abrir banco em memória");
        let batch: Vec<ImportedCard> = (0..250).map(|i| imported(i, true)).collect();
        store.import_cards(&batch).expect("import_cards");

        let mut seen: Vec<String> = Vec::new();
        let mut offset = 0usize;
        loop {
            let page = store
                .search_page(&CardQuery { limit: 40, offset, ..Default::default() })
                .expect("search_page");
            assert_eq!(page.total, 250, "total tem de ignorar limit/offset");
            assert_eq!(page.offset, offset);
            if page.items.is_empty() {
                break;
            }
            seen.extend(page.items.iter().map(|c| c.name.clone()));
            offset += 40;
        }

        assert_eq!(seen.len(), 250, "paginação pulou ou repetiu item");
        let mut unique = seen.clone();
        unique.sort();
        unique.dedup();
        assert_eq!(unique.len(), 250, "item repetido entre páginas");

        // Ordenação estável: a concatenação das páginas já sai ordenada.
        let mut ordered = seen.clone();
        ordered.sort();
        assert_eq!(ordered, seen, "ordenação instável entre páginas");
    }

    /// Achado R4: `offset as i64` com valor acima de `i64::MAX` virava negativo,
    /// e o SQLite trata OFFSET negativo como zero — devolvia a PRIMEIRA página
    /// para um pedido de página impossível, sem erro nenhum.
    #[test]
    fn offset_ou_limit_fora_do_sqlite_e_erro_e_nao_primeira_pagina() {
        let store = CardStore::open_in_memory().expect("abrir banco em memória");
        let batch: Vec<ImportedCard> = (0..5).map(|i| imported(i, true)).collect();
        store.import_cards(&batch).expect("import_cards");

        let fora = usize::MAX;
        let pagina = store.search_page(&CardQuery { limit: 10, offset: fora, ..Default::default() });
        assert!(matches!(pagina, Err(DbError::ForaDaFaixa(_))), "{pagina:?}");
        let busca = store.search(&CardQuery { limit: 10, offset: fora, ..Default::default() });
        assert!(matches!(busca, Err(DbError::ForaDaFaixa(_))), "{busca:?}");
        let limite = store.search_page(&CardQuery { limit: fora, ..Default::default() });
        assert!(matches!(limite, Err(DbError::ForaDaFaixa(_))), "{limite:?}");

        // Borda que cabe: página vazia, não erro.
        let vazia = store
            .search_page(&CardQuery { limit: 10, offset: 1_000, ..Default::default() })
            .expect("offset grande mas válido");
        assert!(vazia.items.is_empty());
        assert_eq!(vazia.total, 5);
    }

    #[test]
    fn search_page_filters_by_playable() {
        let store = CardStore::open_in_memory().expect("abrir banco em memória");
        let batch: Vec<ImportedCard> = (0..100).map(|i| imported(i, i % 4 == 0)).collect();
        store.import_cards(&batch).expect("import_cards");

        let playable = store
            .search_page(&CardQuery { playable: Some(true), limit: 200, ..Default::default() })
            .expect("search_page");
        assert_eq!(playable.total, 25);
        assert!(playable.items.iter().all(|c| c.playable));
        assert!(playable.items.iter().all(|c| c.unsupported_reason.is_none()));

        let unsupported = store
            .search_page(&CardQuery { playable: Some(false), limit: 200, ..Default::default() })
            .expect("search_page");
        assert_eq!(unsupported.total, 75);
        assert!(unsupported.items.iter().all(|c| !c.playable));
        assert!(unsupported.items.iter().all(|c| c.unsupported_reason.is_some()));

        let all = store
            .search_page(&CardQuery { limit: 200, ..Default::default() })
            .expect("search_page");
        assert_eq!(all.total, 100);
    }

    #[test]
    fn search_page_filters_by_set_and_mana_value() {
        let store = CardStore::open_in_memory().expect("abrir banco em memória");
        let batch: Vec<ImportedCard> = (0..40).map(|i| imported(i, true)).collect();
        store.import_cards(&batch).expect("import_cards");

        let by_set = store
            .search_page(&CardQuery { set_code: Some("s01".into()), limit: 100, ..Default::default() })
            .expect("search_page");
        assert_eq!(by_set.total, 10, "filtro de set tem de ignorar caixa");
        assert!(by_set.items.iter().all(|c| c.set_code == "S01"));

        let by_mv = store
            .search_page(&CardQuery { mana_value: Some(3), limit: 100, ..Default::default() })
            .expect("search_page");
        assert!(by_mv.total > 0);
        assert!(by_mv.items.iter().all(|c| c.mana_value == 3));
    }

    #[test]
    fn find_by_oracle_id_round_trips_definition() {
        let store = CardStore::open_in_memory().expect("abrir banco em memória");
        let card = imported(3, false);
        store.import_cards(std::slice::from_ref(&card)).expect("import_cards");

        let found = store
            .find_by_oracle_id("oracle-000003")
            .expect("query")
            .expect("carta importada tem de ser encontrada");
        assert_eq!(found.summary.name, card.def.name);
        assert_eq!(found.definition, card.def);
        assert!(!found.summary.playable);
        assert_eq!(found.summary.unsupported_pattern.as_deref(), Some("whenever ~ dies"));
        assert!(found.summary.image_normal.is_some());
        assert!(found.imported_at.is_some(), "imported_at tem de ser preenchido");

        assert!(store.find_by_oracle_id("nao-existe").expect("query").is_none());
    }

    /// O caso que o bug de duas fontes escondia: importar em massa e depois
    /// semear o catálogo curado, no mesmo banco, sem uma fonte comer a outra.
    /// A poda existe para que o catálogo encolha quando o filtro de entrada
    /// fica mais estrito. O que ela NÃO pode fazer é levar junto a carta
    /// curada em Lua — essa não veio de carga nenhuma e não tem carimbo.
    #[test]
    fn prune_removes_stale_import_and_never_touches_curated() {
        let store = CardStore::open_in_memory().expect("abrir banco em memória");

        // Carga velha: 10 cartas importadas, mais o catálogo curado.
        let velha: Vec<ImportedCard> = (0..10).map(|i| imported(i, i % 2 == 0)).collect();
        assert_eq!(store.import_cards(&velha).expect("carga velha"), 10);
        let lua = sample_db();
        store.seed_from(&lua).expect("seed_from");
        let curadas = lua.cards.len() as u64;

        // Carga nova: só 4 das 10 continuam existindo no bulk.
        let nova: Vec<ImportedCard> = (0..4).map(|i| imported(i, true)).collect();
        store.import_cards(&nova).expect("carga nova");
        let vistos: Vec<String> = nova.iter().map(|c| c.oracle_id.clone()).collect();
        assert_eq!(vistos.len(), 4, "a carga nova precisa trazer os ids");

        let removidas = store.prune_imported_except(&vistos).expect("prune");
        assert_eq!(removidas, 6, "as 6 que a carga nova não tocou têm de sair");

        let stats = store.stats().expect("stats");
        assert_eq!(stats.total, 4 + curadas, "sobrou carta de carga velha");

        // O ponto do teste: nenhuma curada sumiu, e todas continuam jogáveis.
        let page = store
            .search_page(&CardQuery { limit: 2_000, ..Default::default() })
            .expect("search_page");
        let sem_oracle = page.items.iter().filter(|c| c.oracle_id.is_none()).count();
        assert_eq!(sem_oracle as u64, curadas, "a poda comeu carta curada em Lua");
        assert!(page.items.iter().filter(|c| c.oracle_id.is_none()).all(|c| c.playable));
    }

    #[test]
    fn seed_after_import_keeps_both_sources() {
        const IMPORTED: usize = 1_000;
        const IMPORTED_PLAYABLE: u64 = 500;

        let store = CardStore::open_in_memory().expect("abrir banco em memória");
        let batch: Vec<ImportedCard> = (0..IMPORTED).map(|i| imported(i, i % 2 == 0)).collect();
        assert_eq!(store.import_cards(&batch).expect("import_cards"), IMPORTED);

        // Semear depois do import é a ordem real: o servidor faz isso a cada
        // subida, sobre um banco que o importador já preencheu.
        let lua = sample_db();
        store.seed_from(&lua).expect("seed_from");
        let curated = lua.cards.len() as u64;

        let stats = store.stats().expect("stats");
        assert_eq!(stats.total, IMPORTED as u64 + curated, "seed comeu carta importada");
        assert_eq!(stats.playable, IMPORTED_PLAYABLE + curated, "carta Lua é sempre jogável");
        assert_eq!(stats.unsupported, IMPORTED as u64 - IMPORTED_PLAYABLE);
        assert_eq!(stats.playable + stats.unsupported, stats.total);

        let playable = store
            .search_page(&CardQuery { playable: Some(true), limit: 2_000, ..Default::default() })
            .expect("search_page");
        assert_eq!(playable.total, IMPORTED_PLAYABLE + curated);
        assert!(playable.items.iter().all(|c| c.playable));
        // Das jogáveis, exatamente 500 vêm do Scryfall (têm `oracle_id`); o
        // resto são as curadas, que continuam de pé lado a lado.
        let from_scryfall = playable.items.iter().filter(|c| c.oracle_id.is_some()).count();
        assert_eq!(from_scryfall as u64, IMPORTED_PLAYABLE);
        assert_eq!(playable.items.len() as u64 - from_scryfall as u64, curated);

        // As curadas continuam encontráveis pelo nome, com o set delas.
        for card in &lua.cards {
            let found =
                store.find_by_name(&card.name).expect("query").expect("carta curada sumiu");
            assert_eq!(&found, card, "carta curada foi alterada pelo import");
        }

        // Reimportar depois do seed continua não duplicando nem ressuscitando.
        store.import_cards(&batch).expect("reimport");
        assert_eq!(store.stats().expect("stats").total, IMPORTED as u64 + curated);
    }

    #[test]
    fn import_round_trips_scryfall_only_columns() {
        let store = CardStore::open_in_memory().expect("abrir banco em memória");
        store.import_cards(&[imported(9, false)]).expect("import_cards");
        let found = store
            .find_by_oracle_id("oracle-000009")
            .expect("query")
            .expect("carta importada existe");
        assert_eq!(found.color_identity.as_deref(), Some("G"));
        assert_eq!(found.keywords.as_deref(), Some("Trample"));
        assert_eq!(found.layout.as_deref(), Some("split"));
    }

    #[test]
    fn catalog_meta_round_trip() {
        let store = CardStore::open_in_memory().expect("abrir banco em memória");
        assert_eq!(store.meta("bulk_updated_at").expect("ler"), None);
        store.set_meta("bulk_updated_at", "2026-08-17").expect("gravar");
        store.set_meta("bulk_updated_at", "2026-08-18").expect("regravar");
        assert_eq!(
            store.meta("bulk_updated_at").expect("ler"),
            Some("2026-08-18".to_string())
        );
    }

    #[test]
    fn default_db_path_follows_env() {
        // Sem tocar na variável de ambiente do processo (testes rodam em
        // paralelo e a env é global): confere só o valor de queda.
        assert_eq!(Path::new(DEFAULT_DB_PATH), Path::new("data/catalog.db"));
        if std::env::var(DB_PATH_ENV).is_err() {
            assert_eq!(default_db_path(), PathBuf::from(DEFAULT_DB_PATH));
        }
    }

    #[test]
    fn now_iso8601_has_expected_shape() {
        let stamp = now_iso8601();
        assert_eq!(stamp.len(), 20, "formato ISO-8601 inesperado: {stamp}");
        assert!(stamp.ends_with('Z'));
        let year: i32 = stamp[..4].parse().expect("ano numérico");
        assert!(year >= 2024, "relógio ou conversão civil errada: {stamp}");
    }

    // ------------------------------------------------------------------
    // Impressões
    // ------------------------------------------------------------------

    fn impressao(id: &str, oracle: Option<&str>, nome: &str, set: &str, lancamento: &str) -> Printing {
        Printing {
            printing_id: id.to_string(),
            oracle_id: oracle.map(str::to_string),
            name: nome.to_string(),
            set_code: set.to_string(),
            set_name: format!("Coleção {set}"),
            collector_num: "1".to_string(),
            released_at: Some(lancamento.to_string()),
            frame_effects: None,
            promo: false,
            image_art_crop: Some(format!("https://exemplo/{id}.jpg")),
            image_normal: Some(format!("https://exemplo/{id}-n.jpg")),
            artist: Some("Artista".to_string()),
            finishes: None,
            promo_types: None,
        }
    }

    #[test]
    fn acabamentos_e_tipos_de_promo_voltam_como_foram_gravados() {
        // É o par que diz que foil a impressão tem de verdade: sem `promo_types`
        // o `foil` de uma galaxy foil seria só "foil".
        let mut store = CardStore::open_in_memory().expect("abrir banco em memória");
        let mut galaxy = impressao("g1", Some("orc-1"), "Scavenger Grounds", "EOS", "2025-08-01");
        galaxy.finishes = Some("foil".to_string());
        galaxy.promo_types = Some("boosterfun,galaxyfoil".to_string());
        let comum = impressao("c1", Some("orc-1"), "Scavenger Grounds", "HOU", "2017-07-14");
        store.import_printings(&[galaxy, comum]).expect("gravar");

        let achadas = store.printings_for(Some("orc-1"), "Scavenger Grounds", None, 10).expect("consultar").items;
        let g = achadas.iter().find(|p| p.printing_id == "g1").expect("galaxy volta");
        assert_eq!(g.finishes.as_deref(), Some("foil"));
        assert_eq!(g.promo_types.as_deref(), Some("boosterfun,galaxyfoil"));
        let c = achadas.iter().find(|p| p.printing_id == "c1").expect("comum volta");
        assert_eq!(c.finishes, None, "sem dado é None, não string vazia");
        assert_eq!(c.promo_types, None);
    }

    #[test]
    fn banco_antigo_sem_colunas_de_acabamento_migra_sem_perder_impressao() {
        // Banco de antes desta coluna: `printings` sem `finishes`/`promo_types`.
        // A migração acrescenta as duas, a linha antiga sobrevive com NULL, e
        // migrar de novo não tenta acrescentar coluna duplicada.
        let conn = Connection::open_in_memory().expect("abrir");
        conn.execute_batch(
            "CREATE TABLE printings (
                printing_id TEXT PRIMARY KEY, oracle_id TEXT, name TEXT NOT NULL,
                set_code TEXT NOT NULL, set_name TEXT NOT NULL, collector_num TEXT NOT NULL,
                released_at TEXT, frame_effects TEXT, promo INTEGER NOT NULL DEFAULT 0,
                image_art_crop TEXT, image_normal TEXT, artist TEXT
             );
             INSERT INTO printings (printing_id, oracle_id, name, set_code, set_name, collector_num)
             VALUES ('velha', 'orc-1', 'Dark Ritual', 'LEA', 'Alpha', '1');",
        )
        .expect("banco antigo");
        let store = CardStore { conn };
        store.init_connection().expect("conexão");
        store.migrate().expect("primeira migração");
        store.migrate().expect("segunda migração é idempotente");

        let colunas = store.column_names("printings").expect("colunas");
        assert!(colunas.iter().any(|c| c == "finishes"));
        assert!(colunas.iter().any(|c| c == "promo_types"));
        let achadas = store.printings_for(Some("orc-1"), "Dark Ritual", None, 10).expect("consultar").items;
        assert_eq!(achadas.len(), 1, "a impressão antiga sobreviveu");
        assert_eq!(achadas[0].finishes, None);
    }

    #[test]
    fn impressoes_voltam_pelo_oracle_id() {
        let mut store = CardStore::open_in_memory().expect("abrir banco em memória");
        store
            .import_printings(&[
                impressao("p1", Some("orc-1"), "Dark Ritual", "LEA", "1993-08-05"),
                impressao("p2", Some("orc-1"), "Dark Ritual", "MSC", "2026-01-01"),
                impressao("p3", Some("orc-2"), "Outra Carta", "LEA", "1993-08-05"),
            ])
            .expect("gravar");

        let achadas = store.printings_for(Some("orc-1"), "Dark Ritual", None, 10).expect("consultar").items;
        assert_eq!(achadas.len(), 2, "só as impressões daquele oracle_id");
        // Mais recente primeiro: quem abre a galeria quer ver a arte nova antes.
        assert_eq!(achadas[0].set_code, "MSC");
        assert_eq!(achadas[1].set_code, "LEA");
    }

    #[test]
    fn impressoes_caem_para_o_nome_quando_nao_ha_oracle_id() {
        // É o caso real das cartas curadas em Lua: elas entram no catálogo sem
        // `oracle_id`, e sem esta queda a galeria delas viria vazia.
        let mut store = CardStore::open_in_memory().expect("abrir banco em memória");
        store
            .import_printings(&[
                impressao("p1", Some("orc-1"), "Dark Ritual", "LEA", "1993-08-05"),
                impressao("p2", Some("orc-1"), "Dark Ritual", "MSC", "2026-01-01"),
                impressao("p3", Some("orc-2"), "Outra Carta", "LEA", "1993-08-05"),
            ])
            .expect("gravar");

        let achadas = store.printings_for(None, "Dark Ritual", None, 10).expect("consultar").items;
        assert_eq!(achadas.len(), 2, "casou pelo nome");
        assert!(achadas.iter().all(|p| p.name == "Dark Ritual"));
    }

    #[test]
    fn reimportar_impressao_atualiza_em_vez_de_duplicar() {
        // Recarregar o bulk do Scryfall tem de refletir o Scryfall de hoje, não
        // somar uma linha nova a cada carga.
        let mut store = CardStore::open_in_memory().expect("abrir banco em memória");
        store
            .import_printings(&[impressao("p1", Some("orc-1"), "Dark Ritual", "LEA", "1993-08-05")])
            .expect("primeira carga");

        let mut atualizada = impressao("p1", Some("orc-1"), "Dark Ritual", "LEA", "1993-08-05");
        atualizada.artist = Some("Artista Novo".to_string());
        store.import_printings(&[atualizada]).expect("segunda carga");

        assert_eq!(store.printing_count().expect("contar"), 1);
        let achadas = store.printings_for(Some("orc-1"), "Dark Ritual", None, 10).expect("consultar").items;
        assert_eq!(achadas[0].artist.as_deref(), Some("Artista Novo"));
    }

    #[test]
    fn limite_de_impressoes_e_respeitado_e_diz_o_total() {
        let mut store = CardStore::open_in_memory().expect("abrir banco em memória");
        let lote: Vec<Printing> = (0..30)
            .map(|i| {
                impressao(
                    &format!("p{i:02}"),
                    Some("orc-1"),
                    "Sol Ring",
                    &format!("S{i:02}"),
                    // Datas distintas: com todas iguais o teste não conseguiria
                    // dizer nada sobre ordenação, que é o que interessa aqui.
                    &format!("20{:02}-01-01", i),
                )
            })
            .collect();
        store.import_printings(&lote).expect("gravar");

        let pagina = store.printings_for(Some("orc-1"), "Sol Ring", None, 8).expect("consultar");
        assert_eq!(pagina.items.len(), 8, "o teto é o teto");
        assert_eq!(pagina.total, 30, "o total tem de contar tudo, não só o que coube");
    }

    #[test]
    fn a_impressao_original_sobrevive_ao_teto() {
        // O defeito que este teste tranca: com `ORDER BY released_at DESC` e
        // corte no teto, a Lightning Bolt de Alpha (1993) não aparecia entre as
        // 60 devolvidas, porque a carta tem 71 reimpressões. A galeria mostrava
        // Secret Lair e promo, e escondia a impressão que o jogador procura.
        let mut store = CardStore::open_in_memory().expect("abrir banco em memória");
        let lote: Vec<Printing> = (0..30)
            .map(|i| {
                impressao(
                    &format!("p{i:02}"),
                    Some("orc-1"),
                    "Lightning Bolt",
                    &format!("S{i:02}"),
                    &format!("20{:02}-01-01", i),
                )
            })
            .chain(std::iter::once(impressao(
                "alpha",
                Some("orc-1"),
                "Lightning Bolt",
                "LEA",
                "1993-08-05",
            )))
            .collect();
        store.import_printings(&lote).expect("gravar");

        let pagina = store.printings_for(Some("orc-1"), "Lightning Bolt", None, 5).expect("consultar");
        assert_eq!(pagina.total, 31);
        assert_eq!(pagina.items.len(), 5);
        assert!(
            pagina.items.iter().any(|p| p.set_code == "LEA"),
            "a impressão original tem de sobreviver ao corte; vieram: {:?}",
            pagina.items.iter().map(|p| &p.set_code).collect::<Vec<_>>()
        );
        // E as outras quatro continuam sendo as mais recentes.
        assert!(pagina.items.iter().any(|p| p.set_code == "S29"), "a mais nova também fica");
    }

    #[test]
    fn sem_corte_a_lista_inteira_volta_sem_duplicar_a_original() {
        // Quando tudo cabe, o reforço da original não pode substituir nada nem
        // repetir uma linha.
        let mut store = CardStore::open_in_memory().expect("abrir banco em memória");
        store
            .import_printings(&[
                impressao("velha", Some("orc-1"), "Dark Ritual", "LEA", "1993-08-05"),
                impressao("nova", Some("orc-1"), "Dark Ritual", "MSC", "2026-01-01"),
            ])
            .expect("gravar");

        let pagina = store.printings_for(Some("orc-1"), "Dark Ritual", None, 10).expect("consultar");
        assert_eq!(pagina.total, 2);
        assert_eq!(pagina.items.len(), 2);
        let ids: Vec<&str> = pagina.items.iter().map(|p| p.printing_id.as_str()).collect();
        assert!(ids.contains(&"velha") && ids.contains(&"nova"), "vieram: {ids:?}");
    }

    #[test]
    fn poda_remove_impressao_que_saiu_do_bulk() {
        // Sem poda, uma impressão que o Scryfall retirou fica órfã para sempre,
        // contando no total e aparecendo na galeria com imagem morta.
        let mut store = CardStore::open_in_memory().expect("abrir banco em memória");
        store
            .import_printings(&[
                impressao("fica", Some("orc-1"), "Dark Ritual", "LEA", "1993-08-05"),
                impressao("sai", Some("orc-1"), "Dark Ritual", "OLD", "1995-01-01"),
            ])
            .expect("gravar");
        assert_eq!(store.printing_count().expect("contar"), 2);

        let removidas = store
            .prune_printings_except(&["fica".to_string()])
            .expect("podar");

        assert_eq!(removidas, 1);
        assert_eq!(store.printing_count().expect("contar"), 1);
        let pagina = store.printings_for(Some("orc-1"), "Dark Ritual", None, 10).expect("consultar");
        assert_eq!(pagina.items.len(), 1);
        assert_eq!(pagina.items[0].printing_id, "fica");
    }

    #[test]
    fn poda_com_lista_completa_nao_remove_nada() {
        let mut store = CardStore::open_in_memory().expect("abrir banco em memória");
        store
            .import_printings(&[
                impressao("a", Some("orc-1"), "Dark Ritual", "LEA", "1993-08-05"),
                impressao("b", Some("orc-1"), "Dark Ritual", "MSC", "2026-01-01"),
            ])
            .expect("gravar");

        let removidas = store
            .prune_printings_except(&["a".to_string(), "b".to_string()])
            .expect("podar");

        assert_eq!(removidas, 0, "carga completa não pode apagar nada");
        assert_eq!(store.printing_count().expect("contar"), 2);
    }

    #[test]
    fn carta_sem_impressao_devolve_lista_vazia_e_nao_erro() {
        // Banco sem a carga de `default_cards` é estado legítimo: a galeria
        // aparece vazia e a carta continua legível.
        let store = CardStore::open_in_memory().expect("abrir banco em memória");
        let achadas = store.printings_for(Some("nao-existe"), "Nada", None, 10).expect("consultar").items;
        assert!(achadas.is_empty());
        assert_eq!(store.printing_count().expect("contar"), 0);
    }

    #[test]
    fn indice_de_colecoes_conta_tudo_mesmo_com_o_teto_cortando() {
        // O caso Forest em miniatura: mais impressões do que o teto devolve. O
        // índice tem de contar as 5, senão a interface não tem como dizer a
        // verdade nem como oferecer a coleção que ficou de fora.
        let mut store = CardStore::open_in_memory().expect("abrir banco em memória");
        store
            .import_printings(&[
                impressao("p1", Some("orc-1"), "Forest", "LEA", "1993-08-05"),
                impressao("p2", Some("orc-1"), "Forest", "UNL", "1993-12-01"),
                impressao("p3", Some("orc-1"), "Forest", "MSC", "2026-01-01"),
                impressao("p4", Some("orc-1"), "Forest", "MSC", "2026-01-02"),
                impressao("p5", Some("orc-1"), "Forest", "NOV", "2026-06-01"),
            ])
            .expect("gravar");

        let pagina = store.printings_for(Some("orc-1"), "Forest", None, 2).expect("consultar");
        assert_eq!(pagina.items.len(), 2, "o teto continua sendo o teto");
        let soma: u64 = pagina.sets.iter().map(|s| s.count).sum();
        assert_eq!(soma, 5, "o índice conta a carta inteira, não a página");

        let codigos: Vec<&str> = pagina.sets.iter().map(|s| s.set_code.as_str()).collect();
        assert_eq!(codigos, ["NOV", "MSC", "UNL", "LEA"], "coleção nova primeiro");
        let msc = pagina.sets.iter().find(|s| s.set_code == "MSC").expect("MSC no índice");
        assert_eq!(msc.count, 2);
        assert_eq!(msc.released_at.as_deref(), Some("2026-01-01"), "data do lançamento");
        assert_eq!(msc.set_name, "Coleção MSC");
    }

    #[test]
    fn recorte_por_colecao_alcanca_o_que_o_teto_escondeu() {
        // Com teto 2 a impressão de UNL não cabe na página geral. Escolher a
        // coleção no índice tem de chegar nela — é o motivo de o recorte
        // existir.
        let mut store = CardStore::open_in_memory().expect("abrir banco em memória");
        store
            .import_printings(&[
                impressao("p1", Some("orc-1"), "Forest", "LEA", "1993-08-05"),
                impressao("p2", Some("orc-1"), "Forest", "UNL", "1993-12-01"),
                impressao("p3", Some("orc-1"), "Forest", "MSC", "2026-01-01"),
                impressao("p4", Some("orc-1"), "Forest", "NOV", "2026-06-01"),
            ])
            .expect("gravar");

        let geral = store.printings_for(Some("orc-1"), "Forest", None, 2).expect("consultar");
        assert!(!geral.items.iter().any(|p| p.set_code == "UNL"), "premissa: UNL ficou fora");

        // Minúscula de propósito: o código chega por URL e o banco guarda em
        // maiúscula.
        let recorte = store.printings_for(Some("orc-1"), "Forest", Some("unl"), 60).expect("recorte");
        assert_eq!(recorte.total, 1, "total passa a ser o da coleção pedida");
        assert_eq!(recorte.items.len(), 1);
        assert_eq!(recorte.items[0].printing_id, "p2");
        let soma: u64 = recorte.sets.iter().map(|s| s.count).sum();
        assert_eq!(soma, 4, "o índice nunca é recortado, senão vira beco sem saída");
    }

    /// A fonte do comportamento é gravada, o gabarito do portão nunca inclui
    /// carta do próprio Forge, e a Lua homônima vence gravando `lua`.
    #[test]
    fn fonte_do_comportamento_gravada_e_lua_vence() {
        let store = CardStore::open_in_memory().expect("abrir");
        let compilada = imported(1, true);
        let mut via_forge = imported(2, true);
        via_forge.behavior_source = Some("forge".into());
        let mut recusada = imported(3, false);
        recusada.forge_recusa = Some("API:Charm: sem regra".into());
        store.import_cards(&[compilada.clone(), via_forge.clone(), recusada]).expect("importar");

        assert_eq!(
            store.jogaveis_por_fonte().expect("contar"),
            vec![(Some("compilador".to_string()), 1), (Some("forge".to_string()), 1)]
        );
        assert_eq!(
            store.oracle_ids_via_forge().expect("ler"),
            std::collections::HashSet::from(["oracle-000002".to_string()])
        );
        let gabarito = store.gabarito_forge().expect("gabarito");
        assert_eq!(gabarito.len(), 1, "linha do Forge não entra no gabarito");
        assert_eq!(gabarito[0].name, compilada.def.name);
        assert_eq!(gabarito[0].behavior_source, "compilador");
        let do_forge = store.jogaveis_da_fonte("forge").expect("fonte forge");
        assert_eq!(do_forge.len(), 1);
        assert_eq!(do_forge[0].name, via_forge.def.name);
        assert!(store.jogaveis_da_fonte("fonte-que-nao-existe").expect("vazio").is_empty());

        store.seed_from(&CardDatabase::new(vec![via_forge.def.clone()])).expect("semear");
        assert!(store.jogaveis_por_fonte().expect("contar").contains(&(Some("lua".to_string()), 1)));
        assert!(store.oracle_ids_via_forge().expect("ler").is_empty(), "a Lua homônima tomou a linha");
    }

    /// Monta uma carta com cor exata, para exercitar os modos de cor.
    fn colorida(nome: &str, cores: Vec<Color>) -> ImportedCard {
        let def = creature(nome, vec![ManaSymbol::Generic(1)], cores, 1, 1);
        ImportedCard {
            oracle_id: format!("oracle-{nome}"),
            def,
            playable: true,
            unsupported_reason: None,
            unsupported_pattern: None,
            image_art_crop: None,
            image_normal: None,
            legalities: None,
            color_identity: None,
            keywords: None,
            layout: Some("normal".to_string()),
            faces: None,
            behavior_source: Some("compilador".to_string()),
            forge_recusa: None,
            mana_cost_cru: None,
            mana_value_cru: None,
        }
    }

    fn nomes(store: &CardStore, q: CardQuery) -> Vec<String> {
        let mut v: Vec<String> =
            store.search_page(&q).expect("search_page").items.into_iter().map(|c| c.name).collect();
        v.sort();
        v
    }

    #[test]
    fn os_quatro_modos_de_cor_sao_de_fato_diferentes() {
        // O erro que este teste tranca: implementar os quatro modos e todos
        // devolverem a mesma coisa. Com um so conjunto de cartas, cada modo
        // tem de recortar um subconjunto DIFERENTE.
        let store = CardStore::open_in_memory().expect("abrir banco em memoria");
        store
            .import_cards(&[
                colorida("Incolor", vec![]),
                colorida("Azul", vec![Color::Blue]),
                colorida("Vermelho", vec![Color::Red]),
                colorida("Izzet", vec![Color::Blue, Color::Red]),
                colorida("Grixis", vec![Color::Blue, Color::Black, Color::Red]),
            ])
            .expect("import_cards");

        let base = |modo: ColorMode, cores: Vec<Color>| CardQuery {
            colors: Some(cores),
            color_mode: modo,
            limit: 50,
            ..Default::default()
        };
        let ur = vec![Color::Blue, Color::Red];

        assert_eq!(
            nomes(&store, base(ColorMode::Intersects, ur.clone())),
            vec!["Azul", "Grixis", "Izzet", "Vermelho"],
            "contem alguma: qualquer carta que tenha azul OU vermelho"
        );
        assert_eq!(
            nomes(&store, base(ColorMode::Exactly, ur.clone())),
            vec!["Izzet"],
            "exatamente: nem mono, nem Grixis que tem preto a mais"
        );
        assert_eq!(
            nomes(&store, base(ColorMode::Including, ur.clone())),
            vec!["Grixis", "Izzet"],
            "incluindo: precisa ter as duas, pode ter outras"
        );
        assert_eq!(
            nomes(&store, base(ColorMode::AtMost, ur)),
            vec!["Azul", "Incolor", "Izzet", "Vermelho"],
            "no maximo: nada fora de UR, e incolor entra"
        );
    }

    #[test]
    fn exatamente_sem_cor_alguma_acha_so_o_incolor() {
        // Lista vazia com  e um pedido legitimo — "incolor" — e nao
        // pode cair na guarda de "lista vazia nao restringe nada".
        let store = CardStore::open_in_memory().expect("abrir banco em memoria");
        store
            .import_cards(&[colorida("Incolor", vec![]), colorida("Azul", vec![Color::Blue])])
            .expect("import_cards");
        assert_eq!(
            nomes(
                &store,
                CardQuery {
                    colors: Some(Vec::new()),
                    color_mode: ColorMode::Exactly,
                    limit: 50,
                    ..Default::default()
                }
            ),
            vec!["Incolor"]
        );
    }

    #[test]
    fn buscar_no_oraculo_nao_casa_o_nome() {
        // A distincao inteira entre  e : procurar "Elf" no texto
        // de regras nao pode trazer carta que so tem "Elf" no nome ou no tipo.
        let store = CardStore::open_in_memory().expect("abrir banco em memoria");
        let mut com_texto = colorida("Atacante Silencioso", vec![Color::Green]);
        com_texto.def.oracle_text = "Whenever this creature attacks, draw a card.".to_string();
        let mut so_no_nome = colorida("Elf Warrior", vec![Color::Green]);
        so_no_nome.def.oracle_text = "Trample.".to_string();
        store.import_cards(&[com_texto, so_no_nome]).expect("import_cards");

        assert_eq!(
            nomes(&store, CardQuery { oracle: Some("draw a card".into()), limit: 50, ..Default::default() }),
            vec!["Atacante Silencioso"]
        );
        assert_eq!(
            nomes(&store, CardQuery { oracle: Some("Elf".into()), limit: 50, ..Default::default() }),
            Vec::<String>::new(),
            "'Elf' esta no NOME e no subtipo, nunca no texto de regras"
        );
        assert_eq!(
            nomes(&store, CardQuery { text: Some("Elf".into()), limit: 50, ..Default::default() }),
            vec!["Elf Warrior"],
            "a busca larga continua achando pelo nome"
        );
    }
}
