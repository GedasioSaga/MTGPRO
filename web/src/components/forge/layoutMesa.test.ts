/**
 * Faixas de oponente (pedido de 12/10/2026) e a persistência do layout por
 * tamanho de mesa, com a migração do `mtgpro.dock.v1`.
 */

import assert from 'node:assert/strict'
import { test } from 'node:test'

import type { DockLayout, DocId } from './layout.ts'
import {
  CELULA_SEGUNDA_FAIXA,
  DEFAULT_MATCH_LAYOUT,
  faixasDeOponente,
  layoutIsSound,
  reconciliarAssentos,
  seatLayout,
} from './layout.ts'
import type { Armazem } from './layoutSalvo.ts'
import { CHAVE_V1, chaveDaMesa, layoutInicialDaMesa, layoutPadraoDaMesa, lerLayout } from './layoutSalvo.ts'

function celula(layout: DockLayout, id: string) {
  const c = layout.find((x) => x.id === id)
  assert.ok(c, `célula ${id} deveria existir`)
  return c
}

function ondeEsta(layout: DockLayout, doc: DocId): string | undefined {
  return layout.find((c) => c.docs.includes(doc))?.id
}

function armazem(inicial: Record<string, string> = {}): Armazem & { dados: Map<string, string> } {
  const dados = new Map(Object.entries(inicial))
  return {
    dados,
    getItem: (k) => dados.get(k) ?? null,
    setItem: (k, v) => void dados.set(k, v),
    removeItem: (k) => void dados.delete(k),
  }
}

// ---------------------------------------------------------------------------
// Distribuição
// ---------------------------------------------------------------------------

test('um oponente por faixa; o excedente vira aba na faixa de cima', () => {
  assert.deepEqual(faixasDeOponente([1]), [[1]])
  assert.deepEqual(faixasDeOponente([1, 2]), [[1], [2]])
  assert.deepEqual(faixasDeOponente([1, 2, 3]), [[1, 2], [3]])
})

// ---------------------------------------------------------------------------
// seatLayout
// ---------------------------------------------------------------------------

test('duelo continua idêntico ao padrão do match.xml', () => {
  assert.deepEqual(seatLayout(DEFAULT_MATCH_LAYOUT, [0, 1]), DEFAULT_MATCH_LAYOUT)
})

test('três jogadores: duas faixas de oponente e a sua, em terços iguais da coluna do meio', () => {
  const l = seatLayout(DEFAULT_MATCH_LAYOUT, [0, 1, 2])
  assert.equal(layoutIsSound(l), true)
  assert.deepEqual(celula(l, 'c-field-top').docs, ['FIELD_1'])
  assert.deepEqual(celula(l, CELULA_SEGUNDA_FAIXA).docs, ['FIELD_2'])
  assert.deepEqual(celula(l, 'c-field-bottom').docs, ['FIELD_0'])
  const terco = 0.732 / 3
  for (const [id, y] of [['c-field-top', 0], [CELULA_SEGUNDA_FAIXA, terco], ['c-field-bottom', 2 * terco]] as const) {
    const r = celula(l, id).rect
    assert.ok(Math.abs(r.y - y) < 1e-9, `${id} começa em ${y}`)
    assert.ok(Math.abs(r.h - terco) < 1e-9, `${id} tem um terço`)
    assert.equal(r.x, 0.2)
    assert.equal(r.w, 0.6)
  }
  // A mão e as colunas laterais não se mexem.
  assert.deepEqual(celula(l, 'c-hand'), celula(DEFAULT_MATCH_LAYOUT, 'c-hand'))
  assert.deepEqual(celula(l, 'c-message'), celula(DEFAULT_MATCH_LAYOUT, 'c-message'))
})

test('quatro jogadores: a faixa de cima tem DUAS abas, a segunda uma, e ninguém some', () => {
  const l = seatLayout(DEFAULT_MATCH_LAYOUT, [0, 1, 2, 3])
  assert.equal(layoutIsSound(l), true)
  assert.deepEqual(celula(l, 'c-field-top').docs, ['FIELD_1', 'FIELD_2'])
  assert.equal(celula(l, 'c-field-top').active, 'FIELD_1')
  assert.deepEqual(celula(l, CELULA_SEGUNDA_FAIXA).docs, ['FIELD_3'])
  assert.deepEqual(celula(l, 'c-field-bottom').docs, ['FIELD_0'])
})

