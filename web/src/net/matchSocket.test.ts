import assert from 'node:assert/strict'
import { afterEach, beforeEach, mock, test } from 'node:test'

import { MatchSocket } from './matchSocket.ts'
import type { MatchSocketStatus } from './matchSocket.ts'
import type { EventsFrame, GameView, InitFrame, ServerFrame } from '../types/protocol.ts'

/**
 * Dublê do `WebSocket` do navegador: só o que `MatchSocket` usa. O teste
 * decide quando abre, o que chega e quando cai.
 */
class SocketFalso {
  static readonly CONNECTING = 0
  static readonly OPEN = 1
  static readonly CLOSING = 2
  static readonly CLOSED = 3
  static criados: SocketFalso[] = []

  readonly url: string
  readyState = SocketFalso.CONNECTING
  enviados: string[] = []
  onopen: (() => void) | null = null
  onmessage: ((evento: { data: string }) => void) | null = null
  onerror: (() => void) | null = null
  onclose: (() => void) | null = null

  constructor(url: string) {
    this.url = url
    SocketFalso.criados.push(this)
  }

  send(dado: string): void {
    this.enviados.push(dado)
  }

  close(): void {
    this.readyState = SocketFalso.CLOSED
  }

  abrir(): void {
    this.readyState = SocketFalso.OPEN
    this.onopen?.()
  }

  receber(frame: ServerFrame): void {
    this.onmessage?.({ data: JSON.stringify(frame) })
  }

  cair(): void {
    this.readyState = SocketFalso.CLOSED
    this.onclose?.()
  }
}

const WEBSOCKET_DE_VERDADE = globalThis.WebSocket

function view(turn: number): GameView {
  return {
    turn,
    step: 'Upkeep',
    stepLabel: 'Manutenção',
    phase: 'Beginning',
    activePlayer: 0,
    priorityPlayer: 0,
    outcome: 'Ongoing',
    players: [],
    cards: [],
    battlefield: [[], []],
    hands: [[], []],
    graveyards: [[], []],
    exiles: [[], []],
    command: [[], []],
    stack: [],
    prompt: null,
    logTail: [],
  }
}

const INIT: InitFrame = { type: 'init', view: view(1), players: ['Ana', 'Bot'], seed: 7 }

const DEMO: { init: InitFrame; frames: EventsFrame[] } = {
  init: { type: 'init', view: view(1), players: ['Demo A', 'Demo B'], seed: 1 },
  frames: [{ type: 'events', events: [], view: view(2) }],
}

interface Rodada {
  conexao: MatchSocket
  status: MatchSocketStatus[]
  frames: ServerFrame[]
  demosCarregadas: () => number
}

function abrirConexao(): Rodada {
  const status: MatchSocketStatus[] = []
  const frames: ServerFrame[] = []
  let demos = 0
  const conexao = new MatchSocket({
    url: 'ws://teste/ws/match',
    onFrame: (frame) => frames.push(frame),
    onStatus: (s) => status.push(s),
    carregarDemo: async () => {
      demos += 1
      return DEMO
    },
  })
  conexao.start({ type: 'start', seats: [{ deck: 'a', bot: 'random' }, { deck: 'b', bot: 'random' }], seed: 7, speed: 1 })
  return { conexao, status, frames, demosCarregadas: () => demos }
}

/** Quantos `start` saíram, somando todos os sockets abertos. */
function startsEnviados(): number {
  return SocketFalso.criados.flatMap((s) => s.enviados).filter(ehStart).length
}

function ehStart(dado: string): boolean {
  const frame: unknown = JSON.parse(dado)
  return typeof frame === 'object' && frame !== null && 'type' in frame && frame.type === 'start'
}

function ultimo(socket: SocketFalso | undefined): SocketFalso {
  assert.ok(socket !== undefined, 'nenhum socket foi aberto')
  return socket
}

beforeEach(() => {
  SocketFalso.criados = []
  // O `MatchSocket` usa o construtor e as constantes `OPEN`/`CONNECTING` do
  // global; o dublê tem os dois, e só eles.
  globalThis.WebSocket = SocketFalso as unknown as typeof WebSocket // dublê de teste: cobre só o que MatchSocket usa
  mock.timers.enable({ apis: ['setTimeout'] })
})

afterEach(() => {
  mock.timers.reset()
  globalThis.WebSocket = WEBSOCKET_DE_VERDADE
})

test('queda depois do init nao reenvia o start: o servidor abriria outra partida', async () => {
  const rodada = abrirConexao()
  const primeiro = ultimo(SocketFalso.criados[0])
  primeiro.abrir()
  primeiro.receber(INIT)
  primeiro.cair()
  // Bem além de todo o backoff: se fosse reconectar, já teria reconectado.
  mock.timers.tick(60_000)
  await Promise.resolve()

  assert.equal(SocketFalso.criados.length, 1, 'nenhum socket novo depois do init')
  assert.equal(startsEnviados(), 1, 'um start só, o da partida que caiu')
  assert.deepEqual(rodada.status.at(-1), { kind: 'lost' }, 'a mesa fica sabendo que a conexão caiu')
})

