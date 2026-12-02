/**
 * Os gráficos do Laboratório: SVG desenhado pelo React, na largura medida do
 * contêiner. Nenhuma biblioteca — são cinco formas pequenas e fixas.
 *
 * Regras (skill dataviz): cor por token, anel de 2 px da superfície em todo
 * ponto, uma escala por gráfico, texto na tinta de texto, e dica no ponteiro
 * e no teclado onde o gráfico tem foco.
 */
import { createContext, useCallback, useContext, useLayoutEffect, useMemo, useRef, useState } from 'react'
import type { KeyboardEvent, PointerEvent, ReactElement, ReactNode, RefCallback } from 'react'
import type { MaoContada, PontoDaCurva, PontoDeTurno } from './estatisticas'
import { BASE_DA_MESA, wilson } from './estatisticas'
import { dec1, duracaoTexto, pct, plural } from './rodadaNaTela'

// ---------------------------------------------------------------------------
// Largura e dica
// ---------------------------------------------------------------------------

/** A largura do elemento, atualizada no máximo uma vez por quadro. */
function useLargura<T extends HTMLElement>(): [RefCallback<T>, number] {
  const [largura, setLargura] = useState(0)
  const observador = useRef<ResizeObserver | null>(null)
  const ref = useCallback((el: T | null) => {
    observador.current?.disconnect()
    observador.current = null
    if (el === null) return
    let quadro = 0
    const ro = new ResizeObserver((entradas) => {
      cancelAnimationFrame(quadro)
      const w = entradas[0]?.contentRect.width ?? 0
      quadro = requestAnimationFrame(() => setLargura(Math.round(w)))
    })
    ro.observe(el)
    observador.current = ro
    setLargura(Math.round(el.clientWidth))
  }, [])
  return [ref, largura]
}

interface DicaAberta {
  forte: string
  resto: string
  x: number
  y: number
}

interface ApiDaDica {
  mostrar: (forte: string, resto: string, x: number, y: number) => void
  /** A dica em cima do centro do elemento (marca SVG ou HTML). */
  mostrarSobre: (el: Element, forte: string, resto: string) => void
  esconder: () => void
}

const ContextoDaDica = createContext<ApiDaDica>({ mostrar: () => {}, mostrarSobre: () => {}, esconder: () => {} })

function useDica(): ApiDaDica {
  return useContext(ContextoDaDica)
}

const MARGEM_DA_DICA = 8

/** Uma dica só para a tela inteira, presa ao ponteiro ou ao foco. */
export function ProvedorDeDica({ children }: { children: ReactNode }): ReactElement {
  const [dica, setDica] = useState<DicaAberta | null>(null)
  const ref = useRef<HTMLDivElement>(null)
  const api = useMemo<ApiDaDica>(
    () => ({
      mostrar: (forte, resto, x, y) => setDica({ forte, resto, x, y }),
      mostrarSobre: (el, forte, resto) => {
        const r = el.getBoundingClientRect()
        setDica({ forte, resto, x: r.left + r.width / 2, y: r.top + Math.min(r.height / 2, 12) })
      },
      esconder: () => setDica(null),
    }),
    [],
  )

  // Mede e prende na janela antes de pintar: nada de piscar fora do lugar.
  useLayoutEffect(() => {
    const el = ref.current
    if (el === null || dica === null) return
    const r = el.getBoundingClientRect()
    let left = dica.x - r.width / 2
    let top = dica.y - r.height - 12
    if (top < MARGEM_DA_DICA) top = dica.y + 16
    left = Math.max(MARGEM_DA_DICA, Math.min(window.innerWidth - r.width - MARGEM_DA_DICA, left))
    el.style.left = `${left}px`
    el.style.top = `${top}px`
  }, [dica])

  return (
    <ContextoDaDica.Provider value={api}>
      {children}
      {dica !== null ? (
        <div ref={ref} className="lab-dica" role="tooltip">
          <strong>{dica.forte}</strong>
          {dica.resto}
        </div>
      ) : null}
    </ContextoDaDica.Provider>
  )
}

