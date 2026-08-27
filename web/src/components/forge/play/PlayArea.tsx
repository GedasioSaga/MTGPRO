/**
 * O campo de batalha do Forge: chama o empacotador puro (`playArea.ts`) e
 * desenha o resultado. Não decide layout — só aplica o que `packPlayArea`
 * já calculou, e cuida da animação de entrada/saída/reposicionamento
 * (pedida explicitamente na tarefa, é a única diferença deliberada em
 * relação ao Forge original, que não anima nada disso).
 */

import { AnimatePresence } from 'motion/react'
import { useMemo, type ReactElement } from 'react'
import clsx from 'clsx'
import type { CardView, ChoiceOption, ObjectId } from '../../../types/protocol'
import type { CardGrouping } from '../types'
import { CardPanel } from './CardPanel'
import { packPlayArea } from './empacotarCampo'
import './play.css'

export interface PlayAreaProps {
  cards: CardView[]
  /** Área útil já resolvida pelo dock — largura e altura em pixel. */
  width: number
  height: number
  /** Campo do oponente, no topo da mesa — inverte a ordem das faixas. */
  mirror: boolean
  maxStackDepth: number
  grouping: CardGrouping
  className?: string
  /** Objeto → opções da pergunta em aberto que o tocam (`ForgeMatch`,
   *  `linkChoiceToObjects`). `undefined` fora de uma pergunta. */
  choiceLinks?: ReadonlyMap<ObjectId, ChoiceOption[]>
  /** Carta com o menuzinho de desempate aberto — no máximo uma na mesa. */
  pickerCardId?: ObjectId | null
  /** Resposta a um clique numa carta jogável. */
  onCardChoice?: (card: CardView, options: ChoiceOption[]) => void
  /**
   * Repassado a cada `CardPanel` — mesmo contrato de `Hand.tsx`. Vale para
   * carta de QUALQUER assento: `ForgeMatch` monta um `PlayArea` por campo
   * (local e oponente) e passa o MESMO `onFocus` (identidade estável de
   * `useFocusStore`, ver `focusStore.ts`) nos dois.
   */
  onFocus?: (card: CardView | null) => void
}

export function PlayArea({
  cards,
  width,
  height,
  mirror,
  maxStackDepth,
  grouping,
  className,
  choiceLinks,
  pickerCardId = null,
  onCardChoice,
  onFocus,
}: PlayAreaProps): ReactElement {
  const result = useMemo(
    () => packPlayArea({ cards, width, height, mirror, maxStackDepth, grouping }),
    [cards, width, height, mirror, maxStackDepth, grouping],
  )

  // Se nem a carta mínima coube (`isMinimalSize` em `playArea.ts`),
  // `contentHeight` passa de `height` e a mesa precisa rolar na vertical em
  // vez de cortar cartas — nunca encolher o canvas abaixo do que foi medido.
  const canvasHeight = Math.max(height, result.contentHeight)

  return (
    <div className={clsx('forgePlayArea', className)} style={{ width, height }}>
      <div className="forgePlayArea__canvas" style={{ width, height: canvasHeight }}>
        <AnimatePresence>
          {result.placed.map((placed) => (
            <CardPanel
              key={placed.card.id}
              placed={placed}
              choiceOptions={choiceLinks?.get(placed.card.id)}
              pickerOpen={pickerCardId === placed.card.id}
              onCardChoice={onCardChoice}
              onFocus={onFocus}
            />
          ))}
        </AnimatePresence>
      </div>
    </div>
  )
}
