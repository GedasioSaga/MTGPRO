/**
 * A carta sob o cursor (ou selecionada) na tela de partida — o que
 * `CardDetailPanel` e `CardPicturePanel` desenham.
 *
 * Existe em store próprio, fora do `MatchState`, porque morar dentro dele
 * (`ForgeMatch.tsx` guardava em `useState` e recompunha `match` com
 * `buildMatchState` a cada troca) fazia `match` mudar de identidade a cada
 * hover — e `match` é prop de TODOS os painéis, do dock, dos campos e da
 * mão. Passar o mouse numa carta re-renderizava a tela inteira para
 * atualizar dois painéis que são os únicos que precisam saber qual carta
 * está em foco.
 *
 * Com o foco aqui, só quem assina (`useFocusStore`) re-renderiza quando ele
 * muda. `setFocus` tem identidade ESTÁVEL — é uma função definida uma vez
 * dentro de `create`, não recriada a cada render — então passá-la como
 * `onFocus` para baixo (`Hand`, `StackPanel`, `LogPanel`, `PlayArea`) não
 * invalida memoização nem muda identidade de prop em ninguém.
 */

import { create } from 'zustand'
import type { CardView } from '../../types/protocol'

interface FocusStore {
  focused: CardView | null
  setFocus: (card: CardView | null) => void
}

export const useFocusStore = create<FocusStore>((set) => ({
  focused: null,
  setFocus: (card) => set({ focused: card }),
}))
