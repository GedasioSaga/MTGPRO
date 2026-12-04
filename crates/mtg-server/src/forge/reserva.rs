//! A JVM reserva: uma ponte do Forge subindo antes do clique em Iniciar.
//!
//! Do spawn ao `ready` a JVM leva 6 a 14 s (medido em 03/12/2026), e até
//! aqui ela só nascia no `start` da mesa, com o jogador olhando a tela. A
//! ponte é genérica até o `start` (semente, observador e baralhos chegam
//! nele), então dá para subi-la antes: o lobby do Duelo pede
//! `GET /api/engines` ao abrir, e isso põe uma JVM na vaga
//! ([`Reserva::repor`]). A partida seguinte toma a da vaga
//! ([`Reserva::tomar`]), pronta ou ainda subindo: esperar a que já sobe é
//! sempre mais curto que subir outra.
//!
//! Reaproveitar a JVM de uma partida na seguinte não dá: a ponte chama
//! `System.exit` depois do `done`. A vaga é de uma JVM só e só é reposta na
//! próxima abertura do lobby, nunca com partida em curso: outra JVM subindo
//! disputa CPU com a IA da partida.
//!
//! A JVM da vaga fica lendo o stdin à espera do `start`. Se o servidor morre,
//! o pipe fecha e ela sai sozinha no EOF (`Principal.esperarComandos`), como a
//! de uma partida; é isso que a impede de ficar órfã, já que a vaga global
//! nunca passa pelo `Drop`.
use std::path::PathBuf;
use std::sync::{Arc, LazyLock, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant, SystemTime};

use tracing::{debug, info, warn};

use super::processo::{commit_do_clone, ConfigForge, ErroForge, ProcessoForge};

/// Quanto uma JVM pode ficar parada na vaga. Passou disso, sai: segura
/// centenas de MB à toa, e um script de carta editado no clone (que não muda
/// o commit) não chega a ela.
pub const VALIDADE: Duration = Duration::from_secs(600);

/// O que faz uma JVM da vaga servir para a partida de agora: a mesma linha de
/// comando, o mesmo jar no disco (o `mvn package` reescreve no mesmo
/// caminho) e o mesmo commit do clone do Forge.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Assinatura {
    java: PathBuf,
    jar: PathBuf,
    /// Tamanho e data do jar; `None` quando não deu para ler, e aí só o
    /// caminho conta.
    jar_no_disco: Option<(u64, SystemTime)>,
    assets: PathBuf,
    commit: Option<String>,
    heap_mb: u32,
}

impl Assinatura {
    pub fn de(cfg: &ConfigForge) -> Assinatura {
        let jar_no_disco = std::fs::metadata(&cfg.jar).ok().and_then(|m| Some((m.len(), m.modified().ok()?)));
        Assinatura {
            java: cfg.java.clone(),
            jar: cfg.jar.clone(),
            jar_no_disco,
            assets: cfg.assets.clone(),
            commit: commit_do_clone(&cfg.assets),
            heap_mb: cfg.heap_mb,
        }
    }
}

/// A vaga de uma JVM e a contagem de partidas do Forge em curso.
pub struct Reserva {
    estado: Mutex<Estado>,
    validade: Duration,
}

#[derive(Default)]
struct Estado {
    vaga: Option<Guardada>,
    /// Partidas do Forge rodando agora (mesa do jogador e Laboratório).
    em_curso: usize,
    /// Conta as reservas subidas: o vigia de cada uma só descarta a sua.
    geracao: u64,
}

struct Guardada {
    processo: ProcessoForge,
    assinatura: Assinatura,
    criada: Instant,
    geracao: u64,
}

impl Guardada {
    /// Por que esta JVM não serve mais à partida de `assinatura`, ou `None`
    /// se serve.
    fn defeito(&mut self, assinatura: &Assinatura, validade: Duration) -> Option<&'static str> {
        if !self.processo.viva() {
            Some("a JVM da reserva saiu parada")
        } else if self.assinatura != *assinatura {
            Some("Java, jar ou clone do Forge mudaram desde a reserva")
        } else if self.criada.elapsed() >= validade {
            Some("a reserva passou da validade")
        } else {
            None
        }
    }

    fn idade_ms(&self) -> u64 {
        u64::try_from(self.criada.elapsed().as_millis()).unwrap_or(u64::MAX)
    }
}

