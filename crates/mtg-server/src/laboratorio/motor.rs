//! A partida de verdade do Laboratório e a condução de uma rodada.
//!
//! [`MotorDeMesa`] é a fronteira de I/O: o motor real ([`MotorForge`]) sobe
//! uma JVM do Forge por partida (`forge::run_partida_com_config`, o mesmo
//! caminho da mesa do jogador, sem humano); o teste injeta um motor falso.
//! [`conduzir`] é a agenda de `rodada.rs` posta para andar: dispara no máximo
//! `paralelas` partidas em `spawn_blocking` e devolve cada fim à rodada.
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use tokio::sync::mpsc::error::TryRecvError;
use tokio::sync::mpsc::Receiver;
use tracing::{info, warn};

use super::rodada::{avaliar_fim, Desfecho, Registro};
use crate::forge::{run_partida_com_config, ConfigForge, PedidoForge};
use crate::protocol::ServerFrame;

/// Prazo da partida no Laboratório, passado à ponte (`matchTimeoutS`).
/// Estourou, a ponte encerra em empate com `status: "prazo"`, que reprova e
/// sai da estatística.
///
/// Era 900 s. Em 05/12/2026 a partida mais longa do Mothman (semente fixa,
/// 41 turnos) levou 742 a 770 s nas duas vezes que rodou, sem travar e sem
/// timeout da IA. A IA do Forge é determinística pela semente: partida que
/// passa do prazo é partida longa de verdade, não travada. Cortá-la tira da
/// conta justo os jogos longos e entorta a taxa contra os baralhos que levam
/// a eles; num PC mais lento que o de teste, 900 s cortava mais ainda.
pub const PRAZO_DA_PARTIDA_S: u32 = 1800;

/// Segundos que a IA tem para escolher cada jogada no Laboratório
/// (`aiTimeoutS`). Na mesa contra o humano fica o padrão do Forge, 5 s.
///
/// Estourado o tempo, o `AiController` do Forge passa a vez sem jogar nada.
/// Em 05/12/2026, nas mesmas 17 mesas com a mesma semente: com 5 s, 31
/// decisões perdidas em 7 mesas; com 15 s, 1 em 1 mesa. As mesas sem
/// timeout deram o mesmo resultado nos dois, e o tempo médio não subiu
/// (216 s com 5 s, 181 s com 15 s). No Laboratório ninguém espera a IA.
pub const TEMPO_DA_IA_S: u32 = 15;

/// O prazo do lado do servidor: o da ponte mais a subida da JVM e a folga
/// para o `done` chegar. Passou disso, a ponte não cumpriu o próprio prazo, e
/// o servidor fecha o canal — o que mata a JVM.
// `as` de u32 para u64 só alarga (nunca trunca); `u64::from` não é `const`.
const PRAZO_DURO: Duration = Duration::from_secs(PRAZO_DA_PARTIDA_S as u64 + 120);

/// Quanto o acompanhamento dorme quando não há quadro na fila. Só atrasa o
/// turno ao vivo e a reação ao cancelamento, nunca a partida (a JVM escreve
/// numa fila de [`CAPACIDADE_DA_FILA`] quadros).
const ESPERA_POR_QUADRO: Duration = Duration::from_millis(50);

/// Quadros entre a thread da partida e o acompanhamento. Uma partida de bots
/// manda poucos `events` grandes; 64 é o mesmo folgão da mesa do jogador.
const CAPACIDADE_DA_FILA: usize = 64;

/// O que quem roda uma partida recebe de quem conduz a rodada.
pub struct Sinais<'a> {
    /// Aceso pelo cancelamento da rodada: pare e mate a JVM.
    pub cancelada: &'a AtomicBool,
    /// Chamado a cada turno novo, para o `GET` mostrar o turno ao vivo.
    pub ao_mudar_turno: &'a (dyn Fn(u32) + Sync),
}

/// Roda UMA partida de bots até o fim, bloqueando a thread.
pub trait MotorDeMesa: Send + Sync + 'static {
    fn jogar(&self, pedido: &PedidoForge, sinais: &Sinais<'_>) -> Desfecho;
}

