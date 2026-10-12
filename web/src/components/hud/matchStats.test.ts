import assert from 'node:assert/strict'
import { test } from 'node:test'
import type { CardView, GameView, PlayerView } from '../../types/protocol.ts'
import {
  currentLives,
  damageInTurn,
  damageTotals,
  EMPTY_STATS,
  handCounts,
  lifeByTurn,
  permanentCounts,
  playerNames,
  reduceStats,
  seatColor,
  seatCountOf,
} from './matchStats.ts'

function player(id: number, overrides: Partial<PlayerView> = {}): PlayerView {
  return {
    id,
    name: `P${id}`,
    life: 40,
    poison: 0,
    manaPool: { colored: [0, 0, 0, 0, 0], colorless: 0 },
    handCount: 7,
    libraryCount: 93,
    graveyardCount: 0,
    exileCount: 0,
    landsPlayedThisTurn: 0,
    maxLandsPerTurn: 1,
    hasLost: false,
    isActive: id === 0,
    hasPriority: false,
    commanderDamage: [],
    ...overrides,
  }
}

function card(id: number, controller: number, overrides: Partial<CardView> = {}): CardView {
  return {
    id,
    name: 'Bolt',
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
    controller,
    owner: controller,
    zone: 'Battlefield',
    artKey: null,
    rarity: null,
    setCode: null,
    isLegalTarget: false,
    isActionable: false,
    isCommander: false,
    commanderTax: null,
    ...overrides,
  }
}

function viewOf(seatCount: number, overrides: Partial<GameView> = {}): GameView {
  const players = Array.from({ length: seatCount }, (_, i) => player(i))
  return {
    turn: 1,
    step: 'PrecombatMain',
    stepLabel: 'Main',
    phase: 'PrecombatMain',
    activePlayer: 0,
    priorityPlayer: null,
    outcome: 'Ongoing',
    players,
    cards: [],
    battlefield: Array.from({ length: seatCount }, () => []),
    hands: Array.from({ length: seatCount }, () => []),
    graveyards: Array.from({ length: seatCount }, () => []),
    exiles: Array.from({ length: seatCount }, () => []),
    command: Array.from({ length: seatCount }, () => []),
    stack: [],
    prompt: null,
    logTail: [],
    ...overrides,
  }
}

test('seatCountOf lê o número de jogadores da view, com piso 2 quando nula', () => {
  assert.equal(seatCountOf(null), 2)
  assert.equal(seatCountOf(viewOf(3)), 3)
  assert.equal(seatCountOf(viewOf(4)), 4)
})

test('playerNames, currentLives, handCounts e permanentCounts cobrem os 4 assentos', () => {
  const view = viewOf(4, {
    players: [
      player(0, { name: 'Alice', life: 35, handCount: 5 }),
      player(1, { name: 'Bob', life: 40, handCount: 6 }),
      player(2, { name: 'Carol', life: 12, handCount: 3 }),
      player(3, { name: 'Dave', life: 0, handCount: 0 }),
    ],
    battlefield: [[1], [2, 3], [], [4, 5, 6]],
  })

  assert.deepEqual(playerNames(view, 4), ['Alice', 'Bob', 'Carol', 'Dave'])
  assert.deepEqual(currentLives(view, [], 4), [35, 40, 12, 0])
  assert.deepEqual(handCounts(view, 4), [5, 6, 3, 0])
  assert.deepEqual(permanentCounts(view, 4), [1, 2, 0, 3])
})

test('playerNames cai para nome numerado quando o assento não veio na view', () => {
  assert.deepEqual(playerNames(null, 3), ['Jogador 1', 'Jogador 2', 'Jogador 3'])
})

test('reduceStats: lifeChanged do assento 2 (mesa de 4) não é descartado', () => {
  const view = viewOf(4)
  const next = reduceStats(EMPTY_STATS, { type: 'lifeChanged', player: 2, delta: -5, total: 35 }, 1, view)
  assert.equal(next.samples.length, 1)
  // Sem amostra anterior o fallback é "todo mundo no valor do evento" — mesma
  // aproximação que o código original de 2 jogadores já fazia.
  assert.deepEqual(next.samples[0].life, [35, 35, 35, 35])
})

test('reduceStats: damageToPlayer atribui ao controlador real da fonte, não a "o outro"', () => {
  const view = viewOf(4, { activePlayer: 1, cards: [card(100, 2)] })
  const next = reduceStats(
    EMPTY_STATS,
    { type: 'damageToPlayer', source: 100, player: 3, amount: 7 },
    2,
    view,
  )
  assert.equal(next.damage.length, 1)
  // Carol (assento 2) controla a fonte que bateu em Dave (assento 3).
  assert.deepEqual(next.damage[0].dealt, [0, 0, 7, 0])
})

test('reduceStats: damageToPlayer sem a fonte em jogo cai para o jogador ativo', () => {
  const view = viewOf(3, { activePlayer: 1, cards: [] })
  const next = reduceStats(
    EMPTY_STATS,
    { type: 'damageToPlayer', source: 999, player: 0, amount: 4 },
    1,
    view,
  )
  assert.deepEqual(next.damage[0].dealt, [0, 4, 0])
})

