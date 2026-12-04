/**
 * A face da carta que não está para cima, em texto: o verso do Delver na mão,
 * o lado terreno da Emeria's Call, a frente da transformada. Mora no detalhe
 * (zoom de hover e painel do dock) logo abaixo da face de cima, para ler as
 * duas sem precisar virar nada (`duasFaces.ts` explica por que não há clique).
 */
import type { ReactElement } from 'react'
import clsx from 'clsx'
import type { CardView } from '../../types/protocol'
import { ManaCost } from './ManaCost'
import { TextoComSimbolos } from './TextoComSimbolos'
import { numerosDaFace, rotuloDaOutraFace } from './duasFaces'

export interface OutraFaceProps {
  card: CardView
  className?: string
}

export function OutraFace({ card, className }: OutraFaceProps): ReactElement | null {
  const face = card.otherFace
  if (face === undefined || face === null) return null
  const rotulo = rotuloDaOutraFace(card)
  const numeros = numerosDaFace(face)
  const paragrafos = (face.oracleText ?? '').split('\n').filter((linha) => linha.trim().length > 0)

  return (
    <section className={clsx('mtgc-outraFace', className)} aria-label={`${rotulo}: ${face.name ?? ''}`}>
      <span className="mtgc-outraFace__rotulo">{rotulo}</span>
      <div className="mtgc-outraFace__nome">
        <span>{face.name}</span>
        <ManaCost cost={face.manaCost} size="1em" />
      </div>
      {face.typeLine !== null || numeros !== null ? (
        <p className="mtgc-outraFace__tipo">
          {[face.typeLine, numeros].filter((parte) => parte !== null).join(' · ')}
        </p>
      ) : null}
      {paragrafos.map((paragrafo, indice) => (
        <p className="mtgc-outraFace__texto" key={indice}>
          <TextoComSimbolos texto={paragrafo} />
        </p>
      ))}
    </section>
  )
}
