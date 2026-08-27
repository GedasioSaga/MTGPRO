//! O assento do usuário: um `Agent` cujo `decide` bloqueia esperando o
//! WebSocket em vez de calcular.
//!
//! # Por que isto é barato
//!
//! `Agent::decide` é **síncrono** (`engine/mod.rs:63`) e `run_table_blocking`
//! roda dentro de `tokio::task::spawn_blocking` — thread própria, fora do
//! executor async. Então bloquear aqui não trava o runtime: trava só a thread
//! que já era dedicada a esta partida. Nenhuma linha de `mtg-core` muda, e o
//! motor não ganha dependência de rede.
//!
//! # As três coisas que dão errado se ninguém cuidar
//!
//! 1. **Afogar o jogador.** O motor pede decisão a cada passagem de
//!    prioridade — dezenas de vezes por turno. Perguntar sempre torna jogar
//!    insuportável. Ver `vale_perguntar`.
//! 2. **Pendurar a thread.** `recv` sem teto segura a thread para sempre se o
//!    socket morrer. Aqui todo espera tem prazo, e o prazo é calculado UMA vez
//!    (não reiniciado a cada mensagem), senão um cliente hostil mandando lixo
//!    em laço prenderia a partida indefinidamente.
//! 3. **Resposta atrasada virar resposta errada.** Uma resposta que chega
//!    depois do limite ficaria no canal e seria consumida pela pergunta
//!    seguinte. Daí o `seq`: o agente só aceita o número da pergunta em
//!    aberto e descarta o resto.
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::time::{Duration, Instant};

use mtg_core::engine::{Agent, Game};
use mtg_core::ids::ObjectId;
use mtg_core::state::GameOutcome;
use mtg_core::{Action, Request, TargetChoice};
use tokio::sync::mpsc::Sender;
use tracing::warn;

use crate::protocol::{ChoiceOption, ServerFrame};

/// Quanto o servidor espera antes de decidir sozinho por um bot.
///
/// Generoso de propósito: o custo de esperar demais é o jogador achar o jogo
/// lento; o custo de esperar de menos é o jogo JOGAR POR ELE, que é pior. Não
/// é configurável ainda — quando for, o teto continua existindo, porque sem
/// teto nenhum uma aba fechada segura a thread da partida para sempre.
pub const LIMITE_PADRAO: Duration = Duration::from_secs(120);

/// A resposta do humano, já validada como número.
#[derive(Debug, Clone, Copy)]
pub struct Resposta {
    pub seq: u64,
    pub index: usize,
}

/// O que `routes.rs` entrega a `sim` para ligar um assento ao socket.
///
/// Vive fora de `TableRequest` porque `Receiver` não é `Clone` nem `Debug`, e
/// `TableRequest` é as duas coisas — enfiá-lo lá dentro obrigaria a tirar os
/// derives de um tipo que os testes usam bastante.
pub struct LigacaoHumana {
    /// Índice do assento na mesa, não `PlayerId`. É o mesmo índice de
    /// `TableRequest::seats`.
    pub assento: usize,
    pub respostas: Receiver<Resposta>,
}

/// Assento do usuário.
pub struct HumanAgent {
    rotulo: String,
    assento: usize,
    saida: Sender<ServerFrame>,
    respostas: Receiver<Resposta>,
    /// Quem decide quando o humano não responde: desconexão, aba fechada,
    /// tempo esgotado. Sem isto a partida travava e nem os OUTROS jogadores
    /// conseguiam terminar.
    reserva: Box<dyn Agent>,
    limite: Duration,
    seq: u64,
    /// A última situação em que o jogador escolheu PASSAR. Ver `mesma_cena`.
    passou_em: Option<Cena>,
}