/// Enquanto vivo, conta uma partida do Forge em curso: [`Reserva::repor`]
/// não sobe JVM. Solto no fim da partida.
#[must_use = "a partida deixa de contar como em curso quando isto é solto"]
pub struct PartidaEmCurso {
    reserva: Arc<Reserva>,
}

impl Drop for PartidaEmCurso {
    fn drop(&mut self) {
        let mut estado = self.reserva.travar();
        estado.em_curso = estado.em_curso.saturating_sub(1);
    }
}

impl Reserva {
    pub fn nova(validade: Duration) -> Arc<Reserva> {
        Arc::new(Reserva { estado: Mutex::new(Estado::default()), validade })
    }

    /// Põe uma JVM subindo na vaga, se não há partida do Forge em curso e a
    /// vaga não tem uma que sirva. Devolve se subiu uma.
    ///
    /// `subir` roda com a trava na mão: só o spawn (dezenas de ms, a JVM
    /// sobe sozinha depois), e é o que garante uma reserva só mesmo com duas
    /// aberturas do lobby ao mesmo tempo.
    pub fn repor(
        self: &Arc<Self>,
        assinatura: Assinatura,
        subir: impl FnOnce() -> Result<ProcessoForge, ErroForge>,
    ) -> bool {
        let mut estado = self.travar();
        if estado.em_curso > 0 {
            debug!(em_curso = estado.em_curso, "partida do Forge em curso; a reserva fica para a próxima abertura do lobby");
            return false;
        }
        let velha = match estado.vaga.as_mut().map(|g| g.defeito(&assinatura, self.validade)) {
            Some(None) => return false,
            Some(Some(motivo)) => {
                info!(motivo, "JVM reserva do Forge descartada");
                estado.vaga.take()
            }
            None => None,
        };
        let subiu = match subir() {
            Ok(processo) => {
                estado.geracao = estado.geracao.wrapping_add(1);
                let geracao = estado.geracao;
                estado.vaga = Some(Guardada { processo, assinatura, criada: Instant::now(), geracao });
                self.vigiar(geracao);
                info!("JVM reserva do Forge subindo para a próxima partida");
                true
            }
            Err(erro) => {
                warn!(%erro, "não consegui subir a JVM reserva do Forge");
                false
            }
        };
        drop(estado);
        // Matar leva um `taskkill`: fora da trava, que a partida também usa.
        drop(velha);
        subiu
    }

    /// O processo para uma partida: o da vaga, se serve (pronto ou ainda
    /// subindo), senão um novo. A partida conta como em curso até o
    /// [`PartidaEmCurso`] devolvido ser solto, inclusive quando `subir` falha
    /// (aí ele é solto aqui mesmo).
    pub fn tomar(
        self: &Arc<Self>,
        assinatura: &Assinatura,
        subir: impl FnOnce() -> Result<ProcessoForge, ErroForge>,
    ) -> Result<(ProcessoForge, PartidaEmCurso), ErroForge> {
        let guardada = {
            let mut estado = self.travar();
            estado.em_curso = estado.em_curso.saturating_add(1);
            estado.vaga.take()
        };
        let em_curso = PartidaEmCurso { reserva: Arc::clone(self) };
        let Some(mut guardada) = guardada else {
            debug!("sem JVM reserva do Forge; a partida sobe uma");
            return Ok((subir()?, em_curso));
        };
        match guardada.defeito(assinatura, self.validade) {
            None => {
                info!(idade_ms = guardada.idade_ms(), "a partida leva a JVM reserva do Forge");
                Ok((guardada.processo, em_curso))
            }
            Some(motivo) => {
                info!(motivo, "a JVM reserva do Forge não serve; a partida sobe outra");
                // A nova sobe antes de a velha morrer: o `taskkill` não
                // atrasa o clique.
                let nova = subir()?;
                drop(guardada);
                Ok((nova, em_curso))
            }
        }
    }

