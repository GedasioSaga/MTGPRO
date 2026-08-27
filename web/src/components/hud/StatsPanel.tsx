import { motion, useReducedMotion } from 'motion/react'
import { useEffect, useLayoutEffect, useRef, useState } from 'react'
import type { RefObject } from 'react'
import { Divider } from '../ui/Divider'
import { Panel } from '../ui/Panel'
import { useMatchStore } from '../../state/matchStore'
import {
  currentLives,
  damageTotals,
  EMPTY_STATS,
  handCounts,
  permanentCounts,
  playerNames,
  reduceStats,
  REFERENCE_LIFE,
  seatColor as statSeatColor,
  seatCountOf,
} from './matchStats'
import type { LifeSample, MatchStats, TurnDamage } from './matchStats'
import type { GameView } from '../../types/protocol'

const SPARK_HEIGHT = 92
const SPARK_PAD = 8
const VISIBLE_TURNS = 6

/**
 * Painel de leitura da partida: mostra POR QUE um lado está ganhando, e não só
 * que está. O store guarda a `GameView` corrente mas não o passado, então o
 * histórico de vida e o dano por turno são acumulados aqui, a partir dos
 * `MatchEvent` que passam pela fila.
 *
 * Commander de 2 a 4 jogadores é o formato principal do produto, então cada
 * leitura abaixo é por assento (`seatCount`), não uma dupla fixa — uma mesa
 * de 4 não perde os assentos 2 e 3 silenciosamente.
 */
export function StatsPanel({ className }: { className?: string }) {
  const view = useMatchStore((s) => s.view)
  const stats = useMatchStats(view)
  const reduceMotion = useReducedMotion()

  const seatCount = seatCountOf(view)
  const names = playerNames(view, seatCount)
  const lives = currentLives(view, stats.samples, seatCount)
  const totals = damageTotals(stats.damage, seatCount)

  return (
    <motion.div
      initial={reduceMotion ? false : { opacity: 0, y: 10 }}
      animate={{ opacity: 1, y: 0 }}
      transition={reduceMotion ? undefined : { duration: 0.42, ease: [0.16, 1, 0.3, 1] }}
      className={className}
    >
      <Panel
        elevation="floating"
        material="metal"
        className="flex w-full flex-col gap-3 rounded-xl px-4 py-3.5"
        aria-label="Estatísticas da partida"
      >
        <header className="flex items-baseline justify-between gap-2">
          <h2 className="caps text-[13px] tracking-caps text-ink-strong">Leitura da partida</h2>
          <span className="caps text-hud text-ink-faint">Turno {view?.turn ?? 0}</span>
        </header>

        <LifeChart samples={stats.samples} names={names} lives={lives} seatCount={seatCount} />

        <Divider />

        <div className="flex flex-col gap-2.5">
          <VersusRow label="Vida" values={lives} names={names} />
          <VersusRow label="Mão" values={handCounts(view, seatCount)} names={names} />
          <VersusRow label="Permanentes" values={permanentCounts(view, seatCount)} names={names} />
          <VersusRow label="Dano causado" values={totals} names={names} />
        </div>

        <Divider label="Dano por turno" />

        <DamageByTurn damage={stats.damage} names={names} />
      </Panel>
    </motion.div>
  )
}

// ---------------------------------------------------------------------------
// Acúmulo de histórico
// ---------------------------------------------------------------------------

/**
 * Escuta a fila de eventos direto no store (não pela seleção de estado) porque
 * cada evento precisa ser contado exatamente uma vez: um `useEffect` sobre
 * `currentEvent` perderia eventos consumidos no mesmo tick de render.
 */
