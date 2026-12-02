import assert from 'node:assert/strict'
import { test } from 'node:test'

import type { DeckInfo, FormatInfo } from '../../net/api.ts'
import type { Baralho, CartaCatalogo, EntradaDeck } from '../editor/deckModel.ts'
import {
  ALTURA_ITEM_FORMATO,
  DESTAQUE_DO_CATALOGO,
  VAO_ITEM_FORMATO,
  deckIsLegal,
  deslocamentoDoRealce,
  destaqueDoBaralho,
  destaqueDoEditor,
  deveIniciarComEnter,
  formatLabel,
  motivoDosJogadores,
  orderOf,
  quemSenta,
  resumoDaMesa,
  resumoDoAssento,
  rotuloDeCartas,
  seloDoLobby,
  tamanhoExigido,
  totalDeCartas,
} from './lobby.ts'
import type { TeclaDoLobby } from './lobby.ts'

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

function entrada(
  nome: string,
  quantidade: number,
  overrides: Partial<CartaCatalogo> = {},
  imagemEscolhida: string | null = null,
): EntradaDeck {
  return { carta: carta(nome, overrides), quantidade, printingId: null, imagemEscolhida }
}

function baralho(overrides: Partial<Baralho> = {}): Baralho {
  return {
    id: 'baralho-1',
    nome: 'Meu Baralho',
    formato: 'modern',
    principal: [],
    reserva: [],
    comandante: null,
    atualizadoEm: '2026-01-01T00:00:00.000Z',
    ...overrides,
  }
}

const DUELO: FormatInfo = {
  slug: 'casual',
  name: 'Casual',
  minDeckSize: 40,
  exactDeckSize: null,
  maxCopies: null,
  requiresCommander: false,
  minPlayers: 2,
  maxPlayers: 2,
  deckCount: 0,
}

const COMMANDER: FormatInfo = {
  slug: 'commander',
  name: 'Commander',
  minDeckSize: 100,
  exactDeckSize: 100,
  maxCopies: 1,
  requiresCommander: true,
  minPlayers: 2,
  maxPlayers: 4,
  deckCount: 0,
}

const GOBLINS: DeckInfo = {
  id: 'goblin-onslaught',
  name: 'Goblin Onslaught',
  colorIdentity: ['R'],
  cardCount: 60,
  legality: {
    casual: { legal: true, violations: [] },
    commander: { legal: false, violations: ['formato exige comandante', 'precisa de 100 cartas'] },
  },
}

test('formatLabel chama casual de Duelo e deixa o resto com o nome do servidor', () => {
  assert.equal(formatLabel(DUELO), 'Duelo')
  assert.equal(formatLabel(COMMANDER), 'Commander')
})

test('orderOf manda slug desconhecido para o fim', () => {
  const ordem = ['casual', 'commander']
  assert.equal(orderOf('commander', ordem), 1)
  assert.equal(orderOf('vintage', ordem), 2)
})

test('deckIsLegal confia no baralho quando não há veredito para o formato', () => {
  assert.equal(deckIsLegal(GOBLINS, 'casual'), true)
  assert.equal(deckIsLegal(GOBLINS, 'commander'), false)
  assert.equal(deckIsLegal(GOBLINS, 'pauper'), true)
})

test('totalDeCartas soma o comandante só no catálogo, que conta a biblioteca', () => {
  // `routes.rs` manda a biblioteca: 99 num Commander, com o comandante fora.
  const doCatalogo: DeckInfo = { id: 'c', name: 'C', cardCount: 99, commander: 'Emmara, Soul of the Accord' }
  assert.equal(totalDeCartas(doCatalogo), 100)
  // O Editor já conta o comandante (`tamanhoDoDeck`).
  assert.equal(totalDeCartas({ ...doCatalogo, cardCount: 100, origin: 'editor' }), 100)
  assert.equal(totalDeCartas(GOBLINS), 60)
  assert.equal(totalDeCartas({ id: 'x', name: 'X', cardCount: 60, commander: '' }), 60)
  assert.equal(totalDeCartas({ id: 'x', name: 'X' }), null)
})

