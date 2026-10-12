import { create } from 'zustand'
import { MatchSocket } from '../net/matchSocket'
import type { MatchSocketStatus } from '../net/matchSocket'
import { registrarFimDePartida } from '../components/profile/historico'
import { esquecerMesa } from '../components/forge/matchState'
import { encerraPerguntaNaTela } from './cardapioDoPrompt'
import { pausaAposEventoMs } from '../types/protocol'
import type {
  CardView,
  ChoiceFrame,
  ChoiceOption,
  Defender,
  DoneFrame,
  Engine,
  GameView,
  MatchEvent,
  ObjectId,
  Outcome,
  PlayerId,
  SeatFrame,
  ServerFrame,
  Step,
} from '../types/protocol'

export type ConnectionState = 'idle' | 'connecting' | 'live' | 'done' | 'error'

/**
 * A mesa pedida pela tela de abertura: de dois a quatro assentos e o formato
 * em que eles jogam. Substituiu o par `(deckA, deckB)` — o duelo virou o caso
 * de dois assentos, e não uma forma própria.
 */
export interface TableSetup {
  format: string
  seats: readonly SeatFrame[]
  seed: number
  speed: number
  /**
   * Qual motor joga. Obrigatório aqui, embora opcional no fio: quem monta a
   * mesa decide sempre, e "Jogar de novo" (`FimDePartida.tsx`) reenvia o
   * mesmo motor junto com o resto da mesa.
   */
  engine: Engine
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
}

export interface MatchStore {
  view: GameView | null
  cards: Record<ObjectId, CardView>
  playerNames: string[]
  seed: number | null
  /**
   * A mesa que originou esta partida, guardada até o fim dela. É o que o
   * histórico grava e o que uma repetição precisaria reenviar — o `done` do
   * motor traz só o desfecho, e desfecho sem mesa não reproduz nada.
   */
  setup: TableSetup | null
  connection: ConnectionState
  /** Verdadeiro quando o replay de demonstração assumiu no lugar do servidor. */
  offline: boolean
  error: string | null
  playing: boolean
  speed: number
  currentEvent: MatchEvent | null
  eventQueue: MatchEvent[]
  log: string[]
  outcome: Outcome
  turnsPlayed: number
  durationMs: number
  /**
   * A pergunta em aberto para o assento humano, ou `null`.
   *
   * So aparece depois que a fila de eventos esvazia: o motor manda o `choice`
   * logo atras dos eventos que o antecedem, e revelar antes faria voce decidir
   * sem ter visto o que aconteceu. Ver `revelarEscolha`.
   */
  choice: ChoiceFrame | null
  /**
   * Um `DeclareAttack`/`DeclareBlock` foi recusado pela validação do motor —
   * a pergunta (`seq`) continua a mesma, só a tentativa falhou. `null` fora
   * dessa situação. Quem lê precisa comparar `rejected.seq` com `choice.seq`:
   * uma pergunta NOVA torna a recusa da pergunta ANTERIOR obsoleta, e não há
   * um evento explícito de "limpar" — a comparação de `seq` já resolve isso
   * sem precisar lembrar de zerar o campo em todo caminho que troca `choice`.
   */
  rejected: { seq: number; message: string } | null
  /**
   * O último `ServerFrame::Notice` — um recado sem pergunta nem erro (hoje só
   * o aviso de mana perdida em silêncio, `human.rs::avisar_mana_perdida_em_silencio`).
   * `id` é um contador local (não vem do servidor) para quem exibe saber que
   * é um recado NOVO mesmo que o texto se repita.
   */
  notice: { message: string; id: number } | null

