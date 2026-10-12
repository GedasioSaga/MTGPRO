/**
 * O zoom pela roda do mouse no painel de imagem (`CardPicturePanel.tsx`),
 * puro para ter teste.
 *
 * Regra do redesign (11/10/2026): carta NUNCA aparece maior que a imagem.
 * A imagem do painel é o `normal` do Scryfall, 488 px de largura
 * (`LARGURA_NATIVA_CARTA`); o zoom de até 2,5x ampliava uma carta de 250 px
 * para 625 px — bitmap esticado, borrado. Agora o teto do zoom é o que leva a
 * carta exatamente até a largura nativa, e não passa disso.
 */

import { LARGURA_NATIVA_CARTA } from '../../../design/moderno/contas.ts'

export const ZOOM_MINIMO = 0.6
export const ZOOM_MAXIMO = 2.5
/** Sensibilidade da roda — um "clique" (~100 de `deltaY`) muda ~15%. */
export const SENSIBILIDADE_RODA = 0.0015

/**
 * O maior zoom que ainda mostra a carta no tamanho nativo ou menor, dado o
 * tamanho em que ela está desenhada sem zoom (`larguraBase`, px de layout).
 * Largura desconhecida (0) não deixa ampliar.
 */
export function zoomMaximo(larguraBase: number, larguraNativa: number = LARGURA_NATIVA_CARTA): number {
  if (!(larguraBase > 0)) return 1
  return Math.max(ZOOM_MINIMO, Math.min(ZOOM_MAXIMO, larguraNativa / larguraBase))
}

/** O zoom depois de um giro de roda de `deltaY`, preso entre o mínimo e o teto nativo. */
export function zoomAposRoda(atual: number, deltaY: number, larguraBase: number): number {
  const proposto = atual - deltaY * SENSIBILIDADE_RODA
  return Math.min(zoomMaximo(larguraBase), Math.max(ZOOM_MINIMO, proposto))
}

/**
 * O zoom depois de o palco mudar de tamanho. O teto depende da largura
 * desenhada: alargar o painel com a carta ampliada a levaria acima do nativo
 * sem a roda girar. Só reduz — palco que encolhe não amplia a carta sozinho.
 * Largura desconhecida (palco escondido, 0) mantém o zoom: não há o que medir.
 */
export function zoomAposRedimensionar(atual: number, larguraBase: number): number {
  if (!(larguraBase > 0)) return atual
  return Math.min(atual, zoomMaximo(larguraBase))
}
