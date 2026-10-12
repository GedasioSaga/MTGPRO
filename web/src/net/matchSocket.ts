// Sem `./api` aqui (quem cria passa a `url`) e com `.ts` no import de valor:
// é o que deixa o `node --test` carregar este módulo sem o bundler — `api.ts`
// lê `import.meta.env`, que só existe dentro do Vite.
import { isGameOver, isServerFrame } from '../types/protocol.ts'
import type {
  ClientFrame,
  DoneFrame,
  EventsFrame,
  InitFrame,
  ServerFrame,
  StartFrame,
} from '../types/protocol'

export type MatchSocketStatus =
  | { kind: 'connecting'; attempt: number }
  | { kind: 'live' }
  /** O servidor não respondeu; o replay de demonstração assumiu a partida. */
  | { kind: 'offline' }
  /**
   * A conexão caiu DEPOIS de a partida começar (primeiro frame que não seja
   * `error`): ela existia e morreu com o socket (o servidor amarra a mesa a
   * ele). Não há reconexão nem demo depois disso — ver `onclose`.
   */
  | { kind: 'lost' }
  | { kind: 'closed' }
  | { kind: 'error'; message: string }

export interface MatchSocketOptions {
  /** `MATCH_SOCKET_URL` (`net/api.ts`) no app; um endereço qualquer no teste. */
  url: string
  /** Tentativas de conexão antes de cair para o replay local. */
  maxAttempts?: number
  onFrame: (frame: ServerFrame) => void
  onStatus: (status: MatchSocketStatus) => void
  /** O replay que assume sem servidor. Injetável para o teste não depender
   *  do módulo da demo (que o `node --test` não carrega). */
  carregarDemo?: () => Promise<ReplayDeDemonstracao>
}

/** O que a demo guarda: `init` + `events`; o `done` é derivado do último. */
export interface ReplayDeDemonstracao {
  init: InitFrame
  frames: readonly EventsFrame[]
}

async function carregarDemoDoBundle(): Promise<ReplayDeDemonstracao> {
  const { demoMatch } = await import('../mock/demoMatch')
  return demoMatch
}

const BASE_RETRY_MS = 400
const MAX_RETRY_MS = 4000

/**
 * Cliente do `/ws/match`. Reconecta com backoff exponencial e, se o servidor
 * não subir, troca para o replay de demonstração — a mesa nunca fica vazia,
 * que é o pior estado possível para um simulador que se assiste.
 *
 * As duas coisas valem só ANTES de a partida começar. Depois há uma partida
 * de verdade amarrada a este socket no servidor: reconectar reenviava o
 * `start` e o servidor abria uma partida NOVA, que se misturava com a
 * anterior na mesa (achado R1); cair para a demo trocava a partida real por
 * um replay sem aviso. Depois disso, queda é `lost` e ponto.
 *
 * "Começou" é o PRIMEIRO frame do servidor que não seja `error`, e não o
 * `init`: o MTGPRO roda o mulligan dentro de `Game::new` e transmite os
 * eventos e a pergunta do mulligan antes do `Init` (`sim.rs`, "o Init pode
 * não ser o primeiro frame"). Medido no navegador em 12/10/2026: com o
 * `init` como marco, derrubar o socket no mulligan mandava um segundo
 * `start`. `error` fica de fora porque é o servidor recusando o pedido —
 * nenhuma partida nasceu.
 */
export class MatchSocket {
  private readonly url: string
  private readonly maxAttempts: number
  private readonly onFrame: (frame: ServerFrame) => void
  private readonly onStatus: (status: MatchSocketStatus) => void
  private readonly carregarDemo: () => Promise<ReplayDeDemonstracao>

  private socket: WebSocket | null = null
  private retryTimer: ReturnType<typeof setTimeout> | null = null
  private attempt = 0
  private disposed = false
  private offline = false
  private finished = false
  /** O servidor já mandou frame desta partida: ela existe lá (ver a classe). */
  private partidaComecou = false
  private startFrame: StartFrame | null = null

  constructor(options: MatchSocketOptions) {
    this.url = options.url
    this.maxAttempts = options.maxAttempts ?? 3
    this.onFrame = options.onFrame
    this.onStatus = options.onStatus
    this.carregarDemo = options.carregarDemo ?? carregarDemoDoBundle
  }

  /** Abre a conexão e pede a partida. Reentrante: reinicia o que estiver ativo. */
  start(frame: StartFrame): void {
    this.startFrame = frame
    this.attempt = 0
    this.finished = false
    this.offline = false
    this.partidaComecou = false
    this.teardownSocket()
    this.open()
  }

