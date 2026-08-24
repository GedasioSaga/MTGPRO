import { motion, useReducedMotion } from 'motion/react'
import type { ReactElement } from 'react'
import { easingArray, duration } from '../../design/tokens'
import type { PartidaRegistrada } from './historico'
import { SementeCopiavel } from './SementeCopiavel'
import { formatarQuando, formatarDuracao, rotuloDeBot, rotuloDeFormato } from './rotulos'

/**
 * As últimas partidas, da mais recente para a mais antiga — a aba de histórico
 * do MTGO lida por cima: quando, em que formato, quem sentou, quem levou.
 *
 * A entrada é escalonada porque a lista chega inteira de uma vez; sem escada o
 * bloco aparece como um piscar. O passo é curto e some com movimento reduzido.
 */

/** Teto do escalonamento: acima disto a última linha entraria tarde demais. */
const PASSO_MS = 24
const ESCADA_MAXIMA_MS = 240

/**
 * A mesma curva de `tokens`, copiada para uma tupla mutável — o token é
 * `as const` e o `ease` do motion pede `[number, number, number, number]`.
 */
const CURVA: [number, number, number, number] = [...easingArray.out]

export interface ListaDePartidasProps {
  partidas: readonly PartidaRegistrada[]
}

export function ListaDePartidas({ partidas }: ListaDePartidasProps): ReactElement {
  const reduced = useReducedMotion() === true

  return (
    <ol className="perfil-lista">
      {partidas.map((partida, indice) => (
        <motion.li
          key={partida.id}
          className="perfil-partida"
          initial={reduced ? { opacity: 0 } : { opacity: 0, y: 8 }}
          animate={{ opacity: 1, y: 0 }}
          transition={{
            duration: duration.base / 1000,
            ease: CURVA,
            delay: reduced ? 0 : Math.min(indice * PASSO_MS, ESCADA_MAXIMA_MS) / 1000,
          }}
        >
          <div className="perfil-partida__quando">
            <span className="perfil-partida__data">{formatarQuando(partida.terminadaEm)}</span>
            <span className="caps text-hud text-ink-muted">
              {rotuloDeFormato(partida.formato)}
            </span>
          </div>

          <ul className="perfil-partida__assentos">
            {partida.assentos.map((assento, cadeira) => (
              <li
                key={`${assento.deck}-${cadeira}`}
                className="perfil-assento"
                data-vencedor={partida.vencedor === cadeira}
              >
                <span className="perfil-assento__nome">{assento.nome}</span>
                <span className="perfil-assento__bot">{rotuloDeBot(assento.bot)}</span>
              </li>
            ))}
          </ul>

          <div className="perfil-partida__numeros">
            <Numero rotulo="turnos" valor={String(partida.turnos)} />
            <Numero rotulo={`duração ${partida.velocidade}×`} valor={formatarDuracao(partida.duracaoMs)} />
            <span className="perfil-partida__desfecho" data-tipo={partida.encerramento}>
              {textoDeDesfecho(partida)}
            </span>
            <SementeCopiavel semente={partida.semente} receita={receitaDe(partida)} />
          </div>
        </motion.li>
      ))}
    </ol>
  )
}

function Numero({ rotulo, valor }: { rotulo: string; valor: string }) {
  return (
    <span className="perfil-numero">
      <span className="perfil-numero__valor">{valor}</span>
      <span className="perfil-numero__rotulo">{rotulo}</span>
    </span>
  )
}

function textoDeDesfecho(partida: PartidaRegistrada): string {
  if (partida.encerramento === 'empate') return 'empate'
  if (partida.encerramento === 'inconcluso') return 'sem decisão'
  const vencedor = partida.vencedor === null ? null : partida.assentos[partida.vencedor]
  return vencedor === undefined || vencedor === null ? 'sem decisão' : `venceu ${vencedor.nome}`
}

/** A mesa em uma linha só: é isso que reproduz a partida junto com a semente. */
function receitaDe(partida: PartidaRegistrada): string {
  const mesa = partida.assentos.map((a) => `${a.nome} (${rotuloDeBot(a.bot)})`).join(' vs ')
  return `${rotuloDeFormato(partida.formato)} · ${mesa} · ${partida.velocidade}×`
}
