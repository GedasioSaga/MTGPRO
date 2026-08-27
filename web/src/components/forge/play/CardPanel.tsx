/**
 * Uma carta posicionada no campo de batalha — a "carta em jogo" do Forge.
 *
 * Reaproveita `Card` (`components/card/Card.tsx`) para a moldura/arte; este
 * componente só cuida do POSICIONAMENTO (o `rect` que `playArea.ts` já
 * calculou) e do cromo que é específico de campo e que `Card` não tem: o
 * distintivo de contagem de pilha (`CardPanel.java:579-598`).
 *
 * A rotação de carta virada é reescrita em `play.css`, NÃO em `card.css`
 * (fora do meu diretório): o Forge gira a carta INTEIRA 90° sem encolher,
 * reservando a folga na própria geometria da pilha (`playArea.ts`,
 * `cardSpacingX` — ver comentário no topo daquele arquivo). O
 * `--tapped-scale: 0.66` que `card.css` usa por padrão foi feito para caber
 * numa vaga de grade fixa (a mesa de Commander em `TableLayout`), que aqui
 * não existe — a mesa do Forge não tem grade, tem pixel absoluto.
 */

import { motion, useReducedMotion } from 'motion/react'
import type { CSSProperties, ReactElement } from 'react'
import { Card } from '../../card/Card'
import type { PlacedCard } from '../types'
import './play.css'

export interface CardPanelProps {
  placed: PlacedCard
}

// emil-kowalski-ui-craft: entrada em ease-out pronunciado (elemento aparecendo
// na tela), reposicionamento em ease-in-out (elemento se movendo na tela) —
// as duas dentro do teto de 300ms da skill e do teto de 260ms pedido na tarefa.
const ENTER_EASE = [0.16, 1, 0.3, 1] as const
const MOVE_EASE = [0.4, 0, 0.2, 1] as const

export function CardPanel({ placed }: CardPanelProps): ReactElement {
  const reduceMotion = useReducedMotion()
  const { card, rect, stackIndex, stackSize, hidden } = placed

  // `--cw-nominal` é o gancho que `card.css` já expõe para escalar a carta
  // por um pixel só (`CardBack.tsx` usa o mesmo padrão) — sem ele a carta
  // ficaria presa no tamanho nominal de `CARD_SIZES.board` (150px) em vez da
  // largura que a busca binária de `playArea.ts` escolheu para ESTA mesa.
  const cardStyle: CSSProperties & { '--cw-nominal'?: string } = {
    '--cw-nominal': `${rect.w}px`,
  }

  return (
    <motion.div
      className="forgePlaySlot"
      data-card-id={card.id}
      style={{ width: rect.w, height: rect.h, zIndex: stackSize - stackIndex }}
      // Chega com escala reduzida e uma leve subida a partir da PRÓPRIA vaga
      // final (rect.y + 8), não de um ponto fixo da tela — senão uma carta
      // que nasce no fundo da mesa "voaria" de cima até lá.
      initial={reduceMotion ? false : { opacity: 0, scale: 0.92, x: rect.x, y: rect.y + 8 }}
      animate={{ opacity: 1, scale: 1, x: rect.x, y: rect.y }}
      exit={reduceMotion ? { opacity: 0 } : { opacity: 0, y: rect.y + 10, scale: 0.94 }}
      transition={
        reduceMotion
          ? { duration: 0 }
          : {
              opacity: { duration: 0.18, ease: ENTER_EASE },
              scale: { duration: 0.18, ease: ENTER_EASE },
              // Reposicionamento (repacking): a MESMA transição serve tanto
              // para a entrada quanto para quando outra carta força um novo
              // `cardWidth` e este `x`/`y` muda entre renders — é o motion
              // detectando a mudança de valor-alvo e interpolando sozinho,
              // sem precisar de `layout` (que é para mudança de layout CSS,
              // não para as coordenadas absolutas que já calculamos).
              x: { duration: 0.2, ease: MOVE_EASE },
              y: { duration: 0.2, ease: MOVE_EASE },
            }
      }
      // Cartas escondidas atrás do teto de `maxStackDepth` continuam no DOM
      // (o distintivo de contagem abaixo precisa do total certo) mas ficam
      // ocultas de leitor de tela — visualmente já ficam encobertas pela
      // carta da frente, que ocupa o mesmo ponto com z-index maior.
      aria-hidden={hidden}
    >
      <Card card={card} size="board" style={cardStyle} className="forgePlayCard" />
      {stackSize > 1 && stackIndex === 0 ? (
        <span
          className="forgePlayGroupBadge"
          style={{ fontSize: Math.max(10, rect.w / 5) }}
          aria-hidden="true"
        >
          ×{stackSize}
        </span>
      ) : null}
    </motion.div>
  )
}
