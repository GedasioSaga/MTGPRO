/**
 * Onde abrir o menuzinho de desempate de uma carta do campo, em coordenadas da
 * janela.
 *
 * O menu é desenhado fora da mesa (portal no `body`) porque dentro da vaga da
 * carta ele ficava preso no z-index dela: a carta de baixo era pintada por
 * cima dele (achado jogando em 11/10/2026). Fora da mesa ele precisa da
 * posição calculada à mão — e é esta conta, separada para dar para testar.
 */

export interface Caixa {
  left: number
  right: number
  top: number
  bottom: number
}

export interface Tamanho {
  w: number
  h: number
}

/** Espaço entre a carta e o menu. */
const FOLGA = 4
/** Distância mínima entre o menu e a borda da janela. */
const MARGEM = 8

/** Embaixo da carta e centrado nela; em cima quando não cabe embaixo; sempre dentro da janela na horizontal. */
export function posicaoDoMenu(carta: Caixa, menu: Tamanho, janela: Tamanho): { left: number; top: number } {
  const centrado = (carta.left + carta.right) / 2 - menu.w / 2
  const left = Math.max(MARGEM, Math.min(centrado, janela.w - menu.w - MARGEM))
  const embaixo = carta.bottom + FOLGA
  const cabeEmbaixo = embaixo + menu.h <= janela.h - MARGEM
  const top = cabeEmbaixo ? embaixo : Math.max(MARGEM, carta.top - FOLGA - menu.h)
  return { left, top }
}
