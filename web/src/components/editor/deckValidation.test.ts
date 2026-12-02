import assert from 'node:assert/strict'
import { test } from 'node:test'

import type { FormatInfo } from '../../net/api.ts'
import type { Baralho, CartaCatalogo, EntradaDeck } from './deckModel.ts'
import { contarCopiasPorChave, limiteDeCopiasDoTexto } from './deckModel.ts'
import { regrasDoFormato, validarBaralho } from './deckValidation.ts'

// Texto de regras como o Scryfall o devolve hoje (`data/catalog.db`).
const TEXTO_NAZGUL =
  'Deathtouch\nWhen this creature enters, the Ring tempts you.\n' +
  'Whenever the Ring tempts you, put a +1/+1 counter on each Wraith you control.\n' +
  'A deck can have up to nine cards named Nazgûl.'
const TEXTO_SEVEN_DWARVES =
  'This creature gets +1/+1 for each other creature named Seven Dwarves you control.\n' +
  'A deck can have up to seven cards named Seven Dwarves.'
const TEXTO_RELENTLESS_RATS =
  'Relentless Rats gets +1/+1 for each other creature on the battlefield named Relentless Rats.\n' +
  'A deck can have any number of cards named Relentless Rats.'
const TEXTO_ONCE_MORE =
  'Exile all cards from all graveyards. Each player shuffles their hand into their library, ' +
  'then draws seven cards. Each player\'s life total becomes 20.\n' +
  'A deck can have only one card named Once More with Feeling.'

function carta(nome: string, extra: Partial<CartaCatalogo> = {}): CartaCatalogo {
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
    ...extra,
  }
}

function entrada(c: CartaCatalogo, quantidade: number): EntradaDeck {
  return { carta: c, quantidade, printingId: null, imagemEscolhida: null }
}

function baralho(principal: EntradaDeck[], extra: Partial<Baralho> = {}): Baralho {
  return {
    id: 'b1',
    nome: 'Teste',
    formato: 'commander',
    principal,
    reserva: [],
    comandante: entrada(carta('Lord of the Nazgûl', { typeLine: 'Legendary Creature — Wraith Noble' }), 1),
    atualizadoEm: '2026-01-01T00:00:00.000Z',
    ...extra,
  }
}

const COMMANDER = regrasDoFormato({
  slug: 'commander',
  name: 'Commander',
  minDeckSize: 100,
  exactDeckSize: 100,
  maxCopies: 1,
  requiresCommander: true,
  minPlayers: 2,
  maxPlayers: 4,
  deckCount: 0,
} satisfies FormatInfo)

const MODERN = regrasDoFormato({
  slug: 'modern',
  name: 'Modern',
  minDeckSize: 60,
  exactDeckSize: null,
  maxCopies: 4,
  requiresCommander: false,
  minPlayers: 2,
  maxPlayers: 2,
  deckCount: 0,
} satisfies FormatInfo)

/** Só as mensagens de cópia: o deck de teste é pequeno de propósito. */
function violacoesDeCopia(b: Baralho, regras = COMMANDER): string[] {
  return validarBaralho(b, regras)
    .filter((v) => v.codigo === 'copias')
    .map((v) => v.mensagem)
}

// ---- o texto da carta -------------------------------------------------------

test('"any number of cards named" é ilimitado', () => {
  assert.equal(limiteDeCopiasDoTexto(TEXTO_RELENTLESS_RATS), Number.POSITIVE_INFINITY)
})

test('"up to <número> cards named" lê o número por extenso', () => {
  assert.equal(limiteDeCopiasDoTexto(TEXTO_NAZGUL), 9)
  assert.equal(limiteDeCopiasDoTexto(TEXTO_SEVEN_DWARVES), 7)
})

test('"only one card named" é uma cópia', () => {
  assert.equal(limiteDeCopiasDoTexto(TEXTO_ONCE_MORE), 1)
})

test('texto que não fala de limite devolve null', () => {
  assert.equal(limiteDeCopiasDoTexto(''), null)
  assert.equal(limiteDeCopiasDoTexto('{T}: Add {C}{C}.'), null)
})

