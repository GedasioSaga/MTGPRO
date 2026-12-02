import assert from 'node:assert/strict'
import { test } from 'node:test'

import type { FormatInfo } from '../../net/api.ts'
import type { Baralho, CartaCatalogo, EntradaDeck } from '../editor/deckModel.ts'
import {
  assentoDoEditor,
  avisoForaDoMotor,
  baralhoComoDeckInfo,
  cartasForaDoMotor,
  ehBaralhoDeEditor,
  idDeLobby,
  paraCartasEmbutidas,
  problemasEstruturais,
} from './deckEmbutido.ts'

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

const FORMATO_MODERN: FormatInfo = {
  slug: 'modern',
  name: 'Modern',
  minDeckSize: 60,
  exactDeckSize: null,
  maxCopies: 4,
  requiresCommander: false,
  minPlayers: 2,
  maxPlayers: 2,
  deckCount: 0,
}

const FORMATO_COMMANDER: FormatInfo = {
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

test('idDeLobby prefixa com editor: e ehBaralhoDeEditor reconhece só esse prefixo', () => {
  const b = baralho()
  const id = idDeLobby(b)
  assert.equal(id, 'editor:baralho-1')
  assert.equal(ehBaralhoDeEditor(id), true)
  assert.equal(ehBaralhoDeEditor('goblin-onslaught'), false)
})

test('paraCartasEmbutidas converte só o principal, na forma {name, count}', () => {
  const b = baralho({
    principal: [entrada('Lightning Bolt', 4), entrada('Mountain', 20)],
    reserva: [entrada('Pyroblast', 3)],
    comandante: entrada('Krenko, Mob Boss', 1),
  })
  const cartas = paraCartasEmbutidas(b)
  assert.deepEqual(cartas, [
    { name: 'Lightning Bolt', count: 4 },
    { name: 'Mountain', count: 20 },
  ])
  // Nem reserva nem comandante vazam para o deckList — CR 903.3 e o formato
  // do fio (`SeatRequest::commander`) exigem que fiquem de fora.
  assert.equal(cartas.some((c) => c.name === 'Pyroblast'), false)
  assert.equal(cartas.some((c) => c.name === 'Krenko, Mob Boss'), false)
})

test('paraCartasEmbutidas de um baralho vazio não quebra — caso do campo opcional ausente', () => {
  assert.deepEqual(paraCartasEmbutidas(baralho()), [])
})

test('problemasEstruturais não acusa nada num baralho normal', () => {
  const b = baralho({ principal: [entrada('Lightning Bolt', 4)] })
  assert.deepEqual(problemasEstruturais(b), [])
})

test('problemasEstruturais acusa mais de 300 entradas distintas', () => {
  const principal = Array.from({ length: 301 }, (_, i) => entrada(`Carta ${i}`, 1))
  const problemas = problemasEstruturais(baralho({ principal }))
  assert.equal(problemas.some((p) => p.includes('301 cartas distintas')), true)
})

test('problemasEstruturais acusa soma de cópias acima de 1000', () => {
  const b = baralho({ principal: [entrada('Forest', 1001)] })
  const problemas = problemasEstruturais(b)
  assert.equal(problemas.some((p) => p.includes('1000 cartas somadas')), true)
})

test('problemasEstruturais acusa quantidade fora de 1–255 — localStorage editado à mão', () => {
  // A UI do Editor nunca digita isto (`MAX_COPIAS_ABSOLUTO` é 99), mas
  // `deckStorage.ler` não capa o valor — só garante que é um `number`.
  const b = baralho({ principal: [entrada('Forest', 300)] })
  const problemas = problemasEstruturais(b)
  assert.equal(problemas.some((p) => p.includes('fora da faixa 1–255')), true)
})

test('problemasEstruturais acusa nome acima de 256 bytes', () => {
  const nomeGigante = 'A'.repeat(300)
  const b = baralho({ principal: [entrada(nomeGigante, 1)] })
  const problemas = problemasEstruturais(b)
  assert.equal(problemas.some((p) => p.includes('passa de 256 bytes')), true)
})

test('o teto do nome é em bytes UTF-8, não em caracteres', () => {
  // '€' ocupa 3 bytes: 86 deles são 258 bytes em só 86 caracteres; 85 são 255.
  const acusa = (nome: string): boolean =>
    problemasEstruturais(baralho({ principal: [entrada(nome, 1)] })).some((p) =>
      p.includes('passa de 256 bytes'),
    )
  assert.equal(acusa('€'.repeat(86)), true)
  assert.equal(acusa('€'.repeat(85)), false)
  // Par substituto: 2 unidades UTF-16, 4 bytes. 65 emojis = 260 bytes.
  assert.equal(acusa('🐉'.repeat(65)), true)
  assert.equal(acusa('🐉'.repeat(64)), false)
})

test('problemasEstruturais acusa comandante com mais de uma cópia', () => {
  const b = baralho({ comandante: entrada('Krenko, Mob Boss', 2) })
  const problemas = problemasEstruturais(b)
  assert.equal(problemas.some((p) => p.includes('uma única cópia')), true)
})

test('baralhoComoDeckInfo: baralho legal em Modern fica com legal:true e origin editor', () => {
  const b = baralho({
    formato: 'modern',
    principal: [entrada('Lightning Bolt', 4), entrada('Mountain', 56, { typeLine: 'Basic Land — Mountain', manaValue: 0 })],
  })
  const info = baralhoComoDeckInfo(b, [FORMATO_MODERN])
  assert.equal(info.id, 'editor:baralho-1')
  assert.equal(info.origin, 'editor')
  assert.equal(info.commander, null)
  assert.equal(info.cardCount, 60)
  assert.equal(info.legality?.modern.legal, true)
  assert.deepEqual(info.legality?.modern.violations, [])
})

test('baralhoComoDeckInfo: Commander sem comandante trava com o mesmo motivo do servidor', () => {
  const b = baralho({ formato: 'commander', principal: [entrada('Lightning Bolt', 1)] })
  const info = baralhoComoDeckInfo(b, [FORMATO_COMMANDER])
  assert.equal(info.legality?.commander.legal, false)
  assert.equal(
    info.legality?.commander.violations.includes(
      'formato exige comandante e a lista não declara nenhum',
    ),
    true,
  )
})

test('baralhoComoDeckInfo cobre TODOS os formatos passados, não só um', () => {
  const b = baralho({ principal: [entrada('Lightning Bolt', 4), entrada('Mountain', 56, { typeLine: 'Basic Land — Mountain', manaValue: 0 })] })
  const info = baralhoComoDeckInfo(b, [FORMATO_MODERN, FORMATO_COMMANDER])
  assert.ok(info.legality?.modern !== undefined)
  assert.ok(info.legality?.commander !== undefined)
  // 60 cartas sem comandante é legal em Modern e ilegal em Commander — a
  // MESMA lista, dois veredicts diferentes, cada um sob sua própria chave.
  assert.equal(info.legality?.modern.legal, true)
  assert.equal(info.legality?.commander.legal, false)
})

test('baralhoComoDeckInfo propaga problema estrutural para todo formato', () => {
  const b = baralho({ principal: [entrada('Forest', 300)] })
  const info = baralhoComoDeckInfo(b, [FORMATO_MODERN, FORMATO_COMMANDER])
  assert.equal(info.legality?.modern.legal, false)
  assert.equal(info.legality?.commander.legal, false)
})

test('cartas fora do motor: nomes sem repetir, comandante incluído, frase com o Forge', () => {
  const b = baralho({
    comandante: entrada('Birgi, God of Storytelling // Harnfel, Horn of Bounty', 1, { playable: false }),
    principal: [
      entrada('Lightning Bolt', 4),
      entrada('Urabrask // The Great Work', 1, { playable: false }),
    ],
  })
  assert.deepEqual(cartasForaDoMotor(b), [
    'Birgi, God of Storytelling // Harnfel, Horn of Bounty',
    'Urabrask // The Great Work',
  ])
  const aviso = avisoForaDoMotor(b, 'mtgpro') ?? ''
  assert.match(aviso, /^2 cartas não rodam no motor MTGPRO/)
  assert.match(aviso, /motor do Forge/)
  // Fase 2 da ponte: o Forge já aceita você na mesa, então o aviso aponta a
  // saída que existe hoje, não uma "próxima fase".
  assert.doesNotMatch(aviso, /próxima fase/)
  assert.equal(avisoForaDoMotor(baralho({ principal: [entrada('Lightning Bolt', 4)] }), 'mtgpro'), null)
  // Relato de 12/10/2026: com o motor do Forge escolhido o aviso continuava
  // dizendo "o MTGPRO recusa a partida" — o Forge joga essas cartas, então
  // não há aviso nenhum.
  assert.equal(avisoForaDoMotor(b, 'forge'), null)
})

// Defeito 6 (jogando contra o Forge em 12/10/2026): o baralho do Editor
// aparecia como "Baralho personalizado" porque o nome nao ia no fio.
test('assento do Editor leva o nome do baralho, o comandante e o humano', () => {
  const b = baralho({
    nome: 'Goblins do Editor',
    principal: [entrada('Mountain', 24), entrada('Goblin Guide', 36)],
    comandante: entrada('Krenko, Mob Boss', 1),
  })
  const assento = assentoDoEditor(b, 'greedy', true, '')
  assert.equal(assento.deckName, 'Goblins do Editor')
  assert.deepEqual(assento.deckList, [
    { name: 'Mountain', count: 24 },
    { name: 'Goblin Guide', count: 36 },
  ])
  assert.equal(assento.commander, 'Krenko, Mob Boss', 'sem escolha no assento, o do baralho')
  assert.equal(assento.human, true)
  assert.equal(assento.deck, undefined, 'deck e deckList nunca juntos')

  // Borda: bot, sem comandante no baralho e escolha do assento vencendo.
  const bot = assentoDoEditor(baralho({ nome: 'Sem Comandante' }), 'random', false, '')
  assert.equal('human' in bot, false, 'human so vai no fio quando e verdade')
  assert.equal('commander' in bot, false)
  assert.deepEqual(bot.deckList, [])
  assert.equal(assentoDoEditor(b, 'greedy', false, 'Ezuri, Renegade Leader').commander, 'Ezuri, Renegade Leader')
})

test('aviso cita quatro nomes e resume o resto', () => {
  const principal = ['A', 'B', 'C', 'D', 'E', 'F'].map((n) => entrada(n, 1, { playable: false }))
  assert.match(avisoForaDoMotor(baralho({ principal }), 'mtgpro') ?? '', /A, B, C, D e mais 2\./)
})