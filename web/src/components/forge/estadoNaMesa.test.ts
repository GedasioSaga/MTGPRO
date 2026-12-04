import assert from 'node:assert/strict'
import { test } from 'node:test'

import type { CardView, GameView, PlayerView } from '../../types/protocol.ts'
import { buildMatchState, esquecerMesa } from './matchState.ts'
import { descricaoDaMaldicao, estadoNaMesa, maldicoesSobre } from './estadoNaMesa.ts'

/** Uma carta completa no campo; cada caso só diz o que a distingue. */
function carta(parcial: Partial<CardView> & { id: number }): CardView {
  return {
    name: `Carta ${parcial.id}`,
    manaCost: null, manaValue: 0, typeLine: null, oracleText: null, flavorText: null, colors: 0,
    power: null, toughness: null, basePower: null, baseToughness: null, loyalty: null,
    damage: 0, tapped: false, faceDown: false, summoningSick: false,
    attacking: null, blocking: [], blockedBy: [], counters: [], keywords: [],
    attachedTo: null, attachments: [], isToken: false, controller: 0, owner: 0,
    zone: 'Battlefield', artKey: null, rarity: null, setCode: null,
    isLegalTarget: false, isActionable: false, isCommander: false, commanderTax: null,
    ...parcial,
  }
}

function jogador(id: number): PlayerView {
  return {
    id, name: `Jogador ${id + 1}`, life: 40, poison: 0,
    manaPool: { colored: [0, 0, 0, 0, 0], colorless: 0 },
    handCount: 0, libraryCount: 90, graveyardCount: 0, exileCount: 0,
    landsPlayedThisTurn: 0, maxLandsPerTurn: 1,
    hasLost: false, isActive: id === 0, hasPriority: id === 0, commanderDamage: [],
  }
}

function mesa(cartas: readonly CardView[], campo: number[][]): GameView {
  return {
    turn: 5, step: 'PrecombatMain', stepLabel: 'Main 1', phase: 'PrecombatMain', activePlayer: 0, priorityPlayer: 0,
    outcome: 'Ongoing', players: campo.map((_, i) => jogador(i)), cards: cartas.map((c) => ({ ...c })),
    battlefield: campo, hands: campo.map(() => []), graveyards: campo.map(() => []),
    exiles: campo.map(() => []), command: campo.map(() => []), stack: [], prompt: null, logTail: [],
  }
}

const nomes = new Map([[0, 'Ana'], [1, 'Bia'], [2, 'Caio']])

// Curse of Opulence do assento 0 presa ao assento 2: a ponte manda
// `enchantedPlayer`, e a carta segue na lista do campo de quem lançou.
const opulencia = carta({ id: 9, name: 'Curse of Opulence', controller: 0, enchantedPlayer: 2 })
const urso = carta({ id: 7, name: 'Grizzly Bears', controller: 1 })
const emFase = carta({ id: 8, name: 'Llanowar Elves', controller: 1, phasedOut: true })

test('maldição sai no assento amaldiçoado, não em quem lançou', () => {
  const view = mesa([opulencia, urso, emFase], [[9], [7, 8], []])
  const porId = Object.fromEntries(view.cards.map((c) => [c.id, c]))
  assert.deepEqual(maldicoesSobre(view, 2, porId).map((c) => c.id), [9])
  assert.deepEqual(maldicoesSobre(view, 0, porId), [])
  assert.deepEqual(maldicoesSobre(view, 1, porId), [])
})

test('o assento ganha a lista de maldições, estável entre quadros', () => {
  esquecerMesa()
  const primeiro = buildMatchState(mesa([opulencia, urso], [[9], [7], []]), {}, 0)
  assert.deepEqual(primeiro.seats[2]?.maldicoes.map((c) => c.name), ['Curse of Opulence'])
  assert.deepEqual(primeiro.seats[0]?.maldicoes, [])
  const segundo = buildMatchState(mesa([opulencia, urso], [[9], [7], []]), {}, 0)
  assert.equal(segundo.seats[2], primeiro.seats[2])
})

test('virar fase muda a carta estabilizada (o campo não congela)', () => {
  esquecerMesa()
  buildMatchState(mesa([urso], [[], [7], []]), {}, 0)
  const depois = buildMatchState(mesa([{ ...urso, phasedOut: true }], [[], [7], []]), {}, 0)
  assert.equal(depois.seats[1]?.battlefield[0]?.phasedOut, true)
})

test('permanente em fase ganha selo e dica', () => {
  const estado = estadoNaMesa(emFase, nomes)
  assert.equal(estado?.tipo, 'fase')
  assert.equal(estado?.rotulo, 'Em fase')
  assert.match(estado?.descricao ?? '', /Llanowar Elves/)
  assert.match(estado?.descricao ?? '', /fora do jogo/)
})

test('maldição no campo diz em quem está', () => {
  const estado = estadoNaMesa(opulencia, nomes)
  assert.equal(estado?.tipo, 'maldicao')
  assert.equal(estado?.rotulo, 'Em Caio')
  assert.equal(descricaoDaMaldicao(opulencia, nomes), 'Curse of Opulence, de Ana, presa a Caio')
})

test('carta comum e carta de ponte antiga (sem os campos) não ganham selo', () => {
  assert.equal(estadoNaMesa(urso, nomes), null)
  const antiga = carta({ id: 3 })
  delete antiga.phasedOut
  delete antiga.enchantedPlayer
  assert.equal(estadoNaMesa(antiga, nomes), null)
  // Sem os nomes da mesa, o assento vira "Jogador N".
  assert.equal(estadoNaMesa(opulencia, undefined)?.rotulo, 'Em Jogador 3')
})
