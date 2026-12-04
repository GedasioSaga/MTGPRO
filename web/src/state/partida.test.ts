import assert from 'node:assert/strict'
import { afterEach, beforeEach, mock, test } from 'node:test'
import { createStore } from 'zustand/vanilla'

import { criarPartida } from './partida.ts'
import type { OuvintesDaConexao } from './partida.ts'
import type { MatchStore, TableSetup } from './matchStore'
import type { ChoiceFrame, ClientFrame, GameView, MatchEvent, ServerFrame } from '../types/protocol.ts'

function view(turn: number, nomeDaCarta = 'Forest'): GameView {
  return {
    turn,
    step: 'PrecombatMain',
    stepLabel: 'Principal',
    phase: 'PrecombatMain',
    activePlayer: 0,
    priorityPlayer: 0,
    outcome: 'Ongoing',
    players: [],
    cards: [
      {
        id: 1,
        name: nomeDaCarta,
        manaCost: null,
        manaValue: 0,
        typeLine: 'Basic Land — Forest',
        oracleText: '',
        flavorText: null,
        colors: 0,
        power: null,
        toughness: null,
        basePower: null,
        baseToughness: null,
        loyalty: null,
        damage: 0,
        tapped: false,
        faceDown: false,
        summoningSick: false,
        attacking: null,
        blocking: [],
        blockedBy: [],
        counters: [],
        keywords: [],
        attachedTo: null,
        attachments: [],
        isToken: false,
        controller: 0,
        owner: 0,
        zone: 'Battlefield',
        artKey: null,
        rarity: null,
        setCode: null,
        isLegalTarget: false,
        isActionable: false,
        isCommander: false,
        commanderTax: null,
      },
    ],
    battlefield: [[1], []],
    hands: [[], []],
    graveyards: [[], []],
    exiles: [[], []],
    command: [[], []],
    stack: [],
    prompt: null,
    logTail: [],
  }
}

function pergunta(seq: number): ChoiceFrame {
  return {
    type: 'choice',
    seq,
    player: 0,
    prompt: 'Sua vez de agir',
    options: [{ index: 0, label: 'Passar', objects: [], players: [] }],
    timeoutMs: 600_000,
  }
}

const EVENTO: MatchEvent = { type: 'stepChange', step: 'PrecombatMain', label: 'Principal' }

const MESA_COM_VOCE: TableSetup = {
  format: 'standard',
  seats: [{ deck: 'a', bot: 'random', human: true }, { deck: 'b', bot: 'random' }],
  seed: 7,
  speed: 1,
  engine: 'mtgpro',
}

const MESA_SO_DE_BOTS: TableSetup = {
  format: 'standard',
  seats: [{ deck: 'a', bot: 'random' }, { deck: 'b', bot: 'random' }],
  seed: 7,
  speed: 1,
  engine: 'mtgpro',
}

/** Dublê do transporte: guarda o que a store mandou e entrega o que o teste quiser. */
function montar(
  opcoes: { agora?: () => number; aoReceberQuadro?: (frame: ServerFrame, setup: TableSetup | null) => void } = {},
) {
  const enviados: ClientFrame[] = []
  let ouvintes: OuvintesDaConexao | null = null
  let aberta = true
  const store = createStore<MatchStore>()(
    criarPartida({
      abrirConexao: (o) => {
        ouvintes = o
        return {
          start: (frame) => {
            enviados.push(frame)
          },
          send: (frame) => {
            if (!aberta) return false
            enviados.push(frame)
            return true
          },
          close: () => {},
        }
      },
      registrarFim: () => {},
      esquecerMesa: () => {},
      agora: opcoes.agora ?? (() => 0),
      aoReceberQuadro: opcoes.aoReceberQuadro,
    }),
  )
  const servidor = (frame: ServerFrame): void => {
    assert.ok(ouvintes !== null, 'a store ainda não abriu a conexão')
    ouvintes.onFrame(frame)
  }
  return {
    store,
    enviados,
    servidor,
    cair: () => {
      aberta = false
    },
    status: (s: Parameters<OuvintesDaConexao['onStatus']>[0]) => {
      assert.ok(ouvintes !== null)
      ouvintes.onStatus(s)
    },
  }
}

/** Drena a fila: o ritmo da store é por `setTimeout`. */
function drenar(): void {
  mock.timers.tick(60_000)
}

beforeEach(() => mock.timers.enable({ apis: ['setTimeout'] }))
afterEach(() => mock.timers.reset())

