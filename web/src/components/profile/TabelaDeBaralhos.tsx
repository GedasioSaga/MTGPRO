import type { ReactElement } from 'react'
import { PontosDeMana, estiloCascata } from '../../design/moderno'
import { larguraDaBarra, tomDoAproveitamento } from './perfilVisual'
import type { DesempenhoDeBaralho } from './resumo'
import { formatarAproveitamento, pluralizar, rotuloDeFormato } from './rotulos'

/**
 * Desempenho por baralho, que é a pergunta que um perfil existe para responder:
 * qual lista ganha.
 *
 * A barra mede aproveitamento sobre partidas DECIDIDAS, e a linha diz o
 * denominador ao lado — barra sem denominador faz 1–0 parecer domínio. Ciano a
 * partir de 50%, vermelho abaixo; sem jogo decidido, trilho vazio e "—".
 *
 * Continua sendo uma `<table>` (os cabeçalhos só saem da vista): é ela que dá
 * ao leitor de tela "Goblin Onslaught, Jogos 14, V–D 10–4".
 */

export interface TabelaDeBaralhosProps {
  baralhos: readonly DesempenhoDeBaralho[]
  cores: ReadonlyMap<string, readonly string[]>
  /** Índice de cascata da primeira linha. */
  cascataInicial: number
}

export function TabelaDeBaralhos({
  baralhos,
  cores,
  cascataInicial,
}: TabelaDeBaralhosProps): ReactElement {
  return (
    <table className="perfil-baralhos">
      <caption className="sr-only">Desempenho por baralho</caption>
      <thead>
        <tr>
          <th scope="col" className="sr-only">
            Baralho
          </th>
          <th scope="col" className="sr-only">
            Jogos
          </th>
          <th scope="col" className="sr-only">
            V–D
          </th>
          <th scope="col" className="sr-only">
            Barra de aproveitamento
          </th>
          <th scope="col" className="sr-only">
            Aproveitamento
          </th>
        </tr>
      </thead>
      <tbody>
        {baralhos.map((baralho, i) => {
          const coresDoDeck = cores.get(baralho.deck)
          return (
            <tr key={baralho.deck} className="mod-entrada" style={estiloCascata(cascataInicial + i)}>
              <th scope="row">
                <span className="perfil-baralho__nome">
                  <span className="perfil-baralho__pontos">
                    {coresDoDeck === undefined ? null : <PontosDeMana cores={coresDoDeck} />}
                  </span>
                  <span className="perfil-baralho__titulo">{baralho.nome}</span>
                  <span className="perfil-baralho__formatos mod-apoio">
                    {baralho.formatos.map(rotuloDeFormato).join(', ')}
                  </span>
                </span>
              </th>
              <td className="perfil-baralho__num perfil-baralho__jogos">
                {pluralizar(baralho.jogos, 'jogo', 'jogos')}
              </td>
              <td className="perfil-baralho__num">
                {baralho.vitorias}–{baralho.derrotas}
              </td>
              <td className="perfil-baralho__barra">
                <Barra baralho={baralho} />
              </td>
              <td className="perfil-baralho__num perfil-baralho__pct">
                {formatarAproveitamento(baralho.aproveitamento)}
              </td>
            </tr>
          )
        })}
      </tbody>
    </table>
  )
}

function Barra({ baralho }: { baralho: DesempenhoDeBaralho }) {
  const fracao = baralho.aproveitamento
  const detalhe =
    fracao === null
      ? 'sem partida decidida'
      : `${baralho.vitorias} de ${pluralizar(baralho.decididos, 'decidida', 'decididas')}`

  return (
    <span className="perfil-barra" data-tom={tomDoAproveitamento(fracao)} title={detalhe}>
      <span
        className="perfil-barra__cheio"
        style={{ width: `${larguraDaBarra(fracao)}%` }}
        aria-hidden="true"
      />
      <span className="sr-only">{detalhe}</span>
    </span>
  )
}
