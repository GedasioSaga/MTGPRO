/**
 * O empacotador da mão — porta de `CardArea.java:94-183` (o ramo `isVertical`,
 * sem `maxCardsPerRow` configurado: é como `HandArea` usa a classe —
 * `HandArea.java:52-54` só chama `setVertical(true)`, nunca
 * `setMaxCardsPerRow` com valor positivo).
 *
 * NÃO é leque. A mão do Forge desktop empilha as cartas em COLUNA, retas, de
 * cima para baixo, e abre coluna nova à direita quando a coluna atual enche
 * (`CardArea.java:159-183`). Função pura, sem React — o mesmo desenho de
 * `PlayAreaInput`/`PlayAreaResult` em `forge/types.ts`, adaptado à mão.
 */

import { CARD, HAND_AREA } from '../skin.ts'
import type { CardView } from '../../../types/protocol.ts'
import type { Rect } from '../types.ts'

/**
 * `CardArea.VERT_CARD_SPACING_X` (`CardArea.java:55`) — folga ENTRE colunas,
 * como fração da largura da carta. `skin.ts` só capturou `HAND_AREA.
 * VERT_CARD_SPACING_Y` (a folga vertical, entre cartas na mesma coluna); esta
 * é a mesma classe Java, mesma medida, só que ainda não trazida para
 * `HAND_AREA`. Mora aqui, e não em `skin.ts`, porque só este arquivo a usa.
 */
const VERT_CARD_SPACING_X = 0.06

export interface HandAreaInput {
  /** As cartas da mão, na ordem em que o motor manda — vira a ordem de coluna. */
  cards: readonly CardView[]
  /** Área útil da faixa da mão, já descontada qualquer moldura do dock. */
  width: number
  height: number
}

export interface PlacedHandCard {
  card: CardView
  rect: Rect
  /**
   * Posição na sequência de empacotamento: 0 é a primeira carta. Cartas de
   * índice maior desenham por cima das anteriores — mesmo sentido do zOrder
   * decrescente de `CardArea.java:161-176`, só que expresso como "quanto maior,
   * mais na frente" em vez do z-order do Swing (lá, 0 é o topo da pilha).
   */
  order: number
}

export interface HandAreaResult {
  placed: PlacedHandCard[]
  /** A largura que a busca decrescente escolheu; a altura sai de `CARD.ASPECT_RATIO`. */
  cardWidth: number
  cardHeight: number
}

/**
 * Empacota `cards` dentro de `width`x`height`.
 *
 * Busca decrescente de `CARD.WIDTH_MAX` a `CARD.WIDTH_MIN`: para cada largura
 * candidata, tenta encaixar a coluna sem sobrepor; se transbordar, reduz o
 * espaçamento vertical até o teto de `HAND_AREA.MAX_COVERAGE` (nunca mais que
 * metade de cada carta coberta pela seguinte); se ainda não couber, tenta a
 * largura seguinte, menor.
 *
 * Desvio deliberado de `CardArea.java:150-156`: lá, quando a largura chega ao
 * mínimo sem caber, o `break` sai do laço ANTES de recalcular a geometria para
 * essa largura — o desenho final usa altura/espaçamento da iteração anterior
 * (largura+1), não da largura mínima de fato aceita. Aqui a geometria é sempre
 * recalculada para a largura que o laço aceita, inclusive no piso, para o
 * resultado nunca ficar geometricamente inconsistente consigo mesmo.
 */
export function packHand(input: HandAreaInput): HandAreaResult {
  const { cards, width, height } = input
  const count = cards.length

  if (count === 0) {
    // Sem carta, não há o que medir — devolve a largura máxima como neutra,
    // do mesmo jeito que o campo vazio faz (nenhuma decisão real acontece).
    return { placed: [], cardWidth: CARD.WIDTH_MAX, cardHeight: Math.round(CARD.WIDTH_MAX * CARD.ASPECT_RATIO) }
  }

  const availableRowHeight = height - HAND_AREA.GUTTER_Y * 2

  let cardWidth = CARD.WIDTH_MAX
  let cardHeight = 0
  let cardSpacingX = 0
  let cardSpacingY = 0
  let cardsPerColumn = 1

  for (;;) {
    cardHeight = Math.round(cardWidth * CARD.ASPECT_RATIO)
    cardSpacingX = Math.round(cardWidth * VERT_CARD_SPACING_X)
    cardSpacingY = cardHeight + Math.round(cardWidth * HAND_AREA.VERT_CARD_SPACING_Y)

    const maxColumns = Math.max(
      Math.floor((width - HAND_AREA.GUTTER_X * 2 + cardSpacingX) / (cardWidth + cardSpacingX)),
      1,
    )
    const availableCardsPerColumn = Math.floor((availableRowHeight - (cardHeight - cardSpacingY)) / cardSpacingY)
    cardsPerColumn = Math.max(availableCardsPerColumn, Math.ceil(count / maxColumns))

    let actualColumnHeight = Math.floor((cardsPerColumn - 1) * cardSpacingY + cardHeight)
    const overflow = actualColumnHeight - availableRowHeight
    if (overflow > 0) {
      const offsetY = Math.min(overflow / (cardsPerColumn - 1), cardHeight * HAND_AREA.MAX_COVERAGE)
      // `int -= float` em Java trunca ao converter de volta para `int`
      // (`CardArea.java:146`) — `Math.trunc` replica o mesmo arredondamento.
      cardSpacingY = Math.trunc(cardSpacingY - offsetY)
      actualColumnHeight = Math.floor((cardsPerColumn - 1) * cardSpacingY + cardHeight)
    }

    if (actualColumnHeight >= 0 && actualColumnHeight <= availableRowHeight) break
    if (cardWidth <= CARD.WIDTH_MIN) break
    cardWidth--
  }

  const placed: PlacedHandCard[] = []
  let x = HAND_AREA.GUTTER_X
  let y = HAND_AREA.GUTTER_Y
  let rowCount = 0

  cards.forEach((card, order) => {
    placed.push({ card, rect: { x: Math.floor(x), y, w: cardWidth, h: cardHeight }, order })
    y += cardSpacingY
    rowCount++
    if (rowCount === cardsPerColumn) {
      rowCount = 0
      x += cardWidth + cardSpacingX
      y = HAND_AREA.GUTTER_Y
    }
  })

  return { placed, cardWidth, cardHeight }
}
