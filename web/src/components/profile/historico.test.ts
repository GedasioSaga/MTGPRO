import assert from 'node:assert/strict'
import { test } from 'node:test'

import { lerHistorico, registrarFimDePartida } from './historico.ts'
import type { FimDePartida } from './historico.ts'

function fim(humano: boolean): FimDePartida {
  return {
    setup: {
      format: 'modern',
      seed: 42,
      speed: 2,
      seats: [
        { deck: 'goblin', bot: 'heuristic', ...(humano ? { human: true } : {}) },
        { deck: 'gruul', bot: 'greedy' },
      ],
      engine: 'mtgpro',
    },
    playerNames: ['Goblin Onslaught', 'Gruul Stampede'],
    offline: false,
    outcome: { Winner: 0 },
    turnos: 9,
    duracaoMs: 61_000,
  }
}

/** Um `localStorage` de mentira, montado em `globalThis.window` só no teste. */
function comDeposito(conteudo: string | null, corpo: () => void): void {
  const global = globalThis as { window?: unknown }
  const antes = global.window
  global.window = {
    localStorage: {
      getItem: () => conteudo,
      setItem: () => undefined,
      removeItem: () => undefined,
    },
  }
  try {
    corpo()
  } finally {
    global.window = antes
  }
}

test('assento em que o usuário jogou é gravado com humano: true', () => {
  const registro = registrarFimDePartida(fim(true))
  assert.ok(registro !== null)
  assert.equal(registro.assentos[0].humano, true)
  assert.equal('humano' in registro.assentos[1], false)
})

test('duelo só de bots não grava o campo humano em assento nenhum', () => {
  const registro = registrarFimDePartida(fim(false))
  assert.ok(registro !== null)
  assert.ok(registro.assentos.every((a) => !('humano' in a)))
})

test('replay de demonstração continua fora do histórico', () => {
  assert.equal(registrarFimDePartida({ ...fim(true), offline: true }), null)
})

test('partida do motor do Forge fica fora: os baralhos do lobby não jogaram', () => {
  const base = fim(false)
  assert.ok(base.setup !== null)
  assert.equal(registrarFimDePartida({ ...base, setup: { ...base.setup, engine: 'forge' } }), null)
})

test('a leitura aceita registro antigo sem humano e o novo com humano: true', () => {
  const antigo = registrarFimDePartida(fim(false))
  const novo = registrarFimDePartida(fim(true))
  const envelope = JSON.stringify({ v: 1, partidas: [antigo, novo] })
  comDeposito(envelope, () => {
    const lidas = lerHistorico()
    assert.equal(lidas.length, 2)
    assert.equal(lidas[1].assentos[0].humano, true)
  })
})

test('humano com valor que não é true derruba a linha inteira', () => {
  const registro = registrarFimDePartida(fim(false))
  assert.ok(registro !== null)
  const adulterado = {
    ...registro,
    assentos: [{ ...registro.assentos[0], humano: 'sim' }, registro.assentos[1]],
  }
  comDeposito(JSON.stringify({ v: 1, partidas: [adulterado, registro] }), () => {
    const lidas = lerHistorico()
    assert.equal(lidas.length, 1)
    assert.equal(lidas[0].id, registro.id)
  })
})

test('deck do Editor entra com o próprio nome e uma linha por baralho no Perfil', () => {
  const entrada = (nome: string, quantidade: number) => ({
    carta: {
      chave: nome.toLowerCase(), oracleId: null, nome, manaCost: '', manaValue: 1, colors: [], colorIdentity: [],
      typeLine: '', rarity: 'common', setCode: '', playable: true, unsupportedReason: null,
      imageArtCrop: null, imageNormal: null, oracleText: '', legalities: {},
    },
    quantidade,
    printingId: null,
    imagemEscolhida: null,
  })
  const burn = {
    id: 'b1', nome: 'Burn de Izzet', formato: 'modern', reserva: [], comandante: null,
    atualizadoEm: '2026-10-12T00:00:00Z', principal: [entrada('Lightning Bolt', 4), entrada('Mountain', 20)],
  }
  const base = fim(true)
  const comLista: FimDePartida = {
    ...base,
    setup: base.setup === null ? null : {
      ...base.setup,
      seats: [{ deckList: [{ name: 'mountain', count: 20 }, { name: 'Lightning Bolt', count: 4 }], bot: 'heuristic', human: true }, base.setup.seats[1]],
    },
    playerNames: ['Jogador 1', 'Gruul Stampede'],
  }
  const registro = registrarFimDePartida(comLista, [burn])
  assert.equal(registro?.assentos[0].deck, 'editor:b1')
  assert.equal(registro?.assentos[0].nome, 'Burn de Izzet')
  const semCasar = registrarFimDePartida(comLista, [])
  assert.equal(semCasar?.assentos[0].deck, 'Baralho do Editor')
})