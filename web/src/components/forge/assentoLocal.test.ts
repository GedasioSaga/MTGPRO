import assert from 'node:assert/strict'
import { test } from 'node:test'

import { assentoLocalDaMesa } from './assentoLocal.ts'
import type { SeatFrame } from '../../types/protocol'

// Como o lobby manda: `human` só vai no fio quando é verdade (`MatchSetup.tsx`).
const bot: SeatFrame = { deck: 'mono-verde', bot: 'medio' }
const voce: SeatFrame = { ...bot, human: true }

test('commander de 4 com voce no Jogador 3: a mesa e vista do assento 2', () => {
  assert.equal(assentoLocalDaMesa({ seats: [bot, bot, voce, bot] }), 2)
})

test('voce no ultimo assento de um duelo', () => {
  assert.equal(assentoLocalDaMesa({ seats: [bot, voce] }), 1)
})

test('voce no primeiro assento continua sendo o 0', () => {
  assert.equal(assentoLocalDaMesa({ seats: [voce, bot, bot] }), 0)
})

test('mesa so de bots, com e sem o campo human: assiste do assento 0', () => {
  assert.equal(assentoLocalDaMesa({ seats: [bot, bot, bot, bot] }), 0)
  assert.equal(assentoLocalDaMesa({ seats: [{ ...bot, human: false }, { ...bot, human: false }] }), 0)
})

test('sem mesa pedida (demo) ou mesa vazia: assento 0', () => {
  assert.equal(assentoLocalDaMesa(null), 0)
  assert.equal(assentoLocalDaMesa({ seats: [] }), 0)
})
