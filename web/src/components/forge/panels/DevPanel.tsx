/**
 * O painel de modo desenvolvedor (`VDev.java:58-126`).
 *
 * Grade de duas colunas — cada "botão" com 47% de largura, 4px de espaçamento,
 * 6px de raio —, rolável, na ordem exata da especificação. "Unlimited Lands" e
 * "View All" são ALTERNÁVEIS e mudam de cor quando ativos (`CDev.java:80-90`);
 * os demais são ação de disparo único.
 *
 * Este painel não IMPLEMENTA nenhum efeito — gerar mana, adicionar carta ao
 * campo, etc. são mutações de estado de jogo que vivem no motor, não na UI.
 * Ele só desenha a grade e emite `onAction`; quem estiver do outro lado
 * decide o que cada id faz.
 */

import type { CSSProperties, ReactElement } from 'react'
import { SKIN, FONT_SIZE, FORGE_FONT_STACK } from '../skin'
import type { PanelProps } from '../types'
import './panels.css'

export type DevActionId =
  | 'unlimitedLands'
  | 'viewAll'
  | 'generateMana'
  | 'setupGame'
  | 'dumpGame'
  | 'tutor'
  | 'addCounter'
  | 'subtractCounter'
  | 'tapPermanent'
  | 'untapPermanent'
  | 'setLife'
  | 'winGame'
  | 'cardToBattlefield'
  | 'tokenToBattlefield'
  | 'exileFromPlay'
  | 'cardToHand'
  | 'exileFromHand'
  | 'cardToLibrary'
  | 'cardToGraveyard'
  | 'cardToExile'
  | 'castSpellOrPlayLand'
  | 'repeatAddCard'
  | 'removeFromGame'
  | 'riggedRoll'
  | 'walkTo'
  | 'askAI'
  | 'askSimulationAI'

interface DevButtonSpec {
  id: DevActionId
  label: string
  /** "Unlimited Lands" e "View All" — os únicos alternáveis (CDev.java:80-90). */
  toggle?: boolean
}

const BUTTONS: readonly DevButtonSpec[] = [
  { id: 'unlimitedLands', label: 'Unlimited Lands', toggle: true },
  { id: 'viewAll', label: 'View All', toggle: true },
  { id: 'generateMana', label: 'Generate Mana' },
  { id: 'setupGame', label: 'Setup Game' },
  { id: 'dumpGame', label: 'Dump Game' },
  { id: 'tutor', label: 'Tutor' },
  { id: 'addCounter', label: 'Add Counter' },
  { id: 'subtractCounter', label: 'Subtract Counter' },
  { id: 'tapPermanent', label: 'Tap Permanent' },
  { id: 'untapPermanent', label: 'Untap Permanent' },
  { id: 'setLife', label: 'Set Life' },
  { id: 'winGame', label: 'Win Game' },
  { id: 'cardToBattlefield', label: 'Card to Battlefield' },
  { id: 'tokenToBattlefield', label: 'Token to Battlefield' },
  { id: 'exileFromPlay', label: 'Exile from Play' },
  { id: 'cardToHand', label: 'Card to Hand' },
  { id: 'exileFromHand', label: 'Exile from Hand' },
  { id: 'cardToLibrary', label: 'Card to Library' },
  { id: 'cardToGraveyard', label: 'Card to Graveyard' },
  { id: 'cardToExile', label: 'Card to Exile' },
  { id: 'castSpellOrPlayLand', label: 'Cast Spell or Play Land' },
  { id: 'repeatAddCard', label: 'Repeat Add Card' },
  { id: 'removeFromGame', label: 'Remove from Game' },
  { id: 'riggedRoll', label: 'Rigged Roll' },
  { id: 'walkTo', label: 'Walk To' },
  { id: 'askAI', label: 'Ask AI' },
  { id: 'askSimulationAI', label: 'Ask Simulation AI' },
]

export interface DevPanelProps extends PanelProps {
  toggled?: Partial<Record<DevActionId, boolean>>
  /**
   * Sem despachante de ação nenhum no protocolo hoje — gerar mana, mudar
   * vida, adicionar carta ao campo são mutações que só o motor pode fazer, e
   * `human.rs` não expõe nenhuma delas ainda. O painel inteiro nasce
   * desabilitado por isso; ligar de verdade é mudança de protocolo, não
   * algo que esta peça de UI decide sozinha.
   */
  disabled?: boolean
  onAction?: (id: DevActionId) => void
}

const DISABLED_REASON = 'Sem suporte no protocolo hoje'

export function DevPanel({ toggled = {}, disabled = true, onAction }: DevPanelProps): ReactElement {
  const chrome: CSSProperties & { '--forge-hover'?: string; '--forge-active'?: string } = {
    background: SKIN.THEME.css,
    color: SKIN.TEXT.css,
    fontFamily: FORGE_FONT_STACK,
    fontSize: FONT_SIZE.default,
    '--forge-hover': SKIN.HOVER.css,
    '--forge-active': SKIN.ACTIVE.css,
  }

  return (
    <div className="forgePanel forgeDev" style={chrome}>
      <div className="forgeDev__grid">
        {BUTTONS.map((button) => {
          const isOn = button.toggle === true && toggled[button.id] === true
          return (
            <button
              key={button.id}
              type="button"
              className={isOn ? 'forgeDev__btn forgeDev__btn--on' : 'forgeDev__btn'}
              disabled={disabled}
              title={disabled ? `${button.label} — ${DISABLED_REASON}` : button.label}
              aria-pressed={button.toggle === true ? isOn : undefined}
              onClick={() => onAction?.(button.id)}
            >
              {button.label}
            </button>
          )
        })}
      </div>
    </div>
  )
}
