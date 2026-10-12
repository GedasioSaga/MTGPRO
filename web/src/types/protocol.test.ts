import assert from 'node:assert/strict'
import { test } from 'node:test'

import { isServerFrame } from './protocol.ts'
import type { GameView, ManaCost } from './protocol.ts'

function view(): GameView {
  return {
    turn: 1,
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

test('init valido passa', () => {
  assert.equal(isServerFrame({ type: 'init', view: view(), players: ['Ana', 'Bot'], seed: 7 }), true)
})

test('init sem view, sem jogadores ou com view torta e recusado', () => {
  // Cada um destes derrubaria a mesa no primeiro `.map`/`for...of`.
  assert.equal(isServerFrame({ type: 'init' }), false)
  assert.equal(isServerFrame({ type: 'init', view: view(), seed: 7 }), false)
  assert.equal(isServerFrame({ type: 'init', view: { ...view(), cards: 'x' }, players: [], seed: 7 }), false)
  assert.equal(isServerFrame({ type: 'init', view: { ...view(), players: null }, players: [], seed: 7 }), false)
  assert.equal(isServerFrame({ type: 'init', view: view(), players: ['Ana', 3], seed: 7 }), false)
})

test('events exige a lista de eventos e uma view inteira', () => {
  assert.equal(isServerFrame({ type: 'events', events: [], view: view() }), true)
  assert.equal(
    isServerFrame({ type: 'events', events: [{ type: 'stepChange', step: 'Upkeep', label: 'Manutenção' }], view: view() }),
    true,
  )
  assert.equal(isServerFrame({ type: 'events', view: view() }), false, 'sem events')
  assert.equal(isServerFrame({ type: 'events', events: [], view: { ...view(), logTail: undefined } }), false)
  assert.equal(isServerFrame({ type: 'events', events: [null], view: view() }), false, 'evento nulo')
})

test('done exige desfecho, turnos e duracao', () => {
  assert.equal(isServerFrame({ type: 'done', outcome: { Winner: 1 }, turns: 12, durationMs: 900 }), true)
  assert.equal(isServerFrame({ type: 'done', outcome: 'Draw', turns: 12, durationMs: 900 }), true)
  assert.equal(isServerFrame({ type: 'done' }), false)
  assert.equal(isServerFrame({ type: 'done', outcome: 'Talvez', turns: 12, durationMs: 900 }), false)
  assert.equal(isServerFrame({ type: 'done', outcome: 'Draw', turns: '12', durationMs: 900 }), false)
})

test('custo hibrido-phyrexiano do servidor tem tipo', () => {
  // `ManaSymbol::HybridPhyrexian(Green, White)` como o serde manda — o
  // custo do Ajani, {2}{G/W/P}{G/W/P} (`crates/mtg-core/src/mana.rs`).
  const ajani: ManaCost = [{ Generic: 2 }, { HybridPhyrexian: ['Green', 'White'] }, { HybridPhyrexian: ['Green', 'White'] }]
  assert.equal(ajani.length, 3)
})
