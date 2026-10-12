import assert from 'node:assert/strict'
import { test } from 'node:test'

import type { AssentoRegistrado, Encerramento, PartidaRegistrada } from './historico.ts'
import { assentoDoJogador, resumirHistorico } from './resumo.ts'

let sequencia = 0

function assento(deck: string, humano = false): AssentoRegistrado {
  return { deck, nome: deck, bot: 'heuristic', ...(humano ? { humano: true as const } : {}) }
}

function partida(
  assentos: AssentoRegistrado[],
  encerramento: Encerramento,
  vencedor: number | null,
): PartidaRegistrada {
  sequencia += 1
  return {
    id: `p${sequencia}`,
    terminadaEm: 1_700_000_000_000 + sequencia,
    formato: 'modern',
    assentos,
    semente: sequencia,
    velocidade: 1,
    encerramento,
    vencedor,
    turnos: 10,
    duracaoMs: 60_000,
  }
}

test('assentoDoJogador acha o assento humano e devolve null quando só jogaram bots', () => {
  assert.equal(assentoDoJogador(partida([assento('a'), assento('b', true)], 'vitoria', 0)), 1)
  assert.equal(assentoDoJogador(partida([assento('a'), assento('b')], 'vitoria', 0)), null)
})

test('aproveitamento do jogador conta só partidas com assento humano', () => {
  const resumo = resumirHistorico([
    partida([assento('goblin', true), assento('gruul')], 'vitoria', 0),
    partida([assento('goblin', true), assento('azorius')], 'vitoria', 1),
    partida([assento('gruul', true), assento('goblin')], 'vitoria', 0),
    // Duelo de bots: fica de fora do aproveitamento do usuário.
    partida([assento('goblin'), assento('gruul')], 'vitoria', 1),
  ])
  assert.deepEqual(resumo.jogador, {
    jogadas: 3,
    vitorias: 2,
    derrotas: 1,
    decididas: 3,
    aproveitamento: 2 / 3,
  })
})

test('empate e partida inconclusa contam como jogada, nunca como derrota', () => {
  const resumo = resumirHistorico([
    partida([assento('goblin', true), assento('gruul')], 'empate', null),
    partida([assento('goblin', true), assento('gruul')], 'inconcluso', null),
    partida([assento('goblin', true), assento('gruul')], 'vitoria', 0),
  ])
  assert.equal(resumo.jogador.jogadas, 3)
  assert.equal(resumo.jogador.decididas, 1)
  assert.equal(resumo.jogador.derrotas, 0)
  assert.equal(resumo.jogador.aproveitamento, 1)
})

test('sem assento humano o aproveitamento do jogador é null, não 0', () => {
  const resumo = resumirHistorico([partida([assento('a'), assento('b')], 'vitoria', 0)])
  assert.equal(resumo.jogador.jogadas, 0)
  assert.equal(resumo.jogador.aproveitamento, null)
})

test('jogou mas nada foi decidido: aproveitamento continua null', () => {
  const resumo = resumirHistorico([partida([assento('a', true), assento('b')], 'empate', null)])
  assert.equal(resumo.jogador.jogadas, 1)
  assert.equal(resumo.jogador.aproveitamento, null)
})

test('histórico vazio dá zeros e nenhum destaque', () => {
  const resumo = resumirHistorico([])
  assert.equal(resumo.total, 0)
  assert.equal(resumo.destaque, null)
  assert.equal(resumo.jogador.aproveitamento, null)
  assert.equal(resumo.turnosMedios, 0)
})
