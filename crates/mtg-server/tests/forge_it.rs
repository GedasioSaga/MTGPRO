#![allow(clippy::unwrap_used, clippy::expect_used)]
//! Partidas no motor do Forge com a JVM de verdade.
//!
//! - `forge_ia_x_ia`: critério de pronto da Fase 1 (`data/ponte-forge/
//!   plano-motor-forge.md`, seção 11) — três sementes, cada uma termina em
//!   `done` com vencedor, todo frame passa pelos tipos de `mtg_core::view`, e
//!   os eventos principais aparecem. Desde a Fase 2 os baralhos vão pelo
//!   `start` (os mesmos do antigo `--selftest`), não mais fixos na ponte.
//! - `forge_humano_roteirizado`: Fase 2 — um cliente roteirizado faz o papel
//!   do humano, lendo só os `ServerFrame` que a web leria e respondendo pela
//!   mesma fila (`Resposta`), até o `done`. 5 sementes x 2 pares de baralho.
//! - `forge_carta_desconhecida`: `start` com carta que o Forge não tem vira
//!   `Error` com a lista.
//!
//! Exige Java 17, o jar (`mvn package` em `tools/forge-ponte`) e o clone do
//! Forge, por isso fica atrás de feature:
//!
//! ```text
//! cargo test --release -p mtg-server --features forge-it --test forge_it -- --nocapture --test-threads 1
//! ```
//!
//! Os caminhos saem das mesmas variáveis do servidor (`MTG_JAVA`,
//! `MTG_FORGE_JAR`, `MTG_FORGE_ASSETS`, `MTG_FORGE_DIR`); sem elas, o jar
//! padrão é procurado a partir da raiz do repositório.
#![cfg(feature = "forge-it")]

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;
use std::sync::mpsc::{sync_channel, SyncSender};
use std::time::{Duration, Instant};

use mtg_core::event::Defender;
use mtg_core::ids::{ObjectId, PlayerId};
use mtg_core::state::GameOutcome;
use mtg_server::forge::fio::StartPonte;
use mtg_server::forge::{run_partida_com_config, AssentoForge, ConfigForge, LinhaPonte, PedidoForge};
use mtg_server::human::{Resposta, MAX_RESPOSTAS_NA_FILA};
use mtg_server::protocol::{ChoiceOption, Perspective, ServerFrame};

fn raiz_do_repo() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..").join("..")
}

fn config() -> ConfigForge {
    let cfg = ConfigForge::do_ambiente_em(&raiz_do_repo())
        .unwrap_or_else(|motivo| panic!("motor do Forge indisponível nesta máquina: {motivo}"));
    eprintln!("java={} jar={} assets={}", cfg.java.display(), cfg.jar.display(), cfg.assets.display());
    cfg
}

/// Os dois baralhos de 60 do contrato (`quadro-start.json`): "Vermelho" e
/// "Verde", os mesmos do `--selftest` da Fase 1.
fn baralhos() -> (Vec<LinhaPonte>, Vec<LinhaPonte>) {
    let start: StartPonte = serde_json::from_str(include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../tools/forge-ponte/src/test/resources/contrato/quadro-start.json"
    )))
    .unwrap();
    (start.seats[0].cards.clone(), start.seats[1].cards.clone())
}

fn assento(nome: &str, humano: bool, cartas: Vec<LinhaPonte>) -> AssentoForge {
    AssentoForge { nome: nome.to_string(), humano, cartas }
}

/// Teto de parede por partida: uma partida de duelo leva segundos; isto só
/// existe para o teste falhar em vez de pendurar a suíte.
const TETO_PARTIDA: Duration = Duration::from_secs(300);

