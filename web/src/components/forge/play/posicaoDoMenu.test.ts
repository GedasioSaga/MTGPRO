import assert from 'node:assert/strict'
import { test } from 'node:test'

import { posicaoDoMenu } from './posicaoDoMenu.ts'

// Achado JOGANDO em 11/10/2026: o menu de desempate do Raging Goblin abria
// embaixo da carta e a pilha de Mountains logo abaixo era desenhada POR CIMA
// dele. O menu morava dentro da vaga da carta, preso no z-index dela e no
// overflow do campo. Agora ele vai para a janela, e esta conta diz onde.

const JANELA = { w: 1000, h: 800 }
const MENU = { w: 120, h: 60 }

test('abre embaixo da carta, centrado nela', () => {
  const carta = { left: 100, right: 200, top: 100, bottom: 240 }
  assert.deepEqual(posicaoDoMenu(carta, MENU, JANELA), { left: 90, top: 244 })
})

test('sem espaco embaixo, abre em cima', () => {
  const carta = { left: 100, right: 200, top: 600, bottom: 780 }
  assert.deepEqual(posicaoDoMenu(carta, MENU, JANELA), { left: 90, top: 536 })
})

test('nao passa da borda direita da janela', () => {
  const carta = { left: 950, right: 1000, top: 100, bottom: 240 }
  assert.equal(posicaoDoMenu(carta, MENU, JANELA).left, 872)
})

test('nao passa da borda esquerda da janela', () => {
  const carta = { left: 0, right: 40, top: 100, bottom: 240 }
  assert.equal(posicaoDoMenu(carta, MENU, JANELA).left, 8)
})

test('menu mais largo que a janela encosta na margem esquerda', () => {
  const carta = { left: 100, right: 200, top: 100, bottom: 240 }
  assert.equal(posicaoDoMenu(carta, { w: 1200, h: 60 }, JANELA).left, 8)
})
