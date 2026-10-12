//! Acesso ao bulk data do Scryfall: catálogo, download com cache e streaming.
//!
//! O arquivo tem ~23 MB comprimido e centenas de MB cru. Nada aqui carrega o
//! arquivo inteiro na memória: o download vai direto para disco e a leitura é
//! linha a linha, uma desserialização por linha.
use std::collections::BTreeMap;
use std::fs::File;
use std::io::{BufRead, BufReader, Read, Seek, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::ImportError;

const BULK_ENDPOINT: &str = "https://api.scryfall.com/bulk-data";
/// A API do Scryfall exige User-Agent próprio; cliente genérico é bloqueado.
const USER_AGENT: &str = "MTGPRO/0.1";
const CONNECT_TIMEOUT: Duration = Duration::from_secs(30);
/// O download é de dezenas de MB — timeout global curto derrubaria a conexão
/// no meio em rede lenta.
const DOWNLOAD_TIMEOUT: Duration = Duration::from_secs(900);
/// Bulk que tem uma linha por IMPRESSÃO. `oracle_cards` tem uma por carta, e é
/// por isso que ele nunca poderia responder "quais são as outras artes" nem
/// "esta carta chegou a sair em papel".
pub const PRINTINGS_BULK: &str = "default_cards";

// ---------------------------------------------------------------------------
// Catálogo de bulk
// ---------------------------------------------------------------------------

/// Uma entrada do catálogo `/bulk-data`.
#[derive(Debug, Clone, Deserialize)]
pub struct BulkItem {
    #[serde(rename = "type")]
    pub kind: String,
    #[serde(default)]
    pub updated_at: Option<String>,
    #[serde(default)]
    pub jsonl_download_uri: Option<String>,
    #[serde(default)]
    pub download_uri: Option<String>,
    #[serde(default)]
    pub compressed_size: Option<u64>,
    #[serde(default)]
    pub size: Option<u64>,
}

impl BulkItem {
    /// URI preferida: JSONL quando existe, senão o JSON monolítico. O leitor
    /// de `stream_cards` tolera os dois formatos.
    pub fn best_uri(&self) -> Option<&str> {
        self.jsonl_download_uri.as_deref().or(self.download_uri.as_deref())
    }
}

#[derive(Deserialize)]
struct BulkList {
    #[serde(default)]
    data: Vec<BulkItem>,
}

fn agent(timeout: Duration) -> ureq::Agent {
    let config = ureq::Agent::config_builder()
        .timeout_global(Some(timeout))
        .timeout_connect(Some(CONNECT_TIMEOUT))
        .build();
    config.into()
}

/// Lista as entradas de bulk disponíveis, na ordem em que o Scryfall devolve.
pub fn fetch_catalog() -> Result<Vec<BulkItem>, ImportError> {
    let body = get_text(BULK_ENDPOINT)?;
    let list: BulkList = serde_json::from_str(&body)
        .map_err(|e| ImportError::Api(format!("catálogo de bulk ilegível: {e}")))?;
    if list.data.is_empty() {
        return Err(ImportError::Api("catálogo de bulk veio vazio".into()));
    }
    Ok(list.data)
}

fn get_text(url: &str) -> Result<String, ImportError> {
    let mut response = agent(CONNECT_TIMEOUT * 2)
        .get(url)
        .header("User-Agent", USER_AGENT)
        .header("Accept", "application/json")
        .call()
        .map_err(|e| ImportError::Http { url: url.to_string(), message: e.to_string() })?;
    response
        .body_mut()
        .read_to_string()
        .map_err(|e| ImportError::Http { url: url.to_string(), message: e.to_string() })
}

// ---------------------------------------------------------------------------
// Download com cache
// ---------------------------------------------------------------------------

/// O que fica gravado ao lado do arquivo baixado, para saber se ele ainda vale.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CacheMeta {
    pub kind: String,
    pub updated_at: String,
    pub uri: String,
    pub bytes: u64,
}

#[derive(Debug, Clone)]
pub struct DownloadOutcome {
    pub path: PathBuf,
    pub updated_at: String,
    /// `false` quando o cache já estava em dia e nada foi baixado.
    pub downloaded: bool,
    pub bytes: u64,
}

fn data_path(cache_dir: &Path, kind: &str) -> PathBuf {
    cache_dir.join(format!("{kind}.jsonl.gz"))
}

fn meta_path(cache_dir: &Path, kind: &str) -> PathBuf {
    cache_dir.join(format!("{kind}.meta.json"))
}

fn io_err(path: &Path, source: std::io::Error) -> ImportError {
    ImportError::Io { path: path.display().to_string(), source }
}

