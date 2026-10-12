import type { ReactElement } from 'react'
import { Pilula, PainelVidro, estiloCascata } from '../../design/moderno'
import type { PartidaRegistrada } from './historico'
import { assentoDoJogador } from './resumo'
import { SementeCopiavel } from './SementeCopiavel'
import {
  formatarDuracao,
  formatarQuando,
  rotuloDeBot,
  rotuloDeFormato,
  seloDaPartida,
} from './rotulos'

/**
 * As últimas partidas, da mais recente para a mais antiga — a aba de histórico
 * do MTGO lida por cima: como acabou para você, quando, em que formato, quem
 * sentou, quem levou.
 *
 * A entrada é a cascata da base (`mod-entrada`): a lista chega inteira de uma
 * vez e, sem escada, o bloco aparece como um piscar. Depois do 12º item as
 * linhas entram juntas, e com movimento reduzido viram um fade curto.
 */

export interface ListaDePartidasProps {
  partidas: readonly PartidaRegistrada[]
  /** Índice de cascata da primeira linha. */
  cascataInicial: number
}

export function ListaDePartidas({ partidas, cascataInicial }: ListaDePartidasProps): ReactElement {
  return (
    <ol className="perfil-lista">
      {partidas.map((partida, indice) => {
        const selo = seloDaPartida(partida)
        const meu = assentoDoJogador(partida)
        return (
          <PainelVidro
            key={partida.id}
            elemento="li"
            item
            className="perfil-partida mod-entrada"
            style={estiloCascata(cascataInicial + indice)}
          >
            <Pilula tom={selo.tom} className="perfil-partida__selo">
              {selo.texto}
            </Pilula>

            <p className="perfil-partida__quando mod-apoio">
              <time dateTime={new Date(partida.terminadaEm).toISOString()}>
                {formatarQuando(partida.terminadaEm)}
              </time>{' '}
              · {rotuloDeFormato(partida.formato)}
            </p>

            <ul className="perfil-assentos" aria-label="Assentos">
              {partida.assentos.map((assento, cadeira) => {
                const venceu = partida.vencedor === cadeira
                const voce = meu === cadeira
                return (
                  <li
                    key={`${assento.deck}-${cadeira}`}
                    className="perfil-assento"
                    data-vencedor={venceu}
                    title={voce ? `${assento.nome} — você` : `${assento.nome} — bot ${rotuloDeBot(assento.bot)}`}
                  >
                    {assento.nome}
                    {/* O espaço some no layout flexível, mas separa as palavras
                        para o leitor de tela. */}
                    {voce ? (
                      <>
                        {' '}
                        <span className="perfil-assento__voce">você</span>
                      </>
                    ) : null}
                    <span className="sr-only">
                      {voce ? '' : `, bot ${rotuloDeBot(assento.bot)}`}
                      {venceu ? ', venceu' : ''}
                    </span>
                  </li>
                )
              })}
            </ul>

            <p className="perfil-partida__numeros">
              <span>
                <span className="mod-numero">{partida.turnos}</span> turnos
              </span>
              <span title="Tempo transmitido: muda com a velocidade escolhida na mesa">
                <span className="mod-numero">{formatarDuracao(partida.duracaoMs)}</span>
                <span className="perfil-partida__ritmo">a {partida.velocidade}×</span>
              </span>
              <SementeCopiavel semente={partida.semente} receita={receitaDe(partida)} />
            </p>
          </PainelVidro>
        )
      })}
    </ol>
  )
}

/** A mesa em uma linha só: é isso que reproduz a partida junto com a semente. */
function receitaDe(partida: PartidaRegistrada): string {
  const mesa = partida.assentos.map((a) => `${a.nome} (${rotuloDeBot(a.bot)})`).join(' vs ')
  return `${rotuloDeFormato(partida.formato)} · ${mesa} · ${partida.velocidade}×`
}