test('queda depois do init nao cai para a demo no meio da partida real', async () => {
  const rodada = abrirConexao()
  const primeiro = ultimo(SocketFalso.criados[0])
  primeiro.abrir()
  primeiro.receber(INIT)
  primeiro.cair()
  // O servidor saiu do ar de vez: toda tentativa nova (se houver) cai também.
  for (let rodadaDeRetry = 0; rodadaDeRetry < 5; rodadaDeRetry += 1) {
    mock.timers.tick(60_000)
    const novo = SocketFalso.criados.at(-1)
    if (novo !== undefined && novo !== primeiro && novo.readyState === SocketFalso.CONNECTING) novo.cair()
  }
  await Promise.resolve()
  await Promise.resolve()

  assert.equal(rodada.demosCarregadas(), 0, 'a demo não é carregada')
  assert.deepEqual(rodada.frames, [INIT], 'nada chega depois do init da partida real')
  assert.ok(!rodada.status.some((s) => s.kind === 'offline'), 'não vira "offline"')
})

test('queda no mulligan do MTGPRO, antes do init, tambem nao reconecta', async () => {
  // O MTGPRO roda o mulligan dentro de `Game::new` e transmite os eventos e
  // a pergunta ANTES do `Init` (`sim.rs`: "o Init pode não ser o primeiro
  // frame"). Medido no navegador em 12/10/2026: derrubar o socket durante o
  // mulligan reabria a conexão e mandava um segundo `start`.
  const rodada = abrirConexao()
  const primeiro = ultimo(SocketFalso.criados[0])
  primeiro.abrir()
  primeiro.receber({ type: 'events', events: [], view: view(0) })
  primeiro.receber({
    type: 'choice',
    seq: 1,
    player: 0,
    prompt: 'Ficar com esta mão?',
    options: [{ index: 0, label: 'Ficar com a mão', objects: [], players: [] }],
    timeoutMs: 600_000,
  })
  primeiro.cair()
  mock.timers.tick(60_000)
  await Promise.resolve()

  assert.equal(SocketFalso.criados.length, 1, 'a partida já existia no servidor')
  assert.equal(startsEnviados(), 1)
  assert.deepEqual(rodada.status.at(-1), { kind: 'lost' })
})

test('recusa do servidor antes de qualquer frame nao conta como partida', () => {
  // `error` é o servidor dizendo NÃO ao pedido — nenhuma partida nasceu, e a
  // store volta ao lobby com a mensagem (`partida.ts`, frame `error`).
  abrirConexao()
  const primeiro = ultimo(SocketFalso.criados[0])
  primeiro.abrir()
  primeiro.receber({ type: 'error', message: 'deck ilegal' })
  primeiro.cair()
  mock.timers.tick(60_000)
  assert.equal(SocketFalso.criados.length, 2, 'sem partida, a reconexão continua valendo')
})

test('rejected e notice do servidor chegam a mesa', () => {
  // O caminho inteiro que o defeito 9 cortou: socket -> `parseFrame` ->
  // `isServerFrame` -> `onFrame`. A store recebe estes frames direto no dublê
  // (`partida.test.ts`), então só aqui o guard está no meio.
  const rodada = abrirConexao()
  const primeiro = ultimo(SocketFalso.criados[0])
  primeiro.abrir()
  primeiro.receber(INIT)
  const recusa: ServerFrame = { type: 'rejected', seq: 3, message: 'Ataque ilegal: criatura virada' }
  const aviso: ServerFrame = { type: 'notice', player: 0, message: 'Mana perdida no fim do passo' }
  primeiro.receber(recusa)
  primeiro.receber(aviso)

  assert.deepEqual(rodada.frames, [INIT, recusa, aviso])
})

test('queda antes do init reconecta e pede a partida de novo', () => {
  abrirConexao()
  const primeiro = ultimo(SocketFalso.criados[0])
  primeiro.abrir()
  primeiro.cair()
  mock.timers.tick(60_000)

  const segundo = ultimo(SocketFalso.criados[1])
  segundo.abrir()
  assert.equal(startsEnviados(), 2, 'sem init, nenhuma partida chegou a existir: pedir de novo é seguro')
})

test('sem servidor nenhum, a demo assume antes do primeiro init', async () => {
  const rodada = abrirConexao()
  // Três tentativas que nunca abrem.
  for (let tentativa = 0; tentativa < 3; tentativa += 1) {
    ultimo(SocketFalso.criados.at(-1)).cair()
    mock.timers.tick(60_000)
  }
  await Promise.resolve()
  await Promise.resolve()

  assert.equal(rodada.demosCarregadas(), 1)
  assert.equal(rodada.frames[0], DEMO.init)
  assert.ok(rodada.status.some((s) => s.kind === 'offline'))
})

test('send diz se o frame saiu', () => {
  const rodada = abrirConexao()
  const primeiro = ultimo(SocketFalso.criados[0])
  assert.equal(rodada.conexao.send({ type: 'pause' }), false, 'socket ainda conectando: não saiu')
  primeiro.abrir()
  assert.equal(rodada.conexao.send({ type: 'pause' }), true)
  primeiro.receber(INIT)
  primeiro.cair()
  assert.equal(rodada.conexao.send({ type: 'resume' }), false, 'socket caído: não saiu')
})
