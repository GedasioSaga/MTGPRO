//! Cartas novas ao abrir o app (passo 6 do plano "MTGPRO autossuficiente").
//!
//! Numa thread de fundo ([`iniciar_ao_abrir`]), no máximo uma vez a cada 24 h:
//!
//! 1. trava `atualizacao.lock` (dois apps abertos não montam juntos);
//! 2. pergunta ao Forge oficial o que há de novo desde a base ([`Fonte`]);
//! 3. monta em `staging\novo-*` a base do instalador mais os scripts novos;
//! 4. espera não haver partida e roda a ponte com `--validar --fumaca`;
//! 5. tira as recusadas, grava a marca e dá o nome final em `ambientes\`;
//! 6. espera de novo e sobe a ponte no ambiente novo até o `ready`;
//! 7. só então grava o `atual.json`.
//!
//! O ambiente novo vale na PRÓXIMA abertura: o app fixa o ambiente da sessão
//! em `MTG_FORGE_ASSETS` ao abrir, e o catálogo também só muda ao abrir.
//! Ready que falha manda o ambiente para `quarentena\` e o `atual.json` fica
//! onde estava; lote recusado pelo Forge também põe o commit de quarentena
//! (`atualizacao.json`, chave `quarentena`): o mesmo commit não é validado de
//! novo. Processo morto em qualquer ponto deixa o `atual.json` apontando para
//! um ambiente inteiro, e a abertura seguinte refaz o que faltou: a checagem
//! só conta (`ultimaChecagem`) quando o ciclo fecha.
//!
//! O Forge oficial anda à frente do embutido no app: script novo que pede
//! código mais novo do Forge nem é lido, e a ponte recusa o lote inteiro
//! apontando quais. Esses saem e o resto valida de novo, até
//! [`RODADAS_DE_ILEGIVEIS`] validações; os que saíram entram nas recusadas
//! da marca, esperando atualização do app. Por isso as 24 h e a quarentena
//! valem só para a versão do app que as gravou (`appVersao` do `MARCA.json`
//! da base): versão nova checa na primeira abertura e tenta de novo o
//! commit de quarentena.
//!
//! Sem rede, sem Java ou sem base embutida nada muda e nada aparece: só o log.
use std::collections::BTreeSet;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use super::ambiente::{
    ambiente_inteiro, commit_curto, gravar_atual, jogar_fora, ler_atual, limpar_ambientes, preencher_ambiente,
    sufixo_unico, Atual, Marca, PastasForge, Recusada, ARQUIVO_MARCA, ENV_FORGE_BASE_RES, PREFIXO_LIXO,
    VERSAO_DO_FORMATO,
};
use super::github::{Atualizacao, Baixados, Checagem, Diferenca, EstadoGithub, Manifesto, Upstream, ARQUIVO_MANIFESTO};
use super::validar::{veredito, SaidaValidar, ScriptValidado, Veredito};
pub use super::validar::{ErroPonte, Ponte, PonteProcesso, SaidaDaPonte};
use crate::forge::processo::{caminho_para_a_jvm, ConfigForge};

/// Trava de quem está checando, em `%LOCALAPPDATA%\mtgpro\forge`.
pub const ARQUIVO_TRAVA: &str = "atualizacao.lock";
/// Onde o commit de quarentena fica no `atualizacao.json`.
pub const CHAVE_QUARENTENA: &str = "quarentena";
/// A partida de fumaça IA x IA com as cartas novas: 1 a 2 minutos.
pub const FUMACA_SEGUNDOS: u32 = 90;
/// Semente fixa da fumaça: o mesmo lote quebra (ou não) do mesmo jeito.
pub const SEMENTE_DA_FUMACA: u64 = 20_261_204;
/// Quantas validações um lote faz, contando a primeira, quando o Forge o
/// recusa só por não ler alguns scripts: cada rodada tira os ilegíveis que a
/// anterior apontou. Cada uma sobe o Forge (até 14 s); passou disso, o
/// commit fica de quarentena.
pub const RODADAS_DE_ILEGIVEIS: usize = 3;

/// De quanto em quanto tempo se olha se a partida acabou.
const PASSO_DA_ESPERA: Duration = Duration::from_secs(15);
/// Quantas vezes uma partida pode interromper a ponte antes de ficar para a
/// próxima abertura.
const INTERRUPCOES_MAXIMAS: u32 = 3;
/// Começo do nome do ambiente em montagem no staging.
const PREFIXO_NOVO: &str = "novo-";
/// A lista de scripts e a saída do `--validar`, na raiz do staging; saem
/// antes de o ambiente ganhar o nome final.
const ARQUIVO_LISTA: &str = "novas.txt";
const ARQUIVO_SAIDA: &str = "validar.json";
/// Pasta do instalador, irmã da `res-base` (`<app>/forge/meta`), com o
/// `res-manifest.json`.
const PASTA_META: &str = "meta";
/// O que outra abertura deixou no staging (montagem do `preparar_base` morta
/// no meio) e ninguém mais vai usar.
const IDADE_DA_SOBRA: Duration = Duration::from_secs(3_600);

/// Erro do `CreateFile` quando outro processo segura o arquivo sem
/// compartilhar (`ERROR_SHARING_VIOLATION`).
#[cfg(windows)]
const ERRO_DE_COMPARTILHAMENTO: i32 = 32;

// ---------------------------------------------------------------------------
// Partida em andamento
// ---------------------------------------------------------------------------

static PARTIDAS_EM_ANDAMENTO: AtomicUsize = AtomicUsize::new(0);

/// Conta como partida em andamento enquanto viver. As rotas criam um por
/// partida; o orquestrador não sobe a JVM de validação (768 MB de heap) nem
/// a fumaça com o usuário jogando.
#[must_use = "a partida só conta enquanto o guarda viver"]
pub struct PartidaEmAndamento(());

impl PartidaEmAndamento {
    pub fn comecar() -> PartidaEmAndamento {
        PARTIDAS_EM_ANDAMENTO.fetch_add(1, Ordering::SeqCst);
        PartidaEmAndamento(())
    }
}