/// Lê o `.meta.json` do cache. Meta corrompida não é erro fatal: significa
/// apenas "não sei o que tem em disco", e o download acontece de novo.
/// Metadado do bulk em cache. Público porque o modo offline precisa do
/// `updated_at` gravado: sem ele o relatório sai carimbado com "cache" e
/// perde a única informação que diz de QUANDO são os números.
pub fn cached_meta(cache_dir: &Path, kind: &str) -> Option<CacheMeta> {
    read_meta(cache_dir, kind)
}

fn read_meta(cache_dir: &Path, kind: &str) -> Option<CacheMeta> {
    let raw = std::fs::read_to_string(meta_path(cache_dir, kind)).ok()?;
    serde_json::from_str(&raw).ok()
}

/// Baixa o bulk `kind` para `cache_dir`, pulando o download quando o
/// `updated_at` em cache já é o do catálogo.
pub fn download_bulk(kind: &str, cache_dir: &Path) -> Result<DownloadOutcome, ImportError> {
    let catalog = fetch_catalog()?;
    let item = catalog
        .into_iter()
        .find(|i| i.kind == kind)
        .ok_or_else(|| ImportError::UnknownBulk(kind.to_string()))?;
    download_item(&item, cache_dir)
}

/// Mesma coisa que `download_bulk`, sem consultar a API de novo quando o
/// chamador já tem o item em mãos.
pub fn download_item(item: &BulkItem, cache_dir: &Path) -> Result<DownloadOutcome, ImportError> {
    let updated_at = item
        .updated_at
        .clone()
        .ok_or_else(|| ImportError::Api(format!("bulk '{}' sem updated_at", item.kind)))?;
    let uri = item
        .best_uri()
        .ok_or_else(|| ImportError::Api(format!("bulk '{}' sem URI de download", item.kind)))?
        .to_string();

    std::fs::create_dir_all(cache_dir).map_err(|e| io_err(cache_dir, e))?;
    let target = data_path(cache_dir, &item.kind);

    if let Some(meta) = read_meta(cache_dir, &item.kind) {
        if meta.updated_at == updated_at && target.is_file() {
            let bytes = std::fs::metadata(&target).map(|m| m.len()).unwrap_or(meta.bytes);
            return Ok(DownloadOutcome { path: target, updated_at, downloaded: false, bytes });
        }
    }

    // Baixa para arquivo temporário e só então renomeia: download interrompido
    // não pode ficar em disco parecendo cache válido.
    let temp = cache_dir.join(format!("{}.part", item.kind));
    let bytes = download_to_file(&uri, &temp)?;
    std::fs::rename(&temp, &target).map_err(|e| io_err(&target, e))?;

    let meta = CacheMeta { kind: item.kind.clone(), updated_at: updated_at.clone(), uri, bytes };
    let meta_json = serde_json::to_string_pretty(&meta)?;
    let mp = meta_path(cache_dir, &item.kind);
    std::fs::write(&mp, meta_json).map_err(|e| io_err(&mp, e))?;

    Ok(DownloadOutcome { path: target, updated_at, downloaded: true, bytes })
}

fn download_to_file(url: &str, dest: &Path) -> Result<u64, ImportError> {
    let mut response = agent(DOWNLOAD_TIMEOUT)
        .get(url)
        .header("User-Agent", USER_AGENT)
        .header("Accept", "application/x-ndjson")
        .call()
        .map_err(|e| ImportError::Http { url: url.to_string(), message: e.to_string() })?;

    let mut reader = response.body_mut().as_reader();
    let file = File::create(dest).map_err(|e| io_err(dest, e))?;
    let mut writer = std::io::BufWriter::new(file);
    let copied = std::io::copy(&mut reader, &mut writer)
        .map_err(|e| ImportError::Http { url: url.to_string(), message: e.to_string() })?;
    writer.flush().map_err(|e| io_err(dest, e))?;
    Ok(copied)
}

// ---------------------------------------------------------------------------
// Leitura em streaming
// ---------------------------------------------------------------------------

const GZIP_MAGIC: [u8; 2] = [0x1f, 0x8b];

/// Abre o JSONL já descomprimido quando for gzip.
///
/// A compressão é detectada pelos bytes mágicos, não pela extensão: o cliente
/// HTTP pode ter descomprimido a resposta no caminho, e nesse caso o arquivo
/// com nome `.gz` está cru.
fn open_maybe_gzip(path: &Path) -> Result<Box<dyn BufRead>, ImportError> {
    let mut file = File::open(path).map_err(|e| io_err(path, e))?;
    let mut magic = [0u8; 2];
    let gzipped = match file.read_exact(&mut magic) {
        Ok(()) => magic == GZIP_MAGIC,
        // Arquivo com menos de dois bytes: vazio para todos os efeitos.
        Err(_) => false,
    };
    file.rewind().map_err(|e| io_err(path, e))?;

    Ok(if gzipped {
        Box::new(BufReader::with_capacity(
            1 << 16,
            flate2::read::MultiGzDecoder::new(BufReader::with_capacity(1 << 16, file)),
        ))
    } else {
        Box::new(BufReader::with_capacity(1 << 16, file))
    })
}

