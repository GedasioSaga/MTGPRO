import assert from 'node:assert/strict'
import { test } from 'node:test'

import { docTitle } from './layout.ts'

const nomes: Record<number, string> = { 0: 'Goblin Onslaught', 1: 'Azorius Control' }
const ctx = { playerName: (s: number): string => nomes[s] ?? `Assento ${s}`, localSeat: 0 }

test('aba de campo é o nome do assento, sem "Field"', () => {
  assert.equal(docTitle('FIELD_1', ctx), 'Azorius Control')
  assert.equal(docTitle('FIELD_0', ctx), 'Goblin Onslaught')
})

test('campo com novidades não vistas conta as novas, com singular certo', () => {
  assert.equal(docTitle('FIELD_1', { ...ctx, unseen: () => 3 }), 'Azorius Control (3 novas)')
  assert.equal(docTitle('FIELD_1', { ...ctx, unseen: () => 1 }), 'Azorius Control (1 nova)')
  assert.equal(docTitle('FIELD_1', { ...ctx, unseen: () => 0 }), 'Azorius Control')
})

test('a mão do assento local é "Sua mão"; a de outro assento leva o nome', () => {
  assert.equal(docTitle('HAND_0', ctx), 'Sua mão')
  assert.equal(docTitle('HAND_1', ctx), 'Mão de Azorius Control')
})

test('sem assento local informado, a mão cai no nome', () => {
  assert.equal(docTitle('HAND_0', { playerName: ctx.playerName }), 'Mão de Goblin Onslaught')
})

test('pilha e combate mostram a contagem', () => {
  assert.equal(docTitle('REPORT_STACK', { ...ctx, stackCount: 0 }), 'Pilha 0')
  assert.equal(docTitle('REPORT_COMBAT', { ...ctx, combatCount: 3 }), 'Combate 3')
})

test('painéis fixos em português, com os nomes do Forge onde o desenho os mantém', () => {
  assert.equal(docTitle('CARD_PICTURE', ctx), 'Carta em foco')
  assert.equal(docTitle('CARD_DETAIL', ctx), 'Detalhe da carta')
  assert.equal(docTitle('REPORT_DEPENDENCIES', ctx), 'Dependências')
  assert.equal(docTitle('REPORT_LOG', ctx), 'Log')
  assert.equal(docTitle('BUTTON_DOCK', ctx), 'Dock')
  assert.equal(docTitle('REPORT_MESSAGE', ctx), 'Prompt')
  assert.equal(docTitle('DEV_MODE', ctx), 'Dev Mode')
})
