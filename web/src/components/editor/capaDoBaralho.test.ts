import assert from 'node:assert/strict'
import { test } from 'node:test'

import type { Baralho, CartaCatalogo, EntradaDeck } from './deckModel.ts'
import { arteDaCapa, entradaDeCapa, recorteDeArte } from './capaDoBaralho.ts'

function carta(nome: string, extra: Partial<CartaCatalogo> = {}): CartaCatalogo {
  return {
    chave: nome.toLowerCase(),
    oracleId: null,
    nome,
    manaCost: '',
    manaValue: 1,
    colors: [],
    colorIdentity: [],
    typeLine: 'Instant',
    rarity: 'common',
    setCode: '',
    playable: true,
    unsupportedReason: null,
    imageArtCrop: `https://cards.scryfall.io/art_crop/front/a/b/${nome}.jpg`,
    imageNormal: null,
    oracleText: '',
    legalities: {},
    ...extra,
  }
}

function entrada(c: CartaCatalogo, quantidade: number, imagemEscolhida: string | null = null): EntradaDeck {
  return { carta: c, quantidade, printingId: null, imagemEscolhida }
}

function baralho(principal: EntradaDeck[], extra: Partial<Baralho> = {}): Baralho {
  return {
    id: 'b',
    nome: 'Teste',
    formato: 'modern',
    principal,
    reserva: [],
    comandante: null,
    atualizadoEm: '2026-10-12T00:00:00.000Z',
    ...extra,
  }
}

const MONTANHA = carta('Mountain', { typeLine: 'Basic Land — Mountain' })
const RAIO = carta('Lightning Bolt')
const BOMBA = carta('Inferno Titan', { rarity: 'mythic', manaValue: 6, typeLine: 'Creature — Giant' })

test('sem comandante: a carta com mais cópias que não é básico', () => {
  const b = baralho([entrada(MONTANHA, 20), entrada(RAIO, 4), entrada(BOMBA, 1)])
  assert.equal(entradaDeCapa(b)?.carta.nome, 'Lightning Bolt')
})

test('empate de cópias cai na raridade', () => {
  const b = baralho([entrada(RAIO, 2), entrada(BOMBA, 2)])
  assert.equal(entradaDeCapa(b)?.carta.nome, 'Inferno Titan')
})

test('o comandante vence a contagem', () => {
  const comandante = entrada(carta('Birgi, God of Storytelling // Harnfel, Horn of Bounty'), 1)
  const b = baralho([entrada(RAIO, 4)], { comandante })
  assert.equal(entradaDeCapa(b)?.carta.nome, 'Birgi, God of Storytelling // Harnfel, Horn of Bounty')
})

test('a capa escolhida vence tudo, e some se a carta saiu do deck', () => {
  const comandante = entrada(BOMBA, 1)
  assert.equal(entradaDeCapa(baralho([entrada(RAIO, 4)], { comandante, capa: RAIO.chave }))?.carta.nome, 'Lightning Bolt')
  assert.equal(entradaDeCapa(baralho([entrada(RAIO, 4)], { capa: 'carta-que-saiu' }))?.carta.nome, 'Lightning Bolt')
})

test('deck só de básicos ainda tem capa; deck vazio não tem', () => {
  assert.equal(entradaDeCapa(baralho([entrada(MONTANHA, 20)]))?.carta.nome, 'Mountain')
  assert.equal(entradaDeCapa(baralho([])), null)
})

test('arte: a impressão escolhida vira recorte da MESMA impressão', () => {
  const escolhida = 'https://cards.scryfall.io/normal/front/7/1/712fb9e5.jpg?1783916984'
  assert.equal(arteDaCapa(entrada(RAIO, 4, escolhida)), 'https://cards.scryfall.io/art_crop/front/7/1/712fb9e5.jpg?1783916984')
  assert.equal(arteDaCapa(entrada(RAIO, 4)), RAIO.imageArtCrop)
  assert.equal(recorteDeArte('https://cards.scryfall.io/png/front/a/b/x.png?9'), 'https://cards.scryfall.io/art_crop/front/a/b/x.jpg?9')
  assert.equal(recorteDeArte('https://exemplo.com/normal/x.jpg'), null)
})