test('reduceStats: damageToPlayer some do total quando não dá para atribuir (fonte fora de jogo e vítima é a ativa)', () => {
  const view = viewOf(3, { activePlayer: 0, cards: [] })
  const next = reduceStats(
    EMPTY_STATS,
    { type: 'damageToPlayer', source: 999, player: 0, amount: 4 },
    1,
    view,
  )
  assert.deepEqual(next.damage, [])
})

test('reduceStats acumula dano do mesmo turno em vez de sobrescrever', () => {
  const view = viewOf(3, { activePlayer: 1, cards: [card(1, 1)] })
  let stats = reduceStats(EMPTY_STATS, { type: 'damageToPlayer', source: 1, player: 0, amount: 3 }, 5, view)
  stats = reduceStats(stats, { type: 'damageToPlayer', source: 1, player: 2, amount: 2 }, 5, view)
  assert.equal(stats.damage.length, 1)
  assert.deepEqual(stats.damage[0].dealt, [0, 5, 0])
})

test('damageTotals soma por assento em mesas de 3 e 4', () => {
  const damage = [
    { turn: 1, dealt: [3, 0, 1] },
    { turn: 2, dealt: [0, 4, 2] },
  ]
  assert.deepEqual(damageTotals(damage, 3), [3, 4, 3])
})

test('caso de 2 jogadores continua funcionando (regressão)', () => {
  const view = viewOf(2, { activePlayer: 0, cards: [card(1, 0)] })
  let stats = reduceStats(EMPTY_STATS, { type: 'lifeChanged', player: 1, delta: -3, total: 17 }, 1, view)
  stats = reduceStats(stats, { type: 'damageToPlayer', source: 1, player: 1, amount: 3 }, 1, view)
  assert.deepEqual(stats.samples[0].life, [17, 17])
  assert.deepEqual(stats.damage[0].dealt, [3, 0])
  assert.deepEqual(damageTotals(stats.damage, 2), [3, 0])
  assert.deepEqual(currentLives(view, stats.samples, 2), [40, 40])
})

test('seatColor: os 4 assentos de uma mesa de Commander têm cores distintas (regressão)', () => {
  // `seatSwatch` de `board/boardVisuals.tsx` só define 2 tons e colide via
  // `% seatAccent.length`: o assento 2 herdava a cor do 0 e o 3 a do 1, e o
  // StatsPanel de uma mesa de 4 lia como mesa de 2 nas cores. `seatColor` usa
  // as 7 cores de mana e não pode repetir dentro dos 4 assentos de Commander.
  const cores = [0, 1, 2, 3].map((seat) => seatColor(seat).core)
  assert.equal(new Set(cores).size, 4)
})

test('seatColor é determinística e chaveada só pelo índice do assento', () => {
  assert.deepEqual(seatColor(2), seatColor(2))
  assert.notDeepEqual(seatColor(0), seatColor(1))
})

test('lifeByTurn dá um ponto por turno, com a vida do fim do turno', () => {
  const samples = [
    { turn: 1, life: [20, 20] },
    { turn: 3, life: [20, 17] },
    { turn: 3, life: [20, 15] },
    { turn: 5, life: [18, 15] },
  ]
  const serie = lifeByTurn(samples, 2, 6)
  assert.deepEqual(serie.turns, [1, 2, 3, 4, 5, 6])
  // O turno 3 termina em 15, não em 17: vale o último valor do turno.
  assert.deepEqual(serie.lives, [
    [20, 20, 20, 20, 18, 18],
    [20, 20, 15, 15, 15, 15],
  ])
})

test('lifeByTurn sem amostra não inventa ponto; mesa de 4 tem quatro séries', () => {
  assert.deepEqual(lifeByTurn([], 4, 3), { turns: [], lives: [[], [], [], []] })
  const serie = lifeByTurn([{ turn: 2, life: [40, 40, 40, 40] }], 4, 2)
  assert.deepEqual(serie.turns, [2])
  assert.equal(serie.lives.length, 4)
})

test('lifeByTurn: a vida da mesa manda no ponto do turno corrente', () => {
  const samples = [
    { turn: 1, life: [20, 20] },
    { turn: 2, life: [20, 15] },
  ]
  // O evento já disse 15; a visão (o que a mesa mostra) ainda diz 18.
  assert.deepEqual(lifeByTurn(samples, 2, 2, [20, 18]).lives, [
    [20, 20],
    [20, 18],
  ])
  // Turno passado não é reescrito.
  assert.deepEqual(lifeByTurn(samples, 2, 3, [20, 18]).lives, [
    [20, 20, 20],
    [20, 15, 18],
  ])
})

test('damageInTurn devolve zeros no turno sem dano', () => {
  const damage = [{ turn: 4, dealt: [3, 0, 2] }]
  assert.deepEqual(damageInTurn(damage, 4, 3), [3, 0, 2])
  assert.deepEqual(damageInTurn(damage, 5, 3), [0, 0, 0])
})
