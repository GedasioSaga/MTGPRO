import assert from 'node:assert/strict'
import { test } from 'node:test'
import type { CardView } from '../../../types/protocol.ts'
import { counterBadges } from '../../card/cardVisuals.ts'
import { descricaoDosMarcadores, desenhaSelos, seloDaEscolha, seloDoPt } from './selosDaCarta.ts'

/** Uma carta completa no campo; cada caso só diz o que a distingue. */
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

// O quadro da partida real (`tools/forge-ponte/roteiros/metallic-mimic.jsonl`):
// o Iron Myr entrou depois do Mimic e ganhou o marcador; o Gold Myr já estava.
const ironMyr = carta({
  id: 1, name: 'Iron Myr', power: 2, toughness: 2, basePower: 1, baseToughness: 1, counters: [['+1/+1', 1]],
})
const goldMyr = carta({ id: 2, name: 'Gold Myr', power: 1, toughness: 1, basePower: 1, baseToughness: 1 })
const mimic = carta({ id: 3, name: 'Metallic Mimic', power: 2, toughness: 1, basePower: 2, baseToughness: 1, chosenType: 'Myr' })
const nomes = new Map([[0, 'Ana'], [1, 'Bia']])

test('marcador: o +1/+1 do Myr vira selo no tom de bônus, e o -1/-1 no de perda', () => {
  assert.deepEqual(counterBadges(ironMyr), [{ kind: 'plusoneplusone', label: '+1/+1', tone: 'plus', count: 1 }])
  assert.deepEqual(counterBadges(carta({ id: 4, counters: [['-1/-1', 2]] })).map((b) => [b.tone, b.count]), [['minus', 2]])
  assert.deepEqual(counterBadges(goldMyr), [])
})

test('marcador: o rótulo acessível diz quantos e de quê, já que o selo é mudo', () => {
  assert.equal(descricaoDosMarcadores(counterBadges(ironMyr)), '1 marcador +1/+1')
  assert.equal(
    descricaoDosMarcadores(counterBadges(carta({ id: 5, counters: [['-1/-1', 2], ['Charge', 3], ['Oil', 1]] }))),
    '2 marcadores -1/-1, 3 marcadores de carga, 1 marcador OIL',
  )
  assert.equal(descricaoDosMarcadores([]), null)
})

test('P/T alterado: Iron Myr 2/2 sobre base 1/1 sai verde, com realce de alta', () => {
  const selo = seloDoPt(ironMyr, 60)
  assert.deepEqual(selo, {
    poder: 2, resistencia: 2, tomPoder: 'up', tomResistencia: 'up', impresso: null, realce: 'subiu',
  })
  // Carta grande: o impresso cabe ao lado ("era 1/1, agora 2/2").
  assert.equal(seloDoPt(ironMyr, 160)?.impresso, '1/1')
})

test('P/T igual ao impresso não ganha selo: a imagem já diz isso', () => {
  assert.equal(seloDoPt(goldMyr, 60), null)
  assert.equal(seloDoPt(mimic, 60), null)
})

test('P/T reduzido sai vermelho, e o que sobe num número e desce no outro é misto', () => {
  const encolhida = seloDoPt(carta({ id: 6, power: 0, toughness: 1, basePower: 1, baseToughness: 2 }), 60)
  assert.equal(encolhida?.realce, 'caiu')
  assert.equal(encolhida?.tomPoder, 'down')
  const trocada = seloDoPt(carta({ id: 7, power: 3, toughness: 1, basePower: 1, baseToughness: 2 }), 60)
  assert.equal(trocada?.realce, 'misto')
  assert.deepEqual([trocada?.tomPoder, trocada?.tomResistencia], ['up', 'down'])
  const soPoder = seloDoPt(carta({ id: 8, power: 4, toughness: 2, basePower: 2, baseToughness: 2 }), 60)
  assert.deepEqual([soPoder?.tomPoder, soPoder?.tomResistencia, soPoder?.realce], ['up', null, 'subiu'])
})

test('dano marcado: selo com o que sobra, em ferida, sem realce se o P/T não mudou', () => {
  const ferido = seloDoPt(carta({ id: 9, power: 3, toughness: 3, basePower: 3, baseToughness: 3, damage: 2 }), 60)
  assert.deepEqual(ferido, { poder: 3, resistencia: 1, tomPoder: null, tomResistencia: 'hurt', impresso: null, realce: null })
  // Com bônus e dano: o realce do bônus fica, a resistência é a que sobra.
  const ambos = seloDoPt({ ...ironMyr, damage: 1 }, 60)
  assert.deepEqual([ambos?.resistencia, ambos?.tomResistencia, ambos?.realce], [1, 'hurt', 'subiu'])
})

test('base desconhecida: no campo mostra o atual sem destaque, fora dele nada', () => {
  const animada = carta({ id: 10, power: 3, toughness: 3 })
  assert.deepEqual(seloDoPt(animada, 60), {
    poder: 3, resistencia: 3, tomPoder: null, tomResistencia: null, impresso: null, realce: null,
  })
  assert.equal(seloDoPt({ ...animada, zone: 'Graveyard' }, 60), null)
  assert.equal(seloDoPt(carta({ id: 11 }), 60), null)
})

test('escolha: o tipo do Metallic Mimic vira o selo "Myr"', () => {
  assert.deepEqual(seloDaEscolha(mimic, nomes), { texto: 'Myr', descricao: 'Tipo escolhido: Myr' })
})

test('escolha: carta nomeada, cores e jogador, e mais de uma juntas', () => {
  assert.equal(seloDaEscolha(carta({ id: 12, namedCards: ['Sol Ring'] }), nomes)?.texto, 'Sol Ring')
  assert.equal(seloDaEscolha(carta({ id: 13, chosenColors: ['green', 'white'] }), nomes)?.texto, 'verde, branco')
  assert.deepEqual(seloDaEscolha(carta({ id: 14, chosenPlayer: 1 }), nomes), {
    texto: 'Bia',
    descricao: 'Jogador escolhido: Bia',
  })
  assert.deepEqual(seloDaEscolha(carta({ id: 15, chosenType: 'Elf', chosenColors: ['red'] }), nomes), {
    texto: 'Elf · vermelho',
    descricao: 'Tipo escolhido: Elf; Cor escolhida: vermelho',
  })
})

test('escolha: carta sem escolha, ou de ponte antiga, não ganha selo', () => {
  assert.equal(seloDaEscolha(goldMyr, nomes), null)
  assert.equal(seloDaEscolha(carta({ id: 16, chosenType: '', chosenColors: [], namedCards: [], chosenPlayer: null }), nomes), null)
})

test('pilha: só a carta da frente desenha os selos, as de trás ficariam em lascas', () => {
  assert.equal(desenhaSelos({ stackIndex: 0, hidden: false }), true)
  assert.equal(desenhaSelos({ stackIndex: 1, hidden: false }), false)
  assert.equal(desenhaSelos({ stackIndex: 0, hidden: true }), false)
})
