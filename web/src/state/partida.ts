/**
 * A lógica da store da partida, sem transporte nem disco.
 *
 * Mora fora de `matchStore.ts` para o `node --test` alcançar: aquele módulo
 * liga a store ao `MatchSocket` de verdade (que lê `import.meta.env` via
 * `net/api.ts`), ao histórico em `localStorage` e ao cache da mesa — nada
 * disso carrega fora do bundler. Aqui as três coisas chegam injetadas
 * (`DependenciasDaPartida`), e o teste troca cada uma por um dublê.
 *
 * Os imports de VALOR levam `.ts` (o carregador do Node não completa
 * extensão); os de tipo somem na remoção de tipos e ficam como o resto do
 * projeto.
 */
import type { StateCreator } from 'zustand'
import type { MatchSocketStatus } from '../net/matchSocket'
import type { FimDePartida } from '../components/profile/historico'
import type { MatchStore, TableSetup } from './matchStore'
import { encerraPerguntaNaTela, findPassOption } from './cardapioDoPrompt.ts'
import { RASTRO_VAZIO, registrarNoRastro } from './avisoDePasse.ts'
import type { FatoDoPasse, RastroDoPasse } from './avisoDePasse'
import { pausaAposEventoMs } from '../types/protocol.ts'
import type {
  CardView,
  ChoiceFrame,
  ClientFrame,
  Defender,
  DoneFrame,
  GameView,
  MatchEvent,
  ObjectId,
  PlayerId,
  ServerFrame,
  StartFrame,
} from '../types/protocol'

/** O que a store usa do transporte. `MatchSocket` cumpre; o teste finge. */
export interface ConexaoDaPartida {
  start: (frame: StartFrame) => void
  /** `false` quando o frame não saiu (socket fechado, ou modo offline). */
  send: (frame: ClientFrame) => boolean
  close: () => void
}

export interface OuvintesDaConexao {
  onFrame: (frame: ServerFrame) => void
  onStatus: (status: MatchSocketStatus) => void
}

export interface DependenciasDaPartida {
  /** Abre o transporte de UMA partida. Chamado a cada `start`. */
  abrirConexao: (ouvintes: OuvintesDaConexao) => ConexaoDaPartida
  /** Grava a partida encerrada no histórico (`registrarFimDePartida`). */
  registrarFim: (fim: FimDePartida) => void
  /** Esquece o cache de identidade da mesa (`forge/matchState.ts`). */
  esquecerMesa: () => void
  /** Relógio de parede, em ms (`Date.now` no app). Marca a chegada da pergunta. */
  agora: () => number
  /**
   * Cada quadro do servidor na CHEGADA, antes da fila — que pode levar
   * segundos para tocar o que ele traz. É por aqui que a pré-carga das imagens
   * (`card/preCargaDeImpressas.ts`) acha a mão e os comandantes a tempo.
   * Opcional: o teste e a mesa sem imagem passam sem.
   */
  aoReceberQuadro?: (frame: ServerFrame, setup: TableSetup | null) => void
}

/** Uma pergunta guardada atrás da fila, com a hora em que chegou. */
interface PerguntaGuardada {
  frame: ChoiceFrame
  recebidaEm: number
}

/**
 * O que a mesa diz quando a conexão cai no meio da partida. O servidor não
 * guarda a mesa sem o socket (`sim.rs`, partida órfã encerrada), então não há
 * "reconectando": há voltar ao menu.
 */
export const MENSAGEM_CONEXAO_PERDIDA =
  'A conexão com o motor caiu, e a partida acabou junto com ela. Volte ao menu para começar outra.'

/**
 * Pausar só vale com mesa sem humano — o mesmo critério do servidor
 * (`routes.rs::reproducao_pode_pausar`), que ignora `pause` com humano.
 */
export function reproducaoPodePausar(assentos: readonly { human?: boolean }[]): boolean {
  return !assentos.some((assento) => assento.human === true)
}

/**
 * Um evento e, quando ele fecha um frame do servidor, o `GameView` que passa a
 * valer depois dele. Aplicar a view só no fim do frame é o que permite animar:
 * se ela entrasse na chegada do frame, o tabuleiro pularia para o resultado
 * antes de qualquer animação rodar.
 */
