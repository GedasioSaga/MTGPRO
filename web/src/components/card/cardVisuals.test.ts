import assert from 'node:assert/strict'
import { test } from 'node:test'
import type { CardView } from '../../types/protocol.ts'
import { direcaoDoPt, ptDisplay } from './cardVisuals.ts'

function criatura(overrides: Partial<CardView>): CardView {
  return {
    id: 1,
    name: 'Goblin Piledriver',
    manaCost: '{1}{R}',
    manaValue: 2,
    typeLine: 'Creature — Goblin Warrior',
    oracleText: null,
    flavorText: null,
    colors: 0,
    power: 1,
    toughness: 2,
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
    ...overrides,
  }
}

// Relato jogando no motor do Forge: "não consegui ver o quanto ela ficou de
// poder a mais". Com a base preenchida pela ponte, a mudança tem que aparecer.
test('ptDisplay com base preenchida marca o que mudou e guarda o impresso', () => {
  const pt = ptDisplay(criatura({ power: 4, toughness: 3, basePower: 1, baseToughness: 2 }))
  assert.ok(pt)
  assert.equal(pt.power, 4)
  assert.equal(pt.toughness, 3)
  assert.equal(pt.printed, '1/2')
  assert.equal(pt.powerChanged, true)
  assert.equal(pt.toughnessChanged, true)
  assert.equal(pt.buffed, true)
  assert.equal(pt.weakened, false)
})

test('ptDisplay com base igual ao atual nao marca mudanca', () => {
  const pt = ptDisplay(criatura({ power: 2, toughness: 2, basePower: 2, baseToughness: 2 }))
  assert.ok(pt)
  assert.equal(pt.printed, null)
  assert.equal(pt.powerChanged, false)
  assert.equal(pt.toughnessChanged, false)
})

test('ptDisplay com base nula nao inventa mudanca (a ponte antiga mandava null)', () => {
  const pt = ptDisplay(criatura({ power: 4, toughness: 4 }))
  assert.ok(pt)
  assert.equal(pt.printed, null)
  assert.equal(pt.powerChanged, false)
})

test('direcaoDoPt olha cada numero separado: +2/-1 sobe num e desce no outro', () => {
  assert.equal(direcaoDoPt(4, 2), 'up')
  assert.equal(direcaoDoPt(1, 2), 'down')
  assert.equal(direcaoDoPt(2, 2), null)
  assert.equal(direcaoDoPt(4, null), null)
  assert.equal(direcaoDoPt(null, 2), null)
})