impl Drop for PartidaEmAndamento {
    fn drop(&mut self) {
        // Cada guarda soma 1 ao nascer e só ele subtrai: nunca passa de 0.
        PARTIDAS_EM_ANDAMENTO.fetch_sub(1, Ordering::SeqCst);
    }
}

pub fn ha_partida_em_andamento() -> bool {
    PARTIDAS_EM_ANDAMENTO.load(Ordering::SeqCst) > 0
}

// ---------------------------------------------------------------------------
// Trava
// ---------------------------------------------------------------------------

/// A trava de [`ARQUIVO_TRAVA`]: aberta sem compartilhar, solta quando o
/// processo fecha o arquivo, inclusive morto (o Windows fecha os handles).
#[derive(Debug)]
pub struct Trava {
    _arquivo: fs::File,
}

/// `Ok(None)`: outro app aberto segura a trava. Fora do Windows não há trava
/// de verdade (o arquivo abre sempre): o app só sai para Windows.
pub fn travar(pastas: &PastasForge) -> io::Result<Option<Trava>> {
    fs::create_dir_all(pastas.raiz())?;
    let mut opcoes = fs::OpenOptions::new();
    opcoes.read(true).write(true).create(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        opcoes.share_mode(0);
    }
    match opcoes.open(pastas.raiz().join(ARQUIVO_TRAVA)) {
        Ok(arquivo) => Ok(Some(Trava { _arquivo: arquivo })),
        Err(err) if trava_de_outro(&err) => Ok(None),
        Err(err) => Err(err),
    }
}

fn trava_de_outro(err: &io::Error) -> bool {
    #[cfg(windows)]
    {
        err.raw_os_error() == Some(ERRO_DE_COMPARTILHAMENTO)
    }
    #[cfg(not(windows))]
    {
        let _ = err;
        false
    }
}

// ---------------------------------------------------------------------------
// Fonte, etapas e resultado
// ---------------------------------------------------------------------------

/// De onde vêm os scripts novos: o Forge oficial ([`Upstream`]) ou o falso
/// do teste.
pub trait Fonte {
    fn checar(&self, manifesto: &Manifesto, ja_aplicado: Option<&str>, estado: &mut EstadoGithub, agora: u64) -> Checagem;
    fn baixar(&self, diferenca: &Diferenca, destino: &Path) -> Result<Baixados, String>;
}

impl Fonte for Upstream {
    fn checar(&self, manifesto: &Manifesto, ja_aplicado: Option<&str>, estado: &mut EstadoGithub, agora: u64) -> Checagem {
        Upstream::checar(self, manifesto, ja_aplicado, estado, agora)
    }

    fn baixar(&self, diferenca: &Diferenca, destino: &Path) -> Result<Baixados, String> {
        Upstream::baixar(self, diferenca, destino)
    }
}

/// Os pontos entre as etapas, na ordem. [`Orquestrador::ao_chegar`] é
/// chamado logo depois de cada uma terminar (o teste mata o processo ali).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Etapa {
    /// Trava na mão e staging velho limpo.
    Travado,
    /// O Forge oficial respondeu e o `atualizacao.json` foi gravado.
    Checado,
    /// A base copiada para o staging.
    Copiado,
    /// Os scripts novos baixados no staging.
    Baixado,
    /// A ponte validou o lote.
    Validado,
    /// Recusadas fora e marca gravada no staging.
    Limpo,
    /// O staging virou `ambientes\<id>`.
    Montado,
    /// O ambiente novo passou no `ready`.
    Pronto,
    /// O `atual.json` aponta para ele.
    Ativado,
    /// Ambientes velhos fora e a checagem contada.
    Fim,
}

impl Etapa {
    pub const TODAS: [Etapa; 10] = [
        Etapa::Travado,
        Etapa::Checado,
        Etapa::Copiado,
        Etapa::Baixado,
        Etapa::Validado,
        Etapa::Limpo,
        Etapa::Montado,
        Etapa::Pronto,
        Etapa::Ativado,
        Etapa::Fim,
    ];

    pub fn nome(self) -> &'static str {
        match self {
            Etapa::Travado => "travado",
            Etapa::Checado => "checado",
            Etapa::Copiado => "copiado",
            Etapa::Baixado => "baixado",
            Etapa::Validado => "validado",
            Etapa::Limpo => "limpo",
            Etapa::Montado => "montado",
            Etapa::Pronto => "pronto",
            Etapa::Ativado => "ativado",
            Etapa::Fim => "fim",
        }
    }
}

/// Como terminou uma abertura. Nenhum vai para a tela: a tela lê o que o
/// ambiente da sessão tem ([`super::estado`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Resultado {
    /// Outro app aberto está checando.
    Ocupado,
    /// Checou há menos de 24 h, ou o GitHub mandou esperar.
    NaoDevida,
    SemNovidade,
    /// Sem rede ou resposta estranha: nada muda, tenta na próxima abertura.
    Indisponivel(String),
    /// Ambiente novo pronto no `atual.json`: vale na próxima abertura.
    Preparado { ambiente: String, aceitas: usize, recusadas: usize },
    /// O Forge recusou o lote inteiro, mesmo sem os scripts que não leu: o
    /// commit fica de quarentena.
    LoteRecusado(String),
    /// O ambiente novo não passou no `ready`: foi para a quarentena e o
    /// `atual.json` ficou no anterior.
    Quarentena { ambiente: String, motivo: String },
    /// Partidas interromperam a ponte vezes demais: fica para a próxima.
    Interrompido,
    /// Faltou peça (ambiente ativo, marca, manifesto, Java) ou erro de disco.
    Falhou(String),
}

impl Resultado {
    /// Se a checagem conta para o intervalo de 24 h. Sem rede ou com a
    /// validação pela metade, a próxima abertura tenta de novo.
    fn fecha_o_ciclo(&self) -> bool {
        !matches!(self, Resultado::Indisponivel(_) | Resultado::Interrompido)
    }
}

/// O commit (e o ambiente, se chegou a ser montado) que não passou.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Quarentena {
    pub commit: String,
    #[serde(default)]
    pub ambiente: Option<String>,
    pub motivo: String,
    /// Unix (s).
    pub quando: u64,
    /// A versão do app que pôs em quarentena. Ausente nas de antes do campo.
    #[serde(default)]
    pub app_versao: Option<String>,
}

