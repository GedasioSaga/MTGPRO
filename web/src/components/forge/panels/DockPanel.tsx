/**
 * O dock de botões de ação (`VDock.java:75,96,305-315`).
 *
 * Grade horizontal centralizada, botões de 30x30px com 10px de espaçamento,
 * na ordem exata do enum `DockButtonId`. "Concede" e "Offer Draw" existem no
 * Forge mas ficam OCULTOS por padrão (`VDock.java:314-315`) — aqui entram na
 * lista com `hidden: true` e só aparecem com `showHiddenButtons`.
 *
 * Sem sprite disponível para os ícones (pedido explícito da tarefa): cada um
 * é um SVG inline, geométrico, no mesmo estilo de `hud/GameLog.tsx`.
 *
 * Este painel não decide o que cada botão FAZ — motor de jogo, macro gravado
 * e configuração de auto-yield vivem fora do escopo de UI. Ele só desenha o
 * estado (ligado/desligado/desabilitado) e emite `onAction`.
 */

import type { CSSProperties, ReactElement, ReactNode } from 'react'
import { SKIN, FONT_SIZE, FORGE_FONT_STACK } from '../skin'
import type { PanelProps } from '../types'
import './panels.css'

/** `EDockButtonId` do Forge, mesma ordem de `VDock.java:305-315`. */
export type DockButtonId =
  | 'autoPass'
  | 'yieldSettings'
  | 'macroRecord'
  | 'macroPlay'
  | 'endTurn'
  | 'alphaStrike'
  | 'targetingArcs'
  | 'autoYieldsAndTriggers'
  | 'viewDeckList'
  | 'concede'
  | 'offerDraw'

/** Os três estados que "Targeting Arcs" cicla, com o ícone mudando junto. */
export type TargetingArcsState = 'off' | 'mouseover' | 'on'

export interface DockPanelProps extends PanelProps {
  /** Botões de alternância (ligado destaca com a cor de aba ativa do skin). */
  toggled?: Partial<Record<DockButtonId, boolean>>
  /** Opacidade 0.38, mesmo valor de `VDock.java:663`. */
  disabled?: Partial<Record<DockButtonId, boolean>>
  /** Por que cada botão desabilitado está desligado — vira o `title`. Botão
   *  que parece ativo e não faz nada é pior que ausente; o motivo escrito
   *  evita o jogador clicar de novo achando que travou. */
  disabledReason?: Partial<Record<DockButtonId, string>>
  /** Estado corrente do ciclo de "Targeting Arcs". */
  targetingArcs?: TargetingArcsState
  /** Concede/Offer Draw ficam ocultos por padrão (VDock.java:314-315). */
  showHiddenButtons?: boolean
  onAction?: (id: DockButtonId) => void
}

interface DockButtonSpec {
  id: DockButtonId
  label: string
  hidden?: boolean
}

const BUTTONS: readonly DockButtonSpec[] = [
  { id: 'autoPass', label: 'Auto-Pass' },
  { id: 'yieldSettings', label: 'Yield Settings' },
  { id: 'macroRecord', label: 'Macro Record' },
  { id: 'macroPlay', label: 'Macro Play' },
  { id: 'endTurn', label: 'End Turn' },
  { id: 'alphaStrike', label: 'Alpha Strike' },
  { id: 'targetingArcs', label: 'Targeting Arcs' },
  { id: 'autoYieldsAndTriggers', label: 'Auto Yields & Triggers' },
  { id: 'viewDeckList', label: 'View Deck List' },
  { id: 'concede', label: 'Concede', hidden: true },
  { id: 'offerDraw', label: 'Offer Draw', hidden: true },
]

const BUTTON_SIZE = 30
const BUTTON_GAP = 10

export function DockPanel({
  toggled = {},
  disabled = {},
  disabledReason = {},
  targetingArcs = 'off',
  showHiddenButtons = false,
  onAction,
}: DockPanelProps): ReactElement {
  const chrome: CSSProperties & { '--forge-hover'?: string } = {
    background: SKIN.THEME.css,
    color: SKIN.TEXT.css,
    fontFamily: FORGE_FONT_STACK,
    fontSize: FONT_SIZE.default,
    ...gridVars(),
    '--forge-hover': SKIN.HOVER.css,
  }

  const visible = BUTTONS.filter((button) => !button.hidden || showHiddenButtons)

  return (
    <div className="forgePanel forgeDock" style={chrome}>
      <div className="forgeDock__grid">
        {visible.map((button) => {
          const isOn = button.id === 'targetingArcs' ? targetingArcs !== 'off' : toggled[button.id] === true
          const isDisabled = disabled[button.id] === true
          return (
            <button
              key={button.id}
              type="button"
              className="forgeDock__btn"
              style={isOn ? { background: SKIN.ACTIVE.css, borderColor: SKIN.ACTIVE.css } : undefined}
              disabled={isDisabled}
              title={dockTooltip(button, targetingArcs, disabledReason[button.id])}
              aria-label={dockTooltip(button, targetingArcs, disabledReason[button.id])}
              aria-pressed={button.id === 'targetingArcs' || isOn ? isOn : undefined}
              onClick={() => onAction?.(button.id)}
            >
              <DockIcon id={button.id} targetingArcs={targetingArcs} />
            </button>
          )
        })}
      </div>
    </div>
  )
}

function dockTooltip(
  button: DockButtonSpec,
  targetingArcs: TargetingArcsState,
  reason: string | undefined,
): string {
  const base = button.id === 'targetingArcs' ? `${button.label} (${targetingArcs})` : button.label
  return reason === undefined ? base : `${base} — ${reason}`
}