/// Uma "cena": tudo que precisa mudar para valer a pena perguntar de novo.
///
/// O motor pede prioridade a cada passo de cada turno. Se o jogador acabou de
/// passar e nada mudou desde então, reperguntar é ruído — e foi ruído medido:
/// 64 perguntas em 14 turnos numa mesa de quatro, a maioria repetindo
/// "Passar / Ativar Merfolk Looter" passo após passo.
///
/// O que entra na chave é o que decide se ele mudaria de ideia: o turno e o
/// passo (mudou de fase, pode querer agir), o tamanho da pilha (alguém
/// conjurou algo — responder é justamente o momento), e os próprios rótulos
/// (ganhou uma opção nova). Qualquer um diferente, pergunta de novo.
///
/// NÃO é a mesma coisa que "passar sempre": é lembrar UMA decisão que o
/// jogador já tomou, na cena exata em que ele a tomou. Um sistema de *stops*
/// de verdade (MTGO) deixa ele escolher as fases em que quer ser parado mesmo
/// sem nada ter mudado; isto é o degrau anterior, e o lugar onde aquilo vai
/// morar quando existir.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Cena {
    turno: u32,
    passo: mtg_core::event::Step,
    pilha: usize,
    rotulos: Vec<String>,
}

impl HumanAgent {
    pub fn new(
        rotulo: impl Into<String>,
        assento: usize,
        saida: Sender<ServerFrame>,
        respostas: Receiver<Resposta>,
        reserva: Box<dyn Agent>,
    ) -> HumanAgent {
        HumanAgent {
            rotulo: rotulo.into(),
            assento,
            saida,
            respostas,
            reserva,
            limite: LIMITE_PADRAO,
            seq: 0,
            passou_em: None,
        }
    }

    /// Espera a resposta desta pergunta, descartando as que não são dela.
    ///
    /// O prazo é calculado UMA vez: `recv_timeout` num laço reiniciaria a
    /// contagem a cada mensagem, e um cliente mandando `seq` errado em laço
    /// prenderia a thread para sempre. Aqui o pior caso é `limite`, não
    /// importa quanto lixo chegue.
    fn esperar(&self, seq: u64, opcoes: usize) -> Option<usize> {
        let prazo = Instant::now() + self.limite;
        loop {
            let resta = prazo.saturating_duration_since(Instant::now());
            if resta.is_zero() {
                return None;
            }
            match self.respostas.recv_timeout(resta) {
                Ok(r) if r.seq == seq && r.index < opcoes => return Some(r.index),
                // Índice fora da faixa ou pergunta velha: descarta e segue
                // esperando o que serve. Cliente é entrada hostil, não fonte
                // de verdade — mesma regra que `SeededBot` já aplica ao nome
                // do bot.
                Ok(_) => continue,
                Err(RecvTimeoutError::Timeout) => return None,
                // O canal fechou: o socket morreu e ninguém mais vai
                // responder. Esperar o prazo inteiro aqui seria só atraso.
                Err(RecvTimeoutError::Disconnected) => return None,
            }
        }
    }
}

impl Agent for HumanAgent {
    fn name(&self) -> &str {
        &self.rotulo
    }

