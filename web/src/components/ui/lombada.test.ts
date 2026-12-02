import assert from 'node:assert/strict'
import { test } from 'node:test'

import { LETRAS_NA_LOMBADA, nomeLongoNaLombada } from './lombada.ts'

test('nomeLongoNaLombada: até 28 letras a lombada usa a letra normal', () => {
  assert.equal(LETRAS_NA_LOMBADA, 28)
  assert.equal(nomeLongoNaLombada('Azula'), false)
  assert.equal(nomeLongoNaLombada('Grand Arbiter Augustin IV'), false)
  // O mais longo que ainda cabe em três colunas, no limite exato.
  assert.equal('Mr. House, President and CEO'.length, 28)
  assert.equal(nomeLongoNaLombada('Mr. House, President and CEO'), false)
})

test('nomeLongoNaLombada: de 29 letras para cima a letra diminui', () => {
  assert.equal(nomeLongoNaLombada('Mr. House, President and CEO!'), true)
  assert.equal(nomeLongoNaLombada('Atraxa, Grand Unifier — Superfriends'), true)
})

test('nomeLongoNaLombada conta letra na tela, não unidade UTF-16 nem espaço da ponta', () => {
  // 27 letras + um emoji (2 unidades UTF-16): 28 na tela, ainda cabe.
  const comEmoji = `${'a'.repeat(27)}🐉`
  assert.equal(comEmoji.length, 29)
  assert.equal(nomeLongoNaLombada(comEmoji), false)
  // Espaços nas pontas não ocupam a lombada.
  assert.equal(nomeLongoNaLombada(`  ${'b'.repeat(28)}  `), false)
  assert.equal(nomeLongoNaLombada(''), false)
})
