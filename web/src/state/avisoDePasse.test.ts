import assert from 'node:assert/strict'
import { test } from 'node:test'

import { RASTRO_VAZIO, registrarNoRastro } from './avisoDePasse.ts'
import type { FatoDoPasse, RastroDoPasse } from './avisoDePasse'

const EU = 0
const BOT = 1

/** Passa os fatos em ordem e devolve em qual deles (índice) a regra avisou. */
function avisos(fatos: readonly FatoDoPasse[], inicio: RastroDoPasse = RASTRO_VAZIO): number[] {
  let r = inicio
  const onde: number[] = []
  fatos.forEach((fato, i) => {
    const depois = registrarNoRastro(r, fato, EU)
    r = depois.rastro
    if (depois.avisar) onde.push(i)
  })
  return onde
}

test('gastou a mana na principal e a fase andou sozinha: avisa uma vez', () => {
  const fatos: FatoDoPasse[] = [
    { tipo: 'mesa', passo: 'Draw', turnoDe: EU },
    { tipo: 'passo', passo: 'PrecombatMain' },
    { tipo: 'janela' },
    { tipo: 'resposta', passou: false }, // conjurou
    { tipo: 'passo', passo: 'BeginCombat' }, // a fase andou sem perguntar de novo
    { tipo: 'passo', passo: 'DeclareAttackers' },
  ]
  assert.deepEqual(avisos(fatos), [4])
})

test('passar com o OK não avisa: o passo andou porque você pediu', () => {
  const fatos: FatoDoPasse[] = [
    { tipo: 'mesa', passo: 'PrecombatMain', turnoDe: EU },
    { tipo: 'janela' },
    { tipo: 'resposta', passou: false }, // jogou terreno
    { tipo: 'janela' }, // e o motor perguntou de novo
    { tipo: 'resposta', passou: true },
    { tipo: 'passo', passo: 'BeginCombat' },
  ]
  assert.deepEqual(avisos(fatos), [])
})

test('a principal do seu turno passou inteira sem pergunta: avisa', () => {
  const fatos: FatoDoPasse[] = [
    { tipo: 'turno', jogador: EU },
    { tipo: 'passo', passo: 'Untap' },
    { tipo: 'passo', passo: 'Upkeep' },
    { tipo: 'passo', passo: 'Draw' },
    { tipo: 'passo', passo: 'PrecombatMain' },
    { tipo: 'passo', passo: 'BeginCombat' }, // nada na mão: a principal sumiu
    { tipo: 'passo', passo: 'EndCombat' },
    { tipo: 'passo', passo: 'PostcombatMain' },
    { tipo: 'passo', passo: 'End' }, // de novo, uma vez por fase
    { tipo: 'turno', jogador: BOT },
  ]
  assert.deepEqual(avisos(fatos), [5, 8])
})

test('o turno do oponente passando sem perguntar nada não avisa', () => {
  const fatos: FatoDoPasse[] = [
    { tipo: 'turno', jogador: BOT },
    { tipo: 'passo', passo: 'Upkeep' },
    { tipo: 'passo', passo: 'PrecombatMain' },
    { tipo: 'passo', passo: 'BeginCombat' },
    { tipo: 'passo', passo: 'PostcombatMain' },
    { tipo: 'passo', passo: 'End' },
    { tipo: 'turno', jogador: EU },
  ]
  assert.deepEqual(avisos(fatos), [])
})

test('mágica instantânea no turno do oponente e o passo andou: avisa', () => {
  const fatos: FatoDoPasse[] = [
    { tipo: 'turno', jogador: BOT },
    { tipo: 'passo', passo: 'DeclareAttackers' },
    { tipo: 'janela' },
    { tipo: 'resposta', passou: false },
    { tipo: 'passo', passo: 'DeclareBlockers' },
  ]
  assert.deepEqual(avisos(fatos), [4])
})

test('pergunta que não é janela (alvo, pagar, dividir) não zera a jogada', () => {
  // Na store, só `janela` e `resposta` de janela chegam aqui: a pergunta de alvo
  // ou de pagamento não vira fato nenhum, então a jogada continua "feita".
  const fatos: FatoDoPasse[] = [
    { tipo: 'mesa', passo: 'PrecombatMain', turnoDe: EU },
    { tipo: 'janela' },
    { tipo: 'resposta', passou: false },
    { tipo: 'passo', passo: 'PrecombatMain' }, // repetido: a mesa não andou
    { tipo: 'passo', passo: 'BeginCombat' },
  ]
  assert.deepEqual(avisos(fatos), [4])
})

test('sem saber de quem é o turno, só o caso da jogada avisa', () => {
  const fatos: FatoDoPasse[] = [
    { tipo: 'passo', passo: 'PrecombatMain' },
    { tipo: 'passo', passo: 'BeginCombat' },
  ]
  assert.deepEqual(avisos(fatos), [], 'sem `mesa`/`turno` não dá para dizer que o turno era seu')
})

test('o rastro não muda o objeto de entrada', () => {
  const inicio: RastroDoPasse = { ...RASTRO_VAZIO, passo: 'PrecombatMain', turnoDe: EU }
  const copia = { ...inicio }
  registrarNoRastro(inicio, { tipo: 'janela' }, EU)
  registrarNoRastro(inicio, { tipo: 'passo', passo: 'BeginCombat' }, EU)
  assert.deepEqual(inicio, copia)
})
