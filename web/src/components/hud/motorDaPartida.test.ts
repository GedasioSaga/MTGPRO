import assert from 'node:assert/strict'
import { test } from 'node:test'

import type { EngineStatus } from '../../net/api.ts'
import {
  ASSENTOS_DO_FORGE,
  DICA_JOGADORES_NO_FORGE,
  MOTIVO_SEM_DETALHE,
  MOTIVO_SEM_RESPOSTA,
  NOTA_BARALHOS_DO_FORGE,
  TEXTO_ASSENTOS_NO_FORGE,
  TEXTO_HUMANO_NO_FORGE,
  decidirMotor,
  motivoDoMotorParaJogadores,
  notaDosJogadores,
  podeIniciar,
  rotuloDoMotor,
  situacaoDoForge,
} from './motorDaPartida.ts'
import type { EntradaDoMotor } from './motorDaPartida.ts'

function entrada(overrides: Partial<EntradaDoMotor> = {}): EntradaDoMotor {
  return { escolhido: 'forge', forge: { tipo: 'pronto' }, assentos: 2, algumHumano: false, ...overrides }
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

test('mtgpro com humano e 4 assentos nao trava nada pelo motor', () => {
  const d = decidirMotor(entrada({ escolhido: 'mtgpro', assentos: 4, algumHumano: true }))
  assert.equal(d.motor, 'mtgpro')
  assert.deepEqual(d.bloqueios, [])
  assert.equal(d.legalidadeTrava, true)
  assert.equal(d.nota, null)
  assert.equal(podeIniciar(d, 0), true)
})

test('mtgpro continua travando por legalidade, como antes', () => {
  const d = decidirMotor(entrada({ escolhido: 'mtgpro' }))
  assert.equal(podeIniciar(d, 1), false)
})

// ---------------------------------------------------------------------------
// Forge escolhido
// ---------------------------------------------------------------------------

test('forge com 2 bots libera e avisa dos baralhos de teste', () => {
  const d = decidirMotor(entrada())
  assert.equal(d.motor, 'forge')
  assert.deepEqual(d.bloqueios, [])
  assert.equal(d.nota, NOTA_BARALHOS_DO_FORGE)
  assert.equal(d.forgeDesabilitado, null)
  assert.equal(podeIniciar(d, 0), true)
})

test('forge ignora a legalidade: os baralhos escolhidos nao sao usados nesta fase', () => {
  const d = decidirMotor(entrada())
  assert.equal(d.legalidadeTrava, false)
  assert.equal(podeIniciar(d, 3), true)
})

test('forge com voce na mesa trava com o aviso de em breve', () => {
  const d = decidirMotor(entrada({ algumHumano: true }))
  assert.deepEqual(d.bloqueios, [{ tipo: 'humano', texto: TEXTO_HUMANO_NO_FORGE }])
  assert.equal(podeIniciar(d, 0), false)
})

test('forge com mesa de 3 ou 4 trava; com 1 tambem (so duelo)', () => {
  for (const assentos of [1, 3, 4]) {
    const d = decidirMotor(entrada({ assentos }))
    assert.deepEqual(d.bloqueios, [{ tipo: 'assentos', texto: TEXTO_ASSENTOS_NO_FORGE }], `assentos=${assentos}`)
    assert.equal(podeIniciar(d, 0), false)
  }
})

test('forge com humano E 4 assentos lista os dois motivos, humano primeiro', () => {
  const d = decidirMotor(entrada({ algumHumano: true, assentos: 4 }))
  assert.deepEqual(
    d.bloqueios.map((b) => b.tipo),
    ['humano', 'assentos'],
  )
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
  const d = decidirMotor(entrada({ forge: { tipo: 'indisponivel', motivo: 'Java não encontrado' }, algumHumano: true }))
  assert.equal(d.motor, 'mtgpro')
  assert.equal(d.forgeDesabilitado, 'Motor do Forge indisponível: Java não encontrado')
  assert.equal(d.nota, d.forgeDesabilitado)
  // Caiu para o MTGPRO: a regra dele vale inteira, inclusive o humano na mesa.
  assert.deepEqual(d.bloqueios, [])
  assert.equal(d.legalidadeTrava, true)
  assert.equal(podeIniciar(d, 0), true)
})

test('mtgpro escolhido com forge indisponivel apaga a opcao mas nao enche a tela de nota', () => {
  const d = decidirMotor(entrada({ escolhido: 'mtgpro', forge: { tipo: 'indisponivel', motivo: 'x' } }))
  assert.equal(d.forgeDesabilitado, 'Motor do Forge indisponível: x')
  assert.equal(d.nota, null)
})

// ---------------------------------------------------------------------------
// Seletor de jogadores e rotulos
// ---------------------------------------------------------------------------

test('com forge so a opcao de 2 jogadores fica livre', () => {
  assert.equal(motivoDoMotorParaJogadores('forge', ASSENTOS_DO_FORGE), null)
  assert.match(motivoDoMotorParaJogadores('forge', 3) ?? '', /duelo/)
  assert.match(motivoDoMotorParaJogadores('forge', 4) ?? '', /duelo/)
})

test('mtgpro nao restringe jogadores alem do formato', () => {
  for (const n of [2, 3, 4]) assert.equal(motivoDoMotorParaJogadores('mtgpro', n), null)
})

test('nota dos jogadores: formato vence; sem ele, a do motor; mtgpro sem nada a dizer', () => {
  assert.equal(notaDosJogadores('Duelo é de 2 jogadores.', 'forge'), 'Duelo é de 2 jogadores.')
  assert.equal(notaDosJogadores(null, 'forge'), DICA_JOGADORES_NO_FORGE)
  assert.equal(notaDosJogadores(null, 'mtgpro'), null)
  assert.equal(notaDosJogadores('Commander aceita de 2 a 4 jogadores.', 'mtgpro'), 'Commander aceita de 2 a 4 jogadores.')
})

test('rotulos do seletor', () => {
  assert.equal(rotuloDoMotor('mtgpro'), 'MTGPRO')
  assert.equal(rotuloDoMotor('forge'), 'Forge')
})
