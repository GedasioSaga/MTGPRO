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

test('rejected com seq e motivo passa, e torto e recusado', () => {
  // O braço que já faltou uma vez (defeito 9): sem ele `parseFrame` jogava
  // fora toda recusa do motor, e o ataque inválido não pegava sem explicação.
  assert.equal(isServerFrame({ type: 'rejected', seq: 4, message: 'Ataque ilegal: criatura virada' }), true)
  assert.equal(isServerFrame({ type: 'rejected', seq: 4, message: '' }), true, 'motivo vazio ainda é recusa')
  assert.equal(isServerFrame({ type: 'rejected' }), false)
  assert.equal(isServerFrame({ type: 'rejected', message: 'sem seq' }), false, 'sem seq')
  assert.equal(isServerFrame({ type: 'rejected', seq: '4', message: 'x' }), false, 'seq em texto')
  assert.equal(isServerFrame({ type: 'rejected', seq: 4 }), false, 'sem motivo')
  assert.equal(isServerFrame({ type: 'rejected', seq: 4, message: null }), false, 'motivo nulo')
})

test('notice com assento e mensagem passa, e torto e recusado', () => {
  // Hoje é o aviso de mana perdida (`human.rs::avisar_mana_perdida_em_silencio`).
  // Descartado, o turno anda sozinho e o jogador não sabe por quê.
  assert.equal(isServerFrame({ type: 'notice', player: 0, message: 'Você tinha {G}{G} no pool e perdeu' }), true)
  assert.equal(isServerFrame({ type: 'notice' }), false)
  assert.equal(isServerFrame({ type: 'notice', message: 'sem assento' }), false, 'sem assento')
  assert.equal(isServerFrame({ type: 'notice', player: '0', message: 'x' }), false, 'assento em texto')
  assert.equal(isServerFrame({ type: 'notice', player: 0 }), false, 'sem mensagem')
  // Revelar (EF-CARTAS-FORA-DA-MESA): `cards` é opcional, mas a tela faz `.map` nele.
  assert.equal(isServerFrame({ type: 'notice', player: 0, message: 'revela', cards: [] }), true)
  assert.equal(isServerFrame({ type: 'notice', player: 0, message: 'revela', cards: 'Bolt' }), false, 'cards torto')
  assert.equal(isServerFrame({ type: 'choice', seq: 1, options: [], cards: {} }), false, 'cards torto no choice')
})

test('choice exige seq e a lista de opcoes que o painel percorre', () => {
  const opcao = { index: 0, label: 'Ficar com a mão', objects: [], players: [] }
  assert.equal(
    isServerFrame({ type: 'choice', seq: 1, player: 0, prompt: 'Ficar com esta mão?', options: [opcao], timeoutMs: 600_000 }),
    true,
  )
  // Os campos opcionais do Forge (`kind`, `divide`, `order`, `mana`...) ausentes não pesam.
  assert.equal(isServerFrame({ type: 'choice', seq: 1, options: [] }), true, 'sem campos opcionais')
  assert.equal(isServerFrame({ type: 'choice' }), false)
  assert.equal(isServerFrame({ type: 'choice', seq: 1 }), false, 'sem options: o painel cairia no .map')
  assert.equal(isServerFrame({ type: 'choice', seq: 1, options: 'nenhuma' }), false, 'options que não é lista')
  assert.equal(isServerFrame({ type: 'choice', options: [opcao] }), false, 'sem seq: a resposta não teria como voltar')
})

test('etiqueta desconhecida ou valor que nao e objeto e recusado', () => {
  assert.equal(isServerFrame({ type: 'rejeitado', seq: 4, message: 'x' }), false)
  assert.equal(isServerFrame(null), false)
  assert.equal(isServerFrame('rejected'), false)
})

test('custo hibrido-phyrexiano do servidor tem tipo', () => {
  // `ManaSymbol::HybridPhyrexian(Green, White)` como o serde manda — o
  // custo do Ajani, {2}{G/W/P}{G/W/P} (`crates/mtg-core/src/mana.rs`).
  const ajani: ManaCost = [{ Generic: 2 }, { HybridPhyrexian: ['Green', 'White'] }, { HybridPhyrexian: ['Green', 'White'] }]
  assert.equal(ajani.length, 3)
})