/// Iterador sobre as cartas de um JSONL, comprimido ou não.
pub struct CardStream {
    reader: Box<dyn BufRead>,
    path: String,
    line_no: u64,
    line: String,
    finished: bool,
}

impl CardStream {
    pub fn open(path: &Path) -> Result<CardStream, ImportError> {
        Ok(CardStream {
            reader: open_maybe_gzip(path)?,
            path: path.display().to_string(),
            line_no: 0,
            line: String::new(),
            finished: false,
        })
    }

    pub fn line_no(&self) -> u64 {
        self.line_no
    }
}

impl Iterator for CardStream {
    type Item = Result<ScryfallCard, ImportError>;

    fn next(&mut self) -> Option<Self::Item> {
        loop {
            if self.finished {
                return None;
            }
            self.line.clear();
            match self.reader.read_line(&mut self.line) {
                Ok(0) => {
                    self.finished = true;
                    return None;
                }
                Ok(_) => {
                    self.line_no += 1;
                    let Some(trimmed) = json_line(&self.line) else {
                        continue;
                    };
                    let parsed = serde_json::from_str::<ScryfallCard>(trimmed).map_err(|e| {
                        ImportError::Json { path: self.path.clone(), line: self.line_no, source: e }
                    });
                    return Some(parsed);
                }
                Err(e) => {
                    self.finished = true;
                    return Some(Err(ImportError::Io { path: self.path.clone(), source: e }));
                }
            }
        }
    }
}

/// Itera as cartas de um JSONL sem carregar o arquivo na memória.
pub fn stream_cards(path: &Path) -> Result<CardStream, ImportError> {
    CardStream::open(path)
}

/// A parte da linha que vale desserializar, ou `None` quando não há objeto.
///
/// Tolera o bulk em formato de array JSON: as linhas `[`, `]` e a vírgula
/// final não são objetos de carta.
fn json_line(raw: &str) -> Option<&str> {
    let trimmed = raw.trim().trim_end_matches(',');
    if trimmed.is_empty() || trimmed == "[" || trimmed == "]" {
        return None;
    }
    Some(trimmed)
}

// ---------------------------------------------------------------------------
// Quem existe em papel
// ---------------------------------------------------------------------------

/// Os únicos dois campos que interessam ao varrer o bulk por impressão.
///
/// Desserializar a `ScryfallCard` inteira nas 116 mil linhas do
/// `default_cards` alocaria dezenas de campos que ninguém lê. O serde ainda
/// percorre o resto do objeto, mas não constrói nada dele.
#[derive(Deserialize)]
struct PaperProbe {
    #[serde(default)]
    oracle_id: Option<String>,
    #[serde(default)]
    games: Option<Vec<String>>,
}

/// Os `oracle_id` que têm ao menos uma impressão em papel.
///
/// Ausente do conjunto significa digital de verdade — Alchemy, cartas `A-`
/// rebalanceadas, Shandalar de PC, o cartucho de Sega — e essas continuam
/// recusadas.
#[derive(Debug, Default, Clone)]
pub struct PaperOracles {
    ids: std::collections::HashSet<String>,
    /// Linhas que nem chegaram a ser JSON. Uma linha podre não pode derrubar
    /// as outras 116 mil, mas sumir em silêncio esconderia um bulk corrompido.
    pub unreadable: u64,
}

impl PaperOracles {
    pub fn contains(&self, oracle_id: &str) -> bool {
        self.ids.contains(oracle_id)
    }

    pub fn len(&self) -> usize {
        self.ids.len()
    }

    pub fn is_empty(&self) -> bool {
        self.ids.is_empty()
    }
}

impl FromIterator<String> for PaperOracles {
    fn from_iter<T: IntoIterator<Item = String>>(iter: T) -> Self {
        PaperOracles { ids: iter.into_iter().collect(), unreadable: 0 }
    }
}

/// O conjunto lido do cache. `None` quando o bulk por impressão não está lá —
/// e aí só resta o `games` da linha, que é o que havia antes deste conserto.
pub fn cached_paper_oracles(cache_dir: &Path) -> Result<Option<PaperOracles>, ImportError> {
    let path = data_path(cache_dir, PRINTINGS_BULK);
    if !path.is_file() {
        return Ok(None);
    }
    paper_oracle_ids(&path).map(Some)
}

