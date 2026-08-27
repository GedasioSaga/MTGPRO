import { useState } from 'react'
import type { ReactElement } from 'react'
import { clsx } from 'clsx'
import { AnimatePresence, motion, useReducedMotion } from 'motion/react'
import type { CardView, ChoiceOption, ObjectId } from '../../../types/protocol'
import { Card } from '../../card/Card'
import { packHand } from './handArea'
import './hand.css'

export interface HandProps {
  /** As cartas da mão, na ordem em que o motor manda — vira a ordem de coluna. */
  cards: readonly CardView[]
  /** Área útil da célula do dock (`HAND_n`), já resolvida em pixels. */
  width: number
  height: number
  /**
   * `HandArea.java:64-67` — passar o mouse sobre uma carta troca a carta em
   * foco da tela (alimenta os painéis Card Detail e Card Picture). NÃO existe
   * zoom-on-hover aqui — isso é o que `detailOnHover={false}` desliga abaixo.
   */
  onFocus: (card: CardView | null) => void
  /** Objeto → opções da pergunta em aberto que o tocam (`ForgeMatch`,
   *  `linkChoiceToObjects`). `undefined` fora de uma pergunta. */
  choiceLinks?: ReadonlyMap<ObjectId, ChoiceOption[]>
  /** Carta com o menuzinho de desempate aberto — no máximo uma na mesa. */
  pickerCardId?: ObjectId | null
  /** Resposta a um clique numa carta jogável. */
  onCardChoice?: (card: CardView, options: ChoiceOption[]) => void
}

/** `[0.16, 1, 0.3, 1]` — mesma curva de saída já em uso em `hud/Toast.tsx`. */
const EASE_OUT = [0.16, 1, 0.3, 1] as const

/** Carta comprada: desliza da direita (de onde fica a biblioteca) e assenta. */
const DRAW_TRANSITION = { duration: 0.22, ease: EASE_OUT }
/** Carta jogada: sobe em direção ao campo, com fade — mais rápida que a entrada. */
const PLAY_TRANSITION = { duration: 0.18, ease: EASE_OUT }
/** Reflow: o empacotador escolheu outra largura, as cartas deslizam para o novo lugar. */
const REFLOW_TRANSITION = { duration: 0.22, ease: 'easeInOut' as const }
const INSTANT = { duration: 0 }

/**
 * A mão do jogador — porta visual de `HandArea`/`VHand` (Forge desktop).
 *
 * NÃO é leque: `handArea.ts` empacota em coluna reta, de cima para baixo (ver
 * o comentário lá para a justificativa). Este componente só aplica a posição
 * que o empacotador calculou e anima as transições — comprar, jogar, reflow e
 * hover — que são a única diferença deliberada em relação ao Forge original.
 */
export function Hand({
  cards,
  width,
  height,
  onFocus,
  choiceLinks,
  pickerCardId = null,
  onCardChoice,
}: HandProps): ReactElement {
  const reduceMotion = useReducedMotion() ?? false
  const [hoveredId, setHoveredId] = useState<number | null>(null)
  const { placed } = packHand({ cards, width, height })

  function handleEnter(card: CardView): void {
    setHoveredId(card.id)
    onFocus(card)
  }

  function handleLeave(): void {
    setHoveredId(null)
    onFocus(null)
  }

  return (
    <div className="forge-hand" style={{ width, height }} role="group" aria-label="Mão">
      <AnimatePresence initial={false}>
        {placed.map(({ card, rect, order }) => {
          const hovered = hoveredId === card.id
          const linked = choiceLinks?.get(card.id)
          const playable = linked !== undefined && linked.length > 0
          const showPicker = pickerCardId === card.id && linked !== undefined && linked.length > 1

          function handleSelect(): void {
            if (linked === undefined || linked.length === 0) return
            onCardChoice?.(card, linked)
          }

          // `Card` não expõe `title`/passthrough de `aria-label` (o dela já é
          // fixo, descrevendo a carta em si) — a dica de clique fica no
          // wrapper, que é o que a tarefa pede: hover mostra o rótulo da
          // opção em vez do jogador ter que adivinhar.
          const pickTitle = !playable
            ? undefined
            : linked.length === 1
              ? linked[0].label
              : `Escolher: ${linked.map((option) => option.label).join(' / ')}`

          return (
            <motion.div
              key={card.id}
              className="forge-hand__slot"
              style={{
                left: rect.x,
                top: rect.y,
                width: rect.w,
                height: rect.h,
                // Cartas mais abaixo na coluna (ou em coluna mais à direita)
                // desenham por cima das anteriores — mesmo sentido do zOrder
                // decrescente de `CardArea.java:161-176`. O hover fura essa
                // ordem para trazer a carta apontada para a frente das vizinhas.
                zIndex: hovered ? 999 : order,
              }}
              layout={!reduceMotion}
              initial={reduceMotion ? false : { opacity: 0, x: 72, rotate: 6 }}
              animate={{ opacity: 1, x: 0, rotate: 0 }}
              exit={reduceMotion ? { opacity: 0 } : { opacity: 0, y: -56, transition: PLAY_TRANSITION }}
              transition={
                reduceMotion
                  ? INSTANT
                  : { default: DRAW_TRANSITION, layout: REFLOW_TRANSITION }
              }
            >
              <div
                className={clsx('forge-hand__card', hovered && 'forge-hand__card--hover')}
                data-card-id={card.id}
                title={pickTitle}
                onPointerEnter={() => handleEnter(card)}
                onPointerLeave={handleLeave}
              >
                <Card
                  card={card}
                  size="medium"
                  fill
                  detailOnHover={false}
                  className={clsx(playable && 'forgePlayable')}
                  interactive={playable}
                  onSelect={playable ? handleSelect : undefined}
                />
                {showPicker && linked !== undefined ? (
                  <div
                    className="forge-hand__picker"
                    role="menu"
                    aria-label={`Escolher ação para ${card.name ?? 'carta'}`}
                  >
                    {linked.map((option) => (
                      <button
                        key={option.index}
                        type="button"
                        role="menuitem"
                        className="forge-hand__pickerItem"
                        onClick={() => onCardChoice?.(card, [option])}
                      >
                        {option.label}
                      </button>
                    ))}
                  </div>
                ) : null}
              </div>
            </motion.div>
          )
        })}
      </AnimatePresence>
    </div>
  )
}
