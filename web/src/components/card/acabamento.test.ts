import assert from 'node:assert/strict'
import { test } from 'node:test'

import {
  acabamentoAoTrocarDeImpressao,
  acabamentoQueDestaca,
  estiloDoAcabamento,
  normalizarAcabamento,
  opcaoDoAcabamento,
  opcoesDeAcabamento,
} from './acabamento.ts'

// Recortes reais do `default_cards` de 12/10/2026.
const SURGE = { finishes: ['nonfoil', 'foil'], promo: ['universesbeyond', 'surgefoil'] } // Spirit, TFIC
const GALAXY = { finishes: ['foil'], promo: ['boosterfun', 'galaxyfoil'] } // Scavenger Grounds, EOS
const COMUM = { finishes: ['nonfoil', 'foil'], promo: [] as string[] }
const TRES = { finishes: ['nonfoil', 'foil', 'etched'], promo: [] as string[] }
const PRERELEASE = { finishes: ['foil'], promo: ['prerelease', 'datestamped'] }

test('impressão comum oferece normal e foil tradicional', () => {
  const opcoes = opcoesDeAcabamento(COMUM.finishes, COMUM.promo)
  assert.deepEqual(
    opcoes?.map((o) => [o.id, o.rotulo, o.estilo]),
    [
      [null, 'Normal', null],
      ['foil', 'Foil', 'tradicional'],
    ],
  )
})

test('o foil de uma impressão surge É o surge foil, não um foil a mais', () => {
  const opcoes = opcoesDeAcabamento(SURGE.finishes, SURGE.promo)
  assert.deepEqual(
    opcoes?.map((o) => o.id),
    [null, 'surgefoil'],
  )
  assert.equal(opcoes?.[1]?.estilo, 'surge')
})

test('impressão que só saiu em galaxy não oferece normal', () => {
  const opcoes = opcoesDeAcabamento(GALAXY.finishes, GALAXY.promo)
  assert.deepEqual(
    opcoes?.map((o) => o.id),
    ['galaxyfoil'],
  )
})

test('promo de evento não vira acabamento: o foil dela é o comum', () => {
  const opcoes = opcoesDeAcabamento(PRERELEASE.finishes, PRERELEASE.promo)
  assert.deepEqual(
    opcoes?.map((o) => [o.id, o.rotulo]),
    [['foil', 'Foil']],
  )
})

test('etched aparece com o próprio estilo, na ordem do Scryfall', () => {
  const opcoes = opcoesDeAcabamento(TRES.finishes, TRES.promo)
  assert.deepEqual(
    opcoes?.map((o) => o.id),
    [null, 'foil', 'etched'],
  )
  assert.equal(opcoes?.[2]?.estilo, 'etched')
})

test('catálogo sem a coluna devolve null, que não é o mesmo que "sem foil"', () => {
  assert.equal(opcoesDeAcabamento(null, []), null)
  assert.equal(opcoesDeAcabamento([], []), null)
  // Só acabamento desconhecido: o catálogo também não disse nada útil.
  assert.equal(opcoesDeAcabamento(['glossy'], []), null)
})

test('cada tipo especial tem estilo; os sem desenho próprio caem no tradicional', () => {
  assert.equal(estiloDoAcabamento('galaxyfoil'), 'galaxy')
  assert.equal(estiloDoAcabamento('surgefoil'), 'surge')
  assert.equal(estiloDoAcabamento('textured'), 'textured')
  assert.equal(estiloDoAcabamento('halofoil'), 'halo')
  assert.equal(estiloDoAcabamento('confettifoil'), 'confetti')
  assert.equal(estiloDoAcabamento('doublerainbow'), 'doublerainbow')
  assert.equal(estiloDoAcabamento('oilslick'), 'oilslick')
  assert.equal(estiloDoAcabamento('gilded'), 'gilded')
  assert.equal(estiloDoAcabamento('ripplefoil'), 'ripple')
  assert.equal(estiloDoAcabamento('fracturefoil'), 'fracture')
  assert.equal(estiloDoAcabamento('neonink'), 'neon')
  assert.equal(estiloDoAcabamento('etched'), 'etched')
  assert.equal(estiloDoAcabamento('manafoil'), 'tradicional')
  assert.equal(estiloDoAcabamento('foil'), 'tradicional')
  assert.equal(estiloDoAcabamento(null), null)
})

test('id gravado desconhecido vira normal em vez de brilho inventado', () => {
  assert.equal(opcaoDoAcabamento('foilquenaoexiste').estilo, null)
  assert.equal(opcaoDoAcabamento('foilquenaoexiste').rotulo, 'Normal')
})

test('normalizarAcabamento só deixa passar id conhecido', () => {
  assert.equal(normalizarAcabamento('galaxyfoil'), 'galaxyfoil')
  assert.equal(normalizarAcabamento('foil'), 'foil')
  assert.equal(normalizarAcabamento('etched'), 'etched')
  assert.equal(normalizarAcabamento('nonfoil'), null)
  assert.equal(normalizarAcabamento('<script>'), null)
  assert.equal(normalizarAcabamento(42), null)
  assert.equal(normalizarAcabamento(undefined), null)
})

test('trocar de impressão mantém a categoria quando a nova tem', () => {
  const surge = opcoesDeAcabamento(SURGE.finishes, SURGE.promo)
  // Tinha foil comum; a nova impressão é surge: continua foil, agora o surge.
  assert.equal(acabamentoAoTrocarDeImpressao('foil', surge), 'surgefoil')
  // Tinha normal: continua normal.
  assert.equal(acabamentoAoTrocarDeImpressao(null, surge), null)
})

test('trocar para impressão sem aquela categoria fica com a primeira dela', () => {
  const galaxy = opcoesDeAcabamento(GALAXY.finishes, GALAXY.promo)
  assert.equal(acabamentoAoTrocarDeImpressao(null, galaxy), 'galaxyfoil')
  const comum = opcoesDeAcabamento(COMUM.finishes, COMUM.promo)
  assert.equal(acabamentoAoTrocarDeImpressao('etched', comum), null)
})

test('na grade, só foil especial e etched destacam a impressão', () => {
  assert.equal(acabamentoQueDestaca(opcoesDeAcabamento(GALAXY.finishes, GALAXY.promo))?.id, 'galaxyfoil')
  assert.equal(acabamentoQueDestaca(opcoesDeAcabamento(TRES.finishes, TRES.promo))?.id, 'etched')
  assert.equal(acabamentoQueDestaca(opcoesDeAcabamento(COMUM.finishes, COMUM.promo)), null)
  assert.equal(acabamentoQueDestaca(null), null)
})

test('sem dado do catálogo, a troca de impressão volta ao normal', () => {
  assert.equal(acabamentoAoTrocarDeImpressao('galaxyfoil', null), null)
})
