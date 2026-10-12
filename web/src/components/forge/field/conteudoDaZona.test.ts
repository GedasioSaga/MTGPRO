import assert from 'node:assert/strict'
import { test } from 'node:test'

import type { CardView, ZoneKind } from '../../../types/protocol.ts'
import { conteudoDaZona, zonasComAcao } from './conteudoDaZona.ts'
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

// Relato de 12/10/2026: o Forge oferecia "Conjurar Urabrask" e nada na zona de
// comando dizia isso. O ícone da zona acende quando ela guarda carta da pergunta.
test('zonasComAcao acende a zona de comando do comandante conjurável, só a do dono', () => {
  const view = { graveyards: [[], [7]], exiles: [[], []], command: [[396], [400]] }
  const opcoes = new Map([[396, [{ index: 2, label: 'Conjurar Urabrask', objects: [396] }]]])
  assert.deepEqual([...zonasComAcao(view, 0, opcoes)], ['command'])
  assert.equal(zonasComAcao(view, 1, opcoes).size, 0, 'comandante alheio sem opção não acende')
  // Alvo no cemitério alheio também é jogada: acende o cemitério daquele assento.
  assert.deepEqual([...zonasComAcao(view, 1, new Map([[7, []]]))], ['graveyard'])
  assert.equal(zonasComAcao(view, 0, new Map()).size, 0)
})
