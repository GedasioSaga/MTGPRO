#![allow(clippy::unwrap_used, clippy::expect_used)]
//! Fase 3 da ponte com a JVM de verdade: dividir quantia, reordenar e pagar
//! mana à mão, do `ServerFrame::Choice` que a web leria até a resposta pela
//! mesma fila (`Resposta`) — o caminho inteiro do servidor, sem a web.
//!
//! Um humano roteirizado (Izzet) contra a IA verde do Forge: mira o oponente e
//! uma criatura dele com Arc Lightning/Pyrotechnics (a divisão é perguntada),
//! manda primeiro uma divisão de soma errada (tem de voltar `rejected` com o
//! motivo) e depois uma válida; inverte toda ordem (Ponder, Brainstorm) e na
//! vidência manda a primeira carta ao fundo; paga cada mágica com a primeira
//! fonte manual enquanto houver.
//!
//! ```text
//! cargo test --release -p mtg-server --features forge-it --test forge_it_fase3 -- --nocapture --test-threads 1
//! ```
#![cfg(feature = "forge-it")]

use std::path::PathBuf;
use std::sync::mpsc::{sync_channel, SyncSender};
use std::time::{Duration, Instant};

use mtg_core::state::GameOutcome;
use mtg_server::forge::{run_partida_com_config, AssentoForge, ConfigForge, LinhaPonte, PedidoForge};
use mtg_server::human::{Resposta, MAX_RESPOSTAS_NA_FILA};
use mtg_server::protocol::{ChoiceOption, DetalheDaPergunta, ModoDaOrdem, Perspective, ServerFrame};

const TETO_PARTIDA: Duration = Duration::from_secs(300);

fn config() -> ConfigForge {
    let raiz = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..").join("..");
    ConfigForge::do_ambiente_em(&raiz).unwrap_or_else(|motivo| panic!("motor do Forge indisponível: {motivo}"))
}

fn linhas(cartas: &[(&str, u32)]) -> Vec<LinhaPonte> {
    cartas.iter().map(|(n, c)| LinhaPonte { name: (*n).to_string(), count: *c }).collect()
}

fn izzet() -> Vec<LinhaPonte> {
    linhas(&[
        ("Island", 11),
        ("Mountain", 11),
        ("Arc Lightning", 4),
        ("Pyrotechnics", 4),
        ("Ponder", 4),
        ("Brainstorm", 4),
        ("Preordain", 4),
        ("Magma Jet", 4),
        ("Serum Visions", 4),
        ("Lightning Bolt", 4),
        ("Gray Ogre", 4),
        ("Opt", 2),
    ])
}

fn verde() -> Vec<LinhaPonte> {
    linhas(&[
        ("Forest", 24),
        ("Llanowar Elves", 4),
        ("Grizzly Bears", 4),
        ("Runeclaw Bear", 4),
        ("Centaur Courser", 4),
        ("Trained Armodon", 4),
        ("Giant Spider", 4),
        ("Craw Wurm", 4),
        ("Giant Growth", 4),
        ("Rabid Bite", 4),
    ])
}

#[derive(Default)]
struct Fase3 {
    perguntas: usize,
    divisoes: usize,
    divisao_errada_mandada: Option<u64>,
    divisao_recusada: bool,
    divisoes_aceitas: usize,
    ordens: usize,
    videncias: usize,
    pagamentos_manuais: usize,
    recusas: Vec<String>,
    ultima_prioridade: Option<(String, usize)>,
    /// O seq da última divisão válida mandada: uma recusa nele é falha.
    divisao_valida_pendente: Option<u64>,
    /// Os alvos da divisão em aberto, para mandar a válida depois da recusa.
    alvos_da_divisao: Option<(u64, Vec<u32>)>,
}

impl Fase3 {
    fn reagir(&mut self, frame: &ServerFrame, fila: &SyncSender<Resposta>) {
        match frame {
            ServerFrame::Events { .. } => {
                self.ultima_prioridade = None;
                if self.divisao_valida_pendente.take().is_some() {
                    self.divisoes_aceitas += 1;
                }
            }
            ServerFrame::Rejected { seq, message } => {
                self.recusas.push(message.clone());
                assert_ne!(self.divisao_valida_pendente, Some(*seq), "a divisão válida foi recusada: {message}");
                if self.divisao_errada_mandada == Some(*seq) {
                    assert!(message.starts_with("a soma tem de dar"), "{message}");
                    self.divisao_recusada = true;
                    let (s, quantias) = self.alvos_da_divisao.take().expect("divisão em aberto");
                    self.divisao_valida_pendente = Some(s);
                    fila.send(Resposta::Divisao { seq: s, quantias }).unwrap();
                }
            }
            ServerFrame::Choice { seq, prompt, options, kind, detalhe, .. } => {
                self.perguntas += 1;
                assert!(self.perguntas < 3_000, "perguntas demais: laço");
                let r = self.decidir(*seq, prompt, kind.as_deref(), options, detalhe);
                fila.send(r).unwrap();
            }
            _ => {}
        }
    }