impl Quarentena {
    pub fn ler(atualizacao: &Atualizacao) -> Option<Quarentena> {
        atualizacao.outros.get(CHAVE_QUARENTENA).and_then(|v| serde_json::from_value(v.clone()).ok())
    }

    /// Se segura `commit` no app `app_versao`. A gravada por outra versão, ou
    /// sem versão, não segura: o Forge de outra versão pode ler o que aquele
    /// não leu.
    pub fn segura(&self, commit: &str, app_versao: &str) -> bool {
        self.commit.eq_ignore_ascii_case(commit) && self.app_versao.as_deref() == Some(app_versao)
    }
}

// ---------------------------------------------------------------------------
// Orquestrador
// ---------------------------------------------------------------------------

/// Uma checagem. Os campos públicos são as costuras do teste; o app usa
/// [`iniciar_ao_abrir`].
pub struct Orquestrador<'a> {
    pub pastas: PastasForge,
    /// A base do instalador (`forge/res-base`), com `MARCA.json` e
    /// `res-manifest.json`.
    pub res_base: PathBuf,
    pub fonte: &'a dyn Fonte,
    pub ponte: &'a dyn Ponte,
    /// Unix (s).
    pub agora: u64,
    pub partida_em_andamento: &'a dyn Fn() -> bool,
    pub ao_chegar: &'a dyn Fn(Etapa),
    pub passo_da_espera: Duration,
    pub fumaca_segundos: u32,
    pub semente: u64,
}

fn nada_a_fazer(_: Etapa) {}

/// O resto de [`Orquestrador::montar_em`] depois de validado.
struct Lote {
    commit: String,
    marca: Marca,
    validado: SaidaValidar,
    removidas: usize,
}

