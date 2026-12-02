import assert from 'node:assert/strict'
import { test } from 'node:test'

import type { DeckInfo } from '../../net/api.ts'
import type { Baralho, CartaCatalogo, EntradaDeck } from '../editor/deckModel.ts'
import {
  capaDoDeck,
  fixadosDaGrade,
  linhaDaLegenda,
  metaDaCaixa,
  rotuloDaCaixa,
  rotuloDoMostrar,
  separarPorFormato,
  textoDaGradeVazia,
} from './baralhosDoLobby.ts'
import type { Fixados } from './baralhosDoLobby.ts'

function carta(nome: string, overrides: Partial<CartaCatalogo> = {}): CartaCatalogo {
  return {
    chave: nome.toLowerCase(),
    oracleId: null,
    nome,
    manaCost: '',
    manaValue: 1,
    colors: [],
    colorIdentity: [],
    typeLine: 'Creature — Human',
    rarity: 'common',
    setCode: 'tst',
    playable: true,
    unsupportedReason: null,
    imageArtCrop: null,
    imageNormal: null,
    oracleText: '',
    legalities: {},
    ...overrides,
  }
}

function entrada(nome: string, quantidade: number, overrides: Partial<CartaCatalogo> = {}): EntradaDeck {
  return { carta: carta(nome, overrides), quantidade, printingId: null, imagemEscolhida: null }
}

function baralho(overrides: Partial<Baralho> = {}): Baralho {
  return {
    id: 'b1',
    nome: 'Meu Baralho',
    formato: 'modern',
    principal: [],
    reserva: [],
    comandante: null,
    atualizadoEm: '2026-01-01T00:00:00.000Z',
    ...overrides,
  }
}

const NAO_E_COMMANDER = { legal: false, violations: ['formato exige comandante', 'precisa de 100 cartas'] }
const SERVE = { legal: true, violations: [] }

const GOBLINS: DeckInfo = {
  id: 'goblin-onslaught',
  name: 'Goblin Onslaught',
  cardCount: 60,
  commander: null,
  legality: { commander: NAO_E_COMMANDER, modern: SERVE },
}
const AZORIUS: DeckInfo = {
  id: 'azorius-control',
  name: 'Azorius Control',
  cardCount: 60,
  commander: null,
  legality: { commander: NAO_E_COMMANDER, modern: { legal: false, violations: ['Serra Angel não é legal'] } },
}
const EMMARA: DeckInfo = {
  id: 'conclave-of-emmara',
  name: 'Conclave of Emmara',
  cardCount: 99,
  commander: 'Emmara, Soul of the Accord',
  legality: { commander: SERVE, modern: { legal: false, violations: ['precisa de 60 cartas'] } },
}
const ADELIZ: DeckInfo = {
  id: 'storm-of-adeliz',
  name: 'Storm of Adeliz',
  cardCount: 99,
  commander: 'Adeliz, the Cinder Wind',
  legality: { commander: SERVE },
}
const LISTA = [GOBLINS, AZORIUS, EMMARA, ADELIZ]

test('separarPorFormato esconde quem não serve e conta os válidos, na ordem da lista', () => {
  const grade = separarPorFormato(LISTA, 'commander', ['conclave-of-emmara'])
  assert.deepEqual(
    grade.principais.map((d) => d.id),
    ['conclave-of-emmara', 'storm-of-adeliz'],
  )
  assert.deepEqual(
    grade.foraDoFormato.map((d) => d.id),
    ['goblin-onslaught', 'azorius-control'],
  )
  assert.equal(grade.validos, 2)
})

test('separarPorFormato mantém o fixado na grade mesmo fora do formato, no lugar dele', () => {
  const grade = separarPorFormato(LISTA, 'commander', ['azorius-control'])
  assert.deepEqual(
    grade.principais.map((d) => d.id),
    ['azorius-control', 'conclave-of-emmara', 'storm-of-adeliz'],
  )
  // Não aparece duas vezes quando "Mostrar" está ligado.
  assert.deepEqual(
    grade.foraDoFormato.map((d) => d.id),
    ['goblin-onslaught'],
  )
  // O escolhido fora do formato não conta como válido: o estado vazio continua honesto.
  assert.equal(grade.validos, 2)
})

