//! Uma partida no motor do Forge, do `start` do cliente ao `done`.
//!
//! Fases 2 e 4 do plano (`data/ponte-forge/plano-motor-forge.md`, seção 9):
//! duelo construído ou Commander de 2 a 4, com ou sem humano (no máximo um).
//! A JVM sobe sem `--selftest`, emite `ready`,
//! e o servidor manda o `start` pelo stdin com os baralhos REAIS dos assentos,
//! por nome de carta (`fase0-ponte.md`, seção 7). Daí em diante:
//!
//! - cada linha da ponte vira o mesmo `ServerFrame` do motor MTGPRO — `ask`
//!   vira `Choice`, `rejected` vira `Rejected`, `notice` vira `Notice` — e sai
//!   pelo mesmo canal, então `playback_loop` (`routes.rs`) e o `PromptPanel` da
//!   web valem do mesmo jeito;
//! - cada resposta do humano (`Resposta`, a mesma fila do `HumanAgent`) vira
//!   uma linha no stdin: `answer`, `attack`, `block`, `concede`, `armStop`.
//!
//! O Forge é a única fonte de verdade da regra: o servidor não confere índice
//! nem par de combate, só repassa. Resposta ilegal volta como `rejected`.
use std::io::Write;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::time::{Duration, Instant};

use tokio::sync::mpsc::Sender;
use tracing::{debug, info, warn};

use super::fio::{AssentoPonte, ComandoPonte, LinhaPonte, QuadroPonte, StartPonte};
use super::processo::{
    commit_do_clone, escrever_linha, ConfigForge, ErroForge, Leitura, ProcessoForge, PRAZO_READY,
};
use super::reserva;
use crate::human::{Resposta, LIMITE_PADRAO};
use crate::protocol::{EngineStatus, Perspective, SeatRequest, ServerFrame};
use crate::sim;

/// Teto da partida entre bots, passado à ponte (`matchTimeoutS`). Estourou:
/// a ponte declara empate e emite `done` com `status: "prazo"`. A partida
/// mais longa medida na Fase 0 levou 7 s; dez minutos é JVM perdida.
const PRAZO_PARTIDA_BOTS_S: u32 = 600;

/// Teto da partida com humano. Uma hora é o padrão da ponte
/// (`PedidoDePartida.PRAZO_PARTIDA_PADRAO_S`): duelo pensado com calma cabe,
/// e uma mesa que ninguém fecha não segura a JVM para sempre.
const PRAZO_PARTIDA_HUMANO_S: u32 = 3_600;

/// Commander de 4 entre bots: medido em 12/10/2026, 19 s para 40 turnos e
/// 139 s para 102 (com um humano roteirizado). Meia hora é JVM perdida.
const PRAZO_PARTIDA_BOTS_COMMANDER_S: u32 = 1_800;

/// Commander com humano: uma mesa de quatro pensada com calma passa de uma
/// hora fácil, e o prazo da partida inteira encerrava em empate no meio.
/// Quatro horas ainda solta a JVM de uma mesa esquecida (que já anda sozinha
/// pelo prazo de cada pergunta, `LIMITE_PADRAO`).
const PRAZO_PARTIDA_HUMANO_COMMANDER_S: u32 = 14_400;

/// Quanto tempo sem linha nenhuma o servidor tolera antes de desistir da
/// JVM, FORA de pergunta aberta. A IA do Forge pensa no máximo
/// `MATCH_AI_TIMEOUT` (5 s) por decisão e a ponte emite um quadro a cada
/// troca de prioridade; dois minutos mudo é JVM travada, não partida lenta.
/// Com pergunta aberta a ponte fica muda esperando o humano, e a tolerância
/// cresce pelo prazo da pergunta ([`silencio_tolerado`]).
const PRAZO_SILENCIO: Duration = Duration::from_secs(120);

/// De quanto em quanto tempo a espera por linha acorda para ver se o cliente
/// ainda está lá. Não atrasa resposta nenhuma: quem escreve no stdin é a
/// thread de [`escrever_respostas`].
const TIQUE: Duration = Duration::from_millis(500);

/// De quanto em quanto tempo o escritor do stdin acorda para ver se a
/// partida acabou. É o teto da espera pelo escritor no fim da partida.
const TIQUE_ESCRITOR: Duration = Duration::from_millis(100);

/// Depois do `done`, quanto a JVM tem para sair sozinha antes de ser morta.
const CARENCIA_FIM: Duration = Duration::from_secs(5);

/// Perfil da IA do Forge nos assentos de bot (decisão D2 do plano: `Default`;
/// a escolha por assento no lobby ainda não existe).
const PERFIL_IA: &str = "Default";

/// Formatos que não são Commander jogam duelo, como no motor MTGPRO
/// (`AppState::seat_range`).
const ASSENTOS_DUELO: usize = sim::MIN_SEATS;

/// Um assento já resolvido para o Forge: nome na mesa e baralho por nome.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AssentoForge {
    pub nome: String,
    pub humano: bool,
    pub cartas: Vec<LinhaPonte>,
    /// O(s) comandante(s), por nome. Vazio fora de Commander: o comandante de
    /// um baralho do editor numa mesa construída não vai à ponte.
    pub comandantes: Vec<String>,
}

/// O que o servidor pede à ponte: o `start` pronto e de quem é o humano.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PedidoForge {
    /// A semente do `start` do cliente, devolvida no `init` como no motor
    /// MTGPRO (no `start` da ponte ela vai como `long`, ver [`semente_java`]).
    pub seed: u64,
    pub start: StartPonte,
    /// Índice do assento humano, se há.
    pub humano: Option<usize>,
}

