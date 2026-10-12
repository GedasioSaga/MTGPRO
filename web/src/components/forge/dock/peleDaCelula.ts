/**
 * As duas contas da pele moderna do dock (redesign de 11/10/2026), puras para
 * terem teste.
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

/**
 * O recorte que deixa ver só a pílula atrás da aba ativa.
 *
 * O realce cobre a fileira de abas inteira e é recortado por `clip-path`, em
 * vez de ter `left`/`width` animados: recorte só repinta, e `left`/`width`
 * refazem layout a cada quadro da troca de aba — o que a regra da mesa
 * (só animação barata) proíbe. `aba.left` é o `offsetLeft` da aba dentro da
 * fileira; `larguraFileira`, a largura da fileira.
 */
export function recorteDaAba(aba: { left: number; width: number }, larguraFileira: number): string {
  const esquerda = Math.max(0, aba.left)
  const direita = Math.max(0, larguraFileira - aba.left - aba.width)
  return `inset(0px ${arredondar(direita)}px 0px ${arredondar(esquerda)}px round 999px)`
}

/** Meio pixel basta: o recorte cai sempre numa borda de aba, nunca no meio. */
function arredondar(valor: number): number {
  return Math.round(valor * 2) / 2
}
