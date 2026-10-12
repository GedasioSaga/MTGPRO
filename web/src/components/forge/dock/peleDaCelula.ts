/**
 * A conta da pele moderna do dock (redesign de 11/10/2026), pura para ter
 * teste.
 *
 * A célula do `match.xml` não muda de tamanho — o portão mede `[data-cell-id]`
 * contra as frações do Forge. O painel desenhado dentro dela recua
 * `MESA.FRESTA` de cada lado, e a cabeça de abas tem `CABECA_H` (`skin.ts`).
 * O corpo, onde mora o campo, a mão ou o painel, é o que sobra.
 */

import { CABECA_H, MESA } from '../skin.ts'

/** Tamanho do corpo de uma célula de `largura` x `altura` px. Nunca negativo. */
export function areaDoCorpo(largura: number, altura: number): { w: number; h: number } {
  return {
    w: Math.max(0, largura - 2 * MESA.FRESTA),
    h: Math.max(0, altura - 2 * MESA.FRESTA - CABECA_H),
  }
}
