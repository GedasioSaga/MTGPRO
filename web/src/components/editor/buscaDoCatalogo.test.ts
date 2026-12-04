import assert from 'node:assert/strict'
import { test } from 'node:test'

import { buscaDoCatalogo } from './buscaDoCatalogo.ts'
import type { FiltrosDoCatalogo } from './buscaDoCatalogo.ts'
import { LIMITE_DOS_BASICOS, LINHA_DOS_BASICOS } from './terrenosBasicos.ts'

/** Os filtros com que o catálogo abre: nada marcado, nada digitado. */
function filtros(parcial: Partial<FiltrosDoCatalogo> = {}): FiltrosDoCatalogo {
  return {
    texto: '',
    cores: [],
    tipos: [],
    soBasicos: false,
    custo: null,
    colecao: '',
    modoCor: 'intersects',
    oraculo: '',
    subtipo: '',
    raridade: null,
    ...parcial,
  }
}

// Pedido de 04/12/2026: o Forge joga todas as cartas, então o catálogo abre com
// as ~34 mil e a busca não recorta mais por `playable`. Um `playable: false`
// mandaria `?playable=false` e esconderia todas as cartas com regras.
test('o catalogo abre pedindo todas as cartas, sem recorte por playable', () => {
  const busca = buscaDoCatalogo(filtros(), 30, 0)
  assert.equal(Object.hasOwn(busca, 'playable'), false)
  assert.equal(busca.limit, 30)
  assert.equal(busca.offset, 0)
  assert.equal(busca.manaValue, undefined)
  assert.equal(busca.rarity, undefined)
})

test('busca com filtros leva os filtros e continua sem playable', () => {
  const busca = buscaDoCatalogo(
    filtros({ texto: 'dragon', cores: ['R'], tipos: ['creature'], custo: 5, raridade: 'mythic' }),
    30,
    60,
  )
  assert.equal(Object.hasOwn(busca, 'playable'), false)
  assert.equal(busca.text, 'dragon')
  assert.deepEqual(busca.colors, ['R'])
  assert.deepEqual(busca.types, ['creature'])
  assert.equal(busca.manaValue, 5)
  assert.equal(busca.rarity, 'mythic')
  assert.equal(busca.offset, 60)
})

test('o atalho de basicos troca a busca pela dos cinco e tambem nao manda playable', () => {
  const busca = buscaDoCatalogo(filtros({ soBasicos: true, cores: ['G'], tipos: ['land'] }), 30, 90)
  assert.equal(Object.hasOwn(busca, 'playable'), false)
  assert.deepEqual(busca.colors, [])
  assert.deepEqual(busca.types, [])
  assert.equal(busca.colorMode, 'intersects')
  assert.equal(busca.typeText, LINHA_DOS_BASICOS)
  assert.equal(busca.limit, LIMITE_DOS_BASICOS)
  assert.equal(busca.offset, 0)
})