    fn decide(&mut self, game: &Game, request: &Request, legal: &[Action]) -> Action {
        if !vale_perguntar(legal) {
            return legal.first().cloned().unwrap_or(Action::PassPriority);
        }

        self.seq = self.seq.wrapping_add(1);
        let seq = self.seq;
        // Rótulos repetidos são DOBRADOS num só. Três Mountains na mão geram
        // três `PlayLand` distintos, e a tela mostrava três botões lendo
        // "Jogar Mountain" — escolha sem diferença, que é ruído puro. O
        // `index` guardado é o da PRIMEIRA, e continua sendo posição na
        // `legal` original, então a validação de faixa não muda.
        //
        // A chave de dobra NÃO é só o rótulo: é `(rótulo, alvos_de(ação))`.
        // Rótulo sozinho dobrava demais — três Stone Rain contra três
        // Mountains geravam três `CastSpell` com rótulo IDÊNTICO ("Conjurar
        // Stone Rain em Mountain"), porque `detalhe` nomeia o alvo pelo NOME
        // da carta, não pelo objeto. Duas dessas eram descartadas e o
        // jogador nunca via a escolha de qual Mountain destruir — apesar de
        // destruir uma ou outra NÃO dar no mesmo (uma pode estar virada, ser
        // a única fonte de uma cor). `alvos_de` (abaixo) só entra na chave
        // para `CastSpell`/`ActivateAbility` e só considera os ALVOS
        // escolhidos — não a fonte — então conjurar a cópia A ou a cópia B
        // do mesmo feitiço no MESMO alvo continua dobrando (são de fato
        // intercambiáveis), e jogar a Mountain A ou a B continua dobrando
        // (não têm alvo). Só quando o alvo em si difere é que a chave
        // difere.
        let mut vistos: Vec<(String, Vec<u32>)> = Vec::new();
        let mut opcoes: Vec<ChoiceOption> = Vec::with_capacity(legal.len());
        for (index, acao) in legal.iter().enumerate() {
            let label = rotular(game, acao);
            let chave = (label.clone(), alvos_de(acao));
            if vistos.iter().any(|v| v == &chave) {
                continue;
            }
            vistos.push(chave);
            opcoes.push(ChoiceOption { index, label, objects: objetos_de(acao) });
        }
        // Dobrar pode ter deixado uma opção só — três Mountains e nada mais
        // não é escolha. Nesse caso segue sozinho, mesma regra de
        // `vale_perguntar`, só que aplicada depois de saber os rótulos.
        if opcoes.len() <= 1 {
            return legal.first().cloned().unwrap_or(Action::PassPriority);
        }
        // Sobreviventes com o MESMO rótulo ainda são possíveis: dois alvos
        // diferentes podem ter o mesmo nome (duas Mountains). O clique já
        // resolve — `objects` aponta o alvo certo — mas quem lê a lista de
        // texto via não vê diferença nenhuma entre botões idênticos.
        // Numera as cópias na ordem em que aparecem para desempatar o texto
        // também.
        let mut ocorrencias: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
        for o in &opcoes {
            *ocorrencias.entry(o.label.clone()).or_insert(0) += 1;
        }
        let mut vistas_ate_agora: std::collections::HashMap<String, usize> =
            std::collections::HashMap::new();
        for o in &mut opcoes {
            if ocorrencias.get(&o.label).copied().unwrap_or(0) > 1 {
                let n = vistas_ate_agora.entry(o.label.clone()).or_insert(0);
                *n += 1;
                o.label = format!("{} ({})", o.label, n);
            }
        }

        let cena = Cena {
            turno: game.state.turn,
            passo: game.state.step,
            pilha: game.state.stack.len(),
            rotulos: opcoes.iter().map(|o| o.label.clone()).collect(),
        };
        // Ele já passou nesta cena exata. Reperguntar seria pedir a mesma
        // decisão duas vezes sem nada ter mudado no meio.
        if self.passou_em.as_ref() == Some(&cena) {
            if let Some(passar) = legal.iter().find(|a| a.is_pass()) {
                return passar.clone();
            }
        }

        let quadro = ServerFrame::Choice {
            seq,
            player: self.assento,
            prompt: perguntar(request),
            options: opcoes,
            timeout_ms: self.limite.as_millis() as u64,
        };
        if self.saida.blocking_send(quadro).is_err() {
            warn!("humano desconectado antes da pergunta; a reserva decide");
            return self.reserva.decide(game, request, legal);
        }

        match self.esperar(seq, legal.len()) {
            Some(i) => {
                let escolha = legal[i].clone();
                // Só o passe é lembrado. Qualquer outra escolha muda o jogo,
                // e cena mudada volta a merecer pergunta.
                self.passou_em = if escolha.is_pass() { Some(cena) } else { None };
                escolha
            }
            None => {
                warn!("humano não respondeu em {:?}; a reserva decide", self.limite);
                self.reserva.decide(game, request, legal)
            }
        }
    }