  start: (setup: TableSetup) => void
  /** Responde a pergunta em aberto. `index` e posicao em `choice.options`. */
  answerChoice: (index: number) => void
  /**
   * Ataque montado par a par pelo cliente (defeito 9), fora do cardápio
   * enumerado de `choice.options`. Ao contrário de `answerChoice`, a
   * aceitação NÃO é garantida — o servidor pode responder `rejected` (mesmo
   * `seq`, pergunta continua aberta) em vez de avançar. Por isso este método
   * NÃO fecha `choice` nem liga `playing` otimisticamente: quem fecha a
   * pergunta é sempre um frame do servidor (`events`/`choice` novo).
   */
  declareAttack: (assignments: readonly (readonly [ObjectId, Defender])[]) => void
  /** Bloqueio montado par a par — mesma regra de confiança zero de `declareAttack`. */
  declareBlock: (assignments: readonly (readonly [ObjectId, ObjectId])[]) => void
  /**
   * Arma ou desarma uma parada persistente num passo (defeito 11). `seat` é
   * sempre o assento humano — o servidor recusa qualquer outro com
   * `ServerFrame::Error`, que ENCERRA a conexão (`handleStatus`/`case
   * 'error'` abaixo fecha o socket), então quem chama precisa mandar o
   * assento certo. Não responde pergunta nenhuma: é pedido de estado.
   */
  armStop: (seat: PlayerId, step: Step, armed: boolean) => void
  /**
   * Desiste da partida (defeito "concede-nao-concede",
   * `docs/partidas/interface.md`, achado 3). `seat` é sempre o assento
   * humano, mesma regra de `armStop` — o servidor recusa qualquer outro.
   * Não fecha `choice` nem espera resposta: like `armStop`, é encaminhado
   * ao assento humano (`Resposta::Conceder`, `human.rs`) para valer assim
   * que o motor perguntar algo a este jogador de novo, com ou sem pergunta
   * na tela agora.
   */
  concede: (seat: PlayerId) => void
  /** Dispensa o recado atual. Quem mostra chama isto ao fechar (clique ou
   *  temporizador) — o servidor não espera resposta nenhuma para `Notice`. */
  dismissNotice: () => void
  pause: () => void
  resume: () => void
  setSpeed: (speed: number) => void
  step: () => void
  teardown: () => void
}

const LOG_CAP = 400
const MIN_FRAME_MS = 40
const MIN_SPEED = 0.25
/** Teto de velocidade — também o valor "instantâneo" que
 *  `forge/panels/DockPanel.tsx#speedCycle` usa como último degrau do ciclo.
 *  Exportado por isso: sem isto o dock teria que repetir o literal `8` sem
 *  nenhum jeito de saber que é o MESMO teto que `clampSpeed` aplica aqui. */
export const MAX_SPEED = 8

// Estado de transporte: fica fora da store porque não é renderizável e trocá-lo
// não deve custar um re-render.
let socket: MatchSocket | null = null
let timer: ReturnType<typeof setTimeout> | null = null
let queue: QueuedEvent[] = []
let pendingDone: DoneFrame | null = null
// Fora da store pelo mesmo motivo que `pendingDone`: enquanto a fila de
// eventos nao esvazia, isto nao e estado renderizavel — e um recado guardado.
let pendingChoice: ChoiceFrame | null = null
/** Fonte do `id` de `MatchStore.notice` — só cresce, nunca é lido de volta do
 *  servidor. Existe para dois `Notice` seguidos com o MESMO texto ainda
 *  contarem como recados diferentes para quem exibe (reiniciar o temporizador
 *  de auto-esconder, por exemplo). */
let noticeSeq = 0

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
const ESTADO_INICIAL = {
  view: null,
  cards: {},
  playerNames: [],
  seed: null,
  setup: null,
  connection: 'idle',
  offline: false,
  error: null,
  playing: false,
  speed: 1,
  currentEvent: null,
  eventQueue: [],
  log: [],
  outcome: 'Ongoing',
  turnsPlayed: 0,
  durationMs: 0,
  choice: null,
  rejected: null,
  notice: null,
} satisfies Omit<
  MatchStore,
  | 'start'
  | 'answerChoice'
  | 'declareAttack'
  | 'declareBlock'
  | 'armStop'
  | 'concede'
  | 'dismissNotice'
  | 'pause'
  | 'resume'
  | 'setSpeed'
  | 'step'
  | 'teardown'
