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

export function SetaDireita({ className }: IconeProps): ReactElement {
  return (
    <Svg className={className}>
      <path d="M6 3.5 10.5 8 6 12.5" {...TRACO} />
    </Svg>
  )
}
