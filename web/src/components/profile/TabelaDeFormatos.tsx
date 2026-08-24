import type { ReactElement } from 'react'
import type { DesempenhoDeFormato } from './resumo'
import { formatarDuracao, formatarMedia, pluralizar, rotuloDeFormato } from './rotulos'

/**
 * O mesmo histórico visto por formato. Aqui não cabe "vitórias do formato" —
 * todo jogo decidido dá uma vitória a alguém —, então a coluna que informa é
 * QUEM vence ali: o formato caracteriza a mesa, e a mesa escolhe o baralho.
 */

export interface TabelaDeFormatosProps {
  formatos: readonly DesempenhoDeFormato[]
}

export function TabelaDeFormatos({ formatos }: TabelaDeFormatosProps): ReactElement {
  return (
    <table className="perfil-tabela">
      <caption className="sr-only">Partidas por formato</caption>
      <thead>
        <tr>
          <th scope="col">Formato</th>
          <th scope="col" className="perfil-tabela__num">
            Jogos
          </th>
          <th scope="col" className="perfil-tabela__num">
            Turnos
          </th>
          <th scope="col" className="perfil-tabela__num">
            Duração
          </th>
          <th scope="col">Quem vence</th>
        </tr>
      </thead>
      <tbody>
        {formatos.map((formato) => (
          <tr key={formato.formato}>
            <th scope="row" className="perfil-tabela__nome">
              {rotuloDeFormato(formato.formato)}
            </th>
            <td className="perfil-tabela__num">{formato.jogos}</td>
            <td className="perfil-tabela__num">{formatarMedia(formato.turnosMedios)}</td>
            <td className="perfil-tabela__num">
              {formatarDuracao(formato.duracaoMediaMs)}
            </td>
            <td className="perfil-tabela__meta">
              {formato.campeao === null
                ? 'nenhuma decidida'
                : `${formato.campeao} · ${pluralizar(formato.vitoriasDoCampeao, 'vitória', 'vitórias')}`}
            </td>
          </tr>
        ))}
      </tbody>
    </table>
  )
}
