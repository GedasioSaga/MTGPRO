import type { ReactElement } from 'react'
import type { DesempenhoDeBaralho } from './resumo'
import { formatarAproveitamento, pluralizar, rotuloDeFormato } from './rotulos'

/**
 * Desempenho por baralho, que é a pergunta que um perfil existe para responder:
 * qual lista ganha.
 *
 * A barra mede aproveitamento sobre partidas DECIDIDAS, e a coluna diz o
 * denominador ao lado — barra sem denominador faz 1–0 parecer domínio.
 */

export interface TabelaDeBaralhosProps {
  baralhos: readonly DesempenhoDeBaralho[]
}

export function TabelaDeBaralhos({ baralhos }: TabelaDeBaralhosProps): ReactElement {
  return (
    <table className="perfil-tabela">
      <caption className="sr-only">Desempenho por baralho</caption>
      <thead>
        <tr>
          <th scope="col">Baralho</th>
          <th scope="col">Formatos</th>
          <th scope="col" className="perfil-tabela__num">
            Jogos
          </th>
          <th scope="col" className="perfil-tabela__num">
            V–D
          </th>
          <th scope="col">Aproveitamento</th>
        </tr>
      </thead>
      <tbody>
        {baralhos.map((baralho) => (
          <tr key={baralho.deck}>
            <th scope="row" className="perfil-tabela__nome">
              {baralho.nome}
            </th>
            <td className="perfil-tabela__meta">
              {baralho.formatos.map(rotuloDeFormato).join(', ')}
            </td>
            <td className="perfil-tabela__num">{baralho.jogos}</td>
            <td className="perfil-tabela__num">
              {baralho.vitorias}–{baralho.derrotas}
            </td>
            <td>
              <Aproveitamento baralho={baralho} />
            </td>
          </tr>
        ))}
      </tbody>
    </table>
  )
}

function Aproveitamento({ baralho }: { baralho: DesempenhoDeBaralho }) {
  const fracao = baralho.aproveitamento
  const texto = formatarAproveitamento(fracao)
  const detalhe =
    fracao === null
      ? 'sem partida decidida'
      : `${baralho.vitorias} de ${pluralizar(baralho.decididos, 'decidida', 'decididas')}`

  return (
    <span className="perfil-barra" title={detalhe}>
      <span className="perfil-barra__trilho" aria-hidden="true">
        <span
          className="perfil-barra__preenchimento"
          style={{ width: `${Math.round((fracao ?? 0) * 100)}%` }}
        />
      </span>
      <span className="perfil-barra__valor">{texto}</span>
      <span className="sr-only">{detalhe}</span>
    </span>
  )
}
