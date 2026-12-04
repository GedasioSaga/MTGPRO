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
use std::collections::{HashSet, VecDeque};
use std::sync::mpsc::Receiver;
use std::time::{Duration, Instant};

use mtg_core::engine::{Agent, Game};
use mtg_core::event::Defender;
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
///
/// **Era 120 s, e 120 s estava calibrado para o jogo errado.** Isto aqui é uma
/// partida LOCAL contra bots: não há adversário humano esperando a vez, então
/// não existe o motivo que faz um relógio de jogada existir em jogo online. O
/// único motivo real do teto é o que o parágrafo acima diz — aba fechada não
/// pode segurar a thread para sempre.
///
/// Medido JOGANDO em 30/08/2026, e o efeito é o oposto do pretendido: uma
/// decisão de combate em Commander multiplayer (ler a mesa, contar bloqueios,
/// decidir se o comandante entra na troca) passa de dois minutos com folga, e
/// o prazo estourando no meio fazia o BOT decidir a jogada mais importante do
/// turno. "O jogo JOGAR POR ELE" era exatamente o que acontecia.
///
/// Dez minutos protegem contra a aba abandonada sem funcionar como relógio de
/// partida. Quem quiser jogo cronometrado configura por assento (`LigacaoHumana
/// ::limite`), que é o caminho que já existe.
pub const LIMITE_PADRAO: Duration = Duration::from_secs(600);

/// Teto da fila de respostas do humano — no canal (`routes.rs` cria o par com
/// `sync_channel` deste tamanho) e em `HumanAgent::pendentes`. Um jogador de
/// verdade tem no máximo um punhado de respostas em trânsito; 64 é folga de
/// sobra, e sem teto um cliente mandando `choice` em laço crescia a fila sem
/// fim.
pub const MAX_RESPOSTAS_NA_FILA: usize = 64;

/// A resposta do humano pelo canal.
///
/// `Escolha` é o caminho de sempre: um índice no cardápio enumerado que
/// `ServerFrame::Choice` mandou. `Ataque`/`Bloqueio` são o caminho do defeito
/// 9 — uma atribuição montada par a par pelo cliente, que `esperar_combate`
/// só aceita depois de validar contra a regra (`Game::validate_combat_action`),
/// nunca contra o cardápio. Não deriva `Copy`: `Ataque`/`Bloqueio` carregam
/// `Vec`, que `Escolha` (dois inteiros) não precisava.
#[derive(Debug, Clone)]
pub enum Resposta {
    Escolha { seq: u64, index: usize },
    Ataque { seq: u64, assignments: Vec<(ObjectId, Defender)> },
    Bloqueio { seq: u64, assignments: Vec<(ObjectId, ObjectId)> },
    /// Arma ou desarma um stop persistente num passo, para o assento deste
    /// agente (defeito 11). Ao contrário das três variantes acima, NÃO é
    /// resposta a uma pergunta em aberto — chega a qualquer momento e vale
    /// até ser desarmada ou a conexão cair. `routes.rs` só encaminha depois
    /// de confirmar que o `seat` do pedido é o assento humano desta mesa
    /// (cuidado c do defeito 11: parada é por assento, e um cliente só
    /// controla o próprio).
    ArmarParada { passo: mtg_core::event::Step, armar: bool },
    /// Pedido de desistência (defeito "concede-nao-concede",
    /// `docs/partidas/interface.md`, achado 3). Igual a `ArmarParada`, NÃO é
    /// resposta a uma pergunta em aberto — não carrega `seq` nem fecha a
    /// pergunta corrente. `routes.rs` só encaminha depois de confirmar que
    /// `seat` é o assento humano desta mesa (mesma checagem de `ArmStop`).
    /// Sem carga: só existe UM assento por `HumanAgent`, e é sempre o dele
    /// mesmo que se desiste.
    Conceder,
    /// A divisão do dano de combate montada na mesa
    /// (`ClientMessage::AssignCombatDamage`). Só o motor do Forge pergunta
    /// isso (`kind` `divideCombatDamage`); o motor MTGPRO divide sozinho e
    /// trata esta resposta como ruído de cliente.
    DanoDeCombate { seq: u64, assignments: Vec<(ObjectId, u32)>, to_defender: u32 },
    /// Divisão de uma quantia entre alvos (`ClientMessage::Divide`). Só o
    /// motor do Forge pergunta isso; no motor MTGPRO é resposta de forma
    /// errada, recusada como o ataque fora de combate.
    Divisao { seq: u64, quantias: Vec<u32> },
    /// Uma ordem montada pela mesa (`ClientMessage::Order`): índices dos
    /// itens no grupo de cima e no de baixo. Mesma regra de `Divisao`.
    Ordem { seq: u64, topo: Vec<usize>, fundo: Vec<usize> },
}

/// O que `routes.rs` entrega a `sim` para ligar um assento ao socket.
///
/// Vive fora de `TableRequest` porque `Receiver` não é `Clone` nem `Debug`, e
/// `TableRequest` é as duas coisas — enfiá-lo lá dentro obrigaria a tirar os
/// derives de um tipo que os testes usam bastante.
pub struct LigacaoHumana {
    /// Prazo de resposta deste assento. `None` usa `LIMITE_PADRAO`.
    ///
    /// Por assento, e não por mesa, porque uma mesa pode misturar gente e
    /// agente: a pessoa quer os 120 s generosos, o agente precisa de mais
    /// porque pensa devagar, e cada um estoura o seu sem contaminar o outro.
    pub limite: Option<std::time::Duration>,
    /// Índice do assento na mesa, não `PlayerId`. É o mesmo índice de
    /// `TableRequest::seats`.
    pub assento: usize,
    pub respostas: Receiver<Resposta>,
}

/// As fontes de mana de um cardápio "só mana", na ordem que `cardapio_so_mana`
/// devolve: objeto, índice da habilidade, e a cor escolhida quando a fonte
/// produz mais de uma.
///
/// Existe como alias porque o tipo cru aparece em dois lugares (o retorno da
/// função e os testes que o comparam) e escrito inline ele esconde o que é:
/// uma LISTA DE FONTES, não uma tupla qualquer. Não guarda mais estado no
/// agente — ver o comentário de `HumanAgent::mana_only_passou_em` para o
/// porquê.
type FontesDeMana = Vec<(mtg_core::ids::ObjectId, u16, Option<mtg_core::Color>)>;