  /**
   * Manda o frame se o socket estiver aberto. `false` quando não saiu — quem
   * chama decide o que isso significa (a store mostra "conexão perdida" em vez
   * de fechar a pergunta como se a resposta tivesse chegado).
   *
   * No modo offline também é `false`, e de propósito: lá não há para quem
   * mandar (o ritmo é local, a store pausa e avança sozinha).
   */
  send(frame: ClientFrame): boolean {
    if (this.offline) return false
    if (this.socket?.readyState !== WebSocket.OPEN) return false
    this.socket.send(JSON.stringify(frame))
    return true
  }

  close(): void {
    this.disposed = true
    this.clearRetry()
    this.teardownSocket()
    this.onStatus({ kind: 'closed' })
  }

  private open(): void {
    if (this.disposed) return
    this.onStatus({ kind: 'connecting', attempt: this.attempt })

    let socket: WebSocket
    try {
      socket = new WebSocket(this.url)
    } catch {
      this.scheduleRetry()
      return
    }
    this.socket = socket

    socket.onopen = () => {
      if (this.disposed) return
      this.attempt = 0
      this.onStatus({ kind: 'live' })
      // Só antes de a partida começar. Hoje `onclose` já não reconecta
      // depois disso, então esta guarda não deveria disparar; ela fica porque
      // o custo de errar aqui é uma segunda partida misturada na mesa.
      if (this.startFrame !== null && !this.partidaComecou) {
        socket.send(JSON.stringify(this.startFrame))
      }
    }

    socket.onmessage = (message: MessageEvent<string>) => {
      if (this.disposed) return
      const frame = parseFrame(message.data)
      if (frame === null) return
      if (frame.type !== 'error') this.partidaComecou = true
      if (frame.type === 'done') this.finished = true
      this.onFrame(frame)
    }

    socket.onerror = () => {
      // `onclose` sempre segue; o retry mora lá para não duplicar.
    }

    socket.onclose = () => {
      if (this.disposed || this.socket !== socket) return
      this.socket = null
      if (this.finished) {
        this.onStatus({ kind: 'closed' })
        return
      }
      if (this.partidaComecou) {
        // A partida morreu junto com o socket. Reconectar pediria outra.
        this.onStatus({ kind: 'lost' })
        return
      }
      this.scheduleRetry()
    }
  }

  private scheduleRetry(): void {
    this.attempt += 1
    if (this.attempt >= this.maxAttempts) {
      void this.fallbackToDemo()
      return
    }
    const delay = Math.min(BASE_RETRY_MS * 2 ** (this.attempt - 1), MAX_RETRY_MS)
    this.clearRetry()
    this.retryTimer = setTimeout(() => {
      this.retryTimer = null
      this.open()
    }, delay)
  }

  private async fallbackToDemo(): Promise<void> {
    // Demo só no lugar de uma partida que nunca começou.
    if (this.disposed || this.offline || this.partidaComecou) return
    this.offline = true
    try {
      const demoMatch = await this.carregarDemo()
      if (this.disposed) return
      this.onStatus({ kind: 'offline' })
      this.onFrame(demoMatch.init)
      for (const frame of demoMatch.frames) this.onFrame(frame)
      this.onFrame(demoDoneFrame(demoMatch.frames))
      this.finished = true
    } catch {
      if (this.disposed) return
      this.onStatus({
        kind: 'error',
        message: 'Servidor indisponível e replay de demonstração ausente.',
      })
    }
  }

  private clearRetry(): void {
    if (this.retryTimer !== null) {
      clearTimeout(this.retryTimer)
      this.retryTimer = null
    }
  }

  private teardownSocket(): void {
    const socket = this.socket
    this.socket = null
    if (socket === null) return
    socket.onopen = null
    socket.onmessage = null
    socket.onerror = null
    socket.onclose = null
    if (socket.readyState === WebSocket.OPEN || socket.readyState === WebSocket.CONNECTING) {
      socket.close()
    }
  }
}

function parseFrame(raw: string): ServerFrame | null {
  try {
    const parsed: unknown = JSON.parse(raw)
    return isServerFrame(parsed) ? parsed : null
  } catch {
    return null
  }
}

/** O replay guarda só `init` + `events`; o `done` é derivado do último estado. */
function demoDoneFrame(frames: readonly EventsFrame[]): DoneFrame {
  const last = frames.at(-1)
  const outcome = last !== undefined && isGameOver(last.view.outcome) ? last.view.outcome : 'Draw'
  return { type: 'done', outcome, turns: last?.view.turn ?? 0, durationMs: 0 }
}
