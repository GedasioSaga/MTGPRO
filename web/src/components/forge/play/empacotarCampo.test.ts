import assert from 'node:assert/strict'
import { test } from 'node:test'
import type { CardView } from '../../../types/protocol.ts'
import { CARD, PLAY_AREA } from '../skin.ts'
import type { PlayAreaInput, PlayAreaResult } from '../types.ts'
import { packPlayArea } from './empacotarCampo.ts'

function card(id: number, overrides: Partial<CardView> = {}): CardView {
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
    ...overrides,
  }
}

function baseInput(overrides: Partial<PlayAreaInput> = {}): PlayAreaInput {
  return {
    cards: [],
    width: 1200,
    height: 800,
    mirror: false,
    maxStackDepth: PLAY_AREA.DEFAULT_STACK_DEPTH,
    grouping: 'stack',
    ...overrides,
  }
}

function rectOf(result: PlayAreaResult, id: number) {
  const placed = result.placed.find((p) => p.card.id === id)
  assert.ok(placed, `carta ${id} deveria estar posicionada`)
  return placed.rect
}

test('campo vazio nao estoura e devolve resultado valido', () => {
  const result = packPlayArea(baseInput({ cards: [] }))
  assert.equal(result.placed.length, 0)
  assert.ok(result.contentHeight >= 0)
  assert.ok(result.cardWidth >= CARD.WIDTH_MIN)
  assert.ok(result.cardWidth <= CARD.WIDTH_MAX)
})

test('mirror inverte a ordem das faixas: terreno acima da criatura quando espelhado', () => {
  const land = card(1, { typeLine: 'Basic Land — Island', name: 'Island' })
  const creature = card(2, { typeLine: 'Creature — Bird', name: 'Crow', power: 1, toughness: 1 })

  const notMirrored = packPlayArea(baseInput({ cards: [land, creature], mirror: false, width: 2000, height: 1200 }))
  const mirrored = packPlayArea(baseInput({ cards: [land, creature], mirror: true, width: 2000, height: 1200 }))

  // Nao espelhado (campo local): criatura vem antes de terreno -> criatura mais acima (y menor).
  assert.ok(rectOf(notMirrored, 2).y < rectOf(notMirrored, 1).y)
  // Espelhado (campo do oponente): terreno vem antes de criatura -> terreno mais acima.
  assert.ok(rectOf(mirrored, 1).y < rectOf(mirrored, 2).y)
})

test('profundidade da pilha respeita maxStackDepth e marca o excedente como hidden', () => {
  const lands = [1, 2, 3, 4, 5].map((id) => card(id, { typeLine: 'Basic Land — Forest', name: 'Forest' }))
  const result = packPlayArea(baseInput({ cards: lands, maxStackDepth: 2, width: 2000, height: 1200 }))

  assert.equal(result.placed.length, 5)
  const visible = result.placed.filter((p) => !p.hidden)
  const hidden = result.placed.filter((p) => p.hidden)
  assert.equal(visible.length, 2)
  assert.equal(hidden.length, 3)
  for (const p of result.placed) assert.equal(p.stackSize, 5)
})

test('a largura escolhida cabe na area visivel quando ha espaco de sobra', () => {
  const cards = [1, 2, 3].map((id) => card(id, { typeLine: 'Artifact', name: `Relic${id}` }))
  const width = 2000
  const height = 1200
  const result = packPlayArea(baseInput({ cards, width, height }))

  // Com folga generosa a busca binaria deve convergir para a largura maxima.
  assert.equal(result.cardWidth, CARD.WIDTH_MAX)
  for (const p of result.placed) {
    assert.ok(p.rect.x + p.rect.w <= width)
    assert.ok(p.rect.y + p.rect.h <= height)
  }
})