    fn decidir(
        &mut self,
        seq: u64,
        prompt: &str,
        kind: Option<&str>,
        options: &[ChoiceOption],
        detalhe: &DetalheDaPergunta,
    ) -> Resposta {
        let rotulo = |p: &str| options.iter().find(|o| o.label.starts_with(p)).map(|o| o.index);
        let escolha = |index: usize| Resposta::Escolha { seq, index };

        if let Some(d) = &detalhe.divide {
            self.divisoes += 1;
            // Válida: o mínimo em todos e a sobra no ÚLTIMO (o padrão enche o primeiro).
            let n = d.targets.len();
            let min = u32::try_from(d.min.max(0)).unwrap();
            let total = u32::try_from(d.total.max(0)).unwrap();
            let mut q = vec![min; n];
            // O Forge só pergunta com total >= alvos x mínimo; conta checada para
            // o teste falhar alto se isso mudar, em vez de dar a volta em release.
            let resto = u32::try_from(n - 1)
                .ok()
                .and_then(|outros| min.checked_mul(outros))
                .and_then(|minimos| total.checked_sub(minimos))
                .expect("total menor que o mínimo dos alvos");
            if let Some(ultimo) = q.last_mut() {
                *ultimo = resto;
            }
            if self.divisao_errada_mandada.is_none() {
                let mut errada = q.clone();
                errada[0] += 1;
                self.divisao_errada_mandada = Some(seq);
                self.alvos_da_divisao = Some((seq, q));
                return Resposta::Divisao { seq, quantias: errada };
            }
            self.divisao_valida_pendente = Some(seq);
            return Resposta::Divisao { seq, quantias: q };
        }
        if let Some(o) = &detalhe.order {
            let n = o.items.len();
            assert!(o.items.iter().all(|i| i.card.is_some()), "item sem carta: {o:?}");
            return match o.mode {
                ModoDaOrdem::Sequence => {
                    self.ordens += 1;
                    Resposta::Ordem { seq, topo: (0..n).rev().collect(), fundo: vec![] }
                }
                ModoDaOrdem::TopBottom => {
                    self.videncias += 1;
                    Resposta::Ordem { seq, topo: (1..n).rev().collect(), fundo: vec![0] }
                }
            };
        }
        if let Some(m) = &detalhe.mana {
            assert_eq!(kind, Some("payMana"));
            if let Some(&fonte) = m.sources.first() {
                self.pagamentos_manuais += 1;
                return escolha(fonte);
            }
            return escolha(m.auto.or(m.cancel).unwrap_or(0));
        }
        if kind == Some("targets") {
            let marcados = options.iter().filter(|o| o.label.starts_with("Remover alvo")).count();
            let oponente = options.iter().find(|o| o.players.contains(&1) && o.label.starts_with("Alvo:"));
            // Criatura alvo: `objects` = [fonte, alvo]; a do oponente pelo nome do deck verde.
            let criatura = options.iter().find(|o| {
                o.label.starts_with("Alvo: ") && o.objects.len() == 2 && verde().iter().any(|l| o.label.ends_with(&l.name))
            });
            let pick = match marcados {
                0 => oponente.or(criatura).map(|o| o.index),
                1 => criatura.map(|o| o.index).or_else(|| rotulo("Concluir")),
                _ => rotulo("Concluir"),
            };
            return escolha(pick.or_else(|| rotulo("Concluir")).unwrap_or(0));
        }
        if options[0].label == "Passar" {
            let preferidas = [
                "Jogar ",
                "Conjurar Arc Lightning",
                "Conjurar Pyrotechnics",
                "Conjurar Preordain",
                "Conjurar Magma Jet",
                "Conjurar Ponder",
                "Conjurar Brainstorm",
                "Conjurar Serum Visions",
                "Conjurar Opt",
                "Conjurar Lightning Bolt",
                "Conjurar Gray Ogre",
            ];
            let index = preferidas.iter().find_map(|p| rotulo(p)).unwrap_or(0);
            let label = options[index].label.clone();
            let vezes = match &self.ultima_prioridade {
                Some((anterior, n)) if *anterior == label => n + 1,
                _ => 1,
            };
            self.ultima_prioridade = Some((label, vezes));
            return escolha(if vezes >= 3 { 0 } else { index });
        }
        if prompt == "Declarar atacantes" {
            return escolha(rotulo("Atacar com tudo").unwrap_or(0));
        }
        if let Some(i) = rotulo("Concluir").or_else(|| rotulo("Ficar com a")) {
            return escolha(i);
        }
        let seguro = options
            .iter()
            .find(|o| !["Cancelar", "Desmarcar", "Mulligan", "Nenhum"].iter().any(|p| o.label.starts_with(p)))
            .map_or(0, |o| o.index);
        escolha(seguro)
    }
}

