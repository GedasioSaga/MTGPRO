import type { ReactElement } from 'react'

/**
 * Os ícones de traço do editor, num lugar só. Traço de 1,5–1,7 px em caixa de
 * 16, `currentColor` e escondidos do leitor de tela: quem nomeia a ação é o
 * `aria-label` do botão, nunca o desenho.
 */

interface IconeProps {
  className?: string
}

function Svg({ className, children }: IconeProps & { children: ReactElement | ReactElement[] }): ReactElement {
  return (
    <svg className={className} viewBox="0 0 16 16" aria-hidden="true" focusable="false">
      {children}
    </svg>
  )
}

const TRACO = {
  fill: 'none',
  stroke: 'currentColor',
  strokeWidth: 1.6,
  strokeLinecap: 'round',
  strokeLinejoin: 'round',
} as const

export function IconeMais({ className }: IconeProps): ReactElement {
  return (
    <Svg className={className}>
      <path d="M8 3.5v9M3.5 8h9" {...TRACO} />
    </Svg>
  )
}

export function IconeMenos({ className }: IconeProps): ReactElement {
  return (
    <Svg className={className}>
      <path d="M3.5 8h9" {...TRACO} />
    </Svg>
  )
}

export function IconeBusca({ className }: IconeProps): ReactElement {
  return (
    <Svg className={className}>
      <circle cx="7" cy="7" r="4.6" {...TRACO} />
      <path d="m10.4 10.4 3.1 3.1" {...TRACO} />
    </Svg>
  )
}

export function IconeFiltros({ className }: IconeProps): ReactElement {
  return (
    <Svg className={className}>
      <path d="M2.5 4h11M4.5 8h7M6.5 12h3" {...TRACO} />
    </Svg>
  )
}

export function Chevron({ className }: IconeProps): ReactElement {
  return (
    <Svg className={className}>
      <path d="m4 6 4 4 4-4" {...TRACO} />
    </Svg>
  )
}

export function SetaEsquerda({ className }: IconeProps): ReactElement {
  return (
    <Svg className={className}>
      <path d="M10 3.5 5.5 8l4.5 4.5" {...TRACO} />
    </Svg>
  )
}

/** Capa do baralho: a caixa com a janela recortada, como no deckbox. */
export function IconeCapa({ className }: IconeProps): ReactElement {
  return (
    <Svg className={className}>
      <path d="M3 5.5h10v8H3z" {...TRACO} />
      <path d="M2.5 3h11v2.5h-11z" {...TRACO} />
      <path d="M5.5 8h5v3.5h-5z" {...TRACO} />
    </Svg>
  )
}

/** Favorito. Preenchida quando marcada — o traço só não basta como estado. */
export function IconeEstrela({ className, cheia = false }: IconeProps & { cheia?: boolean }): ReactElement {
  return (
    <Svg className={className}>
      <path
        d="m8 2.3 1.7 3.6 3.9.5-2.9 2.7.7 3.9L8 11.1 4.6 13l.7-3.9-2.9-2.7 3.9-.5z"
        {...TRACO}
        fill={cheia ? 'currentColor' : 'none'}
      />
    </Svg>
  )
}

export function SetaDireita({ className }: IconeProps): ReactElement {
  return (
    <Svg className={className}>
      <path d="M6 3.5 10.5 8 6 12.5" {...TRACO} />
    </Svg>
  )
}

/** Duas setas para fora: a aba toma a área do Baralho. */
export function IconeExpandir({ className }: IconeProps): ReactElement {
  return (
    <Svg className={className}>
      <path d="M9.5 2.5h4v4M6.5 13.5h-4v-4M13.5 2.5 9 7M2.5 13.5 7 9" {...TRACO} />
    </Svg>
  )
}

/** Duas setas para dentro: devolve a área ao Baralho. */
export function IconeRecolher({ className }: IconeProps): ReactElement {
  return (
    <Svg className={className}>
      <path d="M13.5 6.5h-4v-4M2.5 9.5h4v4M9.5 6.5 14 2M6.5 9.5 2 14" {...TRACO} />
    </Svg>
  )
}
