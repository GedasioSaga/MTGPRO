/**
 * O contrato HTTP do Laboratório, como o cliente o enxerga.
 *
 * O servidor (`crates/mtg-server`) roda as partidas pelo motor do Forge e
 * devolve, em cada partida pronta, o `summary` que a ponte monta no quadro
 * `done` (`tools/forge-ponte/.../modelo/Resumo.java`). Os nomes dos campos do
 * resumo ficam em inglês porque são os do fio; o resto do contrato é nosso e
 * fala português.
 *
 *   POST   /api/lab/rodadas        PedidoDeRodada  -> 202 { id }
 *   GET    /api/lab/rodadas/<id>   -> RodadaApi
 *   DELETE /api/lab/rodadas/<id>   -> cancela
 */
import type { SeatFrame } from '../../types/protocol.ts'

/** O assento do lobby (`assentoDoEditor`), sem `human`: no Laboratório só há bots. */
export type AssentoDoLab = Omit<SeatFrame, 'human'>

export interface MesaPedida {
  /** Os três oponentes, na ordem em que sentam nas cadeiras que sobram. */
  oponentes: AssentoDoLab[]
  /** A cadeira do baralho em teste, de 0 a 3. */
  posicao: number
  semente: number
}

export interface PedidoDeRodada {
  deck: AssentoDoLab
  mesas: MesaPedida[]
  paralelas: number
}

export type EstadoDaRodadaApi = 'rodando' | 'pronta' | 'cancelada' | 'erro'
export type EstadoDaPartidaApi = 'esperando' | 'rodando' | 'pronta' | 'falhou'

/** `lossReason` da ponte. `null` para quem não perdeu. */
export type MotivoDaDerrota = 'life' | 'poison' | 'commanderDamage' | 'emptyLibrary' | 'conceded' | 'other'

export const MOTIVOS_DA_DERROTA: readonly MotivoDaDerrota[] = [
  'life',
  'commanderDamage',
  'poison',
  'emptyLibrary',
  'conceded',
  'other',
]

/** Um assento do resumo. `seat` é o índice na mesa, na ordem do `start`. */
export interface AssentoDoResumo {
  seat: number
  name: string
  won: boolean
  lossReason: MotivoDaDerrota | null
  finalLife: number
  mulligans: number
  openingHand: string[]
  landsInOpeningHand: number
  /** Terrenos no campo no fim de cada turno PRÓPRIO do jogador. */
  landsByTurn: number[]
  /** Turnos GLOBAIS do Forge em que o comandante foi conjurado. */
  commanderCastTurns: number[]
  /** Compras depois da mão inicial (a mão e os mulligans não contam). */
  drawn: Record<string, number>
  cast: Record<string, number>
  landsPlayed: Record<string, number>
  damageDealt: number
  /**
   * A volta da mesa em que o jogador perdeu; `null` para quem não perdeu.
   * Ausente em resumo de ponte antiga: aí a volta sai de `landsByTurn`.
   */
  lossRound?: number | null
  /**
   * Cartas do baralho deste assento que a IA do Forge nunca joga (`AI:RemoveDeck:All`
   * no script: o AiController as tira da lista de jogadas). Ausente em resumo
   * de ponte antiga: aí não se sabe, e nada é marcado.
   */
  aiUnplayable?: string[]
  /**
   * Carta -> turno PRÓPRIO do jogador em que ela chegou à mão pela primeira
   * vez por compra; 0 é a mão inicial. Tutor não conta, como em `drawn`.
   * Ausente em resumo de ponte antiga: aí não se sabe quando cada carta chegou.
   */
  firstSeen?: Record<string, number>
}

export interface ResumoDaPartida {
  /** `null` em empate ou partida sem vencedor. */
  winnerSeat: number | null
  /** Turno global do Forge: numa mesa de quatro, cada volta soma quatro. */
  turns: number
  /** Quantas vezes o primeiro jogador começou um turno: o "turno" de cada um. */
  rounds: number
  seats: AssentoDoResumo[]
}

export interface PartidaDaRodadaApi {
  indice: number
  estado: EstadoDaPartidaApi
  oponentes: string[]
  posicao: number
  /** Turno global em que a partida está (rodando) ou parou (falhou). */
  turno: number | null
  duracaoMs: number | null
  erro: string | null
  /** A partida que esta refaz, quando a original falhou. */
  substitutaDe: number | null
  resumo: ResumoDaPartida | null
}

export interface RodadaApi {
  id: string
  estado: EstadoDaRodadaApi
  total: number
  partidas: PartidaDaRodadaApi[]
  /** Fora do contrato mínimo: o motivo quando a rodada inteira parou. */
  erro?: string | null
}
