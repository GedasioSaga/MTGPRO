import assert from 'node:assert/strict'
import { test } from 'node:test'

import type { Baralho } from './deckModel.ts'
import {
  CHAVE_DE_RESGATE,
  apagarBaralho,
  listarBaralhos,
  marcarFavorito,
  salvarBaralho,
} from './deckStorage.ts'
import type { Armazenamento } from './deckStorage.ts'

const CHAVE = 'mtgpro.baralhos.v1'

function memoria(inicial: Record<string, string> = {}): Armazenamento & { dados: Record<string, string> } {
  const dados = { ...inicial }
  return {
    dados,
    getItem: (chave) => dados[chave] ?? null,
    setItem: (chave, valor) => {
      dados[chave] = valor
    },
  }
}

function baralho(id: string, atualizadoEm: string, extra: Partial<Baralho> = {}): Baralho {
  return { id, nome: id, formato: 'modern', principal: [], reserva: [], comandante: null, atualizadoEm, ...extra }
}

test('favoritos primeiro, depois o mais recente', () => {
  const m = memoria()
  salvarBaralho(baralho('velho', '2026-01-01T00:00:00Z'), m)
  salvarBaralho(baralho('novo', '2026-10-01T00:00:00Z'), m)
  salvarBaralho(baralho('estrela', '2025-01-01T00:00:00Z'), m)
  marcarFavorito('estrela', true, m)
  assert.deepEqual(listarBaralhos(m).map((b) => b.id), ['estrela', 'novo', 'velho'])
})

test('favoritar não mexe na data, e salvar do editor não apaga a estrela', () => {
  const m = memoria()
  salvarBaralho(baralho('a', '2026-01-01T00:00:00Z'), m)
  marcarFavorito('a', true, m)
  assert.equal(listarBaralhos(m)[0].atualizadoEm, '2026-01-01T00:00:00Z')
  salvarBaralho(baralho('a', '2026-02-01T00:00:00Z', { favorito: false }), m)
  assert.equal(listarBaralhos(m)[0].favorito, true)
})

test('capa escolhida volta da leitura', () => {
  const m = memoria()
  salvarBaralho(baralho('a', '2026-01-01T00:00:00Z', { capa: 'lightning bolt' }), m)
  assert.equal(listarBaralhos(m)[0].capa, 'lightning bolt')
})

test('baralho que a leitura não entende sobrevive à próxima gravação', () => {
  const estranho = { versao: 99, coisa: 'de uma versão futura' }
  const m = memoria({ [CHAVE]: JSON.stringify({ estranho }) })
  salvarBaralho(baralho('a', '2026-01-01T00:00:00Z'), m)
  apagarBaralho('nenhum', m)
  const cru = JSON.parse(m.dados[CHAVE]) as Record<string, unknown>
  assert.deepEqual(cru.estranho, estranho)
  assert.deepEqual(listarBaralhos(m).map((b) => b.id), ['a'])
})

test('JSON ilegível vai para o resgate antes de ser substituído', () => {
  const m = memoria({ [CHAVE]: '{isto não é json' })
  assert.deepEqual(listarBaralhos(m), [])
  assert.equal(salvarBaralho(baralho('a', '2026-01-01T00:00:00Z'), m).ok, true)
  assert.equal(m.dados[CHAVE_DE_RESGATE], '{isto não é json')
})

test('sem armazenamento, gravar devolve erro em vez de lançar', () => {
  const resultado = salvarBaralho(baralho('a', '2026-01-01T00:00:00Z'), null)
  assert.equal(resultado.ok, false)
  assert.deepEqual(listarBaralhos(null), [])
})