/** Props de uma marca com dica no ponteiro. */
function useAlvo(): (forte: string, resto: string) => {
  onPointerEnter: (e: PointerEvent<SVGElement>) => void
  onPointerLeave: () => void
} {
  const { mostrarSobre, esconder } = useDica()
  return (forte, resto) => ({
    onPointerEnter: (e) => mostrarSobre(e.currentTarget, forte, resto),
    onPointerLeave: esconder,
  })
}

// ---------------------------------------------------------------------------
// Régua da taxa de vitória
// ---------------------------------------------------------------------------

export function ReguaDaTaxa({ vitorias, n }: { vitorias: number; n: number }): ReactElement {
  const [ref, largura] = useLargura<HTMLDivElement>()
  const [lo, hi] = wilson(vitorias, n)
  const p = n > 0 ? vitorias / n : 0
  const w = Math.max(240, largura)
  const h = 96
  const x0 = 14
  const x1 = w - 14
  const X = (v: number): number => x0 + v * (x1 - x0)
  const y = 50
  const apertado = X(hi) - X(lo) < 70
  return (
    <div
      ref={ref}
      className="lab-regua"
      role="img"
      aria-label={`Taxa de vitória ${pct(p)}, faixa provável de ${pct(lo)} a ${pct(hi)}. A base de uma mesa de quatro é 25%.`}
    >
      {largura > 0 ? (
        <svg width={w} height={h} aria-hidden="true">
          <line className="g-base" x1={x0} x2={x1} y1={y} y2={y} />
          {[0, 0.25, 0.5, 0.75, 1].map((t) => (
            <line key={t} className="g-grade" x1={X(t)} x2={X(t)} y1={y - 4} y2={y + 4} />
          ))}
          <text className="g-eixo" x={x0} y={y + 40} textAnchor="start">0%</text>
          <text className="g-eixo" x={x1} y={y + 40} textAnchor="end">100%</text>
          <rect className="g-intervalo" x={X(lo)} y={y - 9} width={Math.max(2, X(hi) - X(lo))} height={18} rx={9} />
          <line className="g-acaso" x1={X(BASE_DA_MESA)} x2={X(BASE_DA_MESA)} y1={y - 26} y2={y + 14} />
          <text className="g-eixo g-eixo--forte" x={X(BASE_DA_MESA)} y={y - 32} textAnchor="middle">acaso, 25%</text>
          <circle className="g-ponto" cx={X(p)} cy={y} r={7} />
          <text className="g-valor" x={apertado ? (X(lo) + X(hi)) / 2 : X(lo)} y={y + 26} textAnchor={apertado ? 'middle' : 'start'}>
            {apertado ? `${pct(lo)} a ${pct(hi)}` : pct(lo)}
          </text>
          {apertado ? null : (
            <text className="g-valor" x={X(hi)} y={y + 26} textAnchor="end">{pct(hi)}</text>
          )}
        </svg>
      ) : null}
    </div>
  )
}

// ---------------------------------------------------------------------------
// Em que turno acaba: um ponto por partida
// ---------------------------------------------------------------------------

const ROTULO_DO_RESULTADO = { vitoria: 'Venceu', derrota: 'Perdeu', empate: 'Empatou' } as const