test('ordem de turno rotacionada: com o local no assento 2 as faixas seguem o turno, não o id', () => {
  const l = seatLayout(DEFAULT_MATCH_LAYOUT, [2, 3, 0, 1])
  // O padrão escreve o local como assento 0; com o local no 2, o campo e a mão
  // de baixo passam a ser do 2, e os oponentes 3, 0, 1 sobem em ordem de turno.
  assert.equal(ondeEsta(l, 'FIELD_2'), 'c-field-bottom')
  assert.equal(ondeEsta(l, 'HAND_2'), 'c-hand')
  assert.deepEqual(celula(l, 'c-field-top').docs, ['FIELD_3', 'FIELD_0'])
  assert.deepEqual(celula(l, CELULA_SEGUNDA_FAIXA).docs, ['FIELD_1'])
  assert.equal(layoutIsSound(l), true)
})

test('coluna desmontada pelo usuário: a célula do oponente é dividida ao meio, o resto fica', () => {
  // O usuário pôs o próprio campo na coluna da direita (fora de baixo do oponente).
  const meu: DockLayout = DEFAULT_MATCH_LAYOUT.map((c) => {
    if (c.id === 'c-field-bottom') return { ...c, docs: ['CARD_DETAIL'], active: 'CARD_DETAIL' }
    if (c.id === 'c-detail') return { ...c, docs: ['FIELD_0'], active: 'FIELD_0' }
    return c
  })
  const l = seatLayout(meu, [0, 1, 2])
  assert.equal(layoutIsSound(l), true)
  const topo = celula(l, 'c-field-top').rect
  const segunda = celula(l, CELULA_SEGUNDA_FAIXA).rect
  assert.ok(Math.abs(topo.h - 0.182) < 1e-9)
  assert.ok(Math.abs(segunda.y - 0.182) < 1e-9)
  assert.deepEqual(celula(l, 'c-field-bottom'), celula(meu, 'c-field-bottom'))
})

// ---------------------------------------------------------------------------
// reconciliarAssentos
// ---------------------------------------------------------------------------

test('layout de quatro aberto numa mesa de três: o quarto assento sai e não sobra buraco', () => {
  const quatro = seatLayout(DEFAULT_MATCH_LAYOUT, [0, 1, 2, 3])
  const r = reconciliarAssentos(quatro, [0, 1, 2])
  assert.ok(r)
  assert.equal(ondeEsta(r, 'FIELD_3'), undefined)
  assert.equal(ondeEsta(r, 'FIELD_1'), 'c-field-top')
  assert.equal(layoutIsSound(r), true)
})

test('o defeito de 12/10/2026: layout de duelo numa mesa de quatro não esconde ninguém', () => {
  const r = reconciliarAssentos(DEFAULT_MATCH_LAYOUT, [0, 1, 2, 3])
  assert.ok(r)
  for (const d of ['FIELD_1', 'FIELD_2', 'FIELD_3'] as const) assert.ok(ondeEsta(r, d), `${d} tem que estar em alguma célula`)
})

test('aba desconhecida e aba repetida saem; painel novo que falta entra junto dos vizinhos', () => {
  const sujo = DEFAULT_MATCH_LAYOUT.map((c) => {
    if (c.id === 'c-reports') {
      const docs = ['REPORT_STACK', 'REPORT_COMBAT', 'REPORT_LOG', 'REPORT_DEPENDENCIES', 'PAINEL_QUE_SUMIU'] as DocId[]
      return { ...c, docs }
    }
    if (c.id === 'c-dock') return { ...c, docs: ['BUTTON_DOCK', 'REPORT_LOG'] as DocId[] }
    return c
  })
  const r = reconciliarAssentos(sujo, [0, 1])
  assert.ok(r)
  assert.deepEqual(celula(r, 'c-dock').docs, ['BUTTON_DOCK'])
  assert.ok(celula(r, 'c-reports').docs.includes('REPORT_STATS'), 'REPORT_STATS volta para junto da Pilha')
  assert.equal(r.flatMap((c) => c.docs).includes('PAINEL_QUE_SUMIU' as DocId), false)
})

test('sem o seu campo não tem conserto', () => {
  const semCampo = DEFAULT_MATCH_LAYOUT.map((c) =>
    c.id === 'c-field-bottom' ? { ...c, docs: ['FIELD_3'] as DocId[], active: 'FIELD_3' as DocId } : c,
  )
  assert.equal(reconciliarAssentos(semCampo, [0, 1]), null)
})

