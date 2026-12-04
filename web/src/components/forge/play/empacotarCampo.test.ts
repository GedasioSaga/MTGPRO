import assert from 'node:assert/strict'
import { test } from 'node:test'
import type { CardView } from '../../../types/protocol.ts'
import { CARD, PLAY_AREA } from '../skin.ts'
import type { PlayAreaInput, PlayAreaResult } from '../types.ts'
import { packPlayArea, separarAnexos } from './empacotarCampo.ts'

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

test('pilha de 150 fichas: 4 visiveis, as escondidas atras da ultima visivel e abaixo dela', () => {
  // `PlayArea` desenha a carta `hidden` como caixa vazia, sem `CardFace`
  // (`CartaEscondidaNaPilha`), e isso so e invisivel se ela ficar no ponto da
  // ultima carta visivel, por baixo de todas as visiveis. Virar a pilha inteira
  // (atacar com tudo) nao pode separar as fichas em pilhas novas.
  const goblin = (id: number, tapped: boolean): CardView =>
    card(id, { typeLine: 'Token Creature — Goblin', name: 'Goblin', isToken: true, power: 1, toughness: 1, tapped })
  const ids = Array.from({ length: 150 }, (_, i) => i + 1)
  for (const tapped of [false, true]) {
    const result = packPlayArea(baseInput({ cards: ids.map((id) => goblin(id, tapped)), maxStackDepth: 4 }))
    const visiveis = result.placed.filter((p) => !p.hidden)
    const escondidas = result.placed.filter((p) => p.hidden)
    assert.equal(visiveis.length, 4)
    assert.equal(escondidas.length, 146)
    const frente = visiveis.find((p) => p.stackIndex === 0)
    assert.ok(frente)
    assert.equal(frente.stackSize, 150, 'o distintivo ×N sai da carta da frente')
    const ultima = visiveis.find((p) => p.stackIndex === 3)
    assert.ok(ultima)
    const camadaMinimaVisivel = Math.min(...visiveis.map((p) => p.camada))
    for (const p of escondidas) {
      assert.deepEqual(p.rect, ultima.rect)
      assert.ok(p.camada < camadaMinimaVisivel)
    }
  }
})

// --- Anexos (equipamento, aura, fortificação) --------------------------------
// Relato jogando no motor do Forge: "equipei um equipamento numa criatura e o
// equipamento não foi anexado visualmente". A ponte já mandava `attachedTo` e
// `attachments` certos; o campo é que ignorava os dois e dava vaga própria ao
// equipamento, na ponta da linha.

function equipada(): { goblin: CardView; espada: CardView; adaga: CardView } {
  const goblin = card(1, {
    typeLine: 'Creature — Goblin', name: 'Goblin Piledriver', power: 4, toughness: 3,
    basePower: 1, baseToughness: 2, attachments: [2, 3],
  })
  const espada = card(2, { typeLine: 'Artifact — Equipment', name: 'Bonesplitter', attachedTo: 1 })
  const adaga = card(3, { typeLine: 'Artifact — Equipment', name: 'Short Sword', attachedTo: 1 })
  return { goblin, espada, adaga }
}

function placedOf(result: PlayAreaResult, id: number) {
  const placed = result.placed.find((p) => p.card.id === id)
  assert.ok(placed, `carta ${id} deveria estar posicionada`)
  return placed
}

test('criatura com 2 equipamentos: os anexos saem da fila e ficam presos ao hospedeiro', () => {
  const { goblin, espada, adaga } = equipada()
  const terreno = card(4, { typeLine: 'Basic Land — Mountain', name: 'Mountain' })

  const separado = separarAnexos([espada, goblin, adaga, terreno])
  assert.deepEqual(separado.soltas.map((c) => c.id), [1, 4], 'só hospedeiro e terreno têm vaga própria')
  assert.deepEqual(separado.anexosDe.get(1)?.map((c) => c.id), [2, 3], 'na ordem de `attachments`')

  const result = packPlayArea(baseInput({ cards: [espada, goblin, adaga, terreno], width: 2000, height: 1200 }))
  assert.equal(result.placed.length, 4, 'nenhuma carta some')

  const host = placedOf(result, 1)
  const primeiro = placedOf(result, 2)
  const segundo = placedOf(result, 3)
  assert.equal(host.hospedeiro, null)
  assert.equal(primeiro.hospedeiro, goblin)
  assert.equal(segundo.hospedeiro, goblin)

  // Mesma coluna do hospedeiro, subindo em escada: o primeiro anexo logo
  // acima dele, o segundo mais acima ainda — e nenhum ocupa vaga ao lado.
  assert.equal(primeiro.rect.x, host.rect.x)
  assert.equal(segundo.rect.x, host.rect.x)
  assert.ok(primeiro.rect.y < host.rect.y)
  assert.ok(segundo.rect.y < primeiro.rect.y)
  assert.equal(host.rect.y - primeiro.rect.y, primeiro.rect.y - segundo.rect.y, 'degraus iguais')
  // O degrau mostra a moldura do topo, não a carta inteira.
  assert.ok(host.rect.y - primeiro.rect.y < host.rect.h / 4)

  // Pintura: hospedeiro na frente, depois o anexo mais próximo dele.
  assert.ok(host.camada > primeiro.camada)
  assert.ok(primeiro.camada > segundo.camada)
  assert.ok(segundo.camada >= 1)

  // Ordem da lista (DOM e Tab): o hospedeiro, e então os anexos dele.
  const ordem = result.placed.map((p) => p.card.id)
  assert.deepEqual(ordem.slice(ordem.indexOf(1), ordem.indexOf(1) + 3), [1, 2, 3])
})

