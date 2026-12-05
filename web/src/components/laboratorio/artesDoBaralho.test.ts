import assert from 'node:assert/strict'
import { test } from 'node:test'

import type { Baralho, EntradaDeck } from '../editor/deckModel.ts'
import { arteDaCarta, artesDoBaralho } from './artesDoBaralho.ts'

function entrada(nome: string, imageArtCrop: string | null, imagemEscolhida: string | null = null): EntradaDeck {
  return {
    carta: {
      chave: nome.toLowerCase(),
      oracleId: null,
      nome,
      manaCost: '',
      manaValue: 2,
      colors: [],
      colorIdentity: [],
      typeLine: 'Creature',
      rarity: '',
      setCode: '',
      playable: true,
      unsupportedReason: null,
      imageArtCrop,
      imageNormal: null,
      oracleText: '',
      legalities: {},
    },
    quantidade: 1,
    printingId: imagemEscolhida === null ? null : 'impressao',
    imagemEscolhida,
  }
}

function baralho(principal: readonly EntradaDeck[], comandante: EntradaDeck | null = null): Baralho {
  return { id: 'k', nome: 'Krenko', formato: 'commander', principal, reserva: [], comandante, atualizadoEm: '2026-12-05T00:00:00.000Z' }
}

const PADRAO = 'https://cards.scryfall.io/art_crop/front/a/a/padrao.jpg'
const ESCOLHIDA = 'https://cards.scryfall.io/art_crop/front/b/b/escolhida.jpg'

test('artesDoBaralho: a impressão escolhida no Editor vence a arte padrão', () => {
  const artes = artesDoBaralho(baralho([entrada('Lightning Bolt', PADRAO, ESCOLHIDA)]))
  assert.equal(arteDaCarta(artes, 'Lightning Bolt'), ESCOLHIDA)
})

test('artesDoBaralho: sem impressão escolhida, usa a arte padrão da carta', () => {
  const artes = artesDoBaralho(baralho([entrada('Lightning Bolt', PADRAO)]))
  assert.equal(arteDaCarta(artes, 'Lightning Bolt'), PADRAO)
})

test('artesDoBaralho: carta sem arte nenhuma fica de fora (a miniatura busca ou fica vazia)', () => {
  const artes = artesDoBaralho(baralho([entrada('Carta Nova', null)]))
  assert.equal(artes.size, 0)
  assert.equal(arteDaCarta(artes, 'Carta Nova'), null)
})

test('artesDoBaralho: string vazia não conta como arte', () => {
  const artes = artesDoBaralho(baralho([entrada('Vazia', '  ', ''), entrada('Meio Vazia', PADRAO, '')]))
  assert.equal(arteDaCarta(artes, 'Vazia'), null)
  assert.equal(arteDaCarta(artes, 'Meio Vazia'), PADRAO)
})

test('artesDoBaralho: dupla face casa pelo nome inteiro e pela frente', () => {
  const artes = artesDoBaralho(baralho([entrada('Delver of Secrets // Insectile Aberration', PADRAO)]))
  assert.equal(arteDaCarta(artes, 'Delver of Secrets // Insectile Aberration'), PADRAO)
  assert.equal(arteDaCarta(artes, 'Delver of Secrets'), PADRAO)
})

test('artesDoBaralho: caixa e espaço nas pontas não atrapalham', () => {
  const artes = artesDoBaralho(baralho([entrada('Lightning Bolt', PADRAO)]))
  assert.equal(arteDaCarta(artes, '  lightning bolt '), PADRAO)
})

test('artesDoBaralho: cópia sem arte não apaga a arte da outra', () => {
  const artes = artesDoBaralho(baralho([entrada('Sol Ring', null), entrada('Sol Ring', PADRAO)]))
  assert.equal(arteDaCarta(artes, 'Sol Ring'), PADRAO)
})

test('artesDoBaralho: nome que o baralho não tem devolve null, sem erro', () => {
  const artes = artesDoBaralho(baralho([entrada('Lightning Bolt', PADRAO)]))
  assert.equal(arteDaCarta(artes, 'Counterspell'), null)
  assert.equal(arteDaCarta(artes, ''), null)
})

test('artesDoBaralho: sem baralho, mapa vazio', () => {
  assert.equal(artesDoBaralho(null).size, 0)
})

test('artesDoBaralho: o comandante não entra (a tabela não o mostra)', () => {
  const artes = artesDoBaralho(baralho([], entrada('Krenko, Mob Boss', PADRAO)))
  assert.equal(arteDaCarta(artes, 'Krenko, Mob Boss'), null)
})
