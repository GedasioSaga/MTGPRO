/**
 * A pilha de mágicas e habilidades (`VStack.java:160-192`).
 *
 * Lista vertical rolável, um item por `view.stack`: miniatura 50x70 da carta-
 * fonte à esquerda, texto do efeito à direita. Vazia, uma frase curta e
 * apagada no meio do painel — nada de estado ilustrado inventado, mas também
 * não um retângulo mudo que parece painel quebrado.
 *
 * `view.stack[0]` é o item que resolve primeiro (topo real da pilha); a lista
 * é desenhada nessa mesma ordem, de cima para baixo, que é como o Forge
 * também lê `MagicStack` (LIFO com o topo na cabeça da lista).
 */

import type { ReactElement } from 'react'
import { AnimatePresence, motion } from 'motion/react'
import { useMovimentoReduzido } from '../../../design/moderno'
import { EASE } from '../../../fx/fxMotion'
import { TextoComSimbolos } from '../../card/TextoComSimbolos'
import { CardFace } from '../play/CardFace'
import type { CardView, StackItemView } from '../../../types/protocol'
import type { PanelProps } from '../types'
import './panels.css'

/**
 * O brilho de resolução: o item que sai da pilha pisca em ciano antes de
 * sumir. Só OPACIDADE de uma camada (`.forgeStack__brilho`) — antes era uma
 * `box-shadow` animada quadro a quadro, que a regra da mesa proíbe.
 */
const BRILHO_SAIDA = {
  opacity: [0, 1, 0],
  transition: { duration: 0.18, times: [0, 0.35, 1], ease: EASE.out },
}

export function StackPanel({ match, onFocus }: PanelProps): ReactElement {
  const vazia = match.view.stack.length === 0

  return (
    <div className="forgePanel forgeStack">
      <div className="forgeStack__list">
        {/* Modo padrão, não `popLayout`: o item que resolve fica no lugar
            enquanto pisca, em vez de ser arrancado da lista no primeiro
            quadro — o piscar é a única pista de QUAL item resolveu. */}
        <AnimatePresence initial={false}>
          {match.view.stack.map((item) => (
            <StackRow key={item.id} item={item} source={match.byId[item.sourceCard]} onFocus={onFocus} />
          ))}
        </AnimatePresence>
      </div>
      {vazia ? <p className="forgePanel__empty forgeStack__vazia">Pilha vazia</p> : null}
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
  const reduceMotion = useMovimentoReduzido()

  return (
    <motion.div
      // Só a POSIÇÃO anima (FLIP por transform): os vizinhos deslizam quando
      // um item entra ou sai. Antes animava `height` de 0 a auto, que refaz
      // layout a cada quadro.
      layout={reduceMotion ? false : 'position'}
      initial={{ opacity: 0 }}
      animate={{ opacity: 1 }}
      exit={{
        opacity: 0,
        transition: reduceMotion
          ? { duration: 0.1, ease: EASE.out }
          : { duration: 0.12, delay: 0.06, ease: EASE.out },
      }}
      transition={{ duration: reduceMotion ? 0.1 : 0.15, ease: EASE.out }}
      className="forgeStack__item"
      onMouseEnter={() => onFocus(source ?? null)}
      onMouseLeave={() => onFocus(null)}
    >
      {reduceMotion ? null : (
        <motion.span
          className="forgeStack__brilho"
          aria-hidden="true"
          initial={false}
          animate={{ opacity: 0 }}
          exit={BRILHO_SAIDA}
        />
      )}
      {/* `data-stack-id` é a âncora de onde sai a seta de alvo do item
          (`board/TargetArrows.tsx`). Sem ela a seta de mágica não tinha
          ponto de partida na mesa do Forge e nunca era desenhada. */}
      <div className="forgeThumb" data-stack-id={item.id}>
        {source !== undefined ? (
          <CardFace card={source} size="micro" fill />
        ) : (
          // O item ainda referencia um objeto que já saiu de `byId` — janela
          // curta entre o evento de resolução e o próximo `GameView`. Sem
          // arte para mostrar, o nome já identifica o item.
          <div className="forgeThumb--placeholder">{item.name}</div>
        )}
      </div>
      <p className="forgeStack__text">
        <TextoComSimbolos texto={item.text} />
      </p>
    </motion.div>
  )
}
