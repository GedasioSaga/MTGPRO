import { clsx } from 'clsx'
import { createElement } from 'react'
import type { HTMLAttributes, ReactElement, Ref } from 'react'

export type ElementoPainel = 'div' | 'section' | 'aside' | 'article' | 'header' | 'nav' | 'ul' | 'li'

export interface PainelVidroProps extends HTMLAttributes<HTMLElement> {
  /** A tag semântica. Padrão `div`. */
  elemento?: ElementoPainel
  /** Vidro 7% em vez de 4,5%: painel em destaque, prévia, rodapé. */
  forte?: boolean
  /** Item dentro de painel: raio 12 e sem a sombra grande. */
  item?: boolean
  /** Escolhido: fundo e contorno ciano (assento ativo, baralho marcado). */
  realce?: boolean
  ref?: Ref<HTMLElement>
}

/**
 * Painel de vidro escuro. Não é clicável de propósito — `div` com `onClick` é
 * defeito. Vidro que se aperta é um `<button>` com as classes
 * `mod-vidro mod-vidro--item mod-vidro--interativo`.
 */
export function PainelVidro({
  elemento = 'div',
  forte = false,
  item = false,
  realce = false,
  className,
  ref,
  ...resto
}: PainelVidroProps): ReactElement {
  return createElement(elemento, {
    ...resto,
    ref,
    className: clsx(
      'mod-vidro',
      forte && 'mod-vidro--forte',
      item && 'mod-vidro--item',
      realce && 'mod-vidro--realce',
      className,
    ),
  })
}
