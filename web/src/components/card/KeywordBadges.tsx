import type { ReactElement } from 'react'
import clsx from 'clsx'
import { keywordBadges } from './cardVisuals'
import { classeDaPalavraChave } from './simbolos'
import './card.css'

/**
 * Estado de combate lido sem abrir a carta: um círculo escuro com o glifo
 * oficial de cada palavra-chave (`ms-ability-*`, Mana font), encostado na
 * borda esquerda. Vive FORA da camada que gira (`__tilt`), pelo mesmo motivo
 * do quadro de P/T — carta virada gira 90 graus e um glifo deitado não se lê.
 */

/** Acima disso a coluna passa da altura da carta virada; o resto vira `+N`. */
const MAX_BADGES = 4

export interface KeywordBadgesProps {
  keywords: string[]
}

export function KeywordBadges({ keywords }: KeywordBadgesProps): ReactElement | null {
  const badges = keywordBadges(keywords)
  if (badges.length === 0) return null

  const shown = badges.slice(0, MAX_BADGES)
  const hidden = badges.length - shown.length

  return (
    <div className="mtgc__kws">
      {shown.map((badge) => (
        <span key={badge.icon} className="mtgc__kw" title={badge.titulo} aria-label={badge.label}>
          <i className={clsx('ms', classeDaPalavraChave(badge.icon))} aria-hidden="true" />
        </span>
      ))}
      {hidden > 0 ? (
        <span className="mtgc__kw mtgc__kw--more" title={`mais ${hidden}`}>
          +{hidden}
        </span>
      ) : null}
    </div>
  )
}
