import assert from 'node:assert/strict'
import { test } from 'node:test'

import { cartasParaPreCarregar, criarPreCarga } from './preCargaDeImpressas.ts'
import type { DependenciasDaPreCarga } from './preCargaDeImpressas.ts'
import type { VisualDoJogador } from './visualNaMesa'
import type { TableSetup } from '../../state/matchStore'
import type { CardView, GameView, ObjectId, ServerFrame } from '../../types/protocol'

function carta(id: ObjectId, nome: string | null, extra: Partial<CardView> = {}): CardView {
  return {
    id,
    name: nome,
    manaCost: null,
    manaValue: 0,
    typeLine: null,
    oracleText: null,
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
    zone: 'Library',
    artKey: nome,
    rarity: null,
    setCode: null,
    isLegalTarget: false,
    isActionable: false,
    isCommander: false,
    commanderTax: null,
    ...extra,
  }
}

function mesa(partes: Pick<GameView, 'cards' | 'hands' | 'command'> & Partial<GameView>): GameView {
  return {
    turn: 0,
    step: 'Untap',
    stepLabel: 'Untap',
    phase: 'Beginning',
    activePlayer: 0,
    priorityPlayer: null,
    outcome: 'Ongoing',
    players: [],
    battlefield: [],
    graveyards: [],
    exiles: [],
    stack: [],
    prompt: null,
    logTail: [],
    ...partes,
  }
}

// Commander de quatro como o `init` do Forge chega: comandantes na zona de
// comando, mãos ainda vazias, o resto na biblioteca (oculto ao observador).
const COMANDANTES = [
  carta(1, 'Grand Arbiter Augustin IV', { zone: 'Command', isCommander: true, owner: 0 }),
  carta(2, "Be'lakor, the Dark Master", { zone: 'Command', isCommander: true, owner: 1 }),
  carta(3, "Captain N'ghathrod", { zone: 'Command', isCommander: true, owner: 2 }),
  carta(4, 'Cloud, Ex-Soldier', { zone: 'Command', isCommander: true, owner: 3 }),
]
const BIBLIOTECA = carta(90, null, { artKey: null })

const INIT = mesa({
  cards: [...COMANDANTES, BIBLIOTECA],
  hands: [[], [], [], []],
  command: [[1], [2], [3], [4]],
})

// O quadro das mãos iniciais: a sua aberta, a do oponente oculta.
const COM_MAOS = mesa({
  cards: [
    ...COMANDANTES,
    carta(43, 'Sol Ring', { zone: 'Hand' }),
    carta(51, 'Adarkar Wastes', { zone: 'Hand' }),
    carta(174, null, { zone: 'Hand', owner: 1, artKey: null }),
  ],
  hands: [[43, 51], [174], [], []],
  command: [[1], [2], [3], [4]],
})

function nomes(cartas: readonly CardView[]): (string | null)[] {
  return cartas.map((c) => c.name)
}

test('no init vale o comandante de cada assento, e nada da biblioteca', () => {
  assert.deepEqual(nomes(cartasParaPreCarregar(INIT, 0)), [
    'Grand Arbiter Augustin IV',
    "Be'lakor, the Dark Master",
    "Captain N'ghathrod",
    'Cloud, Ex-Soldier',
  ])
})

test('a mão do humano entra; a do oponente, oculta, não', () => {
  const escolhidas = nomes(cartasParaPreCarregar(COM_MAOS, 0))
  assert.ok(escolhidas.includes('Sol Ring'))
  assert.ok(escolhidas.includes('Adarkar Wastes'))
  assert.equal(escolhidas.length, 6, 'quatro comandantes e as duas da sua mão')
  assert.ok(!escolhidas.includes(null), 'carta oculta nunca vira pedido de imagem')
})

test('mesa só de bots: só os comandantes, nenhuma mão', () => {
  assert.equal(cartasParaPreCarregar(COM_MAOS, null).length, 4)
})

