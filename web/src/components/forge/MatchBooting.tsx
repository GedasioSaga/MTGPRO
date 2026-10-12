import type { ReactElement } from 'react'
import clsx from 'clsx'
import { Botao, FundoAurora, PainelVidro, estiloCascata } from '../../design/moderno'
import type { ConnectionState } from '../../state/matchStore'
import './matchBooting.css'

/**
 * O que ocupa a mesa entre "o jogador mandou começar" e "o primeiro `init`
 * chegou do motor".
 *
 * Antes de 27/08/2026 nada ocupava: `ForgeMatch` devolvia `null` enquanto
 * `match` fosse `null`, e `MatchSetup` só se desenha em `connection ===
 * 'idle'`. Entre uma coisa e outra sobrava um retângulo preto liso, sem
 * texto, sem indicador, sem nada — o defeito relatado como "quando eu inicio
 * um duelo fica essa tela preta sem um loading ou coisa assim".
 *
 * Deliberadamente NÃO é uma barra de progresso com porcentagem: não existe
 * porcentagem para inventar. O motor não relata progresso de preparo, e uma
 * barra que anda sozinha seria a interface mentindo sobre uma informação que
 * ela não tem. O que existe de verdade é o ESTADO DA CONEXÃO, e é isso que
 * esta tela mostra — cada degrau acende quando o estado o alcança.
 *
 * Na base moderna (11/10/2026): painel de vidro sobre a aurora, em
 * intensidade de tela de trabalho. A aurora é proibida NA MESA (repintaria
 * atrás de oito painéis durante a partida); aqui a mesa ainda não existe, e
 * a aurora é a ponte visual entre o lobby e a partida. Ela desmonta junto com
 * esta tela no instante em que o primeiro `init` chega.
 */

/** Intensidade da aurora no embarque: a de tela de trabalho, não a do menu. */
const INTENSIDADE_AURORA = 0.55

/** Os degraus, na ordem em que o motor os cumpre. */
const DEGRAUS = [
  { id: 'socket', rotulo: 'Abrindo canal com o motor' },
  { id: 'mesa', rotulo: 'Montando a mesa e embaralhando' },
  { id: 'mao', rotulo: 'Distribuindo as mãos de abertura' },
] as const

type Estado = 'feito' | 'agora' | 'espera'

/**
 * Quantos degraus já caíram, dado o estado da conexão.
 *
 * `connecting` = nem o socket abriu. `live` = o socket abriu e o pedido foi
 * enviado; o que falta é o motor devolver o primeiro `init`, e isso cobre
 * tanto a montagem quanto a mão de abertura — por isso os dois últimos
 * degraus compartilham a mesma fronteira, e o terceiro só acende como "agora"
 * quando o segundo já passou.
 */
function degrausConcluidos(connection: ConnectionState): number {
  switch (connection) {
    case 'idle':
    case 'connecting':
      return 0
    case 'live':
      return 2
    case 'done':
    case 'error':
    case 'lost':
      return DEGRAUS.length
  }
}

function estadoDo(indice: number, concluidos: number): Estado {
  if (indice < concluidos) return 'feito'
  if (indice === concluidos) return 'agora'
  return 'espera'
}

export interface MatchBootingProps {
  connection: ConnectionState
  /** Verdadeiro quando o replay de demonstração assumiu no lugar do servidor. */
  offline: boolean
  /** Mensagem do motor quando a conexão falhou de vez. */
  error: string | null
  /** Volta ao menu — a única saída quando o motor não sobe. */
  onVoltarAoMenu: () => void
}

export function MatchBooting({
  connection,
  offline,
  error,
  onVoltarAoMenu,
}: MatchBootingProps): ReactElement {
  const falhou = error !== null
  const concluidos = degrausConcluidos(connection)

  // Ordem da cascata de entrada: rótulo, título, depois cada linha do miolo.
  const ANTES_DO_MIOLO = 2

  return (
    <div className="matchBooting mod-tela" role="status" aria-live="polite">
      <FundoAurora intensidade={INTENSIDADE_AURORA} />
      <PainelVidro forte className="matchBooting__panel">
        <p className="matchBooting__eyebrow mod-rotulo mod-entrada" style={estiloCascata(0)}>
          Magic: the Gathering
        </p>
        <h2 className="matchBooting__title mod-entrada" style={estiloCascata(1)}>
          {falhou ? 'O motor não respondeu' : 'Preparando o duelo'}
        </h2>

        {falhou ? (
          <>
            <p className="matchBooting__error mod-entrada" style={estiloCascata(ANTES_DO_MIOLO)}>
              {error}
            </p>
            <p className="matchBooting__hint mod-entrada" style={estiloCascata(ANTES_DO_MIOLO + 1)}>
              O servidor escuta em <code>127.0.0.1:8787</code>. Suba com{' '}
              <code>cargo run --release -p mtg-server</code> e tente de novo.
            </p>
            <Botao
              variante="primario"
              className="matchBooting__back mod-entrada"
              style={estiloCascata(ANTES_DO_MIOLO + 2)}
              onClick={onVoltarAoMenu}
            >
              Voltar ao menu
            </Botao>
          </>
        ) : (
          <>
            <ol className="matchBooting__steps">
              {DEGRAUS.map((degrau, indice) => {
                const estado = estadoDo(indice, concluidos)
                return (
                  <li
                    key={degrau.id}
                    className={clsx('matchBooting__step', `matchBooting__step--${estado}`, 'mod-entrada')}
                    style={estiloCascata(ANTES_DO_MIOLO + indice)}
                  >
                    <span className="matchBooting__dot" aria-hidden="true" />
                    <span className="matchBooting__label">{degrau.rotulo}</span>
                  </li>
                )
              })}
            </ol>
            <div
              className="matchBooting__bar mod-entrada"
              style={estiloCascata(ANTES_DO_MIOLO + DEGRAUS.length)}
              aria-hidden="true"
            >
              <span className="matchBooting__barFill" />
            </div>
            {offline ? (
              <p className="matchBooting__hint">Servidor fora do ar — o replay de demonstração vai assumir.</p>
            ) : null}
          </>
        )}
      </PainelVidro>
    </div>
  )
}