test('separarPorFormato sem nenhum válido: só o escolhido fica, e validos é zero', () => {
  const grade = separarPorFormato([GOBLINS, AZORIUS], 'commander', ['goblin-onslaught'])
  assert.deepEqual(
    grade.principais.map((d) => d.id),
    ['goblin-onslaught'],
  )
  assert.equal(grade.validos, 0)
  assert.equal(separarPorFormato([], 'commander', []).validos, 0)
})

test('separarPorFormato confia no baralho sem veredito (lista embutida, servidor fora)', () => {
  const semVeredito: DeckInfo = { id: 'x', name: 'X' }
  const grade = separarPorFormato([semVeredito], 'commander', [])
  assert.equal(grade.principais.length, 1)
  assert.equal(grade.validos, 1)
})

test('fixadosDaGrade: o fixado fora do formato não sai debaixo do ponteiro ao escolher outro', () => {
  const inicio: Fixados = { contexto: 'commander|0|ocultando', ids: ['azorius-control'] }
  // Escolher um válido: o Azorius continua fixado, a grade não desliza.
  const depois = fixadosDaGrade(inicio, 'commander|0|ocultando', 'conclave-of-emmara', false)
  assert.deepEqual(depois.ids, ['azorius-control', 'conclave-of-emmara'])
  // Nada mudou: o mesmo objeto, para o estado não regravar à toa.
  assert.equal(fixadosDaGrade(depois, 'commander|0|ocultando', 'conclave-of-emmara', false), depois)
})

test('fixadosDaGrade recomeça do escolhido quando a grade muda de contexto', () => {
  const inicio: Fixados = { contexto: 'commander|0|ocultando', ids: ['azorius-control', 'conclave-of-emmara'] }
  assert.deepEqual(fixadosDaGrade(inicio, 'modern|0|ocultando', 'goblin-onslaught', false), {
    contexto: 'modern|0|ocultando',
    ids: ['goblin-onslaught'],
  })
  assert.deepEqual(fixadosDaGrade(inicio, 'commander|1|ocultando', 'storm-of-adeliz', false).ids, [
    'storm-of-adeliz',
  ])
})

test('fixadosDaGrade congela com os de fora à mostra: a caixa clicada não pula de seção', () => {
  const inicio: Fixados = { contexto: 'commander|0|mostrando', ids: ['conclave-of-emmara'] }
  assert.equal(fixadosDaGrade(inicio, 'commander|0|mostrando', 'gruul-stampede', true), inicio)
  // Ao ocultar de novo, o escolhido de agora é que fica fixado.
  assert.deepEqual(fixadosDaGrade(inicio, 'commander|0|ocultando', 'gruul-stampede', false).ids, [
    'gruul-stampede',
  ])
})

test('rotuloDoMostrar diz o que o clique faz', () => {
  assert.equal(rotuloDoMostrar(4, false), 'Mostrar 4 fora do formato')
  assert.equal(rotuloDoMostrar(4, true), 'Ocultar 4 fora do formato')
})

test('capaDoDeck do catálogo: o comandante, senão a carta da lista de 60, senão nada', () => {
  assert.deepEqual(capaDoDeck(EMMARA, undefined), { nome: 'Emmara, Soul of the Accord', arte: null })
  assert.deepEqual(capaDoDeck(GOBLINS, undefined), { nome: 'Goblin Chieftain', arte: null })
  assert.equal(capaDoDeck({ id: 'lista-nova', name: 'Nova', commander: null }, undefined), null)
  assert.equal(capaDoDeck({ id: 'lista-nova', name: 'Nova', commander: '' }, undefined), null)
})

test('capaDoDeck do Editor segue a regra da caixa do Editor: o comandante com o recorte da arte', () => {
  const comandante: EntradaDeck = {
    ...entrada('Emmara, Soul of the Accord', 1),
    imagemEscolhida: 'https://cards.scryfall.io/normal/front/a/b/emmara.jpg?123',
  }
  const doEditor = baralho({ comandante, principal: [entrada('Grizzly Bears', 1)] })
  assert.deepEqual(capaDoDeck({ id: 'editor:b1', name: 'Meu Baralho', origin: 'editor' }, doEditor), {
    nome: 'Emmara, Soul of the Accord',
    arte: 'https://cards.scryfall.io/art_crop/front/a/b/emmara.jpg?123',
  })
})

