//! A única porta de saída para a internet destas rotas.
//!
//! - Dois hosts e nenhum outro: as URLs saem de [`Recurso::url`], montadas
//!   pelo servidor a partir de [`Slug`] ou [`Arquivo`] já validados. Texto
//!   livre do cliente nunca vira URL.
//! - `https` só, sem seguir redirecionamento HTTP (um `3xx` vira falha, para
//!   nenhuma resposta levar a requisição a outro host).
//! - Timeout de [`TIMEOUT`] para a requisição inteira (conexão + corpo).
//! - Teto de corpo por recurso ([`Recurso::teto_em_bytes`]), conferido no
//!   corpo **já descomprimido**: o limite do `ureq` sozinho conta os bytes
//!   comprimidos, e um gzip pequeno pode inflar sem fim.
//! - User-Agent genérico [`USER_AGENT`], sem dado pessoal.
//! - No máximo uma requisição por [`INTERVALO_POR_HOST`] em cada host
//!   ([`Vez`]).
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use super::mtgjson::Arquivo;
use super::slug::Slug;

pub const USER_AGENT: &str = "MTGPRO-laboratorio";
pub const TIMEOUT: Duration = Duration::from_secs(15);
pub const INTERVALO_POR_HOST: Duration = Duration::from_secs(1);

const BASE_EDHREC: &str = "https://json.edhrec.com/pages";
const BASE_MTGJSON: &str = "https://mtgjson.com/api/v5";

const MIB: u64 = 1024 * 1024;
/// Página do EDHREC (comandante ou deck médio). Medido em 02/12/2026: 52 KB
/// (deck médio do Krenko) a 141 KB (Esika). 4 MiB é ~30x o maior visto.
pub const TETO_PAGINA_EDHREC: u64 = 4 * MIB;
/// `DeckList.json` do MTGJSON. Medido em 02/12/2026: 658 KB, 3.164 decks.
/// 16 MiB deixa a lista crescer ~25x antes de ser recusada.
pub const TETO_LISTA_MTGJSON: u64 = 16 * MIB;
/// Um deck do MTGJSON (`decks/<arquivo>.json`), que traz cada carta inteira
/// (regras, legalidades, traduções). Medido: 587 KB a 652 KB. 8 MiB é ~12x.
pub const TETO_DECK_MTGJSON: u64 = 8 * MIB;

/// De onde vem o dado. Cada host tem a própria [`Vez`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Origem {
    Edhrec,
    Mtgjson,
}

impl Origem {
    pub fn nome(self) -> &'static str {
        match self {
            Origem::Edhrec => "EDHREC",
            Origem::Mtgjson => "MTGJSON",
        }
    }
}

/// As duas páginas do EDHREC que as rotas usam.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PaginaEdhrec {
    Comandante,
    DeckMedio,
}

impl PaginaEdhrec {
    /// Pasta na URL do EDHREC e no cache em disco.
    pub fn pasta(self) -> &'static str {
        match self {
            PaginaEdhrec::Comandante => "commanders",
            PaginaEdhrec::DeckMedio => "average-decks",
        }
    }
}

/// Tudo que pode ser baixado. Fechado de propósito: não existe variante com
/// URL livre.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Recurso {
    Edhrec(PaginaEdhrec, Slug),
    ListaDePrecons,
    Precon(Arquivo),
}

impl Recurso {
    pub fn origem(&self) -> Origem {
        match self {
            Recurso::Edhrec(..) => Origem::Edhrec,
            Recurso::ListaDePrecons | Recurso::Precon(_) => Origem::Mtgjson,
        }
    }

    pub fn url(&self) -> String {
        match self {
            Recurso::Edhrec(pagina, slug) => format!("{BASE_EDHREC}/{}/{slug}.json", pagina.pasta()),
            Recurso::ListaDePrecons => format!("{BASE_MTGJSON}/DeckList.json"),
            Recurso::Precon(arquivo) => format!("{BASE_MTGJSON}/decks/{}.json", arquivo.como_str()),
        }
    }

