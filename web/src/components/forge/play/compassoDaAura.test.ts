import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { test } from 'node:test'

import { NOME_DA_AURA, alinharAoCompasso } from './compassoDaAura.ts'

test('a aura que começa agora passa a contar do zero do documento: mesma fase de todas', () => {
  const aura = { animationName: NOME_DA_AURA, startTime: 18_734.5 }
  alinharAoCompasso([aura])
  assert.equal(aura.startTime, 0)
})

test('outra animação da mesma carta (foil, transição) não é tocada', () => {
  const foil = { animationName: 'foilBrilho', startTime: 512 }
  const transicao = { startTime: 300 }
  const aura = { animationName: NOME_DA_AURA, startTime: 900 }
  alinharAoCompasso([foil, transicao, aura])
  assert.equal(foil.startTime, 512)
  assert.equal(transicao.startTime, 300)
  assert.equal(aura.startTime, 0)
})

test('o nome da aura é o da keyframe das duas folhas que desenham a carta jogável', () => {
  for (const folha of ['./play.css', '../hand/hand.css']) {
    const css = readFileSync(new URL(folha, import.meta.url), 'utf8')
    assert.ok(css.includes(`@keyframes ${NOME_DA_AURA} `), `${folha} sem a keyframe ${NOME_DA_AURA}`)
    assert.ok(css.includes(`animation: ${NOME_DA_AURA} `), `${folha} não usa a keyframe ${NOME_DA_AURA}`)
  }
})