export function PontosDeTurno({ pontos, mediaVitoria }: { pontos: readonly PontoDeTurno[]; mediaVitoria: number | null }): ReactElement {
  const [ref, largura] = useLargura<HTMLDivElement>()
  const alvo = useAlvo()
  const w = Math.max(260, largura)
  // Empate (ninguém venceu) fica embaixo, com as derrotas, em anel tracejado.
  const temEmpate = pontos.some((p) => p.resultado === 'empate')
  const esq = temEmpate ? 66 : 56
  const turnos = pontos.map((p) => p.turno)
  const tMin = Math.min(...turnos, 99) - 1
  const tMax = Math.max(...turnos, 0) + 1
  const pilhaV = new Map<number, number>()
  const pilhaD = new Map<number, number>()
  for (const p of pontos) {
    const pilha = p.resultado === 'vitoria' ? pilhaV : pilhaD
    pilha.set(p.turno, (pilha.get(p.turno) ?? 0) + 1)
  }
  const altV = Math.max(2, ...pilhaV.values())
  const altD = Math.max(2, ...pilhaD.values())
  // Com muitas partidas por turno a pilha aperta, em vez de crescer sem fim.
  const passo = Math.max(7, Math.min(13, 110 / Math.max(altV, altD)))
  const raio = Math.min(5.5, passo * 0.42)
  const topo = 22
  const eixo = topo + altV * passo + 6
  const h = eixo + 6 + altD * passo + 30
  const X = (t: number): number => esq + ((t - tMin) / Math.max(1, tMax - tMin)) * (w - esq - 10)
  const contV = new Map<number, number>()
  const contD = new Map<number, number>()
  const rotulos: number[] = []
  for (let t = Math.ceil(tMin); t <= tMax; t++) rotulos.push(t)
  return (
    <div ref={ref} className="lab-grafico" role="img" aria-label="Turno em que cada partida acabou: vitórias em cima, derrotas embaixo.">
      {largura > 0 && pontos.length > 0 ? (
        <svg width={w} height={h} aria-hidden="true">
          <text className="g-eixo g-eixo--forte" x={0} y={eixo - 10}>Venceu</text>
          <text className="g-eixo g-eixo--forte" x={0} y={eixo + 20}>{temEmpate ? 'Perdeu ou' : 'Perdeu'}</text>
          {temEmpate ? <text className="g-eixo g-eixo--forte" x={0} y={eixo + 34}>empatou</text> : null}
          <line className="g-base" x1={esq - 6} x2={w} y1={eixo} y2={eixo} />
          {mediaVitoria !== null ? (
            <>
              <line className="g-ref" x1={X(mediaVitoria)} x2={X(mediaVitoria)} y1={topo - 4} y2={eixo} />
              <text className="g-eixo" x={X(mediaVitoria) + 5} y={topo + 2}>média {dec1(mediaVitoria)}</text>
            </>
          ) : null}
          {pontos.map((p, i) => {
            const venceu = p.resultado === 'vitoria'
            const cont = venceu ? contV : contD
            const k = (cont.get(p.turno) ?? 0) + 1
            cont.set(p.turno, k)
            const cx = X(p.turno)
            const cy = venceu ? eixo - 6 - (k - 1) * passo - raio : eixo + 6 + (k - 1) * passo + raio
            const resto = `Partida ${p.numero}${p.duracaoMs === null ? '' : `, ${duracaoTexto(p.duracaoMs)}`}`
            return (
              <g key={i}>
                {venceu ? (
                  <circle className="g-vitoria" cx={cx} cy={cy} r={raio} />
                ) : (
                  <circle className={p.resultado === 'empate' ? 'g-empate' : 'g-derrota'} cx={cx} cy={cy} r={raio * 0.84} />
                )}
                <circle className="g-alvo" cx={cx} cy={cy} r={Math.max(9, passo * 0.8)} {...alvo(`${ROTULO_DO_RESULTADO[p.resultado]} no turno ${p.turno}`, resto)} />
              </g>
            )
          })}
          <text className="g-eixo" x={0} y={h - 6}>turno</text>
          {rotulos.map((t) => (
            <text key={t} className="g-eixo" x={X(t)} y={h - 6} textAnchor="middle">{t}</text>
          ))}
        </svg>
      ) : null}
    </div>
  )
}

// ---------------------------------------------------------------------------
// Terrenos na mão inicial
// ---------------------------------------------------------------------------

