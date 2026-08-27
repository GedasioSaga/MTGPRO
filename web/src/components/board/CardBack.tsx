import clsx from 'clsx'
import { CardBackFace } from '../card/CardBack'
import '../card/cardBack.css'

export interface CardBackProps {
  /** Semente do padrão: cartas diferentes ganham verso levemente diferente. */
  seed: string
  className?: string
}

/**
 * Verso de carta para os dois lugares da mesa que precisam preencher um
 * container já dimensionado por fora (o slot de `CardSlot` e o quadro do
 * deck em `ZonePile`) — mesmo desenho de `card/CardBack.tsx`, a `CardBackFace`
 * compartilhada, só que dentro de um container que se mede pelo próprio
 * contexto em vez de por uma largura nominal de tamanho.
 *
 * Precisa ler como carta de TCG virada para baixo em duas escalas bem
 * diferentes — a pilha grande do deck e a mão minúscula do oponente — por
 * isso o miolo do desenho é geométrico e de traço grosso: nada que sobra a
 * 40px de largura.
 */
export function CardBack({ seed, className }: CardBackProps) {
  return (
    <div className={clsx('mtg-back-slot', className)} role="img" aria-label="Carta virada para baixo">
      <div className="mtg-back__box">
        <CardBackFace seed={seed} />
      </div>
    </div>
  )
}
