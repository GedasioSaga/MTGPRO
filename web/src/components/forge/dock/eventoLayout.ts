/**
 * "O layout do dock mudou" — aba trocada, divisória arrastada, célula movida.
 *
 * Quem desenha POR CIMA do dock ancorado no DOM (as setas de
 * `board/TargetArrows.tsx`) só remedia no `resize` da janela e a cada
 * evento do motor. Trocar de aba não é nenhum dos dois: a seta ficava
 * apontando para onde o avatar ESTAVA antes da troca. Um evento de janela, e
 * não uma prop, porque as setas não são filhas do dock e não devem
 * re-renderizar a mesa inteira por causa dele.
 */
export const EVENTO_LAYOUT_DA_MESA = 'mtgpro:layout-da-mesa'

export function avisarLayoutDaMesa(): void {
  window.dispatchEvent(new Event(EVENTO_LAYOUT_DA_MESA))
}
