/**
 * O dock arrastável e redimensionável do Forge desktop.
 *
 * Célula = retângulo com uma ou mais abas (`DocId`). Arrasta a borda de uma
 * célula e as que compartilham aquela aresta se movem juntas — a coluna
 * inteira na largura, só a própria coluna na altura (`collectSeam`); arrasta
 * uma aba (ou a alça do cabeçalho, que arrasta a célula inteira) até perto da
 * borda de outra célula e ela DIVIDE; solta no meio e ela FUNDE como aba nova.
 * Esvaziar uma célula fecha o buraco expandindo um vizinho.
 *
 * A geometria (`dockGeometry.ts`) não sabe de React; este arquivo só liga
 * ponteiro a ela e decide o que animar. A única liberdade deliberada em
 * relação ao Forge original é a animação — pedida explicitamente — descrita
 * célula por célula abaixo.
 */

import {
  forwardRef,
  useCallback,
  useEffect,
  useImperativeHandle,
  useLayoutEffect,
  useMemo,
  useRef,
  useState,
} from 'react'
import type { CSSProperties, PointerEvent as ReactPointerEvent } from 'react'
import { AnimatePresence, motion } from 'motion/react'
import { clsx } from 'clsx'
import { useMovimentoReduzido } from '../../../design/moderno'
import type { DockCell, DockLayout, DocId } from '../layout'
import { DOCK, MESA } from '../skin'
import type { DockRenderer } from '../types'
import { areaDoCorpo } from './peleDaCelula'
import { avisarLayoutDaMesa } from './eventoLayout'
import {
  activateTab,
  cellPixelRect,
  dropTab,
  findSeam,
  hitTestDropZone,
  layoutPixelRects,
  previewRectForZone,
  resizeSeam,
} from './dockGeometry'
import type { DropZone, PxRect, Seam } from './dockGeometry'
import './dock.css'

/** Curva de saída pedida na especificação — decelera sem quicar. */
const EASE_OUT: [number, number, number, number] = [0.32, 0.72, 0, 1]
const DUR_TAB = 0.16
const DUR_SETTLE = 0.18
const DUR_GHOST = 0.12
const DUR_DROP_PREVIEW = 0.16
/** Abaixo disto, pointerdown+pointerup numa aba é clique, não arraste. */
const DRAG_THRESHOLD_PX = 5

const EMPTY_DOC_SET: ReadonlySet<DocId> = new Set()
const EMPTY_ID_SET: ReadonlySet<string> = new Set()

function clamp(value: number, min: number, max: number): number {
  return Math.min(max, Math.max(min, value))
}

// ---------------------------------------------------------------------------
// Estado de arraste
// ---------------------------------------------------------------------------

interface PendingTabDrag {
  originCellId: string
  docs: DocId[]
  label: string
  x: number
  y: number
}

interface ResizeDrag {
  kind: 'resize'
  seam: Seam
  startPointerLocal: { x: number; y: number }
  startLayout: DockLayout
}

interface TabDrag {
  kind: 'tab'
  originCellId: string
  docs: DocId[]
  label: string
  pointer: { x: number; y: number }
  tilt: number
  overTargetId: string | null
  overZone: DropZone | null
}

type DragState = ResizeDrag | TabDrag

// ---------------------------------------------------------------------------
// Componente
// ---------------------------------------------------------------------------

export interface DockHandle {
  /** Restaura o layout padrão (a prop `layout`) e apaga o que estava salvo. */
  reset: () => void
  /**
   * Põe `doc` à frente na célula onde ele mora. Não mexe em geometria e não
   * faz nada se ele já está à frente ou não está no layout.
   */
  mostrar: (doc: DocId) => void
}

/**
 * Sinais que o dono da mesa pendura numa aba. O dock não sabe o que é turno
 * nem alvo; ele só desenha o sinal — e é justamente na aba ESCONDIDA que o
 * sinal importa, porque ali o conteúdo não está na tela para dizer nada.
 */
export interface MarcaDeAba {
  /** É a vez deste assento. */
  vez?: boolean
  /** Este assento está com a prioridade. */
  prioridade?: boolean
  /** Há alvo clicável aqui dentro agora (mira, defensor). */
  alvo?: boolean
}

export interface DockProps {
  /** Layout padrão: o que `reset()` devolve, e o inicial quando não há `inicial`. */
  layout: DockLayout
  /** O layout com que o dock abre — já lido do armazenamento e acertado pelo dono. */
  inicial?: DockLayout
  /**
   * Onde o dock guarda o layout a cada mudança assentada. Sem chave, não
   * guarda. Lida só por quem monta `inicial`: o dock só escreve e apaga.
   */
  chaveSalva?: string
  /** Desenha o conteúdo da aba ativa de uma célula, na área (px) que ela tem. */
  render: DockRenderer
  /** Chamado a cada mudança de layout — inclusive ao vivo, durante um resize. */
  onLayoutChange?: (layout: DockLayout) => void
  /**
   * Rótulo de uma aba. Sem isto a aba mostra o próprio `DocId` cru: o dock
   * não conhece nome de jogador nem contagem de pilha para montar o título
   * "de verdade" (`docTitle`, em `layout.ts`, pede esse contexto) — quem
   * monta a mesa é quem tem esse contexto, e passa a função já fechada
   * sobre ele.
   */
  title?: (id: DocId) => string
  /** Sinais de vez/prioridade/alvo por aba (`MarcaDeAba`). */
  marcaDaAba?: (id: DocId) => MarcaDeAba | null
}

