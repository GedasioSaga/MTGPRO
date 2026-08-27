/**
 * A trilha vertical de 12 fases, à direita do avatar/painel de detalhes —
 * `toolbox/special/PhaseIndicator.java:22-33`.
 *
 * Quatro estados, não dois: a cor diz se o degrau é a fase de AGORA
 * (`view.step`, igual para os dois lados da mesa) e o tom diz se ESTE
 * assento armou parada nela — duas perguntas independentes, por isso quatro
 * cores em `SKIN.PHASE_*` (`skin.ts`) e não duas.
 *
 * Não inverte com `mirror`: o campo do oponente espelha avatar e painel de
 * detalhes, mas a trilha lê sempre de cima para baixo na mesma ordem — é o
 * que o Forge original faz, e trocar a ordem obrigaria reaprender a trilha
 * toda vez que o jogador olhasse para o campo do adversário.
 */

import { useId } from 'react'
import clsx from 'clsx'
import { motion, useReducedMotion } from 'motion/react'
import { SKIN } from '../skin'
import { PHASE_TRACK } from '../types'
import type { PhaseChipState } from '../types'
import type { Step } from '../../../types/protocol'
import { cssVars } from '../../board/boardVisuals'
import './field.css'

/** Cruza "é a fase de agora?" com "tem parada armada?" nos quatro estados de `PhaseChipState`. */
/**
 * A cor de um degrau.
 *
 * `atual` chega resolvido de fora em vez de comparado aqui, porque "é a fase de
 * agora" depende de duas coisas — o passo bater E este assento ser o da vez — e
 * só o chamador sabe a segunda.
 */
function chipState(atual: boolean, armed: boolean): PhaseChipState {
  if (atual) return armed ? 'active-enabled' : 'active-disabled'
  return armed ? 'inactive-enabled' : 'inactive-disabled'
}

const PHASE_VARS = cssVars({
  '--forge-phase-active-enabled': SKIN.PHASE_ACTIVE_ENABLED.css,
  '--forge-phase-active-disabled': SKIN.PHASE_ACTIVE_DISABLED.css,
  '--forge-phase-inactive-enabled': SKIN.PHASE_INACTIVE_ENABLED.css,
  '--forge-phase-inactive-disabled': SKIN.PHASE_INACTIVE_DISABLED.css,
})

export interface PhaseTrackProps {
  /** `GameView.step` — a mesma fase para os dois lados da mesa. */
  currentStep: Step
  /**
   * Este assento é o do jogador da VEZ.
   *
   * Só a trilha de quem está jogando acende o degrau da fase atual. O Forge é
   * explícito nisso: `CMatchUI.updatePhase` (`CMatchUI.java:910-925`) pega
   * `getGameView().getPlayerTurn()`, chama `resetAllPhaseButtons()` — que apaga
   * TODAS as trilhas da mesa — e só então acende o degrau no campo daquele
   * jogador.
   *
   * Sem isto as duas trilhas acendem juntas e a leitura fica errada: parece que
   * o oponente está avançando de fase junto com você, quando na verdade é o seu
   * turno e ele só está esperando. Numa mesa de quatro o efeito é pior ainda —
   * quatro trilhas acesas ao mesmo tempo não dizem de quem é a vez.
   */
  isActiveTurn?: boolean
  /**
   * Passos em que HÁ parada armada.
   *
   * Tipado em `Step`, não em `string`: `PHASE_TRACK[].key` (`types.ts`) já é
   * literal de `Step` via `as const`, e `ArmStopFrame.step` (`protocol.ts`)
   * só aceita `Step` — deixar isto solto em `string` empurraria um cast para
   * quem manda o frame ao servidor. Ver o comentário grande em
   * `ForgeMatch.tsx` sobre por que é o MESMO conjunto em toda trilha da mesa.
   */
  armedStops?: ReadonlySet<Step>
  /** Clicar num degrau alterna a parada armada naquele passo (`CMatchUI.java:1420-1431`). */
  onToggleStop?: (step: Step) => void
  className?: string
}

export function PhaseTrack({
  currentStep,
  isActiveTurn = false,
  armedStops,
  onToggleStop,
  className,
}: PhaseTrackProps) {
  const reduced = useReducedMotion() === true
  // Base estável por instância: cada Field (jogador local, cada oponente) tem sua própria
  // trilha, e o realce deslizante não pode migrar de uma trilha para a outra.
  const instanceId = useId()

  return (
    <div className={clsx('forge-phase-track', className)} style={PHASE_VARS}>
      {PHASE_TRACK.map((step) => {
        const armed = armedStops?.has(step.key) ?? false
        // `currentStep` só conta para quem está na vez; para os demais assentos
        // nenhum degrau é o "atual", e a trilha mostra só as paradas armadas.
        const state = chipState(isActiveTurn && step.key === currentStep, armed)
        const isActive = state === 'active-enabled' || state === 'active-disabled'
        return (
          <button
            key={step.key}
            type="button"
            className={clsx('forge-phase-chip', `forge-phase-chip--${state}`)}
            onClick={() => onToggleStop?.(step.key)}
            aria-pressed={armed}
            aria-label={`Fase ${step.label}${isActive ? ', atual' : ''}${armed ? ', parada armada' : ''}`}
          >
            {isActive && !reduced && (
              <motion.span
                className="forge-phase-chip__glow"
                aria-hidden="true"
                layoutId={`forge-phase-glow-${instanceId}`}
                transition={{ type: 'spring', stiffness: 500, damping: 40, mass: 0.7 }}
              />
            )}
            <span className="forge-phase-chip__label">{step.label}</span>
          </button>
        )
      })}
    </div>
  )
}
