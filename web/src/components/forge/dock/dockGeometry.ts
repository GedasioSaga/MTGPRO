/**
 * Geometria pura do dock: fração -> pixel, divisão, redimensionamento,
 * rearranjo e o preenchimento de buraco que sobra quando uma célula esvazia.
 *
 * Nada aqui importa React. É o que faz esta lógica testável sem montar um
 * componente, e é a peça que espelha `SResizingUtil.java` e
 * `SRearrangingUtil.java` do Forge desktop — as duas classes que o dock
 * original usa para as mesmas quatro operações.
 */

import type { CellRect, DocId, DockCell, DockLayout } from '../layout.ts'
import { DOCK } from '../skin.ts'

/** Retângulo em pixels já resolvidos — canto superior esquerdo mais tamanho. */
export interface PxRect {
  left: number
  top: number
  width: number
  height: number
}

/** Tolerância para comparar frações que deveriam ser a mesma aresta. */
const EPS = 1e-4

function closeTo(a: number, b: number): boolean {
  return Math.abs(a - b) < EPS
}

/**
 * Converte um retângulo em fração para pixel arredondando as BORDAS, nunca a
 * largura.
 *
 * `SResizingUtil.java:153-158` arredonda cada aresta com `Math.round` antes de
 * subtrair, exatamente para isto: duas células contíguas compartilham a MESMA
 * fração de aresta (`x+w` de uma é o `x` da vizinha, `layout.ts:8-13`), então
 * arredondar a aresta de cada uma separadamente devolve o mesmo pixel dos dois
 * lados. Arredondar a largura primeiro e somar ao `x` acumula erro e abre uma
 * fresta de 1px entre células vizinhas — o defeito que este arquivo existe
 * para não ter.
 */
export function cellPixelRect(rect: CellRect, area: { w: number; h: number }): PxRect {
  const left = Math.round(rect.x * area.w)
  const top = Math.round(rect.y * area.h)
  const right = Math.round((rect.x + rect.w) * area.w)
  const bottom = Math.round((rect.y + rect.h) * area.h)
  return { left, top, width: right - left, height: bottom - top }
}

/** Retângulos em pixel de todas as células do layout, indexados por `id`. */
export function layoutPixelRects(
  layout: DockLayout,
  area: { w: number; h: number },
): Record<string, PxRect> {
  const out: Record<string, PxRect> = {}
  for (const cell of layout) out[cell.id] = cellPixelRect(cell.rect, area)
  return out
}

// ---------------------------------------------------------------------------
// Redimensionamento (SResizingUtil.java:204-393)
// ---------------------------------------------------------------------------

export type SeamAxis = 'x' | 'y'

/**
 * Uma aresta interna do dock, com todas as células que a tocam dos dois
 * lados. Arrastar esta aresta move TODAS elas juntas — não só a vizinha
 * imediata da célula onde o usuário pegou a alça.
 */
export interface Seam {
  axis: SeamAxis
  /** Posição da aresta em fração 0..1. */
  pos: number
  /** Células do lado esquerdo/cima — crescem quando a aresta anda para +. */
  before: string[]
  /** Células do lado direito/baixo — encolhem quando a aresta anda para +. */
  after: string[]
}

function otherAxisRange(cell: DockCell, axis: SeamAxis): [number, number] {
  return axis === 'x'
    ? [cell.rect.y, cell.rect.y + cell.rect.h]
    : [cell.rect.x, cell.rect.x + cell.rect.w]
}

function edgeValue(cell: DockCell, axis: SeamAxis, side: 'before' | 'after'): number {
  if (axis === 'x') return side === 'before' ? cell.rect.x + cell.rect.w : cell.rect.x
  return side === 'before' ? cell.rect.y + cell.rect.h : cell.rect.y
}