test('número que não sei ler devolve null em vez de inventar limite', () => {
  assert.equal(limiteDeCopiasDoTexto('A deck can have up to eleventy cards named Foo.'), null)
})

// ---- o baralho no Commander -------------------------------------------------

test('9 Nazgûl passam no Commander', () => {
  const b = baralho([entrada(carta('Nazgûl', { oracleText: TEXTO_NAZGUL }), 9)])
  assert.deepEqual(violacoesDeCopia(b), [])
})

test('10 Nazgûl falham, citando o limite da carta', () => {
  const b = baralho([entrada(carta('Nazgûl', { oracleText: TEXTO_NAZGUL }), 10)])
  assert.deepEqual(violacoesDeCopia(b), ['Nazgûl: 10 cópias, máximo é 9'])
})

test('30 Relentless Rats passam no Commander', () => {
  const b = baralho([entrada(carta('Relentless Rats', { oracleText: TEXTO_RELENTLESS_RATS }), 30)])
  assert.deepEqual(violacoesDeCopia(b), [])
})

test('7 Seven Dwarves passam; 8 falham', () => {
  const dwarves = carta('Seven Dwarves', { oracleText: TEXTO_SEVEN_DWARVES })
  assert.deepEqual(violacoesDeCopia(baralho([entrada(dwarves, 7)])), [])
  assert.deepEqual(violacoesDeCopia(baralho([entrada(dwarves, 8)])), [
    'Seven Dwarves: 8 cópias, máximo é 7',
  ])
})

test('2 Sol Ring continuam falhando no Commander', () => {
  const b = baralho([entrada(carta('Sol Ring', { typeLine: 'Artifact', oracleText: '{T}: Add {C}{C}.' }), 2)])
  assert.deepEqual(violacoesDeCopia(b), ['Sol Ring: 2 cópias num formato singleton'])
})

test('terreno básico continua sem limite', () => {
  const b = baralho([entrada(carta('Swamp', { typeLine: 'Basic Land — Swamp' }), 30)])
  assert.deepEqual(violacoesDeCopia(b), [])
})

test('Nazgûl salvo antes de oracleText existir cai no limite do formato', () => {
  // `deckStorage.ler` normaliza o campo ausente para ''. Sem o texto não há
  // como saber que a carta abre exceção — o aviso é o do formato.
  const b = baralho([entrada(carta('Nazgûl'), 9)])
  assert.deepEqual(violacoesDeCopia(b), ['Nazgûl: 9 cópias num formato singleton'])
})

// ---- o baralho em formato de 4 cópias -----------------------------------------

test('Modern: o texto da carta vence o limite de 4 nos dois sentidos', () => {
  const b = baralho(
    [
      entrada(carta('Relentless Rats', { oracleText: TEXTO_RELENTLESS_RATS }), 20),
      entrada(carta('Once More with Feeling', { typeLine: 'Sorcery', oracleText: TEXTO_ONCE_MORE }), 2),
    ],
    { formato: 'modern', comandante: null },
  )
  assert.deepEqual(violacoesDeCopia(b, MODERN), ['Once More with Feeling: 2 cópias, máximo é 1'])
})

// ---- a contagem numa passada --------------------------------------------------

test('a contagem soma principal, reserva e comandante (CR 100.4a)', () => {
  const bolt = carta('Lightning Bolt', { typeLine: 'Instant' })
  const b = baralho([entrada(bolt, 3)], { reserva: [entrada(bolt, 2)], comandante: entrada(bolt, 1) })
  assert.equal(contarCopiasPorChave(b).get('lightning bolt'), 6)
  assert.deepEqual(violacoesDeCopia(b, MODERN), ['Lightning Bolt: 6 cópias, máximo é 4'])
})

test('a mesma carta em duas entradas do principal é somada, e acusada uma vez só', () => {
  const bolt = carta('Lightning Bolt', { typeLine: 'Instant' })
  const b = baralho([entrada(bolt, 3), entrada(bolt, 3)], { formato: 'modern', comandante: null })
  assert.deepEqual(violacoesDeCopia(b, MODERN), ['Lightning Bolt: 6 cópias, máximo é 4'])
})
