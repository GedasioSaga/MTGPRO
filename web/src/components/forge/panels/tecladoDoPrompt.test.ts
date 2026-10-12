import assert from 'node:assert/strict'
import { test } from 'node:test'

import { acaoDaTecla, atalhosDaLista, criarOrigemDoFoco } from './tecladoDoPrompt.ts'
import type { EstadoDoPrompt, TeclaDaMesa } from './tecladoDoPrompt.ts'

/** Tecla limpa: foco em lugar nenhum, nada aberto por cima da mesa. */
function tecla(nome: string, extra: Partial<TeclaDaMesa> = {}): TeclaDaMesa {
  return {
    tecla: nome,
    repetida: false,
    compondo: false,
    modificador: false,
    tratado: false,
    digitando: false,
    controleComFocoDeTeclado: false,
    camadaAberta: false,
    ...extra,
  }
}

/** Janela comum de prioridade: OK disponível, três opções na lista. */
function prompt(extra: Partial<EstadoDoPrompt> = {}): EstadoDoPrompt {
  return {
    emCombate: false,
    escolhendoAlvo: false,
    prazoEsgotado: false,
    okDisponivel: true,
    indiceDoEsc: null,
    atalhos: [4, 9, 2],
    ...extra,
  }
}

// --- Atalhos 1..9 ----------------------------------------------------------

test('o numero escolhe a opcao que mostra aquele numero na lista', () => {
  // A lista mostra 1, 2, 3 na ordem em que aparece; o índice do servidor
  // de cada uma (4, 9, 2) é outro, e é ele que vai na resposta.
  assert.deepEqual(acaoDaTecla(tecla('1'), prompt()), { tipo: 'responde', index: 4 })
  assert.deepEqual(acaoDaTecla(tecla('2'), prompt()), { tipo: 'responde', index: 9 })
  assert.deepEqual(acaoDaTecla(tecla('3'), prompt()), { tipo: 'responde', index: 2 })
})

test('numero sem opcao visivel nao responde nada (o 3 que concedia sem confirmar)', () => {
  // Achado da revisão R2: o '3' respondia `choice.options[2]`, que podia ser
  // "Conceder" — opção que nem aparece na lista e tem confirmação dupla no
  // botão do dock. Agora só existe o que a lista mostra.
  assert.equal(acaoDaTecla(tecla('3'), prompt({ atalhos: [] })), null)
  assert.equal(acaoDaTecla(tecla('4'), prompt()), null)
  assert.equal(acaoDaTecla(tecla('0'), prompt()), null)
})

test('numeros desligados em combate, escolhendo alvo e com camada aberta', () => {
  assert.equal(acaoDaTecla(tecla('1'), prompt({ emCombate: true })), null)
  assert.equal(acaoDaTecla(tecla('1'), prompt({ escolhendoAlvo: true })), null)
  assert.equal(acaoDaTecla(tecla('1', { camadaAberta: true }), prompt()), null)
})

test('Ctrl+1 e do navegador, nao da mesa', () => {
  assert.equal(acaoDaTecla(tecla('1', { modificador: true }), prompt()), null)
})

test('atalhosDaLista numera so as nove primeiras, na ordem da lista', () => {
  const lista = Array.from({ length: 11 }, (_, i) => ({ index: 100 + i }))
  assert.deepEqual(atalhosDaLista(lista), [100, 101, 102, 103, 104, 105, 106, 107, 108])
  assert.deepEqual(atalhosDaLista([]), [])
})

// --- Enter -----------------------------------------------------------------

test('Enter com o foco em lugar nenhum e o OK', () => {
  assert.deepEqual(acaoDaTecla(tecla('Enter'), prompt()), { tipo: 'ok' })
})

test('Enter num controle focado pelo teclado e do controle, nao do OK', () => {
  // O botão (ou a carta, `role="button"`) já faz algo com o Enter: tratar aqui
  // também dispararia duas ações com uma tecla.
  assert.equal(acaoDaTecla(tecla('Enter', { controleComFocoDeTeclado: true }), prompt()), null)
})