/// O motor real: uma JVM do Forge por partida.
pub struct MotorForge {
    cfg: ConfigForge,
}

impl MotorForge {
    pub fn new(cfg: ConfigForge) -> MotorForge {
        MotorForge { cfg }
    }
}

impl MotorDeMesa for MotorForge {
    fn jogar(&self, pedido: &PedidoForge, sinais: &Sinais<'_>) -> Desfecho {
        let (tx, mut rx) = tokio::sync::mpsc::channel::<ServerFrame>(CAPACIDADE_DA_FILA);
        let cfg = self.cfg.clone();
        let pedido_da_thread = pedido.clone();
        let partida = std::thread::Builder::new()
            .name("lab-forge".into())
            .spawn(move || run_partida_com_config(&cfg, &pedido_da_thread, &tx, None));
        let partida = match partida {
            Ok(fio) => fio,
            Err(err) => return Desfecho::falhou(format!("não consegui abrir a thread da partida: {err}"), None),
        };
        let desfecho = acompanhar(&mut rx, sinais, Instant::now(), PRAZO_DURO);
        // Fechar a fila é o que encerra a partida que ainda roda (cancelada
        // ou fora do prazo): a thread vê o canal fechado, sai, e o `Drop` do
        // processo mata a JVM. Esperar a thread garante que ela morreu.
        drop(rx);
        if partida.join().is_err() {
            warn!("a thread da partida do Laboratório entrou em pânico");
        }
        desfecho
    }
}

/// Lê os quadros de uma partida até o fim dela, do cancelamento ou do prazo.
///
/// O turno ao vivo sai do `view` de `init`/`events`. O `done` é julgado por
/// [`avaliar_fim`]; `error` é falha com a mensagem da ponte; a fila fechar
/// sem nenhum dos dois é a partida ter morrido calada.
pub fn acompanhar(rx: &mut Receiver<ServerFrame>, sinais: &Sinais<'_>, inicio: Instant, prazo: Duration) -> Desfecho {
    let mut turno: Option<u32> = None;
    loop {
        if sinais.cancelada.load(Ordering::Relaxed) {
            return Desfecho::falhou("rodada cancelada", turno);
        }
        if inicio.elapsed() >= prazo {
            return Desfecho::falhou(format!("a partida passou de {} s sem terminar", prazo.as_secs()), turno);
        }
        let quadro = match rx.try_recv() {
            Ok(quadro) => quadro,
            Err(TryRecvError::Empty) => {
                std::thread::sleep(ESPERA_POR_QUADRO);
                continue;
            }
            Err(TryRecvError::Disconnected) => {
                return Desfecho::falhou("a partida terminou sem done nem error", turno);
            }
        };
        match quadro {
            ServerFrame::Init { view, .. } | ServerFrame::Events { view, .. } => {
                if turno != Some(view.turn) {
                    turno = Some(view.turn);
                    (sinais.ao_mudar_turno)(view.turn);
                }
            }
            ServerFrame::Done { turns, summary, status, .. } => {
                return avaliar_fim(turns, status.as_deref(), summary);
            }
            ServerFrame::Error { message } => return Desfecho::falhou(message, turno),
            _ => {}
        }
    }
}

/// O que a condução precisa: a rodada (pelo id, no registro compartilhado),
/// os baralhos de cada mesa e o motor.
pub struct Conducao {
    pub registro: Arc<Mutex<Registro>>,
    pub id: String,
    /// Uma por mesa pedida, já com os assentos resolvidos e o prazo do
    /// Laboratório; a semente de cada partida é trocada na hora de rodar.
    pub mesas: Arc<Vec<PedidoForge>>,
    pub motor: Arc<dyn MotorDeMesa>,
}

