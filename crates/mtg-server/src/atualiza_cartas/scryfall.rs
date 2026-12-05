//! Cartas novas do Scryfall (passo 7 do plano "MTGPRO autossuficiente").
//!
//! Ao abrir o app, na thread de fundo das cartas novas e no máximo uma vez a
//! cada 24 h ([`checar`]):
//!
//! 1. `GET /sets`; ficam os sets de papel já lançados depois do bulk que gerou
//!    o catálogo do instalador e que mudaram desde a última vez
//!    (`card_count`);
//! 2. `GET /cards/search?q=e:<set>&unique=prints`, página a página;
//! 3. converte com o `mtg-import` (o mesmo compilador e a mesma impressão do
//!    importador) e grava no `catalogo-extra.db`, um set por vez.
//!
//! [`INTERVALO_ENTRE_CHAMADAS`] entre uma chamada e a seguinte, como o
//! Scryfall pede, e User-Agent genérico ([`USER_AGENT`]), sem dado do
//! usuário. Os sets vistos ficam no `atualizacao.json`, na chave
//! [`CHAVE_SCRYFALL`]: `{"ultimaChecagem": <unix s>, "sets": {"<set>": <card_count>}}`.
//!
//! O extra só entra no catálogo na PRÓXIMA abertura, junto com o ambiente
//! novo do Forge: o app reaplica o extra na cópia de trabalho antes de o
//! servidor subir ([`reaplicar_extras`]). Nessa hora o set que a base do
//! instalador passou a ter sai do extra, e o veredito do Forge sobre cada set
//! é relido da marca do ambiente da sessão.
//!
//! Sem rede nada muda, nada aparece e o log não passa de `debug`.
use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::path::Path;
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use mtg_db::{CardStore, DbError, ImportedCard, Printing, SetExtra};
use mtg_import::compile::compile_card;
use mtg_import::scryfall::{reject_reason, ScryfallCard};
use mtg_import::store::{impressao, imported_card};
use serde::{Deserialize, Serialize};

use super::ambiente::{Marca, PastasForge, ARQUIVO_MARCA};
use super::github::{host_de, Atualizacao, INTERVALO_ENTRE_CHECAGENS};
use super::orquestrador::travar;
use crate::fontes::rede::ler_com_teto;

/// Base de um Scryfall falso (`http://` só na própria máquina) ou de outro
/// `https://`.
pub const ENV_SCRYFALL_UPSTREAM: &str = "MTG_SCRYFALL_UPSTREAM";
/// Onde o estado do Scryfall fica no `atualizacao.json`.
pub const CHAVE_SCRYFALL: &str = "scryfall";
/// Genérico de propósito: nada da máquina nem do usuário.
pub const USER_AGENT: &str = "MTGPRO";
/// O Scryfall pede 50 a 100 ms entre chamadas.
pub const INTERVALO_ENTRE_CHAMADAS: Duration = Duration::from_millis(100);
/// Um lançamento traz o set, o de Commander, as promos e o Jumpstart: 12
/// cobre uma temporada, e o resto fica para o dia seguinte.
pub const MAXIMO_SETS_POR_CHECAGEM: usize = 12;
/// Veredito do Forge sobre um set do extra (`extra_meta.forge_status`), lido
/// da marca do ambiente da sessão: alguma carta do set foi aceita e nenhuma
/// recusada.
pub const FORGE_ACEITA: &str = "aceita";
/// Alguma carta do set foi recusada pelo Forge: espera atualização do app.
pub const FORGE_RECUSADA: &str = "recusada";
/// O Forge ainda não disse nada sobre as cartas do set.
pub const FORGE_PENDENTE: &str = "pendente";

