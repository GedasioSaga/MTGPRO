import { useEffect, useMemo, useRef, useState } from 'react'
import clsx from 'clsx'
import { motion, useReducedMotion } from 'motion/react'
import type { CardView, ChoiceOption, ObjectId, PlayerId } from '../../types/protocol'
import { linkChoiceToHand, useMatchStore } from '../../state/matchStore'
import { CardSlot } from './CardSlot'
import type { CardSlotSize } from './CardSlot'
import './hand.css'

/*
 * Largura da carta na mão. A mão de baixo é GRANDE de propósito — dá para ler
 * o texto de regras sem passar o mouse, do jeito que o Duels of the
 * Planeswalkers mostra (`docs/bar/dotp-mao-e-terrenos.png`). A mão de cima
 * continua pequena: verso de carta não tem texto para ler.
 */
const OWN_WIDTH = 'calc(190px * var(--board-scale, 1))'
const FOE_WIDTH = 'var(--card-hand-foe)'

export interface HandRowProps {
  player: PlayerId
  ids: ObjectId[]
  cards: Record<ObjectId, CardView>
  side: 'top' | 'bottom'
  /** Usado quando a mão está redigida e só conhecemos o tamanho. */
  count: number
}

/**
 * Mão em leque — e, na mão de baixo, o lugar onde a partida se joga.
 *
 * O leque não é enfeite: com dez cartas empilhadas retas não dá para contar
 * quantas são, e a curva devolve a contagem num relance. Mas a mão de baixo
 * também é ONDE VOCÊ CLICA: quando o motor está esperando você (`choice` na
 * store) e uma carta da mão é uma jogada legal (`linkChoiceToHand`), ela
 * acende sozinha e o clique É a resposta — sem menu no meio do caminho. O que
 * não tem carta (mulligan, cor, ordem de bloqueio) continua no `ChoicePanel`.
 */
