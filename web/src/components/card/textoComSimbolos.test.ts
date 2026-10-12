import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { test } from 'node:test'

import { parseInlineRuns, parseRulesText } from './cardVisuals.ts'
import type { LoyaltyRun, LoyaltySign, TextRun } from './cardVisuals.ts'
import { classeDaLealdade, rotuloDaLealdade } from './simbolos.ts'

// A parte pura de `TextoComSimbolos.tsx`: o que vira símbolo, o que vira
// lembrete e qual escudo de lealdade a fonte desenha.

const CSS_DA_FONTE = readFileSync(
  new URL('../../../node_modules/mana-font/css/mana.css', import.meta.url),
  'utf8',
)

/**
 * O número que a fonte escreve dentro do escudo. A regra com as duas classes
 * (`.ms-loyalty-up.ms-loyalty-1::after`) ganha da que só tem o número
 * (`.ms-loyalty-0::after`), igual à cascata do navegador.
 */
function numeroDesenhado(classes: string): string | null {
  const [forma, numero] = classes.split(' ')
  const conteudo = (seletor: string): string | null => {
    const regra = new RegExp(`${seletor}::after\\s*\\{\\s*content:\\s*"([^"]*)"`).exec(CSS_DA_FONTE)
    return regra === null ? null : regra[1]
  }
  return conteudo(`\\.${forma}\\.${numero}`) ?? conteudo(`(?:^|\\n)\\.${numero}`)
}

function escudoExiste(classes: string): boolean {
  const forma = classes.split(' ')[0]
  return new RegExp(`\\.${forma}::before\\s*\\{`).test(CSS_DA_FONTE)
}

function lealdade(sign: LoyaltySign, amount: string, text: string): LoyaltyRun {
  return { kind: 'loyalty', sign, amount, text }
}

test('custo de habilidade vira símbolos e o resto continua texto', () => {
  assert.deepEqual(parseRulesText('{1}{B}{R}: Creatures you control get +2/+0.'), [
    [
      { kind: 'symbol', token: { kind: 'generic', text: '1' } },
      { kind: 'symbol', token: { kind: 'color', color: 'B' } },
      { kind: 'symbol', token: { kind: 'color', color: 'R' } },
      { kind: 'plain', text: ': Creatures you control get +2/+0.' },
    ],
  ])
})

test('lembrete leva os próprios símbolos, com os parênteses', () => {
  const [linha] = parseRulesText('Ward {2} ({G/W/P} can be paid with either {G}, {W}, or 2 life.)')
  const esperado: TextRun[] = [
    { kind: 'plain', text: 'Ward ' },
    { kind: 'symbol', token: { kind: 'generic', text: '2' } },
    { kind: 'plain', text: ' ' },
    {
      kind: 'reminder',
      runs: [
        { kind: 'plain', text: '(' },
        { kind: 'symbol', token: { kind: 'phyrexianHybrid', a: 'G', b: 'W' } },
        { kind: 'plain', text: ' can be paid with either ' },
        { kind: 'symbol', token: { kind: 'color', color: 'G' } },
        { kind: 'plain', text: ', ' },
        { kind: 'symbol', token: { kind: 'color', color: 'W' } },
        { kind: 'plain', text: ', or 2 life.)' },
      ],
    },
  ]
  assert.deepEqual(linha, esperado)
})

test('lembrete sem símbolo é um trecho só', () => {
  assert.deepEqual(parseRulesText('Flying (This creature can block.)'), [
    [
      { kind: 'plain', text: 'Flying ' },
      { kind: 'reminder', runs: [{ kind: 'plain', text: '(This creature can block.)' }] },
    ],
  ])
})

test('cada linha do texto é uma linha de trechos', () => {
  const linhas = parseRulesText('Flying\n{T}: Add {C}.\n')
  assert.equal(linhas.length, 3)
  assert.deepEqual(linhas[0], [{ kind: 'plain', text: 'Flying' }])
  assert.deepEqual(linhas[1][0], { kind: 'symbol', token: { kind: 'tap' } })
  assert.deepEqual(linhas[2], [])
})

test('texto vazio e chave ou parêntese sem par continuam texto', () => {
  assert.deepEqual(parseRulesText(''), [[]])
  assert.deepEqual(parseRulesText('custo {2 sem fechar (e lembrete'), [
    [{ kind: 'plain', text: 'custo {2 sem fechar (e lembrete' }],
  ])
})