/**
 * Fecho transitivo das células que tocam a aresta `pos`.
 *
 * Parte do intervalo (no eixo perpendicular) da célula que o usuário pegou e
 * cresce enquanto achar célula nova que entre na mesma aresta. O critério de
 * "entrar" é diferente nos dois eixos, e é a diferença que importa aqui:
 *
 * - **Aresta vertical (`x`, muda LARGURA): basta TOCAR.** Uma coluna feita de
 *   três células empilhadas (`c-reports`/`c-dock`/`c-message` no layout
 *   padrão) se move inteira quando se arrasta a borda de só uma delas — a
 *   coluna é uma coisa só, e o Forge também a trata assim.
 * - **Aresta horizontal (`y`, muda ALTURA): precisa SOBREPOR.** Cada coluna
 *   tem os seus divisores. No layout padrão o topo do Prompt (coluna da
 *   esquerda) e o topo da mão (coluna do meio) caem na MESMA altura, 0.732, e
 *   as duas células só se encostam no canto `x = 0.2`. Com "tocar" valendo
 *   também aqui, arrastar uma levava a outra junto — o relato de 12/10/2026:
 *   "se eu aumento o Prompt, a mão também aumenta". Com sobreposição, o fecho
 *   para no canto, e o que cresce é só a coluna onde o usuário pegou.
 *
 * O resultado continua sendo uma aresta íntegra: o fecho só para quando as
 * células dos dois lados cobrem exatamente o mesmo intervalo (célula que
 * atravessasse a ponta dele sobreporia o intervalo e entraria no fecho).
 */
function collectSeam(
  layout: DockLayout,
  axis: SeamAxis,
  pos: number,
  seedRange: [number, number],
): { before: DockCell[]; after: DockCell[] } {
  const bastaTocar = axis === 'x'
  let range = seedRange
  const before: DockCell[] = []
  const after: DockCell[] = []
  let grown = true
  while (grown) {
    grown = false
    for (const cell of layout) {
      const [lo, hi] = otherAxisRange(cell, axis)
      // TOCAR, na largura: células empilhadas de uma coluna são contíguas por
      // definição num layout íntegro — a fatia de uma começa exatamente onde
      // a da outra termina, então elas NUNCA se sobrepõem em área. Exigir
      // sobreposição ali faria o fecho nunca crescer além da célula pega.
      const entra = bastaTocar
        ? lo <= range[1] + EPS && hi >= range[0] - EPS
        : lo < range[1] - EPS && hi > range[0] + EPS
      if (!entra) continue
      if (closeTo(edgeValue(cell, axis, 'before'), pos) && !before.includes(cell)) {
        before.push(cell)
        grown = true
      }
      if (closeTo(edgeValue(cell, axis, 'after'), pos) && !after.includes(cell)) {
        after.push(cell)
        grown = true
      }
    }
    if (grown) {
      const all = [...before, ...after]
      const los = all.map((c) => otherAxisRange(c, axis)[0])
      const his = all.map((c) => otherAxisRange(c, axis)[1])
      range = [Math.min(range[0], ...los), Math.max(range[1], ...his)]
    }
  }
  return { before, after }
}

/**
 * Encontra a aresta que a borda direita/inferior de `cellId` pertence, com
 * todas as células que ela toca dos dois lados.
 *
 * `null` quando o lado de fora não existe (a célula encosta na borda do
 * container) — não há o que redimensionar ali.
 */
export function findSeam(layout: DockLayout, cellId: string, edge: 'right' | 'bottom'): Seam | null {
  const cell = layout.find((c) => c.id === cellId)
  if (!cell) return null
  const axis: SeamAxis = edge === 'right' ? 'x' : 'y'
  const pos = axis === 'x' ? cell.rect.x + cell.rect.w : cell.rect.y + cell.rect.h
  const seedRange: [number, number] = otherAxisRange(cell, axis)
  const { before, after } = collectSeam(layout, axis, pos, seedRange)
  if (before.length === 0 || after.length === 0) return null
  return { axis, pos, before: before.map((c) => c.id), after: after.map((c) => c.id) }
}

/**
 * Aplica um deslocamento (em fração) a uma aresta já resolvida por
 * `findSeam`.
 *
 * `null` quando QUALQUER célula do lado violaria `DOCK.W_MIN`/`H_MIN` — sem
 * snap parcial, o movimento inteiro trava (`SResizingUtil.java:211-219,240-248`).
 * `layout` é sempre o layout ORIGINAL (o de quando o arraste começou), não o
 * da última chamada: assim o cálculo é sempre "início + delta total", e voltar
 * o mouse destrava sozinho em vez de acumular erro de arredondamento.
 */