impl PedidoForge {
    /// Confere a forma da mesa ANTES de resolver baralho nenhum, com a
    /// mensagem pronta para a tela, e diz se a partida é de Commander.
    ///
    /// As mesmas regras do motor MTGPRO (`build_table`): Commander joga de 2 a
    /// 4 assentos, os outros formatos jogam duelo; no máximo 1 humano.
    /// Formato ausente é Casual, como lá.
    pub fn validar_mesa(seats: &[SeatRequest], tem_deck_a_e_b: bool, formato: Option<&str>) -> Result<bool, String> {
        let slug = formato.unwrap_or_else(|| mtg_cards::Format::Casual.slug());
        let Some(f) = mtg_cards::Format::from_slug(slug) else {
            return Err(format!("formato desconhecido: {slug}"));
        };
        let commander = f.requires_commander();
        if seats.is_empty() && !tem_deck_a_e_b {
            return Err("start precisa de seats[] ou de deckA e deckB".to_string());
        }
        // A forma antiga (`deckA`/`deckB`) é sempre um duelo.
        let quantos = if seats.is_empty() { ASSENTOS_DUELO } else { seats.len() };
        let maximo = if commander { sim::MAX_SEATS } else { ASSENTOS_DUELO };
        if !(sim::MIN_SEATS..=maximo).contains(&quantos) {
            return Err(if commander {
                format!("{f} aceita de {} a {maximo} jogadores, e vieram {quantos}", sim::MIN_SEATS)
            } else {
                format!("{f} é formato de duelo: pede {ASSENTOS_DUELO} jogadores, e vieram {quantos}")
            });
        }
        if seats.iter().filter(|s| s.human).count() > 1 {
            return Err("só um assento pode ser humano: a conexão é uma só e não haveria \
                        como saber de quem é a resposta que chega"
                .to_string());
        }
        Ok(commander)
    }

    /// Monta o `start` da ponte a partir dos assentos resolvidos.
    ///
    /// Com humano na mesa, a transmissão é DELE (`observer` = o assento),
    /// como em `build_table`: a perspectiva decide qual mão vem aberta no
    /// `view`, e o jogador precisa ver a própria. Sem humano vale a do frame.
    ///
    /// `commander`: a ponte monta `GameType.Commander` (vida 40, comandante na
    /// zona de comando); os comandantes vão por assento. Fora dele, nenhum
    /// comandante vai à ponte, mesmo que o assento traga um.
    pub fn montar(assentos: Vec<AssentoForge>, perspectiva: Perspective, seed: u64, commander: bool) -> PedidoForge {
        let humano = assentos.iter().position(|a| a.humano);
        let observer = match humano {
            Some(assento) => assento.to_string(),
            None => observador_da_perspectiva(perspectiva, assentos.len()),
        };
        let seats = assentos
            .into_iter()
            .map(|a| AssentoPonte {
                ai_profile: (!a.humano).then(|| PERFIL_IA.to_string()),
                name: a.nome,
                human: a.humano,
                cards: a.cartas,
                sideboard: Vec::new(),
                commanders: if commander { a.comandantes } else { Vec::new() },
            })
            .collect();
        let start = StartPonte {
            format: if commander { "commander" } else { "constructed" }.to_string(),
            seed: semente_java(seed),
            timeout_ms: u64::try_from(LIMITE_PADRAO.as_millis()).unwrap_or(u64::MAX),
            match_timeout_s: match (humano.is_some(), commander) {
                (true, true) => PRAZO_PARTIDA_HUMANO_COMMANDER_S,
                (true, false) => PRAZO_PARTIDA_HUMANO_S,
                (false, true) => PRAZO_PARTIDA_BOTS_COMMANDER_S,
                (false, false) => PRAZO_PARTIDA_BOTS_S,
            },
            observer: Some(observer),
            seats,
            ai_timeout_s: None,
        };
        PedidoForge { seed, start, humano }
    }
}

/// O `observer` da ponte para uma perspectiva sem humano. Assento que a mesa
/// não tem (3 e 4 num duelo) cai em espectador — o erro seguro, como
/// `Perspective::for_seat` fora da faixa: nunca mão aberta de quem não é o
/// observador.
fn observador_da_perspectiva(perspectiva: Perspective, assentos: usize) -> String {
    let assento = match perspectiva {
        Perspective::Player0 => 0,
        Perspective::Player1 => 1,
        Perspective::Player2 => 2,
        Perspective::Player3 => 3,
        Perspective::Omniscient => return "onisciente".to_string(),
        Perspective::Spectator => return "espectador".to_string(),
    };
    if assento < assentos {
        assento.to_string()
    } else {
        "espectador".to_string()
    }
}

/// A semente é `u64` no nosso protocolo e `long` (com sinal) na ponte.
/// Reinterpretar os bits mantém o que importa — mesma semente, mesma
/// partida, e sementes diferentes continuam diferentes — sem recusar a
/// metade de cima da faixa nem truncar nada.
fn semente_java(seed: u64) -> i64 {
    i64::from_ne_bytes(seed.to_ne_bytes())
}

/// Roda a partida com Java/jar/assets das variáveis de ambiente. Chamar de
/// `spawn_blocking`: bloqueia até o `done`, o erro ou o cliente sair.
///
/// `respostas` é a fila do assento humano (`None` sem humano na mesa).
pub fn run_partida_forge(pedido: PedidoForge, tx: Sender<ServerFrame>, respostas: Option<Receiver<Resposta>>) {
    match ConfigForge::do_ambiente() {
        Ok(cfg) => run_partida_com_config(&cfg, &pedido, &tx, respostas),
        Err(motivo) => avisar_erro(&tx, &ErroForge::Indisponivel(motivo)),
    }
}

/// Como [`run_partida_forge`], com a configuração dada (o teste de
/// integração resolve os caminhos a partir da raiz do repositório).
///
/// A JVM é a reserva que o lobby pôs para subir, se ela serve
/// ([`reserva::tomar_jvm`]); senão, uma nova.
pub fn run_partida_com_config(
    cfg: &ConfigForge,
    pedido: &PedidoForge,
    tx: &Sender<ServerFrame>,
    respostas: Option<Receiver<Resposta>>,
) {
    let resultado = reserva::tomar_jvm(cfg).and_then(|(jvm, em_curso)| {
        let fim = transmitir(jvm, pedido, tx, PRAZO_READY, respostas);
        // A partida deixa de contar só aqui, com a JVM dela já morta: daí em
        // diante o lobby pode repor a reserva sem disputar CPU com ninguém.
        drop(em_curso);
        fim
    });
    if let Err(erro) = resultado {
        avisar_erro(tx, &erro);
    }
}

