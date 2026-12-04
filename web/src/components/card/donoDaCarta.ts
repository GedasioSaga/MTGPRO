/**
 * De quem é a carta: quem a controla e, quando não é a mesma pessoa, quem é o
 * dono.
 *
 * A ponte manda os dois (`CardView.owner` e `controller`), mas a mesa só lia o
 * controlador: uma criatura roubada com Treachery ou Agent of Treachery parecia
 * ser de quem roubou (achado E-DONO, 04/12/2026). E a diferença importa no
 * jogo — ao morrer ela vai para o cemitério do DONO, e é para ele que volta
 * quando o efeito de controle acaba.
 */
import type { CardView, PlayerId } from '../../types/protocol'

type Posse = Pick<CardView, 'owner' | 'controller'>

/** Um assento da mesa, só o que dá nome a ele. */
export interface AssentoComNome {
  id: PlayerId
  name: string
  isLocal: boolean
}

/** O dono, quando não é ele quem controla a carta. `null` no caso comum. */
export function donoAlheio(carta: Posse): PlayerId | null {
  return carta.owner === carta.controller ? null : carta.owner
}

/**
 * "De quem é" em duas partes, para quem desenha cada uma num chip: só quem
 * controla no caso comum; "Controlada por X" e "dono: Y" quando divergem.
 */
export function partesDoControle(
  carta: Posse,
  nomeDe: (id: PlayerId) => string,
): { controle: string; dono: string | null } {
  const dono = donoAlheio(carta)
  if (dono === null) return { controle: nomeDe(carta.controller), dono: null }
  return { controle: `Controlada por ${nomeDe(carta.controller)}`, dono: `dono: ${nomeDe(dono)}` }
}

/** A mesma informação numa linha só: "Controlada por X · dono: Y". */
export function textoDeControle(carta: Posse, nomeDe: (id: PlayerId) => string): string {
  const { controle, dono } = partesDoControle(carta, nomeDe)
  return dono === null ? controle : `${controle} · ${dono}`
}

/**
 * O nome que vai no selo de dono da carta no campo, ou `undefined` sem selo.
 * Sem `nomes` (quem desenha não é a mesa), carta nenhuma ganha selo. Um
 * assento que o mapa não conhece não apaga o selo: o que importa é avisar que
 * a carta é de outro, e o número ainda diz de quem.
 */
export function nomeDoSeloDeDono(carta: Posse, nomes: ReadonlyMap<PlayerId, string> | undefined): string | undefined {
  const dono = donoAlheio(carta)
  if (dono === null || nomes === undefined) return undefined
  return nomes.get(dono) ?? `Jogador ${dono + 1}`
}

/** O assento como o texto da mesa o chama: "você" para o local. */
export function nomeNaMesa(assentos: readonly AssentoComNome[], id: PlayerId): string {
  const assento = assentos.find((s) => s.id === id)
  if (assento === undefined) return `Jogador ${id + 1}`
  return assento.isLocal ? 'você' : assento.name
}