test('Enter ja tratado por outro ouvinte nao vira OK', () => {
  assert.equal(acaoDaTecla(tecla('Enter', { tratado: true }), prompt()), null)
})

test('Enter com modal, menu ou cemiterio aberto nao responde a pergunta de baixo', () => {
  assert.equal(acaoDaTecla(tecla('Enter', { camadaAberta: true }), prompt()), null)
})

test('Enter segurado nao atravessa varias perguntas', () => {
  assert.equal(acaoDaTecla(tecla('Enter', { repetida: true }), prompt()), null)
})

test('Enter compondo texto (IME) nao e da mesa', () => {
  assert.equal(acaoDaTecla(tecla('Enter', { compondo: true }), prompt()), null)
  assert.equal(acaoDaTecla(tecla('Enter', { digitando: true }), prompt()), null)
})

test('Enter escolhendo alvo nao faz nada: a resposta e o clique no alvo', () => {
  assert.equal(acaoDaTecla(tecla('Enter'), prompt({ escolhendoAlvo: true, okDisponivel: false })), null)
})

test('Enter em combate confirma o plano montado', () => {
  assert.deepEqual(acaoDaTecla(tecla('Enter'), prompt({ emCombate: true })), { tipo: 'ok' })
})

test('Enter sem OK disponivel ou com o prazo esgotado nao faz nada', () => {
  assert.equal(acaoDaTecla(tecla('Enter'), prompt({ okDisponivel: false })), null)
  assert.equal(acaoDaTecla(tecla('Enter'), prompt({ prazoEsgotado: true })), null)
})

// --- De onde veio o foco ---------------------------------------------------
//
// `:focus-visible` não serve para isto: medido no Chromium em 12/10/2026,
// clicar num botão e apertar Enter já faz o botão casar `:focus-visible` no
// próprio `keydown` — a tecla acende o anel antes de qualquer ouvinte ler.

test('foco que veio de clique nao e foco de teclado, mesmo depois de uma tecla', () => {
  const origem = criarOrigemDoFoco()
  origem.apontou()
  origem.focou()
  origem.teclou() // o Enter que vem depois do clique
  assert.equal(origem.focoPorTeclado(), false)
})

test('foco que chegou por Tab e foco de teclado', () => {
  const origem = criarOrigemDoFoco()
  origem.apontou()
  origem.teclou()
  origem.focou()
  assert.equal(origem.focoPorTeclado(), true)
})

test('clicar depois de chegar por Tab devolve o foco ao ponteiro', () => {
  const origem = criarOrigemDoFoco()
  origem.teclou()
  origem.focou()
  origem.apontou()
  origem.focou()
  assert.equal(origem.focoPorTeclado(), false)
})

test('sem nenhum foco ainda, nao e foco de teclado', () => {
  assert.equal(criarOrigemDoFoco().focoPorTeclado(), false)
})

// --- Esc -------------------------------------------------------------------

test('Esc responde a segunda opcao de uma decisao binaria (mulligan)', () => {
  assert.deepEqual(acaoDaTecla(tecla('Escape'), prompt({ indiceDoEsc: 7 })), { tipo: 'responde', index: 7 })
})

test('Esc com o cemiterio aberto fecha o cemiterio, nao responde o mulligan', () => {
  assert.equal(acaoDaTecla(tecla('Escape', { camadaAberta: true }), prompt({ indiceDoEsc: 7 })), null)
})

test('Esc nunca e End Turn, nem saida de combate, nem do modo de alvo (que tem dono proprio)', () => {
  assert.equal(acaoDaTecla(tecla('Escape'), prompt({ indiceDoEsc: null })), null)
  assert.equal(acaoDaTecla(tecla('Escape'), prompt({ indiceDoEsc: 7, emCombate: true })), null)
  assert.equal(acaoDaTecla(tecla('Escape'), prompt({ indiceDoEsc: 7, escolhendoAlvo: true })), null)
})

test('prazo esgotado desliga todas as teclas', () => {
  const p = prompt({ prazoEsgotado: true, indiceDoEsc: 7 })
  assert.equal(acaoDaTecla(tecla('Escape'), p), null)
  assert.equal(acaoDaTecla(tecla('1'), p), null)
})
