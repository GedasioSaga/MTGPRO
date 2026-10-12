import type { CSSProperties, ReactElement } from 'react'
import clsx from 'clsx'
import type { ManaColor, ManaToken } from './cardVisuals'
import { parseManaCost } from './cardVisuals'
import { classeDoSimbolo, rotuloDoSimbolo, simboloSemDisco, textoDoSimbolo } from './simbolos'
import './card.css'

/*
 * Símbolos oficiais da Mana font (Andrew Gioia, `mana-font` no npm), a mesma
 * forma impressa na carta: disco pastel com o glifo escuro (`ms-cost`) e a
 * sombra dura de papel (`ms-shadow`). A fonte vem de `node_modules` e é
 * servida pelo próprio app, então o símbolo aparece com a rede caída.
 * O tamanho continua sendo `--sym`, o diâmetro do disco (ver `card.css`).
 */

type EstiloComSym = CSSProperties & { '--sym'?: string }

function estiloDoTamanho(size: string | undefined): EstiloComSym | undefined {
  return size ? { '--sym': size } : undefined
}

export interface ManaSymbolProps {
  token: ManaToken
  /** Diâmetro CSS do disco; sem ele, herda `--sym` de quem está em volta. */
  size?: string
  className?: string
}

/** Um único símbolo. Exportado porque o oracle text também precisa dele. */
export function ManaSymbol({ token, size, className }: ManaSymbolProps): ReactElement {
  const style = estiloDoTamanho(size)
  const rotulo = rotuloDoSimbolo(token)
  const classe = classeDoSimbolo(token)

  if (classe === null) {
    // A fonte não tem esse símbolo: o mesmo disco cinza do genérico, com o
    // texto escrito por cima.
    return (
      <span
        role="img"
        aria-label={rotulo}
        className={clsx('ms', 'ms-cost', 'ms-shadow', 'mtgc-ms', 'mtgc-ms--texto', className)}
        style={style}
      >
        <span aria-hidden="true">{textoDoSimbolo(token)}</span>
      </span>
    )
  }

  const semDisco = simboloSemDisco(token)
  return (
    <i
      role="img"
      aria-label={rotulo}
      className={clsx(
        'ms',
        classe,
        semDisco ? 'mtgc-ms--solto' : ['ms-cost', 'ms-shadow'],
        'mtgc-ms',
        className,
      )}
      style={style}
    />
  )
}

export interface ManaCostProps {
  /** Custo cru vindo do motor, como `"{2}{W}{W}"`. */
  cost: string | null
  /** Diâmetro CSS de cada disco. */
  size?: string
  className?: string
}

export function ManaCost({ cost, size, className }: ManaCostProps): ReactElement | null {
  const tokens = parseManaCost(cost)
  if (tokens.length === 0) return null
  return (
    <span className={clsx('mtgc-cost', className)} style={estiloDoTamanho(size)} aria-label={`custo ${cost ?? ''}`}>
      {tokens.map((token, index) => (
        <ManaSymbol key={`${token.kind}-${index}`} token={token} />
      ))}
    </span>
  )
}

/** Acima disso a placa da mesa fica pip-a-pip com um card de 5 cores; o resto
 * já se lê pela moldura dourada. */
const MAX_PIPS = 3

export interface ColorPipsProps {
  /** Identidade de cor da carta — não o custo: na mesa a mana já foi paga. */
  colors: ManaColor[]
  className?: string
}

/**
 * Disco de cor na placa da mesa, o mesmo símbolo oficial do custo, mas UM por
 * cor da identidade em vez de um por símbolo pago. É o que devolve "que cor é
 * essa carta?" a quem olha a miniatura sem reabrir o custo de mana, que a mesa
 * esconde de propósito. Terreno e artefato incolor não pintam nada — igual à
 * carta impressa, que também não estampa símbolo nenhum ali.
 */
export function ColorPips({ colors, className }: ColorPipsProps): ReactElement | null {
  if (colors.length === 0) return null
  const shown = colors.slice(0, MAX_PIPS)
  return (
    <span
      className={clsx('mtgc-cost', 'mtgc-pips', className)}
      aria-label={`cor ${colors.join('/')}`}
    >
      {shown.map((color) => (
        <ManaSymbol key={color} token={{ kind: 'color', color }} />
      ))}
    </span>
  )
}