test('init novo zera a fila e a pergunta da partida anterior', () => {
  const { store, servidor } = montar()
  store.getState().start(MESA_COM_VOCE)
  servidor({ type: 'init', view: view(1), players: ['Ana', 'Bot'], seed: 7 })
  // Partida A: eventos ainda na fila e uma pergunta guardada atrás deles.
  servidor({ type: 'events', events: [EVENTO, EVENTO], view: view(3, 'Carta da partida A') })
  servidor(pergunta(5))
  // Partida B começa antes de a fila de A drenar.
  servidor({ type: 'init', view: view(1, 'Carta da partida B'), players: ['Ana', 'Bot'], seed: 8 })
  drenar()

  const s = store.getState()
  assert.equal(s.choice, null, 'a pergunta da partida A não aparece na B')
  assert.deepEqual(s.eventQueue, [])
  assert.equal(s.view?.cards[0]?.name, 'Carta da partida B', 'a view da A não sobrescreve a da B')
  assert.equal(s.view?.turn, 1)
})

// Pedido de 12/10/2026: no motor MTGPRO o fim dizia "Jogador 2 venceu", como se
// os nomes nunca chegassem. A ordem real do fio (medida no navegador) e
// events, choice (mulligan), events, init, events...: o init chega DEPOIS do
// mulligan. Os nomes do init tem de durar ate o done.
test('na ordem do MTGPRO (mulligan antes do init) os nomes chegam ate o fim', () => {
  const { store, servidor } = montar()
  store.getState().start(MESA_COM_VOCE)
  servidor({ type: 'events', events: [EVENTO], view: view(0) })
  servidor({ ...pergunta(1), prompt: 'Ficar com esta mão?' })
  drenar()
  store.getState().answerChoice(0)
  servidor({ type: 'events', events: [EVENTO], view: view(0) })
  servidor({ type: 'init', view: view(1), players: ['Fanaticos do Teste', 'Gruul Stampede'], seed: 7 })
  servidor({ type: 'events', events: [EVENTO, EVENTO], view: view(2) })
  servidor({ type: 'done', outcome: { Winner: 1 }, turns: 2, durationMs: 1000 })
  drenar()

  const s = store.getState()
  assert.equal(s.connection, 'done')
  assert.deepEqual(s.playerNames, ['Fanaticos do Teste', 'Gruul Stampede'])
})

test('passo com a fila vazia revela a pergunta guardada', () => {
  const { store, servidor } = montar()
  store.getState().start(MESA_SO_DE_BOTS)
  servidor({ type: 'init', view: view(1), players: ['A', 'B'], seed: 7 })
  drenar()
  store.getState().pause()
  servidor(pergunta(3))
  store.getState().step()

  assert.equal(store.getState().choice?.seq, 3, 'a pergunta não fica presa com a fila vazia')
})

test('resposta que nao sai mantem a pergunta e diz que a conexao caiu', () => {
  const { store, servidor, cair } = montar()
  store.getState().start(MESA_COM_VOCE)
  servidor({ type: 'init', view: view(1), players: ['Ana', 'Bot'], seed: 7 })
  servidor(pergunta(4))
  drenar()
  assert.equal(store.getState().choice?.seq, 4)

  cair()
  store.getState().answerChoice(0)

  const s = store.getState()
  assert.equal(s.choice?.seq, 4, 'a pergunta continua na tela')
  assert.equal(s.connection, 'lost')
  assert.ok(s.error !== null && s.error.length > 0, 'a tela tem o que dizer')
})

test('com voce na mesa a pausa nao vai ao servidor nem para a mesa', () => {
  const { store, servidor, enviados } = montar()
  store.getState().start(MESA_COM_VOCE)
  servidor({ type: 'init', view: view(1), players: ['Ana', 'Bot'], seed: 7 })
  assert.equal(store.getState().podePausar, false)

  store.getState().pause()
  store.getState().step()

  assert.ok(!enviados.some((f) => f.type === 'pause' || f.type === 'step'), 'o servidor ignora pausa com humano')
  assert.equal(store.getState().playing, true, 'a mesa segue: o prazo da sua decisão corre no servidor')
})

test('sem voce na mesa a pausa continua valendo', () => {
  const { store, servidor, enviados } = montar()
  store.getState().start(MESA_SO_DE_BOTS)
  servidor({ type: 'init', view: view(1), players: ['A', 'B'], seed: 7 })
  assert.equal(store.getState().podePausar, true)

  store.getState().pause()

  assert.ok(enviados.some((f) => f.type === 'pause'))
  assert.equal(store.getState().playing, false)
})