/// Assento do usuário.
pub struct HumanAgent {
    rotulo: String,
    assento: usize,
    saida: Sender<ServerFrame>,
    respostas: Receiver<Resposta>,
    /// Quem decide quando o humano não responde (desconexão, aba fechada,
    /// tempo esgotado) E a requisição não tem jogada neutra — ver
    /// `jogada_neutra`. Sem isto a partida travava e nem os OUTROS jogadores
    /// conseguiam terminar.
    reserva: Box<dyn Agent>,
    limite: Duration,
    seq: u64,
    /// A última situação em que o jogador escolheu PASSAR. Ver `mesma_cena`.
    passou_em: Option<Cena>,
    /// O TURNO em que o jogador recusou (passou) uma cena de ativação de mana
    /// PURA (nada além de passar e tapar fontes, pilha vazia). `None` quando
    /// ele nunca recusou neste turno.
    ///
    /// A chave é só o TURNO — não mais o conteúdo do cardápio de fontes.
    /// `HumanAgent` já é de um assento só, então "(turno, assento)" e "turno"
    /// dizem a mesma coisa aqui; o que mudou é abandonar o conteúdo como
    /// parte da chave.
    ///
    /// **Por que o conteúdo saiu da chave (defeito medido em
    /// docs/partidas/verificacao-dos-consertos.md, seção "Candidato medido,
    /// NAO consertado").** Até 29/08/2026 a chave era `(turno, fontes)`,
    /// exigindo que a lista de fontes fosse EXATAMENTE igual à da recusa para
    /// a supressão valer. Isso parecia mais preciso, mas era o próprio
    /// defeito: tapar UMA fonte no meio do turno (para pagar um custo de
    /// verdade) tira aquela fonte do cardápio de fontes disponíveis, o que já
    /// bastava para a comparação falhar e reabrir a pergunta — o jogador
    /// ficava sendo parado com o MESMO cardápio "Ativar TERRENO (mana)" em
    /// média 2,37 vezes por turno, pior caso 5, sempre a mesma pergunta que
    /// ele já tinha respondido. O desenho pretendido é UMA pergunta de mana
    /// pura por turno — não uma por combinação de fontes distinta dentro do
    /// turno —, e por isso a chave agora ignora o conteúdo: uma recusa vale
    /// para QUALQUER cena de mana pura pelo resto do turno.
    ///
    /// Existe separado de `passou_em` porque `Cena` trava por passo, e o
    /// afogamento que isto combate acontece justamente entre passos — o motor
    /// pede prioridade em cada um deles, e sem esta memória o jogador levaria
    /// uma pergunta "quer tapar?" por passo, o turno inteiro.
    ///
    /// **O turno faz parte da chave, e isso não é detalhe.** Sem ele a recusa
    /// valia para sempre: com três Montanhas no campo, o jogador que recusasse
    /// uma vez perdia o tap manual pelo resto da partida, porque o cardápio de
    /// fontes continuava idêntico turno após turno. Medido ao vivo em 27/08 —
    /// o terreno parava de responder ao clique da segunda vez em diante, e o
    /// sintoma era indistinguível do defeito 8 nunca ter sido corrigido.
    /// Com o turno na chave, a recusa vale o turno em que foi dada e o jogador
    /// recupera o controle no seguinte, ao custo de UMA pergunta por turno.
    mana_only_passou_em: Option<u32>,
    /// Passos em que o jogador armou uma parada de verdade (defeito 11): o
    /// motor pergunta ali mesmo quando a única ação legal é passar,
    /// VENCENDO tanto `passou_em` quanto `mana_only_passou_em` — a parada foi
    /// pedida, então a memória de "ele já disse não" não se aplica mais
    /// naquele passo. Este é o assento deste agente; não precisa de outra
    /// chave. `mtg_core::event::Step` é `Copy + Hash + Eq` (`event.rs`), o
    /// `HashSet` compara por valor.
    paradas_armadas: HashSet<mtg_core::event::Step>,
    /// Pedido de desistência ainda não atendido (defeito
    /// "concede-nao-concede"). Fica `true` desde a `Resposta::Conceder` até
    /// `decide` conseguir devolver `Action::Concede` — o que só é possível
    /// quando ela está em `legal` para a requisição corrente. Persiste entre
    /// chamadas de propósito: um pedido de desistência que chega no meio de
    /// uma janela de decisão que não oferece `Action::Concede` (mulligan,
    /// combate) não pode se perder — ele é tentado de novo na PRÓXIMA vez
    /// que este assento for consultado.
    concessao_pendente: bool,
    /// Respostas que `drenar_paradas` tirou do canal mas NÃO eram parada —
    /// ficam aqui, na mesma ordem em que chegaram, para `esperar`/
    /// `esperar_combate` consumirem antes de voltar a ler o canal. Sem isto,
    /// drenar o canal para achar uma `ArmarParada` DESCARTARIA sem querer
    /// uma resposta de verdade que já estivesse na fila.
    pendentes: VecDeque<Resposta>,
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
/// jogador já tomou, na cena exata em que ele a tomou.
///
/// **Atualização (defeito 11): o sistema de *stops* de verdade (MTGO) que
/// este comentário previa agora existe.** `ClientMessage::ArmStop` deixa o
/// jogador armar um PASSO pelo qual ele quer ser parado mesmo sem nada ter
/// mudado; o estado mora em `HumanAgent::paradas_armadas`, por assento. A
/// parada armada VENCE esta memória: `decide` só consulta `Cena`/
/// `mana_only_passou_em` quando o passo atual NÃO está armado — armado, a
/// pergunta sai de novo a cada visita àquele passo, de propósito, porque foi
/// isso que o jogador pediu.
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
            mana_only_passou_em: None,
            paradas_armadas: HashSet::new(),
            concessao_pendente: false,
            pendentes: VecDeque::new(),
        }
    }

    /// A próxima resposta a processar: primeiro o que `drenar_paradas` já
    /// tirou do canal e guardou (na mesma ordem de chegada), só depois o
    /// canal em si — bloqueando até `prazo`. Extraído porque `esperar` e
    /// `esperar_combate` precisam exatamente da mesma fonte, na mesma ordem;
    /// duplicar o laço arriscaria as duas divergirem em qual sai primeiro.
    fn proxima_resposta(&mut self, prazo: Instant) -> Option<Resposta> {
        if let Some(r) = self.pendentes.pop_front() {
            return Some(r);
        }
        let resta = prazo.saturating_duration_since(Instant::now());
        if resta.is_zero() {
            return None;
        }
        // Timeout OU canal fechado (socket morreu, ninguém mais responde):
        // as duas viram "nada chegou", e o chamador cai na reserva.
        self.respostas.recv_timeout(resta).ok()
    }

    /// Espera a resposta desta pergunta, descartando as que não são dela.
    ///
    /// O prazo é calculado UMA vez: reiniciar a contagem a cada mensagem
    /// deixaria um cliente mandando `seq` errado em laço prender a thread
    /// para sempre. Aqui o pior caso é `limite`, não importa quanto lixo
    /// chegue.
    ///
    /// Aceita `Resposta::Escolha` — o caminho de sempre, usado por toda
    /// requisição que não é de combate — e `Resposta::ArmarParada`, que
    /// nunca fecha a pergunta: só atualiza `paradas_armadas` e o laço
    /// continua esperando a resposta de verdade (defeito 11). `Ataque`/
    /// `Bloqueio` fora de hora (pergunta que não é de combate) é ruído
    /// descartado igual a um índice fora da faixa: cliente é entrada hostil,
    /// não fonte de verdade.
    fn esperar(&mut self, seq: u64, opcoes: usize) -> Option<usize> {
        let prazo = Instant::now() + self.limite;
        loop {
            match self.proxima_resposta(prazo)? {
                Resposta::Escolha { seq: s, index } if s == seq && index < opcoes => {
                    return Some(index)
                }
                Resposta::ArmarParada { passo, armar } => self.aplicar_parada(passo, armar),
                Resposta::Conceder => self.concessao_pendente = true,
                // DUAS falhas diferentes caem aqui, e confundi-las manda o
                // aviso errado para o jogador:
                //
                // - `seq` DIFERENTE: a resposta chegou depois de o prazo ter
                //   estourado e a reserva ter decidido. Culpa do relógio, não
                //   dele — ver `avisar_resposta_atrasada`.
                // - `seq` IGUAL e índice fora da faixa: o cliente mandou uma
                //   posição que não existe no cardápio. Isso é defeito de
                //   cliente, a pergunta continua aberta, e dizer "você
                //   respondeu tarde" seria mentira. Recusa observável.
                Resposta::Escolha { seq: s, .. } if s != seq => {
                    self.avisar_resposta_atrasada(s, seq)
                }
                Resposta::Escolha { index, .. } => {
                    warn!(index, opcoes, seq, "índice fora do cardápio");
                    self.rejeitar(seq, "opção inexistente no cardápio desta pergunta");
                }
                Resposta::Ataque { seq: s, .. } | Resposta::Bloqueio { seq: s, .. }
                    if s != seq =>
                {
                    self.avisar_resposta_atrasada(s, seq)
                }
                // Atribuição de combate numa pergunta que NÃO é de combate,
                // com o `seq` certo: o cliente respondeu a coisa errada.
                Resposta::Ataque { .. } | Resposta::Bloqueio { .. } => {
                    warn!(seq, "atribuição de combate fora de requisição de combate");
                    self.rejeitar(seq, "esta pergunta não é de combate");
                }
                Resposta::DanoDeCombate { seq: s, .. } if s != seq => self.avisar_resposta_atrasada(s, seq),
                Resposta::DanoDeCombate { .. } => {
                    warn!(seq, "divisão de dano de combate no motor MTGPRO, que não pergunta isso");
                    self.rejeitar(seq, "esta pergunta não é de divisão de dano de combate");
                }
                Resposta::Divisao { seq: s, .. } | Resposta::Ordem { seq: s, .. } if s != seq => {
                    self.avisar_resposta_atrasada(s, seq)
                }
                // O motor MTGPRO não pergunta dividir nem reordenar: é o
                // cliente respondendo com a forma de outra pergunta.
                Resposta::Divisao { .. } | Resposta::Ordem { .. } => {
                    warn!(seq, "divisão/ordem numa pergunta do motor MTGPRO");
                    self.rejeitar(seq, "esta pergunta não é de dividir nem de ordenar");
                }
            }
        }
    }

    /// Igual a `esperar`, mas para `Request::DeclareAttackers`/
    /// `DeclareBlockers` (defeito 9): aceita tanto o índice de cardápio de
    /// sempre (`Resposta::Escolha`) quanto uma atribuição montada par a par
    /// pelo cliente (`Resposta::Ataque`/`Bloqueio`), validada contra a regra
    /// via `Game::validate_combat_action` — nunca contra o cardápio.
    /// `Resposta::ArmarParada` também não fecha a pergunta aqui, mesma regra
    /// de `esperar` (defeito 11).
    ///
    /// Uma atribuição que falha a validação NÃO consome a pergunta: manda
    /// `ServerFrame::Rejected` (rejeição observável — nunca o descarte
    /// silencioso que `Game::ask` faria sozinho se a resposta chegasse direto
    /// a ele) e segue esperando dentro do MESMO prazo, como um clique que
    /// simplesmente não "pegou" — o jogador tenta de novo, igual ao
    /// `InputAttack` do Forge recusando o clique errado sem fechar o passo.
    fn esperar_combate(
        &mut self,
        game: &Game,
        request: &Request,
        seq: u64,
        legal: &[Action],
    ) -> Option<Action> {
        warn!(seq, "DIAG: esperar_combate aguardando");
        let prazo = Instant::now() + self.limite;
        loop {
            match self.proxima_resposta(prazo)? {
                Resposta::ArmarParada { passo, armar } => self.aplicar_parada(passo, armar),
                Resposta::Conceder => self.concessao_pendente = true,
                Resposta::Escolha { seq: s, index } if s == seq && index < legal.len() => {
                    return Some(legal[index].clone());
                }
                // DESCARTE COM RASTRO. Estes três braços existem para ignorar
                // resposta de uma pergunta ANTERIOR — legítimo, e por isso
                // eles não recusam nem avisam o cliente. Mas descartar em
                // silêncio ABSOLUTO custou uma noite de depuração em
                // 28/08/2026: o jogador clicava "Confirmar ataque", a
                // mensagem chegava íntegra ao servidor, e a única pista era o
                // `humano não respondeu em 120s` dois minutos depois. Sem o
                // log, não havia como distinguir "seq velha, ignorei certo" de
                // "seq nova que eu deveria ter aceito".
                Resposta::Escolha { seq: s, .. } => self.avisar_resposta_atrasada(s, seq),
                Resposta::Ataque { seq: s, assignments } if s == seq => {
                    let tentativa = Action::Attack { assignments };
                    match game.validate_combat_action(request, &tentativa) {
                        Some(valida) => return Some(valida),
                        None => {
                            warn!(seq, "atribuição de ataque recusada pela validação");
                            self.rejeitar(seq, "atribuição de ataque ilegal");
                        }
                    }
                }
                Resposta::Ataque { seq: s, .. } => self.avisar_resposta_atrasada(s, seq),
                Resposta::Bloqueio { seq: s, assignments } if s == seq => {
                    let tentativa = Action::Block { assignments };
                    match game.validate_combat_action(request, &tentativa) {
                        Some(valida) => return Some(valida),
                        None => {
                            warn!(seq, "atribuição de bloqueio recusada pela validação");
                            self.rejeitar(seq, "atribuição de bloqueio ilegal");
                        }
                    }
                }
                Resposta::Bloqueio { seq: s, .. } => self.avisar_resposta_atrasada(s, seq),
                Resposta::DanoDeCombate { seq: s, .. } if s != seq => self.avisar_resposta_atrasada(s, seq),
                Resposta::DanoDeCombate { .. } => {
                    warn!(seq, "divisão de dano de combate na declaração de combate");
                    self.rejeitar(seq, "esta pergunta não é de divisão de dano de combate");
                }
                Resposta::Divisao { seq: s, .. } | Resposta::Ordem { seq: s, .. } if s != seq => {
                    self.avisar_resposta_atrasada(s, seq)
                }
                Resposta::Divisao { .. } | Resposta::Ordem { .. } => {
                    warn!(seq, "divisão/ordem numa pergunta de combate");
                    self.rejeitar(seq, "esta pergunta é de combate");
                }
            }
        }
    }

    /// Arma ou desarma a parada em `passo` para este assento (defeito 11).
    fn aplicar_parada(&mut self, passo: mtg_core::event::Step, armar: bool) {
        if armar {
            self.paradas_armadas.insert(passo);
        } else {
            self.paradas_armadas.remove(&passo);
        }
    }

    /// Esvazia o canal SEM bloquear, aplicando toda `ArmarParada` encontrada
    /// e guardando o resto em `pendentes`, na ordem em que chegou.
    ///
    /// Chamada no TOPO de `decide`, antes de qualquer decisão sobre
    /// perguntar ou não — uma parada pode chegar a qualquer momento,
    /// inclusive nos passos silenciosos em que ninguém está esperando nada
    /// (é exatamente esse silêncio que a parada armada quebra). Não pode
    /// simplesmente descartar o que não é parada: uma resposta de verdade já
    /// na fila (a pergunta anterior, respondida rápido) seria perdida, e o
    /// motor cairia na reserva por engano.
    fn drenar_paradas(&mut self) {
        while let Ok(resposta) = self.respostas.try_recv() {
            match resposta {
                Resposta::ArmarParada { passo, armar } => self.aplicar_parada(passo, armar),
                Resposta::Conceder => self.concessao_pendente = true,
                outra => {
                    // Com teto: sem pergunta aberta nada consome `pendentes`,
                    // e cada `decide` silencioso drenava o canal para dentro
                    // dela. Sai a MAIS VELHA — resposta antiga é de pergunta
                    // já fechada, e a nova é a que pode ainda valer.
                    if self.pendentes.len() >= MAX_RESPOSTAS_NA_FILA {
                        self.pendentes.pop_front();
                        warn!("respostas pendentes no teto; a mais antiga foi descartada");
                    }
                    self.pendentes.push_back(outra);
                }
            }
        }
    }

    /// Manda `ServerFrame::Rejected` — best-effort, igual ao envio de
    /// `Choice` logo acima: se o socket já morreu, `esperar_combate` segue
    /// tentando até o prazo estourar, e a reserva assume como sempre.
    fn rejeitar(&self, seq: u64, motivo: &str) {
        let quadro = ServerFrame::Rejected { seq, message: motivo.to_string() };
        let _ = self.saida.blocking_send(quadro);
    }

    /// A resposta chegou para uma pergunta que JÁ FECHOU. Avisa, em vez de
    /// engolir.
    ///
    /// Como isso acontece: o prazo de resposta é de 120s
    /// (`LIMITE_PADRAO`). Estourado, a reserva decide, o motor segue, e a
    /// pergunta seguinte ganha um `seq` novo. Se o jogador clicar depois
    /// disso — porque a tela ainda mostra o prompt velho — a resposta chega
    /// com o `seq` antigo e cai nos braços de descarte de `esperar`/
    /// `esperar_combate`.
    ///
    /// Até 28/08/2026 esse descarte era **absolutamente mudo**: nada voltava
    /// ao cliente, nada ia para o log. Da cadeira do jogador o efeito era
    /// "cliquei em Confirmar ataque e não aconteceu nada", indistinguível de
    /// botão quebrado — e foi assim que o defeito chegou até mim, depois de
    /// uma noite de investigação por eliminação.
    ///
    /// `Notice` e não `Rejected`: `Rejected` significa "a pergunta `seq`
    /// continua aberta, tente de novo", e aqui ela justamente não continua. O
    /// que o jogador precisa saber é que perdeu a vez naquela decisão.
    fn avisar_resposta_atrasada(&self, recebida: u64, esperada: u64) {
        warn!(recebida, esperada, "resposta de pergunta já encerrada; avisando o cliente");
        let quadro = ServerFrame::Notice {
            cards: Vec::new(),
            player: self.assento,
            message: "Sua resposta chegou tarde: o tempo daquela decisão acabou e um bot \
                      decidiu por você. A partida já seguiu."
                .to_string(),
        };
        let _ = self.saida.blocking_send(quadro);
    }

    /// O aviso do defeito relatado "virei 3 land e do nada acabou o meu
    /// turno" (ver o comentário grande no topo do arquivo). Chamado só do
    /// caminho SILENCIOSO de `decide` — `vale_perguntar` já devolveu `false`,
    /// então esta é exatamente a passagem de prioridade que não vira
    /// pergunta nenhuma. Best-effort e sem retorno, igual a `rejeitar`: se o
    /// socket já morreu não há para quem avisar, e isso não é motivo para
    /// interromper a decisão.
    fn avisar_mana_perdida_em_silencio(&self, game: &Game) {
        let Some(estado) = game.state.players.get(self.assento) else { return };
        if !vale_avisar_mana_perdida(&estado.mana_pool) {
            return;
        }
        let quadro = ServerFrame::Notice {
            cards: Vec::new(),
            player: self.assento,
            message: "Prioridade passou sozinha com mana no pool — ela se perde ao fim \
                       do passo (CR 500.4) e não havia mais nada para gastar nela agora."
                .to_string(),
        };
        let _ = self.saida.blocking_send(quadro);
    }
}

impl HumanAgent {
    /// O humano não respondeu (prazo estourado ou socket morto). Sai a jogada
    /// que não muda nada por ele; só quando a requisição não tem jogada neutra
    /// (escolha obrigatória: alvo de gatilho, descarte) a reserva decide —
    /// alguém tem de decidir, senão os outros assentos ficam presos.
    fn sem_resposta(&mut self, game: &Game, request: &Request, legal: &[Action]) -> Action {
        match jogada_neutra(legal) {
            Some(neutra) => neutra,
            None => self.reserva.decide(game, request, legal),
        }
    }
}

/// A jogada que não faz nada pelo jogador: passar a prioridade, manter a mão,
/// declarar zero atacantes ou zero bloqueadores (CR 508.1/509.1 — não atacar
/// e não bloquear são sempre legais). `None` quando `legal` não tem nenhuma.
///
/// Antes, prazo estourado entregava a decisão ao bot inteiro, que conjurava e
/// atacava pelo jogador — o "jogo jogar por ele" que `LIMITE_PADRAO` existe
/// para evitar, só que no fim do prazo em vez do começo.
fn jogada_neutra(legal: &[Action]) -> Option<Action> {
    legal
        .iter()
        .find(|a| match a {
            Action::PassPriority | Action::KeepHand => true,
            Action::Attack { assignments } => assignments.is_empty(),
            Action::Block { assignments } => assignments.is_empty(),
            _ => false,
        })
        .cloned()
}

impl HumanAgent {
    /// Troca o prazo de resposta deste assento.
    ///
    /// Existe para o assento dirigido por AGENTE, que pensa em segundos ou
    /// dezenas deles e podia estourar o `LIMITE_PADRAO` — e aí a reserva
    /// decidiria, a partida deixaria de ser manual e ninguém notaria olhando o
    /// placar. O padrão continua sendo o do humano de carne: generoso o
    /// bastante para não jogar por ele, curto o bastante para uma aba fechada
    /// não segurar a mesa para sempre.
    pub fn com_limite(mut self, limite: Duration) -> HumanAgent {
        self.limite = limite;
        self
    }
}

impl Agent for HumanAgent {
    fn name(&self) -> &str {
        &self.rotulo
    }

    /// Único assento que retorna `true`: é o gatilho de
    /// `cast::collect_mana_activation_actions` (defeito 8) — sem isto o
    /// jogador nunca ganharia a ação de tapar terreno à mão, porque
    /// `enumerate_priority` só a oferece a quem `is_human()` diz que sim.
    fn is_human(&self) -> bool {
        true
    }

