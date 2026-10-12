//! Uma partida no motor do Forge, do `start` do cliente ao `done`.
//!
//! Fase 1 do plano (`data/ponte-forge/plano-motor-forge.md`, seção 9): só
//! IA x IA. A ponte ainda não aceita `start` pelo stdin, então a JVM sobe com
//! `--selftest`, que joga uma partida entre DOIS baralhos fixos da própria
//! ponte (`AutoTeste.java`: "Vermelho Ágil" x "Verde Robusto"). O baralho, o
//! formato e o bot que o cliente pediu não chegam ao Forge nesta fase — só a
//! semente e a perspectiva de quem assiste.
//!
//! Os quadros da ponte viram os mesmos `ServerFrame` do motor MTGPRO e saem
//! pelo mesmo canal, então `playback_loop` (`routes.rs`), o ritmo e a pausa
//! valem do mesmo jeito.
use std::time::{Duration, Instant};

use tokio::sync::mpsc::Sender;
use tracing::{info, warn};

use super::fio::QuadroPonte;
use super::processo::{
    commit_do_clone, ConfigForge, ErroForge, Leitura, ProcessoForge, PRAZO_READY,
};
use crate::protocol::{EngineStatus, Perspective, SeatRequest, ServerFrame};

/// Teto da partida inteira, passado à ponte (`--prazo`). Estourou: a ponte
/// declara empate e emite `done` com `status: "prazo"`. É o padrão dela.
const PRAZO_PARTIDA_S: u32 = 600;

/// Quanto tempo sem linha nenhuma o servidor tolera antes de desistir da
/// JVM. A IA do Forge pensa no máximo `MATCH_AI_TIMEOUT` (5 s) por decisão
/// e a ponte emite um quadro a cada troca de prioridade; dois minutos mudo é
/// JVM travada, não partida lenta.
const PRAZO_SILENCIO: Duration = Duration::from_secs(120);

/// De quanto em quanto tempo a espera por linha acorda para ver se o
/// cliente ainda está lá.
const TIQUE: Duration = Duration::from_millis(500);

/// Depois do `done`, quanto a JVM tem para sair sozinha antes de ser morta.
const CARENCIA_FIM: Duration = Duration::from_secs(5);

/// O que o servidor pede à ponte nesta fase.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PedidoForge {
    /// A semente do `start`, devolvida no `init` como no motor MTGPRO.
    pub seed: u64,
    /// `--observador` da ponte: `espectador`, `onisciente` ou `0`/`1`.
    pub observador: String,
}

impl PedidoForge {
    /// Partida entre bots vista de `perspectiva`.
    ///
    /// O selftest é sempre duelo, então assento 3 e 4 caem em espectador — o
    /// erro seguro, como `Perspective::for_seat` fora da faixa: nunca mão
    /// aberta de quem não é o observador.
    pub fn ia_x_ia(seed: u64, perspectiva: Perspective) -> PedidoForge {
        let observador = match perspectiva {
            Perspective::Player0 => "0",
            Perspective::Player1 => "1",
            Perspective::Omniscient => "onisciente",
            Perspective::Player2 | Perspective::Player3 | Perspective::Spectator => "espectador",
        };
        PedidoForge { seed, observador: observador.to_string() }
    }

    /// Valida a forma de um `start` com `engine: "forge"`.
    ///
    /// Recusa o que esta fase não faz, com a mensagem pronta para a tela:
    /// humano na mesa (Fase 2) e mesa de mais de dois (Fase 4). Baralho,
    /// formato e bot passam sem validação de legalidade de propósito — a
    /// ponte ainda joga com os baralhos dela, e recusar um baralho que não
    /// vai ser usado seria recusar à toa.
    pub fn do_start(
        seats: &[SeatRequest],
        tem_deck_a_e_b: bool,
        perspectiva: Perspective,
        seed: u64,
    ) -> Result<PedidoForge, String> {
        if seats.iter().any(|s| s.human) {
            return Err("Jogar contra o motor do Forge: em breve. Nesta versão o Forge só joga \
                        partidas entre bots — tire o humano da mesa ou escolha o motor MTGPRO."
                .to_string());
        }
        if seats.is_empty() && !tem_deck_a_e_b {
            return Err("start precisa de seats[] ou de deckA e deckB".to_string());
        }
        if !seats.is_empty() && seats.len() != 2 {
            return Err(format!(
                "O motor do Forge só joga duelo nesta versão: pede 2 assentos, e vieram {}. \
                 Mesa de 3 e 4: em breve.",
                seats.len()
            ));
        }
        Ok(PedidoForge::ia_x_ia(seed, perspectiva))
    }