>

export const useMatchStore = create<MatchStore>((set, get) => ({
  ...ESTADO_INICIAL,

  start: (setup) => {
    const { format, seats, seed, speed, engine } = setup
    clearTimer()
    queue = []
    pendingDone = null
    pendingChoice = null
    noticeSeq = 0
    socket?.close()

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
      speed: clampSpeed(speed),
      currentEvent: null,
      eventQueue: [],
      log: [],
      outcome: 'Ongoing',
      turnsPlayed: 0,
      durationMs: 0,
      choice: null,
      rejected: null,
      notice: null,
    })

    socket = new MatchSocket({
      onFrame: (frame) => handleFrame(frame, set, get),
      onStatus: (status) => handleStatus(status, set),
    })
    socket.start({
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
    socket?.send({ type: 'choice', seq: aberta.seq, index })
    // `playing: true` NAO e redundante. `revelarEscolha` poe `false` para
    // parar a animacao enquanto voce decide, e `kick` retorna cedo quando
    // `playing` e falso — sem devolver o `true` aqui, responder destravava o
    // MOTOR e deixava a TELA parada para sempre. Medido no navegador: turno
    // travado em 1 depois de responder o mulligan, com backend e frontend
    // ambos de testes verdes.
    set({ choice: null, playing: true })
    // A fila estava parada esperando voce. Sem isto o proximo lote de eventos
    // ficaria enfileirado sem ninguem consumindo.
    kick(set, get)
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
    socket?.send({ type: 'declareAttack', seq: aberta.seq, assignments: copia })
  },

  declareBlock: (assignments) => {
    const aberta = get().choice
    if (aberta === null) return
    set({ rejected: null })
    const copia: [ObjectId, ObjectId][] = assignments.map(([b, a]): [ObjectId, ObjectId] => [b, a])
    socket?.send({ type: 'declareBlock', seq: aberta.seq, assignments: copia })
  },

  armStop: (seat, step, armed) => {
    socket?.send({ type: 'armStop', seat, step, armed })
  },

  concede: (seat) => {
    socket?.send({ type: 'concede', seat })
  },

  dismissNotice: () => set({ notice: null }),

  pause: () => {
    if (!get().playing) return
    clearTimer()
    set({ playing: false })
    socket?.send({ type: 'pause' })
  },

  resume: () => {
    if (get().playing || get().connection === 'done') return
    set({ playing: true })
    socket?.send({ type: 'resume' })
    kick(set, get)
  },

  setSpeed: (speed) => {
    const next = clampSpeed(speed)
    if (next === get().speed) return
    clearTimer()
    set({ speed: next })
    kick(set, get)
  },

  step: () => {
    clearTimer()
    if (get().playing) set({ playing: false })
    socket?.send({ type: 'step' })
    consumeOne(set, get)
  },

  teardown: () => {
    clearTimer()
    socket?.close()
    socket = null
    queue = []
    pendingDone = null
    pendingChoice = null
    // O estado RENDERIZÁVEL volta ao zero junto com o transporte. Antes só o
    // transporte era desmontado, e a store guardava a mesa anterior inteira —
    // `view`, `connection`, `outcome`. Ver `ESTADO_INICIAL`.
    set({ ...ESTADO_INICIAL })
    // E o cache de identidade da mesa também. Ele vive em módulo, fora de
    // React, então nada o desmonta junto com a tela — sem isto, toda carta de
    // toda partida da sessão fica retida até a aba recarregar.
    esquecerMesa()
  },
}))

// ---------------------------------------------------------------------------
// Frames do servidor
// ---------------------------------------------------------------------------

type SetState = (partial: Partial<MatchStore>) => void
type GetState = () => MatchStore