export function BarrasDeMao({ maos }: { maos: readonly MaoContada[] }): ReactElement {
  const [ref, largura] = useLargura<HTMLDivElement>()
  const alvo = useAlvo()
  const w = Math.max(260, largura)
  const esq = 70
  const slot = (w - esq) / maos.length
  const larg = Math.min(24, slot * 0.55)
  const altura = 96
  const topo = 18
  const base = topo + altura
  const maxN = Math.max(1, ...maos.map((m) => m.n))
  return (
    <div ref={ref} className="lab-grafico" role="img" aria-label="Terrenos na mão inicial mantida e vitórias por número de terrenos.">
      {largura > 0 ? (
        <svg width={w} height={base + 50} aria-hidden="true">
          <line className="g-base" x1={esq} x2={w} y1={base} y2={base} />
          <text className="g-eixo" x={0} y={base - 4}>mãos</text>
          <text className="g-eixo g-eixo--forte" x={0} y={base + 18}>terrenos</text>
          <text className="g-eixo" x={0} y={base + 42}>venceu</text>
          {maos.map((m) => {
            const cx = esq + slot * m.terrenos + slot / 2
            const hh = (m.n / maxN) * altura
            const esqB = cx - larg / 2
            const dirB = cx + larg / 2
            const raio = Math.min(4, hh)
            const forte = `${m.n} ${plural(m.n, 'mão', 'mãos')} com ${m.terrenos} ${plural(m.terrenos, 'terreno', 'terrenos')}`
            const resto = m.n > 0 ? `${m.vitorias} ${plural(m.vitorias, 'vitória', 'vitórias')} (${pct(m.vitorias / m.n)})` : 'nenhuma mão assim'
            return (
              <g key={m.terrenos}>
                {m.n > 0 ? (
                  <>
                    <path
                      className="g-coluna"
                      d={`M${esqB},${base} V${base - hh + raio} Q${esqB},${base - hh} ${esqB + raio},${base - hh} H${dirB - raio} Q${dirB},${base - hh} ${dirB},${base - hh + raio} V${base} Z`}
                    />
                    <text className="g-valor" x={cx} y={base - hh - 6} textAnchor="middle">{m.n}</text>
                  </>
                ) : null}
                <rect className="g-alvo" x={cx - slot / 2} y={topo - 10} width={slot} height={altura + 54} {...alvo(forte, resto)} />
                <text className="g-eixo g-eixo--forte" x={cx} y={base + 18} textAnchor="middle">{m.terrenos}</text>
                <text className="g-eixo" x={cx} y={base + 42} textAnchor="middle">{m.n > 0 ? `${m.vitorias}/${m.n}` : '—'}</text>
              </g>
            )
          })}
        </svg>
      ) : null}
    </div>
  )
}

// ---------------------------------------------------------------------------
// Terrenos no campo, turno a turno
// ---------------------------------------------------------------------------

