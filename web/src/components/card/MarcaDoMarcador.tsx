import type { ReactElement } from 'react'
import clsx from 'clsx'
import type { CounterBadge } from './cardVisuals'
import { classeDoMarcador } from './simbolos'
import './card.css'

export interface MarcaDoMarcadorProps {
  badge: CounterBadge
  /** Classe do ícone; a sigla de texto não recebe nenhuma. */
  className?: string
}

/**
 * O que diz QUAL marcador é, ao lado do número: o ícone oficial
 * (`ms-counter-*`, Mana font) ou, quando a fonte não tem um (veneno, marcador
 * raro), a sigla de sempre. Mudo para o leitor de tela: a carta e o selo de
 * marcadores já dizem o nome por extenso.
 */
export function MarcaDoMarcador({ badge, className }: MarcaDoMarcadorProps): ReactElement {
  const classe = classeDoMarcador(badge.kind)
  if (classe === null) return <>{badge.label}</>
  return <i className={clsx('ms', classe, className)} aria-hidden="true" />
}
