import assert from 'node:assert/strict'
import { test } from 'node:test'

import { fracaoDoPrazo, restanteDoPrazo, rotuloDaPilha, rotuloDoAssento, rotuloDoPrazo } from './textoDoPrompt.ts'

test('o prazo conta da chegada: revelada 4 s depois, ja perdeu 4 s', () => {
  assert.equal(restanteDoPrazo(1_000, 600_000, 5_000), 596_000)
  assert.equal(restanteDoPrazo(1_000, 600_000, 1_000), 600_000)
})

test('prazo vencido antes de revelar fica em zero, nunca negativo', () => {
  assert.equal(restanteDoPrazo(1_000, 600_000, 700_000), 0)
})

test('prazo em m:ss com segundos de dois dígitos', () => {
  assert.equal(rotuloDoPrazo(591_000), '9:51')
  assert.equal(rotuloDoPrazo(7_000), '0:07')
  assert.equal(rotuloDoPrazo(60_000), '1:00')
})

test('prazo arredonda para cima: 0,2 s restando ainda é 0:01', () => {
  assert.equal(rotuloDoPrazo(200), '0:01')
  assert.equal(rotuloDoPrazo(59_001), '1:00')
})

test('prazo esgotado ou negativo é 0:00', () => {
  assert.equal(rotuloDoPrazo(0), '0:00')
  assert.equal(rotuloDoPrazo(-500), '0:00')
})

test('fração do prazo fica entre 0 e 1', () => {
  assert.equal(fracaoDoPrazo(30_000, 60_000), 0.5)
  assert.equal(fracaoDoPrazo(90_000, 60_000), 1)
  assert.equal(fracaoDoPrazo(-1, 60_000), 0)
})

test('prazo total zero ou inválido não divide por zero', () => {
  assert.equal(fracaoDoPrazo(1_000, 0), 0)
  assert.equal(fracaoDoPrazo(1_000, Number.NaN), 0)
})

test('o assento local é "você"; os outros, pelo nome', () => {
  assert.equal(rotuloDoAssento(0, 0, 'Goblin Onslaught'), 'você')
  assert.equal(rotuloDoAssento(1, 0, 'Azorius Control'), 'Azorius Control')
})

test('pilha vazia se escreve por extenso', () => {
  assert.equal(rotuloDaPilha(0), 'vazia')
  assert.equal(rotuloDaPilha(3), '3')
})
