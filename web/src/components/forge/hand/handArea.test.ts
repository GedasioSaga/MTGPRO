import assert from 'node:assert/strict'
import { test } from 'node:test'
import type { CardView } from '../../../types/protocol.ts'
import { CARD, HAND_AREA } from '../skin.ts'
import { packHand } from './handArea.ts'

function card(id: number): CardView {
  return {
    id,
    name: `Card ${id}`,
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
    zone: 'Hand',
    artKey: null,
    rarity: null,
    setCode: null,
    isLegalTarget: false,
    isActionable: false,
    isCommander: false,
    commanderTax: null,
  }
}

const SEVEN = Array.from({ length: 7 }, (_, i) => card(i))

test('mão vazia não estoura e devolve largura máxima como neutra', () => {
  const result = packHand({ cards: [], width: 1000, height: 300 })
  assert.deepEqual(result.placed, [])
  assert.equal(result.cardWidth, CARD.WIDTH_MAX)
  assert.equal(result.cardHeight, Math.round(CARD.WIDTH_MAX * CARD.ASPECT_RATIO))
})

test('mão que cabe sem sobreposição: espaçamento pleno, largura máxima', () => {
  // width=310 só cabe UMA coluna de cartas a 300px (GUTTER_X*2=10 + 300 = 310);
  // height=3200 sobra de propósito, para não haver pressão nenhuma de altura.
  const result = packHand({ cards: SEVEN, width: 310, height: 3200 })

  assert.equal(result.cardWidth, CARD.WIDTH_MAX)
  assert.equal(result.cardHeight, 420) // round(300 * 1.4)
  assert.equal(result.placed.length, 7)

  const fullSpacing = result.cardHeight + Math.round(result.cardWidth * HAND_AREA.VERT_CARD_SPACING_Y)
  for (let i = 0; i < result.placed.length; i++) {
    const p = result.placed[i]
    assert.equal(p.card.id, i, 'ordem de coluna preserva a ordem de entrada')
    assert.equal(p.order, i)
    assert.equal(p.rect.x, HAND_AREA.GUTTER_X, 'coluna única: todas na mesma coluna')
    assert.equal(p.rect.w, result.cardWidth)
    assert.equal(p.rect.h, result.cardHeight)
    if (i > 0) {
      const gap = p.rect.y - result.placed[i - 1].rect.y
      assert.equal(gap, fullSpacing, 'sem pressão de altura, o espaçamento é o pleno (sem sobrepor)')
      assert.ok(gap >= result.cardHeight, 'espaçamento pleno nunca sobrepõe')
    }
  }
})

test('mão que só cabe com sobreposição: cobertura nunca passa de 50%', () => {
  // Mesma coluna única (width=310), mas altura reduzida o bastante para forçar
  // sobreposição — sem chegar a precisar encolher a largura da carta.
  const result = packHand({ cards: SEVEN, width: 310, height: 2200 })

  assert.equal(result.cardWidth, CARD.WIDTH_MAX, 'a sobreposição sozinha resolveu; não precisou encolher a carta')
  const gap = result.placed[1].rect.y - result.placed[0].rect.y
  assert.ok(gap < result.cardHeight, 'há sobreposição de fato')
  const coverage = (result.cardHeight - gap) / result.cardHeight
  assert.ok(coverage <= HAND_AREA.MAX_COVERAGE, `cobertura ${coverage} não pode passar de ${HAND_AREA.MAX_COVERAGE}`)
})

test('mão espremida no teto de sobreposição (HAND_AREA.MAX_COVERAGE): cobertura ainda não passa de 50%', () => {
  // height=1870 (availableRowHeight=1860) é o ponto exato em que o desconto de
  // espaçamento bate no teto de HAND_AREA.MAX_COVERAGE e AINDA assim cabe sem
  // encolher a carta — o caso mais apertado que não precisa de largura menor.
  const atCap = packHand({ cards: SEVEN, width: 310, height: 1870 })
  assert.equal(atCap.cardWidth, CARD.WIDTH_MAX)
  const gapAtCap = atCap.placed[1].rect.y - atCap.placed[0].rect.y
  const coverageAtCap = (atCap.cardHeight - gapAtCap) / atCap.cardHeight
  assert.ok(coverageAtCap <= HAND_AREA.MAX_COVERAGE)

  // Abaixo do ponto de equilíbrio o teto IMPEDE reduzir mais o espaçamento —
  // por isso a largura da carta é forçada a encolher no próximo passo do laço
  // em vez de cobrir mais que a metade.
  const belowCap = packHand({ cards: SEVEN, width: 310, height: 1800 })
  assert.ok(belowCap.cardWidth < CARD.WIDTH_MAX, 'sem mais espaço para reduzir espaçamento, a largura encolhe')
})

test('mão grande demais força a largura ao mínimo (CARD.WIDTH_MIN), sem estourar', () => {
  const result = packHand({ cards: SEVEN, width: 100, height: 100 })

  assert.equal(result.cardWidth, CARD.WIDTH_MIN)
  assert.equal(result.cardHeight, Math.round(CARD.WIDTH_MIN * CARD.ASPECT_RATIO))
  assert.equal(result.placed.length, 7)

  // Mesmo no piso de largura, o teto de cobertura continua valendo — é a
  // mesma regra aplicada em toda largura candidata do laço, não só na maior.
  const gap = result.placed[1].rect.y - result.placed[0].rect.y
  const coverage = (result.cardHeight - gap) / result.cardHeight
  assert.ok(coverage <= HAND_AREA.MAX_COVERAGE)
})

test('uma carta só não divide por zero nem estoura (coluna com 1 card)', () => {
  const result = packHand({ cards: [card(0)], width: 310, height: 50 })
  assert.equal(result.placed.length, 1)
  assert.ok(Number.isFinite(result.placed[0].rect.y))
  assert.ok(Number.isFinite(result.cardWidth))
})