export const Dock = forwardRef<DockHandle, DockProps>(function Dock(
  { layout: defaultLayout, inicial, chaveSalva, render, onLayoutChange, title, marcaDaAba },
  ref,
) {
  // Sistema OU a preferência "Movimento: Reduzido" — o `useReducedMotion` do
  // motion só enxerga o sistema.
  const reduced = useMovimentoReduzido()
  const containerRef = useRef<HTMLDivElement | null>(null)

  const [layout, setLayout] = useState<DockLayout>(() => inicial ?? defaultLayout)
  const [area, setArea] = useState({ w: 0, h: 0 })
  const [dragState, setDragState] = useState<DragState | null>(null)
  const [justResized, setJustResized] = useState<ReadonlySet<string>>(EMPTY_ID_SET)

  // Espelhos em ref para os listeners globais (montados uma vez só, abaixo)
  // lerem o estado mais recente sem precisar reabrir a cada pointermove.
  const layoutRef = useRef(layout)
  useEffect(() => {
    layoutRef.current = layout
  }, [layout])

  const dragStateRef = useRef<DragState | null>(null)
  useEffect(() => {
    dragStateRef.current = dragState
  }, [dragState])

  const pendingRef = useRef<PendingTabDrag | null>(null)

  const titleFn = useCallback((id: DocId) => title?.(id) ?? id, [title])

  // Um corpo só, dois chamadores: o dono da mesa (via `ref.reset()`, ligado a
  // um botão que ainda não existe em `ForgeMatch`) e o menu do próprio dock
  // (`DockMenu` abaixo) — o caminho "sempre visível" que o defeito 5 pede,
  // porque esperar o dono da mesa ligar o fio não é garantia nenhuma.
  const resetLayout = useCallback(() => {
    if (chaveSalva !== undefined) {
      try {
        window.localStorage.removeItem(chaveSalva)
      } catch {
        // Indisponível: nada a limpar, o reset de estado abaixo já resolve.
      }
    }
    setDragState(null)
    setLayout(defaultLayout)
  }, [defaultLayout, chaveSalva])

  const mostrar = useCallback((doc: DocId) => {
    setLayout((prev) => {
      const cell = prev.find((c) => c.docs.includes(doc))
      // Mesmo array quando nada muda: sem render, sem gravação.
      if (cell === undefined || cell.active === doc) return prev
      return activateTab(prev, cell.id, doc)
    })
  }, [])

  useImperativeHandle(ref, () => ({ reset: resetLayout, mostrar }), [resetLayout, mostrar])

  // Mede o container ANTES da primeira pintura (useLayoutEffect, não effect)
  // para não haver um quadro com células em 0x0 antes do primeiro callback
  // do ResizeObserver, que é assíncrono.
  useLayoutEffect(() => {
    const el = containerRef.current
    if (!el) return
    const rect = el.getBoundingClientRect()
    setArea({ w: rect.width, h: rect.height })
    const observer = new ResizeObserver((entries) => {
      const entry = entries[0]
      if (!entry) return
      setArea({ w: entry.contentRect.width, h: entry.contentRect.height })
    })
    observer.observe(el)
    return () => observer.disconnect()
  }, [])

  // Notifica o dono a cada mudança — inclusive as intermediárias de um
  // resize em andamento: é 1:1 com o mouse por especificação, então o
  // callback também é ao vivo.
  useEffect(() => {
    onLayoutChange?.(layout)
  }, [layout, onLayoutChange])

  // Avisa quem ancora no DOM por cima do dock (as setas): agora, e de novo
  // quando o esmaecimento da aba termina — até lá o painel que saiu ainda
  // está no DOM, e uma âncora achada nele seria a de antes da troca. Num
  // arraste de divisória o efeito reroda a cada quadro e só o último aviso
  // atrasado sobrevive.
  useEffect(() => {
    avisarLayoutDaMesa()
    const depoisDaTroca = window.setTimeout(avisarLayoutDaMesa, DUR_TAB * 1000 + 40)
    return () => window.clearTimeout(depoisDaTroca)
  }, [layout])

  // Persistência com debounce: sem isto, um resize escreveria no
  // `localStorage` a cada pointermove (60x/s). Só o estado assentado depois
  // de uma pausa curta é gravado.
  useEffect(() => {
    if (chaveSalva === undefined) return
    const timer = window.setTimeout(() => {
      try {
        window.localStorage.setItem(chaveSalva, JSON.stringify(layout))
      } catch {
        // Cota estourada ou bloqueado (aba anônima): o dock segue
        // funcionando, só não sobrevive a um F5 — mesmo raciocínio de
        // `deckStorage.ts`.
      }
    }, 250)
    return () => window.clearTimeout(timer)
  }, [layout, chaveSalva])

  const onActivate = useCallback((cellId: string, doc: DocId) => {
    setLayout((prev) => activateTab(prev, cellId, doc))
  }, [])

  const onTabPointerDown = useCallback(
    (cellId: string, doc: DocId, e: ReactPointerEvent<HTMLButtonElement>) => {
      if (e.button !== 0) return
      pendingRef.current = {
        originCellId: cellId,
        docs: [doc],
        label: titleFn(doc),
        x: e.clientX,
        y: e.clientY,
      }
    },
    [titleFn],
  )

  const onGripPointerDown = useCallback(
    (cellId: string, e: ReactPointerEvent<HTMLDivElement>) => {
      if (e.button !== 0) return
      const cell = layoutRef.current.find((c) => c.id === cellId)
      if (!cell) return
      pendingRef.current = {
        originCellId: cellId,
        docs: cell.docs,
        label: cell.docs.length > 1 ? `${cell.docs.length} abas` : titleFn(cell.docs[0]),
        x: e.clientX,
        y: e.clientY,
      }
    },
    [titleFn],
  )

  const onResizePointerDown = useCallback(
    (cellId: string, edge: 'right' | 'bottom', e: ReactPointerEvent<HTMLDivElement>) => {
      if (e.button !== 0) return
      e.preventDefault()
      const seam = findSeam(layoutRef.current, cellId, edge)
      if (!seam) return
      const rect = containerRef.current?.getBoundingClientRect()
      if (!rect) return
      setDragState({
        kind: 'resize',
        seam,
        startPointerLocal: { x: e.clientX - rect.left, y: e.clientY - rect.top },
        startLayout: layoutRef.current,
      })
    },
    [],
  )

  // Par único de listeners globais para todo o ciclo de vida de um arraste —
  // resize E aba/célula. Montado UMA VEZ: ler o estado atual via
  // `dragStateRef`/`layoutRef` evita reabrir os listeners a cada
  // pointermove, que é o que aconteceria se `dragState` estivesse nas deps.
  useEffect(() => {
    // COALESCER EM UM QUADRO. `pointermove` nativo dispara na taxa do
    // dispositivo — mouse gamer de 1000 Hz manda mil eventos por segundo — e
    // cada um chamava `setLayout`/`setDragState` direto. Como o `Dock` desenha
    // a mesa inteira (campo, mão, todos os painéis), isso era uma árvore
    // completa de re-render por evento de mouse, muito acima dos ~60 quadros
    // que a tela consegue mostrar.
    //
    // O sintoma foi relatado assim, arrastando a divisória em 28/08/2026:
    // "fui mexer no tamanho, começou a flicar tudo tremendo". Não era o
    // layout errado — era a tela tentando desenhar mais vezes do que dá.
    //
    // Agora o evento só ANOTA a coordenada e agenda um quadro; o quadro
    // trabalha com a posição MAIS RECENTE e descarta as intermediárias, que é
    // o que o olho veria de qualquer jeito. O arraste continua 1:1 com o
    // mouse — muda a frequência, não a conta.
    // O ponto guarda os MESMOS nomes de campo do evento nativo
    // (`clientX`/`clientY`) de propósito: o corpo de `aplicarMovimento` é o
    // antigo `onMove`, linha por linha, sem uma única troca de nome. Menos
    // superfície para errar num arraste que já é geometria delicada.
    type Ponto = { clientX: number; clientY: number }
    let quadro: number | null = null
    let ultimoPonto: Ponto | null = null

    function onMove(e: globalThis.PointerEvent) {
      ultimoPonto = { clientX: e.clientX, clientY: e.clientY }
      if (quadro !== null) return
      quadro = requestAnimationFrame(() => {
        quadro = null
        const ponto = ultimoPonto
        if (ponto !== null) aplicarMovimento(ponto)
      })
    }

    function aplicarMovimento(e: Ponto) {
      const pending = pendingRef.current
      if (pending && dragStateRef.current === null) {
        const dx = e.clientX - pending.x
        const dy = e.clientY - pending.y
        if (Math.hypot(dx, dy) < DRAG_THRESHOLD_PX) return
        pendingRef.current = null
        setDragState({
          kind: 'tab',
          originCellId: pending.originCellId,
          docs: pending.docs,
          label: pending.label,
          pointer: { x: e.clientX, y: e.clientY },
          tilt: 0,
          overTargetId: null,
          overZone: null,
        })
        return
      }

      const drag = dragStateRef.current
      if (!drag) return

      if (drag.kind === 'resize') {
        const rect = containerRef.current?.getBoundingClientRect()
        if (!rect) return
        const areaNow = { w: rect.width, h: rect.height }
        const localX = e.clientX - rect.left
        const localY = e.clientY - rect.top
        const deltaPx =
          drag.seam.axis === 'x' ? localX - drag.startPointerLocal.x : localY - drag.startPointerLocal.y
        const deltaFrac = drag.seam.axis === 'x' ? deltaPx / areaNow.w : deltaPx / areaNow.h
        // Sem animação durante o arraste: 1:1 com o mouse, sempre a partir
        // do layout de QUANDO O ARRASTE COMEÇOU — voltar o mouse destrava
        // sozinho em vez de acumular erro de arredondamento.
        const next = resizeSeam(drag.startLayout, drag.seam, deltaFrac, areaNow)
        if (next) setLayout(next)
        return
      }

      // Arraste de aba/célula: segue o cursor e recalcula a zona de drop.
      const tilt = clamp((e.clientX - drag.pointer.x) * 1.4, -10, 10)
      const rect = containerRef.current?.getBoundingClientRect()
      let overTargetId: string | null = null
      let overZone: DropZone | null = null
      if (rect) {
        const localX = e.clientX - rect.left
        const localY = e.clientY - rect.top
        const inside = localX >= 0 && localY >= 0 && localX <= rect.width && localY <= rect.height
        if (inside) {
          const areaNow = { w: rect.width, h: rect.height }
          const found = layoutRef.current.find((c) => {
            const px = cellPixelRect(c.rect, areaNow)
            return (
              localX >= px.left && localX <= px.left + px.width && localY >= px.top && localY <= px.top + px.height
            )
          })
          if (found) {
            overTargetId = found.id
            overZone = hitTestDropZone(cellPixelRect(found.rect, areaNow), { x: localX, y: localY }, DOCK.NESTING_MARGIN)
          }
        }
      }
      setDragState({ ...drag, pointer: { x: e.clientX, y: e.clientY }, tilt, overTargetId, overZone })
    }

    function onUp(e: globalThis.PointerEvent) {
      const pending = pendingRef.current
      if (pending) {
        pendingRef.current = null
        // Limiar de arraste nunca ultrapassado: foi um clique — só ativa.
        setLayout((prev) => activateTab(prev, pending.originCellId, pending.docs[0]))
        return
      }

      const drag = dragStateRef.current
      if (!drag) return
      setDragState(null)

      if (drag.kind === 'resize') {
        // Pulso curto de confirmação — ver `DUR_SETTLE` em `DockCellView`.
        setJustResized(new Set([...drag.seam.before, ...drag.seam.after]))
        window.setTimeout(() => setJustResized(EMPTY_ID_SET), 220)
        return
      }

      if (!drag.overTargetId) return
      const rect = containerRef.current?.getBoundingClientRect()
      if (!rect) return
      const point = { x: e.clientX - rect.left, y: e.clientY - rect.top }
      const next = dropTab(layoutRef.current, {
        originCellId: drag.originCellId,
        docs: drag.docs,
        targetCellId: drag.overTargetId,
        point,
        area: { w: rect.width, h: rect.height },
        newCellId: `c-${crypto.randomUUID()}`,
      })
      if (next) setLayout(next)
    }

    window.addEventListener('pointermove', onMove)
    window.addEventListener('pointerup', onUp)
    return () => {
      window.removeEventListener('pointermove', onMove)
      window.removeEventListener('pointerup', onUp)
      // Quadro agendado que nunca vai rodar: sem isto, desmontar a mesa no
      // meio de um arraste deixaria um `setLayout` pendente disparando em
      // componente já desmontado.
      if (quadro !== null) cancelAnimationFrame(quadro)
    }
  }, [])

  const pxRects = useMemo(() => layoutPixelRects(layout, area), [layout, area])

  const dockCssVars = useMemo(() => {
    const vars: Record<string, string> = {
      '--dock-head-h': `${DOCK.HEAD_H}px`,
      '--dock-border-t': `${DOCK.BORDER_T}px`,
      '--dock-tab-radius': `${DOCK.TAB_RADIUS}px`,
      '--dock-tab-inset-y': `${DOCK.TAB_INSET_Y}px`,
      '--dock-tab-inset-x': `${DOCK.TAB_INSET_X}px`,
      '--dock-tab-margin': `${DOCK.TAB_MARGIN}px`,
      '--dock-tab-padding': `${DOCK.TAB_PADDING}px`,
      '--dock-overflow-w': `${DOCK.OVERFLOW_W}px`,
      '--dock-head-respiro': `${MESA.CABECA_RESPIRO}px`,
      // Uma fonte só para a fresta: `areaDoCorpo` desconta o MESMO número que
      // o CSS recua, senão o corpo calculado e o desenhado divergiriam.
      '--mesa-fresta': `${MESA.FRESTA}px`,
    }
    // `CSSProperties` não declara custom properties — mesmo idioma de
    // `components/board/boardVisuals.tsx:cssVars`, sem importar daquele
    // módulo (o dock não depende de `components/board`).
    return vars as CSSProperties
  }, [])

  const tabDrag: TabDrag | null = dragState && dragState.kind === 'tab' ? dragState : null

  return (
    <div ref={containerRef} className="dock" style={dockCssVars}>
      {layout.map((cell) => {
        const pxRect = pxRects[cell.id]
        if (!pxRect) return null
        const canResizeRight = findSeam(layout, cell.id, 'right') !== null
        const canResizeBottom = findSeam(layout, cell.id, 'bottom') !== null
        const dimmedDocs =
          tabDrag && tabDrag.originCellId === cell.id ? new Set(tabDrag.docs) : EMPTY_DOC_SET
        return (
          <DockCellView
            key={cell.id}
            cell={cell}
            pxRect={pxRect}
            render={render}
            title={titleFn}
            canResizeRight={canResizeRight}
            canResizeBottom={canResizeBottom}
            dimmedDocs={dimmedDocs}
            reduced={reduced}
            justResized={justResized.has(cell.id)}
            marcaDaAba={marcaDaAba}
            onActivate={onActivate}
            onTabPointerDown={onTabPointerDown}
            onGripPointerDown={onGripPointerDown}
            onResizePointerDown={onResizePointerDown}
          />
        )
      })}

      <AnimatePresence>
        {tabDrag && tabDrag.overTargetId && pxRects[tabDrag.overTargetId] ? (
          <DropPreview
            key={tabDrag.overTargetId}
            targetRect={pxRects[tabDrag.overTargetId]}
            zone={tabDrag.overZone ?? 'body'}
            reduced={reduced}
          />
        ) : null}
      </AnimatePresence>

      {tabDrag ? (
        <TabGhost pointer={tabDrag.pointer} tilt={tabDrag.tilt} label={tabDrag.label} reduced={reduced} />
      ) : null}

      {/* Único, fora de qualquer célula: continua alcançável não importa o
          que o usuário tenha feito ao layout — é o "caminho visível e óbvio
          de restaurar o padrão" que o defeito 5 pede. */}
      <DockMenu onReset={resetLayout} />
    </div>
  )
})