/// O erro inteiro (caminhos, fim do stderr da JVM) vai para o log; para o
/// cliente vai só a frase curta de [`ErroForge::para_tela`].
fn avisar_erro(tx: &Sender<ServerFrame>, erro: &ErroForge) {
    warn!(%erro, "partida no motor do Forge terminou com erro");
    let _ = tx.blocking_send(ServerFrame::Error { message: erro.para_tela() });
}

/// Quanto silêncio da JVM é aceitável depois deste quadro.
///
/// Pergunta aberta: a ponte fica muda até a resposta ou até o prazo DELA
/// (contado uma vez, na abertura); depois disso ela mesma escolhe e fala. A
/// tolerância é esse prazo mais a folga normal. `rejected` e `notice` não
/// fecham a pergunta, então não mexem na tolerância; qualquer outro quadro
/// quer dizer que a partida andou.
fn silencio_tolerado(quadro: &QuadroPonte, atual: Duration) -> Duration {
    match quadro {
        QuadroPonte::Ask(p) => PRAZO_SILENCIO.saturating_add(Duration::from_millis(p.timeout_ms)),
        QuadroPonte::Rejected { .. } | QuadroPonte::Notice { .. } => atual,
        _ => PRAZO_SILENCIO,
    }
}

/// Thread do stdin: escreve na JVM cada resposta do humano no instante em
/// que ela sai da fila. Sem validar nada: quem sabe se o `seq` está aberto e
/// se o índice ou o par vale é a ponte (ela devolve `rejected` ou ignora o
/// seq velho).
///
/// Thread própria, e não a mesma que lê, porque a leitura espera linha com
/// prazo ([`TIQUE`]) e a JVM fica muda enquanto o humano pensa: na mesma
/// thread, toda resposta esperava o tique acabar — medido em 12/10/2026, 52 a
/// 66 ms entre a pergunta e a resposta chegar à JVM com o cliente
/// respondendo na hora.
///
/// Sai quando `parar` acende, a fila fecha (o socket foi embora) ou a escrita
/// falha (a JVM saiu; o motivo de verdade aparece na leitura). Soltar `stdin`
/// na saída é o EOF que encerra a ponte.
fn escrever_respostas(mut stdin: impl Write, respostas: Receiver<Resposta>, parar: &AtomicBool) {
    while !parar.load(Ordering::Relaxed) {
        let resposta = match respostas.recv_timeout(TIQUE_ESCRITOR) {
            Ok(resposta) => resposta,
            Err(RecvTimeoutError::Timeout) => continue,
            Err(RecvTimeoutError::Disconnected) => return,
        };
        let linha = match ComandoPonte::from(resposta).linha() {
            Ok(linha) => linha,
            Err(err) => {
                warn!(%err, "resposta do humano não serializou; descartada");
                continue;
            }
        };
        debug!(linha, "resposta do humano para a ponte");
        if let Err(err) = escrever_linha(&mut stdin, &linha) {
            warn!(%err, "não consegui escrever no stdin da JVM do Forge");
            return;
        }
    }
}

/// Como o laço de quadros terminou.
#[derive(Debug, PartialEq, Eq)]
enum Saida {
    /// `done` ou `error` da ponte: a JVM está sã e sai sozinha no EOF.
    Terminou,
    /// O cliente fechou o socket.
    ClienteSaiu,
}

/// Manda o `start` a uma JVM já iniciada e repassa os quadros até o `done`.
///
/// `Ok(())` também quando o cliente vai embora no meio: não é erro de
/// ninguém, e o `Drop` de `jvm` mata o Java na saída desta função.
pub(crate) fn transmitir(
    mut jvm: ProcessoForge,
    pedido: &PedidoForge,
    tx: &Sender<ServerFrame>,
    prazo_ready: Duration,
    respostas: Option<Receiver<Resposta>>,
) -> Result<(), ErroForge> {
    let inicio = Instant::now();
    let Some(info) = jvm.esperar_ready(prazo_ready, || tx.is_closed())? else {
        return Ok(()); // cliente foi embora durante a subida; o `Drop` mata a JVM
    };
    info!(
        cartas = info.cards,
        init_ms = info.init_ms,
        ate_ready_ms = u64::try_from(inicio.elapsed().as_millis()).unwrap_or(u64::MAX),
        forge_commit = info.forge_commit.as_deref().unwrap_or("?"),
        ponte = info.ponte.as_deref().unwrap_or("?"),
        "motor do Forge pronto"
    );

    let start = ComandoPonte::Start(pedido.start.clone()).linha().map_err(|err| ErroForge::Escrita(err.to_string()))?;
    let enviado_em = Instant::now();
    // Falha aqui é a JVM ter morrido logo depois do `ready`: a leitura abaixo
    // vê o fim do stdout e devolve `Caiu` com o stderr, que diz o porquê.
    let stdin_vivo = match jvm.escrever(&start) {
        Ok(()) => true,
        Err(err) => {
            warn!(%err, "não consegui mandar o start à JVM do Forge");
            false
        }
    };

    let parar = AtomicBool::new(false);
    let saida = std::thread::scope(|escopo| {
        // Com humano, o stdin passa para a thread que escreve as respostas;
        // sem humano, fica no processo e `encerrar` o fecha no fim.
        if let (Some(fila), true) = (respostas, stdin_vivo) {
            if let Some(stdin) = jvm.tomar_stdin() {
                let parar = &parar;
                std::thread::Builder::new()
                    .name("forge-stdin".into())
                    .spawn_scoped(escopo, move || escrever_respostas(stdin, fila, parar))
                    .map_err(|err| ErroForge::Escrita(format!("thread do stdin: {err}")))?;
            }
        }
        let saida = repassar_quadros(&mut jvm, pedido.seed, tx, inicio, enviado_em);
        parar.store(true, Ordering::Relaxed);
        // Fora do fim limpo, a JVM morre AQUI, antes do escopo esperar o
        // escritor: uma JVM travada que parou de ler o stdin seguraria o
        // escritor num `write` para sempre, e o escopo junto.
        if !matches!(saida, Ok(Saida::Terminou)) {
            jvm.encerrar(Duration::ZERO);
        }
        saida
    })?;
    if saida == Saida::Terminou {
        // O escritor já saiu e soltou o stdin (EOF); com humano ou sem, a
        // ponte sai sozinha dentro da carência.
        jvm.encerrar(CARENCIA_FIM);
    }
    Ok(())
}