test('capaDoDeck do Editor sem comandante: a escolhida em "Usar como capa", senão a com mais cópias', () => {
  const principal = [
    entrada('Mountain', 20, { typeLine: 'Basic Land — Mountain' }),
    entrada('Lightning Bolt', 4, { imageArtCrop: 'https://cards.scryfall.io/art_crop/front/b/o/bolt.jpg' }),
    entrada('Shivan Dragon', 1),
  ]
  const info: DeckInfo = { id: 'editor:b1', name: 'Burn', origin: 'editor' }
  assert.deepEqual(capaDoDeck(info, baralho({ principal })), {
    nome: 'Lightning Bolt',
    arte: 'https://cards.scryfall.io/art_crop/front/b/o/bolt.jpg',
  })
  // Sem arte guardada, o nome vai para a resolução em lote.
  assert.deepEqual(capaDoDeck(info, baralho({ principal, capa: 'shivan dragon' })), {
    nome: 'Shivan Dragon',
    arte: null,
  })
  assert.equal(capaDoDeck(info, baralho()), null)
})

test('metaDaCaixa: comandante e contagem quando serve; a primeira violação quando não', () => {
  assert.deepEqual(metaDaCaixa(EMMARA, 'commander'), {
    comandante: 'Emmara, Soul of the Accord',
    linha: '100 cartas',
    legal: true,
    motivos: '',
  })
  assert.deepEqual(metaDaCaixa(GOBLINS, 'commander'), {
    comandante: null,
    linha: 'formato exige comandante',
    legal: false,
    motivos: 'formato exige comandante · precisa de 100 cartas',
  })
  // Sem contagem nem veredito, a base não inventa nada.
  assert.equal(metaDaCaixa({ id: 'x', name: 'X' }, 'casual').linha, '')
})

test('linhaDaLegenda: contagem e origem quando serve; só o motivo quando está fora do formato', () => {
  // No baralho do Editor a contagem já inclui o comandante (`totalDeCartas`).
  const meuEmmara: DeckInfo = { ...EMMARA, id: 'editor:emmara', origin: 'editor', cardCount: 100 }
  assert.equal(linhaDaLegenda(metaDaCaixa(EMMARA, 'commander'), EMMARA.origin), '100 cartas')
  assert.equal(linhaDaLegenda(metaDaCaixa(meuEmmara, 'commander'), 'editor'), '100 cartas · Meu baralho')
  assert.equal(linhaDaLegenda(metaDaCaixa(meuEmmara, 'commander'), 'catalogo'), '100 cartas')
  // Fora do formato: o motivo sozinho, mesmo sendo do Editor — é ele que vai em vermelho.
  const meusGoblins: DeckInfo = { ...GOBLINS, id: 'editor:goblins', origin: 'editor' }
  assert.equal(linhaDaLegenda(metaDaCaixa(meusGoblins, 'commander'), 'editor'), 'formato exige comandante')
  // Sem contagem: sobra a origem; sem as duas, a linha some.
  assert.equal(linhaDaLegenda(metaDaCaixa({ id: 'x', name: 'X' }, 'casual'), 'editor'), 'Meu baralho')
  assert.equal(linhaDaLegenda(metaDaCaixa({ id: 'x', name: 'X' }, 'casual'), undefined), '')
})

test('rotuloDaCaixa leva os selos para o leitor de tela', () => {
  assert.equal(rotuloDaCaixa(GOBLINS, false), 'Goblin Onslaught')
  assert.equal(rotuloDaCaixa({ id: 'editor:b1', name: 'Burn', origin: 'editor' }, true), 'Burn, meu baralho, favorito')
})

test('textoDaGradeVazia aponta o Editor e, com exemplos ocultos, o interruptor', () => {
  const oculto = textoDaGradeVazia('Commander', true)
  assert.match(oculto, /Nenhum baralho seu serve em Commander/)
  assert.match(oculto, /Editor de Deck/)
  assert.match(oculto, /Mostrar decks de exemplo/)
  const visivel = textoDaGradeVazia('Commander', false)
  assert.match(visivel, /Nenhum baralho é legal em Commander/)
  assert.doesNotMatch(visivel, /Mostrar decks de exemplo/)
})
