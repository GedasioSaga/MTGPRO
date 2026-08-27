/**
 * A pilha de mágicas e habilidades (`VStack.java:160-192`).
 *
 * Lista vertical rolável, um item por `view.stack`: miniatura 50x70 da carta-
 * fonte à esquerda, texto do efeito à direita, 3px de padding. Vazia é lista
 * vazia — nada de estado ilustrado inventado.
 *
 * `view.stack[0]` é o item que resolve primeiro (topo real da pilha); a lista
 * é desenhada nessa mesma ordem, de cima para baixo, que é como o Forge
 * também lê `MagicStack` (LIFO com o topo na cabeça da lista).
 */

import type { CSSProperties, ReactElement } from 'react'
import { AnimatePresence, motion, useReducedMotion } from 'motion/react'
import { EASE } from '../../../fx/fxMotion'
import { Card } from '../../card/Card'
import type { CardView, StackItemView } from '../../../types/protocol'
import { SKIN, FONT_SIZE, FORGE_FONT_STACK } from '../skin'
import type { PanelProps } from '../types'
import './panels.css'

/**
 * Brilho de resolução: reaproveita o amarelo de fase ativa do skin (mesma
 * ideia de "isto é o que está acontecendo agora" que aquela cor já carrega na
 * trilha de fases), do cheio ao apagado — não a cor `.css` pronta, porque
 * aqui o alfa PRECISA variar quadro a quadro e `SKIN.PHASE_ACTIVE_ENABLED.css`
 * só entrega o valor opaco final.
 */
const RESOLVE_GLOW_HEX = SKIN.PHASE_ACTIVE_ENABLED.hex
const RESOLVE_GLOW_BRIGHT = `0 0 10px 2px ${hexWithAlpha(RESOLVE_GLOW_HEX, 0.85)}`
const RESOLVE_GLOW_FADED = `0 0 10px 2px ${hexWithAlpha(RESOLVE_GLOW_HEX, 0)}`

function hexWithAlpha(hex: string, alpha: number): string {
  const r = parseInt(hex.slice(1, 3), 16)
  const g = parseInt(hex.slice(3, 5), 16)
  const b = parseInt(hex.slice(5, 7), 16)
  return `rgb(${r} ${g} ${b} / ${alpha})`
}

export function StackPanel({ match, onFocus }: PanelProps): ReactElement {
  const chrome: CSSProperties & { '--forge-hover'?: string } = {
    background: SKIN.THEME.css,
    color: SKIN.TEXT.css,
    fontFamily: FORGE_FONT_STACK,
    fontSize: FONT_SIZE.default,
    '--forge-hover': SKIN.HOVER.css,
  }

  if (match.view.stack.length === 0) {
    return (
      <div className="forgePanel forgeStack" style={chrome}>
        <div className="forgeStack__list" />
      </div>
    )
  }

  return (
    <div className="forgePanel forgeStack" style={chrome}>
      <div className="forgeStack__list">
        <AnimatePresence initial={false}>
          {match.view.stack.map((item) => (
            <StackRow key={item.id} item={item} source={match.byId[item.sourceCard]} onFocus={onFocus} />
          ))}
        </AnimatePresence>
      </div>
    </div>
  )
}

function StackRow({
  item,
  source,
  onFocus,
}: {
  item: StackItemView
  source: CardView | undefined
  onFocus: (card: CardView | null) => void
}): ReactElement {
  const reduceMotion = useReducedMotion() === true

  return (
    <motion.div
      layout={!reduceMotion}
      initial={{ opacity: 0, height: 0 }}
      animate={{ opacity: 1, height: 'auto' }}
      exit={
        reduceMotion
          ? { opacity: 0 }
          : { opacity: 0, boxShadow: [RESOLVE_GLOW_BRIGHT, RESOLVE_GLOW_FADED] }
      }
      transition={{ duration: reduceMotion ? 0.1 : 0.18, ease: EASE.out }}
      className="forgeStack__item"
      onMouseEnter={() => onFocus(source ?? null)}
      onMouseLeave={() => onFocus(null)}
    >
      <div className="forgeThumb">
        {source !== undefined ? (
          <Card card={source} size="micro" fill />
        ) : (
          // O item ainda referencia um objeto que já saiu de `byId` — janela
          // curta entre o evento de resolução e o próximo `GameView`. Sem
          // arte para mostrar, o nome já identifica o item.
          <div className="forgeThumb--placeholder">{item.name}</div>
        )}
      </div>
      <p className="forgeStack__text">{item.text}</p>
    </motion.div>
  )
}