const API_OFICIAL: &str = "https://api.scryfall.com";
const TIMEOUT: Duration = Duration::from_secs(30);
const MIB: u64 = 1024 * 1024;
/// `/sets` inteiro: ~1.000 sets de ~800 bytes. 16 MiB é ~20x.
const TETO_SETS: u64 = 16 * MIB;
/// Uma página da busca: até 175 cartas de ~6 KB. 16 MiB é ~15x.
const TETO_PAGINA: u64 = 16 * MIB;
/// 40 páginas de 175 são 7.000 impressões; o maior set de papel tem ~2.000.
const MAXIMO_PAGINAS: usize = 40;
/// O maior código de set do Scryfall tem 6 caracteres.
const CODIGO_MAXIMO: usize = 10;
/// Tipos de set sem carta de papel jogável.
const TIPOS_FORA: [&str; 6] = ["token", "memorabilia", "alchemy", "treasure_chest", "minigame", "vanguard"];
/// Sem a data do bulk na base, só sets do último ano contam como novos.
const DIAS_SEM_DATA_DA_BASE: u64 = 365;
const SEGUNDOS_POR_DIA: u64 = 86_400;

// ---------------------------------------------------------------------------
// Cliente
// ---------------------------------------------------------------------------

/// Um set de `/sets`, só com o que a escolha usa.
#[derive(Debug, Clone, Deserialize)]
pub struct SetScryfall {
    pub code: String,
    #[serde(default)]
    pub set_type: String,
    #[serde(default)]
    pub released_at: Option<String>,
    #[serde(default)]
    pub card_count: u64,
    #[serde(default)]
    pub digital: bool,
}

#[derive(Deserialize)]
struct ListaDeSets {
    #[serde(default)]
    data: Vec<SetScryfall>,
}

#[derive(Deserialize)]
struct Pagina {
    #[serde(default)]
    has_more: bool,
    #[serde(default)]
    next_page: Option<String>,
    /// Carta a carta: uma linha esquisita não derruba a página.
    #[serde(default)]
    data: Vec<serde_json::Value>,
}

/// O Scryfall, ou o que [`ENV_SCRYFALL_UPSTREAM`] mandar.
pub struct Scryfall {
    base: String,
    agente: ureq::Agent,
    /// Fim da última chamada: a pausa conta dali.
    ultima_chamada: Option<Instant>,
}

impl Scryfall {
    pub fn oficial() -> Scryfall {
        Scryfall::novo(API_OFICIAL.to_string(), true)
    }

    /// Um Scryfall em `base`. `None` fora de `https://` ou de `http://` na
    /// própria máquina.
    pub fn em(base: &str) -> Option<Scryfall> {
        let base = base.trim().trim_end_matches('/');
        let https = base.strip_prefix("https://").and_then(host_de).is_some();
        let local = base
            .strip_prefix("http://")
            .and_then(host_de)
            .is_some_and(|host| matches!(host, "127.0.0.1" | "localhost" | "[::1]"));
        (https || local).then(|| Scryfall::novo(base.to_string(), https))
    }

    /// [`ENV_SCRYFALL_UPSTREAM`], se definida, senão o oficial. `None` se a
    /// variável estiver errada: cair no oficial em silêncio esconderia o erro
    /// de quem testa.
    pub fn do_processo() -> Option<Scryfall> {
        match std::env::var(ENV_SCRYFALL_UPSTREAM) {
            Ok(base) if !base.trim().is_empty() => {
                let scryfall = Scryfall::em(&base);
                if scryfall.is_none() {
                    tracing::warn!(%base, "MTG_SCRYFALL_UPSTREAM recusada: só https ou http na própria máquina");
                }
                scryfall
            }
            _ => Some(Scryfall::oficial()),
        }
    }

    fn novo(base: String, so_https: bool) -> Scryfall {
        let config = ureq::Agent::config_builder()
            .timeout_global(Some(TIMEOUT))
            .https_only(so_https)
            // 0 = não segue redirecionamento: nenhuma resposta leva a outro host.
            .max_redirects(0)
            // 404 é "set sem carta"; os outros viram indisponível aqui.
            .http_status_as_error(false)
            .user_agent(USER_AGENT)
            .build();
        Scryfall { base, agente: config.into(), ultima_chamada: None }
    }

    /// Os sets do Scryfall, na ordem dele.
    pub fn sets(&mut self) -> Result<Vec<SetScryfall>, String> {
        let url = format!("{}/sets", self.base);
        let corpo = self.pedir(&url, TETO_SETS)?.ok_or("o /sets respondeu 404")?;
        let lista: ListaDeSets = serde_json::from_slice(&corpo).map_err(|err| format!("/sets ilegível: {err}"))?;
        Ok(lista.data)
    }