    fn on_game_end(&mut self, game: &Game, outcome: GameOutcome) {
        self.reserva.on_game_end(game, outcome);
    }
}

/// Vale parar o jogo e perguntar, ou dá para seguir sozinho?
///
/// **Este é o coração da coisa, não um detalhe.** O motor chama `decide` a
/// cada passagem de prioridade; num turno de Commander isso é dezenas de
/// vezes, e a esmagadora maioria com uma única ação legal (`PassPriority`,
/// porque não há nada conjurável). Perguntar sempre transformaria a partida
/// num interrogatório e o jogador desistiria antes do turno três.
///
/// A regra de hoje é a mais conservadora que existe: só pergunta quando há
/// escolha DE VERDADE, isto é, mais de uma ação legal. Isso já elimina o
/// dilúvio, porque é exatamente nos momentos mortos que `legal` tem um item
/// só. É o mesmo problema que o MTGO resolve com *stops*, e a versão dele é
/// mais fina: lá o jogador escolhe em que fases quer ser parado mesmo tendo
/// jogada. Quando isso existir aqui, é esta função que ganha a preferência —
/// e é por isso que a decisão mora num lugar só, com nome.
fn vale_perguntar(legal: &[Action]) -> bool {
    legal.len() > 1
}

/// A pergunta, em português e pronta para a tela.
fn perguntar(request: &Request) -> String {
    match request {
        Request::Priority { .. } => "Sua vez de agir".to_string(),
        Request::Mulligan { mulligans_taken, .. } => {
            if *mulligans_taken == 0 {
                "Ficar com esta mão?".to_string()
            } else {
                format!("Ficar com esta mão? ({mulligans_taken} mulligans)")
            }
        }
        Request::BottomCards { count, .. } => {
            format!("Devolver {count} carta(s) ao fundo do deck")
        }
        Request::DeclareAttackers { .. } => "Declarar atacantes".to_string(),
        Request::DeclareBlockers { .. } => "Declarar bloqueadores".to_string(),
        Request::OrderBlockers { .. } => "Ordenar os bloqueadores".to_string(),
        Request::AssignCombatDamage { total, .. } => {
            format!("Distribuir {total} de dano de combate")
        }
        Request::OrderTriggers { .. } => "Ordenar os gatilhos".to_string(),
        Request::ConfirmOptional { prompt, .. } => prompt.clone(),
        Request::ChooseModes { prompt, .. } => prompt.clone(),
        Request::SelectObjects { prompt, .. } => prompt.clone(),
        Request::ChooseColor { .. } => "Escolher uma cor".to_string(),
        Request::ArrangeCards { .. } => "Organizar as cartas".to_string(),
        Request::GameOver => "Partida encerrada".to_string(),
    }
}

/// Nome do objeto com as camadas aplicadas.
///
/// Passa por `characteristics` e não pelo `CardDef` cru de propósito: um
/// Grizzly Bears que virou outra coisa por efeito de cópia se chama outra
/// coisa, e a tela tem que dizer o que a carta É agora, não o que ela era
/// impressa.
fn nome(game: &Game, id: ObjectId) -> String {
    game.characteristics(id)
        .map(|c| c.name)
        .unwrap_or_else(|| format!("objeto {}", id.0))
}