test('o prazo da pergunta conta da chegada, nao da revelacao', () => {
  let agora = 1_000
  const { store, servidor } = montar({ agora: () => agora })
  store.getState().start(MESA_COM_VOCE)
  servidor({ type: 'init', view: view(1), players: ['Ana', 'Bot'], seed: 7 })
  servidor({ type: 'events', events: [EVENTO, EVENTO, EVENTO], view: view(2) })
  servidor(pergunta(9))
  agora = 4_000
  drenar()

  const s = store.getState()
  assert.equal(s.choice?.seq, 9)
  assert.equal(s.choiceRecebidaEm, 1_000, 'a pergunta chegou em 1000, mesmo revelada depois')
})

// Fase 3 da ponte: a divisão vai como `divide {seq, amounts}` e NÃO fecha a
// pergunta — o motor pode recusar com o motivo, e o jogador monta de novo.
test('divisao recusada deixa a pergunta aberta com o motivo; a aceita fecha no frame seguinte', () => {
  const { store, enviados, servidor } = montar()
  store.getState().start(MESA_COM_VOCE)
  servidor({ type: 'init', view: view(1), players: ['Ana', 'Bot'], seed: 7 })
  servidor({
    ...pergunta(31),
    kind: 'divide',
    options: [{ index: 0, label: 'Divisão padrão', objects: [], players: [] }],
    divide: {
      total: 3,
      min: 1,
      unit: 'dano',
      source: 9,
      targets: [
        { label: 'Grizzly Bears', objects: [30], players: [], max: 3, suggested: 2 },
        { label: 'Bot', objects: [], players: [1], max: 3, suggested: 1 },
      ],
    },
  })
  drenar()

  store.getState().divide([3, 1])
  assert.deepEqual(enviados.at(-1), { type: 'divide', seq: 31, amounts: [3, 1] })
  servidor({ type: 'rejected', seq: 31, message: 'a soma precisa ser 3' })
  drenar()
  let s = store.getState()
  assert.equal(s.choice?.seq, 31, 'a pergunta continua aberta depois da recusa')
  assert.deepEqual(s.rejected, { seq: 31, message: 'a soma precisa ser 3' })

  // Mandar de novo apaga a recusa velha; o frame seguinte do motor fecha a pergunta.
  store.getState().divide([2, 1])
  assert.equal(store.getState().rejected, null)
  servidor({ type: 'events', events: [EVENTO], view: view(1) })
  drenar()
  s = store.getState()
  assert.equal(s.choice, null)
  assert.deepEqual(enviados.at(-1), { type: 'divide', seq: 31, amounts: [2, 1] })
})

test('a ordem vai com topo e fundo como o painel montou', () => {
  const { store, enviados, servidor } = montar()
  store.getState().start(MESA_COM_VOCE)
  servidor({ type: 'init', view: view(1), players: ['Ana', 'Bot'], seed: 7 })
  servidor({ ...pergunta(34), kind: 'order' })
  drenar()
  store.getState().order([1], [0])
  assert.deepEqual(enviados.at(-1), { type: 'order', seq: 34, top: [1], bottom: [0] })
})

// Decisão de 12/10/2026: o auto-passe fica, mas a tela diz "Nada a fazer,
// passando" quando o motor passou por você e o passo andou sem pergunta.
function janelaComJogada(seq: number): ChoiceFrame {
  return {
    ...pergunta(seq),
    options: [
      { index: 0, label: 'Passar', objects: [], players: [] },
      { index: 1, label: 'Conjurar Grizzly Bears', objects: [5], players: [] },
    ],
  }
}

const PARA_O_COMBATE: MatchEvent = { type: 'stepChange', step: 'BeginCombat', label: 'Início do combate' }

test('jogou e o motor passou sozinho: o aviso aparece quando o passo anda na tela', () => {
  const { store, servidor } = montar()
  store.getState().start(MESA_COM_VOCE)
  servidor({ type: 'init', view: view(1), players: ['Ana', 'Bot'], seed: 7 })
  servidor(janelaComJogada(2))
  drenar()
  store.getState().answerChoice(1)
  assert.equal(store.getState().avisoDePasse, null, 'conjurar não avisa nada sozinho')

  servidor({ type: 'events', events: [EVENTO, PARA_O_COMBATE], view: view(1) })
  drenar()
  const primeiro = store.getState().avisoDePasse
  assert.ok(primeiro !== null, 'a principal acabou sem pergunta nova')

  store.getState().dispensarAvisoDePasse()
  assert.equal(store.getState().avisoDePasse, null)
})

