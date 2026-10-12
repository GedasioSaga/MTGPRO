import assert from 'node:assert/strict'
import { test } from 'node:test'

import { CABECA_H, DOCK, MESA } from '../skin.ts'
import { areaDoCorpo, recorteDaAba } from './peleDaCelula.ts'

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

test('o recorte deixa ver exatamente a aba ativa', () => {
  // Fileira de 300 px, aba de 60 px começando em 80: sobram 80 à esquerda e
  // 160 à direita.
  assert.equal(recorteDaAba({ left: 80, width: 60 }, 300), 'inset(0px 160px 0px 80px round 999px)')
})

test('a primeira aba encosta na esquerda sem recorte negativo', () => {
  assert.equal(recorteDaAba({ left: 0, width: 50 }, 200), 'inset(0px 150px 0px 0px round 999px)')
})

test('aba que passa da fileira (medida no meio de um resize) não gera recorte negativo', () => {
  assert.equal(recorteDaAba({ left: 180, width: 50 }, 200), 'inset(0px 0px 0px 180px round 999px)')
})

test('subpixel arredonda para meio pixel', () => {
  assert.equal(recorteDaAba({ left: 10.26, width: 40.1 }, 100), 'inset(0px 49.5px 0px 10.5px round 999px)')
})