/// Repassa os quadros da JVM ao cliente até o `done`, o erro ou o cliente sair.
fn repassar_quadros(
    jvm: &mut ProcessoForge,
    seed: u64,
    tx: &Sender<ServerFrame>,
    inicio: Instant,
    enviado_em: Instant,
) -> Result<Saida, ErroForge> {
    let mut ultima_linha = Instant::now();
    let mut tolerancia = PRAZO_SILENCIO;
    let mut perguntou = false;
    loop {
        let quadro = match jvm.ler(TIQUE)? {
            Leitura::Quadro(quadro) => *quadro,
            Leitura::Nada => {
                if tx.is_closed() {
                    return Ok(Saida::ClienteSaiu);
                }
                if ultima_linha.elapsed() >= tolerancia {
                    return Err(ErroForge::Silencio { segundos: tolerancia.as_secs() });
                }
                continue;
            }
            Leitura::Fim => return Err(ErroForge::Caiu { cauda: jvm.cauda_formatada() }),
        };
        ultima_linha = Instant::now();
        tolerancia = silencio_tolerado(&quadro, tolerancia);

        let terminou = matches!(quadro, QuadroPonte::Done(_) | QuadroPonte::Error { .. });
        match quadro {
            // Baralho com carta que o Forge não tem: a JVM continua lendo,
            // mas esta conexão não tem mais o que pedir a ela. O erro leva a
            // lista à tela; o `Drop` mata a JVM.
            QuadroPonte::Error { unknown_cards: Some(cartas), .. } if !cartas.is_empty() => {
                return Err(ErroForge::CartasDesconhecidas { cartas });
            }
            QuadroPonte::Done(ref fim) => info!(
                status = fim.status.as_deref().unwrap_or("?"),
                vencedor = fim.winner.as_deref().unwrap_or("-"),
                turnos = fim.turns,
                partida_ms = fim.duration_ms,
                total_ms = u64::try_from(inicio.elapsed().as_millis()).unwrap_or(u64::MAX),
                "partida no motor do Forge terminou"
            ),
            QuadroPonte::Error { ref message, .. } => warn!(message, "a ponte do Forge mandou error no meio da partida"),
            QuadroPonte::Ready(_) => warn!("ready repetido no meio da partida; ignorado"),
            QuadroPonte::Ask(ref p) => {
                if !perguntou {
                    perguntou = true;
                    info!(
                        ms = u64::try_from(enviado_em.elapsed().as_millis()).unwrap_or(u64::MAX),
                        "primeira pergunta do Forge ao humano"
                    );
                }
                debug!(seq = p.seq, kind = p.kind.as_deref().unwrap_or("?"), opcoes = p.options.len(), "pergunta ao humano");
            }
            QuadroPonte::Rejected { seq, ref message } => debug!(seq, message, "a ponte recusou a resposta"),
            QuadroPonte::Init { .. } | QuadroPonte::Events { .. } | QuadroPonte::Notice { .. } => {}
        }
        if let Some(frame) = quadro.para_frame(seed) {
            if tx.blocking_send(frame).is_err() {
                return Ok(Saida::ClienteSaiu);
            }
        }
        if terminou {
            return Ok(Saida::Terminou);
        }
    }
}

/// O estado do motor: confere só que Java, jar e clone existem, sem subir
/// JVM. O commit é o do clone do Forge.
pub fn estado_do_motor() -> EngineStatus {
    estado_de(ConfigForge::do_ambiente())
}

/// O estado do motor para `GET /api/engines`, que o lobby do Duelo chama ao
/// abrir: com o Forge disponível, põe também a JVM reserva para subir
/// ([`reserva::repor_reserva`]), e o clique em Iniciar não espera a JVM nascer.
pub fn estado_do_motor_e_reserva() -> EngineStatus {
    let cfg = ConfigForge::do_ambiente();
    if let Ok(cfg) = &cfg {
        reserva::repor_reserva(cfg);
    }
    estado_de(cfg)
}

