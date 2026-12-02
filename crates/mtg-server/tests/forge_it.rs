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
//! - `forge_commander_quatro_bots` e `forge_commander_humano_x_tres_ia`:
//!   Fase 4 — Commander de 4 até o `done`, com eliminação no meio da partida;
//!   o segundo com o humano no assento de índice 2, por roteiro.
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
use mtg_core::view::MatchEvent;
use mtg_core::zone::ZoneKind;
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
    AssentoForge { nome: nome.to_string(), humano, cartas, comandantes: Vec::new() }
}

/// Os dois decks de Commander do catálogo (`mtg_cards::commander_decks`), por
/// nome: (biblioteca de 99, comandante).
fn decks_de_commander() -> Vec<(Vec<LinhaPonte>, String)> {
    mtg_cards::commander_decks()
        .into_iter()
        .map(|d| {
            let cartas = d.cards.iter().map(|(n, c)| LinhaPonte { name: n.clone(), count: u32::from(*c) }).collect();
            (cartas, d.commander.expect("deck de Commander sem comandante"))
        })
        .collect()
}

/// Uma mesa de Commander de `n` assentos alternando os dois decks do
/// catálogo; `humano` é o assento do humano, se houver.
fn mesa_de_commander(n: usize, humano: Option<usize>) -> Vec<AssentoForge> {
    let decks = decks_de_commander();
    (0..n)
        .map(|i| {
            let (cartas, comandante) = decks[i % decks.len()].clone();
            let nome = if humano == Some(i) { "Você".to_string() } else { format!("Forge {}", i + 1) };
            AssentoForge { nome, humano: humano == Some(i), cartas, comandantes: vec![comandante] }
        })
        .collect()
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
        run_partida_com_config(&cfg_da_thread, &pedido, &tx, fila);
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
            false,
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

        let Some(ServerFrame::Done { outcome, turns, duration_ms, .. }) = frames.last() else {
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
///
/// Numa mesa de 3-4 (`espalhar`), TODO ataque vai par a par, cada criatura
/// num oponente diferente em rodízio (o caso que só o par a par expressa), e
/// o comandante é conjurado antes de qualquer outra mágica.
struct Roteiro {
    assento: usize,
    oponente: usize,
    perguntas: usize,
    espalhar: bool,
    /// "Conjurar <comandante>" vence os outros "Conjurar".
    comandante: Option<String>,
    /// Ataques par a par com criaturas em 2+ defensores diferentes.
    ataques_espalhados: usize,
    /// Quantas prioridades ofereceram "Conjurar <comandante>", e quantas o roteiro escolheu.
    comandante_oferecido: usize,
    comandante_escolhido: usize,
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
            // Duelo: o outro assento. Na mesa de 3-4 (`espalhar`) não é usado.
            oponente: usize::from(assento == 0),
            perguntas: 0,
            espalhar: false,
            comandante: None,
            ataques_espalhados: 0,
            comandante_oferecido: 0,
            comandante_escolhido: 0,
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

    /// Mesa de 3-4: o humano no `assento`, `comandante` conjurado primeiro.
    fn na_mesa(assento: usize, comandante: &str) -> Roteiro {
        Roteiro { espalhar: true, comandante: Some(comandante.to_string()), ..Roteiro::novo(assento) }
    }

    /// Cada criatura que o cardápio oferece contra um jogador, num oponente
    /// diferente em rodízio. `None` sem criatura apta.
    fn ataque_espalhado(&mut self, seq: u64, options: &[ChoiceOption]) -> Option<Resposta> {
        let mut alvos: BTreeMap<u32, Vec<usize>> = BTreeMap::new();
        for o in options {
            if o.label.starts_with("Atacar ") && !o.label.ends_with(" com tudo") {
                if let ([criatura], [defensor]) = (o.objects.as_slice(), o.players.as_slice()) {
                    alvos.entry(*criatura).or_default().push(*defensor);
                }
            }
        }
        let rodizio: Vec<usize> = alvos.values().flatten().copied().collect::<BTreeSet<_>>().into_iter().collect();
        let pares: Vec<(u32, usize)> = alvos
            .iter()
            .enumerate()
            .map(|(i, (criatura, possiveis))| {
                let preferido = rodizio[i % rodizio.len()];
                (*criatura, if possiveis.contains(&preferido) { preferido } else { possiveis[0] })
            })
            .collect();
        if pares.is_empty() {
            return None;
        }
        if pares.iter().map(|(_, d)| *d).collect::<BTreeSet<_>>().len() >= 2 {
            self.ataques_espalhados += 1;
        }
        let assignments: Vec<(ObjectId, Defender)> = pares
            .into_iter()
            .map(|(criatura, d)| (ObjectId(criatura), Defender::Player(PlayerId(u8::try_from(d).unwrap()))))
            .collect();
        self.ataques_par_a_par += 1;
        self.par_a_par_pendente = Some(seq);
        Some(Resposta::Ataque { seq, assignments })
    }

    fn decidir(&mut self, seq: u64, prompt: &str, options: &[ChoiceOption]) -> Resposta {
        let rotulo = |prefixo: &str| options.iter().find(|o| o.label.starts_with(prefixo)).map(|o| o.index);
        let escolha = |index: usize| Resposta::Escolha { seq, index };

        if prompt == "Declarar atacantes" && self.espalhar {
            return self.ataque_espalhado(seq, options).unwrap_or(escolha(0));
        }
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
            let do_comandante = self.comandante.as_ref().and_then(|c| rotulo(&format!("Conjurar {c}")));
            self.comandante_oferecido += usize::from(do_comandante.is_some());
            let index = rotulo("Jogar ").or(do_comandante).or_else(|| rotulo("Conjurar ")).unwrap_or(0);
            self.comandante_escolhido += usize::from(do_comandante == Some(index));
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
        let oponente = |o: &&ChoiceOption| {
            if self.espalhar {
                o.players.iter().any(|p| *p != self.assento)
            } else {
                o.players.contains(&self.oponente)
            }
        };
        if let Some(o) = options.iter().find(oponente) {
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
    for (assento, mao) in view.hands.iter().enumerate().filter(|(a, _)| *a != humano) {
        if mao.iter().any(|id| nome(id).is_some()) {
            return Err(format!("a mão do assento {assento} veio aberta para o humano"));
        }
    }
    Ok(())
}

/// Os `PlayerLost` de uma partida, com a partida ainda andando (`Ongoing`)
/// ou não, na ordem em que saíram.
fn eliminacoes(frames: &[ServerFrame]) -> Vec<(u8, bool)> {
    frames
        .iter()
        .filter_map(|f| match f {
            ServerFrame::Events { events, view } => Some((events, view)),
            _ => None,
        })
        .flat_map(|(events, view)| {
            events.iter().filter_map(move |e| match e {
                MatchEvent::PlayerLost { player, .. } => Some((player.0, view.outcome == GameOutcome::Ongoing)),
                _ => None,
            })
        })
        .collect()
}

/// O que toda partida de Commander de N tem de mostrar: N assentos do `init`
/// ao fim, vida 40, um comandante por zona de comando no começo, um
/// vencedor, e cada perdedor com o seu `PlayerLost` (os de antes do último
/// com a partida ainda andando: a mesa risca o assento na hora).
fn conferir_commander(frames: &[ServerFrame], n: usize, rotulo: &str) -> (PlayerId, usize) {
    let erros = erros(frames);
    assert!(erros.is_empty(), "{rotulo}: erro: {erros:?}");
    let Some(ServerFrame::Init { players, view, .. }) = frames.first() else { panic!("{rotulo}: o 1º frame não é init") };
    assert_eq!((players.len(), view.players.len()), (n, n), "{rotulo}");
    assert!(view.players.iter().all(|p| p.life == 40), "{rotulo}: Commander começa com 40");
    let comecou = frames.iter().find_map(|f| match f {
        ServerFrame::Events { view, .. } if view.command.iter().all(|z| z.len() == 1) => Some(view),
        _ => None,
    });
    let comecou = comecou.unwrap_or_else(|| panic!("{rotulo}: nunca houve um comandante em cada zona de comando"));
    assert!(comecou.cards.iter().filter(|c| c.is_commander).all(|c| c.commander_tax == Some(0)));
    for f in frames {
        if let ServerFrame::Events { view, .. } = f {
            assert_eq!(view.players.len(), n, "{rotulo}: quem saiu continua no view");
        }
    }
    let Some(ServerFrame::Done { outcome: GameOutcome::Winner(vencedor), .. }) = frames.last() else {
        panic!("{rotulo}: o último frame não é done com vencedor: {:?}", frames.last());
    };
    let perdas = eliminacoes(frames);
    let perdedores: BTreeSet<u8> = perdas.iter().map(|(p, _)| *p).collect();
    let esperados: BTreeSet<u8> = (0..n).filter_map(|a| u8::try_from(a).ok()).filter(|a| *a != vencedor.0).collect();
    assert_eq!(perdedores, esperados, "{rotulo}: um PlayerLost por perdedor ({perdas:?})");
    assert_eq!(perdas.len(), n - 1, "{rotulo}: PlayerLost repetido: {perdas:?}");
    let no_meio = perdas.iter().filter(|(_, andando)| *andando).count();
    assert!(no_meio >= n.saturating_sub(2), "{rotulo}: só {no_meio} eliminação(ões) com a partida andando: {perdas:?}");
    (*vencedor, no_meio)
}

/// Fase 4: Commander de 4 bots do Forge até o `done`, com os dois decks de
/// Commander do catálogo.
#[test]
fn forge_commander_quatro_bots() {
    let cfg = config();
    for seed in [7u64, 8] {
        let pedido = PedidoForge::montar(mesa_de_commander(4, None), Perspective::Spectator, seed, true);
        assert_eq!(pedido.start.format, "commander");
        let (frames, total, _) = jogar(&cfg, pedido, |_, _| {});
        let (vencedor, no_meio) = conferir_commander(&frames, 4, &format!("4 bots seed {seed}"));
        let Some(ServerFrame::Done { turns, duration_ms, .. }) = frames.last() else { unreachable!() };
        let imposto = frames.iter().any(|f| {
            matches!(f, ServerFrame::Events { view, .. } if view.cards.iter().any(|c| c.commander_tax.is_some_and(|t| t > 0)))
        });
        eprintln!(
            "commander 4 bots seed {seed}: vencedor {vencedor:?} em {turns} turnos | partida_forge={duration_ms}ms \
             total={total:?} | {} frames, {no_meio} eliminação(ões) no meio, imposto visto={imposto}",
            frames.len()
        );
    }
}

/// Fase 4: você (assento 2 de 4, índice 2) contra 3 IAs do Forge, por roteiro:
/// conjura o comandante, ataca espalhando as criaturas pelos oponentes (par a
/// par), mira em oponente, e a partida vai até o `done`. Prova também que o
/// humano só vê a própria mão numa mesa de 4.
#[test]
fn forge_commander_humano_x_tres_ia() {
    let cfg = config();
    let humano = 2usize;
    let mesa = mesa_de_commander(4, Some(humano));
    let comandante = mesa[humano].comandantes[0].clone();
    let pedido = PedidoForge::montar(mesa, Perspective::Spectator, 11, true);
    assert_eq!(pedido.humano, Some(humano));
    assert_eq!(pedido.start.observer.as_deref(), Some("2"));

    let mut roteiro = Roteiro::na_mesa(humano, &comandante);
    let (frames, total, primeira) = jogar(&cfg, pedido, |f, fila| roteiro.reagir(f, fila));
    let (vencedor, no_meio) = conferir_commander(&frames, 4, "humano x 3 IA");
    conferir_redacao(&frames, humano).unwrap_or_else(|e| panic!("humano x 3 IA: {e}"));
    assert!(roteiro.perguntas > 0, "nenhuma pergunta ao humano");
    assert!(roteiro.ataques_espalhados > 0, "nenhum ataque espalhado por 2+ oponentes");

    // O comandante do humano saiu da zona de comando (foi conjurado) ao menos
    // uma vez. O id sai de qualquer `view` (na zona de comando ele está em
    // todos); o `view` do frame do próprio `CardMoved` pode não tê-lo, porque
    // a mágica sendo conjurada ainda não está na pilha do Forge.
    let do_humano: BTreeSet<ObjectId> = frames
        .iter()
        .filter_map(|f| match f {
            ServerFrame::Events { view, .. } => Some(view),
            _ => None,
        })
        .flat_map(|v| v.cards.iter().filter(|c| c.is_commander && usize::from(c.owner.0) == humano).map(|c| c.id))
        .collect();
    assert_eq!(do_humano.len(), 1, "o humano tem um comandante: {do_humano:?}");
    let lancou = frames.iter().any(|f| match f {
        ServerFrame::Events { events, .. } => events
            .iter()
            .any(|e| matches!(e, MatchEvent::CardMoved { card, from: ZoneKind::Command, .. } if do_humano.contains(card))),
        _ => false,
    });
    assert!(
        lancou,
        "o comandante do humano nunca saiu da zona de comando (oferecido {}x, escolhido {}x, recusas {:?}) | {:?}",
        roteiro.comandante_oferecido,
        roteiro.comandante_escolhido,
        roteiro.recusas,
        roteiro.por_prompt
    );

    // Relançado da zona de comando: o imposto aparece no `view` (em mana).
    let imposto = frames
        .iter()
        .filter_map(|f| match f {
            ServerFrame::Events { view, .. } => Some(view),
            _ => None,
        })
        .flat_map(|v| v.cards.iter().filter(|c| do_humano.contains(&c.id)).filter_map(|c| c.commander_tax))
        .max()
        .unwrap_or(0);
    assert!(
        roteiro.comandante_escolhido < 2 || imposto >= 2,
        "conjurou o comandante {}x e o imposto nunca passou de {imposto}",
        roteiro.comandante_escolhido
    );

    let Some(ServerFrame::Done { turns, duration_ms, .. }) = frames.last() else { unreachable!() };
    eprintln!(
        "commander humano x 3 IA: imposto máx do comandante {imposto} | vencedor {vencedor:?} em {turns} turnos | \
         partida_forge={duration_ms}ms total={total:?} \
         1a_pergunta={primeira:?} | {} perguntas, ataques par a par {} (espalhados {}), {} recusas {:?}, avisos {:?}, \
         {no_meio} eliminação(ões) no meio | {:?}",
        roteiro.perguntas,
        roteiro.ataques_par_a_par,
        roteiro.ataques_espalhados,
        roteiro.recusas.len(),
        roteiro.recusas,
        roteiro.avisos,
        roteiro.por_prompt
    );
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
            let pedido = PedidoForge::montar(assentos, Perspective::Spectator, seed, false);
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
        false,
    );
    let (frames, total, _) = jogar(&cfg, pedido, |_, _| {});
    let [ServerFrame::Error { message }] = frames.as_slice() else {
        panic!("esperava um Error só: {frames:?}");
    };
    eprintln!("carta desconhecida em {total:?}: {message}");
    assert!(message.contains("1 carta(s)") && message.contains("Raio Falso Que Nao Existe"), "{message}");
}
