import assert from 'node:assert/strict'
import { test } from 'node:test'

import type { Baralho, CartaCatalogo, EntradaDeck } from '../editor/deckModel.ts'
import type { SeatFrame } from '../../types/protocol.ts'
import { visualDaCarta, visualDoJogador } from './visualNaMesa.ts'

function carta(nome: string): CartaCatalogo {
  return {
    chave: nome.toLowerCase(),
    oracleId: null,
    nome,
    manaCost: '',
    manaValue: 0,
    colors: [],
    colorIdentity: [],
    typeLine: '',
    rarity: 'common',
    setCode: '',
    playable: true,
    unsupportedReason: null,
    imageArtCrop: null,
    imageNormal: null,
    oracleText: '',
    legalities: {},
  }
}

function entrada(nome: string, quantidade: number, extra: Partial<EntradaDeck> = {}): EntradaDeck {
  return { carta: carta(nome), quantidade, printingId: null, imagemEscolhida: null, ...extra }
}

const GALAXY = 'https://cards.scryfall.io/normal/front/a/b/galaxy.jpg?1'

const FOIL: Baralho = {
  id: 'foil',
  nome: 'Deck foil',
  formato: 'modern',
  principal: [
    entrada('Scavenger Grounds', 2, { printingId: 'eos-127', imagemEscolhida: GALAXY, acabamento: 'galaxyfoil' }),
    entrada('Lightning Bolt', 4, { acabamento: 'foil' }),
    entrada('Mountain', 14),
  ],
  reserva: [],
  comandante: null,
  atualizadoEm: '2026-10-12T00:00:00Z',
}

const LISTA = [
  { name: 'Scavenger Grounds', count: 2 },
  { name: 'Lightning Bolt', count: 4 },
  { name: 'Mountain', count: 14 },
]

function mesa(...assentos: SeatFrame[]): { seats: SeatFrame[] } {
  return { seats: assentos }
}

const BOT: SeatFrame = { deck: 'goblins', bot: 'heuristic' }

test('o assento humano leva a arte e o acabamento escolhidos no Editor', () => {
  const visual = visualDoJogador(mesa(BOT, { deckList: LISTA, bot: 'heuristic', human: true }), [FOIL])
  assert.notEqual(visual, null)
  assert.equal(visual?.dono, 1)
  assert.deepEqual(
    visualDaCarta(visual, { owner: 1, name: 'Scavenger Grounds', isToken: false, faceDown: false }),
    { imagem: GALAXY, acabamento: 'galaxyfoil' },
  )
  // Caixa diferente no nome do motor não pode perder o foil.
  assert.equal(
    visualDaCarta(visual, { owner: 1, name: 'lightning bolt', isToken: false, faceDown: false })?.acabamento,
    'foil',
  )
})

test('carta sem escolha, carta do oponente, ficha e carta virada para baixo ficam sem visual', () => {
  const visual = visualDoJogador(mesa(BOT, { deckList: LISTA, bot: 'heuristic', human: true }), [FOIL])
  assert.equal(visualDaCarta(visual, { owner: 1, name: 'Mountain', isToken: false, faceDown: false }), null)
  // O oponente pode ter a mesma carta: o foil é de quem escolheu.
  assert.equal(visualDaCarta(visual, { owner: 0, name: 'Lightning Bolt', isToken: false, faceDown: false }), null)
  assert.equal(visualDaCarta(visual, { owner: 1, name: 'Lightning Bolt', isToken: true, faceDown: false }), null)
  assert.equal(visualDaCarta(visual, { owner: 1, name: 'Lightning Bolt', isToken: false, faceDown: true }), null)
  assert.equal(visualDaCarta(visual, { owner: 1, name: null, isToken: false, faceDown: false }), null)
})

test('mesa sem humano, deck do catálogo ou lista que não casa: sem visual', () => {
  assert.equal(visualDoJogador(null, [FOIL]), null)
  assert.equal(visualDoJogador(mesa(BOT, { deckList: LISTA, bot: 'heuristic' }), [FOIL]), null)
  assert.equal(visualDoJogador(mesa({ deck: 'goblins', bot: 'heuristic', human: true }), [FOIL]), null)
  const editada = [{ name: 'Lightning Bolt', count: 3 }]
  assert.equal(visualDoJogador(mesa({ deckList: editada, bot: 'heuristic', human: true }), [FOIL]), null)
})

test('baralho sem nenhuma escolha não monta mapa à toa', () => {
  const simples: Baralho = { ...FOIL, principal: [entrada('Mountain', 20)] }
  const lista = [{ name: 'Mountain', count: 20 }]
  assert.equal(visualDoJogador(mesa({ deckList: lista, bot: 'heuristic', human: true }), [simples]), null)
})

test('o comandante também leva o acabamento', () => {
  const edh: Baralho = {
    ...FOIL,
    principal: [entrada('Mountain', 99)],
    comandante: entrada('Krenko, Mob Boss', 1, { acabamento: 'etched' }),
  }
  const lista = [{ name: 'Mountain', count: 99 }]
  const visual = visualDoJogador(mesa({ deckList: lista, bot: 'heuristic', human: true }), [edh])
  assert.equal(
    visualDaCarta(visual, { owner: 0, name: 'Krenko, Mob Boss', isToken: false, faceDown: false })?.acabamento,
    'etched',
  )
})
