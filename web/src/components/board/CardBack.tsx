import { useId } from 'react'
import clsx from 'clsx'
import { hashString } from '../../design/color'

export interface CardBackProps {
  /** Semente do padrão: cartas diferentes ganham verso levemente diferente. */
  seed: string
  className?: string
}

/**
 * Verso de carta em SVG inline: couro escuro, moldura dourada dupla, cantos
 * ornamentados em diamante e um medalhão central com estrela de bússola.
 *
 * Precisa ler como carta de TCG virada para baixo em duas escalas bem
 * diferentes — a pilha grande do deck e a mão minúscula do oponente — por
 * isso o miolo é geométrico e de traço grosso, não detalhe fino que some
 * a 40px de largura. Nada de imagem externa: o app roda offline.
 *
 * Design próprio desta mesa, não o verso da Wizards — sem o preto
 * característico deles nem o arco de cinco símbolos de mana.
 */
export function CardBack({ seed, className }: CardBackProps) {
  const gradientId = useId()
  const hash = hashString(seed)
  // Leve variação de carta pra carta, pra pilha não parecer fotocópia — nunca
  // o bastante pra parecer torta.
  const spin = (hash % 30) - 15
  const shimmer = 0.82 + ((hash >> 5) % 12) / 100

  const leatherId = `${gradientId}-leather`
  const goldId = `${gradientId}-gold`
  const goldSoftId = `${gradientId}-gold-soft`

  return (
    <div
      className={clsx('size-full overflow-hidden rounded-[7px] ring-1 ring-white/10', className)}
      style={{
        boxShadow: 'inset 0 0 0 1px rgba(0,0,0,0.6), 0 6px 18px -10px rgba(0,0,0,0.9)',
      }}
      role="img"
      aria-label="Carta virada para baixo"
    >
      <svg
        viewBox="0 0 100 140"
        preserveAspectRatio="none"
        aria-hidden="true"
        focusable="false"
        className="block size-full"
      >
        <defs>
          <radialGradient id={leatherId} cx="0.5" cy="0.3" r="0.92">
            <stop offset="0%" stopColor="#251a2d" />
            <stop offset="55%" stopColor="#160f1e" />
            <stop offset="100%" stopColor="#09070d" />
          </radialGradient>
          <linearGradient id={goldId} x1="0" y1="0" x2="0.3" y2="1">
            <stop offset="0%" stopColor="#f0dca0" />
            <stop offset="45%" stopColor="#b8934f" />
            <stop offset="100%" stopColor="#6b4f26" />
          </linearGradient>
          <radialGradient id={goldSoftId} cx="0.5" cy="0.5" r="0.5">
            <stop offset="0%" stopColor="#f4e2ad" stopOpacity={shimmer} />
            <stop offset="60%" stopColor="#9c7a41" stopOpacity="0.5" />
            <stop offset="100%" stopColor="#4a371c" stopOpacity="0" />
          </radialGradient>
        </defs>

        <rect x="0" y="0" width="100" height="140" fill={`url(#${leatherId})`} />

        {/* Moldura dupla: traço grosso por fora pra sobreviver ao encolhimento,
            fio fino por dentro pra dar profundidade de perto. */}
        <rect
          x="5"
          y="5"
          width="90"
          height="130"
          rx="4"
          fill="none"
          stroke={`url(#${goldId})`}
          strokeWidth="2.2"
        />
        <rect
          x="9.5"
          y="9.5"
          width="81"
          height="121"
          rx="3"
          fill="none"
          stroke="rgba(240,216,160,0.32)"
          strokeWidth="0.6"
        />

        {/* Diamantes de canto — a "ornamentação" que sobrevive a 40px. */}
        {CORNERS.map(([cx, cy]) => (
          <rect
            key={`${cx}-${cy}`}
            x={cx - 2.6}
            y={cy - 2.6}
            width="5.2"
            height="5.2"
            rx="0.6"
            fill={`url(#${goldId})`}
            transform={`rotate(45 ${cx} ${cy})`}
          />
        ))}

        {/* Medalhão central: anel duplo + estrela de bússola de traço grosso,
            não uma roseta de pétalas — é crachá, não flor. */}
        <g transform={`rotate(${spin} 50 72)`}>
          <circle cx="50" cy="72" r="19.5" fill={`url(#${goldSoftId})`} />
          <circle cx="50" cy="72" r="17" fill="rgba(9,7,13,0.88)" />
          <circle cx="50" cy="72" r="17" fill="none" stroke={`url(#${goldId})`} strokeWidth="1.5" />
          <circle
            cx="50"
            cy="72"
            r="12.5"
            fill="none"
            stroke="rgba(240,216,160,0.35)"
            strokeWidth="0.5"
          />
          <path
            d="M50 59 L54.5 67.5 L63 72 L54.5 76.5 L50 85 L45.5 76.5 L37 72 L45.5 67.5 Z"
            fill={`url(#${goldId})`}
          />
          <circle cx="50" cy="72" r="2.8" fill="#f6e9c4" />
        </g>
      </svg>
    </div>
  )
}

const CORNERS: ReadonlyArray<readonly [number, number]> = [
  [12, 12],
  [88, 12],
  [12, 128],
  [88, 128],
]