fn estado_de(cfg: Result<ConfigForge, String>) -> EngineStatus {
    match cfg {
        Ok(cfg) => EngineStatus { ok: true, motivo: None, forge_commit: commit_do_clone(&cfg.assets) },
        Err(motivo) => EngineStatus { ok: false, motivo: Some(motivo), forge_commit: None },
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]
    use super::*;
    use mtg_core::ids::PlayerId;
    use mtg_core::state::GameOutcome;
    use std::path::PathBuf;
    use std::process::Command;
    use tokio::sync::mpsc;

    fn assento(human: bool) -> SeatRequest {
        SeatRequest { deck: Some("x".to_string()), deck_list: None, bot: None, commander: None, deck_name: None, human }
    }

    fn linha(nome: &str, n: u32) -> LinhaPonte {
        LinhaPonte { name: nome.to_string(), count: n }
    }

    fn mesa(n: usize, humano: Option<usize>) -> Vec<AssentoForge> {
        (0..n)
            .map(|i| AssentoForge {
                nome: format!("Assento {i}"),
                humano: humano == Some(i),
                cartas: vec![linha("Mountain", 24), linha("Shock", 36)],
                comandantes: vec![format!("Comandante {i}")],
            })
            .collect()
    }

    fn duelo(humano: Option<usize>) -> Vec<AssentoForge> {
        mesa(2, humano)
    }

    #[test]
    fn validar_mesa_libera_humano_commander_de_quatro_e_recusa_o_resto() {
        assert_eq!(PedidoForge::validar_mesa(&[assento(true), assento(false)], false, Some("casual")), Ok(false));
        assert_eq!(PedidoForge::validar_mesa(&[assento(false), assento(false)], false, None), Ok(false));
        assert_eq!(PedidoForge::validar_mesa(&[], true, None), Ok(false), "forma antiga deckA/deckB");
        for n in 2..=4 {
            let mut seats: Vec<SeatRequest> = (0..n).map(|_| assento(false)).collect();
            seats[n - 1].human = true;
            assert_eq!(PedidoForge::validar_mesa(&seats, false, Some("commander")), Ok(true), "commander de {n}");
        }

        let tres = PedidoForge::validar_mesa(&[assento(false), assento(false), assento(false)], false, None);
        assert!(tres.unwrap_err().contains("é formato de duelo: pede 2 jogadores, e vieram 3"));
        let cinco: Vec<SeatRequest> = (0..5).map(|_| assento(false)).collect();
        let cinco = PedidoForge::validar_mesa(&cinco, false, Some("commander"));
        assert!(cinco.unwrap_err().contains("aceita de 2 a 4 jogadores, e vieram 5"));
        let um = PedidoForge::validar_mesa(&[assento(true)], false, Some("commander"));
        assert!(um.unwrap_err().contains("vieram 1"));
        let nada = PedidoForge::validar_mesa(&[], false, None);
        assert!(nada.unwrap_err().contains("deckA e deckB"));
        let dois_humanos = PedidoForge::validar_mesa(&[assento(true), assento(false), assento(true)], false, Some("commander"));
        assert!(dois_humanos.unwrap_err().contains("só um assento"));
        let inventado = PedidoForge::validar_mesa(&[assento(true), assento(false)], false, Some("vintage-x"));
        assert!(inventado.unwrap_err().contains("formato desconhecido"));
    }

    /// Commander: `format` e comandantes vão à ponte, com o prazo maior da
    /// mesa de quatro. Fora dele, nenhum comandante vai, mesmo que o assento
    /// traga um.
    #[test]
    fn montar_commander_leva_comandantes_e_prazo_de_mesa() {
        let p = PedidoForge::montar(mesa(4, Some(2)), Perspective::Spectator, 3, true);
        assert_eq!(p.start.format, "commander");
        assert_eq!(p.start.observer.as_deref(), Some("2"));
        assert_eq!(p.start.match_timeout_s, PRAZO_PARTIDA_HUMANO_COMMANDER_S);
        let cmds: Vec<&[String]> = p.start.seats.iter().map(|s| s.commanders.as_slice()).collect();
        assert_eq!(cmds, vec![&["Comandante 0".to_string()][..], &["Comandante 1".to_string()][..],
            &["Comandante 2".to_string()][..], &["Comandante 3".to_string()][..]]);
        let bots = PedidoForge::montar(mesa(4, None), Perspective::Player3, 3, true);
        assert_eq!(bots.start.match_timeout_s, PRAZO_PARTIDA_BOTS_COMMANDER_S);
        assert_eq!(bots.start.observer.as_deref(), Some("3"), "assento 4 existe numa mesa de 4");

        let construido = PedidoForge::montar(duelo(Some(0)), Perspective::Player0, 3, false);
        assert_eq!(construido.start.format, "constructed");
        assert!(construido.start.seats.iter().all(|s| s.commanders.is_empty()));
    }

    #[test]
    fn montar_com_humano_observa_o_humano_e_da_perfil_so_ao_bot() {
        let p = PedidoForge::montar(duelo(Some(1)), Perspective::Player0, 9, false);
        assert_eq!(p.humano, Some(1));
        assert_eq!(p.start.observer.as_deref(), Some("1"), "o humano vê a própria mão, não a do frame");
        assert_eq!(p.start.match_timeout_s, PRAZO_PARTIDA_HUMANO_S);
        assert_eq!(p.start.timeout_ms, 600_000);
        assert_eq!(p.start.ai_timeout_s, None, "contra o humano a IA fica nos 5 s do Forge");
        assert_eq!(p.start.format, "constructed");
        assert!(p.start.seats[1].human && p.start.seats[1].ai_profile.is_none());
        assert_eq!(p.start.seats[0].ai_profile.as_deref(), Some("Default"));
        assert_eq!(p.start.seats[0].cards, vec![linha("Mountain", 24), linha("Shock", 36)]);
    }

    #[test]
    fn montar_sem_humano_usa_a_perspectiva_do_frame() {
        let p = PedidoForge::montar(duelo(None), Perspective::Spectator, 2, false);
        assert_eq!(p.humano, None);
        assert_eq!(p.start.observer.as_deref(), Some("espectador"));
        assert_eq!(p.start.match_timeout_s, PRAZO_PARTIDA_BOTS_S);
        // Assento que a mesa não tem cai em espectador; o que ela tem, abre.
        assert_eq!(observador_da_perspectiva(Perspective::Player3, 2), "espectador");
        assert_eq!(observador_da_perspectiva(Perspective::Player2, 2), "espectador");
        assert_eq!(observador_da_perspectiva(Perspective::Player2, 3), "2");
        assert_eq!(observador_da_perspectiva(Perspective::Player3, 4), "3");
        assert_eq!(observador_da_perspectiva(Perspective::Omniscient, 2), "onisciente");
        assert_eq!(observador_da_perspectiva(Perspective::Player1, 2), "1");
        assert_eq!(observador_da_perspectiva(Perspective::Player0, 0), "espectador", "borda: mesa vazia");
    }

    #[test]
    fn semente_vira_long_sem_perder_a_faixa() {
        assert_eq!(semente_java(0), 0);
        assert_eq!(semente_java(42), 42);
        assert_eq!(semente_java(u64::MAX), -1);
        assert_eq!(semente_java(1 << 63), i64::MIN);
        let p = PedidoForge::montar(duelo(None), Perspective::Player0, u64::MAX, false);
        assert_eq!((p.seed, p.start.seed), (u64::MAX, -1), "o init devolve o u64; a ponte recebe o long");
    }

    #[test]
    fn tolerancia_de_silencio_cresce_so_com_pergunta_aberta() {
        let ask = QuadroPonte::ler(include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../tools/forge-ponte/src/test/resources/contrato/quadro-ask-prioridade.json"
        )))
        .unwrap();
        let aberta = silencio_tolerado(&ask, PRAZO_SILENCIO);
        assert_eq!(aberta, PRAZO_SILENCIO + Duration::from_secs(600));
        let notice = QuadroPonte::Notice { player: 0, message: "x".to_string(), cards: Vec::new() };
        assert_eq!(silencio_tolerado(&notice, aberta), aberta, "notice não fecha a pergunta");
        let rejected = QuadroPonte::Rejected { seq: 1, message: "x".to_string() };
        assert_eq!(silencio_tolerado(&rejected, aberta), aberta, "rejected mantém a pergunta aberta");
        let fim = QuadroPonte::ler(r#"{"type":"done","outcome":"Draw","turns":0,"durationMs":0}"#).unwrap();
        assert_eq!(silencio_tolerado(&fim, aberta), PRAZO_SILENCIO);
        // Borda: prazo absurdo vindo da JVM não estoura a soma.
        let gigante = QuadroPonte::ler(
            r#"{"type":"ask","seq":1,"player":0,"prompt":"p","options":[],"timeoutMs":18446744073709551615}"#,
        )
        .unwrap();
        assert!(silencio_tolerado(&gigante, PRAZO_SILENCIO) >= PRAZO_SILENCIO);
    }

    /// O escritor põe uma linha por resposta, na ordem, e sai quando a fila
    /// fecha — o socket que foi embora não deixa thread pendurada.
    #[test]
    fn escritor_escreve_uma_linha_por_resposta_e_sai_com_a_fila() {
        let (tx, rx) = std::sync::mpsc::sync_channel(8);
        tx.send(Resposta::Escolha { seq: 3, index: 0 }).unwrap();
        tx.send(Resposta::ArmarParada { passo: mtg_core::event::Step::Upkeep, armar: false }).unwrap();
        tx.send(Resposta::Conceder).unwrap();
        drop(tx);
        let mut saida: Vec<u8> = Vec::new();
        escrever_respostas(&mut saida, rx, &AtomicBool::new(false));
        assert_eq!(
            String::from_utf8(saida).unwrap(),
            "{\"type\":\"answer\",\"seq\":3,\"index\":0}\n\
             {\"type\":\"armStop\",\"step\":\"Upkeep\",\"armed\":false}\n\
             {\"type\":\"concede\"}\n"
        );
    }

    /// Com a fila ainda aberta (o cliente segue conectado depois do `done`),
    /// o escritor sai pelo `parar` dentro de um tique, sem resposta nenhuma.
    #[test]
    fn escritor_sai_pelo_parar_com_a_fila_aberta() {
        let (_tx, rx) = std::sync::mpsc::sync_channel::<Resposta>(1);
        let parar = AtomicBool::new(false);
        let t0 = Instant::now();
        std::thread::scope(|s| {
            s.spawn(|| escrever_respostas(std::io::sink(), rx, &parar));
            std::thread::sleep(Duration::from_millis(50));
            parar.store(true, Ordering::Relaxed);
        });
        assert!(t0.elapsed() < TIQUE_ESCRITOR * 5, "o escritor demorou {:?} para sair", t0.elapsed());
    }

    // -----------------------------------------------------------------
    // `transmitir` contra um processo que só imprime: o caminho inteiro
    // (pipe, thread, canal, conversão, encerramento) sem precisar de Java.
    // -----------------------------------------------------------------

    struct Arquivo(PathBuf);
    impl Drop for Arquivo {
        fn drop(&mut self) {
            let _ = std::fs::remove_file(&self.0);
        }
    }

    fn arquivo_com_extensao(nome: &str, extensao: &str, conteudo: &str) -> Arquivo {
        let caminho =
            std::env::temp_dir().join(format!("mtgpro-forge-mesa-{nome}-{}.{extensao}", std::process::id()));
        std::fs::write(&caminho, conteudo).unwrap();
        Arquivo(caminho)
    }

    fn arquivo(nome: &str, conteudo: &str) -> Arquivo {
        arquivo_com_extensao(nome, "jsonl", conteudo)
    }

    /// Um processo que imprime o arquivo no stdout e sai.
    fn imprime(arq: &Arquivo) -> ProcessoForge {
        #[cfg(windows)]
        let cmd = {
            let mut c = Command::new("cmd");
            c.arg("/C").arg("type").arg(&arq.0);
            c
        };
        #[cfg(not(windows))]
        let cmd = {
            let mut c = Command::new("cat");
            c.arg(&arq.0);
            c
        };
        ProcessoForge::de_comando(cmd).unwrap()
    }

    /// Um processo que não imprime nada por alguns segundos.
    fn mudo() -> ProcessoForge {
        #[cfg(windows)]
        let cmd = {
            let mut c = Command::new("powershell");
            c.args(["-NoProfile", "-NonInteractive", "-Command", "Start-Sleep -Seconds 20"]);
            c
        };
        #[cfg(not(windows))]
        let cmd = {
            let mut c = Command::new("sleep");
            c.arg("20");
            c
        };
        ProcessoForge::de_comando(cmd).unwrap()
    }

    fn pedido_de_teste(seed: u64) -> PedidoForge {
        PedidoForge::montar(duelo(Some(0)), Perspective::Player0, seed, false)
    }

    fn rodar(jvm: ProcessoForge, seed: u64, prazo: Duration) -> (Result<(), ErroForge>, Vec<ServerFrame>) {
        let (tx, mut rx) = mpsc::channel(256);
        let resultado = transmitir(jvm, &pedido_de_teste(seed), &tx, prazo, None);
        drop(tx);
        let mut frames = Vec::new();
        while let Ok(f) = rx.try_recv() {
            frames.push(f);
        }
        (resultado, frames)
    }

    const PARTIDA_REAL: &str = include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../tools/forge-ponte/src/test/resources/contrato/autoteste-seed1-espectador.jsonl"
    ));
    const READY: &str = r#"{"type":"ready","cards":33563,"initMs":5000}"#;

    #[test]
    fn partida_real_vira_init_events_e_done_pelo_pipe() {
        let arq = arquivo("real", PARTIDA_REAL);
        let (resultado, frames) = rodar(imprime(&arq), 77, Duration::from_secs(20));
        resultado.unwrap();
        assert!(
            matches!(frames.first(), Some(ServerFrame::Init { seed: 77, players, .. }) if players.len() == 2),
            "1º frame tem de ser o init com a semente do start"
        );
        let eventos = frames.iter().filter(|f| matches!(f, ServerFrame::Events { .. })).count();
        assert_eq!(eventos, 8, "os 8 events da fixture");
        assert!(
            matches!(frames.last(), Some(ServerFrame::Done { outcome: GameOutcome::Winner(PlayerId(1)), turns: 32, .. })),
            "último frame tem de ser o done com o vencedor"
        );
        assert_eq!(frames.len(), 10, "ready não vai ao cliente");
    }

    /// As perguntas reais de uma partida humana passam inteiras, em ordem,
    /// como `Choice` — e `rejected`/`notice` no meio delas também.
    #[test]
    fn perguntas_reais_viram_choice_pelo_pipe() {
        // A fixture fecha com o `done` da partida; aqui ficam só as perguntas,
        // e o `done` vem depois do `rejected`/`notice` montados abaixo.
        let asks: String = include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../tools/forge-ponte/src/test/resources/contrato/roteiro-humano-asks.jsonl"
        ))
        .split('\n')
        .filter(|l| l.contains(r#""type":"ask""#))
        .collect::<Vec<_>>()
        .join("\n");
        assert!(asks.len() > 1000, "fixture de perguntas vazia");
        let rejected = r#"{"type":"rejected","seq":40,"message":"não pode"}"#;
        let notice = r#"{"type":"notice","player":0,"message":"aviso"}"#;
        let done = r#"{"type":"done","outcome":{"Winner":1},"turns":19,"durationMs":3600}"#;
        let arq = arquivo("asks", &format!("{READY}\n{asks}\n{rejected}\n{notice}\n{done}\n"));
        let (resultado, frames) = rodar(imprime(&arq), 11, Duration::from_secs(20));
        resultado.unwrap();
        let escolhas = frames.iter().filter(|f| matches!(f, ServerFrame::Choice { .. })).count();
        assert_eq!(escolhas, asks.split('\n').filter(|l| !l.trim().is_empty()).count());
        assert!(frames.iter().any(|f| matches!(f, ServerFrame::Rejected { seq: 40, .. })));
        assert!(frames.iter().any(|f| matches!(f, ServerFrame::Notice { player: 0, .. })));
        assert!(matches!(frames.last(), Some(ServerFrame::Done { .. })));
    }

    /// Carta que o Forge não conhece: o erro chega com a lista, não com a
    /// frase genérica de "recusou".
    #[test]
    fn cartas_desconhecidas_viram_erro_com_a_lista() {
        let erro = include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../tools/forge-ponte/src/test/resources/contrato/quadro-error-cartas.json"
        ))
        .replace(['\r', '\n'], "");
        let arq = arquivo("cartas", &format!("{READY}\n{erro}\n"));
        let (resultado, frames) = rodar(imprime(&arq), 1, Duration::from_secs(20));
        let erro = resultado.unwrap_err();
        let ErroForge::CartasDesconhecidas { ref cartas } = erro else { panic!("esperava CartasDesconhecidas: {erro}") };
        assert_eq!(cartas, &["Cartao Que Nao Existe", "Raio Falso"]);
        assert!(erro.para_tela().contains("Cartao Que Nao Existe, Raio Falso"), "{}", erro.para_tela());
        assert!(frames.is_empty(), "o frame de erro sai por avisar_erro, uma vez só");
    }

    #[test]
    fn linha_quebrada_no_meio_vira_erro_de_contrato() {
        let arq = arquivo("quebrada", &format!("{READY}\nException in thread \"jogo\" java.lang.NullPointerException\n"));
        let (resultado, _) = rodar(imprime(&arq), 1, Duration::from_secs(20));
        let erro = resultado.unwrap_err();
        assert!(matches!(erro, ErroForge::FioQuebrado { .. }), "{erro}");
        assert!(erro.to_string().contains("Exception in thread"), "{erro}");
    }

    #[test]
    fn jvm_que_sai_sem_done_vira_queda() {
        let arq = arquivo("sem-done", &format!("{READY}\n"));
        let (resultado, frames) = rodar(imprime(&arq), 1, Duration::from_secs(20));
        assert!(matches!(resultado, Err(ErroForge::Caiu { .. })), "{resultado:?}");
        assert!(frames.is_empty());
    }

    #[test]
    fn error_antes_do_ready_e_recusa_com_a_mensagem_da_ponte() {
        let arq = arquivo("recusa", "{\"type\":\"error\",\"message\":\"falta --assets\"}\r\n");
        let (resultado, _) = rodar(imprime(&arq), 1, Duration::from_secs(20));
        let erro = resultado.unwrap_err();
        assert!(matches!(erro, ErroForge::Recusou { .. }) && erro.to_string().contains("falta --assets"), "{erro}");
    }

    #[test]
    fn primeira_linha_que_nao_e_ready_e_erro() {
        let arq = arquivo("sem-ready", "{\"type\":\"done\",\"outcome\":\"Draw\",\"turns\":0,\"durationMs\":0}\n");
        let (resultado, _) = rodar(imprime(&arq), 1, Duration::from_secs(20));
        assert!(matches!(resultado, Err(ErroForge::FioQuebrado { .. })), "{resultado:?}");
    }

    /// O prazo do `ready` mata o processo: sem isso a JVM travada ficaria
    /// viva depois do erro. O tempo prova as duas coisas — a espera respeita
    /// o prazo, e o `kill` não espera os 20 s do processo mudo.
    #[test]
    fn sem_ready_no_prazo_mata_o_processo() {
        let t0 = Instant::now();
        let (resultado, _) = rodar(mudo(), 1, Duration::from_millis(700));
        let gasto = t0.elapsed();
        assert!(matches!(resultado, Err(ErroForge::SemReady { .. })), "{resultado:?}");
        assert!(gasto < Duration::from_secs(10), "levou {gasto:?}: o processo não foi morto");
    }

    /// Achado R4: cliente que sai ANTES do `ready` deixava a JVM viva até o
    /// prazo do `ready` (60 s na vida real). Agora a espera confere o cliente
    /// a cada tique, e a saída não é erro de ninguém.
    #[test]
    fn cliente_que_sai_antes_do_ready_nao_espera_o_prazo() {
        let (tx, rx) = mpsc::channel(1);
        drop(rx);
        let t0 = Instant::now();
        let resultado = transmitir(mudo(), &pedido_de_teste(1), &tx, Duration::from_secs(20), None);
        let gasto = t0.elapsed();
        assert!(resultado.is_ok(), "cliente que sai não é erro: {resultado:?}");
        assert!(gasto < Duration::from_secs(5), "esperou o prazo do ready inteiro: {gasto:?}");
    }

    /// Achado R4: o `ErroForge` ia inteiro para a tela — caminhos absolutos e
    /// o fim do stderr da JVM. O cliente recebe a frase curta; o detalhe fica
    /// no log do servidor.
    #[test]
    fn erro_que_vai_ao_cliente_e_curto() {
        let (tx, mut rx) = mpsc::channel(4);
        let erro = ErroForge::Caiu {
            cauda: "\nÚltimas linhas do Forge:\nat C:\\Users\\fulano\\forge\\Main.java".to_string(),
        };
        avisar_erro(&tx, &erro);
        let Ok(ServerFrame::Error { message }) = rx.try_recv() else { panic!("esperava Error") };
        assert!(!message.contains("C:\\") && !message.contains("Últimas linhas"), "{message}");
        assert!(message.contains("Forge"), "a frase ainda diz qual motor: {message}");
    }

    /// Cliente que fecha a aba no meio: `transmitir` sai sem erro na
    /// primeira tentativa de envio, e o `Drop` mata o processo.
    #[test]
    fn cliente_que_sai_encerra_sem_erro() {
        let arq = arquivo("cliente-sai", PARTIDA_REAL);
        let (tx, rx) = mpsc::channel(1);
        drop(rx);
        let resultado = transmitir(imprime(&arq), &pedido_de_teste(1), &tx, Duration::from_secs(20), None);
        assert!(resultado.is_ok(), "{resultado:?}");
    }

    /// Ida e volta pelo stdin, sem Java: uma "ponte" de mentira em PowerShell
    /// que lê o `start`, pergunta, lê a resposta e devolve cada linha lida
    /// dentro de um `notice`. Prova que o `start` sai inteiro e numa linha só,
    /// e que a resposta do humano chega à JVM como `answer` com o seq certo.
    #[cfg(windows)]
    #[test]
    fn start_e_resposta_chegam_ao_stdin_da_ponte() {
        const PONTE_FALSA: &str = r#"
$o = [Console]::Out
$o.WriteLine('{"type":"ready","cards":1,"initMs":1}'); $o.Flush()
$start = [Console]::In.ReadLine()
$o.WriteLine((ConvertTo-Json -Compress @{type='notice'; player=0; message=$start})); $o.Flush()
$o.WriteLine('{"type":"ask","seq":7,"player":0,"prompt":"Sua vez de agir","kind":"priority","options":[{"index":0,"label":"Passar","objects":[],"players":[]},{"index":1,"label":"Jogar Mountain","objects":[48],"players":[]}],"timeoutMs":600000,"defaultIndex":0}'); $o.Flush()
$resposta = [Console]::In.ReadLine()
$o.WriteLine((ConvertTo-Json -Compress @{type='notice'; player=0; message=$resposta})); $o.Flush()
$concede = [Console]::In.ReadLine()
$o.WriteLine((ConvertTo-Json -Compress @{type='notice'; player=0; message=$concede})); $o.Flush()
$o.WriteLine('{"type":"done","outcome":{"Winner":1},"turns":1,"durationMs":5}'); $o.Flush()
"#;
        let script = arquivo_com_extensao("ponte-falsa", "ps1", PONTE_FALSA);
        let mut cmd = Command::new("powershell");
        cmd.args(["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-File"]).arg(&script.0);
        let jvm = ProcessoForge::de_comando(cmd).unwrap();

        let pedido = pedido_de_teste(5);
        let esperado = pedido.start.clone();
        let (tx, mut rx) = mpsc::channel(64);
        let (resp_tx, resp_rx) = std::sync::mpsc::sync_channel::<Resposta>(8);
        let partida = std::thread::spawn(move || {
            transmitir(jvm, &pedido, &tx, Duration::from_secs(30), Some(resp_rx))
        });

        let mut frames = Vec::new();
        while let Some(frame) = rx.blocking_recv() {
            if let ServerFrame::Choice { seq, .. } = &frame {
                // A resposta e o concede, na ordem em que o cliente mandaria.
                resp_tx.send(Resposta::Escolha { seq: *seq, index: 1 }).unwrap();
                resp_tx.send(Resposta::Conceder).unwrap();
            }
            frames.push(frame);
        }
        partida.join().unwrap().unwrap();

        let avisos: Vec<&String> = frames
            .iter()
            .filter_map(|f| match f {
                ServerFrame::Notice { message, .. } => Some(message),
                _ => None,
            })
            .collect();
        assert_eq!(avisos.len(), 3, "start, resposta e concede ecoados: {frames:?}");
        let start: serde_json::Value = serde_json::from_str(avisos[0]).unwrap();
        assert_eq!(start["type"], "start");
        let start: StartPonte = serde_json::from_value(start).unwrap();
        assert_eq!(start, esperado, "o start chega inteiro à ponte");
        assert_eq!(avisos[1], r#"{"type":"answer","seq":7,"index":1}"#);
        assert_eq!(avisos[2], r#"{"type":"concede"}"#);
        assert!(matches!(frames.iter().find(|f| matches!(f, ServerFrame::Choice { .. })),
            Some(ServerFrame::Choice { seq: 7, player: 0, options, timeout_ms: 600_000, .. }) if options.len() == 2));
        assert!(matches!(frames.last(), Some(ServerFrame::Done { turns: 1, .. })));
    }
}
