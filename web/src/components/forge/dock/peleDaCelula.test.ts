import assert from 'node:assert/strict'
import { test } from 'node:test'

import { CABECA_H, DOCK, MESA } from '../skin.ts'
import { areaDoCorpo } from './peleDaCelula.ts'

test('a cabeça é a aba do Forge mais o respiro de cima e de baixo', () => {
  assert.equal(CABECA_H, DOCK.HEAD_H + 2 * MESA.CABECA_RESPIRO)
})

test('o corpo desconta a fresta dos dois lados e a cabeça só uma vez', () => {
  const corpo = areaDoCorpo(260, 196)
  assert.equal(corpo.w, 260 - 2 * MESA.FRESTA)
  assert.equal(corpo.h, 196 - 2 * MESA.FRESTA - CABECA_H)
})

test('célula menor que a moldura vira corpo vazio, nunca negativo', () => {
  assert.deepEqual(areaDoCorpo(4, 10), { w: 0, h: 0 })
})