function useMatchStats(view: GameView | null): MatchStats {
  const [stats, setStats] = useState<MatchStats>(EMPTY_STATS)
  const seed = useMatchStore((s) => s.seed)

  useEffect(() => {
    setStats(EMPTY_STATS)
  }, [seed])

  useEffect(() => {
    return useMatchStore.subscribe((state, prev) => {
      const event = state.currentEvent
      if (event === null || event === prev.currentEvent) return
      const turn = state.view?.turn ?? 0
      setStats((current) => reduceStats(current, event, turn, state.view))
    })
  }, [])

  // Linha de base: sem ela a curva começaria no primeiro dano, e não na vida
  // inicial de cada assento.
  useEffect(() => {
    if (view === null || view.players.length < 2) return
    setStats((current) =>
      current.samples.length > 0
        ? current
        : {
            ...current,
            samples: [{ turn: view.turn, life: view.players.map((player) => player.life) }],
          },
    )
  }, [view])

  return stats
}

// ---------------------------------------------------------------------------
// Sparkline
// ---------------------------------------------------------------------------

/** Largura real do elemento: o SVG é desenhado em pixels, sem escalar traço. */
function useElementWidth(): [RefObject<HTMLDivElement | null>, number] {
  const ref = useRef<HTMLDivElement | null>(null)
  const [width, setWidth] = useState(0)

  useLayoutEffect(() => {
    const node = ref.current
    if (node === null) return
    setWidth(node.clientWidth)
    const observer = new ResizeObserver((entries) => {
      for (const entry of entries) setWidth(entry.contentRect.width)
    })
    observer.observe(node)
    return () => observer.disconnect()
  }, [])

  return [ref, width]
}

function LifeChart({
  samples,
  names,
  lives,
  seatCount,
}: {
  samples: LifeSample[]
  names: string[]
  lives: number[]
  seatCount: number
}) {
  const [ref, width] = useElementWidth()
  const seats = Array.from({ length: seatCount }, (_, seat) => seat)
  const ceiling = Math.max(REFERENCE_LIFE, ...samples.flatMap((sample) => sample.life))

  const toY = (life: number): number =>
    SPARK_PAD + (1 - clamp01(life / ceiling)) * (SPARK_HEIGHT - SPARK_PAD * 2)

  const toX = (index: number): number => {
    if (samples.length <= 1) return width
    return (index / (samples.length - 1)) * width
  }

  return (
    <div ref={ref} className="metal-well relative overflow-hidden rounded-lg px-0 py-0">
      <svg
        width={width}
        height={SPARK_HEIGHT}
        viewBox={`0 0 ${Math.max(width, 1)} ${SPARK_HEIGHT}`}
        role="img"
        aria-label={`Vida ao longo da partida: ${seats
          .map((seat) => `${names[seat]} com ${lives[seat]}`)
          .join(', ')}`}
        className="block"
      >
        <defs>
          {seats.map((seat) => (
            <linearGradient key={seat} id={`life-fill-${seat}`} x1="0" y1="0" x2="0" y2="1">
              <stop offset="0%" stopColor={statSeatColor(seat).core} stopOpacity="0.28" />
              <stop offset="100%" stopColor={statSeatColor(seat).core} stopOpacity="0" />
            </linearGradient>
          ))}
        </defs>

        {/* Referência: a linha dos 20 e a linha da morte. */}
        <line
          x1={0}
          x2={width}
          y1={toY(REFERENCE_LIFE)}
          y2={toY(REFERENCE_LIFE)}
          stroke="rgba(255,255,255,0.09)"
          strokeDasharray="3 5"
        />
        <line
          x1={0}
          x2={width}
          y1={toY(0)}
          y2={toY(0)}
          stroke="rgba(240,82,77,0.35)"
          strokeDasharray="3 5"
        />

        {width > 0 && samples.length > 0
          ? seats.map((seat) => {
              const points = samples.map((sample, index) => ({
                x: toX(index),
                y: toY(sample.life[seat] ?? 0),
              }))
              const line = points.map((p, i) => `${i === 0 ? 'M' : 'L'}${p.x.toFixed(1)} ${p.y.toFixed(1)}`).join(' ')
              const area = `M0 ${toY(0).toFixed(1)} ${points
                .map((p) => `L${p.x.toFixed(1)} ${p.y.toFixed(1)}`)
                .join(' ')} L${width.toFixed(1)} ${toY(0).toFixed(1)} Z`
              const last = points[points.length - 1]
              return (
                <g key={seat}>
                  <path d={area} fill={`url(#life-fill-${seat})`} />
                  <path
                    d={line}
                    fill="none"
                    stroke={statSeatColor(seat).core}
                    strokeWidth={2}
                    strokeLinecap="round"
                    strokeLinejoin="round"
                  />
                  <circle cx={last.x} cy={last.y} r={3} fill={statSeatColor(seat).bright} />
                </g>
              )
            })
          : null}
      </svg>

      <div className="flex flex-wrap items-center gap-x-3 gap-y-1.5 px-3 pb-2.5">
        {seats.map((seat) => (
          <div key={seat} className="flex min-w-0 items-center gap-2">
            <span
              aria-hidden="true"
              className="size-2 shrink-0 rounded-full"
              style={{ backgroundColor: statSeatColor(seat).core }}
            />
            <span className="truncate text-[12px] text-ink-muted">{names[seat]}</span>
            <span className="numeral text-[18px] leading-none">{lives[seat] ?? 0}</span>
          </div>
        ))}
      </div>
    </div>
  )
}