/// Recebe frames até o canal fechar, respondendo cada `Choice` com
/// `responder`. O canal fecha quando `run_partida_com_config` volta.
fn jogar(
    cfg: &ConfigForge,
    pedido: PedidoForge,
    mut responder: impl FnMut(&ServerFrame, &SyncSender<Resposta>),
) -> (Vec<ServerFrame>, Duration, Option<Duration>) {
    let (tx, mut rx) = tokio::sync::mpsc::channel::<ServerFrame>(4096);
    let (resp_tx, resp_rx) = sync_channel::<Resposta>(MAX_RESPOSTAS_NA_FILA);
    let cfg_da_thread = cfg.clone();
    let t0 = Instant::now();
    let partida = std::thread::spawn(move || {
        let fila = pedido.humano.map(|_| resp_rx);
        run_partida_com_config(&cfg_da_thread, &pedido, &tx, fila.as_ref());
    });

    let mut frames = Vec::new();
    let mut ate_primeira_pergunta = None;
    loop {
        match rx.try_recv() {
            Ok(frame) => {
                if ate_primeira_pergunta.is_none() && matches!(frame, ServerFrame::Choice { .. }) {
                    ate_primeira_pergunta = Some(t0.elapsed());
                }
                responder(&frame, &resp_tx);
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
    (frames, t0.elapsed(), ate_primeira_pergunta)
}

fn erros(frames: &[ServerFrame]) -> Vec<&String> {
    frames
        .iter()
        .filter_map(|f| match f {
            ServerFrame::Error { message } => Some(message),
            _ => None,
        })
        .collect()
}

/// Os eventos que o critério de pronto exige ver ao menos uma vez.
const EVENTOS_EXIGIDOS: [&str; 8] = [
    "turnStart",
    "stepChange",
    "cardMoved",
    "spellCast",
    "attackersDeclared",
    "damageToPlayer",
    "lifeChanged",
    "gameOver",
];

#[test]
fn forge_ia_x_ia() {
    let cfg = config();
    let (vermelho, verde) = baralhos();
    let mut vistos: BTreeSet<String> = BTreeSet::new();
    for seed in [1u64, 2, 3] {
        let pedido = PedidoForge::montar(
            vec![assento("Vermelho", false, vermelho.clone()), assento("Verde", false, verde.clone())],
            Perspective::Spectator,
            seed,
        );
        let (frames, total, _) = jogar(&cfg, pedido, |_, _| {});
        let erros = erros(&frames);
        assert!(erros.is_empty(), "seed {seed}: a partida mandou erro: {erros:?}");

        let Some(ServerFrame::Init { players, seed: semente, view }) = frames.first() else {
            panic!("seed {seed}: o 1º frame não é init");
        };
        assert_eq!(*semente, seed);
        assert_eq!(players.len(), 2);
        assert_eq!(view.players.len(), 2);

        let Some(ServerFrame::Done { outcome, turns, duration_ms }) = frames.last() else {
            panic!("seed {seed}: o último frame não é done");
        };
        assert!(matches!(outcome, GameOutcome::Winner(_)), "seed {seed}: sem vencedor: {outcome:?}");

        let mut eventos = 0usize;
        for frame in &frames[1..frames.len() - 1] {
            let ServerFrame::Events { events, .. } = frame else {
                panic!("seed {seed}: frame fora de ordem entre init e done: {frame:?}");
            };
            eventos += events.len();
            for e in events {
                let v = serde_json::to_value(e).unwrap();
                vistos.insert(v["type"].as_str().unwrap().to_string());
            }
        }
        eprintln!(
            "seed {seed}: {outcome:?} em {turns} turnos | partida_forge={duration_ms}ms total={total:?} | \
             {} frames, {eventos} eventos",
            frames.len()
        );
    }

    for exigido in EVENTOS_EXIGIDOS {
        assert!(vistos.contains(exigido), "evento {exigido} não apareceu em 3 partidas; vistos: {vistos:?}");
    }
}

// ---------------------------------------------------------------------------
// Humano roteirizado
// ---------------------------------------------------------------------------

/// Um jogador simples que só enxerga o que a web enxerga: o `prompt` e os
/// rótulos/objetos/jogadores de cada opção. Política fixa e determinística:
/// joga terreno, conjura o que der, paga no automático, mira no oponente,
/// ataca com tudo, não bloqueia. Uma vez por partida monta o ataque e o
/// bloqueio PAR A PAR (`declareAttack`/`declareBlock`), o caminho que a mesa
/// usa ao clicar na carta — é o que prova que os ids do `view` voltam ao
/// Forge sem tradução.
struct Roteiro {
    assento: usize,
    oponente: usize,
    perguntas: usize,
    por_prompt: BTreeMap<String, usize>,
    /// Último rótulo escolhido numa prioridade e quantas vezes seguidas,
    /// sem evento no meio. Conjurar que o Forge desfaz (alvo ou custo que
    /// não fecha) voltaria à mesma pergunta para sempre; na 3ª, passa.
    ultima_prioridade: Option<(String, usize)>,
    ataques_par_a_par: usize,
    bloqueios_par_a_par: usize,
    /// O seq em que o par a par foi mandado: `rejected` nele cai no índice.
    par_a_par_pendente: Option<u64>,
    recusas: Vec<String>,
    avisos: Vec<String>,
}

impl Roteiro {
    fn novo(assento: usize) -> Roteiro {
        Roteiro {
            assento,
            oponente: 1 - assento,
            perguntas: 0,
            por_prompt: BTreeMap::new(),
            ultima_prioridade: None,
            ataques_par_a_par: 0,
            bloqueios_par_a_par: 0,
            par_a_par_pendente: None,
            recusas: Vec::new(),
            avisos: Vec::new(),
        }
    }

    fn reagir(&mut self, frame: &ServerFrame, fila: &SyncSender<Resposta>) {
        match frame {
            ServerFrame::Events { .. } => self.ultima_prioridade = None,
            ServerFrame::Notice { message, .. } => self.avisos.push(message.clone()),
            ServerFrame::Rejected { seq, message } => {
                self.recusas.push(message.clone());
                // O par a par não pegou: a mesma pergunta continua aberta, e
                // o roteiro responde pelo cardápio (índice 0 = não atacar /
                // não bloquear).
                if self.par_a_par_pendente == Some(*seq) {
                    self.par_a_par_pendente = None;
                    fila.send(Resposta::Escolha { seq: *seq, index: 0 }).unwrap();
                }
            }
            ServerFrame::Choice { seq, player, prompt, options, .. } => {
                assert_eq!(*player, self.assento, "pergunta para o assento errado");
                assert!(!options.is_empty(), "pergunta sem opção: {prompt}");
                self.perguntas += 1;
                assert!(self.perguntas < 3_000, "perguntas demais: o roteiro entrou em laço");
                let chave = prompt.lines().last().unwrap_or("").to_string();
                *self.por_prompt.entry(chave).or_default() += 1;
                let resposta = self.decidir(*seq, prompt, options);
                fila.send(resposta).unwrap();
            }
            _ => {}
        }
    }

    fn decidir(&mut self, seq: u64, prompt: &str, options: &[ChoiceOption]) -> Resposta {
        let rotulo = |prefixo: &str| options.iter().find(|o| o.label.starts_with(prefixo)).map(|o| o.index);
        let escolha = |index: usize| Resposta::Escolha { seq, index };

        if prompt == "Declarar atacantes" {
            let um = options.iter().find(|o| o.label.starts_with("Atacar com ") && o.label != "Atacar com tudo");
            if let (Some(opcao), 0) = (um, self.ataques_par_a_par) {
                self.ataques_par_a_par += 1;
                self.par_a_par_pendente = Some(seq);
                let alvo = Defender::Player(PlayerId(u8::try_from(self.oponente).unwrap()));
                return Resposta::Ataque { seq, assignments: vec![(ObjectId(opcao.objects[0]), alvo)] };
            }
            return escolha(rotulo("Atacar com tudo").unwrap_or(0));
        }
        if prompt == "Declarar bloqueadores" {
            let par = options.iter().find(|o| o.label.starts_with("Bloquear ") && o.objects.len() == 2);
            if let (Some(opcao), 0) = (par, self.bloqueios_par_a_par) {
                self.bloqueios_par_a_par += 1;
                self.par_a_par_pendente = Some(seq);
                // `objects` = [bloqueador, atacante] (`fase0-ponte.md`, seção 7).
                let assignments = vec![(ObjectId(opcao.objects[0]), ObjectId(opcao.objects[1]))];
                return Resposta::Bloqueio { seq, assignments };
            }
            return escolha(0);
        }
        if options[0].label == "Passar" {
            let index = rotulo("Jogar ").or_else(|| rotulo("Conjurar ")).unwrap_or(0);
            let label = options[index].label.clone();
            let vezes = match &self.ultima_prioridade {
                Some((anterior, n)) if *anterior == label => n + 1,
                _ => 1,
            };
            self.ultima_prioridade = Some((label, vezes));
            return escolha(if vezes >= 3 { 0 } else { index });
        }
        if let Some(i) = rotulo("Concluir").or_else(|| rotulo("Pagar automaticamente")).or_else(|| rotulo("Ficar com a")) {
            return escolha(i);
        }
        if let Some(o) = options.iter().find(|o| o.players.contains(&self.oponente)) {
            return escolha(o.index);
        }
        let seguro = options
            .iter()
            .find(|o| !["Cancelar", "Desmarcar", "Mulligan", "Nenhum"].iter().any(|p| o.label.starts_with(p)))
            .map_or(0, |o| o.index);
        escolha(seguro)
    }
}

/// No mulligan, o `view` que precede a pergunta mostra a mão do humano com
/// nome e a do oponente sem: a transmissão é a do assento humano.
fn conferir_redacao(frames: &[ServerFrame], humano: usize) -> Result<(), String> {
    let primeira = frames
        .iter()
        .position(|f| matches!(f, ServerFrame::Choice { prompt, .. } if prompt.starts_with("Ficar com esta")))
        .ok_or("sem pergunta de mulligan")?;
    let view = frames[..primeira]
        .iter()
        .rev()
        .find_map(|f| match f {
            ServerFrame::Init { view, .. } | ServerFrame::Events { view, .. } => Some(view),
            _ => None,
        })
        .ok_or("nenhum view antes da 1ª pergunta")?;
    let nome = |id: &ObjectId| view.cards.iter().find(|c| c.id == *id).and_then(|c| c.name.clone());
    let minha = &view.hands[humano];
    if minha.is_empty() || minha.iter().any(|id| nome(id).is_none()) {
        return Err(format!("mão do humano vazia ou oculta: {minha:?}"));
    }
    let dele = &view.hands[1 - humano];
    if dele.iter().any(|id| nome(id).is_some()) {
        return Err("a mão do oponente veio aberta para o humano".to_string());
    }
    Ok(())
}

#[test]
fn forge_humano_roteirizado() {
    let cfg = config();
    let (vermelho, verde) = baralhos();
    let pares = [("vermelho x IA verde", &vermelho, &verde, 0usize), ("verde x IA vermelho", &verde, &vermelho, 1)];
    let mut total_par_a_par = (0usize, 0usize);
    for (nome, do_humano, da_ia, assento_humano) in pares {
        for seed in 1u64..=5 {
            let humano = assento("Você", true, do_humano.clone());
            let ia = assento("Forge IA", false, da_ia.clone());
            let assentos = if assento_humano == 0 { vec![humano, ia] } else { vec![ia, humano] };
            let pedido = PedidoForge::montar(assentos, Perspective::Spectator, seed);
            assert_eq!(pedido.humano, Some(assento_humano));

            let mut roteiro = Roteiro::novo(assento_humano);
            let (frames, total, primeira) = jogar(&cfg, pedido, |f, fila| roteiro.reagir(f, fila));
            let erros = erros(&frames);
            assert!(erros.is_empty(), "{nome} seed {seed}: erro: {erros:?}");
            assert!(matches!(frames.first(), Some(ServerFrame::Init { .. })), "{nome} seed {seed}: o 1º frame não é init");
            conferir_redacao(&frames, assento_humano).unwrap_or_else(|e| panic!("{nome} seed {seed}: {e}"));
            let Some(ServerFrame::Done { outcome, turns, .. }) = frames.last() else {
                panic!("{nome} seed {seed}: o último frame não é done");
            };
            assert!(roteiro.perguntas > 0, "{nome} seed {seed}: nenhuma pergunta ao humano");
            total_par_a_par.0 += roteiro.ataques_par_a_par;
            total_par_a_par.1 += roteiro.bloqueios_par_a_par;
            eprintln!(
                "{nome} seed {seed}: {outcome:?} em {turns} turnos | total={total:?} 1a_pergunta={primeira:?} | \
                 {} perguntas, par a par atk={} blk={}, {} recusas {:?}, avisos {:?} | {:?}",
                roteiro.perguntas,
                roteiro.ataques_par_a_par,
                roteiro.bloqueios_par_a_par,
                roteiro.recusas.len(),
                roteiro.recusas,
                roteiro.avisos,
                roteiro.por_prompt
            );
        }
    }
    assert!(total_par_a_par.0 > 0, "nenhum ataque par a par em 10 partidas");
    assert!(total_par_a_par.1 > 0, "nenhum bloqueio par a par em 10 partidas");
}

#[test]
fn forge_carta_desconhecida() {
    let cfg = config();
    let (mut vermelho, verde) = baralhos();
    vermelho.push(LinhaPonte { name: "Raio Falso Que Nao Existe".to_string(), count: 2 });
    let pedido = PedidoForge::montar(
        vec![assento("Você", true, vermelho), assento("Forge IA", false, verde)],
        Perspective::Player0,
        1,
    );
    let (frames, total, _) = jogar(&cfg, pedido, |_, _| {});
    let [ServerFrame::Error { message }] = frames.as_slice() else {
        panic!("esperava um Error só: {frames:?}");
    };
    eprintln!("carta desconhecida em {total:?}: {message}");
    assert!(message.contains("1 carta(s)") && message.contains("Raio Falso Que Nao Existe"), "{message}");
}