fn rotular(game: &Game, acao: &Action) -> String {
    match acao {
        Action::PassPriority => "Passar".to_string(),
        Action::Concede => "Conceder".to_string(),
        Action::PlayLand { object, .. } => format!("Jogar {}", nome(game, *object)),
        Action::CastSpell { object, targets, x, modes, .. } => {
            format!(
                "Conjurar {}{}",
                nome(game, *object),
                detalhe(game, targets, *x, modes)
            )
        }
        Action::ActivateAbility { source, index, targets, x, .. } => {
            format!(
                "Ativar {} (habilidade {}){}",
                nome(game, *source),
                index + 1,
                detalhe(game, targets, *x, &[])
            )
        }
        Action::Mulligan => "Mulligan".to_string(),
        Action::KeepHand => "Ficar com a mão".to_string(),
        Action::PutOnBottom { objects } => format!("Devolver {} ao fundo", lista(game, objects)),
        Action::Attack { assignments } => {
            if assignments.is_empty() {
                "Não atacar".to_string()
            } else {
                let quem: Vec<String> =
                    assignments.iter().map(|(o, _)| nome(game, *o)).collect();
                format!("Atacar com {}", quem.join(", "))
            }
        }
        Action::Block { assignments } => {
            if assignments.is_empty() {
                "Não bloquear".to_string()
            } else {
                let pares: Vec<String> = assignments
                    .iter()
                    .map(|(b, a)| format!("{} bloqueia {}", nome(game, *b), nome(game, *a)))
                    .collect();
                pares.join("; ")
            }
        }
        Action::OrderBlockers { order, .. } => format!("Ordem: {}", lista(game, order)),
        Action::AssignDamage { assignments, trample_to_defender, .. } => {
            let partes: Vec<String> = assignments
                .iter()
                .map(|(b, d)| format!("{} leva {d}", nome(game, *b)))
                .collect();
            if *trample_to_defender > 0 {
                format!("{} (+{trample_to_defender} ao defensor)", partes.join(", "))
            } else {
                partes.join(", ")
            }
        }
        Action::OrderTriggers { order } => format!("Ordem: {}", lista(game, order)),
        Action::Confirm { yes } => if *yes { "Sim" } else { "Não" }.to_string(),
        Action::ChooseModes { modes } => {
            let n: Vec<String> = modes.iter().map(|m| (m + 1).to_string()).collect();
            format!("Modo {}", n.join(", "))
        }
        Action::SelectObjects { objects } => {
            if objects.is_empty() {
                "Nenhuma".to_string()
            } else {
                lista(game, objects)
            }
        }
        Action::ChooseColor { color } => cor(color).to_string(),
        Action::ArrangeCards { top, .. } => format!("Topo: {}", lista(game, top)),
    }
}

/// O que distingue duas conjurações da MESMA carta: alvo, X e modos.
///
/// Sem isto, quatro Volcanic Hammer com quatro alvos diferentes viravam quatro
/// botões lendo exatamente "Conjurar Volcanic Hammer", e o jogador escolhia no
/// escuro. Medido no navegador antes de existir: 4 rótulos idênticos numa
/// pergunta só. Um botão que não diz o que faz é pior que botão nenhum —
/// botão nenhum ao menos não mente sobre haver escolha.
fn detalhe(game: &Game, targets: &[TargetChoice], x: u32, modes: &[u8]) -> String {
    let mut partes: Vec<String> = Vec::new();
    let alvos: Vec<String> = targets
        .iter()
        .filter_map(|t| match t {
            TargetChoice::Object(id) if *id != ObjectId::NONE => Some(nome(game, *id)),
            // Jogador não tem nome aqui (o `Game` guarda por índice), e
            // "jogador 3" é mais útil que o número cru.
            TargetChoice::Player(p) => Some(format!("jogador {}", p.0 + 1)),
            TargetChoice::Object(_) => None,
        })
        .collect();
    if !alvos.is_empty() {
        partes.push(format!("em {}", alvos.join(" e ")));
    }
    if x > 0 {
        partes.push(format!("X={x}"));
    }
    if !modes.is_empty() {
        let n: Vec<String> = modes.iter().map(|m| (m + 1).to_string()).collect();
        partes.push(format!("modo {}", n.join("+")));
    }
    if partes.is_empty() {
        String::new()
    } else {
        format!(" {}", partes.join(", "))
    }
}

fn lista(game: &Game, ids: &[ObjectId]) -> String {
    ids.iter().map(|i| nome(game, *i)).collect::<Vec<_>>().join(", ")
}

