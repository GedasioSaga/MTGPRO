import { memo, useState } from 'react'
import type { ReactElement } from 'react'
import { clsx } from 'clsx'
import { AnimatePresence, motion } from 'motion/react'
import { useMovimentoReduzido } from '../../../design/moderno'
import type { CardView, ChoiceOption, ObjectId } from '../../../types/protocol'
import { DURACAO_MESA_S, EASE_MESA, transformDaMao } from '../movimentoMesa'
import { CardFace } from '../play/CardFace'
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

/**
 * Entrada e reflow: carta comprada desliza da direita, e carta que muda de
 * lugar desliza até o lugar novo.
 *
 * Uma curva só para os dois porque desde que a posição passou a ir por
 * `transform` (ver o comentário grande em `style`, abaixo) os dois são o MESMO
 * movimento — uma interpolação até o valor que o empacotador calculou. A
 * curva e o teto são os da mesa (`movimentoMesa.ts`): 180 ms, saída forte.
 */
const SLIDE_TRANSITION = { duration: DURACAO_MESA_S, ease: EASE_MESA }
/** Carta jogada: sobe em direção ao campo, com fade — mais rápida que a entrada. */
const PLAY_TRANSITION = { duration: 0.15, ease: EASE_MESA }
const INSTANT = { duration: 0 }

/**
 * A mão do jogador — porta visual de `HandArea`/`VHand` (Forge desktop).
 *
 * NÃO é leque: `handArea.ts` empacota em coluna reta, de cima para baixo (ver
 * o comentário lá para a justificativa). Este componente só aplica a posição
 * que o empacotador calculou e anima as transições — comprar, jogar, reflow e
 * hover — que são a única diferença deliberada em relação ao Forge original.
 */
/**
 * `React.memo` de comparador padrão — mesma lógica de `PlayArea.tsx`: o
 * defeito medido é a mão redesenhando 25 vezes por segundo parada, e a saída
 * é `cards` chegar estável (`matchState.ts::stableList`), não comparar
 * conteúdo aqui por carta a cada quadro.
 */
export const Hand = memo(function Hand({
  cards,
  width,
  height,
  onFocus,
  choiceLinks,
  pickerCardId = null,
  onCardChoice,
}: HandProps): ReactElement {
  // Sistema OU preferência "Movimento: Reduzido" (o hook do motion só via o sistema).
  const reduceMotion = useMovimentoReduzido()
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
                // Âncora em zero: a POSIÇÃO vai por `transform` no `animate`
                // abaixo, não por `left`/`top`.
                //
                // Antes ia pelos dois: `left`/`top` posicionava e `layout` do
                // motion animava a mudança. Mas `layout` é FLIP — ele MEDE cada
                // elemento antes e depois de todo render para descobrir para
                // onde ele foi. Medido: com as animações ligadas o quadro
                // mediano ia a 14ms e 310ms de thread bloqueada; com elas
                // desligadas, 8,4ms e 67ms. O grosso era essa medição.
                //
                // E ela era desnecessária: `handArea.ts` JÁ calcula a posição
                // exata de cada carta. Não é preciso medir para descobrir o que
                // já se sabe — basta animar até lá, como `play/CardPanel.tsx`
                // sempre fez. Mesma animação, sem o custo.
                left: 0,
                top: 0,
                width: rect.w,
                height: rect.h,
                // Cartas mais abaixo na coluna (ou em coluna mais à direita)
                // desenham por cima das anteriores — mesmo sentido do zOrder
                // decrescente de `CardArea.java:161-176`. O hover fura essa
                // ordem para trazer a carta apontada para a frente das vizinhas.
                zIndex: hovered ? 999 : order,
              }}
              // Carta comprada entra deslizando da direita, de onde fica a
              // biblioteca; o `+72` é sobre a posição final dela. Posição e
              // giro numa string `transform` só (acelerada no compositor —
              // ver `movimentoMesa.ts`), nunca `x`/`y`/`rotate` soltos.
              initial={
                reduceMotion
                  ? false
                  : { opacity: 0, transform: transformDaMao(rect.x + 72, rect.y, 6) }
              }
              animate={{ opacity: 1, transform: transformDaMao(rect.x, rect.y, 0) }}
              exit={
                reduceMotion
                  ? { opacity: 0 }
                  : { opacity: 0, transform: transformDaMao(rect.x, rect.y - 56, 0), transition: PLAY_TRANSITION }
              }
              transition={reduceMotion ? INSTANT : SLIDE_TRANSITION}
            >
              <div
                className={clsx('forge-hand__card', hovered && 'forge-hand__card--hover')}
                data-card-id={card.id}
                title={pickTitle}
                onPointerEnter={() => handleEnter(card)}
                onPointerLeave={handleLeave}
              >
                <CardFace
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
})