export function resizeSeam(
  layout: DockLayout,
  seam: Seam,
  deltaFrac: number,
  area: { w: number; h: number },
): DockLayout | null {
  const minFrac = seam.axis === 'x' ? DOCK.W_MIN / area.w : DOCK.H_MIN / area.h
  const next = layout.map((cell) => {
    if (seam.before.includes(cell.id)) {
      return seam.axis === 'x'
        ? { ...cell, rect: { ...cell.rect, w: cell.rect.w + deltaFrac } }
        : { ...cell, rect: { ...cell.rect, h: cell.rect.h + deltaFrac } }
    }
    if (seam.after.includes(cell.id)) {
      return seam.axis === 'x'
        ? { ...cell, rect: { ...cell.rect, x: cell.rect.x + deltaFrac, w: cell.rect.w - deltaFrac } }
        : { ...cell, rect: { ...cell.rect, y: cell.rect.y + deltaFrac, h: cell.rect.h - deltaFrac } }
    }
    return cell
  })

  const violates = next.some((cell) => {
    if (!seam.before.includes(cell.id) && !seam.after.includes(cell.id)) return false
    const size = seam.axis === 'x' ? cell.rect.w : cell.rect.h
    return size < minFrac - EPS
  })
  return violates ? null : next
}

/**
 * Testa se o ponto (em pixel, relativo ao container) está dentro da faixa de
 * agarre da borda direita ou inferior de alguma célula.
 *
 * A faixa fica DENTRO da célula (`DOCK.BORDER_T` a partir da aresta para
 * dentro), não centrada em cima da linha — por isso só a célula "antes" da
 * aresta expõe alça; a "depois" não duplica a faixa do lado dela.
 */
export interface ResizeHandleHit {
  cellId: string
  edge: 'right' | 'bottom'
}

export function hitTestResizeEdge(
  layout: DockLayout,
  area: { w: number; h: number },
  point: { x: number; y: number },
): ResizeHandleHit | null {
  const band = DOCK.BORDER_T
  for (const cell of layout) {
    const px = cellPixelRect(cell.rect, area)
    const rightEdge = px.left + px.width
    const bottomEdge = px.top + px.height

    const notOuterRight = rightEdge < area.w - 1
    if (
      notOuterRight &&
      point.x <= rightEdge &&
      point.x >= rightEdge - band &&
      point.y >= px.top &&
      point.y <= px.top + px.height
    ) {
      return { cellId: cell.id, edge: 'right' }
    }

    const notOuterBottom = bottomEdge < area.h - 1
    if (
      notOuterBottom &&
      point.y <= bottomEdge &&
      point.y >= bottomEdge - band &&
      point.x >= px.left &&
      point.x <= px.left + px.width
    ) {
      return { cellId: cell.id, edge: 'bottom' }
    }
  }
  return null
}

// ---------------------------------------------------------------------------
// Arrastar aba: dividir ou fundir (SRearrangingUtil.java:121-212)
// ---------------------------------------------------------------------------

export type DropZone = 'left' | 'right' | 'top' | 'bottom' | 'body'

/**
 * Em qual zona da célula alvo o ponto caiu.
 *
 * Dentro de `margin` de uma aresta divide (LEFT/RIGHT na vertical, TOP/BOTTOM
 * na horizontal); no meio funde como aba nova (`BODY`).
 */
export function hitTestDropZone(
  target: PxRect,
  point: { x: number; y: number },
  margin: number,
): DropZone {
  const distLeft = point.x - target.left
  const distRight = target.left + target.width - point.x
  const distTop = point.y - target.top
  const distBottom = target.top + target.height - point.y
  const min = Math.min(distLeft, distRight, distTop, distBottom)
  if (min > margin) return 'body'
  if (min === distLeft) return 'left'
  if (min === distRight) return 'right'
  if (min === distTop) return 'top'
  return 'bottom'
}

/** O retângulo (em pixel) que a prévia de drop deveria mostrar para uma zona. */
export function previewRectForZone(target: PxRect, zone: DropZone): PxRect {
  switch (zone) {
    case 'body':
      return target
    case 'left':
      return { ...target, width: target.width / 2 }
    case 'right':
      return { ...target, left: target.left + target.width / 2, width: target.width / 2 }
    case 'top':
      return { ...target, height: target.height / 2 }
    case 'bottom':
      return { ...target, top: target.top + target.height / 2, height: target.height / 2 }
  }
}