    pub fn teto_em_bytes(&self) -> u64 {
        match self {
            Recurso::Edhrec(..) => TETO_PAGINA_EDHREC,
            Recurso::ListaDePrecons => TETO_LISTA_MTGJSON,
            Recurso::Precon(_) => TETO_DECK_MTGJSON,
        }
    }

    /// Onde fica a cópia em disco, abaixo de `raiz` (`data/cache`). Slug e
    /// arquivo só têm `[a-z0-9-]` / `[A-Za-z0-9_]`, então o caminho não sai
    /// da pasta.
    pub fn copia_em(&self, raiz: &Path) -> PathBuf {
        match self {
            Recurso::Edhrec(pagina, slug) => {
                raiz.join("edhrec").join(pagina.pasta()).join(format!("{slug}.json"))
            }
            Recurso::ListaDePrecons => raiz.join("mtgjson").join("DeckList.json"),
            Recurso::Precon(arquivo) => {
                raiz.join("mtgjson").join("decks").join(format!("{}.json", arquivo.como_str()))
            }
        }
    }

    /// `true` para o status HTTP que quer dizer "isto não existe lá".
    ///
    /// O EDHREC serve as páginas de um bucket que responde **403**
    /// (`AccessDenied`) para slug inexistente, não 404. No MTGJSON o arquivo
    /// já foi conferido contra a lista, então 403 lá é bloqueio, não ausência.
    fn nao_existe(&self, status: u16) -> bool {
        match self.origem() {
            Origem::Edhrec => status == 403 || status == 404,
            Origem::Mtgjson => status == 404,
        }
    }
}

/// Por que um download não trouxe dado.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FalhaDeFonte {
    /// A fonte respondeu e disse que não tem isto.
    NaoEncontrado,
    /// Sem rede, timeout, erro 5xx, resposta grande demais ou ilegível: vale
    /// a cópia velha, se houver.
    Indisponivel(String),
}

/// Quem baixa. O servidor usa [`BuscadorHttp`]; o teste troca por um falso.
pub trait Buscador: Send + Sync {
    fn buscar(&self, recurso: &Recurso) -> Result<Vec<u8>, FalhaDeFonte>;
}

/// Uma vaga por host: quem segura a guarda é o único a falar com aquele host,
/// e só fala [`Vez::intervalo`] depois do começo da requisição anterior.
pub struct Vez {
    intervalo: Duration,
    ultima: Mutex<Option<Instant>>,
}

impl Vez {
    pub fn nova(intervalo: Duration) -> Vez {
        Vez { intervalo, ultima: Mutex::new(None) }
    }

    /// Espera a vez (dorme a thread: chamar só fora do executor async) e
    /// devolve a guarda, que segura o host até ser solta.
    pub fn esperar(&self) -> MutexGuard<'_, Option<Instant>> {
        // Envenenado só se outra thread entrou em pânico segurando a guarda;
        // o dado é um `Instant`, que não fica pela metade.
        let mut guarda = self.ultima.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(antes) = *guarda {
            let passou = antes.elapsed();
            if passou < self.intervalo {
                std::thread::sleep(self.intervalo - passou);
            }
        }
        *guarda = Some(Instant::now());
        guarda
    }
}

/// O buscador de verdade, com `ureq`.
pub struct BuscadorHttp {
    agente: ureq::Agent,
    vez_edhrec: Vez,
    vez_mtgjson: Vez,
}

impl BuscadorHttp {
    pub fn novo() -> BuscadorHttp {
        let config = ureq::Agent::config_builder()
            .timeout_global(Some(TIMEOUT))
            .https_only(true)
            // 0 = não segue redirecionamento nenhum e devolve o 3xx como veio.
            .max_redirects(0)
            // O status é tratado aqui (403 do EDHREC é "não existe").
            .http_status_as_error(false)
            .user_agent(USER_AGENT)
            .build();
        BuscadorHttp {
            agente: config.into(),
            vez_edhrec: Vez::nova(INTERVALO_POR_HOST),
            vez_mtgjson: Vez::nova(INTERVALO_POR_HOST),
        }
    }