Dock.displayName = 'Dock'

// ---------------------------------------------------------------------------
// Célula
// ---------------------------------------------------------------------------

interface DockCellViewProps {
  cell: DockCell
  pxRect: PxRect
  render: DockRenderer
  title: (id: DocId) => string
  canResizeRight: boolean
  canResizeBottom: boolean
  dimmedDocs: ReadonlySet<DocId>
  reduced: boolean
  justResized: boolean
  marcaDaAba?: (id: DocId) => MarcaDeAba | null
  onActivate: (cellId: string, doc: DocId) => void
  onTabPointerDown: (cellId: string, doc: DocId, e: ReactPointerEvent<HTMLButtonElement>) => void
  onGripPointerDown: (cellId: string, e: ReactPointerEvent<HTMLDivElement>) => void
  onResizePointerDown: (cellId: string, edge: 'right' | 'bottom', e: ReactPointerEvent<HTMLDivElement>) => void
}

function DockCellView({
  cell,
  pxRect,
  render,
  title,
  canResizeRight,
  canResizeBottom,
  dimmedDocs,
  reduced,
  justResized,
  marcaDaAba,
  onActivate,
  onTabPointerDown,
  onGripPointerDown,
  onResizePointerDown,
}: DockCellViewProps) {
  // Forge mostra a barra de abas em TODA célula por padrão — `headH` só zera
  // quando o usuário liga `UI_HIDE_GAME_TABS`, que nasce "false"
  // (`ForgePreferences.java:117`, lido em `DragCell.java:112-116`: `showTabs
  // || allDocs.size() > 1`). Esconder o cabeçalho de célula solo, como este
  // código fazia antes (`docs.length > 1`), tira o grip e a aba junto — uma
  // aba que cai sozinha numa divisão nova (ou que fica sozinha depois que a
  // vizinha saiu) perde toda alça de arrastar e fica presa ali para sempre.
  // Era a metade do defeito 5 que `fillGap` não causa e não resolve.
  const hasHeader = true
  // O corpo desconta a fresta do painel e a cabeça de abas (`peleDaCelula.ts`);
  // a célula em si continua do tamanho que o Forge manda.
  const bodyArea = areaDoCorpo(pxRect.width, pxRect.height)
  const bodyHeight = bodyArea.h

  return (
    <div
      className="dock-cell"
      data-cell-id={cell.id}
      data-doc-id={cell.active}
      style={{ left: pxRect.left, top: pxRect.top, width: pxRect.width, height: pxRect.height }}
    >
      {hasHeader ? (
        <DockHead
          cell={cell}
          title={title}
          dimmedDocs={dimmedDocs}
          marcaDaAba={marcaDaAba}
          onActivate={onActivate}
          onTabPointerDown={onTabPointerDown}
          onGripPointerDown={onGripPointerDown}
        />
      ) : null}

      {/* `scale` solto, e não a string `transform`, DE PROPÓSITO: em repouso
          o motion escreve `transform: none` para `scale: 1`, enquanto a
          string deixaria `scale(1)` fixo no corpo — e todo `transform`
          diferente de `none` vira bloco de contenção para descendente
          `position: fixed` e contexto de empilhamento para a mão inteira. O
          pulso só roda depois de um resize, fora do ritmo da partida. */}
      <motion.div
        className="dock-cell__body"
        style={{ height: bodyHeight }}
        animate={justResized ? { scale: [1, 1.006, 1] } : { scale: 1 }}
        transition={{ duration: reduced ? 0.001 : DUR_SETTLE, ease: EASE_OUT }}
      >
        <AnimatePresence>
          <motion.div
            key={cell.active}
            className="dock-cell__panel"
            initial={reduced ? false : { opacity: 0 }}
            animate={{ opacity: 1 }}
            exit={{ opacity: 0 }}
            transition={{ duration: reduced ? 0.001 : DUR_TAB, ease: EASE_OUT }}
          >
            {render(cell.active, bodyArea)}
          </motion.div>
        </AnimatePresence>
      </motion.div>

      {/* Alças DENTRO da célula (`DOCK.BORDER_T`) — só existem quando há
          célula do outro lado para mover junto (`findSeam` não-nulo). */}
      {canResizeRight ? (
        <div
          className="dock-cell__handle dock-cell__handle--right"
          onPointerDown={(e) => onResizePointerDown(cell.id, 'right', e)}
        />
      ) : null}
      {canResizeBottom ? (
        <div
          className="dock-cell__handle dock-cell__handle--bottom"
          onPointerDown={(e) => onResizePointerDown(cell.id, 'bottom', e)}
        />
      ) : null}
    </div>
  )
}