/**
 * Divide `targetCellId` ao meio e planta `docs` na metade nova.
 *
 * `docs` é uma lista, não uma aba só, porque a alça de arraste do cabeçalho
 * (`DragCell.java:414`) move a CÉLULA INTEIRA — todas as abas dela de uma vez
 * — enquanto arrastar uma aba isolada é o mesmo caminho com uma lista de um
 * elemento só. `docs[0]` abre ativa na célula nova, mesma convenção de
 * `DEFAULT_MATCH_LAYOUT` (a primeira listada é a que abre em foco).
 *
 * `null` quando qualquer uma das duas metades ficaria menor que
 * `DOCK.W_MIN`/`H_MIN` — a divisão inteira é recusada, não há divisão parcial.
 */
export function splitCell(
  layout: DockLayout,
  targetCellId: string,
  zone: 'left' | 'right' | 'top' | 'bottom',
  docs: DocId[],
  newCellId: string,
  area: { w: number; h: number },
): DockLayout | null {
  if (docs.length === 0) return null
  const idx = layout.findIndex((c) => c.id === targetCellId)
  if (idx === -1) return null
  const target = layout[idx]
  const { x, y, w, h } = target.rect

  let targetRect: CellRect
  let newRect: CellRect
  if (zone === 'left' || zone === 'right') {
    const half = w / 2
    const leftRect: CellRect = { x, y, w: half, h }
    const rightRect: CellRect = { x: x + half, y, w: half, h }
    ;[targetRect, newRect] = zone === 'left' ? [rightRect, leftRect] : [leftRect, rightRect]
  } else {
    const half = h / 2
    const topRect: CellRect = { x, y, w, h: half }
    const bottomRect: CellRect = { x, y: y + half, w, h: half }
    ;[targetRect, newRect] = zone === 'top' ? [bottomRect, topRect] : [topRect, bottomRect]
  }

  const minFracW = DOCK.W_MIN / area.w
  const minFracH = DOCK.H_MIN / area.h
  if (targetRect.w < minFracW - EPS || targetRect.h < minFracH - EPS) return null
  if (newRect.w < minFracW - EPS || newRect.h < minFracH - EPS) return null

  const next = layout.slice()
  next[idx] = { ...target, rect: targetRect }
  next.push({ id: newCellId, rect: newRect, docs, active: docs[0] })
  return next
}

/** Funde `docs` como novas abas de `targetCellId`. Sem restrição de tamanho. */
export function mergeTab(layout: DockLayout, targetCellId: string, docs: DocId[]): DockLayout | null {
  if (docs.length === 0) return null
  const idx = layout.findIndex((c) => c.id === targetCellId)
  if (idx === -1) return null
  const target = layout[idx]
  const merged = [...target.docs, ...docs.filter((d) => !target.docs.includes(d))]
  const next = layout.slice()
  next[idx] = { ...target, docs: merged, active: docs[0] }
  return next
}

/** Troca a aba ativa de uma célula, sem mexer em geometria. */
export function activateTab(layout: DockLayout, cellId: string, doc: DocId): DockLayout {
  return layout.map((c) => (c.id === cellId && c.docs.includes(doc) ? { ...c, active: doc } : c))
}

/** Remove `docs` de `cellId`. A célula pode ficar vazia — `fillGap` cuida disso. */
export function removeDocs(layout: DockLayout, cellId: string, docs: DocId[]): DockLayout {
  return layout.map((c) => {
    if (c.id !== cellId) return c
    const remaining = c.docs.filter((d) => !docs.includes(d))
    const active = docs.includes(c.active) ? (remaining[0] ?? c.active) : c.active
    return { ...c, docs: remaining, active }
  })
}

function isFieldDoc(doc: DocId): boolean {
  return doc.startsWith('FIELD_')
}

type EdgeSide = 'left' | 'right' | 'top' | 'bottom'

/**
 * Vizinho cuja aresta cobre a aresta correspondente do buraco INTEIRA — só
 * um vizinho assim pode absorver o buraco e continuar sendo um retângulo.
 */
