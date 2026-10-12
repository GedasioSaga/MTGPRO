import assert from 'node:assert/strict'
import { test } from 'node:test'

import type { CardView } from '../../types/protocol.ts'
import { soltarFocoDe, useFocusStore, zerarFoco } from './focusStore.ts'

function card(id: number): CardView {
  return {
    id,
    name: `Card${id}`,
    manaCost: null,
    manaValue: 0,
    typeLine: null,
    oracleText: null,
    flavorText: null,
    colors: 0,
    power: null,
    toughness: null,
    basePower: null,
    baseToughness: null,
    loyalty: null,
    damage: 0,
    tapped: false,
    faceDown: false,
    summoningSick: false,
    attacking: null,
    blocking: [],
    blockedBy: [],
    counters: [],
    keywords: [],
    attachedTo: null,
    attachments: [],
    isToken: false,
    controller: 0,
    owner: 0,
    zone: 'Battlefield',
    artKey: null,
    rarity: null,
    setCode: null,
    isLegalTarget: false,
    isActionable: false,
    isCommander: false,
    commanderTax: null,
  }
}

// Achado da revisão R2 (`CardPanel.tsx:150`): a carta sai da mesa com o
// ponteiro em cima, o `pointerleave` nunca chega, e o painel de detalhe fica
// mostrando uma carta que não existe mais.

test('a carta focada que sai da tela leva o foco junto', () => {
  useFocusStore.getState().setFocus(card(7))
  soltarFocoDe(7)
  assert.equal(useFocusStore.getState().focused, null)
})

test('outra carta saindo nao mexe no foco de quem esta em foco', () => {
  const focada = card(7)
  useFocusStore.getState().setFocus(focada)
  soltarFocoDe(8)
  assert.equal(useFocusStore.getState().focused, focada)
})

test('soltar sem nada em foco nao quebra', () => {
  useFocusStore.getState().setFocus(null)
  soltarFocoDe(7)
  assert.equal(useFocusStore.getState().focused, null)
})

test('partida nova comeca sem carta em foco', () => {
  useFocusStore.getState().setFocus(card(3))
  zerarFoco()
  assert.equal(useFocusStore.getState().focused, null)
})
