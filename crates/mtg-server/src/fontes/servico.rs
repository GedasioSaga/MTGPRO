//! Cópia em disco primeiro, rede depois, cópia velha por último.
//!
//! Para cada pedido:
//!
//! 1. cópia **fresca** de algum candidato (7 dias EDHREC, 30 MTGJSON) →
//!    serve dela (`daCache: true`), sem rede;
//! 2. senão, baixa os candidatos em ordem: o primeiro que existe é gravado e
//!    servido (`daCache: false`); "não existe" (403/404) passa ao próximo;
//! 3. rede fora (ou resposta grande/ilegível) → serve a cópia **velha**, se
//!    houver (`daCache: true`, com o `atualizadoEm` antigo); sem cópia
//!    nenhuma → 503 com mensagem em português.
//!
//! Bloqueante (disco + `ureq` + espera da vez do host): as rotas chamam
//! dentro de `spawn_blocking`.
use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde::de::DeserializeOwned;
use serde::Serialize;
use serde_json::Value;

use super::cache::{self, Copia};
use super::edhrec::{self, DeckMedio, PaginaComandante};
use super::mtgjson::{self, Arquivo, DeckPronto, ListaDePrecons};
use super::rede::{Buscador, BuscadorHttp, FalhaDeFonte, PaginaEdhrec, Recurso};
use super::slug::{self, Slug, NOME_MAX};

pub const VALIDADE_EDHREC_DIAS: u64 = 7;
pub const VALIDADE_MTGJSON_DIAS: u64 = 30;

/// Sobrescreve a pasta do cache. Sem ela, `<pasta do MTG_DB_PATH>/cache`, e
/// sem as duas, `data/cache` — a mesma herança de `routes::art_dir`, que é o
/// que faz o exe do desktop achar a pasta sem fiação nova.
pub const CACHE_DIR_ENV: &str = "MTG_CACHE_DIR";
const CACHE_DIR_PADRAO: &str = "data/cache";

/// Um resultado e de onde ele veio.
#[derive(Debug, Clone, PartialEq)]
pub struct Servido<T> {
    pub dados: T,
    /// Hora do download, ISO-8601 UTC.
    pub atualizado_em: String,
    /// `true` quando veio da cópia em disco (fresca ou, sem rede, velha).
    pub da_cache: bool,
}

impl<T> Servido<T> {
    fn da_copia(copia: Copia<T>) -> Servido<T> {
        Servido { dados: copia.dados, atualizado_em: cache::iso8601(copia.baixado_em), da_cache: true }
    }
}

/// Por que o pedido não foi atendido, já com a mensagem para a tela.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FalhaDoPedido {
    /// 400: parâmetro inválido.
    Invalido(String),
    /// 404: a fonte respondeu que não tem.
    NaoEncontrado(String),
    /// 503: sem rede e sem cópia.
    SemRede(String),
}

/// Desfecho de [`Fontes::obter`] quando nada pôde ser servido.
enum Desfecho {
    NaoEncontrado,
    SemRede(String),
}

pub struct Fontes {
    raiz: PathBuf,
    buscador: Arc<dyn Buscador>,
}

impl Fontes {
    pub fn nova(raiz: PathBuf, buscador: Arc<dyn Buscador>) -> Fontes {
        Fontes { raiz, buscador }
    }

    /// Pasta do cache pelo ambiente ([`CACHE_DIR_ENV`]) e o cliente HTTP de
    /// verdade.
    pub fn do_ambiente() -> Fontes {
        Fontes::nova(raiz_do_ambiente(), Arc::new(BuscadorHttp::novo()))
    }

    pub fn raiz(&self) -> &Path {
        &self.raiz
    }

    /// Cartas populares do comandante no EDHREC.
    pub fn comandante(
        &self,
        nome: &str,
        agora: u64,
    ) -> Result<Servido<PaginaComandante>, FalhaDoPedido> {
        self.do_edhrec(PaginaEdhrec::Comandante, nome, agora, |pagina, slug| {
            edhrec::interpretar_comandante(pagina, slug, nome)
        })
    }

    /// O deck médio do comandante no EDHREC.
    pub fn deck_medio(&self, nome: &str, agora: u64) -> Result<Servido<DeckMedio>, FalhaDoPedido> {
        self.do_edhrec(PaginaEdhrec::DeckMedio, nome, agora, |pagina, _| {
            edhrec::interpretar_deck_medio(pagina, nome)
        })
    }