export function HandRow({ player, ids, cards, side, count }: HandRowProps) {
  const reduceMotion = useReducedMotion()
  const isOwn = side === 'bottom'
  const slots: (ObjectId | null)[] =
    ids.length > 0 ? ids : Array.from({ length: count }, () => null)

  const choice = useMatchStore((s) => s.choice)
  const answer = useMatchStore((s) => s.answerChoice)
  // Só a mão de quem a pergunta é PARA acende. Comparar `choice.player` (e
  // não `side === 'bottom'`) é o que mantém isto correto mesmo se um dia a
  // perspectiva não for sempre o assento de baixo.
  const deciding = isOwn && choice !== null && choice.player === player
  const links = useMemo(
    () => (deciding ? linkChoiceToHand(choice, ids) : new Map<ObjectId, ChoiceOption[]>()),
    [deciding, choice, ids],
  )

  // Carta com MAIS de uma jogada legal (dois alvos possíveis, por exemplo) não
  // decide sozinha no primeiro clique: abre um leque curto pousado nela, e o
  // segundo clique desempata. `expanded` guarda qual carta está com o leque
  // aberto — no máximo uma por vez.
  const [expanded, setExpanded] = useState<ObjectId | null>(null)
  const rootRef = useRef<HTMLDivElement | null>(null)

  useEffect(() => setExpanded(null), [choice?.seq])

  useEffect(() => {
    if (expanded === null) return
    function onPointerDown(event: PointerEvent): void {
      if (event.target instanceof Node && rootRef.current?.contains(event.target)) return
      setExpanded(null)
    }
    function onKeyDown(event: KeyboardEvent): void {
      if (event.key === 'Escape') setExpanded(null)
    }
    window.addEventListener('pointerdown', onPointerDown)
    window.addEventListener('keydown', onKeyDown)
    return () => {
      window.removeEventListener('pointerdown', onPointerDown)
      window.removeEventListener('keydown', onKeyDown)
    }
  }, [expanded])

  function playCard(id: ObjectId, options: ChoiceOption[]): void {
    if (options.length === 0) return
    if (options.length === 1) {
      answer(options[0].index)
      setExpanded(null)
      return
    }
    setExpanded((current) => (current === id ? null : id))
  }

  if (slots.length === 0) {
    return (
      <div
        className="board-hand board-hand--empty"
        data-fx-hand={player}
        aria-label="Mão vazia"
      />
    )
  }

  const total = slots.length
  const center = (total - 1) / 2
  const spread = Math.min(4.2, 26 / Math.max(1, total))
  const overlapRatio = total <= 6 ? 0.16 : Math.min(0.62, 0.16 + (total - 6) * 0.07)
  const size: CardSlotSize = isOwn ? 'medium' : 'small'
  const cardWidth = isOwn ? OWN_WIDTH : FOE_WIDTH
  // O leque nunca pode passar da fileira: se não couber pelo recuo natural, o
  // recuo aperta até caber. `94cqw` deixa a folga que a inclinação consome.
  const fit = `calc((94cqw - ${cardWidth}) / ${Math.max(1, total - 1)} - ${cardWidth})`
  const step = `min(calc(${cardWidth} * -${overlapRatio}), ${fit})`
  const lift = isOwn ? 5 : 3

  return (
    <div
      ref={rootRef}
      className={clsx('board-hand', isOwn ? 'board-hand--own' : 'board-hand--foe')}
      data-fx-hand={player}
      data-hand={isOwn ? 'own' : 'foe'}
      aria-label={
        isOwn ? `Mão de baixo: ${total} cartas` : `Mão de cima: ${total} cartas`
      }
    >
      {slots.map((id, index) => {
        const offset = index - center
        const rotate = (isOwn ? 1 : -1) * offset * spread
        const drop = Math.abs(offset) ** 1.8 * lift
        const translateY = isOwn ? drop : -drop
        const card = id === null ? null : (cards[id] ?? null)
        const options = id === null ? [] : (links.get(id) ?? [])
        const playable = options.length > 0
        const isExpanded = expanded !== null && id === expanded
        const dim = deciding && !playable

        return (
          <motion.div
            key={id ?? `back-${index}`}
            className={clsx(
              'board-hand__card',
              playable && 'board-hand__card--playable',
              isExpanded && 'board-hand__card--expanded',
              dim && 'board-hand__card--dim',
            )}
            style={{
              zIndex: isExpanded ? 80 : index,
              marginLeft: index === 0 ? 0 : step,
              transformOrigin: isOwn ? 'bottom center' : 'top center',
            }}
            initial={false}
            animate={{
              rotate: isExpanded ? 0 : rotate,
              y: isExpanded ? translateY + (isOwn ? -30 : 30) : translateY,
              scale: isExpanded ? 1.06 : 1,
            }}
            whileHover={
              reduceMotion || id === null
                ? undefined
                : { y: translateY + (isOwn ? -30 : 30), rotate: 0, scale: 1.06, zIndex: 60 }
            }
            transition={
              reduceMotion ? { duration: 0 } : { type: 'spring', stiffness: 340, damping: 30 }
            }
            role={playable ? 'button' : undefined}
            tabIndex={playable ? 0 : undefined}
            data-hand-card="true"
            data-hand-playable={playable ? 'true' : undefined}
            aria-label={playable ? `Jogar ${card?.name ?? 'carta'}` : undefined}
            aria-expanded={playable && options.length > 1 ? isExpanded : undefined}
            onClick={playable ? () => playCard(id as ObjectId, options) : undefined}
            onKeyDown={
              playable
                ? (event) => {
                    if (event.key !== 'Enter' && event.key !== ' ') return
                    event.preventDefault()
                    playCard(id as ObjectId, options)
                  }
                : undefined
            }
          >
            <CardSlot
              id={id ?? -1 - index}
              card={card}
              size={size}
              width={cardWidth}
              revealed={card !== null && card.name !== null}
              title={card?.name ?? undefined}
            />

            {isExpanded ? (
              <div className="board-hand__flyout metal-plate" role="menu">
                {options.map((option) => (
                  <button
                    key={option.index}
                    type="button"
                    role="menuitem"
                    className="board-hand__flyout-option accent-ring rounded-md px-2 py-1.5 text-[12px] text-ink-strong hover:text-accent-bright"
                    onClick={(event) => {
                      event.stopPropagation()
                      answer(option.index)
                      setExpanded(null)
                    }}
                  >
                    {option.label}
                  </button>
                ))}
              </div>
            ) : null}
          </motion.div>
        )
      })}
    </div>
  )
}