    fn vez(&self, origem: Origem) -> &Vez {
        match origem {
            Origem::Edhrec => &self.vez_edhrec,
            Origem::Mtgjson => &self.vez_mtgjson,
        }
    }
}

impl Default for BuscadorHttp {
    fn default() -> Self {
        BuscadorHttp::novo()
    }
}

impl Buscador for BuscadorHttp {
    fn buscar(&self, recurso: &Recurso) -> Result<Vec<u8>, FalhaDeFonte> {
        let origem = recurso.origem();
        let url = recurso.url();
        let indisponivel = |detalhe: String| {
            FalhaDeFonte::Indisponivel(format!("{} não respondeu ({detalhe})", origem.nome()))
        };

        // A guarda vive até o fim da função: a requisição inteira (inclusive
        // ler o corpo) acontece dentro da vez deste host.
        let _vez = self.vez(origem).esperar();
        let mut resposta = self
            .agente
            .get(&url)
            .header("Accept", "application/json")
            .call()
            .map_err(|e| indisponivel(e.to_string()))?;

        let status = resposta.status().as_u16();
        if recurso.nao_existe(status) {
            return Err(FalhaDeFonte::NaoEncontrado);
        }
        if status != 200 {
            return Err(indisponivel(format!("HTTP {status}")));
        }

        let teto = recurso.teto_em_bytes();
        let leitor = resposta.body_mut().with_config().limit(teto).reader();
        ler_com_teto(leitor, teto).map_err(indisponivel)
    }
}

/// Lê tudo de `leitor`, recusando passar de `teto` bytes.
pub fn ler_com_teto(leitor: impl Read, teto: u64) -> Result<Vec<u8>, String> {
    let mut corpo = Vec::new();
    // Um byte a mais que o teto: se ele chegar, o corpo passou do teto.
    leitor
        .take(teto.saturating_add(1))
        .read_to_end(&mut corpo)
        .map_err(|e| format!("falha lendo a resposta: {e}"))?;
    let lidos = u64::try_from(corpo.len()).unwrap_or(u64::MAX);
    if lidos > teto {
        return Err(format!("resposta maior que o teto de {teto} bytes"));
    }
    Ok(corpo)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn teto_aceita_ate_o_limite_e_recusa_um_byte_a_mais() {
        assert_eq!(ler_com_teto(&[7u8; 10][..], 10).map(|v| v.len()), Ok(10));
        assert!(ler_com_teto(&[7u8; 11][..], 10).is_err());
        assert_eq!(ler_com_teto(&[][..], 0).map(|v| v.len()), Ok(0));
        assert!(ler_com_teto(&[1u8][..], 0).is_err());
    }

    #[test]
    fn vez_espaca_duas_requisicoes_no_mesmo_host() {
        let vez = Vez::nova(Duration::from_millis(200));
        let inicio = Instant::now();
        drop(vez.esperar());
        drop(vez.esperar());
        assert!(inicio.elapsed() >= Duration::from_millis(200), "{:?}", inicio.elapsed());
    }

    #[test]
    fn urls_so_saem_para_os_dois_hosts() {
        let (Some(slug), Some(arquivo)) =
            (Slug::novo("krenko-mob-boss"), Arquivo::novo("FederationFleet_TRC"))
        else {
            panic!("slug e arquivo de teste deviam ser válidos");
        };
        assert_eq!(
            Recurso::Edhrec(PaginaEdhrec::Comandante, slug.clone()).url(),
            "https://json.edhrec.com/pages/commanders/krenko-mob-boss.json"
        );
        assert_eq!(
            Recurso::Edhrec(PaginaEdhrec::DeckMedio, slug).url(),
            "https://json.edhrec.com/pages/average-decks/krenko-mob-boss.json"
        );
        assert_eq!(Recurso::ListaDePrecons.url(), "https://mtgjson.com/api/v5/DeckList.json");
        assert_eq!(
            Recurso::Precon(arquivo).url(),
            "https://mtgjson.com/api/v5/decks/FederationFleet_TRC.json"
        );
    }
}
