import type { CardView, ObjectId } from '../../types/protocol'
import { CrownIcon } from './BoardIcons'
import { ZonePile } from './ZonePile'

export interface CommandZonePileProps {
  ids: ObjectId[]
  cards: Record<ObjectId, CardView>
  count: number
  side: 'top' | 'bottom'
}

/**
 * Zona de comando (CR 903.6): mesma pilha do cemitério e do exílio
 * (`ZonePile`), só o tom muda. O comandante mora aqui até ser lançado — depois
 * disso a pilha esvazia e a identidade some daqui para virar a coroa em campo
 * (`Card.tsx`, `.mtgc--commander`).
 *
 * CR 903.8 — enquanto a carta está aqui, o imposto de {2} por lançamento
 * anterior (`CardView.commanderTax`) sai como selo sobre a pilha: é o único
 * lugar em que a pergunta "quanto custa relançar agora" tem resposta, porque
 * uma vez em campo a pergunta não se coloca mais.
 */
export function CommandZonePile({ ids, cards, count, side }: CommandZonePileProps) {
  const topId = ids.length > 0 ? ids[ids.length - 1] : null
  const tax = topId !== null ? (cards[topId]?.commanderTax ?? null) : null

  return (
    <div className="command-pile">
      <ZonePile
        label="zona de comando"
        ids={ids}
        cards={cards}
        count={count}
        tone="command"
        side={side}
        icon={<CrownIcon className="size-5" />}
      />
      {tax !== null && tax > 0 ? (
        <span
          className="command-pile__tax"
          title={`Imposto de comandante: +{${tax}} genérico neste lançamento (CR 903.8)`}
        >
          +{tax}
        </span>
      ) : null}
    </div>
  )
}