impl<'a> Orquestrador<'a> {
    pub fn novo(
        pastas: PastasForge,
        res_base: PathBuf,
        fonte: &'a dyn Fonte,
        ponte: &'a dyn Ponte,
        agora: u64,
    ) -> Orquestrador<'a> {
        Orquestrador {
            pastas,
            res_base,
            fonte,
            ponte,
            agora,
            partida_em_andamento: &ha_partida_em_andamento,
            ao_chegar: &nada_a_fazer,
            passo_da_espera: PASSO_DA_ESPERA,
            fumaca_segundos: FUMACA_SEGUNDOS,
            semente: SEMENTE_DA_FUMACA,
        }
    }

    pub fn rodar(&self) -> Resultado {
        let trava = match travar(&self.pastas) {
            Ok(Some(trava)) => trava,
            Ok(None) => return Resultado::Ocupado,
            Err(err) => return Resultado::Falhou(format!("trava {ARQUIVO_TRAVA}: {err}")),
        };
        self.limpar_staging();
        (self.ao_chegar)(Etapa::Travado);
        let resultado = self.rodar_travado();
        drop(trava);
        resultado
    }

    fn rodar_travado(&self) -> Resultado {
        let pecas = match self.pecas() {
            Ok(pecas) => pecas,
            Err(motivo) => return Resultado::Falhou(motivo),
        };
        let (atual, marca_base, marca_ativa, manifesto) = pecas;
        let versao = marca_base.app_versao.as_str();
        let mut atualizacao = Atualizacao::ler(&self.pastas);
        if !atualizacao.github.checagem_devida_para(versao, self.agora) {
            return Resultado::NaoDevida;
        }
        let antes = atualizacao.github.ultima_checagem;
        let checagem =
            self.fonte.checar(&manifesto, marca_ativa.scripts_ate.as_deref(), &mut atualizacao.github, self.agora);
        let diferenca = match checagem {
            Checagem::Novos(diferenca) => diferenca,
            outra => {
                let resultado = match outra {
                    Checagem::Adiada { .. } => Resultado::NaoDevida,
                    Checagem::Indisponivel(motivo) => Resultado::Indisponivel(motivo),
                    Checagem::SemNovidade | Checagem::Novos(_) => {
                        // Foi até o fim: as 24 h contam para esta versão.
                        atualizacao.github.app_versao = Some(versao.to_string());
                        Resultado::SemNovidade
                    }
                };
                self.gravar(&atualizacao);
                (self.ao_chegar)(Etapa::Checado);
                return resultado;
            }
        };
        // ETag e limite valem já; a checagem só conta quando o ciclo fecha.
        let checou = atualizacao.github.ultima_checagem;
        atualizacao.github.ultima_checagem = antes;
        self.gravar(&atualizacao);
        (self.ao_chegar)(Etapa::Checado);

        let quarentena = Quarentena::ler(&atualizacao);
        let resultado = if quarentena.is_some_and(|q| q.segura(&diferenca.commit, versao)) {
            tracing::info!(commit = %diferenca.commit, "scripts novos em quarentena: espera o próximo commit");
            Resultado::SemNovidade
        } else {
            self.montar(&atual, &marca_base, &diferenca, &mut atualizacao)
        };
        if resultado.fecha_o_ciclo() {
            atualizacao.github.ultima_checagem = checou;
            atualizacao.github.app_versao = Some(versao.to_string());
            self.gravar(&atualizacao);
        }
        (self.ao_chegar)(Etapa::Fim);
        resultado
    }

    /// O ambiente ativo, a marca da base, a do ativo e o manifesto.
    fn pecas(&self) -> Result<(Atual, Marca, Marca, Manifesto), String> {
        let atual = ler_atual(&self.pastas)
            .filter(|a| ambiente_inteiro(&self.pastas.ambiente(&a.ambiente)))
            .ok_or("sem ambiente do Forge ativo (atual.json)")?;
        let marca_base = Marca::ler(&self.res_base.join(ARQUIVO_MARCA)).map_err(|err| err.to_string())?;
        let marca_ativa =
            Marca::ler(&self.pastas.ambiente(&atual.ambiente).join(ARQUIVO_MARCA)).map_err(|err| err.to_string())?;
        if !marca_ativa.mesma_base(&marca_base) {
            return Err(format!("o ambiente ativo {} não é da base do instalador", atual.ambiente));
        }
        let candidatos = candidatos_do_manifesto(&self.res_base, &self.pastas);
        let manifesto = candidatos
            .iter()
            .find(|c| c.is_file())
            .ok_or_else(|| {
                let lista: Vec<String> = candidatos.iter().map(|c| c.display().to_string()).collect();
                format!("sem {ARQUIVO_MANIFESTO} (procurei {})", lista.join(" e "))
            })
            .and_then(|c| Manifesto::ler(c).map_err(|err| err.to_string()))?;
        if commit_curto(&manifesto.commit) != commit_curto(&marca_base.forge_codigo) {
            return Err(format!("{ARQUIVO_MANIFESTO} é do commit {}, a base é do {}", manifesto.commit, marca_base.forge_codigo));
        }
        Ok((atual, marca_base, marca_ativa, manifesto))
    }

    fn gravar(&self, atualizacao: &Atualizacao) {
        if let Err(err) = atualizacao.gravar(&self.pastas) {
            tracing::warn!(%err, "não consegui gravar o atualizacao.json");
        }
    }

    /// Tira do staging o que nenhuma montagem viva usa: as nossas (a trava
    /// garante que não há outra), o lixo e sobra velha de outra abertura.
    fn limpar_staging(&self) {
        let Ok(entradas) = fs::read_dir(self.pastas.staging()) else { return };
        for entrada in entradas.filter_map(Result::ok) {
            let nome = entrada.file_name().to_string_lossy().into_owned();
            let velha = entrada
                .metadata()
                .and_then(|m| m.modified())
                .ok()
                .and_then(|quando| quando.elapsed().ok())
                .is_some_and(|idade| idade > IDADE_DA_SOBRA);
            if !(nome.starts_with(PREFIXO_NOVO) || nome.starts_with(PREFIXO_LIXO) || velha) {
                continue;
            }
            let caminho = entrada.path();
            let apagado = if caminho.is_dir() { fs::remove_dir_all(&caminho) } else { fs::remove_file(&caminho) };
            if let Err(err) = apagado {
                tracing::warn!(%err, path = %caminho.display(), "sobra no staging em uso: fica para a próxima");
            }
        }
    }

    fn montar(&self, atual: &Atual, marca_base: &Marca, diferenca: &Diferenca, atualizacao: &mut Atualizacao) -> Resultado {
        let mut marca = marca_base.clone();
        marca.scripts_ate = Some(diferenca.commit.clone());
        marca.aceitas = Vec::new();
        marca.recusadas = Vec::new();
        let id = match marca.id() {
            Ok(id) => id,
            Err(err) => return Resultado::Falhou(err.to_string()),
        };
        if id == atual.ambiente {
            return Resultado::SemNovidade;
        }
        let staging = self.pastas.staging().join(format!("{PREFIXO_NOVO}{}", sufixo_unico()));
        let lote = self.montar_em(&staging, &id, marca, diferenca);
        // Deu certo, o staging virou o ambiente; deu errado, sai inteiro.
        if staging.exists() {
            if let Err(err) = fs::remove_dir_all(&staging) {
                tracing::warn!(%err, path = %staging.display(), "staging fica para a próxima abertura");
            }
        }
        let lote = match lote {
            Ok(lote) => lote,
            Err(Recusa::Lote { motivo, .. }) => {
                self.por_em_quarentena(atualizacao, &diferenca.commit, None, &motivo, &marca_base.app_versao);
                return Resultado::LoteRecusado(motivo);
            }
            // A ponte não respondeu (Java, prazo): culpa do app, não das cartas.
            Err(Recusa::Ponte(motivo)) => return Resultado::Falhou(motivo),
            Err(Recusa::Parou(resultado)) => return resultado,
        };
        self.ativar(atual, &id, lote, atualizacao)
    }

    /// Copia a base, baixa, valida, tira as recusadas e dá o nome final.
    fn montar_em(&self, staging: &Path, id: &str, mut marca: Marca, diferenca: &Diferenca) -> Result<Lote, Recusa> {
        let falhou = |motivo: String| Recusa::Parou(Resultado::Falhou(motivo));
        fs::create_dir_all(staging).map_err(|err| falhou(format!("criar {}: {err}", staging.display())))?;
        preencher_ambiente(&self.pastas, &self.res_base, staging).map_err(|err| falhou(err.to_string()))?;
        (self.ao_chegar)(Etapa::Copiado);

        let res = staging.join("res");
        let baixados = self
            .fonte
            .baixar(diferenca, &res)
            .map_err(|motivo| Recusa::Parou(Resultado::Indisponivel(motivo)))?;
        if baixados.gravados.is_empty() {
            tracing::warn!(recusados = baixados.recusados.len(), "nenhum script novo conferiu: nada a validar");
            return Err(Recusa::Parou(Resultado::SemNovidade));
        }
        (self.ao_chegar)(Etapa::Baixado);

        let mut gravados = baixados.gravados;
        let (validado, ilegiveis) = self.validar_em_rodadas(staging, &mut gravados)?;
        (self.ao_chegar)(Etapa::Validado);

        // Os ilegíveis já saíram do staging e de `gravados`, e o Forge da
        // rodada que passou nem os viu: não entram na conta do `ready`.
        let removidas = remover_recusadas(&res, &gravados, &validado).map_err(falhou)?;
        marca.aceitas = validado.aceitas.iter().filter(|s| s.e_carta()).map(|s| s.nome_para_tela()).collect();
        marca.recusadas = validado
            .recusadas
            .iter()
            .chain(&ilegiveis)
            .filter(|s| s.e_carta())
            .map(|s| Recusada {
                nome: s.nome_para_tela(),
                set: s.set.clone().unwrap_or_default(),
                motivo: s.motivo.clone().unwrap_or_default(),
            })
            .collect();
        for temporario in [ARQUIVO_LISTA, ARQUIVO_SAIDA] {
            let _ = fs::remove_file(staging.join(temporario));
        }
        let texto = serde_json::to_vec(&marca).map_err(|err| falhou(format!("serializar a marca: {err}")))?;
        fs::write(staging.join(ARQUIVO_MARCA), texto).map_err(|err| falhou(format!("gravar a marca: {err}")))?;
        (self.ao_chegar)(Etapa::Limpo);

        self.nomear(staging, &self.pastas.ambiente(id)).map_err(falhou)?;
        (self.ao_chegar)(Etapa::Montado);
        Ok(Lote { commit: diferenca.commit.clone(), marca, validado, removidas })
    }

    /// O staging montado vira `ambientes\<id>` por `rename`: ambiente pela
    /// metade nunca aparece com o nome final. Um de mesmo nome (de uma
    /// abertura morta antes do `atual.json`, que nunca passou no `ready`)
    /// sai antes.
    fn nomear(&self, staging: &Path, destino: &Path) -> Result<(), String> {
        fs::create_dir_all(self.pastas.ambientes())
            .map_err(|err| format!("criar {}: {err}", self.pastas.ambientes().display()))?;
        if destino.exists() {
            jogar_fora(&self.pastas, destino).map_err(|err| format!("tirar {} do caminho: {err}", destino.display()))?;
        }
        fs::rename(staging, destino).map_err(|err| format!("ativar {}: {err}", destino.display()))
    }

    /// `--validar` com a fumaça no staging, refeito se uma partida começar.
    fn validar(&self, staging: &Path, gravados: &[String]) -> Result<SaidaValidar, Recusa> {
        let falhou = |motivo: String| Recusa::Parou(Resultado::Falhou(motivo));
        let lista = staging.join(ARQUIVO_LISTA);
        let saida = staging.join(ARQUIVO_SAIDA);
        let mut texto = gravados.join("\n");
        texto.push('\n');
        fs::write(&lista, texto).map_err(|err| falhou(format!("gravar {}: {err}", lista.display())))?;
        // O staging mora em `%LOCALAPPDATA%`, com o nome do usuário do Windows.
        let args = vec![
            "--validar".to_string(),
            "--novas".to_string(),
            caminho_para_a_jvm(&lista).to_string_lossy().into_owned(),
            "--saida".to_string(),
            caminho_para_a_jvm(&saida).to_string_lossy().into_owned(),
            "--fumaca".to_string(),
            self.fumaca_segundos.to_string(),
            "--seed".to_string(),
            self.semente.to_string(),
        ];
        let rodou = self.sem_partida(|parar| {
            // Saída de uma tentativa interrompida não vale para a seguinte.
            let _ = fs::remove_file(&saida);
            self.ponte.validar(staging, &args, parar)
        })?;
        match veredito(&rodou, &saida) {
            Veredito::Lote(lote) => Ok(lote),
            Veredito::Recusado { motivo, ilegiveis } => Err(Recusa::Lote { motivo, ilegiveis }),
            Veredito::Erro(motivo) => Err(falhou(motivo)),
        }
    }

    /// [`validar`](Self::validar) em até [`RODADAS_DE_ILEGIVEIS`] rodadas:
    /// lote recusado que aponta scripts que o Forge não leu volta sem eles
    /// (do staging e de `gravados`). Devolve a validação que passou e os que
    /// saíram. Sobrou nada: [`Resultado::SemNovidade`], sem quarentena.
    fn validar_em_rodadas(
        &self,
        staging: &Path,
        gravados: &mut Vec<String>,
    ) -> Result<(SaidaValidar, Vec<ScriptValidado>), Recusa> {
        let res = staging.join("res");
        let mut fora = Vec::new();
        let mut rodada = 1;
        loop {
            let (motivo, ilegiveis) = match self.validar(staging, gravados) {
                Ok(validado) => return Ok((validado, fora)),
                Err(Recusa::Lote { motivo, ilegiveis }) if !ilegiveis.is_empty() => (motivo, ilegiveis),
                Err(outra) => return Err(outra),
            };
            let tirados =
                tirar_ilegiveis(&res, gravados, ilegiveis).map_err(|motivo| Recusa::Parou(Resultado::Falhou(motivo)))?;
            // Apontou só o que não foi baixado: o mesmo lote voltaria recusado.
            if tirados.is_empty() {
                return Err(Recusa::Lote { motivo, ilegiveis: Vec::new() });
            }
            let arquivos: Vec<&str> = tirados.iter().filter_map(|s| s.arquivo.as_deref()).collect();
            tracing::info!(rodada, ?arquivos, restam = gravados.len(), "o Forge não leu scripts novos: saem do lote");
            fora.extend(tirados);
            if gravados.is_empty() {
                tracing::info!("só havia script ilegível: espera uma versão do app que leia");
                return Err(Recusa::Parou(Resultado::SemNovidade));
            }
            if rodada >= RODADAS_DE_ILEGIVEIS {
                let motivo = format!("{motivo} ({rodada} rodadas tirando os ilegíveis)");
                return Err(Recusa::Lote { motivo, ilegiveis: Vec::new() });
            }
            rodada += 1;
        }
    }

    /// Roda `etapa` quando não houver partida, de novo se uma partida a
    /// interromper, até [`INTERRUPCOES_MAXIMAS`].
    fn sem_partida<T>(&self, etapa: impl Fn(&dyn Fn() -> bool) -> Result<T, ErroPonte>) -> Result<T, Recusa> {
        let parar = || (self.partida_em_andamento)();
        for _ in 0..=INTERRUPCOES_MAXIMAS {
            while (self.partida_em_andamento)() {
                thread::sleep(self.passo_da_espera);
            }
            match etapa(&parar) {
                Ok(valor) => return Ok(valor),
                Err(ErroPonte::Interrompida) => tracing::info!("partida começou: a ponte espera ela acabar"),
                Err(ErroPonte::Falhou(motivo)) => return Err(Recusa::Ponte(motivo)),
            }
        }
        Err(Recusa::Parou(Resultado::Interrompido))
    }

    /// Smoke de `ready` no ambiente novo e, só então, o `atual.json`.
    fn ativar(&self, atual: &Atual, id: &str, lote: Lote, atualizacao: &mut Atualizacao) -> Resultado {
        let destino = self.pastas.ambiente(id);
        let pronto = self.sem_partida(|parar| self.ponte.ready(&destino, parar));
        let motivo = match pronto {
            Ok(cartas) => conferir_cartas(cartas, &lote).err(),
            Err(Recusa::Parou(resultado)) => return resultado,
            Err(Recusa::Ponte(motivo) | Recusa::Lote { motivo, .. }) => Some(motivo),
        };
        if let Some(motivo) = motivo {
            tracing::warn!(ambiente = %id, %motivo, "ambiente novo não subiu: quarentena");
            self.por_em_quarentena(atualizacao, &lote.commit, Some(&destino), &motivo, &lote.marca.app_versao);
            return Resultado::Quarentena { ambiente: id.to_string(), motivo };
        }
        (self.ao_chegar)(Etapa::Pronto);

        let novo = Atual { v: VERSAO_DO_FORMATO, ambiente: id.to_string(), anterior: Some(atual.ambiente.clone()) };
        if let Err(err) = gravar_atual(&self.pastas, &novo) {
            return Resultado::Falhou(err.to_string());
        }
        (self.ao_chegar)(Etapa::Ativado);
        tracing::info!(
            ambiente = %id,
            aceitas = lote.marca.aceitas.len(),
            recusadas = lote.marca.recusadas.len(),
            "cartas novas prontas para a próxima abertura"
        );

        let removidos = limpar_ambientes(&self.pastas, &[id, atual.ambiente.as_str()]);
        if !removidos.is_empty() {
            tracing::info!(?removidos, "ambientes antigos do Forge apagados");
        }
        if atualizacao.outros.remove(CHAVE_QUARENTENA).is_some() {
            self.esvaziar_quarentena();
        }
        Resultado::Preparado {
            ambiente: id.to_string(),
            aceitas: lote.marca.aceitas.len(),
            recusadas: lote.marca.recusadas.len(),
        }
    }

    fn por_em_quarentena(
        &self,
        atualizacao: &mut Atualizacao,
        commit: &str,
        ambiente: Option<&Path>,
        motivo: &str,
        app_versao: &str,
    ) {
        let mut nome = None;
        if let Some(dir) = ambiente {
            self.esvaziar_quarentena();
            let id = dir.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            let alvo = self.pastas.quarentena().join(&id);
            let movido = fs::create_dir_all(self.pastas.quarentena()).and_then(|()| fs::rename(dir, &alvo));
            if let Err(err) = movido {
                tracing::warn!(%err, path = %dir.display(), "não consegui mover para a quarentena: apago");
                if let Err(err) = jogar_fora(&self.pastas, dir) {
                    tracing::warn!(%err, path = %dir.display(), "ambiente em quarentena ficou em ambientes");
                }
            }
            nome = Some(id);
        }
        let registro = Quarentena {
            commit: commit.to_string(),
            ambiente: nome,
            motivo: motivo.to_string(),
            quando: self.agora,
            app_versao: Some(app_versao.to_string()),
        };
        match serde_json::to_value(&registro) {
            Ok(valor) => {
                atualizacao.outros.insert(CHAVE_QUARENTENA.to_string(), valor);
            }
            Err(err) => tracing::warn!(%err, "não consegui registrar a quarentena"),
        }
    }

    /// Fica só o último em quarentena: cada um são dezenas de MB.
    fn esvaziar_quarentena(&self) {
        let Ok(entradas) = fs::read_dir(self.pastas.quarentena()) else { return };
        for entrada in entradas.filter_map(Result::ok) {
            if let Err(err) = jogar_fora(&self.pastas, &entrada.path()) {
                tracing::warn!(%err, path = %entrada.path().display(), "quarentena velha ficou");
            }
        }
    }
}

