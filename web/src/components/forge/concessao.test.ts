import assert from 'node:assert/strict'
import { test } from 'node:test'

import { concessaoDeixaAMesaSeguindo, oponentesQueSeguem } from './concessao.ts'

const vivo = (id: number) => ({ id, hasLost: false })
const fora = (id: number) => ({ id, hasLost: true })

test('mesa de 4 com tres bots vivos: a partida segue sem voce', () => {
  assert.equal(oponentesQueSeguem([vivo(0), vivo(1), vivo(2), vivo(3)], 0), 3)
  assert.equal(concessaoDeixaAMesaSeguindo([vivo(0), vivo(1), vivo(2), vivo(3)], 0), true)
})

test('mesa de 3: dois bots seguem', () => {
  assert.equal(concessaoDeixaAMesaSeguindo([vivo(0), vivo(1), vivo(2)], 0), true)
})

test('duelo: conceder acaba a partida', () => {
  assert.equal(concessaoDeixaAMesaSeguindo([vivo(0), vivo(1)], 0), false)
})

test('mesa de 4 ja reduzida a um oponente: conceder acaba a partida', () => {
  assert.equal(concessaoDeixaAMesaSeguindo([vivo(0), fora(1), vivo(2), fora(3)], 0), false)
  assert.equal(oponentesQueSeguem([vivo(0), fora(1), vivo(2), fora(3)], 0), 1)
})

test('borda: o proprio assento nao conta mesmo se ja perdeu; lista vazia', () => {
  assert.equal(oponentesQueSeguem([fora(0), vivo(1), vivo(2)], 0), 2)
  assert.equal(oponentesQueSeguem([], 0), 0)
  assert.equal(concessaoDeixaAMesaSeguindo([], 0), false)
})