/// Varre o bulk por IMPRESSÃO e devolve quem já saiu em papel.
///
/// Existe porque o `oracle_cards` traz UMA impressão representativa por carta,
/// escolhida pelo Scryfall, e o `games` da linha é o daquela impressão. Quando
/// a escolhida é a de MTGO — Masters Edition, Vintage Masters, Tempest
/// Remastered —, a carta inteira parecia digital e saía do catálogo: Tundra,
/// Wheel of Fortune, Palinchron, Goblin Lackey. A resposta certa não existe no
/// `oracle_cards`; só o bulk por impressão a tem.
///
/// Deliberadamente não há atalho por nome de coleção: uma coleção nova de MTGO
/// voltaria a quebrar isto em silêncio, que é exatamente o defeito consertado
/// aqui.
pub fn paper_oracle_ids(path: &Path) -> Result<PaperOracles, ImportError> {
    let mut reader = open_maybe_gzip(path)?;
    let mut out = PaperOracles::default();
    let mut line = String::new();
    loop {
        line.clear();
        match reader.read_line(&mut line) {
            Ok(0) => break,
            Ok(_) => {}
            Err(e) => return Err(ImportError::Io { path: path.display().to_string(), source: e }),
        }
        let Some(trimmed) = json_line(&line) else {
            continue;
        };
        let Ok(probe) = serde_json::from_str::<PaperProbe>(trimmed) else {
            out.unreadable += 1;
            continue;
        };
        let paper = probe.games.as_ref().is_some_and(|g| g.iter().any(|x| x == "paper"));
        if let (true, Some(id)) = (paper, probe.oracle_id) {
            out.ids.insert(id);
        }
    }
    Ok(out)
}

// ---------------------------------------------------------------------------
// A carta como o Scryfall entrega
// ---------------------------------------------------------------------------

/// Subconjunto dos campos do Scryfall que este projeto usa.
///
/// Todo campo é opcional de propósito: ficha não tem `oracle_id`, carta de duas
/// faces não tem `oracle_text` na raiz, e o Scryfall acrescenta e remove campo
/// sem aviso. Uma carta esquisita tem que virar contador de descarte, nunca
/// pânico.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct ScryfallCard {
    /// `id` do Scryfall — identidade da IMPRESSÃO, não da carta. No bulk
    /// `oracle_cards` é irrelevante (uma linha por carta); no `default_cards`
    /// é a chave primária de `printings`.
    #[serde(default)]
    pub id: Option<String>,
    #[serde(default)]
    pub oracle_id: Option<String>,
    #[serde(default)]
    pub name: Option<String>,
    /// Nome por extenso da coleção. `set` traz a sigla; a interface mostra o
    /// nome, porque "Limited Edition Alpha" diz o que "LEA" não diz.
    #[serde(default)]
    pub set_name: Option<String>,
    #[serde(default)]
    pub released_at: Option<String>,
    /// `showcase`, `extendedart`, `borderless`… é o que distingue duas artes
    /// da mesma coleção.
    #[serde(default)]
    pub frame_effects: Option<Vec<String>>,
    #[serde(default)]
    pub promo: Option<bool>,
    /// `nonfoil`, `foil`, `etched`: os acabamentos em que a impressão existe.
    #[serde(default)]
    pub finishes: Option<Vec<String>>,
    /// Tipos de promo — inclusive o foil especial (`galaxyfoil`, `surgefoil`…).
    #[serde(default)]
    pub promo_types: Option<Vec<String>>,
    #[serde(default)]
    pub mana_cost: Option<String>,
    #[serde(default)]
    pub cmc: Option<f64>,
    #[serde(default)]
    pub type_line: Option<String>,
    #[serde(default)]
    pub oracle_text: Option<String>,
    #[serde(default)]
    pub power: Option<String>,
    #[serde(default)]
    pub toughness: Option<String>,
    #[serde(default)]
    pub loyalty: Option<String>,
    #[serde(default)]
    pub colors: Option<Vec<String>>,
    #[serde(default)]
    pub color_identity: Option<Vec<String>>,
    #[serde(default)]
    pub keywords: Option<Vec<String>>,
    #[serde(default)]
    pub rarity: Option<String>,
    #[serde(default)]
    pub set: Option<String>,
    #[serde(default)]
    pub collector_number: Option<String>,
    #[serde(default)]
    pub artist: Option<String>,
    #[serde(default)]
    pub image_uris: Option<BTreeMap<String, String>>,
    #[serde(default)]
    pub card_faces: Option<Vec<CardFace>>,
    #[serde(default)]
    pub layout: Option<String>,
    #[serde(default)]
    pub legalities: Option<BTreeMap<String, String>>,
    #[serde(default)]
    pub digital: Option<bool>,
    #[serde(default)]
    pub games: Option<Vec<String>>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct CardFace {
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub mana_cost: Option<String>,
    #[serde(default)]
    pub type_line: Option<String>,
    #[serde(default)]
    pub oracle_text: Option<String>,
    #[serde(default)]
    pub power: Option<String>,
    #[serde(default)]
    pub toughness: Option<String>,
    #[serde(default)]
    pub loyalty: Option<String>,
    #[serde(default)]
    pub colors: Option<Vec<String>>,
    #[serde(default)]
    pub artist: Option<String>,
    #[serde(default)]
    pub image_uris: Option<BTreeMap<String, String>>,
}