/// Por que a montagem parou.
enum Recusa {
    /// Culpa das cartas: quarentena do commit, a não ser que `ilegiveis`
    /// possam sair e o resto passe ([`Orquestrador::validar_em_rodadas`]).
    Lote { motivo: String, ilegiveis: Vec<ScriptValidado> },
    /// A ponte falhou (o motivo vem do Forge).
    Ponte(String),
    /// Parou com este resultado, sem quarentena.
    Parou(Resultado),
}

/// Tira do staging os scripts recusados. Só apaga o que está em `gravados`:
/// a saída da ponte não escolhe arquivo fora do que foi baixado. Devolve
/// quantos saíram.
fn remover_recusadas(res: &Path, gravados: &[String], validado: &SaidaValidar) -> Result<usize, String> {
    let baixados: BTreeSet<&str> = gravados.iter().map(String::as_str).collect();
    let mut removidas = 0;
    for recusada in &validado.recusadas {
        let Some(arquivo) = recusada.arquivo.as_deref().map(|a| a.replace('\\', "/")) else { continue };
        let Some(relativo) = baixados.get(arquivo.as_str()) else {
            tracing::warn!(%arquivo, "recusada fora da lista baixada: ignorada");
            continue;
        };
        if apagar_do_res(res, relativo)? {
            removidas += 1;
        }
    }
    Ok(removidas)
}