interface QueuedEvent {
  event: MatchEvent
  viewAfter: GameView | null
  /**
   * Chegou antes do primeiro `turnStart` da partida: embaralhar, mãos
   * iniciais, mulligans. Vai para a tela de uma vez (`aplicarPreparo`).
   */
  preparo: boolean
}

const MIN_FRAME_MS = 40
const MIN_SPEED = 0.25
/** Teto de velocidade — também o valor "instantâneo" que
 *  `forge/panels/DockPanel.tsx#speedCycle` usa como último degrau do ciclo.
 *  Exportado por isso: sem isto o dock teria que repetir o literal `8` sem
 *  nenhum jeito de saber que é o MESMO teto que `clampSpeed` aplica aqui. */
export const MAX_SPEED = 8

/**
 * Todo campo de DADO da store no estado de "nenhuma partida em cena".
 *
 * Existe como constante — e não escrito à mão duas vezes — porque `teardown`
 * precisa devolver EXATAMENTE isto, e não devolvia. O defeito que isso
 * corrige: `teardown` fechava o socket e limpava a fila, mas deixava
 * `connection` no valor final da partida anterior (`done`/`live`). Como
 * `hud/MatchSetup.tsx` só desenha o lobby quando `connection === 'idle'`,
 * conceder → menu → "Duelo" caía direto na mesa MORTA da partida anterior,
 * sem lobby e sem partida nova. Era o defeito relatado como "se eu concedo e
 * aperto duelo de novo, ele só volta para a anterior".
 *
 * Os métodos ficam de fora de propósito: identidade de função é estável em
 * Zustand e recriá-las a cada `teardown` invalidaria todo seletor que as
 * guarda em dependência de efeito.
 */
export const ESTADO_INICIAL = {
  view: null,
  cards: {},
  playerNames: [],
  seed: null,
  setup: null,
  connection: 'idle',
  offline: false,
  error: null,
  playing: false,
  podePausar: true,
  speed: 1,
  currentEvent: null,
  eventQueue: [],
  outcome: 'Ongoing',
  turnsPlayed: 0,
  durationMs: 0,
  choice: null,
  choiceRecebidaEm: null,
  rejected: null,
  notice: null,
  revelacoes: [],
  avisoDePasse: null,
} satisfies Omit<
  MatchStore,
  | 'start'
  | 'divide'
  | 'order'
  | 'answerChoice'
  | 'declareAttack'
  | 'declareBlock'
  | 'armStop'
  | 'concede'
  | 'assignCombatDamage'
  | 'dismissNotice'
  | 'dispensarRevelacao'
  | 'dispensarAvisoDePasse'
  | 'pause'
  | 'resume'
  | 'setSpeed'
  | 'step'
  | 'teardown'
>

/**
 * A store da partida, com o transporte e o disco injetados.
 *
 * O estado de transporte (`conexao`, `timer`, `queue`, `pendingDone`,
 * `pendingChoice`) vive no fecho, fora da store: não é renderizável e
 * trocá-lo não deve custar um re-render. Um fecho por store — antes eram
 * variáveis de módulo, o que impedia duas stores (a do app e a do teste) de
 * existirem sem pisar uma na outra.
 */
