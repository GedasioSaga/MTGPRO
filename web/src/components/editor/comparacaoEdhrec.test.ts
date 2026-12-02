import assert from 'node:assert/strict'
import { test } from 'node:test'

import type { Baralho, CartaCatalogo, EntradaDeck } from './deckModel.ts'
import { cartaForaDoCatalogo } from './deckModel.ts'
import { comandanteDaConsulta, compararComEdhrec, ehTerrenoBasico } from './comparacaoEdhrec.ts'
import { avisoDoCache, lerRespostaDoComandante } from './edhrecDados.ts'

function carta(nome: string, extra: Partial<CartaCatalogo> = {}): CartaCatalogo {
  return {
    chave: `oid-${nome.toLowerCase()}`,
    oracleId: `oid-${nome.toLowerCase()}`,
    nome,
    manaCost: '',
    manaValue: 0,
    colors: [],
    colorIdentity: [],
    typeLine: 'Creature',
    rarity: 'common',
    setCode: '',
    playable: true,
    unsupportedReason: null,
    imageArtCrop: null,
    imageNormal: null,
    oracleText: '',
    legalities: {},
    ...extra,
  }
}

function entrada(c: CartaCatalogo, quantidade = 1): EntradaDeck {
  return { carta: c, quantidade, printingId: null, imagemEscolhida: null }
}

function baralho(comandante: CartaCatalogo | null, principal: EntradaDeck[]): Baralho {
  return {
    id: 'b1',
    nome: 'Goblins',
    formato: 'commander',
    principal,
    reserva: [],
    comandante: comandante === null ? null : entrada(comandante),
    atualizadoEm: '2026-12-01T00:00:00.000Z',
  }
}

const KRENKO = carta('Krenko, Mob Boss', { typeLine: 'Legendary Creature — Goblin Warrior' })

/** O corpo cru da rota, no formato do contrato. */
const CRU = {
  comandante: 'Krenko, Mob Boss',
  slug: 'krenko-mob-boss',
  decks: 18342,
  cartas: [
    { nome: 'Sol Ring', inclusao: 0.92, sinergia: 0.01, categoria: 'Artefatos' },
    { nome: 'Skullclamp', inclusao: 0.54, sinergia: 0.31, categoria: 'Artefatos' },
    { nome: 'Goblin Chieftain', inclusao: 0.66, sinergia: 0.52, categoria: 'Criaturas' },
    { nome: 'Goblin Warchief', inclusao: 0.61, sinergia: 0.49, categoria: 'Criaturas' },
    { nome: 'Legion Loyalist', inclusao: 0.33, sinergia: null, categoria: 'Criaturas' },
    { nome: 'Lightning Bolt', inclusao: 0.29, sinergia: 0.05, categoria: 'Instantâneas' },
    { nome: 'Shock', inclusao: 0.04, sinergia: -0.1, categoria: 'Instantâneas' },
    { nome: 'Mountain', inclusao: 0.99, sinergia: 0, categoria: 'Terrenos' },
    { nome: 'Agadeem’s Awakening // Agadeem, the Undercrypt', inclusao: 0.4, sinergia: 0, categoria: 'Terrenos' },
    // A mesma carta em outra categoria: conta uma vez, na primeira.
    { nome: 'Sol Ring', inclusao: 0.92, sinergia: 0.01, categoria: 'Top cards' },
  ],
  atualizadoEm: '2026-12-01T10:00:00.000Z',
  daCache: false,
}

test('faltam: populares (>= 30%) que não estão no deck, por categoria e por inclusão', () => {
  const deck = baralho(KRENKO, [entrada(carta('Goblin Warchief')), entrada(carta('Mountain', { typeLine: 'Basic Land — Mountain' }), 30)])
  const c = compararComEdhrec(deck, lerRespostaDoComandante(CRU))
  assert.deepEqual(
    c.faltam.map((g) => [g.categoria, g.cartas.map((x) => x.nome)]),
    [
      ['Artefatos', ['Sol Ring', 'Skullclamp']],
      ['Criaturas', ['Goblin Chieftain', 'Legion Loyalist']],
      ['Terrenos', ['Agadeem’s Awakening // Agadeem, the Undercrypt']],
    ],
  )
  // Lightning Bolt (29%) fica fora; Mountain é básico; Warchief já está no deck.
  assert.equal(c.totalQueFalta, 5)
  assert.equal(c.decks, 18342)
})

test('faltam: carta de dupla face no deck casa pela frente, sem acento nem caixa', () => {
  const deck = baralho(KRENKO, [entrada(carta("agadeem's awakening"))])
  const c = compararComEdhrec(deck, lerRespostaDoComandante(CRU))
  assert.ok(!c.faltam.some((g) => g.cartas.some((x) => x.nome.startsWith('Agadeem'))))
})

test('pouco usadas: abaixo de 5% ou ausentes, sem básicos, ausentes primeiro', () => {
  const deck = baralho(KRENKO, [
    entrada(carta('Shock')),
    entrada(carta('Goblin Chieftain')),
    entrada(carta('Pacifism')),
    entrada(carta('Snow-Covered Mountain', { typeLine: '' }), 3),
    entrada(cartaForaDoCatalogo('Carta Nova Demais')),
  ])
  const c = compararComEdhrec(deck, lerRespostaDoComandante(CRU))
  assert.deepEqual(
    c.poucoUsadas.map((p) => [p.nome, p.inclusao]),
    [
      ['Carta Nova Demais', null],
      ['Pacifism', null],
      ['Shock', 0.04],
    ],
  )
})