    /// Descarta a reserva `geracao` quando ela passar da validade, se ainda
    /// estiver na vaga. Ninguém mais olharia para ela: o lobby pode ficar
    /// aberto horas sem partida.
    ///
    /// O vigia guarda só um `Weak`: a reserva de um teste solta ao fim dele
    /// mata a JVM na hora, sem esperar a validade.
    fn vigiar(self: &Arc<Self>, geracao: u64) {
        let fraca = Arc::downgrade(self);
        let validade = self.validade;
        let vigia = thread::Builder::new().name("forge-reserva".into()).spawn(move || {
            thread::sleep(validade);
            if let Some(reserva) = fraca.upgrade() {
                reserva.descartar_vencida(geracao);
            }
        });
        if let Err(err) = vigia {
            warn!(%err, "sem vigia da JVM reserva do Forge: ela só sai quando a partida a levar ou o lobby a trocar");
        }
    }

    fn descartar_vencida(&self, geracao: u64) {
        let velha = {
            let mut estado = self.travar();
            if estado.vaga.as_ref().is_some_and(|g| g.geracao == geracao) {
                estado.vaga.take()
            } else {
                None
            }
        };
        if let Some(velha) = velha {
            info!(idade_ms = velha.idade_ms(), "JVM reserva do Forge parada desde a abertura do lobby; descartada");
        }
    }

    /// A trava da vaga. Envenenada só se alguém entrou em pânico com ela na
    /// mão; cada mudança do estado é um passo só, então ele segue coerente.
    fn travar(&self) -> MutexGuard<'_, Estado> {
        self.estado.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// A vaga do servidor: uma por processo, como a JVM que ela guarda.
pub fn global() -> &'static Arc<Reserva> {
    static GLOBAL: LazyLock<Arc<Reserva>> = LazyLock::new(|| Reserva::nova(VALIDADE));
    &GLOBAL
}

/// [`Reserva::repor`] na vaga do servidor, com a JVM de `cfg`.
pub fn repor_reserva(cfg: &ConfigForge) -> bool {
    global().repor(Assinatura::de(cfg), || ProcessoForge::iniciar(cfg, &[]))
}

