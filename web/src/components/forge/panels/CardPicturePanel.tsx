/**
 * A imagem grande da carta em foco (`VPicture.java`).
 *
 * Centralizada, preenchendo o painel menos 6px de respiro. Clique vira; roda
 * do mouse amplia. Reaproveita `forge/play/CardFace` — a carta impressa de
 * verdade, com fallback pra carta montada enquanto a imagem não chega — em
 * vez de desenhar arte própria; é o caso onde essa troca mais rende, porque
 * é a carta GRANDE.
 *
 * A caixa de 5:7 dentro do painel usa `container-type: size` +
 * `min(100%, 100cqh * 5/7)` (`panels.css`) para escolher a maior largura que
 * ainda cabe nas duas dimensões — sem isso `CardFace` com `fill` (que
 * preenche 100%x100% do pai sem olhar para a proporção) esticaria fora de
 * 5:7 sempre que o painel não for, ele mesmo, um retângulo 5:7.
 *
 * Sobre "clicar vira quando tem duas faces": mesma limitação de dado que
 * `CardDetailPanel.tsx` documenta — `CardView` não carrega uma segunda face,
 * então o painel emite `onFlip` em vez de fabricar um verso.
 *
 * A carta em foco vem de `useFocusStore` (`forge/focusStore.ts`), não de
 * `match` — mesmo motivo de `CardDetailPanel.tsx`: assinar o store aqui é o
 * que faz só este painel re-renderizar a cada hover, em vez da tela inteira.
 */

import type { CSSProperties, ReactElement, WheelEvent as ReactWheelEvent } from 'react'
import { useEffect, useMemo, useState } from 'react'
import { AnimatePresence, motion, useReducedMotion } from 'motion/react'
import { EASE, clamp } from '../../../fx/fxMotion'
import { CardFace } from '../play/CardFace'
import type { CardView } from '../../../types/protocol'
import { useFocusStore } from '../focusStore'
import { defaultFocus } from '../matchState'
import { SKIN, FONT_SIZE, FORGE_FONT_STACK } from '../skin'
import type { PanelProps } from '../types'
import './panels.css'

const MIN_ZOOM = 0.6
const MAX_ZOOM = 2.5
/** Sensibilidade do scroll do mouse — testado por olho: um "clique" de roda
 *  (~100 de `deltaY`) muda o zoom em ~15%. */
const WHEEL_SENSITIVITY = 0.0015

export interface CardPicturePanelProps extends PanelProps {
  /** Emitido no clique quando a carta em foco tem duas faces. Ver nota do
   *  arquivo sobre por que este painel não desenha a segunda face sozinho. */
  onFlip?: (card: CardView) => void
}

export function CardPicturePanel({ match, onFlip }: CardPicturePanelProps): ReactElement {
  const reduceMotion = useReducedMotion() === true
  const focused = useFocusStore((s) => s.focused)
  // Sem cursor sobre carta nenhuma, mostra o que importa agora em vez de
  // "nada em foco" — ver o comentário grande em `defaultFocus`.
  const fallback = useMemo(() => defaultFocus(match.view, match.byId), [match.view, match.byId])
  const card = focused ?? fallback
  const [zoom, setZoom] = useState(1)

  // Zoom é por carta: trocar o foco sem resetar deixaria a próxima carta
  // nascendo do tamanho que a anterior tinha quando o mouse saiu de cima.
  useEffect(() => {
    setZoom(1)
  }, [card?.id])

  function handleWheel(event: ReactWheelEvent<HTMLDivElement>): void {
    if (card === null) return
    event.preventDefault()
    setZoom((current) => clamp(current - event.deltaY * WHEEL_SENSITIVITY, MIN_ZOOM, MAX_ZOOM))
  }

  const chrome: CSSProperties = {
    background: SKIN.THEME.css,
    color: SKIN.TEXT.css,
    fontFamily: FORGE_FONT_STACK,
    fontSize: FONT_SIZE.default,
  }

  return (
    <div className="forgePanel forgePicture" style={chrome} onWheel={handleWheel}>
      <AnimatePresence initial={false}>
        {card === null ? (
          <motion.p
            key="empty"
            className="forgePanel__empty"
            initial={{ opacity: 0 }}
            animate={{ opacity: 1 }}
            exit={{ opacity: 0 }}
            transition={{ duration: reduceMotion ? 0.1 : 0.16, ease: EASE.out }}
          >
            Nenhuma carta em foco.
          </motion.p>
        ) : (
          <motion.div
            key={card.id}
            className="forgePicture__stage"
            initial={{ opacity: 0 }}
            animate={{ opacity: 1, scale: reduceMotion ? 1 : zoom }}
            exit={{ opacity: 0 }}
            transition={{ duration: reduceMotion ? 0.1 : 0.16, ease: EASE.out }}
            onClick={() => onFlip?.(card)}
          >
            <CardFace card={card} size="large" fill detailOnHover={false} />
          </motion.div>
        )}
      </AnimatePresence>
    </div>
  )
}
