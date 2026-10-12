/**
 * A trilha vertical de 12 fases, à direita do avatar/painel de detalhes —
 * `toolbox/special/PhaseIndicator.java:22-33`.
 *
 * Quatro estados, não dois: o preenchimento diz se o degrau é a fase de
 * AGORA (`view.step`, igual para os dois lados da mesa) e a tinta diz se ESTE
 * assento armou parada nela — duas perguntas independentes, por isso quatro
 * visuais em `field.css` (`.forge-phase-chip--*`) e não dois. Na pele moderna
 * a fase de agora é a pílula ciano cheia, e as demais ficam discretas.
 *
 * Não inverte com `mirror`: o campo do oponente espelha avatar e painel de
 * detalhes, mas a trilha lê sempre de cima para baixo na mesma ordem — é o
 * que o Forge original faz, e trocar a ordem obrigaria reaprender a trilha
 * toda vez que o jogador olhasse para o campo do adversário.
 */

import { useId } from 'react'
import clsx from 'clsx'
import { motion } from 'motion/react'
import { useMovimentoReduzido } from '../../../design/moderno'
import { PHASE_TRACK } from '../types'
import type { PhaseChipState } from '../types'
import type { Step } from '../../../types/protocol'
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

/**
 * Mola do deslize da pílula de um degrau ao vizinho: quase crítica, sem
 * quique, assentada em ~150 ms — dentro do teto da mesa. Constante de módulo
 * para o motion não receber um objeto novo a cada render.
 */
const MOLA_DO_DEGRAU = { type: 'spring', stiffness: 500, damping: 40, mass: 0.7 } as const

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
  const reduced = useMovimentoReduzido()
  // Base estável por instância: cada Field (jogador local, cada oponente) tem sua própria
  // trilha, e o realce deslizante não pode migrar de uma trilha para a outra.
  const instanceId = useId()

  return (
    <div className={clsx('forge-phase-track', className)}>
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
            {/* A pílula ciano É o realce: existe sempre no degrau atual (sem
                ela a fase de agora ficaria sem cor). Com movimento, o mesmo
                `layoutId` a faz DESLIZAR do degrau anterior até este — só
                `transform`. Com movimento reduzido, sem `layoutId`, ela só
                aparece no lugar novo. */}
            {isActive && (
              <motion.span
                className="forge-phase-chip__glow"
                aria-hidden="true"
                layoutId={reduced ? undefined : `forge-phase-glow-${instanceId}`}
                transition={MOLA_DO_DEGRAU}
              />
            )}
            <span className="forge-phase-chip__label">{step.label}</span>
          </button>
        )
      })}
    </div>
  )
}