    /// Argumentos da ponte depois de `--assets`.
    pub fn argumentos(&self) -> Vec<String> {
        vec![
            "--selftest".to_string(),
            "--seed".to_string(),
            semente_java(self.seed).to_string(),
            "--observador".to_string(),
            self.observador.clone(),
            "--prazo".to_string(),
            PRAZO_PARTIDA_S.to_string(),
        ]
    }
}

/// A semente é `u64` no nosso protocolo e `long` (com sinal) na ponte, que
/// usa `Long.parseLong`. Reinterpretar os bits mantém o que importa — mesma
/// semente, mesma partida, e sementes diferentes continuam diferentes —
/// sem recusar a metade de cima da faixa nem truncar nada.
fn semente_java(seed: u64) -> i64 {
    i64::from_ne_bytes(seed.to_ne_bytes())
}

/// Roda a partida com Java/jar/assets das variáveis de ambiente. Chamar de
/// `spawn_blocking`: bloqueia até o `done`, o erro ou o cliente sair.
pub fn run_partida_forge(pedido: PedidoForge, tx: Sender<ServerFrame>) {
    match ConfigForge::do_ambiente() {
        Ok(cfg) => run_partida_com_config(&cfg, &pedido, &tx),
        Err(motivo) => avisar_erro(&tx, &ErroForge::Indisponivel(motivo)),
    }
}