/** Bridge tipado para as duas custom properties que `panels.css` lê — mesmo
 *  padrão de `CardDetail.tsx` (`CSSProperties & { '--x'?: string }`), sem
 *  precisar do cast `as CSSProperties` que `boardVisuals.tsx#cssVars` usa. */
function gridVars(): CSSProperties & { '--dock-btn-size'?: string; '--dock-btn-gap'?: string } {
  return { '--dock-btn-size': `${BUTTON_SIZE}px`, '--dock-btn-gap': `${BUTTON_GAP}px` }
}

function Svg({ children }: { children: ReactNode }): ReactElement {
  return (
    <svg viewBox="0 0 24 24" fill="none" className="forgeDock__icon" aria-hidden="true">
      {children}
    </svg>
  )
}

function DockIcon({ id, targetingArcs }: { id: DockButtonId; targetingArcs: TargetingArcsState }): ReactElement {
  switch (id) {
    case 'autoPass':
      return (
        <Svg>
          <path d="M4 5v14l8-7-8-7Z" fill="currentColor" />
          <path d="M13 5v14l8-7-8-7Z" fill="currentColor" opacity="0.6" />
        </Svg>
      )
    case 'yieldSettings':
      return (
        <Svg>
          <circle cx="12" cy="12" r="3" stroke="currentColor" strokeWidth="1.6" />
          <path
            d="M12 3.5v2.2M12 18.3v2.2M20.5 12h-2.2M5.7 12H3.5M17.7 6.3l-1.6 1.6M7.9 16.1l-1.6 1.6M17.7 17.7l-1.6-1.6M7.9 7.9 6.3 6.3"
            stroke="currentColor"
            strokeWidth="1.5"
            strokeLinecap="round"
          />
        </Svg>
      )
    case 'macroRecord':
      return (
        <Svg>
          <circle cx="12" cy="12" r="7" stroke="currentColor" strokeWidth="1.6" />
          <circle cx="12" cy="12" r="4" fill="currentColor" />
        </Svg>
      )
    case 'macroPlay':
      return (
        <Svg>
          <circle cx="12" cy="12" r="7" stroke="currentColor" strokeWidth="1.6" />
          <path d="M10 8.5v7l6-3.5-6-3.5Z" fill="currentColor" />
        </Svg>
      )
    case 'endTurn':
      return (
        <Svg>
          <path
            d="M6 4v16M6 5h11l-2.5 3.5L17 12H6"
            stroke="currentColor"
            strokeWidth="1.6"
            strokeLinejoin="round"
          />
        </Svg>
      )
    case 'alphaStrike':
      return (
        <Svg>
          <path
            d="M4 20 15 9M13 5 19 5 19 11M6 18l-1 3 3-1"
            stroke="currentColor"
            strokeWidth="1.7"
            strokeLinecap="round"
            strokeLinejoin="round"
          />
          <path
            d="M12 20 20 12M17 5.5 21 9.5"
            stroke="currentColor"
            strokeWidth="1.4"
            strokeLinecap="round"
            opacity="0.7"
          />
        </Svg>
      )
    case 'targetingArcs':
      return <TargetingArcsIcon state={targetingArcs} />
    case 'autoYieldsAndTriggers':
      return (
        <Svg>
          <path
            d="M12 3.5c-4.5 1-4.5 5-4.5 8.5 0 2-.7 3-2 4h13c-1.3-1-2-2-2-4 0-3.5 0-7.5-4.5-8.5Z"
            stroke="currentColor"
            strokeWidth="1.5"
            strokeLinejoin="round"
          />
          <path d="M10 18.5a2 2 0 0 0 4 0" stroke="currentColor" strokeWidth="1.5" strokeLinecap="round" />
        </Svg>
      )
    case 'viewDeckList':
      return (
        <Svg>
          <rect x="4.5" y="3.5" width="15" height="17" rx="1.4" stroke="currentColor" strokeWidth="1.4" />
          <path d="M7.5 8h9M7.5 12h9M7.5 16h5.5" stroke="currentColor" strokeWidth="1.3" strokeLinecap="round" />
        </Svg>
      )
    case 'concede':
      return (
        <Svg>
          <path d="M6 3v18" stroke="currentColor" strokeWidth="1.6" strokeLinecap="round" />
          <path d="M6 4.5h11l-2.5 3 2.5 3H6Z" fill="currentColor" />
        </Svg>
      )
    case 'offerDraw':
      return (
        <Svg>
          <path
            d="M3.5 13.5 8 9l2.5 2 3-3.5L18 12M3.5 17.5h17"
            stroke="currentColor"
            strokeWidth="1.5"
            strokeLinecap="round"
            strokeLinejoin="round"
          />
        </Svg>
      )
  }
}

/** Alvo de mira, com o preenchimento crescendo a cada estado do ciclo. */
function TargetingArcsIcon({ state }: { state: TargetingArcsState }): ReactElement {
  const fillOpacity = state === 'off' ? 0 : state === 'mouseover' ? 0.4 : 0.85
  return (
    <Svg>
      <circle cx="12" cy="12" r="8" stroke="currentColor" strokeWidth="1.5" />
      <circle cx="12" cy="12" r="4.5" stroke="currentColor" strokeWidth="1.3" />
      <circle cx="12" cy="12" r="4.5" fill="currentColor" fillOpacity={fillOpacity} />
      <path d="M12 2v3M12 19v3M2 12h3M19 12h3" stroke="currentColor" strokeWidth="1.3" strokeLinecap="round" />
    </Svg>
  )
}