// Achado ao empilhar faixas de oponente (12/10/2026): numa faixa baixa, nem
// a carta mínima cabe, a busca binária não acha largura boa, e o caminho de
// recurso arrumava as FICHAS duas vezes — elas já tinham sido redistribuídas
// para criatura/"outros" e ainda entravam de novo como faixa de ficha. Na
// tela: ficha desenhada em dobro e o React reclamando de chave repetida.
test('faixa baixa demais para a carta minima nao desenha ficha duas vezes', () => {
  const lands = [1, 2, 3, 4].map((id) => card(id, { typeLine: 'Basic Land — Swamp', name: 'Swamp' }))
  const zumbis = [5, 6, 7].map((id) =>
    card(id, { typeLine: 'Creature — Zombie Token', name: 'Zombie', isToken: true, power: 2, toughness: 2 }),
  )
  const tesouro = card(8, { typeLine: 'Artifact — Treasure Token', name: 'Treasure', isToken: true })
  const creature = card(9, { typeLine: 'Creature — Vampire', name: 'Vampire', power: 2, toughness: 2 })
  const cards = [...lands, ...zumbis, tesouro, creature]

  const result = packPlayArea(baseInput({ cards, width: 800, height: 120, mirror: true }))
  const ids = result.placed.map((p) => p.card.id)
  assert.equal(ids.length, cards.length, 'cada carta exatamente uma vez')
  assert.equal(new Set(ids).size, cards.length)
})

test('pilhas de Other ficam alinhadas a direita da linha', () => {
  const artifact = card(1, { typeLine: 'Artifact', name: 'Sol Ring' })
  const width = 1000
  const result = packPlayArea(baseInput({ cards: [artifact], width, height: 800 }))

  const rect = rectOf(result, 1)
  assert.ok(rect.x + rect.w <= width)
  // Colada a direita: fica no metade direita da area, longe da margem esquerda.
  assert.ok(rect.x > width / 2)
})

// Trava o gap medido: "a faixa direita do campo nao converte espaco em
// informacao" (`PlayArea.java:426,443-457,609-632`). Terreno, criatura,
// ficha e "outros" numa area larga e baixa (formato real da celula do
// campo) NAO podem virar 4 faixas — ficha se redistribui para a faixa de
// criatura (`:443-457`) e "outros" tenta caber no fim de uma faixa
// existente antes de virar linha propria (`:609-632`, `planOthersRow`).
// Sem essa reducao a busca binaria e obrigada a caber 4 alturas de carta
// numa celula que so tem altura para ~2, e escolhe uma largura minuscula.
test('terreno + criatura + ficha + encantamento numa area larga e baixa cabem em ate 2 faixas', () => {
  const land = card(1, { typeLine: 'Basic Land — Forest', name: 'Forest' })
  const creature = card(2, { typeLine: 'Creature — Bird', name: 'Crow', power: 1, toughness: 1 })
  // Ficha de criatura: `isToken` true e `isCreature` true, como
  // `RowType.Creature.isGoodFor` exige em `PlayArea.java:448`.
  const token = card(3, {
    typeLine: 'Creature — Soldier Token',
    name: 'Soldier',
    isToken: true,
    power: 1,
    toughness: 1,
  })
  const enchantment = card(4, { typeLine: 'Enchantment', name: 'Necropotence' })
  // Formato da celula medida no DOM real (fixture forge3p): larga e baixa.
  const width = 800
  const height = 430
  const result = packPlayArea(baseInput({ cards: [land, creature, token, enchantment], width, height }))

  assert.equal(result.placed.length, 4)
  for (const p of result.placed) {
    assert.ok(p.rect.x + p.rect.w <= width)
    assert.ok(p.rect.y + p.rect.h <= height)
  }

  // Numero de faixas = numero de valores distintos de `rect.y` entre as
  // cartas (todas as pilhas aqui tem tamanho 1, entao nao ha deslocamento
  // vertical dentro da pilha para confundir a contagem).
  const rowYs = new Set(result.placed.map((p) => p.rect.y))
  assert.ok(rowYs.size <= 2, `esperava no maximo 2 faixas, achou ${rowYs.size}`)
  assert.ok(result.cardWidth > 120, `esperava largura de carta > 120px, achou ${result.cardWidth}`)
})

test('cada carta sabe quem esta na mesma pilha, inclusive as escondidas', () => {
  // Shift+clique na pilha de ataque precisa dos ids da pilha inteira, e a
  // carta escondida atras do teto de profundidade tambem ataca.
  const goblin = (id: number): CardView =>
    card(id, { typeLine: 'Token Creature — Goblin', name: 'Goblin', isToken: true, power: 1, toughness: 1 })
  const ids = [1, 2, 3, 4, 5, 6, 7]
  const result = packPlayArea(baseInput({ cards: ids.map(goblin), maxStackDepth: 4 }))
  for (const placed of result.placed) {
    assert.deepEqual([...placed.stackIds].sort((a, b) => a - b), ids)
  }
})