/// Como [`run_partida_forge`], com a configuração dada (o teste de
/// integração resolve os caminhos a partir da raiz do repositório).
pub fn run_partida_com_config(cfg: &ConfigForge, pedido: &PedidoForge, tx: &Sender<ServerFrame>) {
    let resultado = ProcessoForge::iniciar(cfg, &pedido.argumentos())
        .and_then(|jvm| transmitir(jvm, pedido.seed, tx, PRAZO_READY));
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

/// Repassa os quadros de uma JVM já iniciada até o `done`.
///
/// `Ok(())` também quando o cliente vai embora no meio: não é erro de
/// ninguém, e o `Drop` de `jvm` mata o Java na saída desta função.
pub(crate) fn transmitir(
    mut jvm: ProcessoForge,
    seed: u64,
    tx: &Sender<ServerFrame>,
    prazo_ready: Duration,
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

    let mut ultima_linha = Instant::now();
    loop {
        let quadro = match jvm.ler(TIQUE)? {
            Leitura::Quadro(quadro) => *quadro,
            Leitura::Nada => {
                if tx.is_closed() {
                    return Ok(());
                }
                if ultima_linha.elapsed() >= PRAZO_SILENCIO {
                    return Err(ErroForge::Silencio { segundos: PRAZO_SILENCIO.as_secs() });
                }
                continue;
            }
            Leitura::Fim => return Err(ErroForge::Caiu { cauda: jvm.cauda_formatada() }),
        };
        ultima_linha = Instant::now();

        let terminou = matches!(quadro, QuadroPonte::Done(_) | QuadroPonte::Error { .. });
        match &quadro {
            QuadroPonte::Done(fim) => info!(
                status = fim.status.as_deref().unwrap_or("?"),
                vencedor = fim.winner.as_deref().unwrap_or("-"),
                turnos = fim.turns,
                partida_ms = fim.duration_ms,
                total_ms = u64::try_from(inicio.elapsed().as_millis()).unwrap_or(u64::MAX),
                "partida no motor do Forge terminou"
            ),
            QuadroPonte::Error { message } => warn!(message, "a ponte do Forge mandou error no meio da partida"),
            QuadroPonte::Ready(_) => warn!("ready repetido no meio da partida; ignorado"),
            QuadroPonte::Init { .. } | QuadroPonte::Events { .. } => {}
        }
        if let Some(frame) = quadro.para_frame(seed) {
            if tx.blocking_send(frame).is_err() {
                return Ok(()); // cliente foi embora
            }
        }
        if terminou {
            jvm.encerrar(CARENCIA_FIM);
            return Ok(());
        }
    }
}

/// O estado do motor para `GET /api/engines`. Não sobe JVM: confere só que
/// Java, jar e clone existem. O commit é o do clone do Forge.
pub fn estado_do_motor() -> EngineStatus {
    match ConfigForge::do_ambiente() {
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
        SeatRequest { deck: Some("x".to_string()), deck_list: None, bot: None, commander: None, human }
    }

    #[test]
    fn start_do_forge_recusa_humano_e_mesa_maior_que_duelo() {
        let humano = PedidoForge::do_start(&[assento(true), assento(false)], false, Perspective::Player0, 1);
        assert!(humano.unwrap_err().contains("em breve"));

        let tres = PedidoForge::do_start(&[assento(false), assento(false), assento(false)], false, Perspective::Player0, 1);
        assert!(tres.unwrap_err().contains("vieram 3"));

        let nada = PedidoForge::do_start(&[], false, Perspective::Player0, 1);
        assert!(nada.unwrap_err().contains("deckA e deckB"));

        let duelo = PedidoForge::do_start(&[assento(false), assento(false)], false, Perspective::Player1, 9).unwrap();
        assert_eq!(duelo, PedidoForge { seed: 9, observador: "1".to_string() });

        let antigo = PedidoForge::do_start(&[], true, Perspective::Spectator, 2).unwrap();
        assert_eq!(antigo.observador, "espectador");
    }

    #[test]
    fn perspectiva_fora_do_duelo_cai_em_espectador() {
        assert_eq!(PedidoForge::ia_x_ia(0, Perspective::Player3).observador, "espectador");
        assert_eq!(PedidoForge::ia_x_ia(0, Perspective::Player2).observador, "espectador");
        assert_eq!(PedidoForge::ia_x_ia(0, Perspective::Omniscient).observador, "onisciente");
        assert_eq!(PedidoForge::ia_x_ia(0, Perspective::Player0).observador, "0");
    }

    #[test]
    fn semente_vira_long_sem_perder_a_faixa() {
        assert_eq!(semente_java(0), 0);
        assert_eq!(semente_java(42), 42);
        assert_eq!(semente_java(u64::MAX), -1);
        assert_eq!(semente_java(1 << 63), i64::MIN);
        let args = PedidoForge { seed: u64::MAX, observador: "0".to_string() }.argumentos();
        assert_eq!(
            args,
            ["--selftest", "--seed", "-1", "--observador", "0", "--prazo", "600"]
        );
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

    fn arquivo(nome: &str, conteudo: &str) -> Arquivo {
        let caminho = std::env::temp_dir().join(format!("mtgpro-forge-mesa-{nome}-{}.jsonl", std::process::id()));
        std::fs::write(&caminho, conteudo).unwrap();
        Arquivo(caminho)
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

    fn rodar(jvm: ProcessoForge, seed: u64, prazo: Duration) -> (Result<(), ErroForge>, Vec<ServerFrame>) {
        let (tx, mut rx) = mpsc::channel(256);
        let resultado = transmitir(jvm, seed, &tx, prazo);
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
        let resultado = transmitir(mudo(), 1, &tx, Duration::from_secs(20));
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
        let resultado = transmitir(imprime(&arq), 1, &tx, Duration::from_secs(20));
        assert!(resultado.is_ok(), "{resultado:?}");
    }
}
