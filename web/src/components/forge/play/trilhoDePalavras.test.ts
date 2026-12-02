import assert from 'node:assert/strict'
import { test } from 'node:test'

import { keywordBadges } from '../../card/palavrasChave.ts'
import { CARD } from '../skin.ts'
import {
  alturaDoTrilho,
  alturaLivreDeitada,
  alturaLivreEmPe,
  capacidadeDoTrilho,
  desenhaPalavrasChave,
  dividirTrilho,
  ladoDoIcone,
  topoEmPe,
} from './trilhoDePalavras.ts'

test('em toda largura que a mesa usa, a coluna cheia não vaza da carta, em pé nem deitada', () => {
  for (let largura = CARD.WIDTH_MIN; largura <= CARD.WIDTH_MAX; largura += 1) {
    const capacidade = capacidadeDoTrilho(largura)
    assert.ok(capacidade >= 1, `largura ${largura}`)
    const altura = alturaDoTrilho(capacidade, largura)
    assert.ok(altura <= alturaLivreEmPe(largura), `em pé, largura ${largura}: ${altura}`)
    assert.ok(altura <= alturaLivreDeitada(largura), `deitada, largura ${largura}: ${altura}`)
  }
})

test('na mesa de 4 (carta de ~60 px) cabem 4 ícones de 12 px', () => {
  assert.equal(ladoDoIcone(60), 12)
  assert.equal(capacidadeDoTrilho(60), 4)
  assert.equal(ladoDoIcone(CARD.WIDTH_MIN), 12)
  assert.equal(ladoDoIcone(CARD.WIDTH_MAX), 22)
  // Carta grande: a Akroma inteira (seis ícones) cabe sem "+N".
  assert.ok(capacidadeDoTrilho(150) >= 6)
})

test('a coluna começa abaixo do nome e nunca embaixo do ícone da marca de combate', () => {
  for (let largura = CARD.WIDTH_MIN; largura <= CARD.WIDTH_MAX; largura += 1) {
    const fundoDaMarca = 0.65 * Math.max(18, largura * 0.24)
    // O que a marca cobre da coluna cabe no respiro de 2 px.
    assert.ok(topoEmPe(largura) + 2 >= fundoDaMarca - 0.001, `largura ${largura}`)
    assert.ok(topoEmPe(largura) >= largura * 1.4 * 0.115 - 0.001, `largura ${largura}`)
  }
})

test('cabe tudo: tudo aparece; não cabe: o "+N" ocupa a última posição', () => {
  const tres = keywordBadges(['Flying', 'Deathtouch', 'Lifelink'])
  assert.deepEqual(dividirTrilho(tres, 4), { visiveis: tres, ocultos: [] })
  assert.deepEqual(dividirTrilho(tres, 3).ocultos, [])

  const akroma = keywordBadges([
    'Flying', 'First Strike', 'Vigilance', 'Trample', 'Haste', 'Protection from black', 'Protection from red',
  ])
  assert.equal(akroma.length, 6)
  const cortada = dividirTrilho(akroma, 4)
  assert.deepEqual(cortada.visiveis.map((b) => b.icon), ['flying', 'trample', 'firstStrike'])
  assert.deepEqual(cortada.ocultos.map((b) => b.icon), ['protection', 'vigilance', 'haste'])
  // Total desenhado = capacidade: três ícones e o "+3".
  assert.equal(cortada.visiveis.length + 1, 4)

  const minima = dividirTrilho(tres, 1)
  assert.equal(minima.visiveis.length, 0)
  assert.equal(minima.ocultos.length, 3)
})

test('só a carta da frente desenha: pilha, escondida e anexo não', () => {
  assert.equal(desenhaPalavrasChave({ stackIndex: 0, hidden: false, hospedeiro: null }), true)
  assert.equal(desenhaPalavrasChave({ stackIndex: 1, hidden: false, hospedeiro: null }), false)
  assert.equal(desenhaPalavrasChave({ stackIndex: 0, hidden: true, hospedeiro: null }), false)
  const hospedeiro = { id: 1 } as unknown as NonNullable<Parameters<typeof desenhaPalavrasChave>[0]['hospedeiro']>
  assert.equal(desenhaPalavrasChave({ stackIndex: 0, hidden: false, hospedeiro }), false)
})