function handleFrame(frame: ServerFrame, set: SetState, get: GetState): void {
  switch (frame.type) {
    case 'init':
      set({
        playerNames: frame.players,
        seed: frame.seed,
        ...viewPatch(frame.view, get().log),
      })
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
        set({ choice: null, rejected: null, playing: true })
      }
      if (frame.events.length === 0) {
        set(viewPatch(frame.view, get().log))
        break
      }
      const added: QueuedEvent[] = frame.events.map((event, index) => ({
        event,
        viewAfter: index === frame.events.length - 1 ? frame.view : null,
      }))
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
        set({ choice: null, rejected: null, playing: true })
      }
      // Guardado, nao mostrado. O motor manda o `choice` logo atras dos
      // eventos que o antecedem, e a fila ainda esta drenando: revelar agora
      // faria voce decidir sem ter visto o que aconteceu.
      pendingChoice = frame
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
      set({ notice: { message: frame.message, id: noticeSeq } })
      break

    case 'error':
      // Pedido recusado (formato, número de jogadores, deck ilegal). Volta
      // para a tela de abertura em vez de deixar a mesa vazia: a mensagem só
      // é acionável ao lado dos controles que a produziram.
      socket?.close()
      socket = null
      queue = []
      pendingDone = null
      set({ connection: 'idle', error: frame.message, playing: false })
      return
  }
  kick(set, get)
}

function handleStatus(status: MatchSocketStatus, set: SetState): void {
  switch (status.kind) {
    case 'connecting':
      set({ connection: 'connecting' })
      break
    case 'live':
      set({ connection: 'live', offline: false, error: null })
      break
    case 'offline':
      set({ connection: 'live', offline: true, error: null })
      break
    case 'error':
      set({ connection: 'error', error: status.message, playing: false })
      break
    case 'closed':
      break
  }
}

// ---------------------------------------------------------------------------
// Ritmo da fila
// ---------------------------------------------------------------------------

/** Retoma o consumo se houver o que consumir e nada agendado. */
function kick(set: SetState, get: GetState): void {
  if (timer !== null) return
  if (!get().playing) return
  if (queue.length === 0) {
    finalizeIfDone(set, get)
    revelarEscolha(set, get)
    return
  }
  timer = setTimeout(() => tick(set, get), MIN_FRAME_MS)
}

function tick(set: SetState, get: GetState): void {
  timer = null
  if (!get().playing) return
  const consumed = consumeOne(set, get)
  if (consumed === null) {
    finalizeIfDone(set, get)
    revelarEscolha(set, get)
    return
  }
  // Pausa zero (etapa vazia, meio de um desvirar em bloco) não ganha o piso de
  // MIN_FRAME_MS: o ponto é justamente não esperar.
  const pausa = pausaAposEventoMs(consumed, queue[0]?.event)
  const hold = pausa === 0 ? 0 : Math.max(MIN_FRAME_MS, pausa / get().speed)
  timer = setTimeout(() => tick(set, get), hold)
}