fn jogar(cfg: &ConfigForge, pedido: PedidoForge, roteiro: &mut Fase3) -> (Vec<ServerFrame>, Duration) {
    let (tx, mut rx) = tokio::sync::mpsc::channel::<ServerFrame>(4096);
    let (resp_tx, resp_rx) = sync_channel::<Resposta>(MAX_RESPOSTAS_NA_FILA);
    let cfg_da_thread = cfg.clone();
    let t0 = Instant::now();
    let partida = std::thread::spawn(move || {
        let fila = pedido.humano.map(|_| resp_rx);
        run_partida_com_config(&cfg_da_thread, &pedido, &tx, fila);
    });
    let mut frames = Vec::new();
    loop {
        match rx.try_recv() {
            Ok(frame) => {
                roteiro.reagir(&frame, &resp_tx);
                frames.push(frame);
            }
            Err(tokio::sync::mpsc::error::TryRecvError::Empty) => {
                assert!(t0.elapsed() < TETO_PARTIDA, "partida passou de {TETO_PARTIDA:?}");
                std::thread::sleep(Duration::from_millis(5));
            }
            Err(tokio::sync::mpsc::error::TryRecvError::Disconnected) => break,
        }
    }
    partida.join().expect("a thread da partida entrou em pânico");
    (frames, t0.elapsed())
}

#[test]
fn forge_dividir_ordenar_e_pagar_a_mao() {
    let cfg = config();
    let mut total = Fase3::default();
    for seed in [7u64, 3, 11] {
        let assentos = vec![
            AssentoForge { nome: "Você".into(), humano: true, cartas: izzet(), comandantes: Vec::new() },
            AssentoForge { nome: "Forge IA".into(), humano: false, cartas: verde(), comandantes: Vec::new() },
        ];
        let pedido = PedidoForge::montar(assentos, Perspective::Spectator, seed, false);
        let mut roteiro = Fase3::default();
        let (frames, duracao) = jogar(&cfg, pedido, &mut roteiro);
        let erros: Vec<&String> = frames
            .iter()
            .filter_map(|f| match f {
                ServerFrame::Error { message } => Some(message),
                _ => None,
            })
            .collect();
        assert!(erros.is_empty(), "seed {seed}: erro: {erros:?}");
        assert!(
            matches!(frames.last(), Some(ServerFrame::Done { outcome: GameOutcome::Winner(_), .. })),
            "seed {seed}: sem done com vencedor: {:?}",
            frames.last()
        );
        eprintln!(
            "seed {seed}: {} perguntas em {duracao:?} | dividir {} (aceitas {}, recusada {}), ordem {}, vidência {}, \
             pagamento manual {} | recusas {:?}",
            roteiro.perguntas,
            roteiro.divisoes,
            roteiro.divisoes_aceitas,
            roteiro.divisao_recusada,
            roteiro.ordens,
            roteiro.videncias,
            roteiro.pagamentos_manuais,
            roteiro.recusas
        );
        total.divisoes += roteiro.divisoes;
        total.divisoes_aceitas += roteiro.divisoes_aceitas;
        total.divisao_recusada |= roteiro.divisao_recusada;
        total.ordens += roteiro.ordens;
        total.videncias += roteiro.videncias;
        total.pagamentos_manuais += roteiro.pagamentos_manuais;
    }
    assert!(total.divisoes >= 1, "nenhuma divisão perguntada em 3 partidas");
    assert!(total.divisao_recusada, "a divisão de soma errada não voltou recusada");
    assert!(total.divisoes_aceitas >= 1, "nenhuma divisão válida aceita");
    assert!(total.ordens >= 1 && total.videncias >= 1, "ordem {} vidência {}", total.ordens, total.videncias);
    assert!(total.pagamentos_manuais >= 5, "pagamentos manuais: {}", total.pagamentos_manuais);
}
