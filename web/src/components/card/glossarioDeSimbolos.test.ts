import assert from 'node:assert/strict'
import { test } from 'node:test'

import { parseManaSymbol } from './cardVisuals.ts'
import type { LoyaltyRun, ManaToken } from './cardVisuals.ts'
import {
  explicacaoDaLealdade,
  explicacaoDoSimbolo,
  nomeDoSimbolo,
  palavrasChaveExplicadas,
  simbolosDaCarta,
} from './glossarioDeSimbolos.ts'
import { ICONES_DE_PALAVRA_CHAVE, lerPalavraChave } from './palavrasChave.ts'
import { rotuloDoSimbolo } from './simbolos.ts'

// Pedido de 04/12/2026: o clique direito na carta tem de explicar o que cada
// símbolo significa. `simbolos.ts` só sabia o rótulo curto do leitor de tela
// ("vire"); quem está aprendendo precisa da frase inteira.

/**
 * Um exemplo de cada tipo de símbolo que `simbolos.ts` desenha. O `Record`
 * por `kind` faz o `tsc` reclamar quando `ManaToken` ganhar um tipo novo sem
 * exemplo aqui — e então sem explicação no glossário.
 */
const UM_DE_CADA: Record<ManaToken['kind'], ManaToken> = {
  generic: { kind: 'generic', text: '3' },
  color: { kind: 'color', color: 'W' },
  hybrid: { kind: 'hybrid', a: 'W', b: 'U' },
  monoHybrid: { kind: 'monoHybrid', generic: '2', color: 'B' },
  phyrexian: { kind: 'phyrexian', color: 'R' },
  phyrexianHybrid: { kind: 'phyrexianHybrid', a: 'G', b: 'W' },
  phyrexianGeneric: { kind: 'phyrexianGeneric' },
  colorless: { kind: 'colorless' },
  snow: { kind: 'snow' },
  variable: { kind: 'variable', letter: 'X' },
  tap: { kind: 'tap' },
  untap: { kind: 'untap' },
  energy: { kind: 'energy' },
  chaos: { kind: 'chaos' },
  text: { kind: 'text', text: 'ABC' },
}

test('todo tipo de simbolo que simbolos.ts conhece tem nome e explicacao', () => {
  for (const [kind, token] of Object.entries(UM_DE_CADA)) {
    const explicacao = explicacaoDoSimbolo(token)
    assert.ok(nomeDoSimbolo(token).trim() !== '', `${kind} sem nome`)
    assert.ok(explicacao.trim() !== '', `${kind} sem explicacao`)
    // A explicação é frase, não o rótulo curto repetido.
    assert.ok(explicacao.length > rotuloDoSimbolo(token).length + 10, `${kind}: "${explicacao}" e curta demais`)
  }
})

test('cada simbolo impresso entre chaves cai num tipo conhecido e explicado', () => {
  const impressos = [
    'W', 'U', 'B', 'R', 'G', 'C', 'S', 'X', 'Y', 'T', 'Q', 'E', 'P', 'CHAOS',
    'W/U', 'B/G', '2/W', 'W/P', 'G/W/P', '0', '3', '15', '½', '∞',
  ]
  const generica = explicacaoDoSimbolo({ kind: 'text', text: '?' })
  for (const miolo of impressos) {
    const token = parseManaSymbol(miolo)
    assert.notEqual(token.kind, 'text', `{${miolo}} virou texto solto`)
    assert.notEqual(explicacaoDoSimbolo(token), generica, `{${miolo}} caiu na explicacao generica`)
  }
})

test('o pedido: {T} manda virar, {W} e mana branco, hibrido e phyrexiano dizem as opcoes', () => {
  assert.match(explicacaoDoSimbolo({ kind: 'tap' }), /^Vire esta permanente/)
  assert.match(nomeDoSimbolo({ kind: 'color', color: 'W' }), /branco/)
  assert.match(explicacaoDoSimbolo({ kind: 'color', color: 'W' }), /Planície/)
  assert.match(explicacaoDoSimbolo({ kind: 'hybrid', a: 'W', b: 'U' }), /branco ou 1 mana azul/)
  assert.match(explicacaoDoSimbolo({ kind: 'phyrexian', color: 'R' }), /vermelho ou 2 pontos de vida/)
  assert.match(explicacaoDoSimbolo({ kind: 'variable', letter: 'X' }), /você escolhe/)
  assert.match(explicacaoDoSimbolo({ kind: 'energy' }), /energia/)
})