    fn decide(&mut self, game: &Game, request: &Request, legal: &[Action]) -> Action {
        // Drena ANTES de qualquer decisão: uma parada pode chegar num passo
        // silencioso, exatamente o silêncio que ela existe para quebrar
        // (defeito 11). Guarda o que não é parada em `pendentes` — não
        // descarta, senão uma resposta de verdade já na fila se perderia.
        self.drenar_paradas();

        // Defeito "concede-nao-concede": uma desistência pendente vence TUDO
        // abaixo — inclusive o caminho silencioso de `vale_perguntar` — pela
        // mesma razão da parada armada logo acima: foi o jogador quem pediu,
        // e um pedido de mão única não pode esperar a próxima vez que o
        // motor decida que há "escolha de verdade" para perguntar. Só
        // dispara quando `Action::Concede` de fato está em `legal` para esta
        // requisição — `Game::ask` (`mtg-core/src/engine/mod.rs`) descarta
        // silenciosamente qualquer ação devolvida que não esteja em `legal`,
        // então devolvê-la fora disso só jogaria a concessão fora sem avisar
        // ninguém. Quando não está (mulligan, combate — `enumerate_priority`
        // é só para janelas de prioridade), a flag continua `true` e a
        // próxima chamada a `decide` deste assento tenta de novo.
        if self.concessao_pendente {
            if let Some(concede) = legal.iter().find(|a| matches!(a, Action::Concede)) {
                self.concessao_pendente = false;
                return concede.clone();
            }
        }

        let parada_armada = self.paradas_armadas.contains(&game.state.step);

        if !vale_perguntar(legal, parada_armada) {
            self.avisar_mana_perdida_em_silencio(game);
            return legal.first().cloned().unwrap_or(Action::PassPriority);
        }

        // Defeito 8, o afogamento que a ativação manual de mana traria: sem
        // isto, TODO passo de prioridade em que o jogador tem uma fonte
        // desvirada vira pergunta — dezenas por turno, só porque o cardápio
        // de mana disponível é sempre "novo" aos olhos de `Cena` (que trava
        // por passo/turno, e o passo muda o tempo todo). Se a única coisa
        // além de passar aqui é tapar mana, a pilha está vazia, e o jogador
        // já recusou uma cena de mana pura NESTE TURNO — a resposta continua
        // sendo não, sem gastar uma pergunta nova para redizer o que ele já
        // disse.
        //
        // A chave é só o TURNO, não o conteúdo do cardápio de fontes (ver o
        // comentário de `mana_only_passou_em`) — comparar o conteúdo era o
        // próprio defeito medido em docs/partidas/verificacao-dos-consertos.md:
        // tapar uma fonte para pagar algo de verdade no meio do turno bastava
        // para reabrir a pergunta, média de 2,37 vezes por turno. Só a pilha
        // deixar de estar vazia (agora há algo real para reagir) ainda
        // cancela a supressão — e a parada armada (defeito 11) também: se o
        // jogador pediu para parar NESTE passo, a recusa que ele deu antes de
        // armar não fala mais por ele.
        if cardapio_so_mana(game, legal).is_some() {
            let recusou_neste_turno = self.mana_only_passou_em == Some(game.state.turn);
            if recusou_neste_turno && !parada_armada {
                return legal.iter().find(|a| a.is_pass()).cloned().unwrap_or(Action::PassPriority);
            }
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
        let itens = legal
            .iter()
            .enumerate()
            .map(|(index, acao)| {
                (
                    index,
                    rotular(game, acao),
                    alvos_de(acao),
                    objetos_de(acao),
                    jogadores_de(acao),
                )
            });
        let mut opcoes: Vec<ChoiceOption> = dobrar_opcoes(itens);
        // Dobrar pode ter deixado uma opção só — três Mountains e nada mais
        // não é escolha. Nesse caso segue sozinho, mesma regra de
        // `vale_perguntar`, só que aplicada depois de saber os rótulos — e a
        // mesma exceção: com parada armada o jogador vê o `Choice` mesmo
        // sendo só "Passar" (cuidado a do defeito 11). Ele clica OK para
        // nada, mas foi ele que pediu ao armar; a alternativa (engolir o
        // passo em silêncio) faria a parada nunca funcionar quando é mais
        // óbvio que devia — a fase sem jogada nenhuma.
        if opcoes.len() <= 1 && !parada_armada {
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
        // decisão duas vezes sem nada ter mudado no meio — a NÃO SER que o
        // passo esteja armado (defeito 11): aí a memória de "ele já passou
        // aqui" é exatamente o que a parada existe para ignorar.
        if !parada_armada && self.passou_em.as_ref() == Some(&cena) {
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
            // O alvo aqui vem dentro da opção de conjurar (`objetos_de`), não
            // numa pergunta própria: a mesa não precisa do tipo.
            kind: None,
            combat_damage: None,
            // A faixa do escolher-várias só vem do Forge (`pickMany` da ponte).
            min: None,
            max: None,
            // Dividir/reordenar/pagar à mão só existem no motor do Forge.
            detalhe: crate::protocol::DetalheDaPergunta::nenhum(),
        };
        if self.saida.blocking_send(quadro).is_err() {
            warn!("humano desconectado antes da pergunta; jogada neutra no lugar dele");
            return self.sem_resposta(game, request, legal);
        }

        // Defeito 9: `DeclareAttackers`/`DeclareBlockers` aceitam também uma
        // atribuição montada par a par pelo cliente, fora do cardápio
        // enumerado acima (`opcoes` continua sendo mandado — é o `Choice` de
        // sempre, útil como cardápio de fallback e para telas antigas — mas
        // deixa de ser a ÚNICA forma de responder). Qualquer outra requisição
        // segue no caminho de índice de sempre.
        let resposta = if matches!(
            request,
            Request::DeclareAttackers { .. } | Request::DeclareBlockers { .. }
        ) {
            self.esperar_combate(game, request, seq, legal)
        } else {
            self.esperar(seq, legal.len()).map(|i| legal[i].clone())
        };

        match resposta {
            Some(escolha) => {
                // Só o passe é lembrado. Qualquer outra escolha muda o jogo,
                // e cena mudada volta a merecer pergunta.
                self.passou_em = if escolha.is_pass() { Some(cena) } else { None };
                // Mesma regra para a supressão de mana pura: só grava quando
                // a cena ERA só-mana e a resposta foi passar. Escolher tapar
                // uma fonte não é "recusa" — reseta, porque o jogador está
                // interagindo com o cardápio, não recusando ele. A chave
                // gravada é só o turno (ver o comentário do campo
                // `mana_only_passou_em`): não importa mais QUAIS fontes
                // estavam no cardápio desta recusa, só que ele recusou uma
                // vez neste turno — e essa recusa vale para qualquer cena de
                // mana pura pelo resto dele.
                self.mana_only_passou_em = if escolha.is_pass() {
                    cardapio_so_mana(game, legal).map(|_| game.state.turn)
                } else {
                    None
                };
                escolha
            }
            None => {
                warn!("humano não respondeu em {:?}; jogada neutra no lugar dele", self.limite);
                self.sem_resposta(game, request, legal)
            }
        }
    }

    fn on_game_end(&mut self, game: &Game, outcome: GameOutcome) {
        self.reserva.on_game_end(game, outcome);
    }

    /// Recusa, e de propósito NÃO delega à reserva. A reserva é bot: deixá-la
    /// aceitar um empate encerraria a partida de uma pessoa sem perguntar a
    /// ela — o "jogo jogar por ele" que `LIMITE_PADRAO` existe para evitar.
    /// Só acontece com dois assentos humanos na mesa (quem oferece não é
    /// consultado); perguntar de verdade pede um quadro novo no protocolo.
    fn accepts_draw(&mut self, _game: &Game) -> bool {
        false
    }
}

/// Dobra ações de rótulo e alvos iguais numa única `ChoiceOption`.
///
/// Recebe `(index, label, chave_de_alvos, objects)` já calculados pelo
/// chamador — separado de `decide` para poder testar a UNIÃO sem montar um
/// `Game` de verdade (`rotular`/`objetos_de` exigem `Game`, esta função não).
/// `index` e `objects` são os da ação individual; `chave_de_alvos` é
/// `alvos_de(acao)`, usada só para decidir se dobra, nunca guardada.
fn dobrar_opcoes(
    itens: impl IntoIterator<Item = (usize, String, Vec<u32>, Vec<u32>, Vec<usize>)>,
) -> Vec<ChoiceOption> {
    let mut vistos: Vec<(String, Vec<u32>)> = Vec::new();
    let mut opcoes: Vec<ChoiceOption> = Vec::new();
    for (index, label, chave_alvos, objects, players) in itens {
        let chave = (label.clone(), chave_alvos);
        if let Some(pos) = vistos.iter().position(|v| v == &chave) {
            // Dobrada: a ação sobrevivente já existe em `opcoes[pos]`. Como
            // `alvos_de` já entra na chave, duas ações só dobram quando
            // diferem no máximo na FONTE (nunca no alvo) — então unir
            // `objects` aqui é unir fontes, nunca misturar alvos de ações
            // diferentes. Sem isto, quatro Islands na mão dobravam num botão
            // só cujo `objects` carregava apenas a primeira Island, e o
            // cliente (que lê `objects` para decidir o que acende como
            // jogável) deixava as outras três mortas na mão.
            for novo in objects {
                if !opcoes[pos].objects.contains(&novo) {
                    opcoes[pos].objects.push(novo);
                }
            }
            // `players` NÃO é unido, ao contrário de `objects`, e a diferença
            // é de significado. Unir fonte é certo: duas Islands dobradas são
            // intercambiáveis, as duas devem acender. Unir alvo de jogador
            // seria errado — a opção sobrevivente passaria a anunciar "acende
            // o jogador 2 e o 3" quando ela atinge um só.
            //
            // Duas ações que miram jogadores diferentes NÃO chegam aqui: a
            // chave de dobra inclui o rótulo, e `detalhe` nomeia o alvo de
            // jogador ("em jogador 2" contra "em jogador 3"), então elas já
            // diferem antes desta linha. Isso é sorte de implementação, não
            // garantia — se `detalhe` um dia parar de nomear o jogador, elas
            // passam a dobrar, e é por isso que este ramo mantém o `players`
            // da primeira em vez de somar: mesmo no dia em que a dobra
            // acontecer indevidamente, ela acende um alvo a menos, nunca um
            // alvo errado.
            continue;
        }
        vistos.push(chave);
        opcoes.push(ChoiceOption { index, label, objects, players });
    }
    opcoes
}

/// Vale parar o jogo e perguntar, ou dá para seguir sozinho?
///
/// **Este é o coração da coisa, não um detalhe.** O motor chama `decide` a
/// cada passagem de prioridade; num turno de Commander isso é dezenas de
/// vezes, e a esmagadora maioria com uma única ação legal (`PassPriority`,
/// porque não há nada conjurável). Perguntar sempre transformaria a partida
/// num interrogatório e o jogador desistiria antes do turno três.
///
/// A regra de base continua a mais conservadora que existe: só pergunta
/// quando há escolha DE VERDADE, isto é, mais de uma ação legal. Isso já
/// elimina o dilúvio, porque é exatamente nos momentos mortos que `legal` tem
/// um item só.
///
/// `parada_armada` é o *stop* de verdade do MTGO que este comentário previa
/// (defeito 11): o jogador escolhe, pelo cardápio de fases, em que passo quer
/// ser parado MESMO sem escolha nenhuma — e aqui é onde essa vontade ganha a
/// preferência sobre a regra de base, com `||`. Não é perguntar por
/// perguntar à toa: é o jogador que pediu, ao armar.
fn vale_perguntar(legal: &[Action], parada_armada: bool) -> bool {
    acoes_de_jogo(legal) > 1 || parada_armada
}

/// Quantas ações da lista são de JOGO — as que mudam a partida.
///
/// `Action::OfferDraw` não conta, e ignorá-la aqui é obrigatório, não uma
/// preferência. Ela é enumerada em TODA janela de prioridade do assento humano
/// (`cast::enumerate_priority`), então contá-la faria `legal.len()` nunca mais
/// valer 1 — e `vale_perguntar` passaria a devolver `true` em todo passo de
/// todo turno, inclusive Untap, Upkeep e Draw, onde não há absolutamente nada
/// a decidir.
///
/// Foi exatamente o que aconteceu em 28/08/2026, medido na tela: o jogador
/// levou uma pergunta no passo de compra cujo único botão era "Propor
/// empate". É o afogamento que o comentário de `Cena` mediu em 64 perguntas
/// por 14 turnos, de volta por uma porta nova.
///
/// Propor empate continua disponível: quando o motor pergunta por um motivo
/// REAL, a opção está lá na lista, no fim. O que ela não pode é ser o motivo
/// da pergunta.
///
/// `Action::Concede` teria o MESMO problema do dia em que `enumerate_priority`
/// (`mtg-core`) passar a incluí-la em toda janela de prioridade do assento
/// humano — hoje ela nunca aparece em `legal` (ver o comentário de
/// `concessao_pendente` em `decide`), então esta linha ainda não muda
/// comportamento nenhum observável; ela só evita que o dia em que
/// `Action::Concede` passar a ser oferecida reabra o mesmo afogamento que
/// `OfferDraw` já tinha aberto uma vez.
fn acoes_de_jogo(legal: &[Action]) -> usize {
    legal
        .iter()
        .filter(|a| !matches!(a, Action::OfferDraw | Action::Concede))
        .count()
}

/// `true` quando vale mandar `ServerFrame::Notice` de mana perdida
/// (`HumanAgent::avisar_mana_perdida_em_silencio`): só quando o pool tem
/// alguma coisa. Pool vazio não perde nada ao fim do passo, e avisar ali
/// seria ruído sem motivo — o mesmo cuidado de `vale_perguntar` contra o
/// dilúvio de perguntas, aplicado a avisos.
///
/// Função pura, separada do envio do frame, para ser testável sem montar um
/// `Game` — mesmo padrão de `dobrar_opcoes`.
fn vale_avisar_mana_perdida(pool: &mtg_core::ManaPool) -> bool {
    !pool.is_empty()
}

/// Identidade de uma cena "só mana": `Some(fontes)` quando `legal` não tem
/// NADA além de `PassPriority` e `Action::ActivateManaAbility`, e a pilha
/// está vazia. `None` em qualquer outro caso — inclusive pilha não-vazia,
/// porque aí há algo de verdade para reagir e a decisão pode ser outra.
///
/// As fontes vêm ordenadas por `(objeto, índice)` para a comparação de
/// igualdade não depender da ORDEM em que `enumerate_priority` as gerou.
fn cardapio_so_mana(
    game: &Game,
    legal: &[Action],
) -> Option<FontesDeMana> {
    if !game.state.stack.is_empty() {
        return None;
    }
    let mut fontes = Vec::new();
    for acao in legal {
        match acao {
            Action::PassPriority => {}
            // Mesma razão de `acoes_de_jogo`: `OfferDraw` aparece em TODA
            // janela do humano, e sem esta linha o `_ => return None` abaixo
            // fazia esta função devolver `None` sempre — matando a supressão
            // de mana-pura inteira (`mana_only_passou_em`) e trazendo de volta
            // o afogamento do defeito 8, uma pergunta "quer tapar?" por passo.
            Action::OfferDraw => {}
            Action::ActivateManaAbility { source, index, color } => {
                fontes.push((*source, *index, *color));
            }
            _ => return None,
        }
    }
    if fontes.is_empty() {
        return None;
    }
    fontes.sort_by_key(|(obj, idx, _)| (obj.0, *idx));
    Some(fontes)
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
        Request::ConfirmOptional { prompt, .. } => substituir_til(prompt),
        Request::ChooseModes { prompt, .. } => substituir_til(prompt),
        Request::SelectObjects { prompt, .. } => substituir_til(prompt),
        Request::ChooseColor { .. } => "Escolher uma cor".to_string(),
        Request::ArrangeCards { .. } => "Organizar as cartas".to_string(),
        Request::GameOver => "Partida encerrada".to_string(),
    }
}

/// Troca o placeholder de auto-referência do template de oráculo ("~", que
/// CR 201.4 usa para "esta carta") por um texto genérico legível.
///
/// Defeito de texto (achado 2, `docs/partidas/mesa-2.md`: prompt cru
/// `"When ~ enters, you may search your library..."`, o `~` nunca virando
/// o nome da carta numa interface toda em português). Esta função resolve
/// só a METADE do defeito que dá para resolver de dentro deste arquivo: o
/// símbolo `~` literal, que sem isto chega à tela do jeito que o motor
/// entende internamente (auto-referência), sem significado nenhum para
/// quem está jogando.
///
/// A outra metade — TRADUZIR o inglês, e trocar `~` pelo NOME de verdade da
/// carta (`"Fountainport Bell"`, não `"esta carta"`) — exige saber qual
/// objeto está sendo resolvido, e essa informação já se perdeu quando o
/// prompt chega até aqui: `Request::ConfirmOptional`/`ChooseModes`/
/// `SelectObjects` (`mtg-core/src/action.rs`) carregam só `String`, sem
/// `ObjectId` de fonte, e `engine::stack::resolve_top` já tirou o item da
/// pilha (`pop()`) antes de pedir a confirmação/seleção — não sobra nada em
/// `game.state.stack` para este arquivo espiar. Resolver de verdade pede um
/// campo novo em `Request` (`mtg-core`), fora do escopo deste arquivo
/// (`crates/mtg-server/src/human.rs`, único que esta tarefa autoriza tocar).
fn substituir_til(prompt: &str) -> String {
    prompt.replace('~', "esta carta")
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

/// Nome do jogador-alvo, para o texto do cardápio.
///
/// Antes disto o rótulo dizia `"jogador N"` 1-INDEXADO
/// (`format!("jogador {}", p.0 + 1)`) enquanto todo o resto da mesa —
/// `jogadores_de`/`jogadores_de_alvos` logo abaixo, o campo `jogadores`
/// que o cliente lê, o `--view`, o log — usa assento 0-indexado. Misturar
/// as duas convenções fez o usuário mirar o assento ERRADO na prática
/// (achado 3, `docs/partidas/mesa-1.md`): "Ativar Implement of Malice
/// (habilidade 1) em jogador 1" resolveu contra `jogadores:[0]` — o
/// assento 1 —, e o descarte seguinte pediu carta do assento 0.
///
/// Em vez de só trocar de convenção (1-indexado em todo lugar, inclusive
/// no assento), mostra o NOME — a solução que o achado 3 já apontava como
/// melhor: nenhum número para o jogador contar errado.
/// Nome legível do defensor de um ataque: jogador, planeswalker ou batalha.
///
/// Sem isto o rótulo de ataque não conseguia dizer contra quem, porque
/// `Defender` não é um objeto nem um jogador — é a união dos três.
fn nome_defensor(game: &Game, d: &Defender) -> String {
    match d {
        Defender::Player(p) => nome_jogador(game, *p),
        Defender::Planeswalker(o) | Defender::Battle(o) => nome(game, *o),
    }
}

fn nome_jogador(game: &Game, p: mtg_core::ids::PlayerId) -> String {
    game.state
        .players
        .get(p.index())
        .map(|j| j.name.clone())
        .unwrap_or_else(|| format!("assento {}", p.index()))
}

fn rotular(game: &Game, acao: &Action) -> String {
    match acao {
        Action::PassPriority => "Passar".to_string(),
        Action::Concede => "Conceder".to_string(),
        Action::OfferDraw => "Propor empate".to_string(),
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
        // Sufixo "(mana)" para não colidir com o rótulo de habilidade
        // ativada comum acima — as duas podem coexistir na mesma fonte. Cor
        // só aparece quando há escolha de verdade (híbrido, "qualquer cor");
        // sem isso duas Mountains e uma terra dual com cor fixa teriam o
        // mesmo rótulo por acaso e a dobra (`dobrar_opcoes`) as uniria certo
        // mesmo assim — mas terra dual com DUAS cores possíveis precisa de
        // rótulos diferentes, senão a escolha de cor vira botão mudo.
        Action::ActivateManaAbility { source, color, .. } => match color {
            Some(c) => format!("Ativar {} (mana: {})", nome(game, *source), cor(c)),
            None => format!("Ativar {} (mana)", nome(game, *source)),
        },
        Action::Mulligan => "Mulligan".to_string(),
        Action::KeepHand => "Ficar com a mão".to_string(),
        Action::PutOnBottom { objects } => format!("Devolver {} ao fundo", lista(game, objects)),
        Action::Attack { assignments } => {
            if assignments.is_empty() {
                "Não atacar".to_string()
            } else {
                // O DEFENSOR entra no rótulo. Numa mesa de quatro, contra quem
                // se ataca é a decisão do turno, e o rótulo jogava o
                // `Defender` fora — `.map(|(o, _)| ...)` descartava o segundo
                // elemento do par. O motor sempre ofereceu a escolha:
                // `combat::attack_options` enumera um `Action::Attack` por
                // defensor legal, e o teste
                // `cardapio_de_ataque_com_um_atacante_oferece_cada_defensor_de_quatro_jogadores`
                // (engine/combat.rs) trava isso. Quem escondia era a etiqueta,
                // e o jogador só descobria contra quem tinha atacado lendo o
                // log depois. Achado em partida: docs/partidas/mesa-1.md, #1.
                let quem: Vec<String> = assignments
                    .iter()
                    .map(|(o, d)| format!("{} → {}", nome(game, *o), nome_defensor(game, d)))
                    .collect();
                format!("Atacar: {}", quem.join(", "))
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
        Action::OrderTriggers { order } => format!("Ordem: {}", lista_gatilhos(game, order)),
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
            TargetChoice::Player(p) => Some(nome_jogador(game, *p)),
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

/// Nomes para a pergunta "Ordenar os gatilhos" (achado 3,
/// `docs/partidas/mesa-2.md`): sem isto, `lista` caía sempre no fallback de
/// `nome` — `"objeto 4294967294"` — porque o `ObjectId` de um item de
/// gatilho ainda não empilhado é um id SENTINELA reservado por
/// `stack::reserve_stack_id` (`mtg-core`, contando de `u32::MAX - 1` para
/// baixo), nunca o id de um objeto de verdade. `game.characteristics` não
/// acha nada nesse índice, sentinela nenhum.
///
/// O NOME de verdade da carta que disparou não sobrevive até aqui: os itens
/// ainda não postos na pilha vivem só numa variável LOCAL de
/// `stack::put_triggers_on_stack`, esvaziados de `game.state.pending_triggers`
/// (`std::mem::take`) antes mesmo de perguntar a ordem — não há nada em
/// `&Game` para este arquivo consultar nesse instante. Resolver de verdade
/// pede um campo novo em `Request::OrderTriggers` (`mtg-core`), fora do
/// escopo deste arquivo.
///
/// O que dá para fazer só com o que chega aqui: tentar o nome de verdade
/// primeiro (`game.characteristics`, à prova de o dia em que `mtg-core`
/// passar a mandar o id real do objeto-fonte) e, quando ele não existir,
/// cair numa numeração ESTÁVEL 1..N entre as opções — a mesma carta ganha o
/// mesmo "Gatilho K" nas duas permutações oferecidas, porque a numeração
/// vem da ordenação canônica do CONJUNTO de ids (igual nas duas), não da
/// posição em `order`. "Ordem: Gatilho 1, Gatilho 2" contra "Ordem: Gatilho
/// 2, Gatilho 1" ao menos deixa COMPARAR as duas opções — os dois números
/// sentinela crus, próximos de `u32::MAX`, não deixavam nem isso.
fn lista_gatilhos(game: &Game, order: &[ObjectId]) -> String {
    let mut canonico: Vec<ObjectId> = order.to_vec();
    canonico.sort_unstable();
    order
        .iter()
        .map(|id| match game.characteristics(*id) {
            Some(c) => c.name,
            None => {
                // `canonico` contém os mesmos ids de `order`, então `id`
                // sempre está lá — `unwrap_or(0)` é só para nunca deixar
                // este texto de exibição entrar em pânico.
                let posicao = canonico.iter().position(|c| c == id).unwrap_or(0);
                format!("Gatilho {}", posicao + 1)
            }
        })
        .collect::<Vec<_>>()
        .join(", ")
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

/// Assentos escolhidos como alvo de jogador, na ordem em que aparecem.
///
/// O gêmeo de `ids_de_alvos` para o outro tipo de alvo. Jogador não tem
/// `ObjectId` — o motor guarda em `TargetChoice::Player`, e o cliente ancora
/// nele por `data-player-id` em vez de `data-card-id`. Enquanto isto não
/// existiu, "Lightning Bolt no jogador 2" chegava ao cliente com uma lista de
/// objetos contendo só a própria Bolt: nenhum alvo para acender, e o jogador
/// sem caminho para escolher — o defeito 7.
fn jogadores_de_alvos(targets: &[TargetChoice]) -> Vec<usize> {
    targets
        .iter()
        .filter_map(|t| match t {
            TargetChoice::Player(p) => Some(p.index()),
            _ => None,
        })
        .collect()
}

/// Assentos que a ação toca como alvo, para o cliente acender o avatar.
///
/// Só `CastSpell`/`ActivateAbility` miram jogador por escolha de alvo. Ataque
/// também tem defensor jogador, mas ele viaja em `Action::Attack` por outro
/// caminho e é montado pelo modo de combate, não por esta lista.
fn jogadores_de(acao: &Action) -> Vec<usize> {
    match acao {
        Action::CastSpell { targets, .. } | Action::ActivateAbility { targets, .. } => {
            jogadores_de_alvos(targets)
        }
        _ => Vec::new(),
    }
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
        Action::ActivateManaAbility { source, .. } => vec![source.0],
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
        | Action::OfferDraw
        | Action::Mulligan
        | Action::KeepHand
        | Action::Confirm { .. }
        | Action::ChooseModes { .. }
        | Action::ChooseColor { .. } => Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    // `unwrap`/`expect` em teste é idiomático: o teste PRECISA explodir quando
    // a premissa falha, e a mensagem de pânico é o relatório. O gate de clippy
    // do projeto liga `unwrap_used`/`expect_used`, que são lints da categoria
    // `restriction` — pensados para código de produção, não para teste. O
    // atributo é interno ao módulo de teste, e não ao arquivo, para que o
    // código de produção acima continue coberto pelo lint.
    #![allow(clippy::unwrap_used, clippy::expect_used)]

    use super::*;
    use std::sync::mpsc;
    use std::sync::Arc;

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

    /// O BUG DO DEFEITO 1: quatro Islands na mão geram quatro `PlayLand`
    /// distintos (fontes diferentes, mesmo rotulo, sem alvo). Eles dobram
    /// numa `ChoiceOption` so — correto, sao intercambiaveis — mas antes do
    /// fix `objects` da sobrevivente carregava SO a fonte da PRIMEIRA acao
    /// dobrada. O cliente le `objects` para decidir qual carta acende como
    /// jogavel, entao as outras tres Islands ficavam mortas na mao: reproduzido
    /// ao vivo como "Island<jogavel,clicavel> Island Island Island".
    ///
    /// Chama `dobrar_opcoes` direto — a mesma função que `decide` usa — em
    /// vez de reimplementar o laço aqui, senão o teste tranca uma cópia da
    /// lógica, não a de produção.
    #[test]
    fn dobra_de_playland_une_todas_as_fontes_em_objects() {
        let legal = [
            Action::PlayLand { object: ObjectId(10), face: 0 },
            Action::PlayLand { object: ObjectId(11), face: 0 },
            Action::PlayLand { object: ObjectId(12), face: 0 },
            Action::PlayLand { object: ObjectId(13), face: 0 },
            Action::PassPriority,
        ];

        let itens = legal.iter().enumerate().map(|(index, acao)| {
            let label = match acao {
                Action::PlayLand { .. } => "Jogar Island".to_string(),
                Action::PassPriority => "Passar".to_string(),
                _ => unreachable!("teste so usa PlayLand e PassPriority"),
            };
            (index, label, alvos_de(acao), objetos_de(acao), jogadores_de(acao))
        });
        let opcoes = dobrar_opcoes(itens);

        let jogar_island = opcoes
            .iter()
            .find(|o| o.label == "Jogar Island")
            .unwrap_or_else(|| panic!("dobra devia sobrar uma opcao 'Jogar Island'"));
        assert_eq!(
            jogar_island.objects,
            vec![10, 11, 12, 13],
            "objects tem que unir as quatro fontes, na ordem de primeira aparicao, \
             senao so a primeira Island acende como jogavel na mao"
        );
    }

    /// ESTES DOIS RÓTULOS SÃO CONTRATO COM A TELA, não texto solto.
    ///
    /// `web/src/components/forge/ForgeMatch.tsx` liga o modo de combate
    /// comparando `choice.prompt` com estas strings exatas. Precisa comparar
    /// porque estar no PASSO `DeclareAttackers` não significa que o motor
    /// esteja pedindo atacantes — no mesmo passo o jogador recebe janelas de
    /// prioridade comuns, e sem criatura apta a requisição nem acontece.
    ///
    /// Sem este teste, renomear a pergunta aqui quebraria o combate na tela
    /// em silêncio: o cliente pararia de abrir o modo, ou pior, voltaria a
    /// abri-lo na pergunta errada — que foi o defeito relatado em 28/08/2026
    /// ("Recusado: esta pergunta não é de combate", com o campo vazio).
    ///
    /// O acoplamento por string é a solução POSSÍVEL hoje, não a boa: o certo
    /// é `ChoiceFrame` carregar o tipo da requisição num campo próprio. Até
    /// lá, este teste é o que segura a ponta.
    #[test]
    fn rotulo_das_perguntas_de_combate_e_contrato_com_a_tela() {
        let atacantes = Request::DeclareAttackers {
            player: mtg_core::ids::PlayerId::P0,
            eligible: Vec::new(),
        };
        let bloqueadores = Request::DeclareBlockers {
            player: mtg_core::ids::PlayerId::P0,
            attackers: Vec::new(),
            eligible: Vec::new(),
        };
        assert_eq!(
            perguntar(&atacantes),
            "Declarar atacantes",
            "ForgeMatch.tsx compara com esta string para abrir o modo de ataque"
        );
        assert_eq!(
            perguntar(&bloqueadores),
            "Declarar bloqueadores",
            "ForgeMatch.tsx compara com esta string para abrir o modo de bloqueio"
        );
    }

    #[test]
    fn uma_acao_legal_nao_pergunta() {
        // O dilúvio de prioridade morre aqui: é justamente nos momentos
        // mortos que só `PassPriority` é legal. Sem parada armada.
        assert!(!vale_perguntar(&[Action::PassPriority], false));
        assert!(!vale_perguntar(&[], false));
        assert!(vale_perguntar(&[Action::PassPriority, Action::Mulligan], false));
    }

    /// REGRESSÃO de 28/08/2026, relatada da tela: no passo de compra apareceu
    /// uma pergunta cujo único botão era "Propor empate".
    ///
    /// `Action::OfferDraw` é enumerada em TODA janela de prioridade do assento
    /// humano, então contá-la fazia `legal.len()` nunca mais valer 1 e o motor
    /// perguntava em todo passo de todo turno. Este teste é o que impede a
    /// porta de reabrir: passar a ser a ÚNICA companhia de `PassPriority` não
    /// pode transformar um momento morto em pergunta.
    #[test]
    fn propor_empate_sozinha_nao_transforma_momento_morto_em_pergunta() {
        assert!(
            !vale_perguntar(&[Action::PassPriority, Action::OfferDraw], false),
            "passar e propor empate não é decisão: é o mesmo momento morto de antes"
        );
        // Mas uma ação de jogo DE VERDADE ao lado continua perguntando, e a
        // oferta segue na lista para quem quiser usá-la.
        assert!(vale_perguntar(
            &[Action::PassPriority, Action::OfferDraw, Action::Mulligan],
            false
        ));
        // E a parada armada continua vencendo tudo (defeito 11).
        assert!(vale_perguntar(&[Action::PassPriority, Action::OfferDraw], true));
    }

    /// O CORAÇÃO do defeito 11: sem o segundo parâmetro, uma parada armada
    /// numa fase onde só dá para passar nunca pararia nada — a UI prometeria
    /// (`PhaseTrack` acende o chip) e o motor não cumpriria. Cuidado (a): o
    /// jogador PEDIU isto ao armar, então perguntar aqui é o comportamento
    /// certo, não ruído.
    #[test]
    fn parada_armada_pergunta_mesmo_com_uma_acao_so() {
        assert!(vale_perguntar(&[Action::PassPriority], true));
        assert!(vale_perguntar(&[], true));
    }

    /// Defeito relatado "virei 3 land e do nada acabou o meu turno": só
    /// avisa quando há de fato mana a perder. Cobre a borda (pool vazio, o
    /// caso comum — nenhuma fonte tapada) e o caso típico (uma fonte de
    /// vermelho tapada e não gasta).
    #[test]
    fn avisa_mana_perdida_so_quando_o_pool_tem_algo() {
        assert!(!vale_avisar_mana_perdida(&mtg_core::ManaPool::default()));
        let mut cheio = mtg_core::ManaPool::default();
        cheio.add(Some(mtg_core::Color::Red), 1);
        assert!(vale_avisar_mana_perdida(&cheio));
    }

    #[test]
    fn resposta_de_pergunta_velha_e_descartada() {
        let (tx, rx) = mpsc::channel();
        let mut agente = HumanAgent::new(
            "eu",
            0,
            tokio::sync::mpsc::channel(1).0,
            rx,
            Box::new(mtg_core::engine::FirstLegalAgent),
        );
        // Chega a resposta da pergunta 1 quando a aberta é a 2.
        tx.send(Resposta::Escolha { seq: 1, index: 0 }).unwrap();
        tx.send(Resposta::Escolha { seq: 2, index: 1 }).unwrap();
        assert_eq!(agente.esperar(2, 2), Some(1));
    }

    #[test]
    fn indice_fora_da_faixa_e_descartado() {
        let (tx, rx) = mpsc::channel();
        let mut agente = HumanAgent::new(
            "eu",
            0,
            tokio::sync::mpsc::channel(1).0,
            rx,
            Box::new(mtg_core::engine::FirstLegalAgent),
        );
        tx.send(Resposta::Escolha { seq: 1, index: 99 }).unwrap();
        tx.send(Resposta::Escolha { seq: 1, index: 0 }).unwrap();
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
                vec![LigacaoHumana { assento: 0, respostas, limite: None }],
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
                    respondo
                        .send(Resposta::Escolha { seq, index: 0 })
                        .expect("motor devia estar ouvindo");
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
        let mut agente = HumanAgent::new(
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

    /// Reserva que aceitaria qualquer empate.
    struct ReservaQueAceita;

    impl Agent for ReservaQueAceita {
        fn name(&self) -> &str {
            "reserva-que-aceita"
        }
        fn decide(&mut self, _game: &Game, _request: &Request, legal: &[Action]) -> Action {
            legal.first().cloned().unwrap_or(Action::PassPriority)
        }
        fn accepts_draw(&mut self, _game: &Game) -> bool {
            true
        }
    }

    /// Achado R4, parte do `HumanAgent`: o empate oferecido a um assento de
    /// GENTE não é repassado à reserva. Ela é bot, e aceitar por ele acabaria a
    /// partida de uma pessoa sem ela ser perguntada.
    #[test]
    fn humano_nao_deixa_a_reserva_aceitar_empate_por_ele() {
        let game = jogo_minimo();
        let (_tx, rx) = std::sync::mpsc::channel();
        let mut humano =
            HumanAgent::new("eu", 0, tokio::sync::mpsc::channel(1).0, rx, Box::new(ReservaQueAceita));
        assert!(!humano.accepts_draw(&game));
    }

    /// Reserva agressiva: escolhe sempre a ÚLTIMA ação legal — jogar terreno,
    /// atacar com tudo. Se ela decidir, o teste vê.
    struct ReservaAgressiva;

    impl Agent for ReservaAgressiva {
        fn name(&self) -> &str {
            "reserva-agressiva"
        }
        fn decide(&mut self, _game: &Game, _request: &Request, legal: &[Action]) -> Action {
            legal.last().cloned().unwrap_or(Action::PassPriority)
        }
    }

    fn humano_sem_resposta(
        saida: tokio::sync::mpsc::Sender<ServerFrame>,
        respostas: Receiver<Resposta>,
    ) -> HumanAgent {
        HumanAgent::new("eu", 0, saida, respostas, Box::new(ReservaAgressiva))
            .com_limite(Duration::from_millis(20))
    }

    /// Achado R4: prazo estourado deixava o bot inteiro jogar pelo humano. O
    /// que sai agora é a jogada que não muda nada por ele.
    #[test]
    fn prazo_estourado_aplica_o_padrao_seguro_e_nao_o_bot() {
        let game = jogo_minimo();
        let p0 = mtg_core::ids::PlayerId::P0;
        let terreno = Action::PlayLand { object: ObjectId(10), face: 0 };
        let casos: [(Request, Vec<Action>, Action); 3] = [
            (Request::Priority { player: p0 }, vec![Action::PassPriority, terreno.clone()], Action::PassPriority),
            (
                Request::Mulligan { player: p0, mulligans_taken: 0 },
                vec![Action::KeepHand, Action::Mulligan],
                Action::KeepHand,
            ),
            (
                Request::DeclareAttackers { player: p0, eligible: vec![ObjectId(10)] },
                vec![
                    Action::Attack { assignments: Vec::new() },
                    Action::Attack { assignments: vec![(ObjectId(10), Defender::Player(mtg_core::ids::PlayerId::P1))] },
                ],
                Action::Attack { assignments: Vec::new() },
            ),
        ];
        for (pedido, legal, seguro) in casos {
            let (tx, mut rx) = tokio::sync::mpsc::channel(8);
            let (_respondo, respostas) = mpsc::channel::<Resposta>();
            let mut agente = humano_sem_resposta(tx, respostas);
            let escolha = agente.decide(&game, &pedido, &legal);
            assert!(matches!(rx.try_recv(), Ok(ServerFrame::Choice { .. })), "{pedido:?}: a pergunta saiu");
            assert_eq!(escolha, seguro, "{pedido:?}: prazo estourado não joga pelo humano");
        }
    }

    /// Borda: requisição sem jogada neutra (escolha obrigatória) continua com
    /// a reserva — não há "passar" para devolver.
    #[test]
    fn prazo_estourado_sem_jogada_neutra_fica_com_a_reserva() {
        let game = jogo_minimo();
        let pedido = Request::Priority { player: mtg_core::ids::PlayerId::P0 };
        // Rótulos diferentes de propósito: duas `PlayLand` dobrariam num botão
        // só e o agente seguiria sem perguntar.
        let legal = [Action::PlayLand { object: ObjectId(10), face: 0 }, Action::Mulligan];
        let (tx, mut rx) = tokio::sync::mpsc::channel(8);
        let (_respondo, respostas) = mpsc::channel::<Resposta>();
        let mut agente = humano_sem_resposta(tx, respostas);
        assert_eq!(agente.decide(&game, &pedido, &legal), Action::Mulligan, "a reserva decide");
        assert!(matches!(rx.try_recv(), Ok(ServerFrame::Choice { .. })), "a pergunta saiu e o prazo estourou");
    }

    /// Achado R4: `pendentes` crescia sem teto — a cada `decide` silencioso o
    /// canal era drenado para dentro dela e nada saía até a próxima pergunta.
    #[test]
    fn pendentes_tem_teto_e_guarda_as_mais_novas() {
        let (respondo, respostas) = mpsc::channel::<Resposta>();
        let mut agente =
            HumanAgent::new("eu", 0, tokio::sync::mpsc::channel(1).0, respostas, Box::new(ReservaQueAceita));
        let total = MAX_RESPOSTAS_NA_FILA * 3;
        for rodada in 0..3 {
            for i in 0..MAX_RESPOSTAS_NA_FILA {
                let seq = u64::try_from(rodada * MAX_RESPOSTAS_NA_FILA + i).expect("cabe");
                respondo.send(Resposta::Escolha { seq, index: 0 }).expect("canal vivo");
            }
            agente.drenar_paradas();
        }
        assert_eq!(agente.pendentes.len(), MAX_RESPOSTAS_NA_FILA, "teto respeitado");
        let ultima = u64::try_from(total - 1).expect("cabe");
        assert!(
            matches!(agente.pendentes.back(), Some(Resposta::Escolha { seq, .. }) if *seq == ultima),
            "a mais nova fica; a velha é a que sai"
        );
    }

    // -------------------------------------------------------------------
    // Defeito 8 — tapar terreno à mão
    // -------------------------------------------------------------------

    /// Monta um `ActivateManaAbility` isolado.
    fn ativar_mana(fonte: u32, color: Option<mtg_core::Color>) -> Action {
        Action::ActivateManaAbility { source: ObjectId(fonte), index: 0, color }
    }

    /// `Game` mínimo — uma carta sintética sem uso nenhum, só para `rotular`
    /// ter um `&Game` de verdade (`nome` cai no fallback "objeto N" para
    /// qualquer id que não exista nele, então o conteúdo da carta não
    /// importa) e para `cardapio_so_mana` ler `state.stack`/`state.turn`.
    fn jogo_minimo() -> Game {
        let def = mtg_core::CardDef {
            id: mtg_core::CardDefId(0),
            name: "Carta de Teste".to_string(),
            mana_cost: mtg_core::ManaCost::FREE,
            type_line: mtg_core::TypeLine {
                supertypes: Vec::new(),
                types: vec![mtg_core::CardType::Land],
                subtypes: Vec::new(),
            },
            color_override: None,
            power: None,
            toughness: None,
            loyalty: None,
            abilities: Vec::new(),
            spell_effect: None,
            spell_targets: Vec::new(),
            oracle_text: String::new(),
            flavor_text: None,
            rarity: mtg_core::Rarity::Common,
            set_code: "TST".to_string(),
            collector_number: String::new(),
            artist: None,
            art_key: None,
        };
        let mut db = mtg_core::CardDatabase::new(vec![def]);
        db.reindex();
        let deck: Vec<mtg_core::CardDefId> = (0..12).map(|_| mtg_core::CardDefId(0)).collect();
        let players = vec![
            mtg_core::PlayerConfig::new("Humano", deck.clone()),
            mtg_core::PlayerConfig::new("Bot", deck),
        ];
        let agents: Vec<Box<dyn mtg_core::engine::Agent>> = vec![
            Box::new(mtg_core::engine::FirstLegalAgent),
            Box::new(mtg_core::engine::FirstLegalAgent),
        ];
        let config = mtg_core::GameConfig { allow_mulligan: false, ..Default::default() };
        Game::new(Arc::new(db), players, agents, config, 7)
            .unwrap_or_else(|e| panic!("montagem de jogo mínimo falhou: {e}"))
    }

    /// `objects` tem que carregar a FONTE — sem isto o cliente não tem em
    /// que se ancorar para destacar/clicar a Mountain no campo (mesmo motivo
    /// documentado em `objetos_de`, agora para a variante nova).
    #[test]
    fn objects_de_ativacao_de_mana_inclui_a_fonte() {
        assert_eq!(objetos_de(&ativar_mana(42, None)), vec![42]);
    }

    /// Duas fontes SEM escolha de cor (terreno básico) são intercambiáveis:
    /// dobram no mesmo botão, e `objects` une as duas — mesma regra que
    /// `dobra_de_playland_une_todas_as_fontes_em_objects` já tranca para
    /// `PlayLand`.
    #[test]
    fn duas_montanhas_desviradas_dobram_no_mesmo_botao() {
        let game = jogo_minimo();
        let legal =
            [Action::PassPriority, ativar_mana(10, None), ativar_mana(11, None)];
        let itens = legal
            .iter()
            .enumerate()
            .map(|(i, a)| (i, rotular(&game, a), alvos_de(a), objetos_de(a), jogadores_de(a)));
        let opcoes = dobrar_opcoes(itens);

        assert_eq!(opcoes.len(), 2, "só 'Passar' e UM 'Ativar' sobrevivem à dobra: {opcoes:?}");
        let ativar = opcoes
            .iter()
            .find(|o| o.label != "Passar")
            .unwrap_or_else(|| panic!("faltou a opção de ativar mana: {opcoes:?}"));
        assert_eq!(ativar.objects, vec![10, 11], "as duas Montanhas têm que estar em objects");
    }

    /// Cor diferente é ESCOLHA diferente (híbrido, "qualquer cor") — os
    /// rótulos não podem ser iguais, senão a dobra junta duas ações que
    /// produzem mana de cores diferentes num botão só, e o clique perde a
    /// escolha.
    #[test]
    fn cores_diferentes_da_mesma_fonte_nao_dobram() {
        let game = jogo_minimo();
        let branco = rotular(&game, &ativar_mana(20, Some(mtg_core::Color::White)));
        let azul = rotular(&game, &ativar_mana(20, Some(mtg_core::Color::Blue)));
        let sem_escolha = rotular(&game, &ativar_mana(20, None));
        assert_ne!(branco, azul);
        assert_ne!(branco, sem_escolha);
    }

    /// `cardapio_so_mana` só reconhece a cena quando não há NADA além de
    /// passar e tapar mana.
    #[test]
    fn cardapio_so_mana_exige_so_pass_e_ativacao_de_mana() {
        let game = jogo_minimo();
        let so_mana = [Action::PassPriority, ativar_mana(1, None), ativar_mana(2, None)];
        let fontes = cardapio_so_mana(&game, &so_mana);
        assert_eq!(
            fontes,
            Some(vec![(ObjectId(1), 0, None), (ObjectId(2), 0, None)]),
            "cardápio tem que listar as duas fontes, ordenadas"
        );

        let com_feitico = [
            Action::PassPriority,
            ativar_mana(1, None),
            Action::CastSpell {
                object: ObjectId(99),
                face: 0,
                targets: Vec::new(),
                x: 0,
                modes: Vec::new(),
                mana_plan: Vec::new(),
            },
        ];
        assert_eq!(
            cardapio_so_mana(&game, &com_feitico),
            None,
            "com mágica lançável no meio, a cena NÃO é só-mana: há decisão de verdade"
        );

        assert_eq!(
            cardapio_so_mana(&game, &[Action::PassPriority]),
            None,
            "sem nenhuma fonte de mana, não há cardápio — e `vale_perguntar` já filtra este caso antes"
        );
    }

    /// A MESMA regressão de 28/08/2026, pelo outro lado.
    ///
    /// `cardapio_so_mana` fecha com `_ => return None`, então `OfferDraw` na
    /// lista fazia ela devolver `None` em toda cena — e `mana_only_passou_em`,
    /// que é a supressão inteira do defeito 8, virou código morto sem que
    /// nenhum teste acusasse. O sintoma seria uma pergunta "quer tapar?" por
    /// passo, o turno inteiro, com todo terreno desvirado na mesa.
    #[test]
    fn propor_empate_nao_quebra_o_cardapio_de_mana_pura() {
        let game = jogo_minimo();
        let com_oferta =
            [Action::PassPriority, Action::OfferDraw, ativar_mana(1, None)];
        let sem_oferta = [Action::PassPriority, ativar_mana(1, None)];
        assert_eq!(
            cardapio_so_mana(&game, &com_oferta),
            cardapio_so_mana(&game, &sem_oferta),
            "a oferta de empate não é ação de mana nem ação de jogo: a cena é a MESMA com e sem ela"
        );
        assert!(
            cardapio_so_mana(&game, &com_oferta).is_some(),
            "com uma fonte desvirada e a pilha vazia, isto continua sendo cena de mana pura"
        );
    }

    /// Pilha não-vazia cancela a supressão: há algo real para reagir, e a
    /// resposta anterior ("não, obrigado") não fala sobre ISSO.
    #[test]
    fn cardapio_so_mana_e_none_com_pilha_ocupada() {
        let mut game = jogo_minimo();
        game.state.stack.push(mtg_core::state::StackItem {
            id: ObjectId(900),
            kind: mtg_core::state::StackItemKind::Spell { object: ObjectId(900) },
            controller: mtg_core::ids::PlayerId::P0,
            card: mtg_core::CardDefId(0),
            face: 0,
            targets: Vec::new(),
            x_value: 0,
            modes: Vec::new(),
            trigger_ctx: mtg_core::state::TriggerContext::default(),
            remembered: Vec::new(),
            optional_confirmed: true,
        });
        let legal = [Action::PassPriority, ativar_mana(1, None)];
        assert_eq!(cardapio_so_mana(&game, &legal), None);
    }

    /// O TESTE QUE IMPORTA: a mesma Mountain desvirada, oferecida em quatro
    /// passos/turnos diferentes, só pergunta UMA vez. É o afogamento que o
    /// defeito 8 traria de volta se `mana_only_passou_em` não existisse —
    /// `Cena` sozinha NÃO bastaria aqui, porque ela trava por passo/turno e
    /// os quatro abaixo são todos diferentes entre si.
    #[test]
    fn ativacao_manual_de_mana_nao_afoga_o_jogador_entre_passos() {
        let mut game = jogo_minimo();
        game.state.turn = 1;
        game.state.step = mtg_core::event::Step::PrecombatMain;
        let legal = [Action::PassPriority, ativar_mana(500, None)];
        let pedido = Request::Priority { player: mtg_core::ids::PlayerId::P0 };

        let (tx, mut rx) = tokio::sync::mpsc::channel(8);
        let (respondo, respostas) = mpsc::channel::<Resposta>();
        let mut agente = HumanAgent::new(
            "eu",
            0,
            tx,
            respostas,
            Box::new(mtg_core::engine::FirstLegalAgent),
        );

        // Primeira vez: cena nova, `mana_only_passou_em` ainda `None` — TEM
        // que perguntar. Manda a resposta ("passar") ANTES: o `send` do
        // `std::sync::mpsc` não bloqueia, e `decide` só lê depois de mandar
        // o `Choice`.
        respondo.send(Resposta::Escolha { seq: 1, index: 0 }).expect("canal de resposta vivo");
        let escolha1 = agente.decide(&game, &pedido, &legal);
        assert!(escolha1.is_pass(), "a resposta simulada foi 'passar'");
        assert!(
            rx.try_recv().is_ok(),
            "primeira vez que a cena aparece TEM que perguntar"
        );

        // DENTRO DO MESMO TURNO o passo muda a cada rodada e o cardápio de
        // mana (a mesma Mountain, ainda desvirada) não muda em nada. É aqui
        // que mora o afogamento: sem a supressão, cada passo destes viraria
        // uma pergunta "quer tapar?" idêntica à que ele acabou de recusar.
        for passo in [
            mtg_core::event::Step::BeginCombat,
            mtg_core::event::Step::DeclareAttackers,
            mtg_core::event::Step::PostcombatMain,
        ] {
            game.state.step = passo;
            let escolha = agente.decide(&game, &pedido, &legal);
            assert!(
                escolha.is_pass(),
                "sem pergunta nova, a supressão devolve o passe sozinha"
            );
            assert!(
                rx.try_recv().is_err(),
                "turno 1, passo {passo:?}: não podia ter perguntado de novo — \
                 mesmo cardápio de mana, pilha vazia, resposta já dada"
            );
        }
    }

    /// O outro lado da moeda do teste acima, e a razão de o turno estar na
    /// chave da supressão.
    ///
    /// A recusa vale para o turno em que foi dada, não para sempre. Antes de
    /// 27/08 ela não expirava, e o efeito foi medido ao vivo: com as mesmas
    /// Montanhas no campo turno após turno, o cardápio continuava idêntico, a
    /// supressão nunca soltava, e o terreno parava de responder ao clique da
    /// segunda vez em diante — o jogador perdia o tap manual pelo resto da
    /// partida. O sintoma era indistinguível do defeito 8 nunca ter sido
    /// corrigido, que é o pior tipo de regressão: parece que a feature não
    /// existe.
    #[test]
    fn a_recusa_de_tapar_mana_expira_no_turno_seguinte() {
        let mut game = jogo_minimo();
        game.state.turn = 1;
        game.state.step = mtg_core::event::Step::PrecombatMain;
        let legal = [Action::PassPriority, ativar_mana(500, None)];
        let pedido = Request::Priority { player: mtg_core::ids::PlayerId::P0 };

        let (tx, mut rx) = tokio::sync::mpsc::channel(8);
        let (respondo, respostas) = mpsc::channel::<Resposta>();
        let mut agente =
            HumanAgent::new("eu", 0, tx, respostas, Box::new(mtg_core::engine::FirstLegalAgent));

        // Turno 1: pergunta, e o jogador recusa.
        respondo.send(Resposta::Escolha { seq: 1, index: 0 }).expect("canal de resposta vivo");
        agente.decide(&game, &pedido, &legal);
        assert!(rx.try_recv().is_ok(), "a primeira pergunta tem que sair");

        // Ainda turno 1: suprimido, como o teste vizinho já prova.
        game.state.step = mtg_core::event::Step::PostcombatMain;
        agente.decide(&game, &pedido, &legal);
        assert!(rx.try_recv().is_err(), "dentro do turno, a recusa vale");

        // TURNO 2, mesmo cardápio: a recusa expirou e o jogador volta a ser
        // perguntado. Sem isto, ele nunca mais tapa terreno à mão.
        game.state.turn = 2;
        game.state.step = mtg_core::event::Step::PrecombatMain;
        respondo.send(Resposta::Escolha { seq: 2, index: 0 }).expect("canal de resposta vivo");
        agente.decide(&game, &pedido, &legal);
        assert!(
            rx.try_recv().is_ok(),
            "turno novo, mesmo cardápio: TEM que perguntar de novo — a recusa \
             vale o turno em que foi dada, não a partida inteira"
        );
    }

    /// O CONSERTO desta tarefa (docs/partidas/verificacao-dos-consertos.md,
    /// seção "Candidato medido, NAO consertado"): a recusa vale para
    /// QUALQUER cena de mana pura dentro do turno, não só para o cardápio
    /// EXATO que foi recusado.
    ///
    /// Reproduz a hipótese que a tarefa pedia para confirmar ou derrubar —
    /// CONFIRMADA: o jogador recusa tapar a fonte 500; no passo seguinte,
    /// AINDA NO MESMO TURNO, aquela fonte já não está mais no cardápio (foi
    /// usada por outro caminho) e uma fonte diferente, 501, ocupa o lugar
    /// dela — o mesmo padrão que "tapar uma fonte para pagar algo de
    /// verdade no meio do turno" produzia ao vivo. Isto é o próprio
    /// mecanismo do vazamento medido: 135 perguntas em 57 pares
    /// (turno, assento), média 2,37 por turno, pior caso 5 no mesmo turno e
    /// assento.
    #[test]
    fn recusa_de_mana_vale_mesmo_com_cardapio_de_fontes_diferente() {
        let mut game = jogo_minimo();
        game.state.turn = 1;
        game.state.step = mtg_core::event::Step::PrecombatMain;
        let legal_a = [Action::PassPriority, ativar_mana(500, None)];
        let pedido = Request::Priority { player: mtg_core::ids::PlayerId::P0 };

        let (tx, mut rx) = tokio::sync::mpsc::channel(8);
        let (respondo, respostas) = mpsc::channel::<Resposta>();
        let mut agente =
            HumanAgent::new("eu", 0, tx, respostas, Box::new(mtg_core::engine::FirstLegalAgent));

        respondo.send(Resposta::Escolha { seq: 1, index: 0 }).expect("canal de resposta vivo");
        let escolha1 = agente.decide(&game, &pedido, &legal_a);
        assert!(escolha1.is_pass(), "a resposta simulada foi 'passar'");
        assert!(rx.try_recv().is_ok(), "primeira vez que a cena aparece TEM que perguntar");

        // MESMO TURNO, passo seguinte, mas o cardápio de fontes MUDOU: a 500
        // sumiu (foi usada) e a 501 apareceu no lugar dela. É exatamente a
        // mudança que a chave por conteúdo enxergava como "cena nova" e que
        // reabria a pergunta.
        game.state.step = mtg_core::event::Step::BeginCombat;
        let legal_b = [Action::PassPriority, ativar_mana(501, None)];
        let escolha2 = agente.decide(&game, &pedido, &legal_b);
        assert!(escolha2.is_pass(), "sem pergunta nova, a supressão devolve o passe sozinha");
        assert!(
            rx.try_recv().is_err(),
            "a recusa dada para a fonte 500 tem que valer também para a cena \
             com a fonte 501: o jogador já disse não a mana pura NESTE \
             TURNO, e o desenho pretendido é uma pergunta por turno, não uma \
             por combinação de fontes distinta"
        );
    }

    // -------------------------------------------------------------------
    // Defeito 9 — ataque/bloqueio montado par a par pelo cliente
    // -------------------------------------------------------------------

    /// `Game` com UM atacante elegível (P0) e um oponente (P1), para exercitar
    /// `esperar_combate` sem montar um cenário de partida inteiro.
    fn jogo_com_atacante() -> (Game, mtg_core::ids::ObjectId) {
        let def = mtg_core::CardDef {
            id: mtg_core::CardDefId(0),
            name: "Recruta de Teste".to_string(),
            mana_cost: mtg_core::ManaCost::FREE,
            type_line: mtg_core::TypeLine {
                supertypes: Vec::new(),
                types: vec![mtg_core::CardType::Creature],
                subtypes: vec!["Test".to_string()],
            },
            color_override: None,
            power: Some(2),
            toughness: Some(2),
            loyalty: None,
            abilities: Vec::new(),
            spell_effect: None,
            spell_targets: Vec::new(),
            oracle_text: String::new(),
            flavor_text: None,
            rarity: mtg_core::Rarity::Common,
            set_code: "TST".to_string(),
            collector_number: String::new(),
            artist: None,
            art_key: None,
        };
        let mut db = mtg_core::CardDatabase::new(vec![def]);
        db.reindex();
        let deck: Vec<mtg_core::CardDefId> = (0..12).map(|_| mtg_core::CardDefId(0)).collect();
        let players = vec![
            mtg_core::PlayerConfig::new("Humano", deck.clone()),
            mtg_core::PlayerConfig::new("Bot", deck),
        ];
        let agents: Vec<Box<dyn mtg_core::engine::Agent>> = vec![
            Box::new(mtg_core::engine::FirstLegalAgent),
            Box::new(mtg_core::engine::FirstLegalAgent),
        ];
        let config = mtg_core::GameConfig { allow_mulligan: false, ..Default::default() };
        let mut game = Game::new(Arc::new(db), players, agents, config, 7)
            .unwrap_or_else(|e| panic!("montagem de jogo mínimo falhou: {e}"));

        use mtg_core::engine::turn;
        use mtg_core::zone::ZoneId;
        let a1 = turn::zone_objects(&game, ZoneId::library(mtg_core::ids::PlayerId::P0))
            .into_iter()
            .find(|id| game.state.object(*id).is_some_and(|o| o.card == mtg_core::CardDefId(0)))
            .unwrap_or_else(|| panic!("nenhuma cópia da criatura de teste na biblioteca"));
        turn::move_object(&mut game, a1, ZoneId::BATTLEFIELD);
        if let Some(obj) = game.state.object_mut(a1) {
            obj.summoning_sick = false;
        }
        (game, a1)
    }

    /// Uma atribuição montada pelo cliente, válida, é aceita — mesmo sem
    /// passar pelo cardápio enumerado (`legal`) que `ServerFrame::Choice`
    /// mandou. Nenhum `Rejected` deve sair.
    #[test]
    fn esperar_combate_aceita_ataque_montado_valido() {
        let (game, a1) = jogo_com_atacante();
        let request = Request::DeclareAttackers {
            player: mtg_core::ids::PlayerId::P0,
            eligible: vec![a1],
        };
        let legal = game.legal_actions_for(&request);

        let (tx, mut rx) = tokio::sync::mpsc::channel(8);
        let (respondo, respostas) = mpsc::channel::<Resposta>();
        let mut agente = HumanAgent::new("eu", 0, tx, respostas, Box::new(mtg_core::engine::FirstLegalAgent));

        let montado = vec![(a1, Defender::Player(mtg_core::ids::PlayerId::P1))];
        respondo
            .send(Resposta::Ataque { seq: 1, assignments: montado.clone() })
            .expect("canal de resposta vivo");

        let resultado = agente.esperar_combate(&game, &request, 1, &legal);
        assert_eq!(resultado, Some(Action::Attack { assignments: montado }));
        assert!(rx.try_recv().is_err(), "atribuição válida não gera Rejected");
    }

    /// CR 508.1d — declarar ZERO atacantes é resposta legítima, não estado
    /// incompleto. É o "eu não quero atacar", e o jogador precisa conseguir
    /// sair do passo de combate por ele.
    ///
    /// Relatado da tela em 28/08/2026: *"ficou perguntando para eu confirmar
    /// o ataque mas não tem como confirmar ataque, eu não quero atacar"*. O
    /// caminho estava certo do socket para baixo — este teste é o que garante
    /// que continue: se `validate_attack_assignment` um dia passar a recusar
    /// lista vazia, o jogador fica preso no passo de combate sem saída, e o
    /// sintoma seria indistinguível de botão quebrado.
    #[test]
    fn esperar_combate_aceita_declarar_zero_atacantes() {
        let (game, a1) = jogo_com_atacante();
        let request = Request::DeclareAttackers {
            player: mtg_core::ids::PlayerId::P0,
            eligible: vec![a1],
        };
        let legal = game.legal_actions_for(&request);

        let (tx, mut rx) = tokio::sync::mpsc::channel(8);
        let (respondo, respostas) = mpsc::channel::<Resposta>();
        let mut agente =
            HumanAgent::new("eu", 0, tx, respostas, Box::new(mtg_core::engine::FirstLegalAgent));

        respondo
            .send(Resposta::Ataque { seq: 1, assignments: Vec::new() })
            .expect("canal de resposta vivo");

        let resultado = agente.esperar_combate(&game, &request, 1, &legal);
        assert_eq!(
            resultado,
            Some(Action::Attack { assignments: Vec::new() }),
            "declarar zero atacantes tem que ser aceito — é como o jogador diz 'não vou atacar'"
        );
        assert!(
            rx.try_recv().is_err(),
            "não atacar não é ilegal: nenhum Rejected pode sair, senão a tela trava no passo de combate"
        );
    }

    /// O CORAÇÃO da recusa observável: uma atribuição ilegal (id inventado)
    /// NÃO fecha a pergunta em silêncio — manda `ServerFrame::Rejected` e
    /// segue esperando dentro do MESMO `seq`. Uma segunda tentativa, agora
    /// válida, é aceita sem pergunta nova.
    #[test]
    fn esperar_combate_recusa_ataque_ilegal_e_aceita_a_correcao_depois() {
        let (game, a1) = jogo_com_atacante();
        let request = Request::DeclareAttackers {
            player: mtg_core::ids::PlayerId::P0,
            eligible: vec![a1],
        };
        let legal = game.legal_actions_for(&request);

        let (tx, mut rx) = tokio::sync::mpsc::channel(8);
        let (respondo, respostas) = mpsc::channel::<Resposta>();
        let mut agente = HumanAgent::new("eu", 0, tx, respostas, Box::new(mtg_core::engine::FirstLegalAgent));

        let inventado = ObjectId(999_999);
        respondo
            .send(Resposta::Ataque {
                seq: 1,
                assignments: vec![(inventado, Defender::Player(mtg_core::ids::PlayerId::P1))],
            })
            .expect("canal de resposta vivo");
        let corrigido = vec![(a1, Defender::Player(mtg_core::ids::PlayerId::P1))];
        respondo
            .send(Resposta::Ataque { seq: 1, assignments: corrigido.clone() })
            .expect("canal de resposta vivo");

        let resultado = agente.esperar_combate(&game, &request, 1, &legal);
        assert_eq!(
            resultado,
            Some(Action::Attack { assignments: corrigido }),
            "a correção enviada em seguida tem de ser aceita, sem nova pergunta"
        );

        match rx.try_recv() {
            Ok(ServerFrame::Rejected { seq, .. }) => assert_eq!(seq, 1),
            outro => panic!("esperava ServerFrame::Rejected para a tentativa inválida, veio {outro:?}"),
        }
    }

    /// Uma `Resposta::Bloqueio` chegando durante um `DeclareAttackers` (tipo
    /// errado para a requisição em aberto) é recusada do mesmo jeito — não é
    /// tratada como ruído silencioso igual a um `seq` velho, porque É uma
    /// resposta a ESTA pergunta, só que do tipo errado.
    #[test]
    fn esperar_combate_recusa_tipo_de_resposta_incompativel_com_a_requisicao() {
        let (game, a1) = jogo_com_atacante();
        let request = Request::DeclareAttackers {
            player: mtg_core::ids::PlayerId::P0,
            eligible: vec![a1],
        };
        let legal = game.legal_actions_for(&request);

        let (tx, mut rx) = tokio::sync::mpsc::channel(8);
        let (respondo, respostas) = mpsc::channel::<Resposta>();
        let mut agente = HumanAgent::new("eu", 0, tx, respostas, Box::new(mtg_core::engine::FirstLegalAgent));

        respondo
            .send(Resposta::Bloqueio { seq: 1, assignments: vec![(a1, a1)] })
            .expect("canal de resposta vivo");
        respondo
            .send(Resposta::Escolha { seq: 1, index: 0 })
            .expect("canal de resposta vivo");

        let resultado = agente.esperar_combate(&game, &request, 1, &legal);
        assert_eq!(
            resultado,
            Some(legal[0].clone()),
            "depois da recusa, a escolha de cardápio de sempre ainda funciona"
        );
        assert!(matches!(rx.try_recv(), Ok(ServerFrame::Rejected { .. })));
    }

    /// Fase 3 da ponte: `divide`/`order` são respostas do motor do Forge. No
    /// motor MTGPRO elas chegam como forma errada — numa pergunta comum e
    /// numa de combate —, são recusadas com motivo, e a pergunta continua
    /// aceitando o índice de sempre. Com `seq` velho, só o aviso de atraso.
    #[test]
    fn divisao_e_ordem_no_motor_mtgpro_sao_recusadas_e_a_pergunta_segue() {
        let (tx, mut rx) = tokio::sync::mpsc::channel(8);
        let (respondo, respostas) = mpsc::channel::<Resposta>();
        let mut agente = HumanAgent::new("eu", 0, tx, respostas, Box::new(mtg_core::engine::FirstLegalAgent));
        for r in [
            Resposta::Divisao { seq: 1, quantias: vec![1, 2] },
            Resposta::Ordem { seq: 1, topo: vec![0], fundo: vec![] },
            Resposta::Divisao { seq: 0, quantias: vec![] },
            Resposta::Escolha { seq: 1, index: 1 },
        ] {
            respondo.send(r).expect("canal de resposta vivo");
        }
        assert_eq!(agente.esperar(1, 2), Some(1), "depois das recusas, o índice ainda fecha a pergunta");
        for _ in 0..2 {
            match rx.try_recv() {
                Ok(ServerFrame::Rejected { seq, message }) => {
                    assert_eq!(seq, 1);
                    assert!(message.contains("dividir"), "{message}");
                }
                outro => panic!("esperava Rejected, veio {outro:?}"),
            }
        }

        let (game, a1) = jogo_com_atacante();
        let request = Request::DeclareAttackers { player: mtg_core::ids::PlayerId::P0, eligible: vec![a1] };
        let legal = game.legal_actions_for(&request);
        respondo.send(Resposta::Ordem { seq: 2, topo: vec![], fundo: vec![] }).expect("canal de resposta vivo");
        respondo.send(Resposta::Escolha { seq: 2, index: 0 }).expect("canal de resposta vivo");
        assert_eq!(agente.esperar_combate(&game, &request, 2, &legal), Some(legal[0].clone()));
        let recusas: Vec<String> = std::iter::from_fn(|| rx.try_recv().ok())
            .filter_map(|f| match f {
                ServerFrame::Rejected { message, .. } => Some(message),
                _ => None,
            })
            .collect();
        assert_eq!(recusas, vec!["esta pergunta é de combate".to_string()]);
    }

    // -------------------------------------------------------------------
    // Defeito 11 — parada armada numa fase (stop de verdade)
    // -------------------------------------------------------------------

    /// (1) Sem parada armada, um passo em que só dá pra passar NÃO gera
    /// pergunta — a regra de sempre (`vale_perguntar`), que continua sendo o
    /// padrão: não armar nada por padrão é o cuidado (a) do defeito 11.
    #[test]
    fn sem_parada_armada_passo_de_uma_acao_so_nao_pergunta() {
        let game = jogo_minimo();
        let legal = [Action::PassPriority];
        let pedido = Request::Priority { player: mtg_core::ids::PlayerId::P0 };

        let (tx, mut rx) = tokio::sync::mpsc::channel(8);
        let (_respondo, respostas) = mpsc::channel::<Resposta>();
        let mut agente =
            HumanAgent::new("eu", 0, tx, respostas, Box::new(mtg_core::engine::FirstLegalAgent));

        let escolha = agente.decide(&game, &pedido, &legal);
        assert!(escolha.is_pass(), "única ação legal é passar");
        assert!(
            rx.try_recv().is_err(),
            "sem parada armada, um passo de uma ação só não deve gerar Choice"
        );
    }

    /// (2) Com a parada armada NAQUELE passo, o MESMO cardápio de uma ação
    /// só GERA pergunta — a promessa que o comentário de `Cena` fazia desde
    /// antes deste defeito, cumprida: o jogador clica no chip da fase, e o
    /// motor de fato para ali, mesmo sem nada além de "Passar" para escolher.
    ///
    /// A resposta à pergunta que isto vai gerar já entra na fila ANTES de
    /// chamar `decide` (mesmo truque de
    /// `ativacao_manual_de_mana_nao_afoga_o_jogador_entre_passos`: o `send`
    /// do `std::sync::mpsc` não bloqueia). Isso também prova, de passagem,
    /// que `drenar_paradas` NÃO perde essa resposta ao tirar a `ArmarParada`
    /// da frente dela — vai para `pendentes`, não para o lixo.
    #[test]
    fn com_parada_armada_o_mesmo_passo_pergunta() {
        let mut game = jogo_minimo();
        game.state.turn = 1;
        game.state.step = mtg_core::event::Step::PrecombatMain;
        let legal = [Action::PassPriority];
        let pedido = Request::Priority { player: mtg_core::ids::PlayerId::P0 };

        let (tx, mut rx) = tokio::sync::mpsc::channel(8);
        let (respondo, respostas) = mpsc::channel::<Resposta>();
        let mut agente =
            HumanAgent::new("eu", 0, tx, respostas, Box::new(mtg_core::engine::FirstLegalAgent));

        respondo
            .send(Resposta::ArmarParada {
                passo: mtg_core::event::Step::PrecombatMain,
                armar: true,
            })
            .expect("canal de resposta vivo");
        // seq começa em 1 na primeira pergunta deste agente.
        respondo.send(Resposta::Escolha { seq: 1, index: 0 }).expect("canal de resposta vivo");

        let escolha = agente.decide(&game, &pedido, &legal);
        assert!(escolha.is_pass(), "a única ação legal continua sendo passar");
        match rx.try_recv() {
            Ok(ServerFrame::Choice { options, .. }) => {
                assert_eq!(options.len(), 1, "só 'Passar' era legal");
            }
            outro => panic!(
                "parada armada devia gerar Choice mesmo com 1 ação legal, veio {outro:?}"
            ),
        }
    }

    // -------------------------------------------------------------------
    // rotulos-que-enganam — três defeitos de texto (human.rs), confirmados
    // ao vivo em docs/partidas/mesa-1.md e docs/partidas/mesa-2.md
    // -------------------------------------------------------------------

    /// O BUG DO ACHADO 3 (`docs/partidas/mesa-1.md`): o rótulo de alvo de
    /// jogador dizia `"jogador N"` 1-INDEXADO enquanto o campo estruturado
    /// que o cliente lê (`jogadores_de`) e todo o resto da mesa (log,
    /// `--view`) usam assento 0-INDEXADO. Reproduzido ao vivo: "em jogador
    /// 1" resolveu contra `jogadores:[0]` — o assento 1 —, e o descarte
    /// seguinte pediu carta do assento 0.
    ///
    /// A correção mostra o NOME em vez de qualquer número, então o teste
    /// crava as duas metades do contrato: o texto tem que trazer o nome
    /// certo (não o número), e o campo estruturado continua 0-indexado sem
    /// mudar — são as DUAS coisas que tinham convenções diferentes.
    /// O rótulo de ataque tem que dizer CONTRA QUEM.
    ///
    /// Achado jogando (docs/partidas/mesa-1.md, #1): numa mesa de quatro, o
    /// cardápio oferecia "Atacar com X" e o jogador só descobria o defensor
    /// lendo o log depois. O motor nunca teve culpa — `combat::attack_options`
    /// enumera um `Action::Attack` por defensor legal — quem escondia era esta
    /// etiqueta, que descartava o `Defender` do par.
    #[test]
    fn rotulo_de_ataque_nomeia_o_defensor() {
        let game = jogo_minimo(); // assento 0 = "Humano", assento 1 = "Bot"
        let acao = Action::Attack {
            assignments: vec![(ObjectId(50), Defender::Player(mtg_core::ids::PlayerId(1)))],
        };

        let rotulo = rotular(&game, &acao);
        assert!(
            rotulo.contains("Bot"),
            "sem o nome do defensor, duas opções de ataque diferentes ficam com              rótulo idêntico e a escolha vira sorteio: {rotulo}"
        );

        // O par negativo: "não atacar" continua sem defensor nenhum, e não pode
        // ganhar uma seta apontando para lugar nenhum.
        let nao_atacar = Action::Attack { assignments: Vec::new() };
        let rotulo = rotular(&game, &nao_atacar);
        assert_eq!(rotulo, "Não atacar", "a opção de não atacar não tem defensor: {rotulo}");
    }

    #[test]
    fn alvo_de_jogador_usa_nome_e_nao_numero_1indexado() {
        let game = jogo_minimo(); // assento 0 = "Humano", assento 1 = "Bot"
        let alvo = mtg_core::ids::PlayerId(1);
        let acao = Action::ActivateAbility {
            source: ObjectId(50),
            index: 0,
            targets: vec![TargetChoice::Player(alvo)],
            x: 0,
            mana_plan: Vec::new(),
        };

        let rotulo = rotular(&game, &acao);
        assert!(
            rotulo.contains("Bot"),
            "o rótulo tem que nomear o jogador do assento 1 (\"Bot\"), não numerá-lo: {rotulo}"
        );
        assert!(
            !rotulo.contains("jogador 1") && !rotulo.contains("jogador 2"),
            "o número 1-indexado antigo não pode mais aparecer, ele é exatamente \
             a mistura de convenção que mirou o assento errado: {rotulo}"
        );
        // O campo que o cliente usa para acender o avatar do alvo continua
        // 0-indexado — mesmo assento que o nome no texto acima descreve.
        assert_eq!(
            jogadores_de(&acao),
            vec![1],
            "texto e dado estruturado têm que apontar para o MESMO assento"
        );
    }

    /// Sem `PlayerState` (função pura testada com `Game` mínimo mesmo assim,
    /// via `jogo_minimo`), o fallback por índice ("assento N", 0-indexado)
    /// continua consistente com o resto da mesa — nunca reintroduz o
    /// 1-indexado que causou o achado 3.
    #[test]
    fn nome_jogador_cai_em_assento_0indexado_sem_nome_conhecido() {
        let game = jogo_minimo();
        // Assento fora da mesa (só 2 jogadores em `jogo_minimo`): sem nome
        // para consultar, tem que cair no formato 0-indexado, nunca em
        // "jogador N" 1-indexado.
        assert_eq!(nome_jogador(&game, mtg_core::ids::PlayerId(5)), "assento 5");
    }

    /// O BUG DO ACHADO 3 (`docs/partidas/mesa-2.md`): "Ordenar os gatilhos"
    /// mostrava os ids SENTINELA internos (`u32::MAX - 1`, `u32::MAX - 2`) —
    /// "Ordem: objeto 4294967294, objeto 4294967293" — impossível de decidir
    /// sem ler o JSON cru.
    ///
    /// `human.rs` não tem como recuperar o NOME de verdade da carta aqui
    /// (ver o comentário de `lista_gatilhos`: a informação já se perdeu em
    /// `mtg-core` antes da pergunta chegar), então o que este teste tranca é
    /// a metade que dá para consertar deste lado: nenhum número gigante
    /// sentinela aparece mais, e a MESMA numeração estável identifica o
    /// mesmo gatilho nas duas permutações oferecidas — dá para comparar as
    /// opções, que é o que a mesa não deixava fazer.
    #[test]
    fn ordenar_gatilhos_nao_mostra_ids_sentinela_e_numera_estavel() {
        let game = jogo_minimo();
        let a = ObjectId(u32::MAX - 1);
        let b = ObjectId(u32::MAX - 2);

        let ordem_1 = Action::OrderTriggers { order: vec![a, b] };
        let ordem_2 = Action::OrderTriggers { order: vec![b, a] };
        let rotulo_1 = rotular(&game, &ordem_1);
        let rotulo_2 = rotular(&game, &ordem_2);

        for rotulo in [&rotulo_1, &rotulo_2] {
            assert!(
                !rotulo.contains("4294967294") && !rotulo.contains("4294967293"),
                "id sentinela cru não pode chegar à tela: {rotulo}"
            );
        }
        // `b` é o menor id, então ganha "Gatilho 1" nas DUAS permutações —
        // é essa estabilidade que deixa comparar "Ordem: Gatilho 1, Gatilho 2"
        // com "Ordem: Gatilho 2, Gatilho 1" e saber que é o MESMO par invertido.
        assert_eq!(rotulo_1, "Ordem: Gatilho 2, Gatilho 1");
        assert_eq!(rotulo_2, "Ordem: Gatilho 1, Gatilho 2");
    }

    /// O BUG DO ACHADO 2 (`docs/partidas/mesa-2.md`): prompt cru "When ~
    /// enters, you may search your library for a basic land card, reveal it,
    /// then shuffle and put that card on top" — o `~` (CR 201.4,
    /// auto-referência) nunca virava o nome da carta nem nada legível, numa
    /// interface toda em português.
    ///
    /// `human.rs` não sabe qual carta é (ver o comentário de
    /// `substituir_til`: a informação também já se perdeu em `mtg-core`),
    /// então este teste tranca só a metade que dá para consertar aqui: o
    /// símbolo `~` cru nunca chega à tela.
    #[test]
    fn confirmacao_opcional_nao_mostra_til_cru() {
        let pedido = Request::ConfirmOptional {
            player: mtg_core::ids::PlayerId::P0,
            prompt: "When ~ enters, you may search your library for a basic land card, \
                      reveal it, then shuffle and put that card on top"
                .to_string(),
        };
        let texto = perguntar(&pedido);
        assert!(!texto.contains('~'), "o placeholder cru não pode chegar à tela: {texto}");
        assert!(
            texto.contains("esta carta"),
            "o lugar do '~' precisa virar algo legível: {texto}"
        );
    }

    // -------------------------------------------------------------------
    // Defeito "concede-nao-concede" — o dock manda `Resposta::Conceder`
    // -------------------------------------------------------------------

    /// O CORAÇÃO do defeito: uma `Resposta::Conceder` pendente faz `decide`
    /// devolver `Action::Concede` na hora, SEM passar pelo `Choice` de
    /// sempre — mesmo quando `vale_perguntar` sozinho diria que não há nada
    /// para perguntar aqui (`Action::Concede` é excluído de `acoes_de_jogo`,
    /// então `[PassPriority, Concede]` conta como 1 ação de jogo só, igual
    /// `[PassPriority, OfferDraw]`). Sem o atalho no topo de `decide`, este
    /// cardápio cairia direto no `return legal.first()` de
    /// `!vale_perguntar` — e a concessão seria descartada em silêncio, o
    /// MESMO defeito de novo, só que um passo mais para dentro do servidor.
    #[test]
    fn concessao_pendente_dispara_concede_quando_o_motor_oferece() {
        let game = jogo_minimo();
        let legal = [Action::PassPriority, Action::Concede];
        let pedido = Request::Priority { player: mtg_core::ids::PlayerId::P0 };

        let (tx, mut rx) = tokio::sync::mpsc::channel(8);
        let (respondo, respostas) = mpsc::channel::<Resposta>();
        let mut agente =
            HumanAgent::new("eu", 0, tx, respostas, Box::new(mtg_core::engine::FirstLegalAgent));

        respondo.send(Resposta::Conceder).expect("canal de resposta vivo");

        let escolha = agente.decide(&game, &pedido, &legal);
        assert!(
            matches!(escolha, Action::Concede),
            "concessão pendente com Action::Concede em legal devia devolvê-la, veio {escolha:?}"
        );
        assert!(
            rx.try_recv().is_err(),
            "concessão pendente não deveria abrir um Choice — a decisão já está tomada"
        );
    }

    /// O outro lado: hoje `Action::Concede` NUNCA está em `legal` de verdade
    /// (`cast::enumerate_priority` não a enumera — ver o comentário de
    /// `concessao_pendente`), então uma `Resposta::Conceder` que chega não
    /// pode travar nem alterar a decisão da janela ATUAL. Ela também não
    /// pode ser jogada fora: fica pendente e dispara na PRÓXIMA chamada a
    /// `decide` deste assento em que `Action::Concede` finalmente aparecer —
    /// exercitado aqui com duas chamadas seguidas, a segunda já com
    /// `Action::Concede` no cardápio.
    #[test]
    fn concessao_pendente_sem_concede_em_legal_espera_a_proxima_chamada() {
        let game = jogo_minimo();
        let pedido = Request::Priority { player: mtg_core::ids::PlayerId::P0 };

        let (tx, mut rx) = tokio::sync::mpsc::channel(8);
        let (respondo, respostas) = mpsc::channel::<Resposta>();
        let mut agente =
            HumanAgent::new("eu", 0, tx, respostas, Box::new(mtg_core::engine::FirstLegalAgent));

        respondo.send(Resposta::Conceder).expect("canal de resposta vivo");

        // Primeira chamada: só `PassPriority` legal, `Action::Concede`
        // AUSENTE — o comportamento tem que ser idêntico ao de
        // `sem_parada_armada_passo_de_uma_acao_so_nao_pergunta`, como se a
        // concessão pendente nem existisse.
        let legal_sem_concede = [Action::PassPriority];
        let primeira = agente.decide(&game, &pedido, &legal_sem_concede);
        assert!(primeira.is_pass(), "sem Concede em legal, só resta passar");
        assert!(
            rx.try_recv().is_err(),
            "sem Concede em legal, a concessão pendente não deve gerar Choice nenhum"
        );

        // Segunda chamada: agora `Action::Concede` está no cardápio (o
        // motor "acordou" para a possibilidade) — a concessão que ficou
        // pendente da rodada anterior dispara aqui, sem precisar de uma
        // segunda `Resposta::Conceder`.
        let legal_com_concede = [Action::PassPriority, Action::Concede];
        let segunda = agente.decide(&game, &pedido, &legal_com_concede);
        assert!(
            matches!(segunda, Action::Concede),
            "concessão que ficou pendente devia disparar assim que Concede aparece em legal, veio {segunda:?}"
        );
    }
}
