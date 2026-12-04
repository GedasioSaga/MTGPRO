import assert from 'node:assert/strict'
import { test } from 'node:test'

import type { Baralho, CartaCatalogo, EntradaDeck } from './deckModel.ts'
import { alternarSecao, secoesDoMosaico } from './mosaicoDoBaralho.ts'

function carta(nome: string, typeLine: string, manaValue = 0): CartaCatalogo {
  return {
    chave: `oid-${nome.toLowerCase()}`,
    oracleId: `oid-${nome.toLowerCase()}`,
    nome,
    manaCost: '',
    manaValue,
    colors: [],
    colorIdentity: [],
    typeLine,
    rarity: 'common',
    setCode: '',
    playable: true,
    unsupportedReason: null,
    imageArtCrop: null,
    imageNormal: null,
    oracleText: '',
    legalities: {},
  }
}

function entrada(c: CartaCatalogo, quantidade = 1): EntradaDeck {
  return { carta: c, quantidade, printingId: null, imagemEscolhida: null }
}

function baralho(partes: Partial<Baralho>): Baralho {
  return {
    id: 'b1',
    nome: 'Demônios',
    formato: 'commander',
    principal: [],
    reserva: [],
    comandante: null,
    atualizadoEm: '2026-12-04T00:00:00.000Z',
    ...partes,
  }
}

const belakor = carta("Be'lakor, the Dark Master", 'Legendary Creature — Demon Noble', 6)
const griselbrand = carta('Griselbrand', 'Legendary Creature — Demon', 8)
const shadowborn = carta('Shadowborn Demon', 'Creature — Demon', 5)
const terminate = carta('Terminate', 'Instant', 2)
const solRing = carta('Sol Ring', 'Artifact', 1)
const swamp = carta('Swamp', 'Basic Land — Swamp')
const duress = carta('Duress', 'Sorcery', 1)

test('secoes do mosaico: comandante primeiro, tipos na ordem da lista e reserva por ultimo', () => {
  const b = baralho({
    comandante: entrada(belakor),
    principal: [entrada(swamp, 16), entrada(terminate), entrada(griselbrand), entrada(solRing), entrada(shadowborn)],
    reserva: [entrada(duress)],
  })
  const secoes = secoesDoMosaico(b, true)
  assert.deepEqual(
    secoes.map((s) => [s.id, s.rotulo, s.total, s.zona]),
    [
      ['comandante', 'Comandante', 1, 'comandante'],
      ['Criatura', 'Criaturas', 2, 'principal'],
      ['Instantâneo', 'Instantâneos', 1, 'principal'],
      ['Artefato', 'Artefatos', 1, 'principal'],
      ['Terreno', 'Terrenos', 16, 'principal'],
      ['reserva', 'Reserva', 1, 'reserva'],
    ],
  )
})

test('secoes do mosaico: dentro do tipo, do custo menor para o maior', () => {
  const b = baralho({ principal: [entrada(griselbrand), entrada(shadowborn)] })
  const [criaturas] = secoesDoMosaico(b, false)
  assert.deepEqual(
    criaturas?.entradas.map((e) => e.carta.nome),
    ['Shadowborn Demon', 'Griselbrand'],
  )
})

test('secoes do mosaico: total conta copias, nao linhas', () => {
  const b = baralho({ principal: [entrada(swamp, 16), entrada(carta('Mountain', 'Basic Land — Mountain'), 10)] })
  const [terrenos] = secoesDoMosaico(b, false)
  assert.equal(terrenos?.total, 26)
  assert.equal(terrenos?.entradas.length, 2)
})

test('secoes do mosaico: Commander sem comandante mostra a secao vazia, outro formato nao', () => {
  const b = baralho({ principal: [entrada(terminate)] })
  const comCommander = secoesDoMosaico(b, true)
  assert.equal(comCommander[0]?.id, 'comandante')
  assert.equal(comCommander[0]?.total, 0)
  assert.deepEqual(comCommander[0]?.entradas, [])
  assert.deepEqual(
    secoesDoMosaico(b, false).map((s) => s.id),
    ['Instantâneo'],
  )
})

test('secoes do mosaico: baralho vazio fora do Commander nao tem secao nenhuma', () => {
  assert.deepEqual(secoesDoMosaico(baralho({ formato: 'modern' }), false), [])
})

test('alternar secao recolhe e reabre sem mexer nas outras', () => {
  const uma = alternarSecao(new Set(), 'Criatura')
  assert.deepEqual([...uma], ['Criatura'])
  const duas = alternarSecao(uma, 'Terreno')
  assert.deepEqual([...duas].sort(), ['Criatura', 'Terreno'])
  const devolta = alternarSecao(duas, 'Criatura')
  assert.deepEqual([...devolta], ['Terreno'])
  // O conjunto de entrada fica como estava: é estado do React.
  assert.deepEqual([...duas].sort(), ['Criatura', 'Terreno'])
})