    /// Todas as impressões do set `codigo`, página a página. Set sem carta
    /// (404) é lista vazia; página que aponta para fora do Scryfall é erro.
    pub fn cartas_do_set(&mut self, codigo: &str) -> Result<Vec<ScryfallCard>, String> {
        if !codigo_valido(codigo) {
            return Err(format!("código de set inválido: {codigo:?}"));
        }
        let mut url = format!("{}/cards/search?q=e%3A{codigo}&unique=prints", self.base);
        let mut cartas = Vec::new();
        for _ in 0..MAXIMO_PAGINAS {
            let Some(corpo) = self.pedir(&url, TETO_PAGINA)? else { return Ok(cartas) };
            let pagina: Pagina =
                serde_json::from_slice(&corpo).map_err(|err| format!("página de {codigo} ilegível: {err}"))?;
            cartas.extend(pagina.data.into_iter().filter_map(|carta| serde_json::from_value(carta).ok()));
            match (pagina.has_more, pagina.next_page) {
                (false, _) => return Ok(cartas),
                (true, Some(proxima)) if proxima.starts_with(&format!("{}/", self.base)) => url = proxima,
                (true, _) => return Err(format!("próxima página de {codigo} fora do Scryfall")),
            }
        }
        Err(format!("{codigo} passou de {MAXIMO_PAGINAS} páginas"))
    }

    /// `Ok(None)` no 404. A pausa vem antes de cada chamada.
    fn pedir(&mut self, url: &str, teto: u64) -> Result<Option<Vec<u8>>, String> {
        if let Some(fim) = self.ultima_chamada {
            if let Some(falta) = INTERVALO_ENTRE_CHAMADAS.checked_sub(fim.elapsed()) {
                thread::sleep(falta);
            }
        }
        let resultado = self.chamar(url, teto);
        self.ultima_chamada = Some(Instant::now());
        resultado
    }

    fn chamar(&self, url: &str, teto: u64) -> Result<Option<Vec<u8>>, String> {
        let mut resposta = self
            .agente
            .get(url)
            .header("Accept", "application/json")
            .call()
            .map_err(|err| format!("Scryfall não respondeu ({err})"))?;
        match resposta.status().as_u16() {
            200 => {
                let leitor = resposta.body_mut().with_config().limit(teto).reader();
                ler_com_teto(leitor, teto).map(Some)
            }
            404 => Ok(None),
            status => Err(format!("Scryfall respondeu HTTP {status}")),
        }
    }
}

/// Código de set que pode ir na URL: letras e números, curto.
fn codigo_valido(codigo: &str) -> bool {
    !codigo.is_empty() && codigo.len() <= CODIGO_MAXIMO && codigo.chars().all(|c| c.is_ascii_alphanumeric())
}

// ---------------------------------------------------------------------------
// Checagem
// ---------------------------------------------------------------------------

/// O estado do Scryfall em `atualizacao.json`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct EstadoScryfall {
    /// Unix (s) da última checagem que foi até o fim.
    #[serde(default)]
    ultima_checagem: Option<u64>,
    /// Set já trazido (ou visto sem nada a trazer) e o `card_count` dele.
    #[serde(default)]
    sets: BTreeMap<String, u64>,
}

impl EstadoScryfall {
    fn ler(atualizacao: &Atualizacao) -> EstadoScryfall {
        atualizacao
            .outros
            .get(CHAVE_SCRYFALL)
            .and_then(|valor| serde_json::from_value(valor.clone()).ok())
            .unwrap_or_default()
    }

    fn devida(&self, agora: u64) -> bool {
        match self.ultima_checagem {
            None => true,
            // Relógio que voltou para trás não prende a checagem no futuro.
            Some(ultima) if ultima > agora => true,
            Some(ultima) => agora - ultima >= INTERVALO_ENTRE_CHECAGENS,
        }
    }

