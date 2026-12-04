import assert from 'node:assert/strict'
import { test } from 'node:test'

import { assentoLocalDaMesa } from './assentoLocal.ts'
import type { SeatFrame } from '../../types/protocol'

// Como o lobby manda: `human` só vai no fio quando é verdade (`MatchSetup.tsx`).
const bot: SeatFrame = { deck: 'mono-verde', bot: 'medio' }
const voce: SeatFrame = { ...bot, human: true }

const AO_VIVO = false
const NA_DEMO = true

test('commander de 4 com voce no Jogador 3: a mesa e vista do assento 2', () => {
  assert.equal(assentoLocalDaMesa({ seats: [bot, bot, voce, bot] }, AO_VIVO), 2)
})

test('voce no ultimo assento de um duelo', () => {
  assert.equal(assentoLocalDaMesa({ seats: [bot, voce] }, AO_VIVO), 1)
})

test('voce no primeiro assento continua sendo o 0', () => {
  assert.equal(assentoLocalDaMesa({ seats: [voce, bot, bot] }, AO_VIVO), 0)
})

test('mesa so de bots, com e sem o campo human: assiste do assento 0', () => {
  assert.equal(assentoLocalDaMesa({ seats: [bot, bot, bot, bot] }, AO_VIVO), 0)
  assert.equal(assentoLocalDaMesa({ seats: [{ ...bot, human: false }, { ...bot, human: false }] }, AO_VIVO), 0)
})

test('sem mesa pedida ou mesa vazia: assento 0', () => {
  assert.equal(assentoLocalDaMesa(null, AO_VIVO), 0)
  assert.equal(assentoLocalDaMesa({ seats: [] }, AO_VIVO), 0)
})

// A demo entra depois de `start(setup)`, com o servidor fora do ar, e o setup
// continua na store. Ela é um duelo gravado: o Jogador 3 do lobby não existe nela.
test('demo com voce no Jogador 3 de uma mesa de 4: assento 0, nao o 2', () => {
  assert.equal(assentoLocalDaMesa({ seats: [bot, bot, voce, bot] }, NA_DEMO), 0)
})

test('demo com voce no assento 1 de um duelo: nao mostra a mao do bot como sua', () => {
  assert.equal(assentoLocalDaMesa({ seats: [bot, voce] }, NA_DEMO), 0)
})
