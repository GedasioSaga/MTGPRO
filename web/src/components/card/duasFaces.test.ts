import assert from 'node:assert/strict'
import { test } from 'node:test'

import type { CardView, FaceView, GameView, PlayerView } from '../../types/protocol.ts'
import { comFaceReal, numerosDaFace, rotuloDaOutraFace, temOutraFace, viradaVistaPeloDono } from './duasFaces.ts'
import { estadoNaMesa } from '../forge/estadoNaMesa.ts'
import { buildMatchState, esquecerMesa } from '../forge/matchState.ts'

function carta(parcial: Partial<CardView> & { id: number }): CardView {
  return {
    name: `Carta ${parcial.id}`,
    manaCost: null, manaValue: 0, typeLine: null, oracleText: null, flavorText: null, colors: 0,
    power: null, toughness: null, basePower: null, baseToughness: null, loyalty: null,
    damage: 0, tapped: false, faceDown: false, summoningSick: false,
    attacking: null, blocking: [], blockedBy: [], counters: [], keywords: [],
    attachedTo: null, attachments: [], isToken: false, controller: 0, owner: 0,
    zone: 'Battlefield', artKey: null, rarity: null, setCode: null,
    isLegalTarget: false, isActionable: false, isCommander: false, commanderTax: null,
    ...parcial,
  }
}

function face(parcial: Partial<FaceView> & { name: string }): FaceView {
  return {
    manaCost: '', typeLine: null, oracleText: null, colors: 0,
    power: null, toughness: null, loyalty: null, artKey: parcial.name,
    ...parcial,
  }
}

function jogador(id: number): PlayerView {
  return {
    id, name: `Jogador ${id + 1}`, life: 40, poison: 0,
    manaPool: { colored: [0, 0, 0, 0, 0], colorless: 0 },
    handCount: 0, libraryCount: 90, graveyardCount: 0, exileCount: 0,
    landsPlayedThisTurn: 0, maxLandsPerTurn: 1,
    hasLost: false, isActive: id === 0, hasPriority: id === 0, commanderDamage: [],
  }
}

function mesa(cartas: readonly CardView[], campo: number[][]): GameView {
  return {
    turn: 5, step: 'PrecombatMain', stepLabel: 'Main 1', phase: 'PrecombatMain', activePlayer: 0, priorityPlayer: 0,
    outcome: 'Ongoing', players: campo.map((_, i) => jogador(i)), cards: cartas.map((c) => ({ ...c })),
    battlefield: campo, hands: campo.map(() => []), graveyards: campo.map(() => []),
    exiles: campo.map(() => []), command: campo.map(() => []), stack: [], prompt: null, logTail: [],
  }
}

const insectile = face({
  name: 'Insectile Aberration', typeLine: 'Creature — Human Insect', colors: 2, power: 3, toughness: 2,
  oracleText: 'Flying',
})
// Delver na mão: a ponte manda o verso em `otherFace`.
const delverNaMao = carta({
  id: 3, name: 'Delver of Secrets', manaCost: '{U}', typeLine: 'Creature — Human Wizard', colors: 2,
  power: 1, toughness: 1, basePower: 1, baseToughness: 1, zone: 'Hand', otherFace: insectile,
  artKey: 'Delver of Secrets',
})
// Já transformado no campo: o verso está para cima, a frente vai em `otherFace`.
const delverVirado = carta({
  id: 4, name: 'Insectile Aberration', typeLine: 'Creature — Human Insect', colors: 2,
  power: 3, toughness: 2, transformed: true, keywords: ['Flying'],
  otherFace: face({ name: 'Delver of Secrets', manaCost: '{U}', power: 1, toughness: 1 }),
})
// Morph do próprio jogador: virado para a mesa, mas o dono recebe a face real.
const morph = carta({
  id: 8, name: '', typeLine: 'Creature', power: 2, toughness: 2, faceDown: true,
  realFace: face({ name: 'Den Protector', manaCost: '{1}{G}', typeLine: 'Creature — Human Warrior', power: 2, toughness: 1 }),
})
const urso = carta({ id: 7, name: 'Grizzly Bears', power: 2, toughness: 2 })