/// O `PedidoForge` da mesa com a semente desta partida.
fn com_semente(mesa: &PedidoForge, semente: u32) -> PedidoForge {
    let mut pedido = mesa.clone();
    pedido.seed = u64::from(semente);
    // Mesma conversão de `mesa::semente_java` para valores de 32 bits: o
    // `long` do Java recebe o número igual.
    pedido.start.seed = i64::from(semente);
    pedido
}

/// Roda a rodada até fechar: dispara o que a agenda deixar, espera um fim,
/// devolve à agenda, repete. Volta quando nada mais roda nem espera (fim
/// normal, rodada em erro ou cancelada).
pub async fn conduzir(conducao: Conducao) {
    let Conducao { registro, id, mesas, motor } = conducao;
    let cancelada = match travar(&registro).rodada(&id) {
        Some(rodada) => rodada.cancelamento(),
        None => return,
    };
    let inicio = Instant::now();
    let mut em_curso = tokio::task::JoinSet::new();
    loop {
        loop {
            let vez = travar(&registro).rodada_mut(&id).and_then(|r| r.proxima());
            let Some(vez) = vez else { break };
            let Some(mesa) = mesas.get(vez.mesa) else {
                // A agenda só conhece mesas que vieram da lista; isto é bug.
                if let Some(r) = travar(&registro).rodada_mut(&id) {
                    r.concluir(vez.indice, Desfecho::falhou("mesa inexistente", None), 0);
                }
                continue;
            };
            let pedido = com_semente(mesa, vez.semente);
            let motor = Arc::clone(&motor);
            let registro_da_partida = Arc::clone(&registro);
            let id_da_partida = id.clone();
            let cancelada = Arc::clone(&cancelada);
            em_curso.spawn_blocking(move || {
                let comeco = Instant::now();
                let ao_mudar_turno = |turno: u32| {
                    if let Some(r) = travar(&registro_da_partida).rodada_mut(&id_da_partida) {
                        r.marcar_turno(vez.indice, turno);
                    }
                };
                let sinais = Sinais { cancelada: &cancelada, ao_mudar_turno: &ao_mudar_turno };
                // Pânico no motor vira falha DESTA partida: sem isto o índice
                // se perderia no `JoinError` e a rodada nunca fecharia.
                let desfecho = catch_unwind(AssertUnwindSafe(|| motor.jogar(&pedido, &sinais)))
                    .unwrap_or_else(|_| Desfecho::falhou("o motor da partida entrou em pânico", None));
                (vez.indice, desfecho, u64::try_from(comeco.elapsed().as_millis()).unwrap_or(u64::MAX))
            });
        }
        let Some(fim) = em_curso.join_next().await else { break };
        match fim {
            Ok((indice, desfecho, duracao_ms)) => {
                if let Desfecho::Falhou { motivo, .. } = &desfecho {
                    warn!(rodada = %id, indice, motivo, "partida do Laboratório falhou");
                }
                if let Some(r) = travar(&registro).rodada_mut(&id) {
                    r.concluir(indice, desfecho, duracao_ms);
                }
            }
            Err(err) => warn!(rodada = %id, %err, "tarefa de partida do Laboratório não completou"),
        }
    }
    let estado = travar(&registro).rodada_mut(&id).map(|r| {
        r.fechar_se_acabou();
        (r.estado, r.prontas(), r.partidas.len())
    });
    info!(rodada = %id, ?estado, segundos = inicio.elapsed().as_secs(), "rodada do Laboratório terminou");
}