test('lealdade no começo da linha: subida, descida com qualquer traço, zero e X', () => {
  const casos: [string, LoyaltyRun][] = [
    ['+1: Draw a card.', lealdade('up', '1', '+1')],
    ['−2: Destroy target creature.', lealdade('down', '2', '−2')],
    ['-3: Exile it.', lealdade('down', '3', '-3')],
    ['–7: Win.', lealdade('down', '7', '–7')],
    ['0: Untap it.', lealdade('zero', '0', '0')],
    ['−X: Deal X damage.', lealdade('down', 'X', '−X')],
    ['+25: Big.', lealdade('up', '25', '+25')],
  ]
  for (const [texto, esperado] of casos) {
    const [linha] = parseRulesText(texto)
    assert.deepEqual(linha[0], esperado, texto)
    // Os dois-pontos ficam no texto, logo depois do escudo, como na carta.
    assert.equal(linha[1].kind, 'plain', texto)
    assert.ok(linha[1].kind === 'plain' && linha[1].text.startsWith(':'), texto)
  }
})

test('lealdade seguida de custo em chaves e lembrete', () => {
  assert.deepEqual(parseRulesText('+1: Add {R}. (Mana burns.)'), [
    [
      lealdade('up', '1', '+1'),
      { kind: 'plain', text: ': Add ' },
      { kind: 'symbol', token: { kind: 'color', color: 'R' } },
      { kind: 'plain', text: '. ' },
      { kind: 'reminder', runs: [{ kind: 'plain', text: '(Mana burns.)' }] },
    ],
  ])
})

test('o que parece lealdade e não é continua texto', () => {
  for (const texto of ['+1/+1 counter on it.', '3: nada impresso assim', 'Tap: +1: no meio', ' +1: com espaço']) {
    const [linha] = parseRulesText(texto)
    assert.ok(linha.every((run) => run.kind !== 'loyalty'), texto)
  }
})

test('parseInlineRuns só olha chaves', () => {
  assert.deepEqual(parseInlineRuns('(pague {W})'), [
    { kind: 'plain', text: '(pague ' },
    { kind: 'symbol', token: { kind: 'color', color: 'W' } },
    { kind: 'plain', text: ')' },
  ])
})

test('escudo de subida: cada classe existe e a fonte escreve o número certo', () => {
  const numeros = [...Array.from({ length: 20 }, (_, i) => String(i + 1)), '25', 'X']
  for (const n of numeros) {
    const classe = classeDaLealdade(lealdade('up', n, `+${n}`))
    if (n === '11') {
      // O CSS do pacote escreve "+10" no 11 de subida; cai no texto.
      assert.equal(numeroDesenhado('ms-loyalty-up ms-loyalty-11'), '+10')
      assert.equal(classe, null)
      continue
    }
    assert.equal(classe, `ms-loyalty-up ms-loyalty-${n.toLowerCase()}`, n)
    assert.ok(escudoExiste(classe), n)
    assert.equal(numeroDesenhado(classe), `+${n}`, n)
  }
})

test('escudo de descida: cada classe existe e a fonte escreve o número certo', () => {
  const numeros = [...Array.from({ length: 20 }, (_, i) => String(i + 1)), '25', 'X']
  for (const n of numeros) {
    const classe = classeDaLealdade(lealdade('down', n, `−${n}`))
    assert.equal(classe, `ms-loyalty-down ms-loyalty-${n.toLowerCase()}`, n)
    assert.ok(escudoExiste(classe), n)
    assert.equal(numeroDesenhado(classe), `-${n}`, n)
  }
})

test('escudo do zero', () => {
  const classe = classeDaLealdade(lealdade('zero', '0', '0'))
  assert.equal(classe, 'ms-loyalty-zero ms-loyalty-0')
  assert.ok(escudoExiste(classe))
  assert.equal(numeroDesenhado(classe), '0')
})

test('número sem escudo na fonte cai no texto', () => {
  assert.equal(classeDaLealdade(lealdade('up', '21', '+21')), null)
  assert.equal(classeDaLealdade(lealdade('up', '0', '+0')), null)
  assert.equal(classeDaLealdade(lealdade('down', '0', '-0')), null)
  assert.equal(classeDaLealdade(lealdade('down', '30', '-30')), null)
  assert.equal(classeDaLealdade(lealdade('zero', '5', '5')), null)
})

test('rótulo da lealdade para leitor de tela', () => {
  assert.equal(rotuloDaLealdade(lealdade('up', '1', '+1')), 'lealdade +1')
  assert.equal(rotuloDaLealdade(lealdade('down', '2', '-2')), 'lealdade −2')
  assert.equal(rotuloDaLealdade(lealdade('zero', '0', '0')), 'lealdade 0')
})
