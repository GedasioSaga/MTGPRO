import assert from 'node:assert/strict'
import { test } from 'node:test'

import type { AssentoRegistrado, Encerramento, PartidaRegistrada } from './historico.ts'
import {
  formatarAproveitamento,
  formatarDuracao,
  formatarMedia,
  formatarQuando,
  pluralizar,
  rotuloDeFormato,
  seloDaPartida,
} from './rotulos.ts'

/** Datas em hora LOCAL dos dois lados: o teste não depende do fuso da máquina. */
const AGORA = new Date(2026, 9, 11, 23, 0).getTime()

test('formatarQuando diz hoje e ontem pelo dia de calendário', () => {
  assert.equal(formatarQuando(new Date(2026, 9, 11, 22, 35).getTime(), AGORA), 'hoje, 22:35')
  assert.equal(formatarQuando(new Date(2026, 9, 11, 0, 5).getTime(), AGORA), 'hoje, 00:05')
  assert.equal(formatarQuando(new Date(2026, 9, 10, 23, 10).getTime(), AGORA), 'ontem, 23:10')
})

test('formatarQuando mostra dia e mês antes de ontem, e o ano só quando não é este', () => {
  assert.equal(formatarQuando(new Date(2026, 9, 3, 21, 58).getTime(), AGORA), '03/10, 21:58')
  assert.equal(formatarQuando(new Date(2025, 11, 31, 8, 0).getTime(), AGORA), '31/12/2025, 08:00')
})

test('ontem atravessa a virada do mês', () => {
  const primeiroDeNovembro = new Date(2026, 10, 1, 9, 0).getTime()
  assert.equal(formatarQuando(new Date(2026, 9, 31, 22, 0).getTime(), primeiroDeNovembro), 'ontem, 22:00')
})

function partida(
  encerramento: Encerramento,
  vencedor: number | null,
  humanoEm: number | null,
): PartidaRegistrada {
  const assentos: AssentoRegistrado[] = [0, 1].map((i) => ({
    deck: `d${i}`,
    nome: `D${i}`,
    bot: 'random',
    ...(humanoEm === i ? { humano: true as const } : {}),
  }))
  return {
    id: 'x',
    terminadaEm: AGORA,
    formato: 'casual',
    assentos,
    semente: 1,
    velocidade: 1,
    encerramento,
    vencedor,
    turnos: 5,
    duracaoMs: 1000,
  }
}

test('selo é Vitória ou Derrota só quando o usuário jogou', () => {
  assert.deepEqual(seloDaPartida(partida('vitoria', 0, 0)), { texto: 'Vitória', tom: 'vitoria' })
  assert.deepEqual(seloDaPartida(partida('vitoria', 1, 0)), { texto: 'Derrota', tom: 'derrota' })
  assert.deepEqual(seloDaPartida(partida('vitoria', 1, null)), { texto: 'Decidida', tom: 'neutro' })
})

test('empate e inconclusa têm selo neutro, com ou sem usuário', () => {
  assert.deepEqual(seloDaPartida(partida('empate', null, 0)), { texto: 'Empate', tom: 'neutro' })
  assert.deepEqual(seloDaPartida(partida('inconcluso', null, null)), {
    texto: 'Sem decisão',
    tom: 'neutro',
  })
})

test('formatadores de sempre continuam iguais', () => {
  assert.equal(rotuloDeFormato('casual'), 'Duelo')
  assert.equal(rotuloDeFormato('vintage'), 'Vintage')
  assert.equal(formatarDuracao(754_000), '12:34')
  assert.equal(formatarDuracao(400), '<1 s')
  assert.equal(formatarMedia(9.43), '9,4')
  assert.equal(formatarAproveitamento(null), '—')
  assert.equal(formatarAproveitamento(0.714), '71%')
  assert.equal(pluralizar(1, 'jogo', 'jogos'), '1 jogo')
})
