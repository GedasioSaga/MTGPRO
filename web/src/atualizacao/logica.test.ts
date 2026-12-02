import assert from 'node:assert/strict'
import { test } from 'node:test'

import {
  MENSAGEM_EM_PARTIDA,
  MENSAGEM_SEM_CONEXAO,
  botaoOcupado,
  decidirDepoisDaProcura,
  decidirDepoisDoDownload,
  faseInicial,
  novaMemoriaDaAbertura,
  percentualBaixado,
  textoEmDia,
} from './logica.ts'
import type { ResultadoDaProcura } from './logica.ts'

const NOVA = { versao: '0.3.0', notas: '  Mesa mais rápida.\n' }

function procura(parcial: Partial<ResultadoDaProcura>): ResultadoDaProcura {
  return {
    origem: 'abertura',
    emPartida: false,
    adiadaNestaAbertura: false,
    achada: null,
    versaoAtual: '0.2.0',
    falhou: false,
    ...parcial,
  }
}

test('abertura com versão nova pergunta, com as notas aparadas', () => {
  assert.deepEqual(decidirDepoisDaProcura(procura({ achada: NOVA })), {
    tipo: 'disponivel',
    versao: '0.3.0',
    notas: 'Mesa mais rápida.',
  })
})

test('abertura em silêncio: sem internet, em dia ou em partida não vira aviso', () => {
  assert.deepEqual(decidirDepoisDaProcura(procura({ falhou: true })), { tipo: 'parado' })
  assert.deepEqual(decidirDepoisDaProcura(procura({ achada: null })), { tipo: 'parado' })
  assert.deepEqual(decidirDepoisDaProcura(procura({ achada: NOVA, emPartida: true })), { tipo: 'parado' })
})

test('"Depois" cala a procura sozinha, mas o botão pergunta de novo', () => {
  assert.deepEqual(decidirDepoisDaProcura(procura({ achada: NOVA, adiadaNestaAbertura: true })), { tipo: 'parado' })
  const peloBotao = decidirDepoisDaProcura(procura({ origem: 'botao', achada: NOVA, adiadaNestaAbertura: true }))
  assert.equal(peloBotao.tipo, 'disponivel')
})

test('pelo botão, toda resposta vira frase', () => {
  assert.deepEqual(decidirDepoisDaProcura(procura({ origem: 'botao' })), { tipo: 'em-dia', versaoAtual: '0.2.0' })
  assert.deepEqual(decidirDepoisDaProcura(procura({ origem: 'botao', falhou: true })), {
    tipo: 'aviso',
    mensagem: MENSAGEM_SEM_CONEXAO,
  })
  // Partida em curso ganha de tudo, até de versão nova achada.
  assert.deepEqual(decidirDepoisDaProcura(procura({ origem: 'botao', achada: NOVA, emPartida: true })), {
    tipo: 'aviso',
    mensagem: MENSAGEM_EM_PARTIDA,
  })
})

test('download que termina com o menu fora da tela espera, sem instalar', () => {
  const baixada = { versao: '0.3.0', notas: 'x' }
  assert.deepEqual(decidirDepoisDoDownload(baixada, true), { tipo: 'instalando', versao: '0.3.0' })
  assert.deepEqual(decidirDepoisDoDownload(baixada, false), { tipo: 'baixada', versao: '0.3.0', notas: 'x' })
})

test('o menu que volta reabre o aviso da versão já baixada, salvo "Depois"', () => {
  const memoria = novaMemoriaDaAbertura()
  assert.deepEqual(faseInicial(memoria), { tipo: 'parado' })
  memoria.baixada = { versao: '0.3.0', notas: '' }
  assert.deepEqual(faseInicial(memoria), { tipo: 'baixada', versao: '0.3.0', notas: '' })
  memoria.adiada = true
  assert.deepEqual(faseInicial(memoria), { tipo: 'parado' })
})

test('porcentagem: inteira, presa entre 0 e 100, e desconhecida sem total', () => {
  assert.equal(percentualBaixado(0, 1000), 0)
  assert.equal(percentualBaixado(999, 1000), 99, '100% só quando terminou de verdade')
  assert.equal(percentualBaixado(1000, 1000), 100)
  assert.equal(percentualBaixado(1500, 1000), 100)
  assert.equal(percentualBaixado(10, null), null)
  assert.equal(percentualBaixado(10, 0), null)
  assert.equal(percentualBaixado(10, Number.NaN), null)
})

test('textos curtos e botão travado enquanto algo corre', () => {
  assert.equal(textoEmDia('0.2.0'), 'Você está na versão mais nova (0.2.0).')
  assert.equal(textoEmDia(null), 'Você está na versão mais nova.')
  assert.equal(botaoOcupado({ tipo: 'procurando' }), true)
  assert.equal(botaoOcupado({ tipo: 'baixando', versao: '1', notas: '', percentual: 3 }), true)
  assert.equal(botaoOcupado({ tipo: 'instalando', versao: '1' }), true)
  assert.equal(botaoOcupado({ tipo: 'em-dia', versaoAtual: null }), false)
  assert.equal(botaoOcupado({ tipo: 'baixada', versao: '1', notas: '' }), false)
})