// ---------------------------------------------------------------------------
// Cabeçalho de abas
// ---------------------------------------------------------------------------

interface DockHeadProps {
  cell: DockCell
  title: (id: DocId) => string
  dimmedDocs: ReadonlySet<DocId>
  marcaDaAba?: (id: DocId) => MarcaDeAba | null
  onActivate: (cellId: string, doc: DocId) => void
  onTabPointerDown: (cellId: string, doc: DocId, e: ReactPointerEvent<HTMLButtonElement>) => void
  onGripPointerDown: (cellId: string, e: ReactPointerEvent<HTMLDivElement>) => void
}

/** O que um leitor de tela ouve numa aba com sinal — o sinal em si é só visual. */
function rotuloFalado(rotulo: string, marca: MarcaDeAba | null): string | undefined {
  if (marca === null) return undefined
  const partes = [
    marca.vez ? 'com a vez' : null,
    marca.prioridade ? 'com a prioridade' : null,
    marca.alvo ? 'tem alvo aqui' : null,
  ].filter((p): p is string => p !== null)
  return partes.length === 0 ? undefined : `${rotulo} — ${partes.join(', ')}`
}

/**
 * O miolo da aba: a pílula "Vez" antes do nome, o ponto de prioridade depois.
 * O mesmo miolo entra nos clones de medição — sem isso a aba com sinal
 * mediria menos do que ocupa e a conta do "+N" erraria.
 */