    /// Relê o `atualizacao.json` e troca só a chave do Scryfall: o GitHub
    /// fica como está.
    fn gravar(&self, pastas: &PastasForge) {
        let mut atualizacao = Atualizacao::ler(pastas);
        let gravado = serde_json::to_value(self).map_err(std::io::Error::other).and_then(|valor| {
            atualizacao.outros.insert(CHAVE_SCRYFALL.to_string(), valor);
            atualizacao.gravar(pastas)
        });
        if let Err(err) = gravado {
            tracing::warn!(%err, "não consegui gravar o estado do Scryfall no atualizacao.json");
        }
    }
}

/// Como terminou uma checagem.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ResultadoScryfall {
    /// Menos de 24 h desde a última.
    NaoDevida,
    /// Outro app aberto está checando.
    Ocupado,
    SemNovidade,
    /// Sets gravados no extra (em maiúsculas), cartas e impressões escritas.
    Importados { sets: Vec<String>, cartas: usize, impressoes: usize },
    /// Sem rede, erro do Scryfall ou resposta fora do esperado: nada muda e
    /// a próxima abertura tenta de novo.
    Indisponivel(String),
    /// Disco ou catálogo: vai para o log.
    Falhou(String),
}

impl ResultadoScryfall {
    /// Indisponível (sem rede, quase sempre) fica em `debug`.
    pub fn registrar(&self) {
        match self {
            ResultadoScryfall::Indisponivel(motivo) => tracing::debug!(%motivo, "Scryfall indisponível: nada muda"),
            ResultadoScryfall::Falhou(motivo) => tracing::warn!(%motivo, "checagem de cartas novas do Scryfall falhou"),
            outro => tracing::info!(resultado = ?outro, "checagem de cartas novas do Scryfall"),
        }
    }
}

/// Uma checagem: os sets novos do Scryfall vão para
/// [`PastasForge::catalogo_extra`]. `catalogo` é a cópia de trabalho que o
/// servidor lê (a base do instalador mais os extras já aplicados). `agora`
/// em unix (s).
pub fn checar(api: &mut Scryfall, pastas: &PastasForge, catalogo: &Path, agora: u64) -> ResultadoScryfall {
    let trava = match travar(pastas) {
        Ok(Some(trava)) => trava,
        Ok(None) => return ResultadoScryfall::Ocupado,
        Err(err) => return ResultadoScryfall::Falhou(format!("trava das cartas novas: {err}")),
    };
    let resultado = checar_travado(api, pastas, catalogo, agora);
    drop(trava);
    resultado
}

fn checar_travado(api: &mut Scryfall, pastas: &PastasForge, catalogo: &Path, agora: u64) -> ResultadoScryfall {
    let mut estado = EstadoScryfall::ler(&Atualizacao::ler(pastas));
    if !estado.devida(agora) {
        return ResultadoScryfall::NaoDevida;
    }
    let extra = pastas.catalogo_extra();
    if !extra.is_file() {
        // Extra apagado: o que foi visto não está mais em lugar nenhum.
        estado.sets.clear();
    }
    let base = match Base::ler(catalogo, &extra) {
        Ok(base) => base,
        Err(err) => return ResultadoScryfall::Falhou(format!("catálogo {}: {err}", catalogo.display())),
    };
    let sets = match api.sets() {
        Ok(sets) => sets,
        Err(motivo) => {
            tracing::debug!(%motivo, "Scryfall indisponível: nada muda");
            return ResultadoScryfall::Indisponivel(motivo);
        }
    };
    let hoje = data_de(agora);
    let piso = base.data.clone().unwrap_or_else(|| data_de(agora.saturating_sub(DIAS_SEM_DATA_DA_BASE * SEGUNDOS_POR_DIA)));
    let novos: Vec<SetScryfall> = sets
        .into_iter()
        .filter(|set| set_novo(set, &hoje, &piso, &base, &estado))
        .take(MAXIMO_SETS_POR_CHECAGEM)
        .collect();

    let mut banco: Option<CardStore> = None;
    let (mut gravados, mut cartas, mut impressoes) = (Vec::new(), 0, 0);
    for set in &novos {
        let lidas = match api.cartas_do_set(&set.code) {
            Ok(lidas) => lidas,
            Err(motivo) => {
                // O que já entrou fica; o set pela metade volta amanhã.
                tracing::debug!(set = %set.code, %motivo, "Scryfall indisponível no meio da checagem");
                return ResultadoScryfall::Indisponivel(motivo);
            }
        };
        let (novas, artes) = converter(&lidas);
        if !novas.is_empty() || !artes.is_empty() {
            let gravado = abrir_extra(&extra, &mut banco).and_then(|banco| gravar_set(banco, &set.code, &novas, &artes));
            match gravado {
                Ok((c, i)) => {
                    cartas += c;
                    impressoes += i;
                    gravados.push(set.code.to_uppercase());
                }
                Err(err) => return ResultadoScryfall::Falhou(format!("{}: {err}", extra.display())),
            }
        }
        estado.sets.insert(set.code.clone(), set.card_count);
        estado.gravar(pastas);
    }
    estado.ultima_checagem = Some(agora);
    estado.gravar(pastas);
    if gravados.is_empty() {
        ResultadoScryfall::SemNovidade
    } else {
        ResultadoScryfall::Importados { sets: gravados, cartas, impressoes }
    }
}

