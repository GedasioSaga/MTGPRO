import assert from 'node:assert/strict'
import { test } from 'node:test'

import { artesDoLookup, chaveDoNome } from './artesDoLookup.ts'

const ARTE_BORROWER =
  'https://cards.scryfall.io/art_crop/front/9/4/94ed2eca-1579-411d-af6f-c7359c65de30.jpg?1782483413'
const ARTE_SOL_RING = 'https://cards.scryfall.io/art_crop/front/4/c/4cbc6901-6a4a-4d0a-83ea-7eefa3b35021.jpg?1783002213'

function item(name: string, image_art_crop: string | null): Record<string, unknown> {
  return { name, image_art_crop, mana_cost: '', type_line: '', playable: true }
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
