/**
 * O VField do Forge desktop: a coluna de identidade do jogador (retrato +
 * painel de detalhes) mais a trilha de fases, ao lado do campo de batalha.
 *
 * Proporções de `VField.java:168-171` (`FIELD.*` em `skin.ts`) — vêm de
 * restrições MigLayout travadas (`w 10%!`, `w 5%!`, `w 85%!`), então são
 * exatas, não sugestões. Este componente NÃO desenha o campo de batalha: ele
 * reserva os 85% (`FIELD.TABLE_W`) e desenha o que vier em `children` ali.
 */

import clsx from 'clsx'
import type { ReactNode } from 'react'
import { useReducedMotion } from 'motion/react'
import { CRITICAL, FIELD, FORGE_FONT_STACK, SKIN } from '../skin'
import type { Seat } from '../types'
import type { Step } from '../../../types/protocol'
import { status } from '../../../design/tokens'
import { cssVars } from '../../board/boardVisuals'
import { portraitFor } from './avatarIdentity'
import { useAnimatedLife, useLifeFlash } from './lifeMotion'
import { PlayerDetailsPanel } from './PlayerDetailsPanel'
import type { FieldZoneKey } from './PlayerDetailsPanel'
import { PhaseTrack } from './PhaseTrack'
import './field.css'

/** Vermelho de vida crítica e verde-água de ganho — as duas únicas cores do pulso, reaproveitadas de `design/tokens.status` em vez de inventadas aqui. */
const LIFE_VARS = cssVars({
  '--forge-life-gain': status.success,
  '--forge-life-loss': status.life,
  '--forge-poison': status.poison,
})

/** Fonte e cores do skin do Forge, como CSS custom properties — `field.css` é
 *  CSS puro e não importa TypeScript, então `SKIN`/`FORGE_FONT_STACK`
 *  (`skin.ts`) chegam à folha de estilo por aqui, uma vez, na raiz. */
const FIELD_VARS = cssVars({
  '--forge-font': FORGE_FONT_STACK,
  '--forge-theme': SKIN.THEME.css,
  '--forge-borders': SKIN.BORDERS.css,
  '--forge-text': SKIN.TEXT.css,
})

export interface FieldProps {
  seat: Seat
  /** `GameView.step` — a mesma fase para os dois lados da mesa; só o painel muda com o assento. */
  currentStep: Step
  /** Campo espelhado — o do oponente, no topo da tela. Inverte avatar/detalhes, NÃO a trilha de fases. */
  mirror?: boolean
  /** Fases em que ESTE assento armou parada. */
  armedStops?: ReadonlySet<string>
  onToggleStop?: (phaseKey: string) => void
  onOpenZone?: (zone: FieldZoneKey) => void
  /** O campo de batalha em si — quem chama desenha; este componente só reserva os 85% (`FIELD.TABLE_W`). */
  children?: ReactNode
  className?: string
}

export function Field({
  seat,
  currentStep,
  mirror = false,
  armedStops,
  onToggleStop,
  onOpenZone,
  children,
  className,
}: FieldProps) {
  const reduced = useReducedMotion() === true
  const life = useAnimatedLife(seat.life, reduced)
  const flash = useLifeFlash(seat.life, reduced)
  const portrait = portraitFor(seat.name)

  const lifeCritical = seat.life <= CRITICAL.LIFE
  const poisonCritical = seat.poison >= CRITICAL.POISON
  const hasPoison = seat.poison > 0

  return (
    <div className={clsx('forge-field', seat.hasLost && 'forge-field--lost', className)} style={FIELD_VARS}>
      <div
        className={clsx('forge-field__side', mirror && 'forge-field__side--mirror')}
        style={{ width: `${FIELD.SIDE_W * 100}%` }}
      >
        {/* Ancora as setas de alvo de `TargetArrows.tsx`: `data-player-portrait` para dano
            de combate no jogador, `data-player-id` para feitiço/habilidade que mira o
            jogador. Os dois na mesma célula porque são o mesmo "cabeçalho do assento". */}
        <div
          className="forge-field__avatar"
          data-player-portrait={seat.id}
          data-player-id={seat.id}
          style={{ height: `${FIELD.AVATAR_H * 100}%` }}
        >
          <div
            className="forge-field__portrait"
            style={{ background: portrait.gradient, color: portrait.onColor }}
          >
            <span className="forge-field__initials">{portrait.initials}</span>
          </div>
          <div
            className={clsx(
              'forge-field__life-bar',
              lifeCritical && 'forge-field__life-bar--critical',
              flash !== null && `forge-field__life-bar--${flash}`,
            )}
            style={{ ...LIFE_VARS, height: FIELD.LIFE_BAR_H }}
          >
            {hasPoison ? (
              <>
                <span className="forge-field__life-value forge-field__life-value--split">{life}</span>
                <span
                  className={clsx(
                    'forge-field__poison-value',
                    poisonCritical && 'forge-field__poison-value--critical',
                  )}
                  aria-label={`Veneno: ${seat.poison}`}
                >
                  {seat.poison}
                </span>
              </>
            ) : (
              <span className="forge-field__life-value">{life}</span>
            )}
          </div>
        </div>
        <div className="forge-field__details" style={{ height: `${FIELD.DETAILS_H * 100}%` }}>
          <PlayerDetailsPanel seat={seat} onOpenZone={onOpenZone} />
        </div>
      </div>

      <div className="forge-field__phases" style={{ width: `${FIELD.PHASE_W * 100}%` }}>
        <PhaseTrack
          currentStep={currentStep}
          // Só a trilha de quem está na vez acende o degrau atual — ver o
          // comentário de `isActiveTurn` em `PhaseTrack.tsx`.
          isActiveTurn={seat.isActive}
          armedStops={armedStops}
          onToggleStop={onToggleStop}
        />
      </div>

      <div className="forge-field__table" style={{ width: `${FIELD.TABLE_W * 100}%` }}>
        {children}
      </div>
    </div>
  )
}
