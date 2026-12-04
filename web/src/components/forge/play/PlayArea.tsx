/**
 * O campo de batalha do Forge: chama o empacotador puro (`playArea.ts`) e
 * desenha o resultado. Não decide layout — só aplica o que `packPlayArea`
 * já calculou, e cuida da animação de entrada/saída/reposicionamento
 * (pedida explicitamente na tarefa, é a única diferença deliberada em
 * relação ao Forge original, que não anima nada disso).
 */

import { AnimatePresence } from 'motion/react'
import { memo, useContext, useMemo, type ReactElement } from 'react'
import clsx from 'clsx'
import type { CardView, ChoiceOption, ObjectId, PlayerId } from '../../../types/protocol'
import { nomeDoSeloDeDono } from '../../card/donoDaCarta'
import { estadoNaMesa } from '../estadoNaMesa'
import type { DefensorEscolhido } from '../input/modoCombate'
import type { CardGrouping, PlacedCard } from '../types'
import { CardPanel, CartaEscondidaNaPilha } from './CardPanel'
import { CantoDoCampo } from './cantoDoCampo'
import { packPlayArea } from './empacotarCampo'
import { seloDaEscolha } from './selosDaCarta'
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
  /** Resposta a um clique numa carta jogável; `pilha` só com Shift+clique (ver `CardPanel`). */
  onCardChoice?: (card: CardView, options: ChoiceOption[], pilha?: readonly ObjectId[]) => void
  /**
   * Repassado a cada `CardPanel` — mesmo contrato de `Hand.tsx`. Vale para
   * carta de QUALQUER assento: `ForgeMatch` monta um `PlayArea` por campo
   * (local e oponente) e passa o MESMO `onFocus` (identidade estável de
   * `useFocusStore`, ver `focusStore.ts`) nos dois.
   */
  onFocus?: (card: CardView | null) => void
  /** Fecha o menuzinho de desempate (Esc ou clique fora) — repassado a cada `CardPanel`. */
  onFecharPicker?: () => void
  /** Cartas já escolhidas na pergunta em aberto (`escolhaMultipla.ts`): 0 = check, n = ordem. */
  marcas?: ReadonlyMap<ObjectId, number>
  /** Fontes de mana que não pagam o pagamento em aberto, com o motivo (`perguntasRicas.ts`). */
  indisponiveis?: ReadonlyMap<ObjectId, string>
  /** Nome de cada assento, para o selo de dono da carta que outro controla
   *  (`card/donoDaCarta.ts`). Estável entre quadros em `ForgeMatch.tsx`. */
  nomesDosAssentos?: ReadonlyMap<PlayerId, string>
  /** Planeswalkers/batalhas escolhidos como defensor no ataque (`modoCombate.ts`, `defensoresEscolhidos`). */
  defensoresEscolhidos?: ReadonlyMap<ObjectId, DefensorEscolhido>
}

/**
 * `React.memo` de comparador PADRÃO — o defeito medido é 25 redesenhos por
 * segundo mesmo com a mesa parada; a saída é fazer `cards` chegar com a MESMA
 * referência de array nesses quadros. Isso é trabalho de `matchState.ts::
 * stableList` (roda uma vez, no topo, por assento), não deste componente —
 * duplicar a comparação de conteúdo aqui, por assento, a cada quadro, custaria
 * o mesmo que redesenhar. Os demais props (`width`/`height` de `AutoSize`,
 * `mirror`, `maxStackDepth`, `grouping`) já são primitivos, e `onFocus`/
 * `choiceLinks`/`onCardChoice` já têm identidade estável em `ForgeMatch.tsx`
 * (`useFocusStore`/`useMemo`/`useCallback`) — comparação rasa já basta.
 */
export const PlayArea = memo(function PlayArea({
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
  onFecharPicker,
  marcas,
  indisponiveis,
  nomesDosAssentos,
  defensoresEscolhidos,
}: PlayAreaProps): ReactElement {
  // O canto do comandante e dos selos (`Field.tsx`): nenhuma carta debaixo dele.
  const canto = useContext(CantoDoCampo)
  const result = useMemo(
    () => packPlayArea({ cards, width, height, mirror, maxStackDepth, grouping, canto }),
    [cards, width, height, mirror, maxStackDepth, grouping, canto],
  )
  const [visiveis, escondidas] = useMemo(() => {
    const v: PlacedCard[] = []
    const e: PlacedCard[] = []
    for (const placed of result.placed) (placed.hidden ? e : v).push(placed)
    return [v, e]
  }, [result])

  // Se nem a carta mínima coube (`isMinimalSize` em `playArea.ts`),
  // `contentHeight` passa de `height` e a mesa precisa rolar na vertical em
  // vez de cortar cartas — nunca encolher o canvas abaixo do que foi medido.
  const canvasHeight = Math.max(height, result.contentHeight)

  return (
    <div className={clsx('forgePlayArea', className)} style={{ width, height }}>
      <div className="forgePlayArea__canvas" style={{ width, height: canvasHeight }}>
        {/* Carta escondida na pilha (além de `maxStackDepth`) vira caixa vazia,
            sem `CardFace` nem animação, e FORA do `AnimatePresence`: lá dentro
            cada uma ganhava dois embrulhos do motion que redesenham a cada
            mudança do campo. Ao subir para a frente ela entra como qualquer
            carta nova. */}
        {escondidas.map((placed) => (
          <CartaEscondidaNaPilha key={placed.card.id} placed={placed} />
        ))}
        <AnimatePresence>
          {visiveis.map((placed) => {
            // Texto e descrição chegam como duas strings, não como o objeto:
            // `CardFace` compara props por referência, e o objeto seria novo a
            // cada desenho da mesa.
            const escolha = seloDaEscolha(placed.card, nomesDosAssentos)
            return (
              <CardPanel
                key={placed.card.id}
                placed={placed}
                choiceOptions={choiceLinks?.get(placed.card.id)}
                pickerOpen={pickerCardId === placed.card.id}
                onCardChoice={onCardChoice}
                onFocus={onFocus}
                onFecharPicker={onFecharPicker}
                marca={marcas?.get(placed.card.id)}
                indisponivel={indisponiveis?.get(placed.card.id)}
                nomeDoDono={nomeDoSeloDeDono(placed.card, nomesDosAssentos)}
                estado={estadoNaMesa(placed.card, nomesDosAssentos)}
                defensorEscolhido={defensoresEscolhidos?.get(placed.card.id)}
                escolha={escolha?.texto}
                descricaoDaEscolha={escolha?.descricao}
              />
            )
          })}
        </AnimatePresence>
      </div>
    </div>
  )
})
