import type { ReactElement } from 'react'
import { Panel } from '../ui/Panel'
import type { ResumoDoPerfil } from './resumo'
import { formatarAproveitamento, formatarDuracao, formatarMedia, pluralizar } from './rotulos'

/**
 * A linha de números do topo. Quatro leituras, e cada uma carrega embaixo a
 * frase que a torna verificável.
 *
 * A nota da duração não é enfeite: o que o motor cronometra é a partida
 * TRANSMITIDA, e a transmissão é espaçada pela velocidade escolhida na mesa. Um
 * mesmo jogo dura o dobro a 1× do que a 2×, então a média só se compara entre
 * partidas rodadas no mesmo ritmo — e quem lê precisa saber disso.
 */

export interface PainelDeResumoProps {
  resumo: ResumoDoPerfil
}

export function PainelDeResumo({ resumo }: PainelDeResumoProps): ReactElement {
  const destaque = resumo.destaque

  return (
    <div className="perfil-tiles">
      <Ficha
        rotulo="Partidas"
        valor={String(resumo.total)}
        nota={notaDeDesfecho(resumo)}
      />
      <Ficha
        rotulo="Turnos médios"
        valor={formatarMedia(resumo.turnosMedios)}
        nota="por partida registrada"
      />
      <Ficha
        rotulo="Duração média"
        valor={formatarDuracao(resumo.duracaoMediaMs)}
        nota="tempo transmitido · muda com a velocidade"
      />
      <Ficha
        rotulo="Melhor baralho"
        valor={destaque === null ? '—' : formatarAproveitamento(destaque.aproveitamento)}
        nota={
          destaque === null
            ? 'nenhuma partida decidida ainda'
            : `${destaque.nome} · ${destaque.vitorias}V–${destaque.derrotas}D`
        }
      />
    </div>
  )
}

function notaDeDesfecho(resumo: ResumoDoPerfil): string {
  const partes = [pluralizar(resumo.decididos, 'decidida', 'decididas')]
  if (resumo.empates > 0) partes.push(pluralizar(resumo.empates, 'empate', 'empates'))
  if (resumo.inconclusivos > 0) partes.push(`${resumo.inconclusivos} sem decisão`)
  return partes.join(' · ')
}

interface FichaProps {
  rotulo: string
  valor: string
  nota: string
}

function Ficha({ rotulo, valor, nota }: FichaProps) {
  return (
    <Panel material="metal" className="perfil-tile">
      <span className="caps text-hud text-ink-muted">{rotulo}</span>
      <strong className="perfil-tile__valor numeral">{valor}</strong>
      <span className="perfil-tile__nota">{nota}</span>
    </Panel>
  )
}
