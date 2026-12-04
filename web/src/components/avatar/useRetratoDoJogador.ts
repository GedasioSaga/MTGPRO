import { useMemo } from 'react'
import { useMatchStore } from '../../state/matchStore'
import { useRetrato, useRetratosStore } from '../../state/retratosStore'
import type { PlayerId } from '../../types/protocol'
import { useCardArtUrl } from '../card/artLookup'
import { comandantePedido, escolherRetrato, nomeDoComandante } from './retratos'
import type { ChaveDeRetrato, RetratoVisivel } from './retratos'

/**
 * O que o retrato de um jogador desenha: o retrato salvo; sem ele, a arte do
 * comandante (`art_crop`, a mesma da pílula da zona de comando); sem os dois,
 * `null` e as iniciais aparecem.
 *
 * Com retrato guardado a arte do comandante nem é pedida ao servidor.
 */
export function useRetratoDoJogador(chave: ChaveDeRetrato, comandante: string | null): RetratoVisivel | null {
  const temSalvo = useRetratosStore((s) => s.salvos[chave] !== undefined)
  const salvo = useRetrato(chave)
  const arteDoComandante = useCardArtUrl({ artKey: null, name: temSalvo ? null : comandante })
  return useMemo(
    () => escolherRetrato({ temSalvo, salvo, arteDoComandante }).retrato,
    [temSalvo, salvo, arteDoComandante],
  )
}

/**
 * O comandante de um assento da mesa: o que o pedido de partida declarou, ou,
 * no modo deck (o pedido não diz), o que a mesa já viu (`visto`).
 */
export function useComandanteDoAssento(id: PlayerId, visto: string | null): string | null {
  const pedido = useMatchStore((s) =>
    s.setup === null ? null : comandantePedido(s.setup.format, s.setup.seats[id]?.commander),
  )
  return nomeDoComandante(pedido, visto)
}
