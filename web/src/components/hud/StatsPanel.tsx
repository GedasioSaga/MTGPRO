import { useLayoutEffect, useMemo, useRef, useState } from 'react'
import type { KeyboardEvent, PointerEvent, ReactElement, RefObject } from 'react'
import { clsx } from 'clsx'
import { useMatchStore } from '../../state/matchStore'
import { initialsOf } from '../board/boardVisuals'
import { useHistoricoDaLeitura } from './historicoDaLeitura'
import {
  currentLives,
  damageInTurn,
  damageTotals,
  handCounts,
  lifeByTurn,
  permanentCounts,
  playerNames,
  REFERENCE_LIFE,
  seatColor,
  seatCountOf,
} from './matchStats'
import type { LifeByTurn } from './matchStats'
// `.forgePanel` e o estado vazio são os mesmos dos outros painéis do dock.
import '../forge/panels/panels.css'
import './leitura.css'

/**
 * A aba "Leitura": mostra POR QUE um lado está ganhando, não só que está.
 *
 * Na pele moderna (12/10/2026): sem placa de metal, o vidro é da célula do
 * dock; hierarquia por opacidade do branco; a cor de cada assento só nas
 * MARCAS (linha, coluna, segmento, chave) — número e nome ficam na tinta do
 * texto, que se lê em qualquer cor de assento.
 *
 * Três leituras, de cima para baixo:
 *
 * 1. Vida por turno e dano por turno num gráfico só, com o MESMO eixo de
 *    turnos: a queda de uma linha fica em cima da coluna de dano que a causou.
 * 2. A legenda, que é também o placar. Com o mouse no gráfico (ou foco e
 *    setas), ela passa a mostrar o turno em mira — vida e dano de cada um. É a
 *    "dica" do gráfico, mas fora dele: num painel de 300 px uma dica flutuante
 *    cobria as próprias linhas e saía pela borda.
 * 3. A comparação Vida / Mão / Permanentes / Dano causado: números em colunas
 *    por assento, o maior em destaque, e a barra de proporção.
 *
 * Commander de 2 a 4 jogadores é o formato principal: toda leitura é por
 * assento (`seatCount`), nunca uma dupla fixa. Painel estreito empilha; largo
 * (container query em `leitura.css`) põe a comparação ao lado do gráfico.
 *
 * O histórico mora em `historicoDaLeitura.ts`, fora do painel: o dock só
 * monta a aba ativa, e o gráfico não pode recomeçar a cada troca de aba.
 */
export function StatsPanel(): ReactElement {
  const view = useMatchStore((s) => s.view)
  const stats = useHistoricoDaLeitura()
  const [aim, setAim] = useState<number | null>(null)

  const seatCount = seatCountOf(view)
  const names = useMemo(() => distinctNames(playerNames(view, seatCount)), [view, seatCount])
  const lives = currentLives(view, stats.samples, seatCount)
  const turn = view?.turn ?? 0
  // A vida da visão fecha o turno corrente: o ponto final da linha é o mesmo
  // número que a legenda e o avatar mostram. Chave em texto para o `useMemo`
  // não refazer a série só porque o array de vidas é novo a cada render.
  const livesKey = lives.join(',')
  const series = useMemo(
    () => lifeByTurn(stats.samples, seatCount, turn, livesKey.split(',').map(Number)),
    [stats.samples, seatCount, turn, livesKey],
  )
  const perTurn = useMemo(
    () => series.turns.map((t) => damageInTurn(stats.damage, t, seatCount)),
    [series.turns, stats.damage, seatCount],
  )

  if (view === null) {
    return (
      <div className="forgePanel leitura">
        <p className="forgePanel__empty">A leitura aparece quando a partida começa.</p>
      </div>
    )
  }

  const aimed = aim !== null && aim < series.turns.length ? aim : null
  const lost = Array.from({ length: seatCount }, (_, seat) => view.players[seat]?.hasLost ?? false)

  return (
    <div className="forgePanel leitura">
      <div className="leitura__corpo">
        <section className="leitura__bloco leitura__bloco--grafico" aria-label="Vida e dano por turno">
          <header className="leitura__cabeca">
            <h3 className="leitura__rotulo">Vida por turno</h3>
            <span className={clsx('leitura__turno', aimed !== null && 'leitura__turno--mira')}>
              Turno {aimed !== null ? series.turns[aimed] : turn}
            </span>
          </header>
          <MatchChart
            series={series}
            perTurn={perTurn}
            names={names}
            lives={lives}
            aim={aimed}
            onAim={setAim}
          />
          <Legend
            names={names}
            lives={aimed !== null ? series.lives.map((seatLives) => seatLives[aimed] ?? 0) : lives}
            dealt={aimed !== null ? (perTurn[aimed] ?? null) : null}
            lost={aimed !== null ? null : lost}
          />
        </section>

        <section className="leitura__bloco leitura__bloco--comparacao" aria-label="Comparação entre os jogadores">
          <Comparison
            names={names}
            rows={[
              { label: 'Vida', values: lives },
              { label: 'Mão', values: handCounts(view, seatCount) },
              { label: 'Permanentes', values: permanentCounts(view, seatCount) },
              { label: 'Dano causado', values: damageTotals(stats.damage, seatCount) },
            ]}
          />
        </section>
      </div>
    </div>
  )
}

