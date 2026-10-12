import assert from 'node:assert/strict'
import { test } from 'node:test'

import type { EngineStatus } from '../../net/api.ts'
import {
  MOTIVO_SEM_DETALHE,
  MOTIVO_SEM_RESPOSTA,
  NOTA_DO_FORGE,
  decidirMotor,
  podeIniciar,
  rotuloDoMotor,
  situacaoDoForge,
} from './motorDaPartida.ts'
import type { EntradaDoMotor } from './motorDaPartida.ts'

function entrada(overrides: Partial<EntradaDoMotor> = {}): EntradaDoMotor {
  return { escolhido: 'forge', forge: { tipo: 'pronto' }, ...overrides }
}

function status(overrides: Partial<EngineStatus> = {}): EngineStatus {
  return { ok: true, motivo: null, forgeCommit: null, ...overrides }
}

// ---------------------------------------------------------------------------
// Resposta de /api/engines
// ---------------------------------------------------------------------------

test('forge ok no servidor vira pronto', () => {
  assert.deepEqual(situacaoDoForge(status({ forgeCommit: '3a025af' })), { tipo: 'pronto' })
})

test('forge fora do ar carrega o motivo do servidor, sem espaco sobrando', () => {
  assert.deepEqual(situacaoDoForge(status({ ok: false, motivo: '  Java não encontrado no PATH  ' })), {
    tipo: 'indisponivel',
    motivo: 'Java não encontrado no PATH',
  })
})

test('forge fora do ar sem motivo (ausente ou em branco) ainda diz alguma coisa', () => {
  for (const motivo of [null, '', '   ']) {
    assert.deepEqual(situacaoDoForge(status({ ok: false, motivo })), {
      tipo: 'indisponivel',
      motivo: MOTIVO_SEM_DETALHE,
    })
  }
})

test('consulta que falhou conta como indisponivel', () => {
  assert.deepEqual(situacaoDoForge(null), { tipo: 'indisponivel', motivo: MOTIVO_SEM_RESPOSTA })
})

// ---------------------------------------------------------------------------
// MTGPRO: nada muda em relacao a antes do seletor
// ---------------------------------------------------------------------------

test('mtgpro libera sem nota e trava so por legalidade', () => {
  const d = decidirMotor(entrada({ escolhido: 'mtgpro' }))
  assert.equal(d.motor, 'mtgpro')
  assert.equal(d.legalidadeTrava, true)
  assert.equal(d.nota, null)
  assert.equal(podeIniciar(d, 0), true)
  assert.equal(podeIniciar(d, 1), false)
})

// ---------------------------------------------------------------------------
// Forge escolhido
// ---------------------------------------------------------------------------

test('forge libera e diz o que o modo nao confere', () => {
  const d = decidirMotor(entrada())
  assert.equal(d.motor, 'forge')
  assert.equal(d.nota, NOTA_DO_FORGE)
  assert.match(d.nota ?? '', /legalidade/)
  assert.equal(d.forgeDesabilitado, null)
  assert.equal(podeIniciar(d, 0), true)
})

test('forge nao trava por legalidade: o servidor nao confere o formato no modo forge', () => {
  const d = decidirMotor(entrada())
  assert.equal(d.legalidadeTrava, false)
  assert.equal(podeIniciar(d, 3), true)
})

test('forge ja nao fala em commander nem em mesa de duelo: a fase 4 joga as duas', () => {
  // A decisão nem recebe mais formato e assentos: quem limita jogadores é o
  // formato, igual para os dois motores. Commander de 4 com o Forge sai livre.
  const d = decidirMotor(entrada())
  assert.doesNotMatch(d.nota ?? '', /Commander|duelo|em breve/)
  assert.equal(podeIniciar(d, 0), true)
})

test('forge ainda consultando nao trava: quem julga e o servidor', () => {
  const d = decidirMotor(entrada({ forge: { tipo: 'consultando' } }))
  assert.equal(d.motor, 'forge')
  assert.equal(d.forgeDesabilitado, null)
  assert.equal(podeIniciar(d, 0), true)
})

// ---------------------------------------------------------------------------
// Forge indisponivel
// ---------------------------------------------------------------------------

test('forge escolhido e indisponivel cai para mtgpro e diz por que', () => {
  const d = decidirMotor(entrada({ forge: { tipo: 'indisponivel', motivo: 'Java não encontrado' } }))
  assert.equal(d.motor, 'mtgpro')
  assert.equal(d.forgeDesabilitado, 'Motor do Forge indisponível: Java não encontrado')
  assert.equal(d.nota, d.forgeDesabilitado)
  // Caiu para o MTGPRO: a regra dele vale inteira, inclusive a legalidade.
  assert.equal(d.legalidadeTrava, true)
  assert.equal(podeIniciar(d, 0), true)
})

test('mtgpro escolhido com forge indisponivel apaga a opcao mas nao enche a tela de nota', () => {
  const d = decidirMotor(entrada({ escolhido: 'mtgpro', forge: { tipo: 'indisponivel', motivo: 'x' } }))
  assert.equal(d.forgeDesabilitado, 'Motor do Forge indisponível: x')
  assert.equal(d.nota, null)
})

test('rotulos do seletor', () => {
  assert.equal(rotuloDoMotor('mtgpro'), 'MTGPRO')
  assert.equal(rotuloDoMotor('forge'), 'Forge')
})
