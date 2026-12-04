import assert from 'node:assert/strict'
import { test } from 'node:test'

import { artesDoLookup, chaveDoNome } from './artesDoLookup.ts'

const ARTE_BORROWER =
  'https://cards.scryfall.io/art_crop/front/9/4/94ed2eca-1579-411d-af6f-c7359c65de30.jpg?1782483413'
const ARTE_SOL_RING = 'https://cards.scryfall.io/art_crop/front/4/c/4cbc6901-6a4a-4d0a-83ea-7eefa3b35021.jpg?1783002213'

function item(name: string, image_art_crop: string | null, layout?: string | null): Record<string, unknown> {
  const base = { name, image_art_crop, mana_cost: '', type_line: '', playable: true }
  return layout === undefined ? base : { ...base, layout }
}

// Resposta real do servidor (app 0.2.2) ao lote que o motor manda numa mesa:
// a frente de uma aventura, a face de trás de outra carta (a frente, Delver
// of Secrets, não veio no lote) e uma carta comum. A aventura volta com o
// nome INTEIRO; a face de trás sozinha volta em `missing`.
const RESPOSTA_DO_SERVIDOR = {
  items: [item('Brazen Borrower // Petty Theft', ARTE_BORROWER), item('Sol Ring', ARTE_SOL_RING)],
  missing: ['Insectile Aberration'],
}

test('frente de carta de duas faces acha a arte pelo nome que o motor manda', () => {
  const artes = artesDoLookup(RESPOSTA_DO_SERVIDOR)
  assert.deepEqual(artes.get(chaveDoNome('Brazen Borrower')), { url: ARTE_BORROWER, outraFace: false })
  assert.deepEqual(artes.get('brazen borrower // petty theft'), { url: ARTE_BORROWER, outraFace: false })
  assert.deepEqual(artes.get('sol ring'), { url: ARTE_SOL_RING, outraFace: false })
})

test('outra face fica com a arte da frente, marcada como emprestada', () => {
  const artes = artesDoLookup(RESPOSTA_DO_SERVIDOR)
  assert.deepEqual(artes.get('petty theft'), { url: ARTE_BORROWER, outraFace: true })
  // Face de trás cuja carta não veio no lote: nada a casar aqui.
  assert.equal(artes.has('insectile aberration'), false)
})

test('nome inteiro de outra carta vence a face, em qualquer ordem do lote', () => {
  const ARTE_ICE = 'https://cards.scryfall.io/art_crop/front/1/1/ice.jpg'
  const ARTE_FIRE_ICE = 'https://cards.scryfall.io/art_crop/front/2/2/fire-ice.jpg'
  for (const items of [
    [item('Ice', ARTE_ICE), item('Fire // Ice', ARTE_FIRE_ICE)],
    [item('Fire // Ice', ARTE_FIRE_ICE), item('Ice', ARTE_ICE)],
  ]) {
    const artes = artesDoLookup({ items, missing: [] })
    assert.deepEqual(artes.get('ice'), { url: ARTE_ICE, outraFace: false })
    assert.deepEqual(artes.get('fire'), { url: ARTE_FIRE_ICE, outraFace: false })
  }
})

// Pedido P7-VERSO: o terreno Burnwillow Clearing (verso da modal Stump Stomp)
// ficava para sempre na carta montada, com a arte da frente, porque a face de
// trás era gravada como "arte emprestada". O verso impresso existe no CDN do
// Scryfall, no mesmo id, em `/back/` (a URL abaixo respondeu 200).
const ARTE_STUMP_STOMP =
  'https://cards.scryfall.io/art_crop/front/4/9/49974246-0a3b-4ec9-b5ea-2a89df9bb0b5.jpg?1783911225'
const ARTE_BURNWILLOW =
  'https://cards.scryfall.io/art_crop/back/4/9/49974246-0a3b-4ec9-b5ea-2a89df9bb0b5.jpg?1783911225'

