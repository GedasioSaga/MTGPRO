import assert from 'node:assert/strict'
import { test } from 'node:test'

import { formatarDuracao, resumoDoFim } from './resumoDoFim.ts'
import type { DadosDoFim } from './resumoDoFim.ts'

// Pedido jogando em 11/10/2026: o jogo acabava e a mesa so desligava os
// botoes, sem dizer quem venceu nem oferecer o proximo passo. Desenho
// aprovado no Figma ("MTGPRO — Fim de partida").

const DUELO: DadosDoFim = {
  outcome: { Winner: 0 },
  nomes: ['Goblin Onslaught', 'Azorius Control'],
  jogadores: [{ id: 0, life: 18 }, { id: 1, life: 0 }],
  assentoHumano: 0,
  formato: 'casual',
  turnos: 17,
  duracaoMs: 754_000,
}

test('vitoria do jogador no duelo', () => {
  const r = resumoDoFim(DUELO)
  assert.equal(r.titulo, 'Vitória')
  assert.equal(r.tom, 'vitoria')
  assert.equal(r.rotuloFormato, 'Duelo')
  assert.equal(r.frase, 'Goblin Onslaught venceu Azorius Control.')
  assert.deepEqual(r.numeros, [
    { valor: '17', rotulo: 'turnos' },
    { valor: '12:34', rotulo: 'duração' },
    { valor: '18', rotulo: 'sua vida' },
  ])
})

test('derrota do jogador mostra a vida dele, nao a do vencedor', () => {
  const r = resumoDoFim({ ...DUELO, outcome: { Winner: 1 }, jogadores: [{ id: 0, life: 0 }, { id: 1, life: 7 }] })
  assert.equal(r.titulo, 'Derrota')
  assert.equal(r.tom, 'derrota')
  assert.equal(r.frase, 'Azorius Control venceu Goblin Onslaught.')
  assert.equal(r.numeros[2].valor, '0')
})

test('empate', () => {
  const r = resumoDoFim({ ...DUELO, outcome: 'Draw' })
  assert.equal(r.titulo, 'Empate')
  assert.equal(r.tom, 'empate')
})

test('mesa de quatro em Commander', () => {
  const r = resumoDoFim({
    ...DUELO,
    formato: 'commander',
    outcome: { Winner: 2 },
    nomes: ['Ezuri', 'Ayara', 'Balthor', 'Laquatus'],
    jogadores: [0, 1, 2, 3].map((id) => ({ id, life: 40 })),
  })
  assert.equal(r.rotuloFormato, 'Commander')
  assert.equal(r.titulo, 'Derrota')
  assert.equal(r.frase, 'Balthor venceu a mesa.')
})

test('sem humano na mesa (so bots) nao fala em vitoria nem em sua vida', () => {
  const r = resumoDoFim({ ...DUELO, assentoHumano: null })
  assert.equal(r.titulo, 'Fim de partida')
  assert.equal(r.tom, 'neutro')
  assert.equal(r.numeros.length, 2)
})

test('um turno so fica no singular', () => {
  assert.equal(resumoDoFim({ ...DUELO, turnos: 1 }).numeros[0].rotulo, 'turno')
})

test('duracao em minutos e segundos, e com hora quando passa de uma', () => {
  assert.equal(formatarDuracao(754_000), '12:34')
  assert.equal(formatarDuracao(5_000), '0:05')
  assert.equal(formatarDuracao(3_725_000), '1:02:05')
  assert.equal(formatarDuracao(-1), '0:00')
})