test('hospedeiro nunca empilha com as cópias iguais, nem na faixa de terreno', () => {
  const forest = (id: number, extra: Partial<CardView> = {}): CardView =>
    card(id, { typeLine: 'Basic Land — Forest', name: 'Forest', ...extra })
  const sprawl = card(9, { typeLine: 'Enchantment — Aura', name: 'Utopia Sprawl', attachedTo: 2 })
  const cards = [forest(1), forest(2, { attachments: [9] }), forest(3), sprawl]

  const result = packPlayArea(baseInput({ cards, width: 2000, height: 1200 }))
  assert.equal(placedOf(result, 2).stackSize, 1, 'a Forest encantada fica sozinha')
  assert.equal(placedOf(result, 1).stackSize, 2, 'as outras duas continuam empilhadas')
  assert.equal(placedOf(result, 9).hospedeiro?.id, 2)
})

test('anexo com hospedeiro fora deste campo continua solto, com vaga própria', () => {
  // Aura do oponente numa criatura minha: ela mora no campo do oponente, o
  // hospedeiro (id 50) não está nesta lista.
  const aura = card(7, { typeLine: 'Enchantment — Aura', name: 'Unhallowed Pact', attachedTo: 50 })
  const criatura = card(8, { typeLine: 'Creature — Zombie', name: 'Zombie', power: 2, toughness: 2 })

  const separado = separarAnexos([aura, criatura])
  assert.deepEqual(separado.soltas.map((c) => c.id), [7, 8])
  assert.equal(separado.anexosDe.size, 0)

  const result = packPlayArea(baseInput({ cards: [aura, criatura], width: 2000, height: 1200 }))
  const solta = placedOf(result, 7)
  assert.equal(solta.hospedeiro, null)
  // Vaga própria de "outros": colada à direita, longe da criatura.
  assert.notEqual(solta.rect.x, placedOf(result, 8).rect.x)
})

test('corrente e ciclo de dado ruim: tudo continua no campo', () => {
  // Aura num equipamento que está numa criatura: os dois atrás da criatura.
  const criatura = card(1, { typeLine: 'Creature — Goblin', name: 'Goblin', power: 1, toughness: 1, attachments: [2] })
  const equipamento = card(2, { typeLine: 'Artifact — Equipment', name: 'Bonesplitter', attachedTo: 1, attachments: [3] })
  const aura = card(3, { typeLine: 'Enchantment — Aura', name: 'Spreading Algae', attachedTo: 2 })
  const corrente = separarAnexos([criatura, equipamento, aura])
  assert.deepEqual(corrente.soltas.map((c) => c.id), [1])
  assert.deepEqual(corrente.anexosDe.get(1)?.map((c) => c.id), [2, 3])

  // A presa em B, B presa em A: nenhum é raiz; o primeiro vira.
  const a = card(5, { typeLine: 'Artifact', name: 'A', attachedTo: 6 })
  const b = card(6, { typeLine: 'Artifact', name: 'B', attachedTo: 5 })
  const result = packPlayArea(baseInput({ cards: [a, b], width: 2000, height: 1200 }))
  assert.deepEqual(result.placed.map((p) => p.card.id).sort((x, y) => x - y), [5, 6])
})

// --- Canto reservado (zona de comando e dano de comandante) ------------------
// O canto do campo (`Field.tsx`) mostra o comandante, os selos e o dano de
// comandante, e o comandante é botão. Carta que o empacotador punha debaixo
// dele não recebia o clique: abria a zona de comando em vez de atacar ou mirar.

interface Retangulo {
  x: number
  y: number
  w: number
  h: number
}

function cruza(a: Retangulo, b: Retangulo): boolean {
  return a.x < b.x + b.w && b.x < a.x + a.w && a.y < b.y + b.h && b.y < a.y + a.h
}

function cartasSobOCanto(result: PlayAreaResult, canto: Retangulo): number[] {
  return result.placed.filter((p) => !p.hidden && cruza(p.rect, canto)).map((p) => p.card.id)
}

