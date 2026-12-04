import assert from 'node:assert/strict'
import { test } from 'node:test'

import type { CardView, GameView, PlayerView } from '../../types/protocol.ts'
import { buildMatchState, esquecerMesa } from './matchState.ts'
import { linhasDeInfo, marcadoresDoJogador } from './infoDaCarta.ts'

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

function jogador(id: number, counters?: [string, number][]): PlayerView {
  return {
    id, name: `Jogador ${id + 1}`, life: 40, poison: 0,
    ...(counters === undefined ? {} : { counters }),
    manaPool: { colored: [0, 0, 0, 0, 0], colorless: 0 },
    handCount: 0, libraryCount: 90, graveyardCount: 0, exileCount: 0,
    landsPlayedThisTurn: 0, maxLandsPerTurn: 1,
    hasLost: false, isActive: id === 0, hasPriority: id === 0, commanderDamage: [],
  }
}

function mesa(jogadores: PlayerView[]): GameView {
  return {
    turn: 5, step: 'PrecombatMain', stepLabel: 'Main 1', phase: 'PrecombatMain', activePlayer: 0, priorityPlayer: 0,
    outcome: 'Ongoing', players: jogadores, cards: [],
    battlefield: jogadores.map(() => []), hands: jogadores.map(() => []), graveyards: jogadores.map(() => []),
    exiles: jogadores.map(() => []), command: jogadores.map(() => []), stack: [], prompt: null, logTail: [],
  }
}

const nomes = new Map([[0, 'Ana'], [1, 'Bia']])

test('marcadores do jogador: só os com valor, veneno fica de fora (já tem a gota)', () => {
  assert.deepEqual(
    marcadoresDoJogador([['Energy', 3], ['Experience', 4], ['Poison', 2], ['Rad', 0], ['Ticket', 1], ['Shield', 1]]),
    [
      { chave: 'Energy', rotulo: 'Energia', valor: 3 },
      { chave: 'Experience', rotulo: 'Experiência', valor: 4 },
      { chave: 'Ticket', rotulo: 'Ingresso', valor: 1 },
      { chave: 'Shield', rotulo: 'Shield', valor: 1 },
    ],
  )
  // Servidor antigo não manda o campo.
  assert.deepEqual(marcadoresDoJogador(undefined), [])
})

test('o assento leva os marcadores e fica estável entre quadros iguais', () => {
  esquecerMesa()
  const primeiro = buildMatchState(mesa([jogador(0, [['Experience', 4]]), jogador(1)]), {}, 0)
  assert.deepEqual(primeiro.seats[0]?.marcadores, [{ chave: 'Experience', rotulo: 'Experiência', valor: 4 }])
  assert.deepEqual(primeiro.seats[1]?.marcadores, [])
  const segundo = buildMatchState(mesa([jogador(0, [['Experience', 4]]), jogador(1)]), {}, 0)
  assert.equal(segundo.seats[0], primeiro.seats[0])
  const terceiro = buildMatchState(mesa([jogador(0, [['Experience', 5]]), jogador(1)]), {}, 0)
  assert.notEqual(terceiro.seats[0], primeiro.seats[0])
  assert.equal(terceiro.seats[0]?.marcadores[0]?.valor, 5)
})

// Oblivion Ring de Bia com o Sol Ring de Ana embaixo.
const anel = carta({ id: 45, name: 'Oblivion Ring', controller: 1 })
const solRing = carta({ id: 21, name: 'Sol Ring', zone: 'Exile', exiledWith: 45 })
const virada = carta({ id: 22, name: null, faceDown: true, zone: 'Exile', exiledWith: 45 })
const porId = Object.fromEntries([anel, solRing, virada].map((c) => [c.id, c]))

test('exilada diz quem a exilou; quem exilou lista o que está embaixo', () => {
  assert.deepEqual(linhasDeInfo(solRing, porId, nomes), ['Exilada por Oblivion Ring'])
  assert.deepEqual(linhasDeInfo(anel, porId, nomes), ['Exilou: Sol Ring, carta virada para baixo'])
  // A carta que exilou já não está à vista (foi para a mão de alguém).
  assert.deepEqual(linhasDeInfo(solRing, { 21: solRing }, nomes), ['Exilada por outra carta'])
})

test('escolhas ao entrar: tipo, cor, carta nomeada e jogador', () => {
  const estandarte = carta({ id: 46, name: "Vanquisher's Banner", chosenType: 'Elf', chosenColors: ['green', 'white'] })
  const agulha = carta({ id: 47, name: 'Pithing Needle', namedCards: ['Sol Ring'] })
  const boneco = carta({ id: 48, name: 'Stuffy Doll', chosenPlayer: 1 })
  assert.deepEqual(linhasDeInfo(estandarte, porId, nomes), ['Tipo escolhido: Elf', 'Cores escolhidas: verde, branco'])
  assert.deepEqual(linhasDeInfo(agulha, porId, nomes), ['Carta nomeada: Sol Ring'])
  assert.deepEqual(linhasDeInfo(boneco, porId, nomes), ['Jogador escolhido: Bia'])
  assert.deepEqual(linhasDeInfo(carta({ id: 49, chosenColors: ['red'] }), porId, nomes), ['Cor escolhida: vermelho'])
})

test('carta comum e carta de ponte antiga não ganham linha', () => {
  assert.deepEqual(linhasDeInfo(carta({ id: 3, chosenColors: [], namedCards: [], chosenType: null }), porId, nomes), [])
  assert.deepEqual(linhasDeInfo(carta({ id: 4 }), porId, nomes), [])
})
