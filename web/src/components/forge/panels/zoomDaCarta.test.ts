import assert from 'node:assert/strict'
import { test } from 'node:test'

import { ZOOM_MAXIMO, ZOOM_MINIMO, zoomAposRoda, zoomMaximo } from './zoomDaCarta.ts'

test('o teto do zoom leva a carta exatamente até a largura nativa (488)', () => {
  assert.equal(zoomMaximo(244), 2)
  // 244 px x 2 = 488 px: nativo, nunca acima.
  assert.ok(244 * zoomMaximo(244) <= 488)
})

test('carta pequena não passa do teto antigo de 2,5x', () => {
  assert.equal(zoomMaximo(100), ZOOM_MAXIMO)
})

test('carta já no tamanho nativo não amplia', () => {
  assert.equal(zoomMaximo(488), 1)
})

test('largura desconhecida não amplia', () => {
  assert.equal(zoomMaximo(0), 1)
  assert.equal(zoomMaximo(Number.NaN), 1)
})

test('rodar para cima amplia até o teto nativo e para ali', () => {
  // deltaY negativo = roda para cima = ampliar.
  let zoom = 1
  for (let i = 0; i < 50; i++) zoom = zoomAposRoda(zoom, -100, 300)
  assert.ok(Math.abs(zoom - 488 / 300) < 1e-9)
})

test('rodar para baixo reduz até o mínimo e para ali', () => {
  let zoom = 1
  for (let i = 0; i < 50; i++) zoom = zoomAposRoda(zoom, 100, 300)
  assert.equal(zoom, ZOOM_MINIMO)
})
