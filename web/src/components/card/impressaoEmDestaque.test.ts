import assert from 'node:assert/strict'
import { test } from 'node:test'

import { impressaoEmDestaque, mesmaImagem } from './impressaoEmDestaque.ts'
import type { ImpressaoComparavel } from './impressaoEmDestaque.ts'

// As impressões de Sauron's Ransom como o servidor local devolve, na mesma
// ordem (a 676 vem primeiro). O catálogo mostra a 225.
const CDN = 'https://cards.scryfall.io/normal/front'
const LTR_676 = { printingId: 'ltr-676', imageNormal: `${CDN}/7/2/7225d5cb.jpg?1783914040` }
const LTR_782 = { printingId: 'ltr-782', imageNormal: `${CDN}/f/5/f54983a1.jpg?1783913977` }
const LTR_225 = { printingId: 'ltr-225', imageNormal: `${CDN}/6/b/6b98850c.jpg?1783916244` }
const SEM_IMAGEM = { printingId: 'sem', imageNormal: null }
const RECORTE: readonly ImpressaoComparavel[] = [LTR_676, LTR_782, LTR_225, SEM_IMAGEM]
const IMAGEM_DO_CATALOGO = `${CDN}/6/b/6b98850c.jpg?1783916244`

test('sem escolha, destaca a impressão que a carta está mostrando', () => {
  const destaque = impressaoEmDestaque({
    impressoes: RECORTE,
    selecionadaId: null,
    lembrada: null,
    imagemExibida: IMAGEM_DO_CATALOGO,
    temOpcaoPadrao: false,
  })
  assert.equal(destaque, LTR_225)
})

test('o carimbo de cache da URL não impede o casamento', () => {
  const destaque = impressaoEmDestaque({
    impressoes: RECORTE,
    selecionadaId: null,
    lembrada: null,
    imagemExibida: `${CDN}/6/b/6b98850c.jpg?999`,
    temOpcaoPadrao: false,
  })
  assert.equal(destaque, LTR_225)
})

test('imagem exibida fora do recorte não destaca outra', () => {
  const destaque = impressaoEmDestaque({
    impressoes: [LTR_676, LTR_782],
    selecionadaId: null,
    lembrada: null,
    imagemExibida: IMAGEM_DO_CATALOGO,
    temOpcaoPadrao: false,
  })
  assert.equal(destaque, null)
})

test('carta sem imagem não destaca nada, nem a impressão sem imagem', () => {
  const destaque = impressaoEmDestaque({
    impressoes: RECORTE,
    selecionadaId: null,
    lembrada: null,
    imagemExibida: null,
    temOpcaoPadrao: false,
  })
  assert.equal(destaque, null)
})

test('a escolha ganha da imagem do catálogo', () => {
  const destaque = impressaoEmDestaque({
    impressoes: RECORTE,
    selecionadaId: 'ltr-782',
    lembrada: null,
    imagemExibida: IMAGEM_DO_CATALOGO,
    temOpcaoPadrao: false,
  })
  assert.equal(destaque, LTR_782)
})

test('escolhida fora do recorte continua destacada pela lembrança', () => {
  const destaque = impressaoEmDestaque({
    impressoes: [LTR_676],
    selecionadaId: 'ltr-782',
    lembrada: LTR_782,
    imagemExibida: IMAGEM_DO_CATALOGO,
    temOpcaoPadrao: false,
  })
  assert.equal(destaque, LTR_782)
  // Lembrança de outra impressão não vale.
  assert.equal(
    impressaoEmDestaque({
      impressoes: [LTR_676],
      selecionadaId: 'ltr-782',
      lembrada: LTR_225,
      imagemExibida: IMAGEM_DO_CATALOGO,
      temOpcaoPadrao: false,
    }),
    null,
  )
})

test('com o ladrilho de padrão, nenhuma escolha não destaca impressão', () => {
  const destaque = impressaoEmDestaque({
    impressoes: RECORTE,
    selecionadaId: null,
    lembrada: null,
    imagemExibida: IMAGEM_DO_CATALOGO,
    temOpcaoPadrao: true,
  })
  assert.equal(destaque, null)
})

test('mesmaImagem', () => {
  assert.equal(mesmaImagem('a.jpg?1', 'a.jpg?2'), true)
  assert.equal(mesmaImagem('a.jpg', 'a.jpg'), true)
  assert.equal(mesmaImagem('a.jpg', 'b.jpg'), false)
  assert.equal(mesmaImagem(null, 'a.jpg'), false)
  assert.equal(mesmaImagem(null, null), false)
})
