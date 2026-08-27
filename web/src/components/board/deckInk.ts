import type { Color } from '../../types/protocol'

/**
 * Pigmento de cada cor do baralho — mais fundo que o token de HUD
 * (`--color-seat-*` em `index.css`) porque aqui é tinta de tecido, não sinal
 * de leitura.
 *
 * Compartilhado entre `Playmat.tsx` (o chão do tapete de duelo, que já usava
 * esta paleta), `TableLayout.tsx` (o brilho de canto da mesa de 3-4) e
 * `card/CardBack.tsx` (os cinco pips de mana do verso da carta): as telas
 * pintam a MESMA identidade de cor, então leem do MESMO lugar — duas cópias
 * do mesmo hexadecimal divergem no primeiro ajuste de tom, e aí um tapete
 * concorda consigo mesmo e o verso da carta não.
 */
export const DECK_INK: Record<Color, string> = {
  White: '#c9bd92',
  Blue: '#2b5f9e',
  Black: '#4b3d63',
  Red: '#8f2f22',
  Green: '#2a6b45',
}

/** Baralho sem cor, ou identidade ainda não conhecida (partida não-Commander,
 *  sem comandante para ler). Cinza-azulado neutro, nunca preto puro — preto
 *  puro se confundiria com a sombra que o feltro já tem embaixo. */
export const COLORLESS_INK = '#2c3542'