fn cor(c: &mtg_core::Color) -> &'static str {
    use mtg_core::Color;
    match c {
        Color::White => "Branco",
        Color::Blue => "Azul",
        Color::Black => "Preto",
        Color::Red => "Vermelho",
        Color::Green => "Verde",
    }
}

/// Ids dos alvos de objeto escolhidos (`TargetChoice::Object`), na ordem em
/// que aparecem. Alvo de jogador não entra: não tem `ObjectId` para destacar
/// no campo nem para desempatar dobra por objeto.
fn ids_de_alvos(targets: &[TargetChoice]) -> Vec<u32> {
    targets
        .iter()
        .filter_map(|t| match t {
            TargetChoice::Object(id) if *id != ObjectId::NONE => Some(id.0),
            _ => None,
        })
        .collect()
}

/// O que desempata a dobra de `CastSpell`/`ActivateAbility` além do rótulo:
/// só os ALVOS, nunca a fonte (carta conjurada ou permanente que ativa).
///
/// De propósito não usa `objetos_de`: aquela função inclui a fonte, e a
/// fonte varia entre cópias idênticas da mesma carta (duas Lightning Bolt na
/// mão, dois `object` diferentes) e entre permanentes idênticos (duas
/// Mountain, dois `object` diferentes) — incluí-la na chave de dobra
/// destravaria de novo o ruído que a dobra existe para evitar. O alvo é a
/// única coisa que, quando difere, torna as ações genuinamente diferentes.
fn alvos_de(acao: &Action) -> Vec<u32> {
    match acao {
        Action::CastSpell { targets, .. } | Action::ActivateAbility { targets, .. } => {
            ids_de_alvos(targets)
        }
        _ => Vec::new(),
    }
}

