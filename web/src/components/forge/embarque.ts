/**
 * O que a tela de embarque (`MatchBooting.tsx`) diz enquanto o primeiro
 * `init` não chega: título, degraus, o estado de cada um e, quando a espera é
 * longa, o porquê.
 *
 * Mora fora do componente para o `node --test` alcançar — o `.tsx` importa CSS
 * e a base visual, que só carregam dentro do Vite.
 */
import type { ConnectionState } from '../../state/matchStore'
import type { Engine } from '../../types/protocol'

export type EstadoDoDegrau = 'feito' | 'agora' | 'espera'

export interface DegrauDoEmbarque {
  id: string
  rotulo: string
  estado: EstadoDoDegrau
}

export interface EntradaDoEmbarque {
  connection: ConnectionState
  /** O motor pedido no `start`; `null` sem mesa pedida. */
  motor: Engine | null
  /** O replay de demonstração assumiu no lugar do servidor. */
  offline: boolean
}

export interface Embarque {
  titulo: string
  degraus: readonly DegrauDoEmbarque[]
  /** Por que a espera é longa, quando é; `null` quando não há o que explicar. */
  aviso: string | null
}

/** O texto de um motor: os degraus na ordem em que ele os cumpre. */
interface Roteiro {
  titulo: string
  degraus: readonly { id: string; rotulo: string }[]
  /** Quantos degraus já caíram quando o socket abre (`live`). */
  comCanalAberto: number
  aviso: string | null
}

const ROTEIRO_PADRAO: Roteiro = {
  titulo: 'Preparando o duelo',
  degraus: [
    { id: 'socket', rotulo: 'Abrindo canal com o motor' },
    { id: 'mesa', rotulo: 'Montando a mesa e embaralhando' },
    { id: 'mao', rotulo: 'Distribuindo as mãos de abertura' },
  ],
  // `live` = o socket abriu e o pedido foi enviado; o que falta é o motor
  // devolver o primeiro `init`, e isso cobre tanto a montagem quanto a mão de
  // abertura — por isso os dois últimos degraus compartilham a mesma
  // fronteira, e o terceiro só acende como "agora" quando o segundo já passou.
  comCanalAberto: 2,
  aviso: null,
}

/**
 * O Forge, com o canal aberto, ainda nem existe: o servidor sobe uma JVM nova
 * por mesa (`forge/mesa.rs::run_partida_com_config`), que leva ~14 s lendo o
 * acervo, e só então pede a partida (mais ~3 s). Nada chega até o `init`, que
 * vem junto com as mãos e a primeira pergunta — então o degrau do Forge fica
 * aceso até a mesa aparecer. Dizer "distribuindo as mãos" esse tempo todo era
 * a tela parecendo travada (achado CARREGANDO-FORGE, medido em 03/12/2026).
 */
const ROTEIRO_DO_FORGE: Roteiro = {
  titulo: 'Carregando o Forge…',
  degraus: [
    { id: 'socket', rotulo: 'Abrindo canal com o motor' },
    { id: 'forge', rotulo: 'Carregando o Forge e as cartas dele' },
    { id: 'mesa', rotulo: 'Montando a mesa e distribuindo as mãos' },
  ],
  comCanalAberto: 1,
  aviso: 'O Forge sobe do zero a cada mesa e carrega as mais de 30 mil cartas dele: leva uns 15 segundos.',
}

function degrausConcluidos(connection: ConnectionState, roteiro: Roteiro): number {
  switch (connection) {
    case 'idle':
    case 'connecting':
      return 0
    case 'live':
      return roteiro.comCanalAberto
    case 'done':
    case 'error':
    case 'lost':
      return roteiro.degraus.length
  }
}

function estadoDo(indice: number, concluidos: number): EstadoDoDegrau {
  if (indice < concluidos) return 'feito'
  if (indice === concluidos) return 'agora'
  return 'espera'
}

export function embarque({ connection, motor, offline }: EntradaDoEmbarque): Embarque {
  // Com a demo assumindo, quem responde não é o Forge: o texto dele mentiria.
  const roteiro = motor === 'forge' && !offline ? ROTEIRO_DO_FORGE : ROTEIRO_PADRAO
  const concluidos = degrausConcluidos(connection, roteiro)
  return {
    titulo: roteiro.titulo,
    degraus: roteiro.degraus.map((degrau, indice) => ({ ...degrau, estado: estadoDo(indice, concluidos) })),
    aviso: roteiro.aviso,
  }
}