const criatura = (id: number): CardView =>
  card(id, { typeLine: 'Creature — Goblin', name: `Goblin ${id}`, power: 1, toughness: 1 })
const artefato = (id: number): CardView => card(id, { typeLine: 'Artifact', name: `Relic ${id}` })
const terreno = (id: number): CardView => card(id, { typeLine: 'Land', name: `Land ${id}` })

test('campo local: nenhuma carta debaixo do canto de cima a direita', () => {
  // Formato da faixa local da mesa de 4 (?fixture=forgeComando): 800 x 180.
  const width = 800
  const height = 180
  const canto = { largura: 180, altura: 58 }
  const cards = [...[1, 2, 3, 4, 5, 6].map(criatura), artefato(20), artefato(21)]
  const result = packPlayArea(baseInput({ cards, width, height, canto }))
  const area = { x: width - canto.largura, y: 0, w: canto.largura, h: canto.altura }
  assert.deepEqual(cartasSobOCanto(result, area), [])
  assert.equal(result.placed.length, cards.length)
  // Sem o canto, o artefato colado à direita da primeira linha caía nele.
  const semCanto = packPlayArea(baseInput({ cards, width, height }))
  assert.notDeepEqual(cartasSobOCanto(semCanto, area), [])
})

test('campo espelhado: nenhuma carta debaixo do canto de baixo a direita', () => {
  const width = 800
  const height = 180
  const canto = { largura: 390, altura: 32 }
  const cards = [...[1, 2, 3, 4, 5].map(terreno), ...[11, 12, 13, 14, 15, 16, 17, 18, 19].map(criatura)]
  const result = packPlayArea(baseInput({ cards, width, height, mirror: true, canto }))
  const area = { x: width - canto.largura, y: height - canto.altura, w: canto.largura, h: canto.altura }
  assert.deepEqual(cartasSobOCanto(result, area), [])
  assert.equal(result.placed.length, cards.length)
  const semCanto = packPlayArea(baseInput({ cards, width, height, mirror: true }))
  assert.notDeepEqual(cartasSobOCanto(semCanto, area), [])
})

test('canto que as cartas nao alcancam nao muda nada', () => {
  const cards = [criatura(1), criatura(2), terreno(3)]
  const input = baseInput({ cards, width: 800, height: 180 })
  const comCanto = packPlayArea({ ...input, canto: { largura: 180, altura: 58 } })
  assert.deepEqual(comCanto, packPlayArea(input))
})

test('canto largo demais para caber carta ao lado: as cartas descem, sem encolher ate o minimo', () => {
  const width = 800
  const height = 400
  const canto = { largura: width - 10, altura: 40 }
  const cards = [...[1, 2, 3].map(criatura), artefato(20)]
  const result = packPlayArea(baseInput({ cards, width, height, canto }))
  assert.deepEqual(cartasSobOCanto(result, { x: width - canto.largura, y: 0, w: canto.largura, h: canto.altura }), [])
  assert.ok(result.cardWidth > CARD.WIDTH_MIN, `largura ${result.cardWidth}`)
  for (const p of result.placed) assert.ok(p.rect.y + p.rect.h <= height)
})

test('escolha ao entrar diferente nao empilha: a pilha esconderia o selo da de tras', () => {
  // Dois Metallic Mimic, um Myr e um Elf; e duas Cavern of Souls. So a carta
  // da frente desenha o selo da escolha, entao escolhas diferentes ficam lado a lado.
  const mimic = (id: number, chosenType: string): CardView =>
    card(id, {
      name: 'Metallic Mimic', typeLine: 'Artifact Creature — Shapeshifter',
      power: 2, toughness: 1, basePower: 2, baseToughness: 1, chosenType,
    })
  const caverna = (id: number, chosenType: string): CardView =>
    card(id, { name: 'Cavern of Souls', typeLine: 'Land', chosenType })
  const pilhaDe = (result: PlayAreaResult, id: number): number[] =>
    [...(result.placed.find((p) => p.card.id === id)?.stackIds ?? [])].sort((a, b) => a - b)

  const diferentes = packPlayArea(baseInput({ cards: [mimic(1, 'Myr'), mimic(2, 'Elf'), caverna(3, 'Myr'), caverna(4, 'Elf')] }))
  assert.deepEqual(pilhaDe(diferentes, 1), [1])
  assert.deepEqual(pilhaDe(diferentes, 3), [3])

  const iguais = packPlayArea(baseInput({ cards: [mimic(1, 'Myr'), mimic(2, 'Myr'), caverna(3, 'Myr'), caverna(4, 'Myr')] }))
  assert.deepEqual(pilhaDe(iguais, 1), [1, 2])
  assert.deepEqual(pilhaDe(iguais, 3), [3, 4])
})
