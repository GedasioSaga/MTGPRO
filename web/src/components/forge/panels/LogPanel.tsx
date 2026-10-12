/**
 * O log da partida (`GameLogPanel.java:149-232`).
 *
 * Lê o histórico de `historicoDoLog.ts` — a partida INTEIRA, não só as 30
 * linhas que o motor manda por visão — e desenha:
 *
 * - um marco por turno ("Turno 12 · Goblin Onslaught") que gruda no topo
 *   enquanto se lê aquele turno, para nunca perder de vista de quem é a vez;
 * - em cada linha, a sigla do passo (a mesma da trilha de fases) só quando o
 *   passo muda, o texto sem o prefixo "T12 Main 1:" que o motor repete em toda
 *   linha, e a miniatura (art crop) de cada carta citada
 *   (`GameLogPanel.java:203-205`). Passar o mouse na miniatura põe a carta em
 *   foco, o mesmo mecanismo do resto da mesa (`focusStore.ts`).
 *
 * Como a carta chega na linha está em `linhasDoLog.ts`.
 *
 * Desempenho: a linha é memorizada pelo objeto da entrada, que nunca muda
 * depois de criado; chega uma linha nova e só ela monta, e só o bloco do turno
 * corrente re-renderiza. `content-visibility` nas linhas foi tentado e saiu:
 * a altura estimada das linhas fora da tela fazia "rolar até o fim" errar o
 * fim, e o log parava de acompanhar as linhas novas.
 */

import type { ReactElement } from 'react'
import { memo, useCallback, useLayoutEffect, useRef, useState } from 'react'
import { clsx } from 'clsx'
import { useCardArtUrl } from '../../card/artLookup'
import { TextoComSimbolos } from '../../card/TextoComSimbolos'
import type { CardView } from '../../../types/protocol'
import type { PanelProps } from '../types'
import { useHistoricoDoLog } from './historicoDoLog'
import { siglaDoPasso } from './linhasDoLog'
import type { EntradaDoLog } from './linhasDoLog'
import './panels.css'

/** Miniaturas por linha; o resto vira "+N". Três cartas distintas numa linha só é raro. */
const MINIATURAS_POR_LINHA = 2
/** Distância do fim, em px, que ainda conta como "lendo o fim" — o log segue as linhas novas. */
const FOLGA_DO_FIM = 24

interface Turno {
  chave: string
  marco: EntradaDoLog | null
  linhas: EntradaDoLog[]
}

function agruparPorTurno(entradas: readonly EntradaDoLog[]): Turno[] {
  const turnos: Turno[] = []
  for (const entrada of entradas) {
    if (entrada.lida.tipo === 'turno') {
      turnos.push({ chave: `t${entrada.seq}`, marco: entrada, linhas: [] })
      continue
    }
    if (turnos.length === 0) turnos.push({ chave: 'inicio', marco: null, linhas: [] })
    turnos[turnos.length - 1].linhas.push(entrada)
  }
  return turnos
}

export function LogPanel({ match, onFocus }: PanelProps): ReactElement {
  const entradas = useHistoricoDoLog((s) => s.entradas)
  const listaRef = useRef<HTMLDivElement>(null)
  const noFim = useRef(true)
  const ultimaSeq = useRef<number | null>(null)
  const [novasAbaixo, setNovasAbaixo] = useState(0)
  // Linha que já existia quando o painel montou não anima: trocar de aba e
  // voltar não pode fazer o log inteiro "chegar" de novo.
  const [seqNaMontagem] = useState(() => entradas[entradas.length - 1]?.seq ?? -1)

  // O estado ATUAL da carta na hora do hover (virada, com marcadores), e o
  // retrato guardado na linha quando ela já saiu da mesa. Por ref, para que a
  // função tenha identidade estável e não invalide a memória das linhas.
  const porIdRef = useRef(match.byId)
  porIdRef.current = match.byId
  const focar = useCallback(
    (carta: CardView | null) => onFocus(carta === null ? null : (porIdRef.current[carta.id] ?? carta)),
    [onFocus],
  )

  useLayoutEffect(() => {
    const lista = listaRef.current
    const ultima = entradas[entradas.length - 1]?.seq ?? null
    const anterior = ultimaSeq.current
    ultimaSeq.current = ultima
    if (lista === null || ultima === null) return
    if (noFim.current) {
      // Sem rolagem suave: linha nova chega dezenas de vezes por minuto, e a
      // própria linha já entra com movimento. Rolar animado a cada uma era
      // o log inteiro deslizando sem parar.
      lista.scrollTop = lista.scrollHeight
    } else if (anterior !== null && ultima > anterior) {
      setNovasAbaixo((n) => n + (ultima - anterior))
    }
  }, [entradas])

  const aoRolar = useCallback(() => {
    const lista = listaRef.current
    if (lista === null) return
    noFim.current = lista.scrollHeight - lista.scrollTop - lista.clientHeight <= FOLGA_DO_FIM
    if (noFim.current) setNovasAbaixo(0)
  }, [])

  const irAoFim = useCallback(() => {
    const lista = listaRef.current
    if (lista === null) return
    noFim.current = true
    setNovasAbaixo(0)
    lista.scrollTo({ top: lista.scrollHeight, behavior: 'smooth' })
  }, [])

  if (entradas.length === 0) {
    return (
      <div className="forgePanel forgeLog">
        <p className="forgePanel__empty">O registro da partida aparece aqui.</p>
      </div>
    )
  }

  return (
    <div className="forgePanel forgeLog">
      <div
        className="forgeLog__list"
        ref={listaRef}
        onScroll={aoRolar}
        // Focável para PageUp/PageDown/Home/End rolarem pelo teclado.
        tabIndex={0}
        role="log"
        aria-live="off"
        aria-label="Registro da partida"
      >
        {agruparPorTurno(entradas).map((turno) => (
          <BlocoDoTurno key={turno.chave} turno={turno} seqNaMontagem={seqNaMontagem} focar={focar} />
        ))}
      </div>
      {novasAbaixo > 0 ? (
        <button type="button" className="forgeLog__novas" onClick={irAoFim}>
          <span aria-hidden="true">↓</span> {novasAbaixo} {novasAbaixo === 1 ? 'linha nova' : 'linhas novas'}
        </button>
      ) : null}
    </div>
  )
}