function MioloDaAba({ rotulo, marca }: { rotulo: string; marca: MarcaDeAba | null }) {
  return (
    <>
      {marca?.vez ? (
        <span className="dock-tab__vez" aria-hidden="true">
          Vez
        </span>
      ) : null}
      {rotulo}
      {marca?.prioridade ? <span className="dock-tab__prioridade" aria-hidden="true" /> : null}
    </>
  )
}

function DockHead({ cell, title, dimmedDocs, marcaDaAba, onActivate, onTabPointerDown, onGripPointerDown }: DockHeadProps) {
  const headerRef = useRef<HTMLDivElement | null>(null)
  const tabRefs = useRef<Map<DocId, HTMLButtonElement>>(new Map())
  const [visibleDocs, setVisibleDocs] = useState<ReadonlySet<DocId>>(() => new Set(cell.docs))

  const docsKey = cell.docs.join('|')
  // O que muda a LARGURA de uma aba sem mudar a lista: o rótulo ("(3 novas)")
  // e a pílula "Vez". Sem isto na chave, a aba crescia e o "+N" não sabia.
  const larguraKey = cell.docs
    .map((d) => {
      const m = marcaDaAba?.(d) ?? null
      return `${title(d)}:${m?.vez ? 1 : 0}${m?.prioridade ? 1 : 0}`
    })
    .join('|')

  useLayoutEffect(() => {
    const header = headerRef.current
    if (!header) return

    function recompute() {
      const headerEl = headerRef.current
      if (!headerEl) return
      const available = headerEl.clientWidth
      const widths = new Map<DocId, number>()
      for (const doc of cell.docs) widths.set(doc, tabRefs.current.get(doc)?.offsetWidth ?? 0)
      const total = [...widths.values()].reduce((sum, w) => sum + w, 0)

      let visible: Set<DocId>
      if (total <= available || cell.docs.length <= 1) {
        visible = new Set(cell.docs)
      } else {
        // Reserva o espaço do rótulo "+N" e sempre inclui a aba ativa —
        // soltar uma aba longe não pode fazer a própria aba ativa sumir.
        const budget = available - DOCK.OVERFLOW_W
        visible = new Set<DocId>([cell.active])
        let used = widths.get(cell.active) ?? 0
        for (const doc of cell.docs) {
          if (doc === cell.active) continue
          const w = widths.get(doc) ?? 0
          if (used + w > budget) break
          used += w
          visible.add(doc)
        }
      }
      setVisibleDocs(visible)
    }

    recompute()
    const ro = new ResizeObserver(recompute)
    ro.observe(header)
    return () => ro.disconnect()
    // `docsKey` substitui `cell.docs` (array novo a cada render) por uma
    // chave estável; `cell.active` e `larguraKey` cobrem o resto do que a
    // medição usa.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [docsKey, cell.active, larguraKey])

  const hiddenDocs = cell.docs.filter((d) => !visibleDocs.has(d))

  return (
    <div className="dock-head" ref={headerRef}>
      <div className="dock-head__grip" onPointerDown={(e) => onGripPointerDown(cell.id, e)} aria-hidden="true" />
      <div className="dock-head__tabs">
        {/* O realce da aba ativa é o `::before` de cada aba, trocado por
            opacidade (`dock.css`): na mesa só `transform`/`opacity` animam. */}
        {cell.docs
          .filter((d) => visibleDocs.has(d))
          .map((doc) => {
            const marca = marcaDaAba?.(doc) ?? null
            const rotulo = title(doc)
            return (
              <button
                key={doc}
                ref={(el) => {
                  if (el) tabRefs.current.set(doc, el)
                  else tabRefs.current.delete(doc)
                }}
                type="button"
                className={clsx(
                  'dock-tab',
                  doc === cell.active && 'dock-tab--active',
                  marca?.vez && 'dock-tab--vez',
                  marca?.alvo && 'dock-tab--alvo',
                )}
                data-doc-id={doc}
                aria-selected={doc === cell.active}
                aria-label={rotuloFalado(rotulo, marca)}
                style={dimmedDocs.has(doc) ? { opacity: 0.35 } : undefined}
                onClick={() => onActivate(cell.id, doc)}
                onPointerDown={(e) => onTabPointerDown(cell.id, doc, e)}
              >
                <MioloDaAba rotulo={rotulo} marca={marca} />
              </button>
            )
          })}
        {/* Clones invisíveis das abas escondidas: sem medir a largura delas
            também, o cálculo acima nunca saberia quando voltam a caber. */}
        {cell.docs
          .filter((d) => !visibleDocs.has(d))
          .map((doc) => (
            <button
              key={doc}
              ref={(el) => {
                if (el) tabRefs.current.set(doc, el)
                else tabRefs.current.delete(doc)
              }}
              type="button"
              className="dock-tab dock-tab--measuring"
              tabIndex={-1}
              aria-hidden="true"
            >
              <MioloDaAba rotulo={title(doc)} marca={marcaDaAba?.(doc) ?? null} />
            </button>
          ))}
      </div>
      {hiddenDocs.length > 0 ? (
        <OverflowMenu
          cellId={cell.id}
          hiddenDocs={hiddenDocs}
          title={title}
          marcaDaAba={marcaDaAba}
          onActivate={onActivate}
        />
      ) : null}
    </div>
  )
}

// ---------------------------------------------------------------------------
// "+N" — abas que não couberam
// ---------------------------------------------------------------------------

interface OverflowMenuProps {
  cellId: string
  hiddenDocs: DocId[]
  title: (id: DocId) => string
  marcaDaAba?: (id: DocId) => MarcaDeAba | null
  onActivate: (cellId: string, doc: DocId) => void
}

function OverflowMenu({ cellId, hiddenDocs, title, marcaDaAba, onActivate }: OverflowMenuProps) {
  // Aba que nem cabe na fileira e esconde um alvo: o "+N" acende por ela.
  const escondeAlvo = hiddenDocs.some((d) => marcaDaAba?.(d)?.alvo === true)
  const [open, setOpen] = useState(false)
  const menuRef = useRef<HTMLDivElement | null>(null)

  useEffect(() => {
    if (!open) return
    function onPointerDownOutside(e: globalThis.PointerEvent) {
      if (e.target instanceof Node && menuRef.current && !menuRef.current.contains(e.target)) {
        setOpen(false)
      }
    }
    function onKeyDown(e: KeyboardEvent) {
      if (e.key === 'Escape') setOpen(false)
    }
    window.addEventListener('pointerdown', onPointerDownOutside)
    window.addEventListener('keydown', onKeyDown)
    return () => {
      window.removeEventListener('pointerdown', onPointerDownOutside)
      window.removeEventListener('keydown', onKeyDown)
    }
  }, [open])

  return (
    <div className="dock-overflow" ref={menuRef}>
      <button
        type="button"
        className={clsx('dock-overflow__btn', escondeAlvo && 'dock-overflow__btn--alvo')}
        onClick={() => setOpen((v) => !v)}
        aria-haspopup="listbox"
        aria-expanded={open}
        title={`${hiddenDocs.length} aba(s) escondida(s)`}
      >
        +{hiddenDocs.length}
      </button>
      {open ? (
        // `data-camada-aberta`: com o menu aberto, Esc é dele, não do prompt
        // (`panels/tecladoDoPrompt.ts`).
        <div className="dock-overflow__menu" role="listbox" data-camada-aberta="">
          {hiddenDocs.map((doc) => (
            <button
              key={doc}
              type="button"
              role="option"
              aria-selected={false}
              className={clsx('dock-overflow__item', marcaDaAba?.(doc)?.alvo && 'dock-overflow__item--alvo')}
              onClick={() => {
                onActivate(cellId, doc)
                setOpen(false)
              }}
            >
              <MioloDaAba rotulo={title(doc)} marca={marcaDaAba?.(doc) ?? null} />
            </button>
          ))}
        </div>
      ) : null}
    </div>
  )
}

// ---------------------------------------------------------------------------
// Menu do dock — hoje só "restaurar layout padrão"
// ---------------------------------------------------------------------------

interface DockMenuProps {
  onReset: () => void
}

/**
 * Botão fixo, fora de qualquer célula. É a rede de segurança do defeito 5:
 * não importa quanto o usuário bagunçou o layout arrastando, este botão
 * nunca some — ao contrário de um menu dentro de uma célula específica, que
 * deixaria de existir se aquela célula fosse fundida em outra.
 *
 * Mesmo padrão de abrir/fechar/clicar-fora do `OverflowMenu` acima; não vale
 * a pena extrair um hook comum para dois usos (regra do três).
 */
function DockMenu({ onReset }: DockMenuProps) {
  const [open, setOpen] = useState(false)
  const menuRef = useRef<HTMLDivElement | null>(null)

  useEffect(() => {
    if (!open) return
    function onPointerDownOutside(e: globalThis.PointerEvent) {
      if (e.target instanceof Node && menuRef.current && !menuRef.current.contains(e.target)) {
        setOpen(false)
      }
    }
    function onKeyDown(e: KeyboardEvent) {
      if (e.key === 'Escape') setOpen(false)
    }
    window.addEventListener('pointerdown', onPointerDownOutside)
    window.addEventListener('keydown', onKeyDown)
    return () => {
      window.removeEventListener('pointerdown', onPointerDownOutside)
      window.removeEventListener('keydown', onKeyDown)
    }
  }, [open])

  return (
    <div className="dock-menu" ref={menuRef}>
      <button
        type="button"
        className="dock-menu__btn"
        onClick={() => setOpen((v) => !v)}
        aria-haspopup="menu"
        aria-expanded={open}
        aria-label="Opções do layout"
        title="Opções do layout"
      >
        ☰
      </button>
      {open ? (
        <div className="dock-menu__menu" role="menu" data-camada-aberta="">
          <button
            type="button"
            role="menuitem"
            className="dock-menu__item"
            onClick={() => {
              setOpen(false)
              // Restaurar apaga a customização salva — é destrutivo, então
              // passa por confirmação mesmo clicado de propósito (regra do
              // dock: nada some sem aviso).
              const confirmado = window.confirm(
                'Restaurar o layout padrão? Isso apaga os ajustes que você fez nas células.',
              )
              if (confirmado) onReset()
            }}
          >
            Restaurar layout padrão
          </button>
        </div>
      ) : null}
    </div>
  )
}

// ---------------------------------------------------------------------------
// Fantasma de arraste e prévia de drop
// ---------------------------------------------------------------------------

interface TabGhostProps {
  pointer: { x: number; y: number }
  tilt: number
  label: string
  reduced: boolean
}

function TabGhost({ pointer, tilt, label, reduced }: TabGhostProps) {
  // Posição por `transform`, não por `left`/`top`: o fantasma anda a cada
  // quadro do arraste, e `left`/`top` refariam layout em cada um. O recuo
  // `-50% / -140%` (centrado, um pouco acima do cursor) vai na MESMA string,
  // no elemento de fora; a inclinação, no de dentro, onde o motion a anima.
  return (
    <div
      className="dock-ghost"
      style={{ transform: `translate3d(${pointer.x}px, ${pointer.y}px, 0) translate(-50%, -140%)` }}
    >
      <motion.div
        className="dock-ghost__aba"
        initial={false}
        animate={{ transform: reduced ? 'rotate(0deg) scale(1)' : `rotate(${tilt}deg) scale(1.04)` }}
        transition={{ duration: reduced ? 0.001 : DUR_GHOST, ease: EASE_OUT }}
      >
        {label}
      </motion.div>
    </div>
  )
}

interface DropPreviewProps {
  targetRect: PxRect
  zone: DropZone
  reduced: boolean
}

function DropPreview({ targetRect, zone, reduced }: DropPreviewProps) {
  const rect = previewRectForZone(targetRect, zone)
  return (
    <motion.div
      className="dock-drop-preview"
      initial={reduced ? false : { opacity: 0, scale: 0.97 }}
      animate={{ opacity: 1, scale: 1, left: rect.left, top: rect.top, width: rect.width, height: rect.height }}
      exit={{ opacity: 0 }}
      transition={{ duration: reduced ? 0.001 : DUR_DROP_PREVIEW, ease: EASE_OUT }}
    />
  )
}