test('cada cor tem o nome dela e o terreno basico que a gera', () => {
  const esperado = [
    ['W', 'branco', 'Planície'],
    ['U', 'azul', 'Ilha'],
    ['B', 'preto', 'Pântano'],
    ['R', 'vermelho', 'Montanha'],
    ['G', 'verde', 'Floresta'],
  ] as const
  for (const [cor, nome, terreno] of esperado) {
    const token: ManaToken = { kind: 'color', color: cor }
    assert.equal(nomeDoSimbolo(token), `Mana ${nome}`)
    assert.ok(explicacaoDoSimbolo(token).includes(terreno), `${cor} sem ${terreno}`)
  }
})

test('custo de lealdade: subir, descer e zero tem explicacao propria', () => {
  const subir: LoyaltyRun = { kind: 'loyalty', sign: 'up', amount: '2', text: '+2' }
  const descer: LoyaltyRun = { kind: 'loyalty', sign: 'down', amount: 'X', text: '−X' }
  const zero: LoyaltyRun = { kind: 'loyalty', sign: 'zero', amount: '0', text: '0' }
  assert.match(explicacaoDaLealdade(subir), /^Põe 2 marcadores de lealdade/)
  assert.match(explicacaoDaLealdade(descer), /^Tira X marcadores de lealdade/)
  assert.match(explicacaoDaLealdade(zero), /sem mudar a lealdade/)
  assert.equal(new Set([subir, descer, zero].map(explicacaoDaLealdade)).size, 3)
})

test('toda palavra-chave com icone na mesa tem explicacao em portugues', () => {
  // Uma forma de cada, como o Forge manda (`palavrasChave.ts`).
  const doForge = [
    'Flying', 'Menace', 'Trample', 'Deathtouch', 'Double Strike', 'First Strike', 'Infect',
    'Lifelink', 'Indestructible', 'Hexproof', 'Shroud', 'Ward {2}', 'Protection from red',
    'Reach', 'Vigilance', 'Haste', 'Defender',
  ]
  // A lista acima cobre todos os ícones: ícone novo sem exemplo quebra aqui.
  const icones = new Set(doForge.map((k) => lerPalavraChave(k)?.icon))
  assert.deepEqual(icones, new Set(ICONES_DE_PALAVRA_CHAVE))

  const explicadas = palavrasChaveExplicadas(doForge)
  assert.equal(explicadas.length, doForge.length)
  for (const entrada of explicadas) {
    assert.ok(entrada.explicacao !== null, `${entrada.nome} sem explicacao`)
  }
  // O nome é o termo em português da carta impressa, com o parâmetro.
  assert.deepEqual(
    explicadas.slice(0, 2).map((e) => e.nome),
    ['Voar', 'Ameaçar'],
  )
  assert.ok(explicadas.some((e) => e.nome === 'Ward {2}'))
  assert.ok(explicadas.some((e) => e.nome === 'Proteção contra vermelho'))
})

test('palavra-chave sem icone fica com o nome do motor; repetida aparece uma vez', () => {
  const explicadas = palavrasChaveExplicadas(['Flash', 'Flying', 'flying', 'Skibidi'])
  assert.deepEqual(
    explicadas.map((e) => e.nome),
    ['Flash', 'Voar', 'Skibidi'],
  )
  assert.match(explicadas[0]?.explicacao ?? '', /instantâneo/)
  // Desconhecida: sem explicação inventada.
  assert.equal(explicadas[2]?.explicacao, null)
})

test('simbolos da carta: custo, texto e lembrete, cada um uma vez, na ordem em que aparecem', () => {
  const carta = {
    manaCost: '{2}{G}{G}',
    oracleText: 'Vigilance\n{T}: Add {G}. ({G/W/P} can be paid with either {G}, {W}, or 2 life.)\n{1}, {Q}: Draw a card.',
  }
  const chaves = simbolosDaCarta(carta).map((s) => s.chave)
  assert.deepEqual(chaves, ['generico', 'mana:G', 'tap', 'phyrexianHybrid:G/W', 'mana:W', 'untap'])
})

test('simbolos da carta: lealdade de planeswalker entra, um por sinal', () => {
  const carta = { manaCost: '{3}{U}', oracleText: '+1: Draw a card.\n−2: Return target creature.\n−7: You get an emblem.' }
  const chaves = simbolosDaCarta(carta).map((s) => s.chave)
  assert.deepEqual(chaves, ['generico', 'mana:U', 'lealdade:up', 'lealdade:down'])
})

test('simbolos da carta: sem custo e sem texto nao ha nada a explicar', () => {
  assert.deepEqual(simbolosDaCarta({ manaCost: null, oracleText: null }), [])
  assert.deepEqual(simbolosDaCarta({ manaCost: '', oracleText: '' }), [])
})