// ---------------------------------------------------------------------------
// Nomes
// ---------------------------------------------------------------------------

/**
 * Dois assentos com o mesmo baralho: o servidor já desempata com "#2"
 * ("Storm of Adeliz #2"); se um dia não desempatar, o número do assento entra
 * aqui, para a legenda nunca mostrar dois assentos como um só.
 */
function distinctNames(names: string[]): string[] {
  return names.map((name, seat) =>
    names.filter((other) => other === name).length > 1 ? `${name} #${seat + 1}` : name,
  )
}

/** `"Storm of Adeliz #2"` → base e sufixo, para o corte com reticências nunca comer o sufixo. */
function splitSuffix(name: string): { base: string; suffix: string } {
  const found = /^(.*?)(\s#\d+)$/.exec(name)
  return found === null ? { base: name, suffix: '' } : { base: found[1], suffix: found[2] }
}

/** Sigla da coluna: as iniciais do baralho mais o número do desempate ("SA2"). */
function seatInitials(name: string): string {
  const { base, suffix } = splitSuffix(name)
  return initialsOf(base) + suffix.replace(/\D/g, '')
}

/** Nome que corta com reticências na base e mantém o "#2" sempre à vista. */
function SeatName({ name, className }: { name: string; className: string }): ReactElement {
  const { base, suffix } = splitSuffix(name)
  return (
    <span className={className} title={name}>
      <span className="leitura__nomeBase">{base}</span>
      {suffix !== '' ? <span className="leitura__nomeSufixo">{suffix}</span> : null}
    </span>
  )
}

// ---------------------------------------------------------------------------
// Gráfico: vida (linhas) e dano (colunas) com um eixo de turnos só
// ---------------------------------------------------------------------------

/** Folgas do desenho, em px. O SVG é desenhado em pixel real, sem escalar traço. */
const PAD_LEFT = 26
const PAD_RIGHT = 8
const PAD_TOP = 10
const DAMAGE_H = 28
const DAMAGE_GAP = 22
const AXIS_H = 16
/** Distância mínima entre dois rótulos de turno no eixo. */
const TICK_MIN_PX = 34
/** Coluna de dano: nunca mais larga que isto, nunca mais fina que 2 px. */
const COLUMN_MAX = 12

function useElementSize(): [RefObject<HTMLDivElement | null>, { w: number; h: number }] {
  const ref = useRef<HTMLDivElement | null>(null)
  const [size, setSize] = useState({ w: 0, h: 0 })

  useLayoutEffect(() => {
    const node = ref.current
    if (node === null) return
    setSize({ w: node.clientWidth, h: node.clientHeight })
    const observer = new ResizeObserver((entries) => {
      for (const entry of entries) {
        setSize({ w: Math.round(entry.contentRect.width), h: Math.round(entry.contentRect.height) })
      }
    })
    observer.observe(node)
    return () => observer.disconnect()
  }, [])

  return [ref, size]
}

function MatchChart({
  series,
  perTurn,
  names,
  lives,
  aim,
  onAim,
}: {
  series: LifeByTurn
  /** Dano de cada assento em cada turno de `series.turns`. */
  perTurn: number[][]
  names: string[]
  lives: number[]
  aim: number | null
  onAim: (index: number | null) => void
}): ReactElement {
  const [ref, { w, h }] = useElementSize()
  const n = series.turns.length

  const lifeTop = PAD_TOP
  const lifeBottom = Math.max(lifeTop + 24, h - AXIS_H - DAMAGE_H - DAMAGE_GAP)
  const damageTop = lifeBottom + DAMAGE_GAP
  const damageBottom = damageTop + DAMAGE_H
  const plotW = Math.max(0, w - PAD_LEFT - PAD_RIGHT)
  const slot = n > 0 ? plotW / n : plotW

  // Teto em múltiplo de 10 acima da maior vida: Commander começa em 40.
  const ceiling = Math.max(REFERENCE_LIFE, Math.ceil(Math.max(0, ...series.lives.flat()) / 10) * 10)
  const yLife = (life: number): number => lifeBottom - clamp01(life / ceiling) * (lifeBottom - lifeTop)
  const x = (index: number): number => PAD_LEFT + (index + 0.5) * slot

  const peak = Math.max(1, ...perTurn.map((dealt) => dealt.reduce((sum, v) => sum + v, 0)))
  const columnW = Math.max(2, Math.min(COLUMN_MAX, slot * 0.56))

  // Rótulos de turno ancorados no ÚLTIMO: o turno corrente sempre tem rótulo.
  const tickStep = Math.max(1, Math.ceil(TICK_MIN_PX / Math.max(1, slot)))
  const ticks = series.turns
    .map((turn, index) => ({ turn, index }))
    .filter(({ index }) => (n - 1 - index) % tickStep === 0)

  const gridLines = ceiling === REFERENCE_LIFE ? [REFERENCE_LIFE] : [REFERENCE_LIFE, ceiling]

  function onPointerMove(event: PointerEvent<SVGSVGElement>): void {
    if (n === 0) return
    const left = event.currentTarget.getBoundingClientRect().left
    const index = Math.floor((event.clientX - left - PAD_LEFT) / Math.max(1, slot))
    onAim(Math.min(n - 1, Math.max(0, index)))
  }

  function onKeyDown(event: KeyboardEvent<HTMLDivElement>): void {
    if (n === 0) return
    if (event.key === 'Escape') {
      onAim(null)
      return
    }
    const current = aim ?? n - 1
    const next =
      event.key === 'ArrowLeft' ? current - 1
      : event.key === 'ArrowRight' ? current + 1
      : event.key === 'Home' ? 0
      : event.key === 'End' ? n - 1
      : null
    if (next === null) return
    event.preventDefault()
    onAim(Math.min(n - 1, Math.max(0, next)))
  }

  const summary = `Vida por turno. ${names.map((name, seat) => `${name} com ${lives[seat] ?? 0}`).join(', ')}.`
  const drawable = w > 0 && h > 0 && n > 0
  const aimX = aim !== null ? x(aim) : 0

  return (
    <div
      ref={ref}
      className="leitura__grafico"
      tabIndex={0}
      role="group"
      aria-roledescription="gráfico"
      aria-label={`${summary} Setas percorrem os turnos; a legenda mostra o turno escolhido.`}
      onKeyDown={onKeyDown}
      onFocus={() => {
        if (aim === null && n > 0) onAim(n - 1)
      }}
      onBlur={() => onAim(null)}
    >
      {drawable ? (
        <svg
          width={w}
          height={h}
          viewBox={`0 0 ${w} ${h}`}
          className="leitura__svg"
          aria-hidden="true"
          onPointerMove={onPointerMove}
          onPointerLeave={() => onAim(null)}
        >
          {/* Grade: só as vidas de referência, em fio de cabelo. */}
          {gridLines.map((value) => (
            <g key={value}>
              <line className="leitura__grade" x1={PAD_LEFT} x2={w - PAD_RIGHT} y1={yLife(value)} y2={yLife(value)} />
              <text className="leitura__eixo" x={PAD_LEFT - 6} y={yLife(value) + 3.5} textAnchor="end">
                {value}
              </text>
            </g>
          ))}
          <line className="leitura__base" x1={PAD_LEFT} x2={w - PAD_RIGHT} y1={yLife(0)} y2={yLife(0)} />
          <text className="leitura__eixo" x={PAD_LEFT - 6} y={yLife(0) + 3.5} textAnchor="end">
            0
          </text>

          {/* Vida: uma linha por assento, ponto final com anel da superfície. */}
          {names.map((_, seat) => {
            const points = series.lives[seat] ?? []
            const d = points
              .map((life, i) => `${i === 0 ? 'M' : 'L'}${x(i).toFixed(1)} ${yLife(life).toFixed(1)}`)
              .join(' ')
            const last = points.length - 1
            return (
              <g key={seat}>
                {points.length > 1 ? (
                  <path d={d} className="leitura__linha" style={{ stroke: seatColor(seat).core }} />
                ) : null}
                <circle
                  cx={x(last)}
                  cy={yLife(points[last] ?? 0)}
                  r={4}
                  className="leitura__ponto"
                  style={{ fill: seatColor(seat).core }}
                />
              </g>
            )
          })}

          {/* Dano por turno: colunas empilhadas por assento, mesmo eixo de turnos. */}
          <text className="leitura__eixo leitura__eixo--banda" x={PAD_LEFT} y={damageTop - 7}>
            Dano por turno
          </text>
          <line className="leitura__base" x1={PAD_LEFT} x2={w - PAD_RIGHT} y1={damageBottom} y2={damageBottom} />
          {perTurn.map((dealt, i) => {
            let top = damageBottom
            return (
              <g key={series.turns[i]}>
                {dealt.map((amount, seat) => {
                  if (amount <= 0) return null
                  const height = Math.max(1.5, (amount / peak) * DAMAGE_H)
                  top -= height
                  // `height - 1`: o vão de 1 px entre segmentos é a superfície
                  // aparecendo, não um contorno desenhado.
                  return (
                    <rect
                      key={seat}
                      x={x(i) - columnW / 2}
                      y={top}
                      width={columnW}
                      height={Math.max(1, height - 1)}
                      rx={1}
                      style={{ fill: seatColor(seat).core }}
                    />
                  )
                })}
              </g>
            )
          })}

          {ticks.map(({ turn, index }) => (
            <text key={turn} className="leitura__eixo" x={x(index)} y={damageBottom + 13} textAnchor="middle">
              T{turn}
            </text>
          ))}

          {/* Mira: o turno sob o cursor, em todas as séries de uma vez. */}
          {aim !== null ? (
            <g>
              <line className="leitura__mira" x1={aimX} x2={aimX} y1={lifeTop - 4} y2={damageBottom} />
              {names.map((_, seat) => (
                <circle
                  key={seat}
                  cx={aimX}
                  cy={yLife(series.lives[seat]?.[aim] ?? 0)}
                  r={4}
                  className="leitura__ponto"
                  style={{ fill: seatColor(seat).core }}
                />
              ))}
            </g>
          ) : null}
        </svg>
      ) : null}
    </div>
  )
}

// ---------------------------------------------------------------------------
// Legenda: o placar, ou a leitura do turno em mira
// ---------------------------------------------------------------------------

function Legend({
  names,
  lives,
  dealt,
  lost,
}: {
  names: string[]
  lives: number[]
  /** Dano de cada um no turno em mira; `null` fora da mira. */
  dealt: number[] | null
  /** Quem já saiu da partida; `null` na mira (fala do turno, não de agora). */
  lost: boolean[] | null
}): ReactElement {
  return (
    <ul className={clsx('leitura__legenda', dealt !== null && 'leitura__legenda--mira')}>
      {names.map((name, seat) => (
        <li key={seat} className={clsx('leitura__legendaItem', lost?.[seat] && 'leitura__legendaItem--fora')}>
          <span className="leitura__chave leitura__chave--linha" style={{ backgroundColor: seatColor(seat).core }} />
          <SeatName name={name} className="leitura__legendaNome" />
          {lost?.[seat] ? <span className="leitura__nota">fora</span> : null}
          {dealt !== null && (dealt[seat] ?? 0) > 0 ? (
            <span className="leitura__nota">causou {dealt[seat]}</span>
          ) : null}
          <span className="leitura__legendaVida">{lives[seat] ?? 0}</span>
        </li>
      ))}
    </ul>
  )
}

// ---------------------------------------------------------------------------
// Comparação
// ---------------------------------------------------------------------------

/**
 * Uma linha por medida, uma coluna por assento: os números se comparam na
 * vertical e na horizontal sem procurar. O maior de cada linha acende — é a
 * vantagem que se lê sem ler número —, e a barra embaixo dá a proporção.
 */
function Comparison({
  names,
  rows,
}: {
  names: string[]
  rows: { label: string; values: number[] }[]
}): ReactElement {
  return (
    <div
      className="leitura__tabela"
      style={{ gridTemplateColumns: `minmax(0, 1fr) repeat(${names.length}, minmax(2.4em, auto))` }}
    >
      <span aria-hidden="true" />
      {names.map((name, seat) => (
        <span key={seat} className="leitura__colunaAssento" title={name}>
          <span className="leitura__chave leitura__chave--bloco" style={{ backgroundColor: seatColor(seat).core }} />
          {seatInitials(name)}
        </span>
      ))}
      {rows.map((row) => (
        <ComparisonRow key={row.label} label={row.label} values={row.values} names={names} />
      ))}
    </div>
  )
}

function ComparisonRow({ label, values, names }: { label: string; values: number[]; names: string[] }): ReactElement {
  const max = Math.max(...values)
  const min = Math.min(...values)
  const total = values.reduce((sum, v) => sum + Math.max(0, v), 0)
  return (
    <>
      <span className="leitura__medida">{label}</span>
      {values.map((value, seat) => (
        <span
          key={seat}
          className={clsx('leitura__valor', max > min && value === max && 'leitura__valor--lider')}
          aria-label={`${label}, ${names[seat]}: ${value}`}
        >
          {value}
        </span>
      ))}
      <span className="leitura__proporcao" aria-hidden="true">
        {total > 0
          ? values.map((value, seat) =>
              value > 0 ? <span key={seat} style={{ flexGrow: value, backgroundColor: seatColor(seat).core }} /> : null,
            )
          : null}
      </span>
    </>
  )
}

function clamp01(value: number): number {
  if (!Number.isFinite(value)) return 0
  return Math.min(1, Math.max(0, value))
}
