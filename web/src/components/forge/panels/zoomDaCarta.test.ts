import assert from 'node:assert/strict'
import { test } from 'node:test'

import {
  ZOOM_MAXIMO,
  ZOOM_MINIMO,
  zoomAposRedimensionar,
  zoomAposRoda,
  zoomMaximo,
} from './zoomDaCarta.ts'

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

test('alargar o palco com a carta ampliada devolve o zoom ao teto nativo', () => {
  // Ampliada até o nativo num palco de 244 px; o painel alarga para 400.
  const zoom = zoomAposRedimensionar(zoomMaximo(244), 400)
  assert.ok(Math.abs(zoom - 488 / 400) < 1e-9)
  assert.ok(400 * zoom <= 488 + 1e-9)
})

test('palco que encolhe não amplia a carta sozinho', () => {
  assert.equal(zoomAposRedimensionar(1.2, 200), 1.2)
  assert.equal(zoomAposRedimensionar(ZOOM_MINIMO, 488), ZOOM_MINIMO)
})

test('palco sem largura (escondido) mantém o zoom', () => {
  assert.equal(zoomAposRedimensionar(1.5, 0), 1.5)
  assert.equal(zoomAposRedimensionar(1.5, Number.NaN), 1.5)
})
