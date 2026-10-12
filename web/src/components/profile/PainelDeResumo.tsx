import type { ReactElement, ReactNode } from 'react'
import { PainelVidro, PontosDeMana, atrasoCascataMs, estiloCascata } from '../../design/moderno'
import { NumeroContado } from './NumeroContado'
import type { ResumoDoPerfil } from './resumo'
import { formatarAproveitamento, formatarDuracao, pluralizar } from './rotulos'

/**
 * A linha de números do topo. Quatro leituras, e cada uma carrega embaixo a
 * frase que a torna verificável.
 *
 * O aproveitamento é o do USUÁRIO (partidas em que ele sentou num assento):
 * somado sobre todos os assentos ele seria 1/N por construção. Sem partida sua
 * decidida, o cartão diz o que conta em vez de mostrar 0%.
 *
 * A duração média mora na nota dos turnos, com o aviso de sempre: o motor
 * cronometra a partida TRANSMITIDA, e a transmissão é espaçada pela
 * velocidade escolhida — a média só compara partidas do mesmo ritmo.
 */

/** Os cartões entram depois do cabeçalho (índice 0 da cascata). */
const CASCATA_INICIAL = 1

export interface PainelDeResumoProps {
  resumo: ResumoDoPerfil
  /** Identidade de cor por id de deck; vazio enquanto o servidor não responde. */
  cores: ReadonlyMap<string, readonly string[]>
}

export function PainelDeResumo({ resumo, cores }: PainelDeResumoProps): ReactElement {
  const destaque = resumo.destaque
  const jogador = resumo.jogador
  const coresDoDestaque = destaque === null ? undefined : cores.get(destaque.deck)

  return (
    <dl className="perfil-fichas">
      <Ficha
        indice={0}
        rotulo="Partidas"
        ponto={<Ponto cor="var(--mod-ciano-1)" />}
        valor={<NumeroContado valor={resumo.total} atrasoMs={atrasoCascataMs(CASCATA_INICIAL)} />}
        nota={notaDeDesfecho(resumo)}
      />
      <Ficha
        indice={1}
        rotulo="Aproveitamento"
        ponto={<Ponto cor="var(--mod-sucesso)" />}
        valor={
          jogador.aproveitamento === null ? (
            '—'
          ) : (
            <NumeroContado
              valor={Math.round(jogador.aproveitamento * 100)}
              sufixo="%"
              atrasoMs={atrasoCascataMs(CASCATA_INICIAL + 1)}
            />
          )
        }
        nota={notaDoJogador(resumo)}
      />
      <Ficha
        indice={2}
        rotulo="Turnos médios"
        ponto={<Ponto cor="var(--mod-vitoria)" />}
        valor={
          <NumeroContado
            valor={resumo.turnosMedios}
            casas={1}
            atrasoMs={atrasoCascataMs(CASCATA_INICIAL + 2)}
          />
        }
        nota={
          <span title="Tempo transmitido: muda com a velocidade escolhida na mesa">
            por partida · duração média {formatarDuracao(resumo.duracaoMediaMs)}
          </span>
        }
      />
      <Ficha
        indice={3}
        rotulo="Melhor baralho"
        ponto={
          coresDoDestaque === undefined ? (
            <Ponto cor="var(--mod-texto-apoio)" />
          ) : (
            <PontosDeMana cores={coresDoDestaque} tamanho={7} />
          )
        }
        valor={destaque === null ? '—' : destaque.nome}
        valorEhNome={destaque !== null}
        nota={
          destaque === null
            ? 'nenhuma partida decidida ainda'
            : `${formatarAproveitamento(destaque.aproveitamento)} · ${destaque.vitorias}V–${destaque.derrotas}D`
        }
      />
    </dl>
  )
}

function notaDeDesfecho(resumo: ResumoDoPerfil): string {
  const partes = [pluralizar(resumo.decididos, 'decidida', 'decididas')]
  if (resumo.empates > 0) partes.push(pluralizar(resumo.empates, 'empate', 'empates'))
  if (resumo.inconclusivos > 0) partes.push(`${resumo.inconclusivos} sem decisão`)
  return partes.join(' · ')
}

function notaDoJogador(resumo: ResumoDoPerfil): string {
  const { jogadas, vitorias, derrotas } = resumo.jogador
  if (jogadas === 0) return 'conta as partidas em que você jogou num assento'
  if (vitorias + derrotas === 0) return 'nenhuma partida sua decidida ainda'
  return `${vitorias}V–${derrotas}D nas partidas que você jogou`
}

function Ponto({ cor }: { cor: string }) {
  return <span className="perfil-ficha__ponto" style={{ backgroundColor: cor }} aria-hidden="true" />
}

interface FichaProps {
  indice: number
  rotulo: string
  ponto: ReactNode
  valor: ReactNode
  /** O valor é um nome de baralho, não um número: outra escala de texto. */
  valorEhNome?: boolean
  nota: ReactNode
}

function Ficha({ indice, rotulo, ponto, valor, valorEhNome = false, nota }: FichaProps) {
  return (
    <PainelVidro className="perfil-ficha mod-entrada" style={estiloCascata(CASCATA_INICIAL + indice)}>
      <dt className="perfil-ficha__rotulo">
        {ponto}
        {rotulo}
      </dt>
      <dd
        className={valorEhNome ? 'perfil-ficha__valor perfil-ficha__valor--nome' : 'perfil-ficha__valor mod-numero'}
        title={valorEhNome && typeof valor === 'string' ? valor : undefined}
      >
        {valor}
      </dd>
      <dd className="perfil-ficha__nota mod-apoio">{nota}</dd>
    </PainelVidro>
  )
}
