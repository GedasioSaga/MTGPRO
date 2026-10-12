import assert from 'node:assert/strict'
import { test } from 'node:test'

import { pausaAposEventoMs, suggestedDurationMs } from '../types/protocol.ts'
import type { MatchEvent } from '../types/protocol.ts'

// Medido em 11/10/2026 numa partida pelo protocolo, respondendo na hora: do
// fim do turno do oponente ate a pergunta do jogador eram 6,1 s, e NADA disso
// era a IA pensando — 1,7 s o servidor dormindo o ritmo e 4,4 s a tela
// tocando os mesmos eventos com uma tabela 2,5x mais lenta que a do motor.

const etapa = (step: 'Upkeep' | 'Draw' | 'PrecombatMain'): MatchEvent => ({ type: 'stepChange', step, label: step })
const desvira = (card: number): MatchEvent => ({ type: 'untapped', card })
const vira = (card: number): MatchEvent => ({ type: 'tapped', card })
const compra: MatchEvent = { type: 'cardDrawn', card: 9, player: 0 }
const turno: MatchEvent = { type: 'turnStart', turn: 3, player: 0 }

test('a tabela da tela bate com a do motor (view.rs::suggested_duration_ms)', () => {
  assert.equal(suggestedDurationMs(turno), 260)
  assert.equal(suggestedDurationMs(etapa('Upkeep')), 90)
  assert.equal(suggestedDurationMs(compra), 150)
  assert.equal(suggestedDurationMs(desvira(1)), 100)
  assert.equal(suggestedDurationMs({ type: 'spellCast', card: 1, player: 0, targets: [] }), 260)
  assert.equal(suggestedDurationMs({ type: 'gameOver', outcome: 'Draw' }), 900)
})

test('etapa vazia nao pausa', () => {
  // Upkeep seguido direto do Draw: nada aconteceu no Upkeep.
  assert.equal(pausaAposEventoMs(etapa('Upkeep'), etapa('Draw')), 0)
  assert.equal(pausaAposEventoMs(etapa('Upkeep'), turno), 0)
})

test('etapa em que algo acontece continua pausando', () => {
  assert.equal(pausaAposEventoMs(etapa('Draw'), compra), 90)
})

test('desvirar em sequencia e um movimento so', () => {
  assert.equal(pausaAposEventoMs(desvira(1), desvira(2)), 0)
  assert.equal(pausaAposEventoMs(desvira(2), etapa('Upkeep')), 100, 'o ultimo da fila fecha o movimento')
})

test('virar terrenos para pagar tambem e um movimento so', () => {
  assert.equal(pausaAposEventoMs(vira(1), vira(2)), 0)
})

test('virar seguido de desvirar NAO se junta', () => {
  assert.equal(pausaAposEventoMs(vira(1), desvira(2)), 100)
})

test('sem proximo evento conhecido, pausa normal', () => {
  assert.equal(pausaAposEventoMs(etapa('Upkeep'), undefined), 90)
  assert.equal(pausaAposEventoMs(desvira(1), undefined), 100)
})