/// O que a base do instalador já tem.
struct Base {
    /// Sets da cópia de trabalho que não vieram do extra.
    sets: BTreeSet<String>,
    /// `AAAA-MM-DD` do bulk mais antigo que gerou a base.
    data: Option<String>,
}

impl Base {
    fn ler(catalogo: &Path, extra: &Path) -> Result<Base, DbError> {
        let copia = CardStore::open_read_only(catalogo)?;
        let mut sets = copia.sets_presentes()?;
        let mut datas = Vec::new();
        for chave in ["bulk_updated_at", "printings_bulk_updated_at"] {
            if let Some(data) = copia.meta(chave)?.and_then(|valor| valor.get(..10).map(str::to_string)) {
                datas.push(data);
            }
        }
        if extra.is_file() {
            for set in CardStore::open_read_only(extra)?.sets_extra()? {
                sets.remove(&set.set_code.to_uppercase());
            }
        }
        Ok(Base { sets, data: datas.into_iter().min() })
    }
}

/// Set de papel, lançado entre a base e hoje, e diferente do que já foi visto.
fn set_novo(set: &SetScryfall, hoje: &str, piso: &str, base: &Base, estado: &EstadoScryfall) -> bool {
    let Some(lancado) = set.released_at.as_deref() else { return false };
    if set.digital || set.card_count == 0 || TIPOS_FORA.contains(&set.set_type.as_str()) || !codigo_valido(&set.code) {
        return false;
    }
    // Lançado até a data do bulk, o set inteiro já estava na base. Sem a data,
    // só o que a base não tem e saiu no último ano.
    let depois_da_base = lancado > piso && (base.data.is_some() || !base.sets.contains(&set.code.to_uppercase()));
    depois_da_base && lancado <= hoje && estado.sets.get(&set.code) != Some(&set.card_count)
}

/// As cartas (uma por `oracle_id`) e as impressões que entram no catálogo.
fn converter(lidas: &[ScryfallCard]) -> (Vec<ImportedCard>, Vec<Printing>) {
    let (mut cartas, mut artes) = (Vec::new(), Vec::new());
    let mut vistas = HashSet::new();
    let mut indice: u32 = 0;
    for carta in lidas {
        if reject_reason(carta, None).is_some() {
            continue;
        }
        if let Ok(arte) = impressao(carta) {
            artes.push(arte);
        }
        let chave = carta.oracle_id.clone().or_else(|| carta.name.clone()).unwrap_or_default();
        if !vistas.insert(chave) {
            continue;
        }
        // O id da definição não importa aqui: o servidor renumera ao carregar.
        cartas.push(imported_card(carta, compile_card(carta, indice)));
        indice = indice.saturating_add(1);
    }
    (cartas, artes)
}

/// O extra, aberto só quando há o que gravar: checagem sem set novo não cria
/// arquivo nenhum.
fn abrir_extra<'a>(caminho: &Path, banco: &'a mut Option<CardStore>) -> Result<&'a mut CardStore, DbError> {
    if let Some(aberto) = banco.take() {
        return Ok(banco.insert(aberto));
    }
    let aberto = CardStore::open(caminho)?;
    aberto.tune_for_bulk_write()?;
    aberto.migrar_extra()?;
    Ok(banco.insert(aberto))
}

