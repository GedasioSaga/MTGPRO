import assert from 'node:assert/strict'
import { test } from 'node:test'

import {
  CHAVE_DA_VISTA,
  LARGURA_MINIMA_DA_CARTA,
  VISTA_PADRAO,
  armazenamentoDoNavegador,
  gravarVista,
  lerVista,
  normalizarVista,
} from './modoDoCatalogo.ts'
import type { Armazenamento } from './modoDoCatalogo.ts'

/** Armazenamento em memória, com o mesmo contrato de `Storage`. */
function memoria(inicial: Record<string, string> = {}): Armazenamento & { dados: Record<string, string> } {
  const dados = { ...inicial }
  return {
    dados,
    getItem: (chave) => (chave in dados ? (dados[chave] ?? null) : null),
    setItem: (chave, valor) => {
      dados[chave] = valor
    },
  }
}

/** O que o navegador faz em janela anônima com cota zero ou dados bloqueados. */
const QUEBRADO: Armazenamento = {
  getItem: () => {
    throw new Error('SecurityError')
  },
  setItem: () => {
    throw new Error('QuotaExceededError')
  },
}

test('sem armazenamento, o padrão é a lista no zoom M', () => {
  assert.deepEqual(VISTA_PADRAO, { modo: 'lista', zoom: 'm' })
  assert.deepEqual(lerVista(null), VISTA_PADRAO)
  assert.deepEqual(lerVista(memoria()), VISTA_PADRAO)
})

test('o que se grava é o que se lê de volta, como depois de recarregar', () => {
  const armazenamento = memoria()
  assert.equal(gravarVista(armazenamento, { modo: 'cartas', zoom: 'g' }), true)
  assert.deepEqual(lerVista(armazenamento), { modo: 'cartas', zoom: 'g' })
  assert.equal(gravarVista(armazenamento, { modo: 'lista', zoom: 'p' }), true)
  assert.deepEqual(lerVista(armazenamento), { modo: 'lista', zoom: 'p' })
})

test('armazenamento que lança não derruba a tela: lê o padrão e grava false', () => {
  assert.deepEqual(lerVista(QUEBRADO), VISTA_PADRAO)
  assert.equal(gravarVista(QUEBRADO, { modo: 'cartas', zoom: 'm' }), false)
  assert.equal(gravarVista(null, { modo: 'cartas', zoom: 'm' }), false)
})

test('JSON quebrado ou de outro formato cai no padrão', () => {
  for (const bruto of ['{', 'null', '[]', '"cartas"', '42', '']) {
    assert.deepEqual(lerVista(memoria({ [CHAVE_DA_VISTA]: bruto })), VISTA_PADRAO, `bruto: ${bruto}`)
  }
})

test('campo inválido cai no padrão sozinho, sem apagar o vizinho certo', () => {
  assert.deepEqual(normalizarVista({ modo: 'cartas', zoom: 'xg' }), { modo: 'cartas', zoom: 'm' })
  assert.deepEqual(normalizarVista({ modo: 'grade', zoom: 'g' }), { modo: 'lista', zoom: 'g' })
  assert.deepEqual(normalizarVista({ modo: 'CARTAS', zoom: 'G' }), VISTA_PADRAO)
  assert.deepEqual(normalizarVista({}), VISTA_PADRAO)
})

test('o padrão devolvido é cópia: mexer nele não muda o próximo', () => {
  const lida = lerVista(null)
  lida.modo = 'cartas'
  assert.deepEqual(lerVista(null), { modo: 'lista', zoom: 'm' })
})

test('grava só modo e zoom, sem carregar campo estranho junto', () => {
  const armazenamento = memoria()
  const comLixo = { modo: 'cartas', zoom: 'p', extra: 'x' } as unknown as Parameters<typeof gravarVista>[1]
  gravarVista(armazenamento, comLixo)
  assert.deepEqual(JSON.parse(armazenamento.dados[CHAVE_DA_VISTA] ?? 'null'), { modo: 'cartas', zoom: 'p' })
})

/** Colunas que `repeat(auto-fill, minmax(min, 1fr))` cria numa largura dada. */
function colunas(largura: number, minimo: number, vao: number): number {
  return Math.max(1, Math.floor((largura + vao) / (minimo + vao)))
}

test('zoom: M dá 3 por linha no painel de 1600 e de 1920, e cada zoom muda a grade em 1280', () => {
  const VAO = 10
  const { p, m, g } = LARGURA_MINIMA_DA_CARTA
  assert.ok(p < m && m < g, 'P < M < G')
  // Larguras do conteúdo da grade medidas no navegador (ver o comentário da constante).
  assert.equal(colunas(422, m, VAO), 3, 'M em 1600')
  assert.equal(colunas(518, m, VAO), 3, 'M em 1920')
  const em1280 = [p, m, g].map((minimo) => colunas(326, minimo, VAO))
  assert.deepEqual(em1280, [3, 2, 1], 'P / M / G em 1280')
  const em1600 = [p, m, g].map((minimo) => colunas(422, minimo, VAO))
  assert.deepEqual(em1600, [4, 3, 2], 'P / M / G em 1600')
})

test('fora do navegador não há armazenamento, e pedir não lança', () => {
  assert.equal(armazenamentoDoNavegador(), null)
})