    /// Os decks prontos de Commander do MTGJSON, mais recentes primeiro.
    pub fn precons(&self, agora: u64) -> Result<Servido<ListaDePrecons>, FalhaDoPedido> {
        let recurso = [Recurso::ListaDePrecons];
        let baixar = |r: &Recurso| {
            let bytes = self.buscador.buscar(r)?;
            mtgjson::interpretar_lista(&bytes).map_err(FalhaDeFonte::Indisponivel)
        };
        self.obter(&recurso, VALIDADE_MTGJSON_DIAS, agora, baixar).map_err(|desfecho| {
            let motivo = match desfecho {
                Desfecho::NaoEncontrado => "o MTGJSON respondeu 404 para DeckList.json".to_string(),
                Desfecho::SemRede(motivo) => motivo,
            };
            FalhaDoPedido::SemRede(format!(
                "Sem conexão com o MTGJSON e sem cópia salva no PC da lista de decks prontos. \
                 Tente de novo com internet. Detalhe: {motivo}"
            ))
        })
    }

    /// Um deck pronto. `arquivo` tem de estar na lista de [`Fontes::precons`]
    /// (da cópia em disco ou recém-baixada): o nome nunca vai para a URL sem
    /// essa conferência.
    pub fn precon(&self, arquivo: &str, agora: u64) -> Result<Servido<DeckPronto>, FalhaDoPedido> {
        let Some(arquivo) = Arquivo::novo(arquivo) else {
            return Err(FalhaDoPedido::Invalido(
                "arquivo inválido: use o campo \"arquivo\" de /api/precons".to_string(),
            ));
        };
        let lista = self.precons(agora)?;
        if !lista.dados.contem(&arquivo) {
            return Err(FalhaDoPedido::NaoEncontrado(format!(
                "\"{}\" não é um deck de Commander da lista do MTGJSON",
                arquivo.como_str()
            )));
        }

        let recurso = [Recurso::Precon(arquivo.clone())];
        let baixar = |r: &Recurso| {
            let bytes = self.buscador.buscar(r)?;
            mtgjson::interpretar_deck(&bytes, &arquivo).map_err(FalhaDeFonte::Indisponivel)
        };
        self.obter(&recurso, VALIDADE_MTGJSON_DIAS, agora, baixar).map_err(|desfecho| match desfecho {
            Desfecho::NaoEncontrado => FalhaDoPedido::NaoEncontrado(format!(
                "o MTGJSON não tem o deck \"{}\"",
                arquivo.como_str()
            )),
            Desfecho::SemRede(motivo) => FalhaDoPedido::SemRede(format!(
                "Sem conexão com o MTGJSON e sem cópia salva no PC do deck \"{}\". \
                 Tente de novo com internet. Detalhe: {motivo}",
                arquivo.como_str()
            )),
        })
    }

    fn do_edhrec<T, F>(
        &self,
        tipo: PaginaEdhrec,
        nome: &str,
        agora: u64,
        interpretar: F,
    ) -> Result<Servido<T>, FalhaDoPedido>
    where
        T: Serialize + DeserializeOwned,
        F: Fn(&Value, &Slug) -> Result<T, String>,
    {
        let slugs = slug::candidatos(nome);
        if slugs.is_empty() {
            return Err(FalhaDoPedido::Invalido(format!(
                "nome de comandante inválido: mande o nome da carta (até {NOME_MAX} caracteres; \
                 parceiros separados por \" + \")"
            )));
        }
        let procurados: Vec<&str> = slugs.iter().map(Slug::como_str).collect();
        let procurados = procurados.join(", ");
        let recursos: Vec<Recurso> = slugs.into_iter().map(|s| Recurso::Edhrec(tipo, s)).collect();

        let baixar = |r: &Recurso| self.baixar_edhrec(r, &interpretar);
        self.obter(&recursos, VALIDADE_EDHREC_DIAS, agora, baixar).map_err(|desfecho| match desfecho {
            Desfecho::NaoEncontrado => FalhaDoPedido::NaoEncontrado(format!(
                "comandante \"{}\" não encontrado no EDHREC (procurado como {procurados})",
                nome.trim()
            )),
            Desfecho::SemRede(motivo) => FalhaDoPedido::SemRede(format!(
                "Sem conexão com o EDHREC e sem cópia salva no PC para \"{}\". \
                 Tente de novo com internet. Detalhe: {motivo}",
                nome.trim()
            )),
        })
    }

