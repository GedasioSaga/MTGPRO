import { useMatchStore } from '../../state/matchStore'
import type { TableSetup } from '../../state/matchStore'
import type { CardView } from '../../types/protocol'
import { listarBaralhos } from '../editor/deckStorage'
import { visualDaCarta, visualDoJogador } from './visualNaMesa'
import type { VisualDaCarta, VisualDoJogador } from './visualNaMesa'

/**
 * Uma conta por MESA, não por carta nem por quadro: a `TableSetup` só muda
 * quando uma partida começa, e é a referência dela que indexa o resultado. A
 * leitura do `localStorage` acontece uma vez por partida.
 */
const porMesa = new WeakMap<TableSetup, VisualDoJogador | null>()

type CartaDaMesa = Pick<CardView, 'owner' | 'name' | 'isToken' | 'faceDown'>

/** Visual da mesa de desenvolvimento (`?fixture=`), que não tem `setup` nem baralho do Editor. */
let visualDeFixture: ((carta: CartaDaMesa) => VisualDaCarta | null) | null = null

/** Só para `dev/applyFixture.ts`. */
export function definirVisualDeFixture(visual: ((carta: CartaDaMesa) => VisualDaCarta | null) | null): void {
  visualDeFixture = visual
}

function visualDaMesa(setup: TableSetup): VisualDoJogador | null {
  const guardado = porMesa.get(setup)
  if (guardado !== undefined) return guardado
  const calculado = visualDoJogador(setup, listarBaralhos())
  porMesa.set(setup, calculado)
  return calculado
}

/**
 * Arte e acabamento escolhidos no Editor para esta carta, ou `null`.
 *
 * O seletor devolve a própria `setup`, que é estável durante a partida inteira:
 * nenhuma carta re-renderiza por causa deste hook enquanto o jogo anda.
 */
export function useVisualDaCarta(carta: CartaDaMesa): VisualDaCarta | null {
  const setup = useMatchStore((s) => s.setup)
  if (setup === null) return visualDeFixture === null ? null : visualDeFixture(carta)
  return visualDaCarta(visualDaMesa(setup), carta)
}
