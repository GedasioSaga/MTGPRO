import assert from 'node:assert/strict'
import { test } from 'node:test'

import { descricaoDoDano, nivelDoDano, nomeCurtoDoComandante } from './textoDoDanoDeComandante.ts'
import { danoDeComandante, esquecerMesa } from '../matchState.ts'
import type { CardView } from '../../../types/protocol.ts'

function comandante(id: number, nome: string | null, dono: number): CardView {
  return { id, name: nome, owner: dono, controller: dono } as CardView
}

test('nome curto e o que vem antes da virgula; sem nome vira Comandante', () => {
  assert.equal(nomeCurtoDoComandante('Glissa, the Traitor'), 'Glissa')
  assert.equal(nomeCurtoDoComandante('Krenko, Mob Boss'), 'Krenko')
  assert.equal(nomeCurtoDoComandante('Ghalta'), 'Ghalta')
  assert.equal(nomeCurtoDoComandante(null), 'Comandante')
  assert.equal(nomeCurtoDoComandante('   '), 'Comandante')
  assert.equal(nomeCurtoDoComandante(', so virgula'), ', so virgula')
})

test('o selo acende a partir de 15 e fica letal em 21', () => {
  assert.equal(nivelDoDano(1), 'normal')
  assert.equal(nivelDoDano(14), 'normal')
  assert.equal(nivelDoDano(15), 'perigo')
  assert.equal(nivelDoDano(20), 'perigo')
  assert.equal(nivelDoDano(21), 'letal')
  assert.equal(nivelDoDano(40), 'letal')
})

test('a frase diz o comandante, o dono e o X de 21', () => {
  assert.equal(
    descricaoDoDano('Glissa, the Traitor', 'Forge 2', 12),
    'Glissa, the Traitor (de Forge 2): 12 de 21 de dano de comandante',
  )
  assert.equal(descricaoDoDano(null, null, 3), 'Comandante: 3 de 21 de dano de comandante')
})

test('so o que passou de zero, do maior para o menor, com nome e dono do view', () => {
  esquecerMesa()
  const byId = { 7: comandante(7, 'Glissa, the Traitor', 1), 9: comandante(9, 'Emmara, Soul of the Accord', 2) }
  const danos = danoDeComandante(
    [
      [7, 4],
      [9, 16],
      [11, 0],
    ],
    byId,
  )
  assert.deepEqual(danos, [
    { fonte: 9, nome: 'Emmara, Soul of the Accord', dono: 2, dano: 16 },
    { fonte: 7, nome: 'Glissa, the Traitor', dono: 1, dano: 4 },
  ])
})

test('o nome visto uma vez sobrevive ao comandante sumir do view (mao do oponente)', () => {
  esquecerMesa()
  danoDeComandante([[7, 2]], { 7: comandante(7, 'Glissa, the Traitor', 1) })
  const escondido = danoDeComandante([[7, 5]], { 7: comandante(7, null, 1) })
  assert.deepEqual(escondido, [{ fonte: 7, nome: 'Glissa, the Traitor', dono: 1, dano: 5 }])
  esquecerMesa()
  assert.deepEqual(danoDeComandante([[7, 5]], {}), [{ fonte: 7, nome: null, dono: null, dano: 5 }])
})

test('borda: lista ausente ou vazia nao desenha nada', () => {
  assert.deepEqual(danoDeComandante(undefined, {}), [])
  assert.deepEqual(danoDeComandante([], {}), [])
  assert.equal(danoDeComandante([], {}), danoDeComandante(undefined, {}), 'a mesma referencia: o assento nao redesenha')
})