// ---------------------------------------------------------------------------
// Comparativos
// ---------------------------------------------------------------------------

/** Uma barra por assento, colorida por identidade: a vantagem se lê sem ler número. */
function VersusRow({ label, values, names }: { label: string; values: number[]; names: string[] }) {
  const total = Math.max(1, values.reduce((sum, value) => sum + value, 0))
  return (
    <div>
      <div className="flex items-center justify-between gap-2">
        <span className="caps text-hud text-ink-muted">{label}</span>
        <div className="flex flex-wrap items-baseline justify-end gap-x-2.5 gap-y-1">
          {values.map((value, seat) => (
            <span
              key={seat}
              className="numeral text-[15px] leading-none"
              style={{ color: statSeatColor(seat).bright }}
            >
              {value}
            </span>
          ))}
        </div>
      </div>
      <div className="metal-well mt-1.5 flex h-2 overflow-hidden rounded-full">
        {values.map((value, seat) => (
          <div
            key={seat}
            title={`${label}, ${names[seat]}: ${value}`}
            className="h-full transition-[width] duration-[var(--duration-slow)] ease-out"
            style={{ width: `${clamp01(value / total) * 100}%`, backgroundColor: statSeatColor(seat).core }}
          />
        ))}
      </div>
    </div>
  )
}

function DamageByTurn({ damage, names }: { damage: TurnDamage[]; names: string[] }) {
  const recent = damage.slice(-VISIBLE_TURNS)
  if (recent.length === 0) {
    return <p className="py-1 text-center text-[12px] text-ink-faint">Nenhum dano ainda.</p>
  }
  const peak = Math.max(1, ...recent.flatMap((entry) => entry.dealt))

  return (
    <ul className="flex flex-col gap-1.5">
      {recent.map((entry) => (
        <li key={entry.turn} className="flex items-center gap-2">
          <span className="caps text-hud w-8 shrink-0 text-ink-faint">T{entry.turn}</span>
          <div className="flex min-w-0 flex-1 flex-col gap-1">
            {entry.dealt.map((amount, seat) => (
              <div
                key={seat}
                className="h-1.5 rounded-full transition-[width] duration-[var(--duration-base)] ease-out"
                style={{
                  width: `${clamp01(amount / peak) * 100}%`,
                  backgroundColor: statSeatColor(seat).core,
                  opacity: amount === 0 ? 0.15 : 1,
                }}
                title={`${names[seat]} causou ${amount} no turno ${entry.turn}`}
              />
            ))}
          </div>
          <span className="shrink-0 text-right font-mono text-[11px] tabular-nums text-ink-muted">
            {entry.dealt.join('–')}
          </span>
        </li>
      ))}
    </ul>
  )
}

function clamp01(value: number): number {
  if (!Number.isFinite(value)) return 0
  return Math.min(1, Math.max(0, value))
}