/// Objetos que a ação toca, para o cliente destacar as cartas no campo.
///
/// Para `CastSpell`/`ActivateAbility` com alvo, inclui a FONTE e os ALVOS —
/// sem os alvos aqui, o clique-para-escolher não tem em que se ancorar: o
/// cliente destaca `objects` no campo para o jogador clicar, e antes desta
/// correção só a fonte (a carta lançada, a habilidade ativada) vinha nesta
/// lista, nunca o alvo que a distingue de outra opção com o mesmo rótulo.
fn objetos_de(acao: &Action) -> Vec<u32> {
    match acao {
        Action::PlayLand { object, .. } => vec![object.0],
        Action::CastSpell { object, targets, .. } => {
            let mut v = vec![object.0];
            v.extend(ids_de_alvos(targets));
            v
        }
        Action::ActivateAbility { source, targets, .. } => {
            let mut v = vec![source.0];
            v.extend(ids_de_alvos(targets));
            v
        }
        Action::PutOnBottom { objects } | Action::SelectObjects { objects } => {
            objects.iter().map(|o| o.0).collect()
        }
        Action::Attack { assignments } => assignments.iter().map(|(o, _)| o.0).collect(),
        Action::Block { assignments } => {
            assignments.iter().flat_map(|(b, a)| [b.0, a.0]).collect()
        }
        Action::OrderBlockers { attacker, order } => {
            let mut v = vec![attacker.0];
            v.extend(order.iter().map(|o| o.0));
            v
        }
        Action::AssignDamage { attacker, assignments, .. } => {
            let mut v = vec![attacker.0];
            v.extend(assignments.iter().map(|(b, _)| b.0));
            v
        }
        Action::OrderTriggers { order } => order.iter().map(|o| o.0).collect(),
        Action::ArrangeCards { top, alt } => {
            top.iter().chain(alt.iter()).map(|o| o.0).collect()
        }
        Action::PassPriority
        | Action::Concede
        | Action::Mulligan
        | Action::KeepHand
        | Action::Confirm { .. }
        | Action::ChooseModes { .. }
        | Action::ChooseColor { .. } => Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;

    /// Monta um `CastSpell` da mesma carta em alvos diferentes.
    fn conjurar(fonte: u32, alvo: u32) -> Action {
        Action::CastSpell {
            object: ObjectId(fonte),
            face: 0,
            targets: vec![TargetChoice::Object(ObjectId(alvo))],
            x: 0,
            modes: Vec::new(),
            mana_plan: Vec::new(),
        }
    }

    /// O bug que este teste tranca: `Stone Rain` contra duas Montanhas gerava
    /// dois `CastSpell` com rotulo IDENTICO ("Conjurar Stone Rain em
    /// Mountain"), porque `detalhe` nomeia o alvo pelo NOME da carta. A dobra
    /// era por rotulo, entao uma das duas era descartada e o jogador nunca
    /// escolhia qual Montanha destruir — apesar de destruir uma ou outra nao
    /// dar no mesmo.
    #[test]
    fn alvos_diferentes_nao_dobram() {
        let a = conjurar(10, 20);
        let b = conjurar(10, 21);
        assert_ne!(
            alvos_de(&a),
            alvos_de(&b),
            "mesma carta em alvos diferentes tem que gerar chaves de dobra diferentes"
        );
        assert_eq!(alvos_de(&a), vec![20]);
        assert_eq!(alvos_de(&b), vec![21]);
    }

    /// O contrapeso: duas COPIAS da mesma carta no mesmo alvo continuam
    /// dobrando. Sao de fato intercambiaveis, e mostrar as duas seria dois
    /// botoes que fazem a mesma coisa. Por isso `alvos_de` ignora a fonte.
    #[test]
    fn copias_no_mesmo_alvo_continuam_dobrando() {
        assert_eq!(alvos_de(&conjurar(10, 20)), alvos_de(&conjurar(11, 20)));
    }

    /// Sem os alvos em `objects` o clique-para-escolher nao tem em que se
    /// ancorar: o cliente destaca `objects` no campo para o jogador clicar.
    #[test]
    fn objetos_incluem_fonte_e_alvo() {
        let objetos = objetos_de(&conjurar(10, 20));
        assert!(objetos.contains(&10), "a fonte tem que estar em objects");
        assert!(objetos.contains(&20), "o ALVO tem que estar em objects");
    }

    /// Acao sem alvo nao ganha chave nenhuma — jogar a Montanha A ou a B
    /// continua sendo a mesma jogada.
    #[test]
    fn acao_sem_alvo_nao_desempata() {
        let terreno = Action::PlayLand { object: ObjectId(30), face: 0 };
        assert!(alvos_de(&terreno).is_empty());
    }

    #[test]
    fn uma_acao_legal_nao_pergunta() {
        // O dilúvio de prioridade morre aqui: é justamente nos momentos
        // mortos que só `PassPriority` é legal.
        assert!(!vale_perguntar(&[Action::PassPriority]));
        assert!(!vale_perguntar(&[]));
        assert!(vale_perguntar(&[Action::PassPriority, Action::Mulligan]));
    }

    #[test]
    fn resposta_de_pergunta_velha_e_descartada() {
        let (tx, rx) = mpsc::channel();
        let agente = HumanAgent::new(
            "eu",
            0,
            tokio::sync::mpsc::channel(1).0,
            rx,
            Box::new(mtg_core::engine::FirstLegalAgent),
        );
        // Chega a resposta da pergunta 1 quando a aberta é a 2.
        tx.send(Resposta { seq: 1, index: 0 }).unwrap();
        tx.send(Resposta { seq: 2, index: 1 }).unwrap();
        assert_eq!(agente.esperar(2, 2), Some(1));
    }

    #[test]
    fn indice_fora_da_faixa_e_descartado() {
        let (tx, rx) = mpsc::channel();
        let agente = HumanAgent::new(
            "eu",
            0,
            tokio::sync::mpsc::channel(1).0,
            rx,
            Box::new(mtg_core::engine::FirstLegalAgent),
        );
        tx.send(Resposta { seq: 1, index: 99 }).unwrap();
        tx.send(Resposta { seq: 1, index: 0 }).unwrap();
        assert_eq!(agente.esperar(1, 2), Some(0));
    }

    /// O TESTE QUE IMPORTA: a partida inteira, com um humano de verdade no
    /// assento 0 respondendo pelo canal.
    ///
    /// Os testes acima checam peças; este checa o CANO. É a diferença que
    /// esta base já pagou caro para aprender: código pode existir, compilar,
    /// ter teste verde e mesmo assim nunca ser chamado por ninguém. Aqui, se
    /// `run_table_blocking` não ligar o `HumanAgent` ao assento, ou se o
    /// `Choice` não chegar ao canal, ou se a resposta não voltar ao motor,
    /// `perguntas` fica em zero e o teste falha — nenhuma das três falhas
    /// aparece nos testes de peça.
    #[tokio::test]
    async fn a_partida_anda_com_humano_no_assento() {
        use crate::sim::{self, Seat, TableRequest};
        use mtg_core::view::Observer;
        use std::sync::Arc;

        let (db, decks) = match crate::catalog::load() {
            Ok(v) => v,
            Err(err) => panic!("catálogo não carregou: {err}"),
        };
        let baralho = decks
            .iter()
            .find(|d| d.cards.len() >= 40)
            .unwrap_or_else(|| panic!("catálogo sem deck utilizável"));

        let req = TableRequest {
            seats: vec![
                Seat::new("Humano", baralho.cards.clone()),
                Seat::new("Bot", baralho.cards.clone()),
            ],
            format: mtg_cards::Format::Casual,
            seed: 42,
            observer: Observer::Player(mtg_core::ids::PlayerId(0)),
        };

        let (tx, mut rx) = tokio::sync::mpsc::channel(64);
        let (respondo, respostas) = mpsc::channel::<Resposta>();
        let db = Arc::new(db);
        let sim = tokio::task::spawn_blocking(move || {
            sim::run_table_blocking(
                db,
                req,
                tx,
                Some(LigacaoHumana { assento: 0, respostas }),
            )
        });

        let mut perguntas = 0usize;
        let mut terminou = false;
        while let Some(quadro) = rx.recv().await {
            match quadro {
                ServerFrame::Choice { seq, options, player, .. } => {
                    assert_eq!(player, 0, "só o assento humano recebe pergunta");
                    assert!(options.len() > 1, "não se pergunta o que só tem uma resposta");
                    assert!(
                        options.iter().all(|o| !o.label.is_empty()),
                        "opção sem rótulo chegaria à tela como botão em branco",
                    );
                    perguntas += 1;
                    // Índice 0 é sempre legal; o que se prova aqui é o
                    // caminho de volta, não a qualidade da jogada.
                    respondo.send(Resposta { seq, index: 0 }).expect("motor devia estar ouvindo");
                }
                ServerFrame::Done { .. } => {
                    terminou = true;
                    break;
                }
                ServerFrame::Error { message } => panic!("partida falhou: {message}"),
                _ => {}
            }
        }

        sim.await.expect("thread da simulação não devia entrar em pânico");
        assert!(terminou, "a partida não chegou ao fim");
        assert!(perguntas > 0, "o humano nunca foi consultado: o cano está solto");
    }

    #[test]
    fn canal_fechado_devolve_nada_sem_esperar_o_prazo() {
        let (tx, rx) = mpsc::channel::<Resposta>();
        drop(tx);
        let agente = HumanAgent::new(
            "eu",
            0,
            tokio::sync::mpsc::channel(1).0,
            rx,
            Box::new(mtg_core::engine::FirstLegalAgent),
        );
        let antes = Instant::now();
        assert_eq!(agente.esperar(1, 2), None);
        // Se estivesse esperando o prazo, seriam dois minutos.
        assert!(antes.elapsed() < Duration::from_secs(5));
    }
}