test('resposta com todo campo opcional ausente: sem decks, sem sinergia, sem categoria', () => {
  const r = lerRespostaDoComandante({ cartas: [{ nome: 'Sol Ring', inclusao: 0.9 }, { nome: '', inclusao: 1 }, { nome: 'X' }] })
  assert.equal(r.decks, null)
  assert.equal(r.daCache, false)
  assert.deepEqual(r.cartas, [{ nome: 'Sol Ring', inclusao: 0.9, sinergia: null, categoria: 'Outras' }])
  const c = compararComEdhrec(baralho(KRENKO, []), r)
  assert.deepEqual(c.faltam, [{ categoria: 'Outras', cartas: r.cartas }])
  assert.deepEqual(c.poucoUsadas, [])
  assert.equal(c.decks, null)
  // Deck vazio e resposta vazia não quebram.
  assert.equal(compararComEdhrec(baralho(null, []), lerRespostaDoComandante({})).totalQueFalta, 0)
})

test('corpo que não é objeto vira erro com frase, não undefined na tela', () => {
  assert.throws(() => lerRespostaDoComandante(null), /formato que o MTGPRO não conhece/)
  assert.throws(() => lerRespostaDoComandante([1, 2]), /formato/)
})

test('inclusão e sinergia fora da faixa são presas na faixa', () => {
  const r = lerRespostaDoComandante({ cartas: [{ nome: 'A', inclusao: 1.7, sinergia: -3, categoria: 'C' }] })
  assert.equal(r.cartas[0].inclusao, 1)
  assert.equal(r.cartas[0].sinergia, -1)
})

test('comandante com parceiro: consulta a dupla "A + B" quando acha o parceiro no deck principal', () => {
  const tymna = carta('Tymna the Weaver', { typeLine: 'Legendary Creature — Human Cleric', oracleText: 'Lifelink\nPartner' })
  const thrasios = carta('Thrasios, Triton Hero', { typeLine: 'Legendary Creature — Merfolk Wizard', oracleText: 'Partner' })
  const deck = baralho(tymna, [entrada(thrasios), entrada(carta('Shock'))])
  assert.deepEqual(comandanteDaConsulta(deck), {
    nome: 'Tymna the Weaver',
    temParceiro: true,
    parceiro: 'Thrasios, Triton Hero',
    consulta: 'Tymna the Weaver + Thrasios, Triton Hero',
  })
  // O parceiro não entra em "pouco usadas": é comandante.
  const c = compararComEdhrec(deck, lerRespostaDoComandante(CRU))
  assert.deepEqual(c.poucoUsadas.map((p) => p.nome), ['Shock'])
  // Parceiro que não está no deck: vai só o primeiro.
  assert.deepEqual(comandanteDaConsulta(baralho(tymna, [])), { nome: 'Tymna the Weaver', temParceiro: true, parceiro: null, consulta: 'Tymna the Weaver' })
  assert.deepEqual(comandanteDaConsulta(baralho(KRENKO, [])), { nome: 'Krenko, Mob Boss', temParceiro: false, parceiro: null, consulta: 'Krenko, Mob Boss' })
  // "Minsc & Boo" é uma carta só: o "&" não vira dupla.
  const minsc = carta('Minsc & Boo, Timeless Heroes', { typeLine: 'Legendary Planeswalker — Minsc' })
  assert.equal(comandanteDaConsulta(baralho(minsc, []))?.consulta, 'Minsc & Boo, Timeless Heroes')
  assert.equal(comandanteDaConsulta(baralho(null, [])), null)
})

test('"New Cards" fica fora de "faltam", mas a inclusão dela vale para "pouco usadas"', () => {
  const r = lerRespostaDoComandante({
    cartas: [
      { nome: 'Carta Nova', inclusao: 0.31, sinergia: 0.2, categoria: 'New Cards' },
      { nome: 'Outra Nova', inclusao: 0.02, sinergia: 0.1, categoria: 'New Cards' },
    ],
  })
  const c = compararComEdhrec(baralho(KRENKO, [entrada(carta('Outra Nova'))]), r)
  assert.equal(c.totalQueFalta, 0)
  assert.deepEqual(c.poucoUsadas.map((p) => [p.nome, p.inclusao]), [['Outra Nova', 0.02]])
})

test('terreno básico pelo tipo ou pelo nome (carta fora do catálogo não tem tipo)', () => {
  assert.equal(ehTerrenoBasico({ nome: 'Plains', typeLine: '' }), true)
  assert.equal(ehTerrenoBasico({ nome: 'Whatever', typeLine: 'Basic Snow Land — Forest' }), true)
  assert.equal(ehTerrenoBasico({ nome: 'Command Tower', typeLine: 'Land' }), false)
})

test('aviso de dados antigos: pela data (7 dias ou mais), não pelo daCache', () => {
  const agora = new Date('2026-12-02T12:00:00.000Z')
  // `daCache` vem true em toda resposta lida do disco: fresca não avisa.
  assert.equal(avisoDoCache(true, '2026-11-30T12:00:00.000Z', agora), null)
  assert.equal(avisoDoCache(false, '2026-11-30T12:00:00.000Z', agora), null)
  assert.match(avisoDoCache(true, '2026-11-12T12:00:00.000Z', agora) ?? '', /há 20 dias/)
  assert.match(avisoDoCache(false, '2026-11-12T12:00:00.000Z', agora) ?? '', /há 20 dias/)
  // Sem data: só avisa o que veio do disco.
  assert.match(avisoDoCache(true, '', agora) ?? '', /sem data/)
  assert.equal(avisoDoCache(false, '', agora), null)
})