/// Tira do staging e de `gravados` os scripts que o Forge não leu. Como em
/// [`remover_recusadas`], só sai o que está em `gravados`. Devolve os que
/// saíram.
fn tirar_ilegiveis(
    res: &Path,
    gravados: &mut Vec<String>,
    ilegiveis: Vec<ScriptValidado>,
) -> Result<Vec<ScriptValidado>, String> {
    let mut tirados = Vec::new();
    for script in ilegiveis {
        let Some(arquivo) = script.arquivo.as_deref().map(|a| a.replace('\\', "/")) else { continue };
        let antes = gravados.len();
        gravados.retain(|g| *g != arquivo);
        if gravados.len() == antes {
            tracing::warn!(%arquivo, "ilegível fora da lista baixada: ignorado");
            continue;
        }
        apagar_do_res(res, &arquivo)?;
        tirados.push(script);
    }
    Ok(tirados)
}

/// Apaga `relativo` (barra normal) de `res`, pedaço a pedaço, como o
/// `baixar` gravou. Já ausente não é erro: devolve se apagou.
fn apagar_do_res(res: &Path, relativo: &str) -> Result<bool, String> {
    let caminho = relativo.split('/').fold(res.to_path_buf(), |c, parte| c.join(parte));
    match fs::remove_file(&caminho) {
        Ok(()) => Ok(true),
        Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(err) => Err(format!("tirar {} do staging: {err}", caminho.display())),
    }
}

