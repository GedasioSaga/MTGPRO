import assert from 'node:assert/strict'
import { test } from 'node:test'

import { DURACAO_MESA_S, EASE_MESA, transformDaMao, transformDaVaga } from './movimentoMesa.ts'

test('vaga de campo: translate e scale, nessa ordem', () => {
  assert.equal(transformDaVaga(12, 40.5, 0.92), 'translate(12px, 40.5px) scale(0.92)')
})

test('vaga de campo em repouso mantém a MESMA forma (o motion interpola por forma)', () => {
  const entrada = transformDaVaga(0, 8, 0.92)
  const repouso = transformDaVaga(0, 0, 1)
  const forma = (s: string): string => s.replace(/-?\d+(\.\d+)?/g, 'N')
  assert.equal(forma(entrada), forma(repouso))
})

test('vaga de mão: translate e rotate em graus', () => {
  assert.equal(transformDaMao(100, 0, 6), 'translate(100px, 0px) rotate(6deg)')
  assert.equal(transformDaMao(-4, -56, 0), 'translate(-4px, -56px) rotate(0deg)')
})

test('o teto da mesa fica abaixo de 200 ms', () => {
  assert.ok(DURACAO_MESA_S <= 0.18)
})

test('a curva é a saída forte da base, sem quique (nenhum ponto de controle passa de 1)', () => {
  assert.deepEqual([...EASE_MESA], [0.23, 1, 0.32, 1])
  assert.ok(EASE_MESA.every((p) => p >= 0 && p <= 1))
})