function consumeOne(set: SetState, get: GetState): MatchEvent | null {
  const head = queue.shift()
  if (head === undefined) {
    finalizeIfDone(set, get)
    return null
  }

  const patch: Partial<MatchStore> = {
    currentEvent: head.event,
    eventQueue: queue.map((q) => q.event),
  }

  let log = get().log
  if (head.event.type === 'log') log = appendLog(log, [head.event.text])

  if (head.viewAfter !== null) {
    Object.assign(patch, viewPatch(head.viewAfter, log))
  } else if (log !== get().log) {
    patch.log = log
  }

  set(patch)
  if (queue.length === 0) {
    finalizeIfDone(set, get)
    revelarEscolha(set, get)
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
function revelarEscolha(set: SetState, get: GetState): void {
  if (pendingChoice === null || queue.length > 0) return
  const pergunta = pendingChoice
  pendingChoice = null
  clearTimer()
  set({ choice: pergunta, playing: false })
  void get
}

function finalizeIfDone(set: SetState, get: GetState): void {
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
  registrarFimDePartida({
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

// ---------------------------------------------------------------------------
// Aplicação de estado
// ---------------------------------------------------------------------------

function viewPatch(view: GameView, log: string[]): Partial<MatchStore> {
  const cards: Record<ObjectId, CardView> = {}
  for (const card of view.cards) cards[card.id] = card
  return {
    view,
    cards,
    outcome: view.outcome,
    turnsPlayed: view.turn,
    log: appendLog(log, view.logTail),
  }
}

/**
 * `logTail` é o rabo do log completo, então frames consecutivos se sobrepõem.
 * Casamos o maior sufixo do que já temos com o prefixo da cauda para não
 * duplicar linha nem perder linha quando o servidor pula um frame.
 */
function appendLog(existing: string[], tail: string[]): string[] {
  if (tail.length === 0) return existing
  const maxOverlap = Math.min(existing.length, tail.length)
  for (let overlap = maxOverlap; overlap > 0; overlap -= 1) {
    let matches = true
    for (let i = 0; i < overlap; i += 1) {
      if (existing[existing.length - overlap + i] !== tail[i]) {
        matches = false
        break
      }
    }
    if (matches) {
      if (overlap === tail.length) return existing
      return cap(existing.concat(tail.slice(overlap)))
    }
  }
  return cap(existing.concat(tail))
}

function cap(entries: string[]): string[] {
  return entries.length > LOG_CAP ? entries.slice(entries.length - LOG_CAP) : entries
}

function clampSpeed(speed: number): number {
  if (!Number.isFinite(speed)) return 1
  return Math.min(MAX_SPEED, Math.max(MIN_SPEED, speed))
}

// ---------------------------------------------------------------------------
// Ligação entre a pergunta e a mão
// ---------------------------------------------------------------------------

/**
 * Cruza `choice.options` com os ids da mão de quem decide.
 *
 * Uma opção de `PlayLand`/`CastSpell` chega com `objects: [idDaCartaNaMao]` —
 * um objeto só (`human.rs::objetos_de`). É essa forma que distingue "ação da
 * carta" de ação de campo (`ActivateAbility` aponta pra um permanente já em
 * jogo, `Attack`/`Block` apontam pra criaturas): não é rótulo que se lê, é
 * `objects.length === 1` mais aquele objeto estar na mão.
 *
 * Uma carta pode aparecer em MAIS de uma opção — dois alvos legais para o
 * mesmo feitiço, por exemplo. Por isso o valor é a lista inteira, não um
 * índice: quem desempata é quem clica, não um palpite desta função. Opção com
 * dois ou mais objetos (descarte em bloco, por exemplo) fica de fora do mapa
 * de propósito — ligar um clique a UM objeto quando a ação mexe em vários
 * seria a tela inventando qual dos dois foi o clicado.
 */
export function linkChoiceToHand(
  choice: ChoiceFrame | null,
  handIds: readonly ObjectId[],
): Map<ObjectId, ChoiceOption[]> {
  const links = new Map<ObjectId, ChoiceOption[]>()
  if (choice === null || handIds.length === 0) return links
  const inHand = new Set(handIds)
  for (const option of choice.options) {
    if (option.objects.length !== 1) continue
    const [object] = option.objects
    if (!inHand.has(object)) continue
    const existing = links.get(object)
    if (existing !== undefined) existing.push(option)
    else links.set(object, [option])
  }
  return links
}


/**
 * O cardapio do painel de prompt vive em cardapioDoPrompt.ts: e logica pura,
 * sem socket, e precisava sair daqui para poder ser testada — este modulo
 * importa o WebSocket, e o carregador de teste do Node nao resolve isso.
 * Reexportado para nao mexer em quem ja importava daqui.
 */
export {
  findPassOption,
  findOfferDrawOption,
  findConcedeOption,
  opcoesDoPainel,
  temJogadaReal,
  autoPassDeveSegurar,
  atacantesElegiveis,
  opcoesSemCartaClicavel,
} from './cardapioDoPrompt'