/// Onde procurar o `res-manifest.json`, nesta ordem: `<app>/forge/meta`, ao
/// lado da `res-base` (onde o instalador o põe: fora da `res-base`, que vira
/// o `res` do ambiente), dentro da `res-base` (builds de antes dessa troca) e
/// a pasta do Forge em `%LOCALAPPDATA%`.
fn candidatos_do_manifesto(res_base: &Path, pastas: &PastasForge) -> Vec<PathBuf> {
    let meta = res_base.parent().map(|forge| forge.join(PASTA_META).join(ARQUIVO_MANIFESTO));
    meta.into_iter()
        .chain([res_base.join(ARQUIVO_MANIFESTO), pastas.raiz().join(ARQUIVO_MANIFESTO)])
        .collect()
}

/// O `ready` tem de ver pelo menos o que o `--validar` viu, menos as
/// recusadas que saíram.
fn conferir_cartas(cartas: u32, lote: &Lote) -> Result<(), String> {
    let removidas = u64::try_from(lote.removidas).unwrap_or(u64::MAX);
    // Piso em 1: um Forge sem carta nenhuma nunca está pronto. O
    // `saturating_sub` é o piso, não esconde conta errada.
    let minimo = lote.validado.cartas_na_base.map_or(1, |base| u64::from(base).saturating_sub(removidas).max(1));
    if u64::from(cartas) >= minimo {
        Ok(())
    } else {
        Err(format!("o ready carregou {cartas} cartas, o --validar viu {minimo}"))
    }
}

// ---------------------------------------------------------------------------
// Ao abrir o app
// ---------------------------------------------------------------------------

/// Sobe a thread `cartas-novas` em prioridade baixa. `None` quando não há
/// base embutida ([`ENV_FORGE_BASE_RES`]: quem roda do repositório usa o
/// clone) ou `LOCALAPPDATA`.
pub fn iniciar_ao_abrir() -> Option<thread::JoinHandle<Resultado>> {
    let res_base = std::env::var_os(ENV_FORGE_BASE_RES).filter(|v| !v.is_empty()).map(PathBuf::from)?;
    let pastas = PastasForge::do_processo()?;
    let lancada = thread::Builder::new().name("cartas-novas".into()).spawn(move || {
        prioridade_baixa();
        // O Scryfall antes: são segundos de rede, sem JVM, e não espera a
        // partida acabar como a validação do Forge espera.
        super::scryfall::checar_ao_abrir(&pastas).registrar();
        let resultado = checar_ao_abrir(pastas, res_base);
        tracing::info!(?resultado, "checagem de cartas novas do Forge");
        resultado
    });
    match lancada {
        Ok(thread) => Some(thread),
        Err(err) => {
            tracing::warn!(%err, "não consegui subir a thread das cartas novas");
            None
        }
    }
}

fn checar_ao_abrir(pastas: PastasForge, res_base: PathBuf) -> Resultado {
    let Some(fonte) = Upstream::do_processo() else {
        return Resultado::Falhou("MTG_FORGE_UPSTREAM recusada".to_string());
    };
    let cfg = match ConfigForge::do_ambiente() {
        Ok(cfg) => cfg,
        Err(motivo) => return Resultado::Falhou(format!("ponte do Forge indisponível: {motivo}")),
    };
    let ponte = PonteProcesso::java(cfg);
    let agora = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
    Orquestrador::novo(pastas, res_base, &fonte, &ponte, agora).rodar()
}

/// Modo de fundo do Windows na thread atual: CPU e disco na menor prioridade
/// (`THREAD_MODE_BACKGROUND_BEGIN`). A cópia da base e o download não
/// disputam com a janela; a JVM sobe abaixo do normal por conta própria.
#[cfg(windows)]
fn prioridade_baixa() {
    use std::ffi::c_void;

    const THREAD_MODE_BACKGROUND_BEGIN: i32 = 0x0001_0000;
    #[link(name = "kernel32")]
    extern "system" {
        fn GetCurrentThread() -> *mut c_void;
        fn SetThreadPriority(thread: *mut c_void, prioridade: i32) -> i32;
    }
    // SAFETY: `GetCurrentThread` não recebe nada e devolve um pseudo-handle
    // que vale sempre para a thread que chama; `SetThreadPriority` só lê os
    // dois inteiros, e o modo de fundo é aceito justamente com esse handle.
    // Nenhum ponteiro é desreferenciado deste lado.
    let ok = unsafe { SetThreadPriority(GetCurrentThread(), THREAD_MODE_BACKGROUND_BEGIN) };
    if ok == 0 {
        tracing::debug!("a thread das cartas novas ficou na prioridade normal");
    }
}