test('carta virada na mão e comandante fora da zona de comando ficam de fora', () => {
  const view = mesa({
    cards: [
      carta(1, 'Atraxa, Praetors’ Voice', { zone: 'Battlefield', isCommander: true }),
      carta(7, 'Zoetic Cavern', { zone: 'Hand', faceDown: true }),
    ],
    hands: [[7]],
    command: [[]],
  })
  assert.deepEqual(cartasParaPreCarregar(view, 0), [])
})

test('quadro sem nada opcional (sem mão, sem comando, sem carta, assento além da lista) não quebra', () => {
  const vazia = mesa({ cards: [], hands: [], command: [] })
  assert.deepEqual(cartasParaPreCarregar(vazia, 0), [])
  assert.deepEqual(cartasParaPreCarregar(vazia, 3), [])
  assert.deepEqual(cartasParaPreCarregar(vazia, null), [])
})

// ---------------------------------------------------------------------------
// A fábrica, com o lote de `artLookup.ts` fingido
// ---------------------------------------------------------------------------

const MESA_COM_VOCE: TableSetup = {
  format: 'commander',
  seats: [
    { deck: 'a', bot: 'forge', human: true },
    { deck: 'b', bot: 'forge' },
    { deck: 'c', bot: 'forge' },
    { deck: 'd', bot: 'forge' },
  ],
  seed: 1,
  speed: 1,
  engine: 'forge',
}

function impressa(nome: string): string {
  return `https://cards.scryfall.io/normal/front/${nome.length}/x/${encodeURIComponent(nome)}.jpg?1`
}

/** O lote de verdade (`artLookup.ts`) lê `import.meta.env`; este faz o mesmo contrato à mão. */
function loteFalso(visual: VisualDoJogador | null = null) {
  const pedidos: string[] = []
  const emVoo = new Set<string>()
  const resolvidas = new Map<string, string | null>()
  const ouvintes = new Set<() => void>()
  const baixadas: string[] = []
  const deps: DependenciasDaPreCarga = {
    pedirArte: (nome) => {
      pedidos.push(nome)
      if (!resolvidas.has(nome)) emVoo.add(nome)
    },
    emEspera: (nome) => emVoo.has(nome),
    urlImpressa: (nome) => resolvidas.get(nome) ?? null,
    assinar: (ouvinte) => {
      ouvintes.add(ouvinte)
      return () => {
        ouvintes.delete(ouvinte)
      }
    },
    visualDaMesa: () => visual,
    baixar: (url) => {
      baixadas.push(url)
    },
  }
  const avisar = (): void => {
    for (const ouvinte of ouvintes) ouvinte()
  }
  return {
    deps,
    pedidos,
    baixadas,
    ouvintes,
    /** O lote volta: cada nome com a impressa (ou `null`, sem impressa). */
    voltar: (respostas: Record<string, string | null>) => {
      for (const [nome, url] of Object.entries(respostas)) {
        emVoo.delete(nome)
        resolvidas.set(nome, url)
      }
      avisar()
    },
    /** O lote falhou (rede): sai de "em voo" sem resposta nenhuma. */
    falhar: (nomesDoLote: readonly string[]) => {
      for (const nome of nomesDoLote) emVoo.delete(nome)
      avisar()
    },
  }
}

function quadro(view: GameView): ServerFrame {
  return { type: 'events', events: [], view }
}