impl ScryfallCard {
    /// Face de referência para os campos que não existem na raiz de carta
    /// multiface. Não torna a carta jogável — só evita perder metadado.
    pub fn front_face(&self) -> Option<&CardFace> {
        self.card_faces.as_ref().and_then(|f| f.first())
    }

    pub fn effective_mana_cost(&self) -> Option<&str> {
        match self.mana_cost.as_deref() {
            Some(s) if !s.is_empty() => Some(s),
            _ => self.front_face().and_then(|f| f.mana_cost.as_deref()),
        }
    }

    pub fn effective_type_line(&self) -> Option<&str> {
        match self.type_line.as_deref() {
            Some(s) if !s.is_empty() => Some(s),
            _ => self.front_face().and_then(|f| f.type_line.as_deref()),
        }
    }

    pub fn effective_oracle_text(&self) -> &str {
        match self.oracle_text.as_deref() {
            Some(s) => s,
            None => self.front_face().and_then(|f| f.oracle_text.as_deref()).unwrap_or(""),
        }
    }

    pub fn effective_power(&self) -> Option<&str> {
        self.power.as_deref().or_else(|| self.front_face().and_then(|f| f.power.as_deref()))
    }

    pub fn effective_toughness(&self) -> Option<&str> {
        self.toughness.as_deref().or_else(|| self.front_face().and_then(|f| f.toughness.as_deref()))
    }

    pub fn effective_loyalty(&self) -> Option<&str> {
        self.loyalty.as_deref().or_else(|| self.front_face().and_then(|f| f.loyalty.as_deref()))
    }

    pub fn effective_artist(&self) -> Option<&str> {
        self.artist.as_deref().or_else(|| self.front_face().and_then(|f| f.artist.as_deref()))
    }

    /// URL de imagem para a UI. Prefere a raiz; carta de duas faces só tem
    /// imagem por face.
    pub fn image(&self, key: &str) -> Option<&str> {
        if let Some(map) = &self.image_uris {
            if let Some(url) = map.get(key) {
                return Some(url.as_str());
            }
        }
        self.front_face()
            .and_then(|f| f.image_uris.as_ref())
            .and_then(|m| m.get(key))
            .map(|s| s.as_str())
    }

    pub fn is_multiface(&self) -> bool {
        self.card_faces.as_ref().map(|f| f.len() > 1).unwrap_or(false)
    }

    // -----------------------------------------------------------------------
    // Leitura por face
    //
    // Os `effective_*` acima existem para *metadado*: eles caem na face da
    // frente só para não perder informação. Os `face_*` abaixo existem para
    // *compilação*, e a diferença importa: quando o compilador escolheu ler a
    // face 0 de "Fire // Ice", o custo é `{1}{R}`, nunca `{1}{R} // {1}{U}`
    // da raiz. Por isso aqui não há queda para a raiz nos campos de regra
    // (custo, tipo, texto, P/T, cor) — só nos de apresentação (artista,
    // imagem), onde a raiz é a fonte certa em carta dividida.
    // -----------------------------------------------------------------------

    /// Quantas faces vieram em `card_faces`. Zero quando o campo não veio.
    pub fn face_count(&self) -> usize {
        self.card_faces.as_ref().map(|f| f.len()).unwrap_or(0)
    }

    /// A face de índice `i`, se existir. Índice fora da lista é caso normal —
    /// o Scryfall muda a quantidade de faces sem aviso —, nunca panic.
    pub fn face(&self, i: usize) -> Option<&CardFace> {
        self.card_faces.as_ref().and_then(|f| f.get(i))
    }

    /// Resolve `face` para a `CardFace` correspondente. `None` (raiz) e índice
    /// inexistente dão o mesmo resultado: nenhuma face.
    fn chosen(&self, face: Option<usize>) -> Option<&CardFace> {
        face.and_then(|i| self.face(i))
    }

    /// Nome da face escolhida — é ele que o texto de oráculo usa para falar de
    /// si. Cai no nome da carta inteira quando não há face.
    pub fn face_name(&self, face: Option<usize>) -> &str {
        match self.chosen(face).and_then(|f| f.name.as_deref()) {
            Some(n) if !n.is_empty() => n,
            _ => self.name.as_deref().unwrap_or(""),
        }
    }

    pub fn face_mana_cost(&self, face: Option<usize>) -> Option<&str> {
        match self.chosen(face) {
            Some(f) => f.mana_cost.as_deref(),
            None => self.mana_cost.as_deref(),
        }
    }

    pub fn face_type_line(&self, face: Option<usize>) -> Option<&str> {
        match self.chosen(face) {
            Some(f) => f.type_line.as_deref(),
            None => self.type_line.as_deref(),
        }
    }