test('verso de modal_dfc ganha a imagem do verso, sem marca de emprestada', () => {
  const artes = artesDoLookup({ items: [item('Stump Stomp // Burnwillow Clearing', ARTE_STUMP_STOMP, 'modal_dfc')] })
  assert.deepEqual(artes.get('burnwillow clearing'), { url: ARTE_BURNWILLOW, outraFace: false })
  assert.deepEqual(artes.get('stump stomp'), { url: ARTE_STUMP_STOMP, outraFace: false })
  assert.deepEqual(artes.get('stump stomp // burnwillow clearing'), { url: ARTE_STUMP_STOMP, outraFace: false })
})

test('verso de transform e de ficha de duas faces tambem usa a imagem do verso', () => {
  const delver = 'https://cards.scryfall.io/art_crop/front/1/1/11bf83bb-c95b-4b4f-9a56-ce7a1816307a.jpg?1782000000'
  const ficha = 'https://cards.scryfall.io/art_crop/front/2/2/22aa.jpg'
  const artes = artesDoLookup({
    items: [
      item('Delver of Secrets // Insectile Aberration', delver, 'transform'),
      item('Human // Wolf', ficha, 'double_faced_token'),
    ],
  })
  assert.deepEqual(artes.get('insectile aberration'), {
    url: 'https://cards.scryfall.io/art_crop/back/1/1/11bf83bb-c95b-4b4f-9a56-ce7a1816307a.jpg?1782000000',
    outraFace: false,
  })
  assert.deepEqual(artes.get('wolf'), { url: 'https://cards.scryfall.io/art_crop/back/2/2/22aa.jpg', outraFace: false })
})

test('aventura e split continuam com a imagem da frente: e uma imagem so', () => {
  const fireIce = 'https://cards.scryfall.io/art_crop/front/2/2/fire-ice.jpg'
  const artes = artesDoLookup({
    items: [item('Brazen Borrower // Petty Theft', ARTE_BORROWER, 'adventure'), item('Fire // Ice', fireIce, 'split')],
  })
  assert.deepEqual(artes.get('petty theft'), { url: ARTE_BORROWER, outraFace: true })
  assert.deepEqual(artes.get('ice'), { url: fireIce, outraFace: true })
})

test('verso sem layout, ou com arte fora do CDN do Scryfall, continua emprestado da frente', () => {
  // Carta curada em Lua vem com `layout: null`: sem saber o layout, a imagem
  // da frente seria a carta errada (Delver 1/1 no lugar da Insectile 3/2).
  const semLayout = artesDoLookup({ items: [item('Stump Stomp // Burnwillow Clearing', ARTE_STUMP_STOMP, null)] })
  assert.deepEqual(semLayout.get('burnwillow clearing'), { url: ARTE_STUMP_STOMP, outraFace: true })
  // Arte que não é do CDN: não há verso a derivar.
  const local = '/api/art/stump-stomp.jpg'
  const foraDoCdn = artesDoLookup({ items: [item('Stump Stomp // Burnwillow Clearing', local, 'modal_dfc')] })
  assert.deepEqual(foraDoCdn.get('burnwillow clearing'), { url: local, outraFace: true })
})

test('item sem imagem e corpo fora do formato', () => {
  const semImagem = artesDoLookup({ items: [item('Delver of Secrets // Insectile Aberration', null)] })
  assert.deepEqual(semImagem.get('delver of secrets'), { url: null, outraFace: false })
  assert.deepEqual(semImagem.get('insectile aberration'), { url: null, outraFace: true })

  // Só os campos que o servidor sempre manda faltando: `items` vazio, item
  // sem `image_art_crop`, item sem nome.
  assert.equal(artesDoLookup({ items: [] }).size, 0)
  assert.deepEqual(artesDoLookup({ items: [{ name: 'Sol Ring' }] }).get('sol ring'), { url: null, outraFace: false })
  assert.equal(artesDoLookup({ items: [{ image_art_crop: ARTE_SOL_RING }] }).size, 0)
  assert.equal(artesDoLookup({}).size, 0)
  assert.equal(artesDoLookup(null).size, 0)
  assert.equal(artesDoLookup({ items: 'Sol Ring' }).size, 0)
})
