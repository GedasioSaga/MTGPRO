import { useMatchStore } from '../../state/matchStore'
import type { PlayerId } from '../../types/protocol'
import { chaveDoAssento } from './retratos'
import type { ChaveDeRetrato } from './retratos'

/**
 * A chave do retrato de um jogador da mesa.
 *
 * Quem é humano vem do pedido de partida (`setup.seats[i].human`), não de
 * `Seat.isLocal`: numa mesa só de bots o `isLocal` ainda marca o assento 0
 * (é o ponto de vista da transmissão), e o seu retrato apareceria num bot.
 * O `PlayerId` é o índice do assento no pedido (`routes.rs::build_table`).
 */
export function useChaveDoJogador(id: PlayerId): ChaveDeRetrato {
  const humano = useMatchStore((s) => s.setup?.seats[id]?.human === true)
  return chaveDoAssento(id, humano)
}