const BlocoDoTurno = memo(
  function BlocoDoTurno({
    turno,
    seqNaMontagem,
    focar,
  }: {
    turno: Turno
    seqNaMontagem: number
    focar: (carta: CardView | null) => void
  }): ReactElement {
    const marco = turno.marco
    return (
      <section className="forgeLog__turnoBloco">
        {marco !== null && marco.lida.tipo === 'turno' ? (
          <div className="forgeLog__marco">
            <span className="forgeLog__marcoNumero">Turno {marco.lida.turno}</span>
            {marco.lida.jogador !== null ? (
              <span className="forgeLog__marcoJogador">{marco.lida.jogador}</span>
            ) : null}
          </div>
        ) : null}
        {turno.linhas.map((entrada) => (
          <LinhaDoLog key={entrada.seq} entrada={entrada} nova={entrada.seq > seqNaMontagem} focar={focar} />
        ))}
      </section>
    )
  },
  // O agrupamento refaz os arrays a cada render; o bloco só muda quando
  // ganha linha (a última entrada é outra) ou quando o marco muda.
  (antes, depois) =>
    antes.turno.marco === depois.turno.marco &&
    antes.turno.linhas.length === depois.turno.linhas.length &&
    antes.turno.linhas[antes.turno.linhas.length - 1] === depois.turno.linhas[depois.turno.linhas.length - 1] &&
    antes.seqNaMontagem === depois.seqNaMontagem &&
    antes.focar === depois.focar,
)

const LinhaDoLog = memo(function LinhaDoLog({
  entrada,
  nova,
  focar,
}: {
  entrada: EntradaDoLog
  nova: boolean
  focar: (carta: CardView | null) => void
}): ReactElement | null {
  const lida = entrada.lida
  if (lida.tipo !== 'acao') return null
  const visiveis = entrada.cartas.slice(0, MINIATURAS_POR_LINHA)
  const resto = entrada.cartas.length - visiveis.length

  return (
    <div
      className={clsx(
        'forgeLog__row',
        entrada.seq % 2 === 0 && 'forgeLog__row--par',
        nova && 'forgeLog__row--nova',
      )}
    >
      {lida.passo !== null ? (
        <span className="forgeLog__passo" title={lida.passo}>
          {entrada.mostraPasso ? siglaDoPasso(lida.passo) : null}
        </span>
      ) : null}
      <span className="forgeLog__text">
        {/* Sem itálico: no log, "(123)" é o id do objeto, não lembrete. */}
        <TextoComSimbolos texto={lida.texto} lembretes={false} />
      </span>
      {visiveis.length > 0 ? (
        <span className="forgeLog__minis">
          {visiveis.map((carta) => (
            <Miniatura key={carta.id} carta={carta} focar={focar} />
          ))}
          {resto > 0 ? <span className="forgeLog__maisCartas">+{resto}</span> : null}
        </span>
      ) : null}
    </div>
  )
})

/**
 * Art crop da carta, numa caixa de tamanho FIXO: a imagem que chega depois
 * não empurra o texto que se está lendo. Decorativa para leitor de tela — o
 * nome da carta já está no texto da linha.
 */
function Miniatura({ carta, focar }: { carta: CardView; focar: (carta: CardView | null) => void }): ReactElement {
  const url = useCardArtUrl(carta)
  return (
    <span
      className="forgeLog__mini"
      aria-hidden="true"
      onMouseEnter={() => focar(carta)}
      onMouseLeave={() => focar(null)}
    >
      {url !== null ? <img src={url} alt="" loading="lazy" decoding="async" draggable={false} /> : null}
    </span>
  )
}
