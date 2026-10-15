import assert from 'node:assert/strict'
import { test } from 'node:test'

import {
  ajustar,
  divisaoPadrao,
  motivoParaNaoSomar,
  paraResposta,
  problemaDaDivisao,
  restante,
  todosLetais,
} from './divisaoDeDano.ts'
import type { ValoresDaDivisao } from './divisaoDeDano.ts'
import type { DivisaoDeDanoDeCombate } from '../../../types/protocol.ts'

/** A fixture do contrato (`quadro-ask-dividir-dano.json`): Craw Wurm 7 com atropelar em dois bloqueadores. */
function wurm(extra: Partial<DivisaoDeDanoDeCombate> = {}): DivisaoDeDanoDeCombate {
  return {
    attacker: 220,
    attackerName: 'Craw Wurm',
    damage: 7,
    blockers: [
      { id: 221, name: 'Grizzly Bears', lethal: 2 },
      { id: 222, name: 'Hill Giant', lethal: 3 },
    ],
    defender: { Player: 1 },
    trample: true,
    deathtouch: false,
    anyOrder: true,
    lethalBeforeDefender: true,
    defaultAssignment: [
      [221, 2],
      [222, 3],
    ],
    defaultToDefender: 2,
    ...extra,
  }
}

function valores(a: number, b: number, defensor = 0): ValoresDaDivisao {
  return {
    porBloqueador: new Map([
      [221, a],
      [222, b],
    ]),
    aoDefensor: defensor,
  }
}

test('a divisao padrao fecha o total e passa pela regra', () => {
  const d = wurm()
  const v = divisaoPadrao(d)
  assert.equal(restante(d, v), 0)
  assert.equal(problemaDaDivisao(d, v), null)
  assert.deepEqual(paraResposta(d, v), [
    [221, 2],
    [222, 3],
  ])
  assert.equal(v.aoDefensor, 2)
})

test('sem defensor na divisao o padrao nao manda nada ao jogador mesmo se a ponte disser', () => {
  const d = wurm({ defender: null, trample: false, defaultToDefender: 2 })
  assert.equal(divisaoPadrao(d).aoDefensor, 0)
})

test('mais no defensor so com todo bloqueador letal', () => {
  const d = wurm()
  const v = valores(1, 3, 0) // 3 restam; o urso nao tem o letal
  assert.equal(todosLetais(d, v), false)
  assert.match(motivoParaNaoSomar(d, v, 'defensor') ?? '', /letal/)
  assert.equal(ajustar(d, v, 'defensor', 1), v, 'o + recusado devolve o mesmo valor')
  const comLetal = ajustar(d, v, 221, 1)
  assert.equal(motivoParaNaoSomar(d, comLetal, 'defensor'), null)
  assert.equal(ajustar(d, comLetal, 'defensor', 1).aoDefensor, 1)
})

test('tirar o letal de um bloqueador zera o que tinha ido ao defensor', () => {
  const d = wurm()
  const v = ajustar(d, valores(2, 3, 2), 221, -1)
  assert.equal(v.porBloqueador.get(221), 1)
  assert.equal(v.aoDefensor, 0)
  assert.equal(restante(d, v), 3)
})

test('o + para quando o total fecha e o - para no zero', () => {
  const d = wurm({ defender: null, trample: false, defaultToDefender: 0 })
  const cheio = valores(4, 3)
  assert.match(motivoParaNaoSomar(d, cheio, 221) ?? '', /já foi dividido/)
  assert.equal(ajustar(d, cheio, 222, 1), cheio)
  const zero = valores(0, 7)
  assert.equal(ajustar(d, zero, 221, -1), zero, 'nada abaixo de zero')
  assert.equal(problemaDaDivisao(d, zero), null, 'em qualquer ordem: tudo no segundo vale')
})

test('ordem antiga: o segundo so recebe depois do letal no primeiro', () => {
  const d = wurm({ anyOrder: false, defender: null, trample: false, defaultToDefender: 0 })
  const v = valores(1, 0)
  assert.match(motivoParaNaoSomar(d, v, 222) ?? '', /Em ordem: Grizzly Bears/)
  assert.equal(motivoParaNaoSomar(d, v, 221), null)
  assert.equal(
    problemaDaDivisao(d, valores(1, 6)),
    'em ordem: Grizzly Bears precisa de dano letal (2) antes de Hill Giant receber dano',
  )
})

test('as mensagens sao as da ponte', () => {
  const d = wurm()
  assert.equal(problemaDaDivisao(d, valores(2, 3, 1)), 'a divisão soma 6, e o dano a dividir é 7')
  assert.equal(problemaDaDivisao(d, valores(1, 3, 3)), 'antes do jogador, Grizzly Bears precisa de dano letal (2)')
  const semAtropelar = wurm({ defender: null, trample: false })
  assert.equal(problemaDaDivisao(semAtropelar, valores(2, 3, 2)), 'sem atropelar, o dano não pode ir ao jogador defensor')
})

test('borda: criatura de dano zero e lista vazia de bloqueadores', () => {
  const d = wurm({ damage: 0, blockers: [], defaultAssignment: [], defaultToDefender: 0 })
  const v = divisaoPadrao(d)
  assert.equal(restante(d, v), 0)
  assert.equal(problemaDaDivisao(d, v), null)
  assert.deepEqual(paraResposta(d, v), [])
  assert.match(motivoParaNaoSomar(d, v, 'defensor') ?? '', /já foi dividido/)
})
