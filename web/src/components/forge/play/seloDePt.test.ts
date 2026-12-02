import assert from 'node:assert/strict'
import { test } from 'node:test'
import { LARGURA_MINIMA_DO_IMPRESSO, fonteDoSelo, impressoCabeNoSelo } from './seloDePt.ts'

// Relato jogando: Orc Army 0/0 com seis +1/+1 virava "6/" cortado numa carta
// de ~60px. Em carta pequena o selo mostra só o atual.
test('carta pequena: selo compacto, sem o impresso', () => {
  assert.equal(impressoCabeNoSelo('6/6', '0/0', 60), false)
  assert.equal(impressoCabeNoSelo('6/6', '0/0', LARGURA_MINIMA_DO_IMPRESSO - 1), false)
})

test('carta grande: o impresso cabe ao lado do atual', () => {
  assert.equal(impressoCabeNoSelo('4/3', '1/2', 150), true)
  // Fora do campo (mão, painéis) a largura não vem: a carta é grande.
  assert.equal(impressoCabeNoSelo('4/3', '1/2'), true)
})

test('o que nao cabe cai para o compacto mesmo acima do limite de largura', () => {
  assert.equal(impressoCabeNoSelo('13/13', '10/10', LARGURA_MINIMA_DO_IMPRESSO), true)
  assert.equal(impressoCabeNoSelo('113/113', '100/100', LARGURA_MINIMA_DO_IMPRESSO), false)
})

test('sem impresso nunca ha o que mostrar, e a fonte tem piso de 10px', () => {
  assert.equal(impressoCabeNoSelo('2/2', null, 300), false)
  assert.equal(fonteDoSelo(60), 10)
  assert.equal(fonteDoSelo(200), 18)
})
