import assert from 'node:assert/strict'
import { test } from 'node:test'

import { formatarAproveitamento, formatarMedia } from './rotulos.ts'
import {
  formatarNumeroContado,
  larguraDaBarra,
  lerDuracaoMs,
  mapaDeCores,
  tomDoAproveitamento,
} from './perfilVisual.ts'

test('barra ciano a partir de 50%, vermelha abaixo e vazia sem jogo decidido', () => {
  assert.equal(tomDoAproveitamento(0.5), 'alto')
  assert.equal(tomDoAproveitamento(0.71), 'alto')
  assert.equal(tomDoAproveitamento(0.4999), 'baixo')
  assert.equal(tomDoAproveitamento(0), 'baixo')
  assert.equal(tomDoAproveitamento(null), 'vazio')
  assert.equal(tomDoAproveitamento(Number.NaN), 'vazio')
})

test('largura da barra fica entre 0 e 100', () => {
  assert.equal(larguraDaBarra(0.714), 71)
  assert.equal(larguraDaBarra(null), 0)
  assert.equal(larguraDaBarra(1.5), 100)
  assert.equal(larguraDaBarra(-0.2), 0)
})

test('mapaDeCores guarda só baralho com identidade conhecida', () => {
  const mapa = mapaDeCores([
    { id: 'goblin', name: 'Goblin', colorIdentity: ['R'] },
    { id: 'gruul', name: 'Gruul', colorIdentity: ['R', 'G'] },
    { id: 'sem', name: 'Sem cor declarada' },
    { id: 'vazio', name: 'Lista vazia', colorIdentity: [] },
  ])
  assert.deepEqual([...mapa.keys()], ['goblin', 'gruul'])
  assert.deepEqual(mapa.get('gruul'), ['R', 'G'])
})

test('o último quadro da contagem é igual ao texto estático da tela', () => {
  assert.equal(formatarNumeroContado(9.4333, 1), formatarMedia(9.4333))
  assert.equal(formatarNumeroContado(71, 0, '%'), formatarAproveitamento(0.714))
  assert.equal(formatarNumeroContado(24, 0), '24')
})

test('a contagem nunca mostra negativo, NaN ou -0', () => {
  assert.equal(formatarNumeroContado(-3, 0), '0')
  assert.equal(formatarNumeroContado(Number.NaN, 1), '0,0')
  assert.equal(formatarNumeroContado(-0.04, 1), '0,0')
  assert.equal(formatarNumeroContado(0.4, 0), '0')
})

test('lerDuracaoMs entende ms e s e cai no padrão com lixo', () => {
  assert.equal(lerDuracaoMs('560ms', 1), 560)
  assert.equal(lerDuracaoMs(' 812ms ', 1), 812)
  assert.equal(lerDuracaoMs('0.56s', 1), 560)
  assert.equal(lerDuracaoMs('', 560), 560)
  assert.equal(lerDuracaoMs('calc(1s)', 560), 560)
  assert.equal(lerDuracaoMs('-20ms', 560), 560)
})