#[cfg(not(windows))]
fn prioridade_baixa() {}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]
    use super::*;
    use crate::atualiza_cartas::validar::ScriptValidado;

    fn recusada(arquivo: &str) -> ScriptValidado {
        ScriptValidado { arquivo: Some(arquivo.to_string()), ..ScriptValidado::default() }
    }

    #[test]
    fn so_sai_recusada_que_foi_baixada() {
        let dir = std::env::temp_dir().join(format!("mtgpro-orq-recusadas-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let res = dir.join("res");
        for arquivo in ["cardsfolder/a/ruim.txt", "cardsfolder/a/boa.txt", "editions/Base.txt"] {
            let caminho = res.join(arquivo);
            fs::create_dir_all(caminho.parent().unwrap()).unwrap();
            fs::write(&caminho, "x").unwrap();
        }
        let gravados = vec!["cardsfolder/a/ruim.txt".to_string(), "cardsfolder/a/boa.txt".to_string()];
        let validado = SaidaValidar {
            recusadas: vec![
                // Barra invertida vira normal; a da base e a que escapa da res não saem.
                recusada("cardsfolder\\a\\ruim.txt"),
                recusada("editions/Base.txt"),
                recusada("../../fora.txt"),
                ScriptValidado::default(),
            ],
            ..SaidaValidar::default()
        };
        assert_eq!(remover_recusadas(&res, &gravados, &validado).unwrap(), 1);
        assert!(!res.join("cardsfolder/a/ruim.txt").exists());
        assert!(res.join("cardsfolder/a/boa.txt").is_file() && res.join("editions/Base.txt").is_file());
        // De novo: já saiu, não é erro.
        assert_eq!(remover_recusadas(&res, &gravados, &validado).unwrap(), 0);
        // Lista vazia: nada sai.
        assert_eq!(remover_recusadas(&res, &[], &validado).unwrap(), 0);
        let _ = fs::remove_dir_all(&dir);
    }

    fn lote(cartas_na_base: Option<u32>, removidas: usize) -> Lote {
        let marca: Marca =
            serde_json::from_str(r#"{"v":1,"appVersao":"0.2.6","forgeCodigo":"abc1234def"}"#).unwrap();
        let validado = SaidaValidar { cartas_na_base, ..SaidaValidar::default() };
        Lote { commit: "f".repeat(40), marca, validado, removidas }
    }

    #[test]
    fn ready_tem_de_ver_as_cartas_do_validar_menos_as_recusadas() {
        assert!(conferir_cartas(33_564, &lote(Some(33_565), 1)).is_ok());
        assert!(conferir_cartas(33_563, &lote(Some(33_565), 1)).is_err(), "perdeu carta no caminho");
        assert!(conferir_cartas(1, &lote(None, 0)).is_ok(), "sem a contagem do validar, basta subir com cartas");
        assert!(conferir_cartas(0, &lote(None, 0)).is_err(), "Forge sem carta nenhuma não está pronto");
        assert!(conferir_cartas(0, &lote(Some(2), usize::MAX)).is_err(), "o piso é 1");
        assert!(conferir_cartas(u32::MAX, &lote(Some(u32::MAX), 0)).is_ok());
    }

    #[test]
    fn partida_conta_enquanto_o_guarda_vive() {
        let guarda = PartidaEmAndamento::comecar();
        assert!(ha_partida_em_andamento());
        let outra = PartidaEmAndamento::comecar();
        drop(guarda);
        assert!(ha_partida_em_andamento(), "ainda há uma");
        drop(outra);
    }

    #[test]
    fn quarentena_ilegivel_conta_como_nenhuma() {
        let mut atualizacao = Atualizacao::default();
        assert_eq!(Quarentena::ler(&atualizacao), None);
        atualizacao.outros.insert(CHAVE_QUARENTENA.into(), serde_json::json!({"commit": 5}));
        assert_eq!(Quarentena::ler(&atualizacao), None);
        atualizacao.outros.insert(
            CHAVE_QUARENTENA.into(),
            serde_json::json!({"commit": "abc", "motivo": "m", "quando": 1, "novo": true}),
        );
        assert_eq!(
            Quarentena::ler(&atualizacao),
            Some(Quarentena { commit: "abc".into(), ambiente: None, motivo: "m".into(), quando: 1, app_versao: None })
        );
    }

    #[test]
    fn quarentena_so_segura_o_commit_na_versao_que_a_gravou() {
        let q = Quarentena {
            commit: "ABC1234".into(),
            ambiente: None,
            motivo: "m".into(),
            quando: 1,
            app_versao: Some("0.2.7".into()),
        };
        assert!(q.segura("abc1234", "0.2.7"));
        assert!(!q.segura("abc1234", "0.2.8"), "versão nova tenta de novo");
        assert!(!q.segura("def5678", "0.2.7"), "commit novo passa");
        let sem_versao = Quarentena { app_versao: None, ..q };
        assert!(!sem_versao.segura("abc1234", "0.2.7"), "a de antes do campo não segura");
        assert!(!sem_versao.segura("abc1234", ""));
    }

    #[test]
    fn so_sai_ilegivel_que_foi_baixado() {
        let dir = std::env::temp_dir().join(format!("mtgpro-orq-ilegiveis-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let res = dir.join("res");
        for arquivo in ["cardsfolder/h/hela.txt", "cardsfolder/a/boa.txt", "editions/Base.txt"] {
            let caminho = res.join(arquivo);
            fs::create_dir_all(caminho.parent().unwrap()).unwrap();
            fs::write(&caminho, "x").unwrap();
        }
        let mut gravados = vec!["cardsfolder/h/hela.txt".to_string(), "cardsfolder/a/boa.txt".to_string()];
        let ilegiveis = vec![
            // Barra invertida vira normal; a da base e a que escapa da res não saem.
            recusada("cardsfolder\\h\\hela.txt"),
            recusada("editions/Base.txt"),
            recusada("../../fora.txt"),
            ScriptValidado::default(),
        ];
        let tirados = tirar_ilegiveis(&res, &mut gravados, ilegiveis).unwrap();
        assert_eq!(tirados, [recusada("cardsfolder\\h\\hela.txt")]);
        assert_eq!(gravados, ["cardsfolder/a/boa.txt"], "sai da lista da próxima rodada");
        assert!(!res.join("cardsfolder/h/hela.txt").exists());
        assert!(res.join("cardsfolder/a/boa.txt").is_file() && res.join("editions/Base.txt").is_file());
        // De novo: já saiu da lista, nada sai. Lista vazia: nada sai.
        assert!(tirar_ilegiveis(&res, &mut gravados, vec![recusada("cardsfolder/h/hela.txt")]).unwrap().is_empty());
        assert!(tirar_ilegiveis(&res, &mut gravados, Vec::new()).unwrap().is_empty());
        assert_eq!(gravados, ["cardsfolder/a/boa.txt"]);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn prioridade_baixa_nao_derruba_a_thread() {
        let feito = thread::spawn(|| {
            prioridade_baixa();
            42
        });
        assert_eq!(feito.join().unwrap(), 42);
    }

    #[test]
    fn sem_base_embutida_nao_sobe_thread() {
        // Este binário de teste não define a base embutida.
        if std::env::var_os(ENV_FORGE_BASE_RES).is_none() {
            assert!(iniciar_ao_abrir().is_none());
        }
    }
}
