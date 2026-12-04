import assert from 'node:assert/strict'
import { test } from 'node:test'
import { donoAlheio, nomeDoSeloDeDono, nomeNaMesa, partesDoControle, textoDeControle } from './donoDaCarta.ts'

const nomes = new Map([
  [0, 'Fanaticos do Teste'],
  [1, 'Gruul Stampede'],
])
const jogadorN = (id: number): string => `Jogador ${id + 1}`

// Achado E-DONO: criatura roubada com Treachery parecia ser de quem roubou —
// a mesa e o detalhe só falavam do controlador.
test('carta roubada: o detalhe diz quem controla e quem e o dono', () => {
  const roubada = { owner: 0, controller: 1 }
  assert.equal(donoAlheio(roubada), 0)
  assert.equal(textoDeControle(roubada, jogadorN), 'Controlada por Jogador 2 · dono: Jogador 1')
  assert.deepEqual(partesDoControle(roubada, jogadorN), { controle: 'Controlada por Jogador 2', dono: 'dono: Jogador 1' })
})

test('carta roubada na mesa ganha o selo com o nome do dono', () => {
  assert.equal(nomeDoSeloDeDono({ owner: 1, controller: 0 }, nomes), 'Gruul Stampede')
  // Assento que a mesa não conhece ainda: o selo não some, cai no número.
  assert.equal(nomeDoSeloDeDono({ owner: 3, controller: 0 }, nomes), 'Jogador 4')
})

test('carta do proprio dono: sem selo e o detalhe fala so de quem controla', () => {
  const minha = { owner: 1, controller: 1 }
  assert.equal(donoAlheio(minha), null)
  assert.equal(nomeDoSeloDeDono(minha, nomes), undefined)
  assert.equal(textoDeControle(minha, jogadorN), 'Jogador 2')
  assert.deepEqual(partesDoControle(minha, jogadorN), { controle: 'Jogador 2', dono: null })
})

test('fora da mesa (sem nomes), nenhuma carta ganha selo', () => {
  assert.equal(nomeDoSeloDeDono({ owner: 0, controller: 1 }, undefined), undefined)
})

test('nome do assento no texto: voce para o local, numero para o desconhecido', () => {
  const assentos = [
    { id: 0, name: 'Fanaticos do Teste', isLocal: true },
    { id: 1, name: 'Gruul Stampede', isLocal: false },
  ]
  assert.equal(nomeNaMesa(assentos, 0), 'você')
  assert.equal(nomeNaMesa(assentos, 1), 'Gruul Stampede')
  assert.equal(nomeNaMesa(assentos, 2), 'Jogador 3')
})