export function CurvaDeMana({
  curva,
  comandanteTurno,
  comandanteNome,
}: {
  curva: readonly PontoDaCurva[]
  comandanteTurno: number | null
  comandanteNome: string
}): ReactElement {
  const [ref, largura] = useLargura<HTMLDivElement>()
  const caixa = useRef<HTMLDivElement | null>(null)
  const { mostrar, esconder } = useDica()
  const [mira, setMira] = useState<number | null>(null)
  const w = Math.max(260, largura)
  const h = 190
  const esq = 28
  const dir = 12
  const topo = 22
  const base = h - 26
  const tMax = curva.length > 0 ? curva[curva.length - 1].turno : 1
  const yMax = Math.max(4, Math.ceil(Math.max(0, ...curva.map((p) => p.q3)) + 1))
  const X = (t: number): number => esq + ((t - 1) / Math.max(1, tMax - 1)) * (w - esq - dir)
  const Y = (v: number): number => base - (v / yMax) * (base - topo)

  const mirar = (i: number | null): void => {
    setMira(i)
    const el = caixa.current
    if (i === null || el === null) {
      esconder()
      return
    }
    const p = curva[i]
    const r = el.getBoundingClientRect()
    mostrar(
      `${dec1(p.media)} terrenos no turno ${p.turno}`,
      `Metade das partidas entre ${dec1(p.q1)} e ${dec1(p.q3)}. ${p.n} partidas chegaram a esse turno.`,
      r.left + X(p.turno),
      r.top + Y(p.media),
    )
  }

  if (curva.length < 2) {
    return <p className="lab-nota">Poucas partidas para desenhar a curva ainda.</p>
  }

  const grade: number[] = []
  for (let v = 0; v <= yMax; v += yMax > 8 ? 4 : 2) grade.push(v)
  const faixa = `M${curva.map((p) => `${X(p.turno)},${Y(p.q3)}`).join(' L')} L${curva
    .slice()
    .reverse()
    .map((p) => `${X(p.turno)},${Y(p.q1)}`)
    .join(' L')} Z`
  const linha = `M${curva.map((p) => `${X(p.turno)},${Y(p.media)}`).join(' L')}`
  const refFim = Math.min(tMax, yMax)
  const pontoMira = mira === null ? null : curva[mira]

  const aoMover = (e: PointerEvent<SVGRectElement>): void => {
    const el = caixa.current
    if (el === null) return
    const x = e.clientX - el.getBoundingClientRect().left
    let melhor = 0
    curva.forEach((p, i) => {
      if (Math.abs(X(p.turno) - x) < Math.abs(X(curva[melhor].turno) - x)) melhor = i
    })
    if (melhor !== mira) mirar(melhor)
  }

  const aoTeclar = (e: KeyboardEvent<HTMLDivElement>): void => {
    const ultimo = curva.length - 1
    let i = mira
    if (e.key === 'ArrowRight') i = i === null ? 0 : Math.min(ultimo, i + 1)
    else if (e.key === 'ArrowLeft') i = i === null ? ultimo : Math.max(0, i - 1)
    else if (e.key === 'Home') i = 0
    else if (e.key === 'End') i = ultimo
    else if (e.key === 'Escape' && mira !== null) i = null // sem dica aberta, o Esc é da tela (volta ao menu)
    else return
    e.preventDefault()
    mirar(i)
  }

  return (
    <div
      ref={(el) => {
        caixa.current = el
        ref(el)
      }}
      className="lab-grafico"
      tabIndex={0}
      role="img"
      aria-label="Terrenos no campo por turno seu: média e faixa onde ficaram metade das partidas. Setas mudam o turno lido."
      onKeyDown={aoTeclar}
      onBlur={() => mirar(null)}
    >
      {largura > 0 ? (
        <svg width={w} height={h} aria-hidden="true">
          {grade.map((v) => (
            <g key={v}>
              <line className="g-grade" x1={esq} x2={w - dir} y1={Y(v)} y2={Y(v)} />
              <text className="g-eixo" x={esq - 8} y={Y(v) + 4} textAnchor="end">{v}</text>
            </g>
          ))}
          <line className="g-ref" x1={X(1)} y1={Y(1)} x2={X(refFim)} y2={Y(refFim)} />
          <text className="g-eixo" x={X(refFim) - 4} y={Y(refFim) - 6} textAnchor="end">1 por turno</text>
          <path className="g-faixa" d={faixa} />
          {comandanteTurno !== null && comandanteTurno <= tMax ? (
            <>
              <line className="g-ref" x1={X(comandanteTurno)} x2={X(comandanteTurno)} y1={topo - 8} y2={base} />
              <text className="g-eixo" x={X(comandanteTurno) + 5} y={topo - 2}>{comandanteNome} entra</text>
            </>
          ) : null}
          <path className="g-linha" d={linha} />
          {curva.map((p) => (
            <circle key={p.turno} className="g-ponto" cx={X(p.turno)} cy={Y(p.media)} r={3.5} />
          ))}
          {pontoMira !== null ? (
            <>
              <line className="g-mira" x1={X(pontoMira.turno)} x2={X(pontoMira.turno)} y1={topo} y2={base} />
              <circle className="g-ponto g-ponto--mira" cx={X(pontoMira.turno)} cy={Y(pontoMira.media)} r={5} />
            </>
          ) : null}
          <rect
            x={esq}
            y={topo - 10}
            width={w - esq - dir}
            height={base - topo + 10}
            fill="transparent"
            onPointerMove={aoMover}
            onPointerLeave={() => mirar(null)}
          />
          {curva.map((p) => (
            <text key={p.turno} className="g-eixo" x={X(p.turno)} y={h - 6} textAnchor="middle">{p.turno}</text>
          ))}
        </svg>
      ) : null}
    </div>
  )
}

// ---------------------------------------------------------------------------
// Faixa de cada versão no histórico
// ---------------------------------------------------------------------------

/** O eixo do histórico vai até 80%: nenhum baralho vence quatro de cinco mesas. */
const HIST_MAX = 0.8

