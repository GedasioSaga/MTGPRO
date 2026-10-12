import assert from 'node:assert/strict'
import { test } from 'node:test'

import type { CardView, ZoneKind } from '../../../types/protocol.ts'
import { conteudoDaZona } from './conteudoDaZona.ts'
import type { MesaDaZona } from './conteudoDaZona.ts'

function card(id: number, zone: ZoneKind): CardView {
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
    zone,
    artKey: null,
    rarity: null,
    setCode: null,
    isLegalTarget: false,
    isActionable: false,
    isCommander: false,
    commanderTax: null,
  }
}

/** Duelo: você (0) e Bot (1). O cemitério do Bot vem por parâmetro. */
function mesa(cemiterioDoBot: number[], extra: Partial<MesaDaZona> = {}): MesaDaZona {
  const byId: Record<number, CardView> = {}
  for (const id of cemiterioDoBot) byId[id] = card(id, 'Graveyard')
  byId[50] = card(50, 'Hand')
  return {
    seats: [
      { id: 0, name: 'Você', hand: [byId[50]] },
      { id: 1, name: 'Bot', hand: [] },
    ],
    view: { graveyards: [[], cemiterioDoBot], exiles: [[], []], command: [[], []] },
    byId,
    localSeat: 0,
    ...extra,
  }
}

// Achado da revisão R2 (`ForgeMatch.tsx:1250`): o modal guardava uma CÓPIA das
// cartas no clique. Uma carta que caía no cemitério com ele aberto não
// aparecia até fechar e abrir de novo.

test('o cemiterio aberto acompanha a mesa: carta nova aparece sem reabrir', () => {
  const antes = conteudoDaZona(mesa([10]), 1, 'graveyard')
  const depois = conteudoDaZona(mesa([10, 11]), 1, 'graveyard')
  assert.deepEqual(antes?.cartas.map((c) => c.id), [10])
  assert.deepEqual(depois?.cartas.map((c) => c.id), [10, 11])
  assert.equal(depois?.titulo, 'Cemitério de Bot')
})

test('a sua mao abre com as cartas; a do oponente fica oculta com aviso', () => {
  const sua = conteudoDaZona(mesa([]), 0, 'hand')
  assert.deepEqual(sua?.cartas.map((c) => c.id), [50])
  const alheia = conteudoDaZona(mesa([]), 1, 'hand')
  assert.deepEqual(alheia?.cartas, [])
  assert.notEqual(alheia?.aviso, undefined)
})

test('biblioteca e zona que o motor nao modela abrem com aviso, nunca vazias e mudas', () => {
  assert.notEqual(conteudoDaZona(mesa([]), 0, 'library')?.aviso, undefined)
  assert.notEqual(conteudoDaZona(mesa([]), 0, 'sideboard')?.aviso, undefined)
})

test('assento que sumiu da mesa fecha o modal', () => {
  assert.equal(conteudoDaZona(mesa([]), 3, 'graveyard'), null)
})
