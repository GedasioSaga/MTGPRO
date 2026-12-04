import assert from 'node:assert/strict'
import { test } from 'node:test'

import type { CardView } from '../../../types/protocol.ts'
import { deQuemE, itensDoMenuDeInformacao, simbolosEPalavras } from './itensDoMenuDeInformacao.ts'

// Pedido de 04/12/2026: o clique direito na carta abria o menu do navegador
// (Voltar, Atualizar, Salvar como, Imprimir). Agora abre um menu de
// informação da carta, e esta é a conta do que entra nele.

/** Carta como o Forge manda, sem nenhum dos campos opcionais do protocolo. */
function carta(overrides: Partial<CardView>): CardView {
  return {
    id: 7,
    name: 'Serra Angel',
    manaCost: '{3}{W}{W}',
    manaValue: 5,
    typeLine: 'Creature — Angel',
    oracleText: 'Flying\nVigilance\nWard {2}',
    flavorText: null,
    colors: 1,
    power: 4,
    toughness: 4,
    basePower: 4,
    baseToughness: 4,
    loyalty: null,
    damage: 0,
    tapped: false,
    faceDown: false,
    summoningSick: false,
    attacking: null,
    blocking: [],
    blockedBy: [],
    counters: [],
    keywords: ['Flying', 'Vigilance', 'Ward {2}'],
    attachedTo: null,
    attachments: [],
    isToken: false,
    controller: 0,
    owner: 0,
    zone: 'Battlefield',
    artKey: null,
    rarity: null,
    setCode: null,
    isLegalTarget: false,
    isActionable: false,
    isCommander: false,
    commanderTax: null,
    ...overrides,
  }
}

const ASSENTOS = [
  { id: 0, name: 'Ana', isLocal: true },
  { id: 1, name: 'Bruno', isLocal: false },
]

test('carta com custo e palavras-chave: os quatro itens, na ordem, todos disponiveis', () => {
  const itens = itensDoMenuDeInformacao(carta({}), ASSENTOS)
  assert.deepEqual(
    itens.map((i) => [i.secao, i.rotulo, i.disponivel]),
    [
      ['carta', 'Ver carta grande', true],
      ['regras', 'Regras da carta', true],
      ['simbolos', 'Símbolos e palavras-chave', true],
      ['dono', 'De quem é', true],
    ],
  )
  // "De quem é" já responde no próprio item, sem precisar abrir.
  assert.equal(itens[3]?.detalhe, 'Sua')
})

test('a secao de simbolos traz o custo e cada palavra-chave explicada', () => {
  const { simbolos, palavras } = simbolosEPalavras(carta({}))
  assert.deepEqual(
    simbolos.map((s) => s.nome),
    ['Mana genérico', 'Mana branco'],
  )
  assert.deepEqual(
    palavras.map((p) => p.nome),
    ['Voar', 'Vigilância', 'Ward {2}'],
  )
  assert.ok(palavras.every((p) => p.explicacao !== null))
})

test('carta oculta: so "De quem e" responde, o resto aparece apagado no lugar', () => {
  const oculta = carta({ name: null, manaCost: null, oracleText: null, typeLine: null, keywords: [], owner: 1, controller: 1 })
  const itens = itensDoMenuDeInformacao(oculta, ASSENTOS)
  assert.deepEqual(
    itens.map((i) => [i.secao, i.disponivel]),
    [
      ['carta', false],
      ['regras', false],
      ['simbolos', false],
      ['dono', true],
    ],
  )
  assert.equal(itens[3]?.detalhe, 'De Bruno')
})

test('terreno basico sem texto nem custo: so ver a carta e de quem e', () => {
  const floresta = carta({ name: 'Forest', manaCost: null, oracleText: null, keywords: [], typeLine: 'Basic Land — Forest' })
  const itens = itensDoMenuDeInformacao(floresta, ASSENTOS)
  assert.deepEqual(
    itens.map((i) => i.disponivel),
    [true, false, false, true],
  )
})

test('sem os assentos da mesa, "De quem e" fica apagado em vez de inventar nome', () => {
  const itens = itensDoMenuDeInformacao(carta({}), [])
  assert.equal(itens[3]?.disponivel, false)
  assert.equal(itens[3]?.detalhe, null)
})

test('carta roubada: quem controla e quem e o dono, com o que cada um quer dizer', () => {
  const roubada = carta({ owner: 1, controller: 0 })
  const resposta = deQuemE(roubada, ASSENTOS)
  assert.equal(resposta.resumo, 'Controlada por você · dono: Bruno')
  assert.equal(resposta.linhas.length, 2)
  assert.match(resposta.linhas[0] ?? '', /^Controle: você/)
  assert.match(resposta.linhas[1] ?? '', /^Dono: Bruno/)
})