test('passar com o OK não gera o aviso', () => {
  const { store, servidor } = montar()
  store.getState().start(MESA_COM_VOCE)
  servidor({ type: 'init', view: view(1), players: ['Ana', 'Bot'], seed: 7 })
  servidor(janelaComJogada(2))
  drenar()
  store.getState().answerChoice(0)
  servidor({ type: 'events', events: [PARA_O_COMBATE], view: view(1) })
  drenar()
  assert.equal(store.getState().avisoDePasse, null)
})

test('mesa só de bots nunca avisa', () => {
  const { store, servidor } = montar()
  store.getState().start(MESA_SO_DE_BOTS)
  servidor({ type: 'init', view: view(1), players: ['A', 'B'], seed: 7 })
  servidor({ type: 'events', events: [PARA_O_COMBATE], view: view(1) })
  drenar()
  assert.equal(store.getState().avisoDePasse, null)
})

test('conexao perdida depois do init para a mesa e diz por que', () => {
  const { store, servidor, status } = montar()
  store.getState().start(MESA_COM_VOCE)
  servidor({ type: 'init', view: view(1), players: ['Ana', 'Bot'], seed: 7 })
  status({ kind: 'lost' })

  const s = store.getState()
  assert.equal(s.connection, 'lost')
  assert.equal(s.playing, false)
  assert.ok(s.error !== null && s.error.length > 0)
})

// Medido no app 0.2.2 (03/12/2026): o motor manda as mãos iniciais num frame
// só, cada carta como cardMoved + cardDrawn, e o "Ficar com esta mão?" logo
// atrás. A tela tocava cada um a 150 ms: 106 eventos = 16 s parados antes da
// primeira pergunta, com a mesa sem mudar (a view só entra no fim do frame).
function maosIniciais(cartasPorJogador: number, jogadores: number): MatchEvent[] {
  const eventos: MatchEvent[] = [{ type: 'log', text: 'Ana embaralhou o grimório' }]
  for (let jogador = 0; jogador < jogadores; jogador += 1) {
    for (let i = 0; i < cartasPorJogador; i += 1) {
      const card = jogador * 100 + i
      eventos.push({ type: 'cardMoved', card, from: 'Library', to: 'Hand', owner: jogador, reveal: false })
      eventos.push({ type: 'cardDrawn', card, player: jogador })
    }
  }
  return eventos
}

/**
 * Anda o relógio como o navegador anda, de 10 em 10 ms. `mock.timers.tick`
 * só roda o que já estava agendado quando a chamada começou: o `setTimeout`
 * que o `tick` da fila agenda cai na chamada seguinte, então um salto único
 * de 60 s consome UM evento com pausa, e não a fila inteira.
 */
function passarTempo(ms: number): void {
  for (let andado = 0; andado < ms; andado += 10) mock.timers.tick(10)
}

/** Menos que uma compra (150 ms) e mais que os 40 ms do primeiro quadro. */
const POUCOS_QUADROS_MS = 120

test('as maos iniciais nao seguram a pergunta do mulligan', () => {
  const { store, servidor } = montar()
  store.getState().start(MESA_COM_VOCE)
  servidor({ type: 'init', view: view(0), players: ['Ana', 'Bot'], seed: 7 })
  const preparo = maosIniciais(10, 3)
  assert.equal(preparo.length, 61)
  servidor({ type: 'events', events: preparo, view: view(0, 'Mão de abertura') })
  servidor({ ...pergunta(1), prompt: 'Ficar com esta mão?' })
  passarTempo(POUCOS_QUADROS_MS)

  const s = store.getState()
  assert.equal(s.choice?.seq, 1, 'a pergunta não espera 61 x 150 ms de compras que já aconteceram')
  assert.equal(s.view?.cards[0]?.name, 'Mão de abertura', 'a mesa já mostra a mão')
  assert.deepEqual(s.eventQueue, [])
  assert.deepEqual(s.currentEvent, preparo.at(-1), 'cada evento passou pela store, o último por último')
})

