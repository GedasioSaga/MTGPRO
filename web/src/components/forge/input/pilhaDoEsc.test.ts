import assert from 'node:assert/strict'
import { test } from 'node:test'
import { criarPilhaDoEsc } from './pilhaDoEsc.ts'

/** A janela e o modo de alvo abertos juntos, como no Reanimate. */
function mesaDoReanimate() {
  const pilha = criarPilhaDoEsc()
  const chamadas: string[] = []
  const tirarPergunta = pilha.empilhar('pergunta', () => chamadas.push('cancelou a pergunta'))
  // A janela fecha e sai da pilha, como o `ZoneModal` faz ao desmontar.
  let tirarJanela = (): void => {}
  tirarJanela = pilha.empilhar('janela', () => {
    chamadas.push('fechou a janela')
    tirarJanela()
  })
  return { pilha, chamadas, tirarPergunta }
}

test('o primeiro Esc fecha só a janela; o segundo cancela a pergunta', () => {
  const { pilha, chamadas } = mesaDoReanimate()
  assert.equal(pilha.tratar(), true)
  assert.deepEqual(chamadas, ['fechou a janela'])
  assert.equal(pilha.tratar(), true)
  assert.deepEqual(chamadas, ['fechou a janela', 'cancelou a pergunta'])
})

test('a pergunta que se reinscreve depois (alvo marcado) continua embaixo da janela', () => {
  const { pilha, chamadas, tirarPergunta } = mesaDoReanimate()
  tirarPergunta()
  pilha.empilhar('pergunta', () => chamadas.push('cancelou a pergunta'))
  pilha.tratar()
  assert.deepEqual(chamadas, ['fechou a janela'])
})

test('com outra camada aberta por cima, a pergunta não sai; a janela sim', () => {
  const { pilha, chamadas } = mesaDoReanimate()
  assert.equal(pilha.tratar(true), true)
  assert.deepEqual(chamadas, ['fechou a janela'])
  assert.equal(pilha.tratar(true), false)
  assert.deepEqual(chamadas, ['fechou a janela'])
})

test('pilha vazia não trata o Esc (o Prompt fica com ele)', () => {
  const pilha = criarPilhaDoEsc()
  assert.equal(pilha.tratar(), false)
  const tirar = pilha.empilhar('janela', () => {})
  tirar()
  tirar()
  assert.equal(pilha.tamanho(), 0)
  assert.equal(pilha.tratar(), false)
})
