import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { test } from 'node:test'

import { parseManaCost, parseManaSymbol } from './cardVisuals.ts'
import type { ManaColor, ManaToken } from './cardVisuals.ts'
import { classeDoSimbolo, rotuloDoSimbolo, simboloSemDisco, textoDoSimbolo } from './simbolos.ts'

// A fonte vem do npm, então a lista de classes que EXISTEM é a do CSS
// instalado. Classe inventada (`ms-uw` no lugar de `ms-wu`) não quebra nada no
// build: só desenha um disco vazio na tela. Este teste é o único que pega.
const CSS_DA_FONTE = readFileSync(
  new URL('../../../node_modules/mana-font/css/mana.css', import.meta.url),
  'utf8',
)

/** Nome de classe só tem `[a-z0-9-]`, então entra no regex sem escapar. */
function existeNaFonte(classe: string): boolean {
  return new RegExp(`\\.${classe}(?![\\w-])`).test(CSS_DA_FONTE)
}

function classeConferida(token: ManaToken): string | null {
  const classe = classeDoSimbolo(token)
  if (classe !== null) assert.ok(existeNaFonte(classe), `${classe} não existe em mana.css`)
  return classe
}

const CORES: ManaColor[] = ['W', 'U', 'B', 'R', 'G']

test('cada cor vira o símbolo da cor', () => {
  assert.deepEqual(
    CORES.map((color) => classeConferida({ kind: 'color', color })),
    ['ms-w', 'ms-u', 'ms-b', 'ms-r', 'ms-g'],
  )
})

test('genérico de 0 a 20 tem glifo; acima disso cai no texto', () => {
  for (let n = 0; n <= 20; n += 1) {
    assert.equal(classeConferida({ kind: 'generic', text: String(n) }), `ms-${n}`)
  }
  assert.equal(classeDoSimbolo({ kind: 'generic', text: '21' }), null)
  assert.equal(classeDoSimbolo({ kind: 'generic', text: '100' }), null)
})

test('meio e infinito são genéricos com glifo próprio', () => {
  assert.equal(classeConferida(parseManaSymbol('½')), 'ms-1-2')
  assert.equal(classeConferida(parseManaSymbol('∞')), 'ms-infinity')
})

test('símbolos fixos', () => {
  assert.equal(classeConferida({ kind: 'colorless' }), 'ms-c')
  assert.equal(classeConferida({ kind: 'snow' }), 'ms-s')
  assert.equal(classeConferida({ kind: 'tap' }), 'ms-tap')
  assert.equal(classeConferida({ kind: 'untap' }), 'ms-untap')
  assert.equal(classeConferida({ kind: 'energy' }), 'ms-e')
  assert.equal(classeConferida({ kind: 'chaos' }), 'ms-chaos')
  assert.equal(classeConferida({ kind: 'phyrexianGeneric' }), 'ms-p')
  for (const letter of ['X', 'Y', 'Z']) {
    assert.equal(classeConferida({ kind: 'variable', letter }), `ms-${letter.toLowerCase()}`)
  }
})

test('híbrido em qualquer ordem vira a classe que a fonte desenha', () => {
  const esperado: Record<string, string> = {
    WU: 'ms-wu',
    WB: 'ms-wb',
    UB: 'ms-ub',
    UR: 'ms-ur',
    BR: 'ms-br',
    BG: 'ms-bg',
    RW: 'ms-rw',
    RG: 'ms-rg',
    GW: 'ms-gw',
    GU: 'ms-gu',
  }
  for (const [par, classe] of Object.entries(esperado)) {
    const a = par[0] as ManaColor
    const b = par[1] as ManaColor
    assert.equal(classeConferida({ kind: 'hybrid', a, b }), classe, par)
    assert.equal(classeConferida({ kind: 'hybrid', a: b, b: a }), classe, `${b}${a}`)
  }
  assert.equal(classeDoSimbolo({ kind: 'hybrid', a: 'W', b: 'W' }), null)
})

test('phyrexiano de uma cor e híbrido phyrexiano', () => {
  assert.deepEqual(
    CORES.map((color) => classeConferida({ kind: 'phyrexian', color })),
    ['ms-wp', 'ms-up', 'ms-bp', 'ms-rp', 'ms-gp'],
  )
  assert.equal(classeConferida({ kind: 'phyrexianHybrid', a: 'W', b: 'U' }), 'ms-wup')
  assert.equal(classeConferida({ kind: 'phyrexianHybrid', a: 'U', b: 'W' }), 'ms-wup')
  assert.equal(classeConferida({ kind: 'phyrexianHybrid', a: 'G', b: 'R' }), 'ms-rgp')
})