test('rotuloDeCartas concorda no singular', () => {
  assert.equal(rotuloDeCartas(1), '1 carta')
  assert.equal(rotuloDeCartas(0), '0 cartas')
  assert.equal(rotuloDeCartas(100), '100 cartas')
})

test('tamanhoExigido distingue tamanho exato de mínimo', () => {
  assert.equal(tamanhoExigido(DUELO), 'mínimo 40 cartas')
  assert.equal(tamanhoExigido(COMMANDER), '100 cartas')
})

test('resumoDoAssento mostra contagem e formato quando legal', () => {
  assert.deepEqual(resumoDoAssento(GOBLINS, DUELO), { texto: '60 cartas · legal no Duelo', legal: true })
  assert.deepEqual(resumoDoAssento({ id: 'x', name: 'X' }, DUELO), { texto: 'legal no Duelo', legal: true })
  // O cartão do assento e a grade contam igual: 100 com o comandante.
  assert.deepEqual(
    resumoDoAssento({ id: 'c', name: 'C', cardCount: 99, commander: 'Emmara, Soul of the Accord' }, COMMANDER),
    { texto: '100 cartas · legal no Commander', legal: true },
  )
})

test('resumoDoAssento mostra a primeira violação quando ilegal, e baralho sumido como desconhecido', () => {
  assert.deepEqual(resumoDoAssento(GOBLINS, COMMANDER), { texto: 'formato exige comandante', legal: false })
  assert.deepEqual(resumoDoAssento(undefined, DUELO), { texto: 'deck desconhecido', legal: false })
})

test('resumoDaMesa acompanha o assento humano', () => {
  assert.equal(resumoDaMesa(2, true), 'você contra 1 bot')
  assert.equal(resumoDaMesa(4, true), 'você contra 3 bots')
  assert.equal(resumoDaMesa(2, false), '2 bots, nenhuma mão humana')
  assert.equal(resumoDaMesa(1, false), '1 bot, nenhuma mão humana')
  assert.equal(resumoDaMesa(0, true), 'você contra 0 bots')
})

test('quemSenta diz Você ou o bot pelo nome', () => {
  assert.equal(quemSenta(true, 'Heurístico'), 'Você')
  assert.equal(quemSenta(false, 'Heurístico'), 'Bot Heurístico')
})

test('seloDoLobby só fala de baralhos com os de exemplo à mostra', () => {
  assert.equal(seloDoLobby(true, true), 'Baralhos vindos do motor')
  assert.equal(seloDoLobby(false, true), 'Motor offline — baralhos embutidos')
  assert.equal(seloDoLobby(true, false), 'Motor conectado')
  assert.equal(seloDoLobby(false, false), 'Motor offline')
})

test('motivoDosJogadores explica as opções apagadas e some quando todas servem', () => {
  assert.equal(motivoDosJogadores(DUELO, [2, 3, 4]), 'Duelo é de 2 jogadores.')
  assert.equal(motivoDosJogadores(COMMANDER, [2, 3, 4]), null)
  assert.equal(
    motivoDosJogadores({ ...COMMANDER, minPlayers: 3 }, [2, 3, 4]),
    'Commander aceita de 3 a 4 jogadores.',
  )
})

test('destaqueDoEditor prefere o comandante com a arte escolhida', () => {
  const comandante = entrada('Emmara, Soul of the Accord', 1, { imageNormal: 'https://img/padrao.jpg' }, 'https://img/escolhida.jpg')
  const b = baralho({ comandante, principal: [entrada('Grizzly Bears', 1, { manaValue: 2 })] })
  assert.deepEqual(destaqueDoEditor(b), { nome: 'Emmara, Soul of the Accord', url: 'https://img/escolhida.jpg' })
})

test('destaqueDoEditor sem comandante pega a mágica mais cara, ignorando terreno', () => {
  const b = baralho({
    principal: [
      entrada('Mountain', 22, { typeLine: 'Basic Land — Mountain', manaValue: 0 }),
      entrada('Raging Goblin', 4, { manaValue: 1 }),
      entrada('Shivan Dragon', 2, { manaValue: 6, imageNormal: 'https://img/shivan.jpg' }),
      entrada('Craw Wurm', 3, { manaValue: 6 }),
    ],
  })
  // Empate em 6: Craw Wurm tem mais cópias.
  assert.deepEqual(destaqueDoEditor(b), { nome: 'Craw Wurm', url: null })
})

