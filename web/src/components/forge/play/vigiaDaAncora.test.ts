import assert from 'node:assert/strict'
import { test } from 'node:test'

import { vigiarSaidaDaAncora } from './vigiaDaAncora.ts'

// Achado na revisão de 04/12/2026: o jogador abre o menu de informação numa
// criatura, o oponente a mata, e o menu continuava aberto mostrando uma carta
// que já tinha ido para o cemitério. A carta sai do DOM no fim da animação de
// saída do `AnimatePresence`, sem resize, sem scroll e sem render do menu.

/** Um documento de mentira: o teste diz quando ele muda, como o `MutationObserver` diria. */
function documentoFalso() {
  const assinantes = new Set<() => void>()
  return {
    observar(aoMudar: () => void): () => void {
      assinantes.add(aoMudar)
      return () => assinantes.delete(aoMudar)
    },
    mudar(): void {
      for (const aoMudar of [...assinantes]) aoMudar()
    },
    get assinantes(): number {
      return assinantes.size
    },
  }
}

test('a carta sai do documento e o menu fecha, sem resize nem scroll', () => {
  const documento = documentoFalso()
  const ancora = { isConnected: true }
  let fechou = 0
  vigiarSaidaDaAncora(ancora, () => (fechou += 1), documento.observar)
  ancora.isConnected = false
  documento.mudar()
  assert.equal(fechou, 1)
})

test('o documento muda com a carta ainda na mesa e o menu continua aberto', () => {
  const documento = documentoFalso()
  let fechou = 0
  vigiarSaidaDaAncora({ isConnected: true }, () => (fechou += 1), documento.observar)
  documento.mudar()
  documento.mudar()
  assert.equal(fechou, 0)
  assert.equal(documento.assinantes, 1)
})

test('a carta que já saiu antes de o menu montar fecha na hora', () => {
  const documento = documentoFalso()
  let fechou = 0
  vigiarSaidaDaAncora({ isConnected: false }, () => (fechou += 1), documento.observar)
  assert.equal(fechou, 1)
  assert.equal(documento.assinantes, 0)
})

test('fecha uma vez só e para de observar o documento', () => {
  const documento = documentoFalso()
  const ancora = { isConnected: true }
  let fechou = 0
  vigiarSaidaDaAncora(ancora, () => (fechou += 1), documento.observar)
  ancora.isConnected = false
  documento.mudar()
  documento.mudar()
  assert.equal(fechou, 1)
  assert.equal(documento.assinantes, 0)
})

test('o menu fechado por outro motivo desliga a vigia', () => {
  const documento = documentoFalso()
  const ancora = { isConnected: true }
  let fechou = 0
  const desligar = vigiarSaidaDaAncora(ancora, () => (fechou += 1), documento.observar)
  desligar()
  assert.equal(documento.assinantes, 0)
  ancora.isConnected = false
  documento.mudar()
  assert.equal(fechou, 0)
})