/// [`Reserva::tomar`] na vaga do servidor, com a JVM de `cfg`.
pub fn tomar_jvm(cfg: &ConfigForge) -> Result<(ProcessoForge, PartidaEmCurso), ErroForge> {
    global().tomar(&Assinatura::de(cfg), || ProcessoForge::iniciar(cfg, &[]))
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]
    use super::*;
    use std::process::Command;
    use std::sync::atomic::{AtomicUsize, Ordering};

    const DEZ_MIN: Duration = Duration::from_secs(600);

    fn assinatura(jar: &str) -> Assinatura {
        Assinatura {
            java: PathBuf::from("java"),
            jar: PathBuf::from(jar),
            jar_no_disco: None,
            assets: PathBuf::from("forge-gui"),
            commit: None,
            heap_mb: 768,
        }
    }

    /// Um processo que fica vivo até o stdin fechar, como a ponte depois do
    /// `ready`: o `sort` lê a entrada inteira antes de escrever qualquer coisa.
    fn viva() -> ProcessoForge {
        #[cfg(windows)]
        let cmd = {
            let raiz = std::env::var_os("SystemRoot").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("C:\\Windows"));
            Command::new(raiz.join("System32").join("sort.exe"))
        };
        #[cfg(not(windows))]
        let cmd = Command::new("cat");
        ProcessoForge::de_comando(cmd).unwrap()
    }

    /// Um processo que sai logo, como uma JVM que caiu parada na vaga.
    fn que_sai() -> ProcessoForge {
        #[cfg(windows)]
        let cmd = {
            let mut c = Command::new("cmd");
            c.args(["/C", "exit", "0"]);
            c
        };
        #[cfg(not(windows))]
        let cmd = Command::new("true");
        ProcessoForge::de_comando(cmd).unwrap()
    }

    /// Conta quantas vezes a partida precisou subir JVM.
    struct Contador(AtomicUsize);
    impl Contador {
        fn novo() -> Contador {
            Contador(AtomicUsize::new(0))
        }
        fn subir(&self) -> Result<ProcessoForge, ErroForge> {
            self.0.fetch_add(1, Ordering::Relaxed);
            Ok(viva())
        }
        fn vezes(&self) -> usize {
            self.0.load(Ordering::Relaxed)
        }
    }

    fn falha() -> Result<ProcessoForge, ErroForge> {
        Err(ErroForge::Indisponivel("teste".to_string()))
    }

    fn tem_vaga(reserva: &Reserva) -> bool {
        reserva.travar().vaga.is_some()
    }

    /// O achado: com a JVM reserva na vaga, o clique em Iniciar subia outra
    /// do zero (6 a 14 s). Agora a partida leva a da vaga.
    #[test]
    fn partida_leva_a_reserva_da_vaga_sem_subir_outra() {
        let reserva = Reserva::nova(DEZ_MIN);
        let a = assinatura("ponte.jar");
        reserva.repor(a.clone(), || Ok(viva()));
        let clique = Contador::novo();
        let (_jvm, _em_curso) = reserva.tomar(&a, || clique.subir()).unwrap();
        assert_eq!(clique.vezes(), 0, "o clique subiu outra JVM com a reserva na vaga");
        assert!(!tem_vaga(&reserva), "a reserva saiu da vaga com a partida");
    }

    #[test]
    fn sem_reserva_a_partida_sobe_uma_nova() {
        let reserva = Reserva::nova(DEZ_MIN);
        let clique = Contador::novo();
        let (_jvm, _em_curso) = reserva.tomar(&assinatura("ponte.jar"), || clique.subir()).unwrap();
        assert_eq!(clique.vezes(), 1);
    }

    #[test]
    fn reserva_que_morreu_parada_e_trocada_por_uma_nova() {
        let reserva = Reserva::nova(DEZ_MIN);
        let a = assinatura("ponte.jar");
        assert!(reserva.repor(a.clone(), || Ok(que_sai())), "a vaga vazia recebe a reserva");
        let t0 = Instant::now();
        while reserva.travar().vaga.as_mut().is_some_and(|g| g.processo.viva()) {
            assert!(t0.elapsed() < Duration::from_secs(10), "o processo de teste não saiu");
            std::thread::sleep(Duration::from_millis(20));
        }
        let clique = Contador::novo();
        let (mut jvm, _em_curso) = reserva.tomar(&a, || clique.subir()).unwrap();
        assert_eq!(clique.vezes(), 1, "a JVM morta não pode ir para a mesa");
        assert!(jvm.viva());
    }

    #[test]
    fn reserva_de_outro_jar_e_trocada() {
        let reserva = Reserva::nova(DEZ_MIN);
        assert!(reserva.repor(assinatura("velho.jar"), || Ok(viva())));
        let clique = Contador::novo();
        let _partida = reserva.tomar(&assinatura("novo.jar"), || clique.subir()).unwrap();
        assert_eq!(clique.vezes(), 1, "jar trocado: a JVM da vaga roda o código velho");
    }

    /// A reserva vai direto para a vaga, sem `repor`: o vigia dele, com
    /// validade zero, corria com o `tomar` e, quando esvaziava a vaga antes,
    /// o teste passava pelo ramo "sem reserva" sem olhar a validade.
    #[test]
    fn reserva_passada_da_validade_e_trocada() {
        let vencida = Reserva::nova(Duration::ZERO);
        let a = assinatura("ponte.jar");
        let mut guardada = Guardada { processo: viva(), assinatura: a.clone(), criada: Instant::now(), geracao: 1 };
        assert_eq!(guardada.defeito(&a, Duration::ZERO), Some("a reserva passou da validade"));
        vencida.travar().vaga = Some(guardada);
        let clique = Contador::novo();
        let _partida = vencida.tomar(&a, || clique.subir()).unwrap();
        assert_eq!(clique.vezes(), 1, "reserva passada da validade não serve");
    }

    /// Outra JVM subindo disputa CPU com a IA da partida: com partida em
    /// curso o lobby não repõe, e ao fim dela volta a repor.
    #[test]
    fn nao_repoe_com_partida_em_curso() {
        let reserva = Reserva::nova(DEZ_MIN);
        let a = assinatura("ponte.jar");
        let (_jvm, em_curso) = reserva.tomar(&a, || Ok(viva())).unwrap();
        let lobby = Contador::novo();
        assert!(!reserva.repor(a.clone(), || lobby.subir()), "repôs com partida em curso");
        assert_eq!(lobby.vezes(), 0);
        drop(em_curso);
        assert!(reserva.repor(a, || lobby.subir()), "acabada a partida, o lobby repõe");
        assert_eq!(lobby.vezes(), 1);
    }

    /// No máximo uma JVM na vaga, mesmo com o lobby aberto de novo.
    #[test]
    fn lobby_aberto_de_novo_nao_sobe_segunda_reserva() {
        let reserva = Reserva::nova(DEZ_MIN);
        let a = assinatura("ponte.jar");
        let lobby = Contador::novo();
        assert!(reserva.repor(a.clone(), || lobby.subir()));
        assert!(!reserva.repor(a.clone(), || lobby.subir()));
        assert_eq!(lobby.vezes(), 1);
        // Jar novo no disco: a da vaga é trocada, continua uma só.
        assert!(reserva.repor(assinatura("novo.jar"), || lobby.subir()));
        assert_eq!(lobby.vezes(), 2);
        assert!(tem_vaga(&reserva));
    }

    /// Ninguém tomou a reserva: passada a validade, o vigia a mata sozinho.
    #[test]
    fn vigia_descarta_a_reserva_esquecida() {
        let reserva = Reserva::nova(Duration::from_millis(150));
        assert!(reserva.repor(assinatura("ponte.jar"), || Ok(viva())));
        assert!(tem_vaga(&reserva));
        let t0 = Instant::now();
        while tem_vaga(&reserva) {
            assert!(t0.elapsed() < Duration::from_secs(5), "a reserva vencida continuou na vaga");
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    /// Borda: subir falha (Java sumiu, jar apagado). A vaga fica vazia, o
    /// erro chega à partida e a contagem não fica presa em "em curso".
    #[test]
    fn subida_que_falha_nao_deixa_reserva_nem_partida_presa() {
        let reserva = Reserva::nova(DEZ_MIN);
        let a = assinatura("ponte.jar");
        assert!(!reserva.repor(a.clone(), falha));
        assert!(!tem_vaga(&reserva));
        let erro = reserva.tomar(&a, falha).map(|_| ()).unwrap_err();
        assert!(matches!(erro, ErroForge::Indisponivel(_)), "{erro}");
        assert_eq!(reserva.travar().em_curso, 0);
        assert!(reserva.repor(a, || Ok(viva())), "a partida que falhou não bloqueia o lobby");
    }

    #[test]
    fn assinatura_muda_com_o_jar_reescrito_e_com_o_heap() {
        let pasta = std::env::temp_dir().join(format!("mtgpro-reserva-{}", std::process::id()));
        std::fs::create_dir_all(&pasta).unwrap();
        let jar = pasta.join("forge-ponte.jar");
        std::fs::write(&jar, b"versao 1").unwrap();
        let cfg = ConfigForge { java: pasta.join("java.exe"), jar: jar.clone(), assets: pasta.join("forge-gui"), heap_mb: 768 };
        let antes = Assinatura::de(&cfg);
        assert_eq!(antes, Assinatura::de(&cfg), "nada mudou, a reserva serve");
        std::fs::write(&jar, b"versao 2, maior").unwrap();
        assert_ne!(antes, Assinatura::de(&cfg), "mvn package reescreveu o jar");
        let mut outro_heap = cfg.clone();
        outro_heap.heap_mb = 512;
        assert_ne!(Assinatura::de(&cfg), Assinatura::de(&outro_heap));
        // Borda: jar apagado não derruba nada, só deixa de casar.
        std::fs::remove_file(&jar).unwrap();
        assert_eq!(Assinatura::de(&cfg).jar_no_disco, None);
        let _ = std::fs::remove_dir_all(&pasta);
    }
}