export function criarPartida(deps: DependenciasDaPartida): StateCreator<MatchStore> {
  return (set, get) => {
    let conexao: ConexaoDaPartida | null = null
    let timer: ReturnType<typeof setTimeout> | null = null
    let queue: QueuedEvent[] = []
    let pendingDone: DoneFrame | null = null
    // Fora da store pelo mesmo motivo que `pendingDone`: enquanto a fila de
    // eventos nao esvazia, isto nao e estado renderizavel — e um recado guardado.
    let pendingChoice: PerguntaGuardada | null = null
    /** Um `turnStart` já chegou pelo fio: o que vem depois é jogo, não preparo. */
    let turnoJaComecou = false
    /** Fonte do `id` de `MatchStore.notice` — só cresce, nunca é lido de volta do
     *  servidor. Existe para dois `Notice` seguidos com o MESMO texto ainda
     *  contarem como recados diferentes para quem exibe (reiniciar o temporizador
     *  de auto-esconder, por exemplo). */
    let noticeSeq = 0
    /** O que a regra do "Nada a fazer, passando" já viu (`avisoDePasse.ts`). */
    let rastro: RastroDoPasse = RASTRO_VAZIO
    /** Fonte do `id` de `MatchStore.avisoDePasse`, como `noticeSeq`. */
    let avisoDePasseSeq = 0

    // -------------------------------------------------------------------------
    // Frames do servidor
    // -------------------------------------------------------------------------

    function handleFrame(frame: ServerFrame): void {
      deps.aoReceberQuadro?.(frame, get().setup)
      switch (frame.type) {
        case 'init':
          // `init` traz a mesa inteira, e o que o transporte guardava antes
          // dele morre aqui: com a reconexão que reenviava o `start` (achado
          // R1), a fila e a pergunta da partida A sobreviviam ao `init` da B,
          // e a view velha sobrescrevia a nova ao drenar.
          //
          // No MTGPRO o `init` chega DEPOIS do mulligan (`sim.rs`: ele roda
          // dentro de `Game::new`), e zerar continua seguro: a fila só tem a
          // animação do mulligan, que a view do `init` já resume, e pergunta
          // aberta não há — o servidor só passa do mulligan depois da
          // resposta, e só então manda o `init`.
          zerarTransporte()
          set({
            playerNames: frame.players,
            seed: frame.seed,
            playing: true,
            currentEvent: null,
            eventQueue: [],
            choice: null,
            choiceRecebidaEm: null,
            rejected: null,
            notice: null,
            revelacoes: [],
            avisoDePasse: null,
            ...viewPatch(frame.view),
          })
          contarAoRastro({ tipo: 'mesa', passo: frame.view.step, turnoDe: frame.view.activePlayer })
          break

        case 'events': {
          // Evento chegando com pergunta na tela = o servidor JÁ resolveu aquela
          // pergunta sem esta resposta. Só acontece por uma via: o prazo estourou
          // e a reserva decidiu (`human.rs`, "humano não respondeu em 120s").
          //
          // Sem isto a partida MORRE para o jogador, e foi medido jogando em
          // 30/08/2026: `revelarEscolha` pausa a reprodução ao mostrar a pergunta
          // (certo — é para você decidir com a mesa parada), mas nada religava.
          // Passado o prazo, a fila nunca mais drenava, o `choice` NOVO ficava
          // preso em `pendingChoice`, e a tela seguia com os botões desabilitados
          // em "Tempo esgotado" para sempre. O servidor continuava perguntando a
          // cada 120s, o cliente nunca mais respondia: dois minutos de distração
          // custavam a partida inteira, sem nada na tela dizendo o que houve.
          // `pendingChoice` NÃO é zerado de propósito: se a pergunta seguinte já
          // chegou, ela tem que sobreviver e ser revelada quando a fila drenar.
          // Quem está morto é só o `choice` que está NA TELA.
          if (get().choice !== null) {
            set({ choice: null, choiceRecebidaEm: null, rejected: null, playing: true })
          }
          if (frame.events.length === 0) {
            set(viewPatch(frame.view))
            break
          }
          const added: QueuedEvent[] = frame.events.map((event, index) => {
            if (event.type === 'turnStart') turnoJaComecou = true
            return {
              event,
              viewAfter: index === frame.events.length - 1 ? frame.view : null,
              preparo: !turnoJaComecou,
            }
          })
          queue = queue.concat(added)
          set({ eventQueue: queue.map((q) => q.event) })
          break
        }

        case 'done':
          pendingDone = frame
          break

        case 'choice':
          // Mesma regra do `events` acima, para quando NAO houve evento: "Nao
          // atacar" e aceito sem mexer na mesa, a pergunta seguinte chega direto,
          // e sem isto `playing` seguia falso e a nova ficava presa em
          // `pendingChoice` com a velha na tela (medido jogando em 11/10/2026).
          if (encerraPerguntaNaTela(get().choice, frame)) {
            set({ choice: null, choiceRecebidaEm: null, rejected: null, playing: true })
          }
          // Guardado, nao mostrado. O motor manda o `choice` logo atras dos
          // eventos que o antecedem, e a fila ainda esta drenando: revelar agora
          // faria voce decidir sem ter visto o que aconteceu. A hora da
          // CHEGADA vai junto: é dela que o prazo do servidor corre.
          pendingChoice = { frame, recebidaEm: deps.agora() }
          break

        case 'rejected':
          // A pergunta continua a MESMA (`frame.seq` não muda) — só a tentativa
          // de `declareAttack`/`declareBlock` falhou. Não passa pela fila de
          // eventos como `pendingChoice`: não há nada para "esperar acabar de
          // animar", o jogador está olhando a mesa agora mesmo, esperando saber
          // por que o clique em OK não avançou.
          set({ rejected: { seq: frame.seq, message: frame.message } })
          break

        case 'notice':
          // Igual a `rejected`: não passa pela fila de eventos. O jogador está
          // olhando a mesa agora — não há nada para "esperar acabar de animar",
          // e o recado (mana perdida) já é sobre algo que acabou de acontecer.
          noticeSeq += 1
          // Com cartas (revelar, olhar): vai para a fila de "Cartas reveladas",
          // que espera o jogador fechar; o recado de 6 s sumiria com a carta.
          if (frame.cards !== undefined && frame.cards.length > 0) {
            const revelacao = { id: noticeSeq, message: frame.message, cards: frame.cards }
            set({ revelacoes: [...get().revelacoes, revelacao] })
            break
          }
          set({ notice: { message: frame.message, id: noticeSeq } })
          break

        case 'error':
          // Pedido recusado (formato, número de jogadores, deck ilegal). Volta
          // para a tela de abertura em vez de deixar a mesa vazia: a mensagem só
          // é acionável ao lado dos controles que a produziram.
          conexao?.close()
          conexao = null
          queue = []
          pendingDone = null
          set({ connection: 'idle', error: frame.message, playing: false })
          return
      }
      kick()
    }

    function handleStatus(status: MatchSocketStatus): void {
      switch (status.kind) {
        case 'connecting':
          set({ connection: 'connecting' })
          break
        case 'live':
          set({ connection: 'live', offline: false, error: null })
          break
        case 'offline':
          // A demo é replay local, sem servidor nem prazo: pausar sempre vale.
          set({ connection: 'live', offline: true, error: null, podePausar: true })
          break
        case 'error':
          set({ connection: 'error', error: status.message, playing: false })
          break
        case 'lost':
          marcarConexaoPerdida()
          break
        case 'closed':
          break
      }
    }

    /**
     * A partida morreu com o socket: a mesa para onde está e a tela diz por
     * quê. A pergunta aberta (se houver) fica — sumir com ela sem resposta
     * seria a tela fingindo que algo foi decidido.
     */
    function marcarConexaoPerdida(): void {
      clearTimer()
      set({ connection: 'lost', playing: false, error: MENSAGEM_CONEXAO_PERDIDA })
    }

    /**
     * Manda um frame ao servidor. `false` quando não saiu; aí, com partida
     * real (não a demo, que não tem para quem mandar), a conexão já era.
     */
    function enviar(frame: ClientFrame): boolean {
      if (conexao === null) return false
      const saiu = conexao.send(frame)
      if (!saiu && !get().offline) marcarConexaoPerdida()
      return saiu
    }

    function zerarTransporte(): void {
      clearTimer()
      queue = []
      pendingDone = null
      pendingChoice = null
      rastro = RASTRO_VAZIO
      // Seguro também no `init`: nos dois motores ele sai antes do turno 1
      // (Forge: antes das mãos; MTGPRO: depois do mulligan, `sim.rs`).
      turnoJaComecou = false
    }

    /** O assento humano desta mesa, ou `null` (mesa só de bots, demo). */
    function assentoHumano(): PlayerId | null {
      const setup = get().setup
      if (setup === null) return null
      const assento = setup.seats.findIndex((s) => s.human === true)
      return assento < 0 ? null : assento
    }

    /**
     * Conta um fato à regra do "Nada a fazer, passando" e, se ela mandar,
     * troca o aviso da vez — um só, nunca uma pilha: o `id` novo reinicia o
     * relógio de quem mostra.
     */
    function contarAoRastro(fato: FatoDoPasse): void {
      const eu = assentoHumano()
      if (eu === null) return
      const depois = registrarNoRastro(rastro, fato, eu)
      rastro = depois.rastro
      if (!depois.avisar) return
      avisoDePasseSeq += 1
      set({ avisoDePasse: { id: avisoDePasseSeq } })
    }

    // -------------------------------------------------------------------------
    // Ritmo da fila
    // -------------------------------------------------------------------------

    /** Retoma o consumo se houver o que consumir e nada agendado. */
    function kick(): void {
      if (timer !== null) return
      if (!get().playing) return
      if (queue.length === 0) {
        finalizeIfDone()
        revelarEscolha()
        return
      }
      timer = setTimeout(tick, MIN_FRAME_MS)
    }

    function tick(): void {
      timer = null
      if (!get().playing) return
      if (aplicarPreparo()) {
        kick()
        return
      }
      const consumed = consumeOne()
      if (consumed === null) {
        finalizeIfDone()
        revelarEscolha()
        return
      }
      // Pausa zero (etapa vazia, meio de um desvirar em bloco) não ganha o piso de
      // MIN_FRAME_MS: o ponto é justamente não esperar.
      const pausa = pausaAposEventoMs(consumed, queue[0]?.event)
      const hold = pausa === 0 ? 0 : Math.max(MIN_FRAME_MS, pausa / get().speed)
      timer = setTimeout(tick, hold)
    }

    /**
     * Passa pela store, sem pausa entre eles, os eventos de preparo da cabeça
     * da fila. `true` se havia algum.
     *
     * Medido no app 0.2.2 (03/12/2026): o motor manda as mãos iniciais num
     * frame só (cardMoved + cardDrawn por carta, 60 a 106 eventos em Commander)
     * com o "Ficar com esta mão?" 9 ms atrás, e a pergunta esperava 9 a 16 s a
     * fila tocar tudo a 150 ms — olhando uma mesa que não mudava, porque a view
     * só entra no último evento do frame. Cada evento ainda passa por
     * `consumeOne` (o histórico da aba Leitura e o aviso de passe contam um a
     * um); só a espera entre eles sai. Do turno 1 em diante o ritmo é o de sempre.
     */
    function aplicarPreparo(): boolean {
      let aplicou = false
      while (queue[0]?.preparo === true) {
        consumeOne()
        aplicou = true
      }
      return aplicou
    }

    function consumeOne(): MatchEvent | null {
      const head = queue.shift()
      if (head === undefined) {
        // As duas, como em `kick`/`tick`: o passo (`step`) chama isto com a
        // reprodução parada, e sem `revelarEscolha` aqui uma pergunta que
        // chegou com a fila já vazia ficava guardada para sempre.
        finalizeIfDone()
        revelarEscolha()
        return null
      }

      const patch: Partial<MatchStore> = {
        currentEvent: head.event,
        eventQueue: queue.map((q) => q.event),
      }
      if (head.viewAfter !== null) Object.assign(patch, viewPatch(head.viewAfter))

      set(patch)
      // A regra do aviso lê o passo que a mesa ANIMA, não o que chegou no fio.
      if (head.event.type === 'stepChange') contarAoRastro({ tipo: 'passo', passo: head.event.step })
      else if (head.event.type === 'turnStart') contarAoRastro({ tipo: 'turno', jogador: head.event.player })
      if (queue.length === 0) {
        finalizeIfDone()
        revelarEscolha()
      }
      return head.event
    }

    /**
     * Revela a pergunta guardada quando a fila de eventos acaba.
     *
     * Chamada nos mesmos pontos que `finalizeIfDone` porque as duas respondem a
     * mesma condicao — "a animacao acabou de contar o que aconteceu" — e por isso
     * `kick`, `tick` e `consumeOne` chamam as duas. Uma pergunta que ficasse presa
     * aqui travaria a partida INTEIRA: a thread do servidor esta bloqueada
     * esperando, e os outros jogadores esperam junto.
     */
    function revelarEscolha(): void {
      if (pendingChoice === null || queue.length > 0) return
      const pergunta = pendingChoice
      pendingChoice = null
      clearTimer()
      set({ choice: pergunta.frame, choiceRecebidaEm: pergunta.recebidaEm, playing: false })
      // Só janela de prioridade conta: alvo, pagamento e divisão são o meio de uma jogada.
      if (findPassOption(pergunta.frame) !== null) contarAoRastro({ tipo: 'janela' })
    }

    function finalizeIfDone(): void {
      if (pendingDone === null || queue.length > 0) return
      const done = pendingDone
      pendingDone = null
      clearTimer()
      set({
        connection: 'done',
        playing: false,
        outcome: done.outcome,
        turnsPlayed: done.turns,
        durationMs: done.durationMs,
      })

      // Único ponto em que uma partida termina, e por isso o único lugar de onde o
      // histórico pode ser escrito sem inventar critério. `pendingDone` já foi
      // zerado acima, então isto roda uma vez por partida. Quais partidas contam é
      // decisão de `registrarFimDePartida` — aqui só se entrega o que aconteceu.
      deps.registrarFim({
        setup: get().setup,
        playerNames: get().playerNames,
        offline: get().offline,
        outcome: done.outcome,
        turnos: done.turns,
        duracaoMs: done.durationMs,
      })
    }

    function clearTimer(): void {
      if (timer !== null) {
        clearTimeout(timer)
        timer = null
      }
    }

    // -------------------------------------------------------------------------
    // Ações
    // -------------------------------------------------------------------------

    return {
      ...ESTADO_INICIAL,

      start: (setup) => {
        const { format, seats, seed, speed, engine } = setup
        zerarTransporte()
        noticeSeq = 0
        avisoDePasseSeq = 0
        conexao?.close()

        set({
          view: null,
          cards: {},
          playerNames: [],
          seed,
          setup: { format, seats: seats.map((seat) => ({ ...seat })), seed, speed: clampSpeed(speed), engine },
          connection: 'connecting',
          offline: false,
          error: null,
          playing: true,
          podePausar: reproducaoPodePausar(seats),
          speed: clampSpeed(speed),
          currentEvent: null,
          eventQueue: [],
          outcome: 'Ongoing',
          turnsPlayed: 0,
          durationMs: 0,
          choice: null,
          choiceRecebidaEm: null,
          rejected: null,
          notice: null,
          revelacoes: [],
          avisoDePasse: null,
        })

        conexao = deps.abrirConexao({ onFrame: handleFrame, onStatus: handleStatus })
        conexao.start({
          type: 'start',
          format,
          seats: seats.map((seat) => ({ ...seat })),
          seed,
          speed: clampSpeed(speed),
          engine,
        })
      },

      answerChoice: (index) => {
        const aberta = get().choice
        if (aberta === null) return
        // `seq` volta igual ao que veio. Sem ele, uma resposta atrasada seria
        // consumida pela pergunta seguinte — voce clicaria numa e veria o efeito
        // na outra. Quem descarta e o servidor (`human.rs`); aqui so se devolve
        // o numero que ele mandou.
        //
        // Não saiu = não foi respondida. A pergunta fica na tela e `enviar`
        // já marcou a conexão perdida; antes ela sumia em silêncio, como se o
        // motor tivesse recebido a resposta.
        if (!enviar({ type: 'choice', seq: aberta.seq, index })) return
        const passe = findPassOption(aberta)
        if (passe !== null) contarAoRastro({ tipo: 'resposta', passou: passe.index === index })
        // `playing: true` NAO e redundante. `revelarEscolha` poe `false` para
        // parar a animacao enquanto voce decide, e `kick` retorna cedo quando
        // `playing` e falso — sem devolver o `true` aqui, responder destravava o
        // MOTOR e deixava a TELA parada para sempre. Medido no navegador: turno
        // travado em 1 depois de responder o mulligan, com backend e frontend
        // ambos de testes verdes.
        set({ choice: null, choiceRecebidaEm: null, playing: true })
        // A fila estava parada esperando voce. Sem isto o proximo lote de eventos
        // ficaria enfileirado sem ninguem consumindo.
        kick()
      },

      declareAttack: (assignments) => {
        const aberta = get().choice
        if (aberta === null) return
        set({ rejected: null })
        // `.map` com retorno anotado, e não `[...assignments]`: o parâmetro chega
        // `readonly (readonly [...])[]` (o chamador não deveria poder mutar o que
        // passou), mas `DeclareAttackFrame.assignments` é `[ObjectId, Defender][]`
        // mutável — só copiar a lista de fora manteria as TUPLAS internas
        // readonly, que TypeScript não aceita onde o protocolo pede mutável.
        const copia: [ObjectId, Defender][] = assignments.map(([o, d]): [ObjectId, Defender] => [o, d])
        enviar({ type: 'declareAttack', seq: aberta.seq, assignments: copia })
      },

      declareBlock: (assignments) => {
        const aberta = get().choice
        if (aberta === null) return
        set({ rejected: null })
        const copia: [ObjectId, ObjectId][] = assignments.map(([b, a]): [ObjectId, ObjectId] => [b, a])
        enviar({ type: 'declareBlock', seq: aberta.seq, assignments: copia })
      },

      // Fase 3 da ponte do Forge. Mesma confiança zero de `declareAttack`: a
      // aceitação NÃO é garantida (o motor confere a divisão/ordem e pode
      // responder `rejected`), então a pergunta fica aberta até o servidor
      // mandar o frame seguinte.
      divide: (amounts) => {
        const aberta = get().choice
        if (aberta === null) return
        set({ rejected: null })
        enviar({ type: 'divide', seq: aberta.seq, amounts: [...amounts] })
      },

      order: (top, bottom) => {
        const aberta = get().choice
        if (aberta === null) return
        set({ rejected: null })
        enviar({ type: 'order', seq: aberta.seq, top: [...top], bottom: [...bottom] })
      },

      armStop: (seat, step, armed) => {
        enviar({ type: 'armStop', seat, step, armed })
      },

      concede: (seat) => {
        enviar({ type: 'concede', seat })
      },

      assignCombatDamage: (assignments, toDefender) => {
        const aberta = get().choice
        if (aberta === null || aberta.combatDamage === undefined) return
        set({ rejected: null })
        const copia: [ObjectId, number][] = assignments.map(([b, n]): [ObjectId, number] => [b, n])
        enviar({ type: 'assignCombatDamage', seq: aberta.seq, assignments: copia, toDefender })
      },

      dismissNotice: () => set({ notice: null }),

      dispensarRevelacao: () => set({ revelacoes: get().revelacoes.slice(1) }),

      dispensarAvisoDePasse: () => set({ avisoDePasse: null }),

      // Com você na mesa, `pause` e `step` não fazem nada (`podePausar`): o
      // servidor ignora a pausa (`routes.rs::reproducao_pode_pausar`), e parar
      // só a TELA esconderia a sua pergunta atrás da fila enquanto o prazo
      // corre lá. Antes a pausa ia ao servidor e voltava sem efeito, e
      // `answerChoice` religava a tela sem `resume` (achado R1).
      pause: () => {
        if (!get().podePausar || !get().playing) return
        clearTimer()
        set({ playing: false })
        enviar({ type: 'pause' })
      },

      resume: () => {
        const { playing, connection } = get()
        if (playing || connection === 'done' || connection === 'lost') return
        set({ playing: true })
        if (get().podePausar) enviar({ type: 'resume' })
        kick()
      },

      setSpeed: (speed) => {
        const next = clampSpeed(speed)
        if (next === get().speed) return
        clearTimer()
        set({ speed: next })
        kick()
      },

      step: () => {
        if (!get().podePausar) return
        clearTimer()
        if (get().playing) set({ playing: false })
        enviar({ type: 'step' })
        consumeOne()
      },

      teardown: () => {
        conexao?.close()
        conexao = null
        zerarTransporte()
        // O estado RENDERIZÁVEL volta ao zero junto com o transporte. Antes só o
        // transporte era desmontado, e a store guardava a mesa anterior inteira —
        // `view`, `connection`, `outcome`. Ver `ESTADO_INICIAL`.
        set({ ...ESTADO_INICIAL })
        // E o cache de identidade da mesa também. Ele vive em módulo, fora de
        // React, então nada o desmonta junto com a tela — sem isto, toda carta de
        // toda partida da sessão fica retida até a aba recarregar.
        deps.esquecerMesa()
      },
    }
  }
}

// ---------------------------------------------------------------------------
// Aplicação de estado
// ---------------------------------------------------------------------------

/**
 * O que muda na store quando uma view passa a valer.
 *
 * Não acumula log: a store tinha um `log` que juntava `view.logTail` com o
 * texto dos eventos `log` e duplicava linhas (o casamento de sufixo quebrava
 * quando o texto do evento entrava no meio), e nenhuma tela o lia — o painel
 * monta o histórico sozinho em `forge/panels/historicoDoLog.ts` (achado R1).
 */
function viewPatch(view: GameView): Partial<MatchStore> {
  const cards: Record<ObjectId, CardView> = {}
  for (const card of view.cards) cards[card.id] = card
  return {
    view,
    cards,
    outcome: view.outcome,
    turnsPlayed: view.turn,
  }
}

function clampSpeed(speed: number): number {
  if (!Number.isFinite(speed)) return 1
  return Math.min(MAX_SPEED, Math.max(MIN_SPEED, speed))
}