test('no frame em que o turno 1 comeca, so o preparo vai de uma vez', () => {
  const { store, servidor } = montar()
  store.getState().start(MESA_COM_VOCE)
  servidor({ type: 'init', view: view(0), players: ['Ana', 'Bot'], seed: 7 })
  const turno1: MatchEvent = { type: 'turnStart', turn: 1, player: 0 }
  servidor({ type: 'events', events: [...maosIniciais(7, 2), turno1, EVENTO], view: view(1) })
  servidor(pergunta(2))
  passarTempo(POUCOS_QUADROS_MS)

  let s = store.getState()
  assert.deepEqual(s.currentEvent, turno1, 'o turno 1 anima no ritmo de sempre')
  assert.equal(s.choice, null, 'a pergunta espera o turno 1 ser mostrado')
  passarTempo(1_000)
  s = store.getState()
  assert.equal(s.choice?.seq, 2)
})

// Medido no app 0.2.2 (04/12/2026): o quadro com a mão chega segundos antes
// de a mão ser desenhada, e a imagem só começava a baixar no desenho. A
// pré-carga (`card/preCargaDeImpressas.ts`) precisa do quadro na CHEGADA.
test('a pre-carga recebe cada quadro na chegada, antes de a fila aplicar a view', () => {
  const recebidos: { frame: ServerFrame; setup: TableSetup | null }[] = []
  const { store, servidor } = montar({ aoReceberQuadro: (frame, setup) => recebidos.push({ frame, setup }) })
  store.getState().start(MESA_COM_VOCE)
  servidor({ type: 'init', view: view(1), players: ['Ana', 'Bot'], seed: 7 })
  const turno2: MatchEvent = { type: 'turnStart', turn: 2, player: 0 }
  servidor({ type: 'events', events: [turno2, ...maosIniciais(1, 1)], view: view(2, 'Carta comprada') })

  assert.equal(store.getState().view?.turn, 1, 'a fila ainda não tocou a compra')
  assert.deepEqual(
    recebidos.map((r) => r.frame.type),
    ['init', 'events'],
  )
  const ultimo = recebidos.at(-1)
  assert.ok(ultimo !== undefined && ultimo.frame.type === 'events')
  assert.equal(ultimo.frame.view.cards[0]?.name, 'Carta comprada')
  assert.equal(ultimo.setup, store.getState().setup, 'a mesa vai junto: é ela que diz qual assento é o seu')
})

test('depois do primeiro turno a pergunta continua esperando a animacao', () => {
  const { store, servidor } = montar()
  store.getState().start(MESA_COM_VOCE)
  servidor({ type: 'init', view: view(1), players: ['Ana', 'Bot'], seed: 7 })
  const turno2: MatchEvent = { type: 'turnStart', turn: 2, player: 1 }
  servidor({ type: 'events', events: [turno2, ...maosIniciais(3, 1)], view: view(2) })
  servidor(pergunta(3))
  passarTempo(POUCOS_QUADROS_MS)
  assert.deepEqual(store.getState().currentEvent, turno2)
  assert.equal(store.getState().choice, null, 'compra no meio da partida anima carta a carta')

  // turnStart 260 + log 100 + 6 x 150 = 1,26 s a partir do primeiro quadro.
  passarTempo(1_000)
  assert.equal(store.getState().choice, null, 'o ritmo de sempre: ainda animando')
  passarTempo(500)
  assert.equal(store.getState().choice?.seq, 3)
})

// EF-CARTAS-FORA-DA-MESA: o Dark Confidant revela e a mesa so via o texto com
// os nomes, por 6 s. Notice com cartas vira "Cartas reveladas", que fica ate o
// jogador fechar; duas seguidas fazem fila, nenhuma se perde.
test('notice com cartas vira revelacao que fica ate fechar, em fila', () => {
  const { store, servidor } = montar()
  store.getState().start(MESA_COM_VOCE)
  servidor({ type: 'init', view: view(1), players: ['Ana', 'Bot'], seed: 7 })
  const carta = view(1, 'Lightning Bolt').cards[0]
  servidor({ type: 'notice', player: 0, message: 'Dark Confidant revela: Lightning Bolt', cards: [{ ...carta, id: 90 }] })
  servidor({ type: 'notice', player: 0, message: 'Telepathy: Forest', cards: [{ ...carta, id: 91, name: 'Forest' }] })
  servidor({ type: 'notice', player: 0, message: 'O prazo acabou' })

  const s = store.getState()
  assert.deepEqual(s.revelacoes.map((r) => [r.message, r.cards.map((c) => c.id)]), [
    ['Dark Confidant revela: Lightning Bolt', [90]],
    ['Telepathy: Forest', [91]],
  ])
  assert.equal(s.notice?.message, 'O prazo acabou', 'aviso sem carta continua no recado de sempre')
  s.dispensarRevelacao()
  assert.deepEqual(store.getState().revelacoes.map((r) => r.cards[0].id), [91])
})
