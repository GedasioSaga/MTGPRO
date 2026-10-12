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
import type { CardView, ObjectId } from '../../types/protocol'

interface FocusStore {
  focused: CardView | null
  setFocus: (card: CardView | null) => void
}

export const useFocusStore = create<FocusStore>((set) => ({
  focused: null,
  setFocus: (card) => set({ focused: card }),
}))

/**
 * A carta `id` saiu da tela: se era ela a focada, o foco sai junto.
 *
 * Quem chama é a carta ao desmontar. Ela sai da mesa com o ponteiro em cima
 * (jogada da mão, destruída no campo), o `pointerleave` nunca chega, e sem
 * isto o painel de detalhe ficava preso numa carta que não existe mais
 * (revisão R2, `CardPanel.tsx:150`). Só zera se for ELA: a carta vizinha
 * desmontando não pode apagar o foco de quem está sob o cursor.
 */
export function soltarFocoDe(id: ObjectId): void {
  const { focused, setFocus } = useFocusStore.getState()
  if (focused !== null && focused.id === id) setFocus(null)
}

/** Partida nova: o store vive fora do React e não desmonta com a mesa. */
export function zerarFoco(): void {
  useFocusStore.getState().setFocus(null)
}