    pub fn face_oracle_text(&self, face: Option<usize>) -> &str {
        match self.chosen(face) {
            Some(f) => f.oracle_text.as_deref().unwrap_or(""),
            None => self.oracle_text.as_deref().unwrap_or(""),
        }
    }

    pub fn face_power(&self, face: Option<usize>) -> Option<&str> {
        match self.chosen(face) {
            Some(f) => f.power.as_deref(),
            None => self.power.as_deref(),
        }
    }

    pub fn face_toughness(&self, face: Option<usize>) -> Option<&str> {
        match self.chosen(face) {
            Some(f) => f.toughness.as_deref(),
            None => self.toughness.as_deref(),
        }
    }

    pub fn face_loyalty(&self, face: Option<usize>) -> Option<&str> {
        match self.chosen(face) {
            Some(f) => f.loyalty.as_deref(),
            None => self.loyalty.as_deref(),
        }
    }

    /// Cores impressas da face. Carta de duas faces não traz `colors` na raiz,
    /// e sem esta queda um Delver azul viraria incolor no banco.
    pub fn face_colors(&self, face: Option<usize>) -> Option<&Vec<String>> {
        match self.chosen(face).and_then(|f| f.colors.as_ref()) {
            Some(c) => Some(c),
            None => self.colors.as_ref(),
        }
    }

    /// Artista e imagem são apresentação: carta dividida traz os dois só na
    /// raiz, carta de duas faces só na face. Aqui a queda vale nos dois
    /// sentidos.
    pub fn face_artist(&self, face: Option<usize>) -> Option<&str> {
        self.chosen(face).and_then(|f| f.artist.as_deref()).or(self.artist.as_deref())
    }

    pub fn face_image(&self, face: Option<usize>, key: &str) -> Option<&str> {
        let from_face = self
            .chosen(face)
            .and_then(|f| f.image_uris.as_ref())
            .and_then(|m| m.get(key))
            .map(String::as_str);
        match from_face {
            Some(url) => Some(url),
            None => self.image_uris.as_ref().and_then(|m| m.get(key)).map(String::as_str),
        }
    }
}

// ---------------------------------------------------------------------------
// Filtro de entrada
// ---------------------------------------------------------------------------

/// Por que uma carta nem chega a ser compilada. Cada motivo é contado, porque
/// "descartei 1.900 fichas" é informação e "descartei 1.900 cartas" não é.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reject {
    /// Ficha, emblema, série de arte: objeto de jogo que não é carta.
    NonCardLayout,
    /// Carta de formato casual (plano, esquema, vanguard) sem regras no motor.
    UnsupportedFormat,
    /// Só existe em cliente digital (Arena/MTGO); não é carta de papel.
    NotPaper,
    /// Sem nome ou sem linha de tipo: registro inutilizável.
    Malformed,
}

impl Reject {
    pub fn label(self) -> &'static str {
        match self {
            Reject::NonCardLayout => "layout nao-carta (ficha/emblema/art series/front card)",
            Reject::UnsupportedFormat => "formato sem regras no motor (plano/esquema/vanguard)",
            Reject::NotPaper => "nao existe em papel",
            Reject::Malformed => "registro sem nome ou sem linha de tipo",
        }
    }
}

/// Layouts que não são cartas de jogo — nunca entram no catálogo.
///
/// `front_card` é a capa de tema de Jumpstart: linha de tipo literalmente
/// `"Card"`, sem custo e sem texto de regras. Entrava no catálogo e virava a
/// segunda maior causa de "não jogável" (`tipo 'Card'`), escondendo trabalho
/// real atrás de 291 linhas que nunca serão carta.
const NON_CARD_LAYOUTS: [&str; 7] = [
    "token",
    "double_faced_token",
    "emblem",
    "art_series",
    "reversible_card",
    "minigame",
    "front_card",
];

/// Layouts de formatos casuais que o motor não implementa.
const UNSUPPORTED_FORMAT_LAYOUTS: [&str; 6] =
    ["planar", "scheme", "vanguard", "augment", "host", "attraction"];

/// Decide se a carta entra no catálogo. `None` significa aceita.
///
/// `paper` é o conjunto de `oracle_id` com impressão em papel, vindo do bulk
/// por impressão (ver `paper_oracle_ids`). Ele é a autoridade sobre "existe em
/// papel"; o `games` da linha só responde pela impressão que o Scryfall
/// escolheu representar a carta, e essa pode ser a de MTGO. Sem o conjunto —
/// `None` —, sobra o `games`, que é o que havia antes e recusa ~1.000 cartas de
/// papel; por isso `sync` avisa em voz alta quando cai nesse caminho.
pub fn reject_reason(card: &ScryfallCard, paper: Option<&PaperOracles>) -> Option<Reject> {
    let layout = card.layout.as_deref().unwrap_or("normal");
    if NON_CARD_LAYOUTS.contains(&layout) {
        return Some(Reject::NonCardLayout);
    }
    if UNSUPPORTED_FORMAT_LAYOUTS.contains(&layout) {
        return Some(Reject::UnsupportedFormat);
    }
    if !exists_on_paper(card, paper) {
        return Some(Reject::NotPaper);
    }
    let has_name = card.name.as_deref().map(|n| !n.trim().is_empty()).unwrap_or(false);
    let has_type = card.effective_type_line().map(|t| !t.trim().is_empty()).unwrap_or(false);
    if !has_name || !has_type {
        return Some(Reject::Malformed);
    }
    None
}