test('Delver na mão tem a outra face, com P/T impresso do verso', () => {
  assert.equal(temOutraFace(delverNaMao), true)
  assert.equal(rotuloDaOutraFace(delverNaMao), 'Outra face')
  assert.equal(numerosDaFace(insectile), '3/2')
})

test('transformada mostra a frente; carta comum não tem outra face', () => {
  assert.equal(temOutraFace(delverVirado), true)
  assert.equal(rotuloDaOutraFace(delverVirado), 'Frente')
  assert.equal(temOutraFace(urso), false)
  assert.equal(numerosDaFace(face({ name: 'Emeria, Shattered Skyclave', typeLine: 'Land' })), null)
  assert.equal(numerosDaFace(face({ name: 'Nissa, Sage Animist', loyalty: 3 })), 'Lealdade 3')
})

test('o dono vê a face real do próprio morph, com o P/T de verdade (2/2)', () => {
  const vista = comFaceReal(morph)
  assert.equal(vista.faceDown, false)
  assert.equal(vista.name, 'Den Protector')
  assert.equal(vista.manaCost, '{1}{G}')
  assert.equal(vista.artKey, 'Den Protector')
  assert.equal(vista.power, 2)
  assert.equal(vista.toughness, 2)
  assert.equal(viradaVistaPeloDono(vista), true, 'o detalhe ainda sabe que é virada')
  // Sem face real (morph do oponente), continua virada.
  const alheio = { ...morph, realFace: null, name: null }
  assert.equal(comFaceReal(alheio), alheio)
  assert.equal(comFaceReal(urso), urso)
})

test('mesa marca a transformada e a virada que só o dono vê', () => {
  const transformada = estadoNaMesa(delverVirado, undefined)
  assert.equal(transformada?.tipo, 'transformada')
  assert.equal(transformada?.rotulo, 'Verso', 'curto: a carta na mesa tem 50px')
  assert.match(transformada?.descricao ?? '', /Delver of Secrets/)

  const virada = estadoNaMesa(morph, undefined)
  assert.equal(virada?.tipo, 'virada')
  assert.equal(virada?.rotulo, 'Virada')
  assert.match(virada?.descricao ?? '', /Den Protector/)

  // Fase ganha: em fase, o resto não importa até voltar.
  assert.equal(estadoNaMesa({ ...delverVirado, phasedOut: true }, undefined)?.tipo, 'fase')
  // Ponte antiga, sem os campos: nada muda.
  const antiga = carta({ id: 3 })
  delete antiga.otherFace
  delete antiga.transformed
  delete antiga.realFace
  assert.equal(estadoNaMesa(antiga, undefined), null)
  assert.equal(temOutraFace(antiga), false)
  assert.equal(comFaceReal(antiga), antiga)
})

test('transformar muda a carta estabilizada (o campo não congela)', () => {
  esquecerMesa()
  const antes = carta({ id: 4, name: 'Delver of Secrets', otherFace: insectile })
  buildMatchState(mesa([antes], [[4], []]), {}, 0)
  const depois = buildMatchState(mesa([{ ...antes, transformed: true }], [[4], []]), {}, 0)
  assert.equal(depois.seats[0]?.battlefield[0]?.transformed, true)
  const outraFace = buildMatchState(
    mesa([{ ...antes, transformed: true, otherFace: { ...insectile, power: 4 } }], [[4], []]), {}, 0,
  )
  assert.equal(outraFace.seats[0]?.battlefield[0]?.otherFace?.power, 4)
  const real = buildMatchState(mesa([{ ...antes, realFace: insectile }], [[4], []]), {}, 0)
  assert.equal(real.seats[0]?.battlefield[0]?.realFace?.name, 'Insectile Aberration')
})
