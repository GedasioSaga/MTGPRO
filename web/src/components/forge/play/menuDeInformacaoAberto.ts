/**
 * Qual carta está com o menu de informação aberto (clique direito, ou
 * Shift+F10 e a tecla Menu com a carta em foco).
 *
 * Store próprio, fora do `MatchState`, pela mesma razão de `focusStore.ts`:
 * quem abre é a carta (`CardFace`, dezenas na mesa, com `memo`), e quem
 * desenha é um componente só, montado uma vez na mesa
 * (`MenuDeInformacaoDaMesa`). A carta chama `abrirMenuDeInformacao` sem
 * assinar nada, então abrir o menu re-renderiza só o menu.
 */

import { create } from 'zustand'
import type { CardView } from '../../../types/protocol'

export interface MenuDeInformacaoAberto {
  carta: CardView
  /** A carta na tela: o menu fecha se ela sair da mesa. */
  ancora: HTMLElement
  /** Onde o botão direito foi apertado; `null` quando veio do teclado, e o menu abre colado na carta. */
  ponto: { x: number; y: number } | null
  /** Muda a cada abertura: reabrir na mesma carta recomeça do menu, não da seção que estava aberta. */
  vez: number
}

interface MenuDeInformacaoStore {
  aberto: MenuDeInformacaoAberto | null
}

export const useMenuDeInformacao = create<MenuDeInformacaoStore>(() => ({ aberto: null }))

let vezes = 0

export function abrirMenuDeInformacao(
  carta: CardView,
  ancora: HTMLElement,
  ponto: { x: number; y: number } | null,
): void {
  vezes += 1
  useMenuDeInformacao.setState({ aberto: { carta, ancora, ponto, vez: vezes } })
}

export function fecharMenuDeInformacao(): void {
  useMenuDeInformacao.setState({ aberto: null })
}
