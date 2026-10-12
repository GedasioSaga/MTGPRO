import assert from 'node:assert/strict'
import { test } from 'node:test'

import type { CardSummary } from '../../net/api'
import { filtrarBasicos } from './terrenosBasicos.ts'

function carta(name: string, typeLine: string): CardSummary {
  return {
    oracleId: null,
    name,
    manaCost: '',
    manaValue: 0,
    colors: [],
    typeLine,
    power: null,
    toughness: null,
    rarity: 'common',
    setCode: 'CORE',
    oracleText: '',
    playable: true,
    unsupportedReason: null,
    imageArtCrop: null,
    imageNormal: null,
  }
}

/** O que `GET /api/cards?tl=Basic Land` devolve hoje, em ordem alfabética. */
const DO_SERVIDOR: readonly CardSummary[] = [
  carta("Barry's Land", 'Basic Land — Cloud'),
  carta('Forest', 'Basic Land — Forest'),
  carta('Island', 'Basic Land — Island'),
  carta('Mountain', 'Basic Land — Mountain'),
  carta('Plains', 'Basic Land — Plains'),
  carta('Swamp', 'Basic Land — Swamp'),
  carta('Wastes', 'Basic Land'),
]

test('sobram os cinco básicos, em ordem WUBRG', () => {
  const nomes = filtrarBasicos(DO_SERVIDOR, { cores: [], linha: '' }).map((c) => c.name)
  assert.deepEqual(nomes, ['Plains', 'Island', 'Swamp', 'Mountain', 'Forest'])
})

test('cor marcada escolhe o básico pelo mana que ele gera', () => {
  const nomes = filtrarBasicos(DO_SERVIDOR, { cores: ['R', 'U'], linha: '' }).map((c) => c.name)
  assert.deepEqual(nomes, ['Island', 'Mountain'])
})

test('linha de tipo digitada recorta sem diferenciar caixa', () => {
  const nomes = filtrarBasicos(DO_SERVIDOR, { cores: [], linha: 'swamp' }).map((c) => c.name)
  assert.deepEqual(nomes, ['Swamp'])
})

test('básico que o servidor não mandou não é inventado', () => {
  const nomes = filtrarBasicos(DO_SERVIDOR.slice(0, 3), { cores: [], linha: '' }).map((c) => c.name)
  assert.deepEqual(nomes, ['Island', 'Forest'])
})
