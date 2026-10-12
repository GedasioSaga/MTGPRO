import type { ReactElement } from 'react'
import { PainelVidro, estiloCascata } from '../../design/moderno'
import type { DesempenhoDeFormato } from './resumo'
import { formatarDuracao, formatarMedia, pluralizar, rotuloDeFormato } from './rotulos'

/**
 * O mesmo histórico visto por formato, um cartão por formato. Aqui não cabe
 * "vitórias do formato" — todo jogo decidido dá uma vitória a alguém —, então
 * a linha que informa é QUEM vence ali: o formato caracteriza a mesa, e a mesa
 * escolhe o baralho.
 */

export interface CartoesDeFormatoProps {
  formatos: readonly DesempenhoDeFormato[]
  /** Índice de cascata do primeiro cartão. */
  cascataInicial: number
}

export function CartoesDeFormato({ formatos, cascataInicial }: CartoesDeFormatoProps): ReactElement {
  return (
    <ul className="perfil-formatos">
      {formatos.map((formato, i) => (
        <PainelVidro
          key={formato.formato}
          elemento="li"
          item
          className="perfil-formato mod-entrada"
          style={estiloCascata(cascataInicial + i)}
        >
          <p className="perfil-formato__linha">
            <span className="perfil-formato__nome">{rotuloDeFormato(formato.formato)}</span>
            <span className="mod-apoio">
              {pluralizar(formato.jogos, 'jogo', 'jogos')} · {formatarMedia(formato.turnosMedios)}{' '}
              turnos · duração {formatarDuracao(formato.duracaoMediaMs)}
            </span>
          </p>
          <p className="perfil-formato__campeao">
            {formato.campeao === null ? (
              'nenhuma decidida'
            ) : (
              <>
                <strong>{formato.campeao}</strong> vence mais ·{' '}
                {pluralizar(formato.vitoriasDoCampeao, 'vitória', 'vitórias')}
              </>
            )}
          </p>
        </PainelVidro>
      ))}
    </ul>
  )
}