/// A carta saiu em papel alguma vez?
///
/// O `games` da própria linha basta para responder "sim" — ele já é uma
/// impressão de papel. Só o "não" precisa de segunda opinião, e é aí que o
/// conjunto por `oracle_id` entra.
fn exists_on_paper(card: &ScryfallCard, paper: Option<&PaperOracles>) -> bool {
    if card.games.as_ref().is_some_and(|g| g.iter().any(|x| x == "paper")) {
        return true;
    }
    match (paper, card.oracle_id.as_deref()) {
        (Some(set), Some(id)) => set.contains(id),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]
    // `Write` já vem de `use super::*`; o módulo o importa no topo.
    use super::*;

    fn card_json(extra: &str) -> String {
        format!(
            r#"{{"oracle_id":"abc","name":"Shock","mana_cost":"{{R}}","cmc":1.0,
             "type_line":"Instant","oracle_text":"Shock deals 2 damage to any target.",
             "rarity":"common","set":"m21","collector_number":"159",
             "layout":"normal","games":["paper","arena"]{extra}}}"#
        )
        .replace('\n', "")
    }

    #[test]
    fn stream_reads_plain_jsonl_line_by_line() {
        let dir = std::env::temp_dir().join("mtg_import_stream_plain");
        std::fs::create_dir_all(&dir).expect("criar diretório de teste");
        let path = dir.join("cards.jsonl");
        let mut f = File::create(&path).expect("criar arquivo");
        writeln!(f, "{}", card_json("")).expect("escrever");
        writeln!(f).expect("escrever linha vazia");
        writeln!(f, "{}", card_json(r#","artist":"Jim""#)).expect("escrever");
        drop(f);

        let cards: Vec<_> = stream_cards(&path).expect("abrir").collect();
        assert_eq!(cards.len(), 2, "linha vazia não pode virar carta");
        let first = cards[0].as_ref().expect("primeira carta");
        assert_eq!(first.name.as_deref(), Some("Shock"));
        let second = cards[1].as_ref().expect("segunda carta");
        assert_eq!(second.effective_artist(), Some("Jim"));
        std::fs::remove_file(&path).ok();
    }

    #[test]
    fn stream_reads_gzipped_jsonl() {
        let dir = std::env::temp_dir().join("mtg_import_stream_gz");
        std::fs::create_dir_all(&dir).expect("criar diretório de teste");
        let path = dir.join("cards.jsonl.gz");
        let file = File::create(&path).expect("criar arquivo");
        let mut enc = flate2::write::GzEncoder::new(file, flate2::Compression::fast());
        writeln!(enc, "{}", card_json("")).expect("escrever");
        enc.finish().expect("fechar gzip");

        let cards: Vec<_> = stream_cards(&path).expect("abrir").collect();
        assert_eq!(cards.len(), 1);
        assert!(cards[0].is_ok(), "linha gzipada deve desserializar");
        std::fs::remove_file(&path).ok();
    }

    #[test]
    fn missing_fields_never_panic() {
        // Carta de duas faces: sem oracle_text, sem power na raiz.
        let raw = r#"{"name":"Delver of Secrets // Insectile Aberration","layout":"transform",
          "games":["paper"],"card_faces":[{"name":"Delver of Secrets","mana_cost":"{U}",
          "type_line":"Creature — Human Wizard","oracle_text":"At the beginning of your upkeep, look at the top card.",
          "power":"1","toughness":"1"}]}"#;
        let card: ScryfallCard = serde_json::from_str(raw).expect("desserializar");
        assert_eq!(card.effective_power(), Some("1"));
        assert!(card.effective_oracle_text().contains("upkeep"));
        assert_eq!(card.effective_type_line(), Some("Creature — Human Wizard"));
        assert_eq!(card.oracle_id, None);
    }

    #[test]
    fn rejects_are_classified() {
        let token: ScryfallCard =
            serde_json::from_str(r#"{"name":"Soldier","layout":"token","type_line":"Token Creature","games":["paper"]}"#)
                .expect("desserializar");
        assert_eq!(reject_reason(&token, None), Some(Reject::NonCardLayout));

        let arena_only: ScryfallCard =
            serde_json::from_str(r#"{"name":"Alrund's Epiphany","layout":"normal","type_line":"Sorcery","games":["arena"]}"#)
                .expect("desserializar");
        assert_eq!(reject_reason(&arena_only, None), Some(Reject::NotPaper));

        let no_type: ScryfallCard =
            serde_json::from_str(r#"{"name":"Coisa","layout":"normal","games":["paper"]}"#)
                .expect("desserializar");
        assert_eq!(reject_reason(&no_type, None), Some(Reject::Malformed));

        let ok: ScryfallCard = serde_json::from_str(&card_json("")).expect("desserializar");
        assert_eq!(reject_reason(&ok, None), None);
    }

    /// Tundra é o caso real: dezenas de impressões em papel, e o `oracle_cards`
    /// entrega a de Vintage Masters, com `games:["mtgo"]`. Sem o conjunto por
    /// impressão ela é recusada — e essa metade do teste é o que falharia se a
    /// consulta ao conjunto fosse removida.
    #[test]
    fn mtgo_printing_of_a_paper_card_is_accepted() {
        let tundra: ScryfallCard = serde_json::from_str(
            r#"{"oracle_id":"tundra-oid","name":"Tundra","layout":"normal",
                "type_line":"Land — Plains Island","games":["mtgo"]}"#,
        )
        .expect("desserializar");

        assert_eq!(
            reject_reason(&tundra, None),
            Some(Reject::NotPaper),
            "só o `games` da linha ainda recusa — é o defeito que o conjunto conserta"
        );

        let paper: PaperOracles = ["tundra-oid".to_string()].into_iter().collect();
        assert_eq!(reject_reason(&tundra, Some(&paper)), None);
    }

    /// Recorte real do `default_cards` (Scavenger Grounds, EOS): o foil desta
    /// impressão é galaxy foil, e só `promo_types` diz isso — `finishes` diz
    /// apenas "foil".
    #[test]
    fn finishes_and_promo_types_are_read_from_the_bulk() {
        let galaxy: ScryfallCard = serde_json::from_str(
            r#"{"id":"g1","name":"Scavenger Grounds","finishes":["foil"],
                "promo_types":["boosterfun","galaxyfoil"]}"#,
        )
        .expect("desserializar");
        assert_eq!(galaxy.finishes.as_deref(), Some(&["foil".to_string()][..]));
        assert_eq!(
            galaxy.promo_types.as_deref(),
            Some(&["boosterfun".to_string(), "galaxyfoil".to_string()][..])
        );

        // Linha sem os campos (ficha antiga, bulk de outro formato) não pode
        // derrubar a carga: os dois ficam `None`.
        let antiga: ScryfallCard = serde_json::from_str(r#"{"id":"x","name":"X"}"#).expect("desserializar");
        assert_eq!(antiga.finishes, None);
        assert_eq!(antiga.promo_types, None);
    }

    /// A outra metade: o conjunto não pode virar um "aceita tudo". Alchemy só
    /// existe no Arena e nunca teve papel, então fica fora do conjunto e
    /// continua recusada mesmo com o conjunto em mãos.
    #[test]
    fn arena_only_card_stays_rejected_with_the_paper_set() {
        let alchemy: ScryfallCard = serde_json::from_str(
            r#"{"oracle_id":"alchemy-oid","name":"A-Alrund's Epiphany","layout":"normal",
                "type_line":"Sorcery","games":["arena"]}"#,
        )
        .expect("desserializar");

        let paper: PaperOracles = ["tundra-oid".to_string()].into_iter().collect();
        assert_eq!(reject_reason(&alchemy, Some(&paper)), Some(Reject::NotPaper));
    }

    #[test]
    fn paper_set_is_built_from_the_printings_bulk() {
        let dir = std::env::temp_dir().join("mtg_import_paper_oracles");
        std::fs::create_dir_all(&dir).expect("criar diretório de teste");
        let path = dir.join("default_cards.jsonl");
        let mut f = File::create(&path).expect("criar arquivo");
        // Duas impressões da mesma carta: só a segunda é de papel.
        writeln!(f, r#"{{"oracle_id":"tundra-oid","games":["mtgo"]}}"#).expect("escrever");
        writeln!(f, r#"{{"oracle_id":"tundra-oid","games":["paper"]}}"#).expect("escrever");
        writeln!(f, r#"{{"oracle_id":"alchemy-oid","games":["arena"]}}"#).expect("escrever");
        // Ficha sem `oracle_id` e linha podre: nenhuma pode derrubar a varredura.
        writeln!(f, r#"{{"games":["paper"]}}"#).expect("escrever");
        writeln!(f, "{{isto não é json").expect("escrever");
        drop(f);

        let paper = paper_oracle_ids(&path).expect("varrer");
        assert!(paper.contains("tundra-oid"), "uma impressão de papel basta");
        assert!(!paper.contains("alchemy-oid"));
        assert_eq!(paper.len(), 1);
        assert_eq!(paper.unreadable, 1, "linha podre é contada, não engolida");
        std::fs::remove_file(&path).ok();
    }
}