function fullEdgeNeighbor(layout: DockLayout, gap: DockCell, side: EdgeSide): DockCell | null {
  const g = gap.rect
  const found = layout.find((c) => {
    if (c.id === gap.id) return false
    const r = c.rect
    switch (side) {
      case 'left':
        return closeTo(r.x + r.w, g.x) && closeTo(r.y, g.y) && closeTo(r.h, g.h)
      case 'right':
        return closeTo(r.x, g.x + g.w) && closeTo(r.y, g.y) && closeTo(r.h, g.h)
      case 'top':
        return closeTo(r.y + r.h, g.y) && closeTo(r.x, g.x) && closeTo(r.w, g.w)
      case 'bottom':
        return closeTo(r.y, g.y + g.h) && closeTo(r.x, g.x) && closeTo(r.w, g.w)
    }
  })
  return found ?? null
}

function unionRect(a: CellRect, b: CellRect): CellRect {
  const x = Math.min(a.x, b.x)
  const y = Math.min(a.y, b.y)
  const right = Math.max(a.x + a.w, b.x + b.w)
  const bottom = Math.max(a.y + a.h, b.y + b.h)
  return { x, y, w: right - x, h: bottom - y }
}

/**
 * Fecha o buraco de uma célula que ficou sem aba, expandindo um vizinho para
 * cobrir a área (`SRearrangingUtil.java:313-459`).
 *
 * Preferência por vizinho de campo (`FIELD_n`): é o painel que mais se
 * beneficia de área extra, e é o que o Forge escolhe quando há mais de um
 * candidato. Ordem de busca sem campo — direita, esquerda, baixo, cima — é
 * arbitrária mas determinística, para o mesmo buraco sempre fechar do mesmo
 * jeito.
 *
 * Quando NENHUM vizinho cobre a aresta inteira (buraco "irregular", geometria
 * que a árvore de splits binários deste dock não deveria produzir, mas uma
 * restauração de `localStorage` cheia de edição manual pode), a célula fica —
 * vazia é feia, mas continua sendo um retângulo válido; apagar sem ter para
 * onde mandar a área quebraria `layoutIsSound`.
 */
export function fillGap(layout: DockLayout, gapCellId: string): DockLayout {
  const gap = layout.find((c) => c.id === gapCellId)
  if (!gap || gap.docs.length > 0) return layout

  const sides: EdgeSide[] = ['right', 'left', 'bottom', 'top']
  const candidates: { neighbor: DockCell; side: EdgeSide }[] = []
  for (const side of sides) {
    const neighbor = fullEdgeNeighbor(layout, gap, side)
    if (neighbor) candidates.push({ neighbor, side })
  }
  if (candidates.length === 0) return layout

  const chosen =
    candidates.find(({ neighbor }) => neighbor.docs.some(isFieldDoc)) ?? candidates[0]

  return layout
    .filter((c) => c.id !== gapCellId)
    .map((c) => (c.id === chosen.neighbor.id ? { ...c, rect: unionRect(c.rect, gap.rect) } : c))
}

/**
 * Orquestra o resultado de soltar uma aba: divide ou funde no alvo, remove a
 * aba da origem e fecha o buraco se a origem esvaziou.
 *
 * A ordem importa: o alvo é resolvido primeiro, sobre o layout ORIGINAL (a
 * geometria da origem ainda intacta) — só depois a origem é esvaziada e
 * preenchida. Isso evita que remover a aba da origem mude, por baixo dos pés,
 * o retângulo que o alvo acabou de herdar.
 */
export function dropTab(
  layout: DockLayout,
  args: {
    originCellId: string
    docs: DocId[]
    targetCellId: string
    point: { x: number; y: number }
    area: { w: number; h: number }
    newCellId: string
  },
): DockLayout | null {
  const { originCellId, docs, targetCellId, point, area, newCellId } = args
  if (docs.length === 0) return null
  const targetCell = layout.find((c) => c.id === targetCellId)
  if (!targetCell) return null

  const targetPx = cellPixelRect(targetCell.rect, area)
  const zone = hitTestDropZone(targetPx, point, DOCK.NESTING_MARGIN)

  // Soltar no corpo da própria célula de origem não é um drop de verdade.
  if (zone === 'body' && targetCellId === originCellId) return null

  const afterTarget =
    zone === 'body'
      ? mergeTab(layout, targetCellId, docs)
      : splitCell(layout, targetCellId, zone, docs, newCellId, area)
  if (afterTarget === null) return null

  const afterRemoval = removeDocs(afterTarget, originCellId, docs)
  return fillGap(afterRemoval, originCellId)
}