test('mono-híbrido só tem glifo para o {2/X} impresso', () => {
  assert.deepEqual(
    CORES.map((color) => classeConferida({ kind: 'monoHybrid', generic: '2', color })),
    ['ms-2w', 'ms-2u', 'ms-2b', 'ms-2r', 'ms-2g'],
  )
  assert.equal(classeDoSimbolo({ kind: 'monoHybrid', generic: '3', color: 'W' }), null)
})

test('texto solto não tem símbolo', () => {
  assert.equal(classeDoSimbolo({ kind: 'text', text: 'HW' }), null)
})

test('só energia e caos saem sem o disco de custo', () => {
  assert.equal(simboloSemDisco({ kind: 'energy' }), true)
  assert.equal(simboloSemDisco({ kind: 'chaos' }), true)
  assert.equal(simboloSemDisco({ kind: 'tap' }), false)
  assert.equal(simboloSemDisco({ kind: 'color', color: 'W' }), false)
})

test('parser reconhece os símbolos novos', () => {
  assert.deepEqual(parseManaSymbol('E'), { kind: 'energy' })
  assert.deepEqual(parseManaSymbol('e'), { kind: 'energy' })
  assert.deepEqual(parseManaSymbol('CHAOS'), { kind: 'chaos' })
  assert.deepEqual(parseManaSymbol('P'), { kind: 'phyrexianGeneric' })
  assert.deepEqual(parseManaSymbol('½'), { kind: 'generic', text: '½' })
  assert.deepEqual(parseManaSymbol('∞'), { kind: 'generic', text: '∞' })
  assert.deepEqual(parseManaSymbol('W/U/P'), { kind: 'phyrexianHybrid', a: 'W', b: 'U' })
  assert.deepEqual(parseManaSymbol('g/u/p'), { kind: 'phyrexianHybrid', a: 'G', b: 'U' })
})

test('parser mantém o que já reconhecia', () => {
  assert.deepEqual(parseManaSymbol('W/P'), { kind: 'phyrexian', color: 'W' })
  assert.deepEqual(parseManaSymbol('2/W'), { kind: 'monoHybrid', generic: '2', color: 'W' })
  assert.deepEqual(parseManaSymbol('U/R'), { kind: 'hybrid', a: 'U', b: 'R' })
  assert.deepEqual(parseManaSymbol('T'), { kind: 'tap' })
  assert.deepEqual(parseManaSymbol('Q'), { kind: 'untap' })
  assert.deepEqual(parseManaSymbol('12'), { kind: 'generic', text: '12' })
})

test('parser deixa como texto o que não é símbolo', () => {
  assert.deepEqual(parseManaSymbol('W/U/X'), { kind: 'text', text: 'W/U/X' })
  assert.deepEqual(parseManaSymbol('C/P'), { kind: 'text', text: 'C/P' })
  assert.deepEqual(parseManaSymbol('HW'), { kind: 'text', text: 'HW' })
})

test('custo de Sauron vira três símbolos com classe', () => {
  const tokens = parseManaCost('{3}{B}{R}')
  assert.deepEqual(tokens.map(classeConferida), ['ms-3', 'ms-b', 'ms-r'])
})

test('o disco neutro escreve o que a fonte não desenha', () => {
  assert.equal(textoDoSimbolo({ kind: 'generic', text: '100' }), '100')
  assert.equal(textoDoSimbolo({ kind: 'monoHybrid', generic: '3', color: 'W' }), '3/W')
  assert.equal(textoDoSimbolo({ kind: 'text', text: 'HW' }), 'HW')
})

test('rótulo para leitor de tela', () => {
  assert.equal(rotuloDoSimbolo({ kind: 'color', color: 'B' }), 'mana B')
  assert.equal(rotuloDoSimbolo({ kind: 'tap' }), 'vire')
  assert.equal(rotuloDoSimbolo({ kind: 'energy' }), 'energia')
  assert.equal(rotuloDoSimbolo({ kind: 'phyrexianHybrid', a: 'W', b: 'U' }), 'mana phyrexiano híbrido W ou U')
  assert.equal(rotuloDoSimbolo({ kind: 'generic', text: '3' }), '3 de mana genérico')
})