test('destaqueDoEditor com só terreno usa o primeiro, e vazio não tem destaque', () => {
  const soTerreno = baralho({ principal: [entrada('Forest', 40, { typeLine: 'Basic Land — Forest' })] })
  assert.deepEqual(destaqueDoEditor(soTerreno), { nome: 'Forest', url: null })
  assert.equal(destaqueDoEditor(baralho()), null)
})

test('destaqueDoBaralho: Editor, depois comandante, depois a tabela do catálogo', () => {
  const doEditor = baralho({ principal: [entrada('Serra Angel', 1, { manaValue: 5 })] })
  assert.deepEqual(destaqueDoBaralho({ id: 'editor:1', name: 'X' }, doEditor), { nome: 'Serra Angel', url: null })
  assert.deepEqual(
    destaqueDoBaralho({ id: 'storm-of-adeliz', name: 'Storm', commander: 'Adeliz, the Cinder Wind' }, undefined),
    { nome: 'Adeliz, the Cinder Wind', url: null },
  )
  assert.deepEqual(destaqueDoBaralho(GOBLINS, undefined), {
    nome: DESTAQUE_DO_CATALOGO['goblin-onslaught'],
    url: null,
  })
  assert.equal(destaqueDoBaralho({ id: 'lista-nova', name: 'Nova', commander: null }, undefined), null)
  assert.equal(destaqueDoBaralho({ id: 'lista-nova', name: 'Nova', commander: '' }, undefined), null)
})

function tecla(overrides: Partial<TeclaDoLobby> = {}): TeclaDoLobby {
  return {
    tecla: 'Enter',
    repetida: false,
    compondo: false,
    modificador: false,
    tratado: false,
    alvoInterativo: false,
    alvoEscolhaMarcada: false,
    ...overrides,
  }
}

test('deveIniciarComEnter só aceita Enter limpo com o foco fora de controle', () => {
  assert.equal(deveIniciarComEnter(tecla()), true)
  assert.equal(deveIniciarComEnter(tecla({ tecla: ' ' })), false)
  assert.equal(deveIniciarComEnter(tecla({ repetida: true })), false)
  assert.equal(deveIniciarComEnter(tecla({ compondo: true })), false)
  assert.equal(deveIniciarComEnter(tecla({ modificador: true })), false)
  assert.equal(deveIniciarComEnter(tecla({ tratado: true })), false)
  assert.equal(deveIniciarComEnter(tecla({ alvoInterativo: true })), false)
})

test('deveIniciarComEnter inicia com o foco no baralho já escolhido (depois do clique)', () => {
  const noEscolhido = { alvoInterativo: true, alvoEscolhaMarcada: true }
  assert.equal(deveIniciarComEnter(tecla(noEscolhido)), true)
  // As mesmas travas continuam valendo em cima da opção marcada.
  assert.equal(deveIniciarComEnter(tecla({ ...noEscolhido, repetida: true })), false)
  assert.equal(deveIniciarComEnter(tecla({ ...noEscolhido, compondo: true })), false)
  assert.equal(deveIniciarComEnter(tecla({ ...noEscolhido, modificador: true })), false)
  assert.equal(deveIniciarComEnter(tecla({ ...noEscolhido, tratado: true })), false)
  // Opção ainda não marcada: o Enter é dela (escolhe), não do atalho.
  assert.equal(deveIniciarComEnter(tecla({ alvoInterativo: true, alvoEscolhaMarcada: false })), false)
})

test('deslocamentoDoRealce anda um item mais o vão por índice', () => {
  const passo = ALTURA_ITEM_FORMATO + VAO_ITEM_FORMATO
  assert.equal(deslocamentoDoRealce(0), 0)
  assert.equal(deslocamentoDoRealce(3), 3 * passo)
  assert.equal(deslocamentoDoRealce(-1), 0)
  assert.equal(deslocamentoDoRealce(Number.NaN), 0)
})