/// O lock do registro. Envenenado só se alguém entrou em pânico segurando-o;
/// o registro continua coerente (cada mudança é um passo só), então segue.
pub fn travar(registro: &Mutex<Registro>) -> std::sync::MutexGuard<'_, Registro> {
    registro.lock().unwrap_or_else(PoisonError::into_inner)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]
    use std::collections::BTreeSet;
    use std::sync::atomic::AtomicUsize;

    use super::*;
    use crate::forge::fio::QuadroPonte;
    use crate::forge::{AssentoForge, LinhaPonte};
    use crate::laboratorio::rodada::{EstadoPartida, EstadoRodada, MesaDoLab, Rodada};
    use crate::protocol::{Perspective, ResumoPartida};

    fn resumo() -> ResumoPartida {
        ResumoPartida { winner_seat: Some(1), turns: 12, rounds: 3, seats: Vec::new() }
    }

    fn sem_turno(_: u32) {}

    /// Uma partida que dura `espera`, conta quantas rodam juntas e falha nas
    /// sementes de `falhar`.
    struct MotorFalso {
        falhar: BTreeSet<u32>,
        espera: Duration,
        rodando: AtomicUsize,
        pico: AtomicUsize,
        sementes: Mutex<Vec<u32>>,
    }

    impl MotorFalso {
        fn new(falhar: &[u32], espera: Duration) -> Arc<MotorFalso> {
            Arc::new(MotorFalso {
                falhar: falhar.iter().copied().collect(),
                espera,
                rodando: AtomicUsize::new(0),
                pico: AtomicUsize::new(0),
                sementes: Mutex::new(Vec::new()),
            })
        }
    }

    impl MotorDeMesa for MotorFalso {
        fn jogar(&self, pedido: &PedidoForge, sinais: &Sinais<'_>) -> Desfecho {
            let agora = self.rodando.fetch_add(1, Ordering::SeqCst) + 1;
            self.pico.fetch_max(agora, Ordering::SeqCst);
            let semente = u32::try_from(pedido.seed).unwrap();
            assert_eq!(pedido.start.seed, i64::from(semente), "semente da ponte trocada junto");
            self.sementes.lock().unwrap().push(semente);
            (sinais.ao_mudar_turno)(1);
            let fim = Instant::now() + self.espera;
            let mut cancelada = false;
            while Instant::now() < fim {
                if sinais.cancelada.load(Ordering::Relaxed) {
                    cancelada = true;
                    break;
                }
                std::thread::sleep(Duration::from_millis(5));
            }
            self.rodando.fetch_sub(1, Ordering::SeqCst);
            if cancelada {
                Desfecho::falhou("rodada cancelada", Some(1))
            } else if self.falhar.contains(&semente) {
                Desfecho::falhou(format!("falha de teste na semente {semente}"), Some(1))
            } else {
                Desfecho::Valida { turnos: 12, resumo: resumo() }
            }
        }
    }

    fn pedido_de_teste() -> PedidoForge {
        let assento = |nome: &str| AssentoForge {
            nome: nome.into(),
            humano: false,
            cartas: vec![LinhaPonte { name: "Forest".into(), count: 99 }],
            comandantes: vec!["Krenko, Mob Boss".into()],
        };
        PedidoForge::montar(vec![assento("A"), assento("B"), assento("C"), assento("D")], Perspective::Spectator, 0, true)
    }

    fn preparar(sementes: &[u32], paralelas: usize) -> (Arc<Mutex<Registro>>, String, Arc<Vec<PedidoForge>>) {
        let mesas: Vec<MesaDoLab> = sementes
            .iter()
            .map(|s| MesaDoLab { oponentes: vec!["B".into(), "C".into(), "D".into()], posicao: 0, semente: *s })
            .collect();
        let mut registro = Registro::default();
        let id = registro.novo_id(0);
        registro.inserir(Rodada::nova(id.clone(), &mesas, paralelas));
        let pedidos = sementes.iter().map(|_| pedido_de_teste()).collect();
        (Arc::new(Mutex::new(registro)), id, Arc::new(pedidos))
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn conduz_com_teto_de_paralelas_e_substitui_a_que_falha() {
        let (registro, id, mesas) = preparar(&[1, 2, 3, 4, 5, 6], 2);
        let motor = MotorFalso::new(&[3], Duration::from_millis(40));
        conduzir(Conducao { registro: Arc::clone(&registro), id: id.clone(), mesas, motor: motor.clone() }).await;

        let reg = travar(&registro);
        let r = reg.rodada(&id).unwrap();
        assert_eq!(r.estado, EstadoRodada::Pronta);
        assert_eq!(r.prontas(), 6);
        assert_eq!(r.partidas.len(), 7);
        assert_eq!(r.partidas[2].estado, EstadoPartida::Falhou);
        assert_eq!(r.partidas[6].substituta_de, Some(2));
        assert!(r.partidas.iter().all(|p| p.duracao_ms.is_some()));
        assert_eq!(motor.pico.load(Ordering::SeqCst), 2, "nunca mais de 2 ao mesmo tempo");
        let sementes = motor.sementes.lock().unwrap().clone();
        assert_eq!(sementes.len(), 7);
        assert!(sementes.contains(&crate::laboratorio::rodada::outra_semente(3, 1)));
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn motor_que_sempre_falha_fecha_em_erro_depois_de_cinco_substitutas() {
        let (registro, id, mesas) = preparar(&[1, 2], 1);
        // Falha toda semente: as duas originais e qualquer derivada.
        struct SempreFalha;
        impl MotorDeMesa for SempreFalha {
            fn jogar(&self, _: &PedidoForge, _: &Sinais<'_>) -> Desfecho {
                Desfecho::falhou("Java ausente", None)
            }
        }
        conduzir(Conducao { registro: Arc::clone(&registro), id: id.clone(), mesas, motor: Arc::new(SempreFalha) }).await;
        let reg = travar(&registro);
        let r = reg.rodada(&id).unwrap();
        assert_eq!(r.estado, EstadoRodada::Erro);
        assert_eq!(r.partidas.len(), 2 + 5);
        assert!(r.partidas.iter().all(|p| p.estado == EstadoPartida::Falhou));
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn panico_no_motor_vira_falha_da_partida() {
        struct EmPanico;
        impl MotorDeMesa for EmPanico {
            fn jogar(&self, pedido: &PedidoForge, _: &Sinais<'_>) -> Desfecho {
                if pedido.seed == 1 {
                    panic!("motor de teste em pânico");
                }
                Desfecho::Valida { turnos: 1, resumo: resumo() }
            }
        }
        let (registro, id, mesas) = preparar(&[1, 2], 2);
        conduzir(Conducao { registro: Arc::clone(&registro), id: id.clone(), mesas, motor: Arc::new(EmPanico) }).await;
        let reg = travar(&registro);
        let r = reg.rodada(&id).unwrap();
        assert_eq!(r.partidas[0].estado, EstadoPartida::Falhou);
        assert!(r.partidas[0].erro.as_deref().unwrap().contains("pânico"));
        assert_eq!(r.estado, EstadoRodada::Pronta, "a substituta fecha as 2 válidas");
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn cancelar_no_meio_para_tudo_e_nao_substitui() {
        let (registro, id, mesas) = preparar(&[1, 2, 3, 4], 2);
        let motor = MotorFalso::new(&[], Duration::from_secs(30));
        let tarefa = tokio::spawn(conduzir(Conducao {
            registro: Arc::clone(&registro),
            id: id.clone(),
            mesas,
            motor: motor.clone(),
        }));
        // Espera as duas primeiras subirem e marcarem turno.
        let t0 = Instant::now();
        while travar(&registro).rodada(&id).unwrap().partidas.iter().filter(|p| p.turno == Some(1)).count() < 2 {
            assert!(t0.elapsed() < Duration::from_secs(5), "as partidas não subiram");
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        assert!(travar(&registro).rodada_mut(&id).unwrap().cancelar());
        tokio::time::timeout(Duration::from_secs(5), tarefa).await.expect("cancelar não parou a rodada").unwrap();
        let reg = travar(&registro);
        let r = reg.rodada(&id).unwrap();
        assert_eq!(r.estado, EstadoRodada::Cancelada);
        let estados: Vec<EstadoPartida> = r.partidas.iter().map(|p| p.estado).collect();
        assert_eq!(
            estados,
            vec![EstadoPartida::Falhou, EstadoPartida::Falhou, EstadoPartida::Esperando, EstadoPartida::Esperando]
        );
        assert_eq!(motor.rodando.load(Ordering::SeqCst), 0, "nenhuma partida ficou rodando");
    }

    // --- acompanhar: os quadros de uma partida, sem JVM -----------------

    fn quadro_init(turno: u32) -> ServerFrame {
        let linha = include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../tools/forge-ponte/src/test/resources/contrato/quadro-init.json"
        ));
        let Some(ServerFrame::Init { mut view, players, seed }) = QuadroPonte::ler(linha).unwrap().para_frame(0) else {
            panic!("quadro-init.json não virou Init");
        };
        view.turn = turno;
        ServerFrame::Init { view, players, seed }
    }

    fn fim(status: Option<&str>, summary: Option<ResumoPartida>) -> ServerFrame {
        ServerFrame::Done {
            outcome: mtg_core::state::GameOutcome::Draw,
            turns: 12,
            duration_ms: 1,
            summary,
            status: status.map(str::to_string),
        }
    }

    fn rodar(quadros: Vec<ServerFrame>, cancelada: bool) -> (Desfecho, Vec<u32>) {
        let (tx, mut rx) = tokio::sync::mpsc::channel(16);
        for q in quadros {
            tx.try_send(q).unwrap();
        }
        drop(tx);
        let turnos = Mutex::new(Vec::new());
        let ao_mudar_turno = |t: u32| turnos.lock().unwrap().push(t);
        let flag = AtomicBool::new(cancelada);
        let sinais = Sinais { cancelada: &flag, ao_mudar_turno: &ao_mudar_turno };
        let desfecho = acompanhar(&mut rx, &sinais, Instant::now(), Duration::from_secs(5));
        (desfecho, turnos.into_inner().unwrap())
    }

    #[test]
    fn acompanhar_marca_turno_e_julga_o_done() {
        let (d, turnos) = rodar(vec![quadro_init(1), quadro_init(1), quadro_init(2), fim(Some("ok"), Some(resumo()))], false);
        assert_eq!(d, Desfecho::Valida { turnos: 12, resumo: resumo() });
        assert_eq!(turnos, vec![1, 2], "turno repetido não chama de novo");

        let (d, _) = rodar(vec![quadro_init(3), fim(Some("prazo"), Some(resumo()))], false);
        assert!(matches!(d, Desfecho::Falhou { turno: Some(12), .. }));
        let (d, _) = rodar(vec![fim(Some("ok"), None)], false);
        assert!(matches!(d, Desfecho::Falhou { .. }));
    }

    #[test]
    fn acompanhar_falha_em_error_fila_fechada_cancelamento_e_prazo() {
        let (d, _) = rodar(vec![quadro_init(4), ServerFrame::Error { message: "motor do Forge: npe".into() }], false);
        assert_eq!(d, Desfecho::falhou("motor do Forge: npe", Some(4)));
        let (d, _) = rodar(vec![quadro_init(5)], false);
        assert!(matches!(d, Desfecho::Falhou { turno: Some(5), ref motivo } if motivo.contains("sem done")));
        let (d, turnos) = rodar(vec![quadro_init(5), fim(Some("ok"), Some(resumo()))], true);
        assert_eq!(d, Desfecho::falhou("rodada cancelada", None));
        assert!(turnos.is_empty());

        // Prazo: a fila fica aberta e muda.
        let (_tx, mut rx) = tokio::sync::mpsc::channel::<ServerFrame>(1);
        let flag = AtomicBool::new(false);
        let sinais = Sinais { cancelada: &flag, ao_mudar_turno: &sem_turno };
        let d = acompanhar(&mut rx, &sinais, Instant::now(), Duration::from_millis(120));
        assert!(matches!(d, Desfecho::Falhou { ref motivo, .. } if motivo.contains("sem terminar")), "{d:?}");
    }

    #[test]
    fn com_semente_troca_as_duas_sementes() {
        let p = com_semente(&pedido_de_teste(), u32::MAX);
        assert_eq!(p.seed, u64::from(u32::MAX));
        assert_eq!(p.start.seed, 4_294_967_295);
    }
}