export function FaixaDoHistorico({ vitorias, jogos, atual }: { vitorias: number; jogos: number; atual: boolean }): ReactElement {
  const [ref, largura] = useLargura<HTMLSpanElement>()
  const alvo = useAlvo()
  const w = Math.max(160, largura)
  const h = 22
  const X = (v: number): number => 4 + (Math.min(v, HIST_MAX) / HIST_MAX) * (w - 8)
  const [lo, hi] = wilson(vitorias, jogos)
  const p = jogos > 0 ? vitorias / jogos : 0
  return (
    <span ref={ref} className="lab-historico__faixa" role="cell" aria-label={`Faixa de ${pct(lo)} a ${pct(hi)}`}>
      {largura > 0 && jogos > 0 ? (
        <svg width={w} height={h} aria-hidden="true">
          <line className="g-acaso" x1={X(BASE_DA_MESA)} x2={X(BASE_DA_MESA)} y1={0} y2={h} style={{ strokeWidth: 1, opacity: 0.65 }} />
          <rect className={atual ? 'g-intervalo' : 'g-intervalo g-intervalo--contexto'} x={X(lo)} y={h / 2 - 4} width={Math.max(2, X(hi) - X(lo))} height={8} rx={4} />
          <circle className={atual ? 'g-ponto' : 'g-ponto g-ponto--contexto'} cx={X(p)} cy={h / 2} r={atual ? 6 : 5} />
          <rect className="g-alvo" x={0} y={0} width={w} height={h} {...alvo(`${pct(p)}, faixa de ${pct(lo)} a ${pct(hi)}`, `${vitorias} ${plural(vitorias, 'vitória', 'vitórias')} em ${jogos} partidas`)} />
        </svg>
      ) : null}
    </span>
  )
}

export function EixoDoHistorico(): ReactElement {
  const [ref, largura] = useLargura<HTMLSpanElement>()
  const w = Math.max(160, largura)
  const X = (v: number): number => 4 + (v / HIST_MAX) * (w - 8)
  return (
    <span ref={ref} role="columnheader" aria-label="Faixa da taxa de vitória">
      {largura > 0 ? (
        <svg width={w} height={14} aria-hidden="true">
          <text className="g-eixo" x={X(0)} y={11}>0%</text>
          <text className="g-eixo g-eixo--forte" x={X(BASE_DA_MESA)} y={11} textAnchor="middle">acaso, 25%</text>
          <text className="g-eixo" x={X(0.5)} y={11} textAnchor="middle">50%</text>
          <text className="g-eixo" x={X(HIST_MAX)} y={11} textAnchor="end">80%</text>
        </svg>
      ) : null}
    </span>
  )
}

// ---------------------------------------------------------------------------
// Ícones
// ---------------------------------------------------------------------------

export function IconeAlerta(): ReactElement {
  return (
    <svg viewBox="0 0 20 20" fill="none" aria-hidden="true" className="lab-alerta__icone">
      <path d="M10 3.2l7.2 12.6H2.8L10 3.2z" stroke="currentColor" strokeWidth="1.6" strokeLinejoin="round" />
      <path d="M10 8.2v3.6" stroke="currentColor" strokeWidth="1.7" strokeLinecap="round" />
      <circle cx="10" cy="14" r="1" fill="currentColor" />
    </svg>
  )
}

export function IconeCuidado(): ReactElement {
  return (
    <svg viewBox="0 0 16 16" fill="none" aria-hidden="true">
      <circle cx="8" cy="8" r="6.3" stroke="currentColor" strokeWidth="1.3" />
      <path d="M8 7.2v4" stroke="currentColor" strokeWidth="1.5" strokeLinecap="round" />
      <circle cx="8" cy="4.9" r="0.9" fill="currentColor" />
    </svg>
  )
}

export function IconeOrdem(): ReactElement {
  return (
    <svg viewBox="0 0 12 12" fill="none" aria-hidden="true">
      <path d="M3 4.5L6 7.5l3-3" stroke="currentColor" strokeWidth="1.5" strokeLinecap="round" strokeLinejoin="round" />
    </svg>
  )
}