test('o quadro pede o lote na chegada e baixa cada impressa quando ele volta, uma vez', () => {
  const lote = loteFalso()
  const preCarregar = criarPreCarga(lote.deps)

  preCarregar(quadro(COM_MAOS), MESA_COM_VOCE)
  assert.ok(lote.pedidos.includes('Sol Ring'), 'o lote sai na chegada do quadro, sem esperar a mão ser desenhada')
  assert.ok(lote.pedidos.includes('Grand Arbiter Augustin IV'))
  assert.equal(lote.baixadas.length, 0, 'sem URL ainda, nada a baixar')

  // O mesmo quadro de novo com o lote em voo: nada duplica.
  preCarregar(quadro(COM_MAOS), MESA_COM_VOCE)
  const resposta: Record<string, string> = {}
  for (const c of cartasParaPreCarregar(COM_MAOS, 0)) if (c.name !== null) resposta[c.name] = impressa(c.name)
  lote.voltar(resposta)

  assert.equal(lote.baixadas.length, 6)
  assert.equal(new Set(lote.baixadas).size, 6, 'cada impressa sai uma vez só')
  assert.ok(lote.baixadas.includes(impressa('Sol Ring')))
  assert.equal(lote.ouvintes.size, 0, 'nada mais à espera: larga a assinatura')

  // Quadro seguinte com as mesmas cartas (já resolvidas): nenhum download novo.
  preCarregar(quadro(COM_MAOS), MESA_COM_VOCE)
  assert.equal(lote.baixadas.length, 6)
})

test('nome já resolvido baixa na hora, sem assinar o lote', () => {
  const lote = loteFalso()
  const preCarregar = criarPreCarga(lote.deps)
  lote.voltar({ 'Sol Ring': impressa('Sol Ring') })

  const view = mesa({ cards: [carta(43, 'Sol Ring', { zone: 'Hand' })], hands: [[43]], command: [] })
  preCarregar(quadro(view), MESA_COM_VOCE)

  assert.deepEqual(lote.baixadas, [impressa('Sol Ring')])
  assert.equal(lote.ouvintes.size, 0)
})

test('sem impressa (fora do catálogo, face de trás) ou com o lote caído, nada baixa e a espera acaba', () => {
  const lote = loteFalso()
  const preCarregar = criarPreCarga(lote.deps)
  preCarregar({ type: 'init', view: INIT, players: [], seed: 1 }, MESA_COM_VOCE)

  lote.voltar({ 'Grand Arbiter Augustin IV': null, "Be'lakor, the Dark Master": null })
  lote.falhar(["Captain N'ghathrod", 'Cloud, Ex-Soldier'])

  assert.deepEqual(lote.baixadas, [])
  assert.equal(lote.ouvintes.size, 0, 'lote que falhou não deixa a pré-carga assinada para sempre')
})

test('arte escolhida no Editor: baixa a escolhida, sem lote e sem a do catálogo', () => {
  const ESCOLHIDA = 'https://cards.scryfall.io/normal/front/a/b/escolhida.jpg?2'
  const visual: VisualDoJogador = {
    dono: 0,
    porNome: new Map([['sol ring', { imagem: ESCOLHIDA, acabamento: null }]]),
  }
  const lote = loteFalso(visual)
  const preCarregar = criarPreCarga(lote.deps)

  preCarregar(quadro(COM_MAOS), MESA_COM_VOCE)

  assert.deepEqual(lote.baixadas, [ESCOLHIDA], 'a escolhida já é URL: sai na chegada do quadro')
  assert.ok(!lote.pedidos.includes('Sol Ring'), 'a impressa do catálogo dela nunca seria mostrada')
  assert.ok(lote.pedidos.includes('Adarkar Wastes'), 'a carta sem escolha segue pelo lote')
})

test('quadro sem view (pergunta, fim, erro) e mesa sem setup não fazem nada de errado', () => {
  const lote = loteFalso()
  const preCarregar = criarPreCarga(lote.deps)
  preCarregar({ type: 'done', outcome: 'Draw', turns: 3, durationMs: 10 }, MESA_COM_VOCE)
  preCarregar({ type: 'error', message: 'deck ilegal' }, null)
  assert.deepEqual(lote.pedidos, [])

  // Sem setup (mesa de desenvolvimento): sem humano, só os comandantes.
  preCarregar(quadro(COM_MAOS), null)
  assert.equal(lote.pedidos.length, 4)
})