// ---------------------------------------------------------------------------
// Persistência e migração
// ---------------------------------------------------------------------------

test('JSON quebrado, forma errada ou geometria furada não viram layout', () => {
  assert.equal(lerLayout('{'), null)
  assert.equal(lerLayout('{"a":1}'), null)
  assert.equal(lerLayout(JSON.stringify([{ id: 'x', rect: { x: 0, y: 0, w: 0.5, h: 1 }, docs: ['FIELD_0'], active: 'FIELD_0' }])), null)
  assert.deepEqual(lerLayout(JSON.stringify(DEFAULT_MATCH_LAYOUT)), DEFAULT_MATCH_LAYOUT)
})

test('sem nada salvo: duelo abre no padrão, mesa de quatro abre com as faixas', () => {
  assert.deepEqual(layoutInicialDaMesa(armazem(), [0, 1]), DEFAULT_MATCH_LAYOUT)
  assert.deepEqual(layoutInicialDaMesa(armazem(), [0, 1, 2, 3]), layoutPadraoDaMesa([0, 1, 2, 3]))
})

test('v1 salvo num duelo vira o layout de duelo, e a mesa de quatro herda as larguras dele', () => {
  // O usuário alargou a coluna da esquerda para 0.25 no duelo.
  const alargado: DockLayout = DEFAULT_MATCH_LAYOUT.map((c) => {
    if (c.rect.x === 0) return { ...c, rect: { ...c.rect, w: 0.25 } }
    if (c.rect.x === 0.2) return { ...c, rect: { ...c.rect, x: 0.25, w: 0.55 } }
    return c
  })
  const a = armazem({ [CHAVE_V1]: JSON.stringify(alargado) })

  const duelo = layoutInicialDaMesa(a, [0, 1])
  assert.deepEqual(duelo, alargado)
  assert.ok(a.dados.has(chaveDaMesa(2)), 'a migração grava o mesa2')
  assert.ok(a.dados.has(CHAVE_V1), 'o v1 fica, para uma versão anterior aberta depois')

  const quatro = layoutInicialDaMesa(a, [0, 1, 2, 3])
  assert.equal(celula(quatro, 'c-reports').rect.w, 0.25)
  assert.equal(celula(quatro, CELULA_SEGUNDA_FAIXA).rect.x, 0.25)
  assert.deepEqual(celula(quatro, 'c-field-top').docs, ['FIELD_1', 'FIELD_2'])
})

test('v1 salvo numa mesa de quatro (abas FIELD_2/FIELD_3 junto do FIELD_1) migra limpo para o duelo', () => {
  const v1QuatroAbas = DEFAULT_MATCH_LAYOUT.map((c) =>
    c.id === 'c-field-top' ? { ...c, docs: ['FIELD_1', 'FIELD_2', 'FIELD_3'] as DocId[] } : c,
  )
  const a = armazem({ [CHAVE_V1]: JSON.stringify(v1QuatroAbas) })
  const duelo = layoutInicialDaMesa(a, [0, 1])
  assert.deepEqual(celula(duelo, 'c-field-top').docs, ['FIELD_1'])
})

test('layout salvo da própria mesa ganha do derivado, e um quebrado cai no padrão', () => {
  const tres = seatLayout(DEFAULT_MATCH_LAYOUT, [0, 1, 2])
  const mexido = tres.map((c) => (c.id === 'c-field-top' ? { ...c, active: 'FIELD_1' as DocId } : c))
  const a = armazem({ [chaveDaMesa(3)]: JSON.stringify(mexido) })
  assert.deepEqual(layoutInicialDaMesa(a, [0, 1, 2]), mexido)

  const b = armazem({ [chaveDaMesa(3)]: '[{"lixo":true}]' })
  assert.deepEqual(layoutInicialDaMesa(b, [0, 1, 2]), layoutPadraoDaMesa([0, 1, 2]))
})

test('armazenamento que explode ao ler não derruba a mesa', () => {
  const quebrado: Armazem = {
    getItem: () => {
      throw new Error('SecurityError')
    },
    setItem: () => {
      throw new Error('QuotaExceeded')
    },
    removeItem: () => {},
  }
  assert.deepEqual(layoutInicialDaMesa(quebrado, [0, 1, 2]), layoutPadraoDaMesa([0, 1, 2]))
})
