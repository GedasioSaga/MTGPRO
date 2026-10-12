import assert from 'node:assert/strict'
import { test } from 'node:test'

import { PHASE_TRACK } from './types.ts'

// Achado JOGANDO em 11/10/2026: no Draw do oponente nenhum degrau acendia. A
// trilha estava deslocada uma casa — "UP" era o Untap e "DR" era o Upkeep —
// então o Draw nao tinha degrau, e o jogador via o "DR" brilhar no Upkeep,
// apertava OK, o brilho sumia no Draw e ele achava que o OK nao tinha pegado.

function rotuloDe(passo: string): string | undefined {
  return PHASE_TRACK.find((p) => p.key === passo)?.label
}

test('DR e o passo de compra', () => {
  assert.equal(rotuloDe('Draw'), 'DR')
})

test('UP e a manutencao', () => {
  assert.equal(rotuloDe('Upkeep'), 'UP')
})

test('o Untap nao tem degrau: ninguem recebe prioridade nele', () => {
  // Igual ao PhaseIndicator do Forge, que comeca no Upkeep.
  assert.equal(rotuloDe('Untap'), undefined)
})

test('a trilha tem os doze degraus do Forge, sem repetir passo', () => {
  assert.equal(PHASE_TRACK.length, 12)
  assert.equal(new Set(PHASE_TRACK.map((p) => p.key)).size, 12)
})