    /// Baixa e interpreta uma página do EDHREC, seguindo **um**
    /// `{"redirect": ...}` para a mesma pasta (parceiros na ordem errada).
    fn baixar_edhrec<T>(
        &self,
        recurso: &Recurso,
        interpretar: &impl Fn(&Value, &Slug) -> Result<T, String>,
    ) -> Result<T, FalhaDeFonte> {
        let Recurso::Edhrec(tipo, slug) = recurso else {
            // `do_edhrec` só monta `Recurso::Edhrec`; outro recurso aqui é
            // erro de programação, tratado como fonte que não respondeu.
            return Err(FalhaDeFonte::Indisponivel("recurso fora do EDHREC".to_string()));
        };
        let pagina = edhrec::ler(&self.buscador.buscar(recurso)?).map_err(FalhaDeFonte::Indisponivel)?;
        match edhrec::redirecionamento(&pagina, *tipo) {
            None => interpretar(&pagina, slug).map_err(FalhaDeFonte::Indisponivel),
            Some(Some(destino)) if destino != *slug => {
                let pagina = edhrec::ler(&self.buscador.buscar(&Recurso::Edhrec(*tipo, destino.clone()))?)
                    .map_err(FalhaDeFonte::Indisponivel)?;
                if edhrec::redirecionamento(&pagina, *tipo).is_some() {
                    // Um salto só: redirecionamento em cadeia não é seguido.
                    return Err(FalhaDeFonte::NaoEncontrado);
                }
                interpretar(&pagina, &destino).map_err(FalhaDeFonte::Indisponivel)
            }
            // Para si mesmo ou para fora da pasta: não é seguido.
            Some(_) => Err(FalhaDeFonte::NaoEncontrado),
        }
    }

    /// O laço de três passos do topo do módulo, para uma lista de candidatos
    /// em ordem de preferência.
    fn obter<T, F>(
        &self,
        recursos: &[Recurso],
        validade_em_dias: u64,
        agora: u64,
        baixar: F,
    ) -> Result<Servido<T>, Desfecho>
    where
        T: Serialize + DeserializeOwned,
        F: Fn(&Recurso) -> Result<T, FalhaDeFonte>,
    {
        // 1. Cópia fresca; a primeira velha fica guardada para o passo 3.
        let mut velha: Option<Copia<T>> = None;
        for recurso in recursos {
            if let Some(copia) = cache::ler::<T>(&recurso.copia_em(&self.raiz)) {
                if copia.fresca(validade_em_dias, agora) {
                    return Ok(Servido::da_copia(copia));
                }
                velha = velha.or(Some(copia));
            }
        }

        // 2. Rede.
        let mut falha: Option<String> = None;
        for recurso in recursos {
            match baixar(recurso) {
                Ok(dados) => {
                    let destino = recurso.copia_em(&self.raiz);
                    if let Err(erro) = cache::gravar(&destino, &dados, agora) {
                        // Sem cópia o pedido continua valendo; só a próxima
                        // vez vai à rede de novo.
                        tracing::warn!(%erro, "não foi possível gravar a cópia em disco");
                    }
                    return Ok(Servido { dados, atualizado_em: cache::iso8601(agora), da_cache: false });
                }
                Err(FalhaDeFonte::NaoEncontrado) => continue,
                Err(FalhaDeFonte::Indisponivel(motivo)) => {
                    falha = Some(motivo);
                    break;
                }
            }
        }

        // 3. Cópia velha, só quando a rede falhou ("não existe" não a usa).
        let Some(motivo) = falha else {
            return Err(Desfecho::NaoEncontrado);
        };
        match velha {
            Some(copia) => {
                tracing::warn!(%motivo, "fonte fora do ar: servindo a cópia velha do disco");
                Ok(Servido::da_copia(copia))
            }
            None => Err(Desfecho::SemRede(motivo)),
        }
    }
}

fn raiz_do_ambiente() -> PathBuf {
    if let Some(dir) = std::env::var_os(CACHE_DIR_ENV) {
        return PathBuf::from(dir);
    }
    if let Some(db) = std::env::var_os(mtg_db::DB_PATH_ENV) {
        if let Some(pasta) = Path::new(&db).parent() {
            return pasta.join("cache");
        }
    }
    PathBuf::from(CACHE_DIR_PADRAO)
}