/// Um set no extra. O veredito do Forge fica pendente até a reaplicação.
fn gravar_set(
    banco: &mut CardStore,
    codigo: &str,
    cartas: &[ImportedCard],
    artes: &[Printing],
) -> Result<(usize, usize), DbError> {
    let escritas = banco.import_cards(cartas)?;
    let impressoes = banco.import_printings(artes)?;
    banco.gravar_set_extra(&SetExtra {
        set_code: codigo.to_uppercase(),
        ambiente: None,
        forge_status: FORGE_PENDENTE.to_string(),
    })?;
    Ok((escritas, impressoes))
}

/// `AAAA-MM-DD` (UTC) de um instante unix, em segundos.
fn data_de(unix: u64) -> String {
    // `u64::MAX / 86.400` cabe em i64: a conversão não falha.
    let dias = i64::try_from(unix / SEGUNDOS_POR_DIA).unwrap_or(i64::MAX / 2);
    // Calendário civil a partir de 1970-01-01 (algoritmo de H. Hinnant).
    let z = dias + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let dia = doy - (153 * mp + 2) / 5 + 1;
    let mes = if mp < 10 { mp + 3 } else { mp - 9 };
    let ano = yoe + era * 400 + i64::from(mes <= 2);
    format!("{ano:04}-{mes:02}-{dia:02}")
}

// ---------------------------------------------------------------------------
// Reaplicação, ao abrir
// ---------------------------------------------------------------------------

/// O que [`reaplicar_extras`] fez.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ExtrasReaplicados {
    /// Sets que a base do instalador passou a ter e saíram do extra.
    pub sets_limpos: Vec<String>,
    /// Cartas e impressões que entraram na cópia agora.
    pub cartas: usize,
    pub impressoes: usize,
}

/// Põe o `extra` na cópia de trabalho do catálogo, antes de o servidor subir.
///
/// - `copia_nova`: a cópia acabou de sair do banco do instalador, então os
///   sets dela são os da base, e set da base sai do extra.
/// - `ambiente`: o ambiente do Forge desta abertura; a marca dele dá o
///   veredito de cada set (`extra_meta.forge_status`).
///
/// Nada no extra troca linha da base: ver [`CardStore::aplicar_extra`].
/// Sem extra, nada a fazer.
pub fn reaplicar_extras(
    extra: &Path,
    copia: &Path,
    copia_nova: bool,
    ambiente: Option<&Path>,
) -> Result<ExtrasReaplicados, DbError> {
    if !extra.is_file() {
        return Ok(ExtrasReaplicados::default());
    }
    let mut feito = ExtrasReaplicados::default();
    {
        let banco = CardStore::open(extra)?;
        banco.migrar_extra()?;
        if copia_nova {
            let da_base = CardStore::open_read_only(copia)?.sets_presentes()?;
            feito.sets_limpos = banco.limpar_sets_extra(&da_base)?;
        }
        atualizar_veredito(&banco, ambiente)?;
    }
    let aplicado = CardStore::open(copia)?.aplicar_extra(extra)?;
    feito.cartas = aplicado.cartas;
    feito.impressoes = aplicado.impressoes;
    Ok(feito)
}

fn atualizar_veredito(banco: &CardStore, ambiente: Option<&Path>) -> Result<(), DbError> {
    let marca = ambiente.and_then(|dir| Marca::ler(&dir.join(ARQUIVO_MARCA)).ok());
    let id = marca.as_ref().and_then(|m| m.id().ok());
    let nomes = banco.nomes_por_set()?;
    for set in banco.sets_extra()? {
        let cartas = nomes.get(&set.set_code.to_uppercase()).map_or(&[][..], Vec::as_slice);
        let novo = SetExtra {
            set_code: set.set_code.clone(),
            ambiente: id.clone(),
            forge_status: veredito_do_set(marca.as_ref(), cartas).to_string(),
        };
        if novo != set {
            banco.gravar_set_extra(&novo)?;
        }
    }
    Ok(())
}

