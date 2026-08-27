/**
 * O painel de prompt — o mais importante da tela (`VPrompt.java:125-142`).
 *
 * Barra cinza com a situação corrente, corpo de texto grande com o estado do
 * turno, e exatamente dois botões — "OK" e "Cancel"/"End Turn"
 * (`VPrompt.java:137-139`). `Escape` aciona o botão da direita
 * (`VPrompt.java:74-85`).
 *
 * O Forge tira o texto da barra cinza de um diálogo de escolha que `GameView`
 * não carrega (o motor não serializa "qual pergunta está ativa" para a UI —
 * ver `types/protocol.ts`). Por isso `title` é opcional: quem monta o dock e
 * já sabe da pergunta ativa (via `ChoiceFrame`) passa o texto; sem ele, a
 * barra cai no rótulo do passo atual, que é sempre verdadeiro mesmo sem
 * escolha pendente.
 */

import { useEffect } from 'react'
import type { ReactElement } from 'react'
import type { CSSProperties } from 'react'
import { motion, useReducedMotion } from 'motion/react'
import { EASE } from '../../../fx/fxMotion'
import type { PanelProps, MatchState } from '../types'
import { SKIN, FONT_SIZE, FORGE_FONT_STACK } from '../skin'
import './panels.css'

export interface PromptPanelProps extends PanelProps {
  /** Rótulo da barra cinza (VPrompt.java:130). Ver nota acima. */
  title?: string
  /** Rótulo do segundo botão — "Cancel" por padrão, "End Turn" quando a ação
   *  corrente é passar o turno (VPrompt.java:80). Decidir QUANDO trocar é do
   *  chamador: este painel só desenha o que mandarem, não interpreta regra. */
  cancelLabel?: string
  /** Botão da esquerda ("OK"). */
  onConfirm?: () => void
  /** Botão da direita, e o que `Escape` aciona (VPrompt.java:74-85). */
  onCancel?: () => void
}

export function PromptPanel({
  match,
  title,
  cancelLabel = 'Cancel',
  onConfirm,
  onCancel,
}: PromptPanelProps): ReactElement {
  useEffect(() => {
    function handleKeyDown(event: KeyboardEvent): void {
      if (event.key === 'Escape') onCancel?.()
    }
    window.addEventListener('keydown', handleKeyDown)
    return () => window.removeEventListener('keydown', handleKeyDown)
  }, [onCancel])

  const view = match.view
  const priorityName = view.priorityPlayer !== null ? seatName(match, view.priorityPlayer) : '—'
  const activeName = seatName(match, view.activePlayer)
  const stackLabel = view.stack.length === 0 ? 'Empty' : String(view.stack.length)

  const chrome: CSSProperties = {
    background: SKIN.THEME.css,
    color: SKIN.TEXT.css,
    fontFamily: FORGE_FONT_STACK,
    fontSize: FONT_SIZE.default,
  }
  const barStyle: CSSProperties = {
    background: `linear-gradient(180deg, ${SKIN.INACTIVE.css}, #2b2b2b)`,
    borderBottom: `1px solid ${SKIN.BORDERS.css}`,
  }

  return (
    <div className="forgePanel forgePrompt" style={chrome}>
      <div className="forgePrompt__bar" style={barStyle}>
        {title ?? view.stepLabel}
      </div>

      <div className="forgePrompt__body" style={{ fontSize: FONT_SIZE.prompt }}>
        {view.prompt !== null ? <p className="forgePrompt__line">{view.prompt}</p> : null}
        <p className="forgePrompt__line">Priority: {priorityName}</p>
        <p className="forgePrompt__line">
          Turn: {view.turn} ({activeName})
        </p>
        <p className="forgePrompt__line">Phase: {view.stepLabel}</p>
        <p className="forgePrompt__line">Stack: {stackLabel}</p>
      </div>

      <div className="forgePrompt__actions">
        <PromptButton label="OK" tone="primary" onClick={onConfirm} />
        <PromptButton label={cancelLabel} tone="secondary" onClick={onCancel} />
      </div>
    </div>
  )
}

function seatName(match: MatchState, id: number): string {
  return match.seats.find((seat) => seat.id === id)?.name ?? `Player ${id + 1}`
}

function PromptButton({
  label,
  tone,
  onClick,
}: {
  label: string
  tone: 'primary' | 'secondary'
  onClick?: () => void
}): ReactElement {
  const reduceMotion = useReducedMotion() === true

  return (
    <motion.button
      type="button"
      className={`forgePrompt__btn forgePrompt__btn--${tone}`}
      onClick={onClick}
      whileTap={reduceMotion ? undefined : { scale: 0.96 }}
      transition={{ duration: 0.1, ease: EASE.out }}
    >
      {label}
    </motion.button>
  )
}
