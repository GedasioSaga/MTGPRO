import assert from 'node:assert/strict'
import { test } from 'node:test'

import { chaveDaPartida } from './chaveDaPartida.ts'

// Achado da revisão R2 (`ForgeMatch.tsx:349`): "Jogar de novo" mantinha as
// paradas armadas, o Auto-Pass, as macros e o contador de novidades da
// partida anterior. A mesa passa a remontar por partida — e a partida é o
// `setup` que `start` grava, um objeto novo a cada `start`.

test('o mesmo setup da sempre a mesma chave', () => {
  const setup = { seed: 1 }
  assert.equal(chaveDaPartida(setup), chaveDaPartida(setup))
})

test('jogar de novo (setup novo, mesmos baralhos) da chave nova', () => {
  const primeira = { seed: 42, format: 'standard' }
  const segunda = { seed: 42, format: 'standard' }
  assert.notEqual(chaveDaPartida(primeira), chaveDaPartida(segunda))
})

test('sem partida a chave e zero, e nenhuma partida recebe zero', () => {
  assert.equal(chaveDaPartida(null), 0)
  assert.notEqual(chaveDaPartida({}), 0)
})