fn veredito_do_set(marca: Option<&Marca>, cartas: &[String]) -> &'static str {
    let Some(marca) = marca else { return FORGE_PENDENTE };
    if cartas.iter().any(|carta| marca.recusadas.iter().any(|r| r.nome == *carta)) {
        FORGE_RECUSADA
    } else if cartas.iter().any(|carta| marca.aceitas.contains(carta)) {
        FORGE_ACEITA
    } else {
        FORGE_PENDENTE
    }
}

// ---------------------------------------------------------------------------
// Ao abrir o app
// ---------------------------------------------------------------------------

/// A checagem da abertura, com o catálogo que o servidor lê (`MTG_DB_PATH`).
pub fn checar_ao_abrir(pastas: &PastasForge) -> ResultadoScryfall {
    let Some(mut api) = Scryfall::do_processo() else {
        return ResultadoScryfall::Falhou("MTG_SCRYFALL_UPSTREAM recusada".to_string());
    };
    let catalogo = mtg_db::default_db_path();
    if !catalogo.is_file() {
        return ResultadoScryfall::Falhou(format!("sem catálogo em {}", catalogo.display()));
    }
    let agora = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
    checar(&mut api, pastas, &catalogo, agora)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]
    use super::*;

    #[test]
    fn data_civil_de_unix() {
        assert_eq!(data_de(0), "1970-01-01");
        assert_eq!(data_de(951_782_400), "2000-02-29");
        assert_eq!(data_de(1_796_342_400), "2026-12-04");
        assert_eq!(data_de(1_796_342_400 + SEGUNDOS_POR_DIA - 1), "2026-12-04");
        // Borda do tipo: não estoura, só dá um ano absurdo.
        assert!(data_de(u64::MAX).len() >= 10);
    }

    #[test]
    fn codigo_de_set_que_vai_na_url() {
        assert!(codigo_valido("nov"));
        assert!(codigo_valido("pmh3"));
        assert!(!codigo_valido(""));
        assert!(!codigo_valido("e:x&q=1"));
        assert!(!codigo_valido("abcdefghijk"));
    }

    fn set(code: &str, tipo: &str, lancado: Option<&str>, cartas: u64) -> SetScryfall {
        SetScryfall {
            code: code.to_string(),
            set_type: tipo.to_string(),
            released_at: lancado.map(str::to_string),
            card_count: cartas,
            digital: false,
        }
    }

    #[test]
    fn so_entra_set_de_papel_entre_a_base_e_hoje() {
        let base = Base { sets: ["OLD".to_string()].into(), data: Some("2026-11-01".to_string()) };
        let estado = EstadoScryfall::default();
        let novo = |s: &SetScryfall| set_novo(s, "2026-12-04", "2026-11-01", &base, &estado);
        assert!(novo(&set("nov", "expansion", Some("2026-11-20"), 3)));
        assert!(!novo(&set("old", "expansion", Some("2026-01-10"), 3)), "da base");
        assert!(!novo(&set("fut", "expansion", Some("2027-01-01"), 3)), "ainda não saiu");
        assert!(!novo(&set("tok", "token", Some("2026-11-20"), 3)));
        assert!(!novo(&set("sem", "expansion", None, 3)), "sem data");
        assert!(!novo(&set("vaz", "expansion", Some("2026-11-20"), 0)), "sem carta");

        let visto = EstadoScryfall { ultima_checagem: None, sets: [("nov".to_string(), 3)].into() };
        assert!(!set_novo(&set("nov", "expansion", Some("2026-11-20"), 3), "2026-12-04", "2026-11-01", &base, &visto));
        assert!(set_novo(&set("nov", "expansion", Some("2026-11-20"), 4), "2026-12-04", "2026-11-01", &base, &visto));

        // Base sem data do bulk: só o que ela não tem, do último ano.
        let sem_data = Base { sets: ["OLD".to_string()].into(), data: None };
        assert!(!set_novo(&set("old", "expansion", Some("2026-06-01"), 3), "2026-12-04", "2025-12-04", &sem_data, &estado));
        assert!(set_novo(&set("abc", "expansion", Some("2026-06-01"), 3), "2026-12-04", "2025-12-04", &sem_data, &estado));
    }
}
