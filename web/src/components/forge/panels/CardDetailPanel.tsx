/**
 * O detalhe textual da carta em foco (`VDetail.java`).
 *
 * Nome com os símbolos de mana à direita, linha de tipo, código de coleção
 * entre colchetes mais etiqueta de raridade, e o texto de oráculo em
 * parágrafos — ver `docs/ref/forge/_crop-card-detail.png`.
 *
 * A troca de carta em foco faz crossfade (pedido explícito da tarefa,
 * "não um corte"): `AnimatePresence` sobrepõe a saída da carta antiga com a
 * entrada da nova, em vez de um `key` trocando sem transição.
 *
 * "Clicar vira a carta quando ela tem duas faces" (VDetail): `CardView`
 * (`types/protocol.ts`) não carrega uma segunda face — o motor ainda não
 * serializa isso para a UI. Fabricar um verso aqui seria inventar dado que
 * não existe. O painel emite `onFlip` no clique; o efeito real (mostrar a
 * outra face) fica para quando o protocolo carregar essa informação.
 *
 * A carta em foco vem de `useFocusStore` (`forge/focusStore.ts`), não de
 * `match` — este painel é UM dos dois lugares da tela que precisa saber qual
 * carta está em foco (o outro é `CardPicturePanel`), e é por isso que ele
 * assina o store diretamente em vez de receber `match.focused`: assinar aqui
 * é o que faz só este painel (e não a tela inteira) re-renderizar a cada
 * hover. Ver o comentário grande em `focusStore.ts`.
 */

import { useMemo } from 'react'
import type { ReactElement } from 'react'
import { AnimatePresence, motion } from 'motion/react'
import { useMovimentoReduzido } from '../../../design/moderno'
import { EASE } from '../../../fx/fxMotion'
import { ManaCost } from '../../card/ManaCost'
import { donoAlheio, nomeNaMesa, textoDeControle } from '../../card/donoDaCarta'
import { TextoComSimbolos } from '../../card/TextoComSimbolos'
import type { CardView } from '../../../types/protocol'
import { useFocusStore } from '../focusStore'
import { defaultFocus } from '../matchState'
import type { PanelProps } from '../types'
import './panels.css'

export interface CardDetailPanelProps extends PanelProps {
  /** Emitido no clique quando a carta em foco tem duas faces. Ver nota acima
   *  sobre por que este painel não desenha a segunda face sozinho. */
  onFlip?: (card: CardView) => void
}

export function CardDetailPanel({ match, onFlip }: CardDetailPanelProps): ReactElement {
  const reduceMotion = useMovimentoReduzido()
  const focused = useFocusStore((s) => s.focused)
  // Sem cursor sobre carta nenhuma, mostra o que importa agora em vez de
  // "nada em foco" — ver o comentário grande em `defaultFocus`.
  const fallback = useMemo(() => defaultFocus(match.view, match.byId), [match.view, match.byId])
  const card = focused ?? fallback

  return (
    <div className="forgePanel forgeDetail">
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
            className="forgeDetail__face"
            initial={{ opacity: 0 }}
            animate={{ opacity: 1 }}
            exit={{ opacity: 0 }}
            transition={{ duration: reduceMotion ? 0.1 : 0.18, ease: EASE.out }}
            onClick={() => onFlip?.(card)}
          >
            <div className="forgeDetail__nameRow">
              <span>{card.name ?? 'Carta oculta'}</span>
              <ManaCost cost={card.manaCost} size="1.1em" />
            </div>

            {card.typeLine !== null ? <p className="forgeDetail__type">{card.typeLine}</p> : null}

            {/* Só quando diverge: no caso comum, de quem é a carta já se vê pelo campo onde ela está. */}
            {donoAlheio(card) !== null ? (
              <p className="forgeDetail__controle">{textoDeControle(card, (id) => nomeNaMesa(match.seats, id))}</p>
            ) : null}

            <div className="forgeDetail__metaRow">
              <span>
                {card.setCode !== null ? <span className="forgeDetail__setCode">[{card.setCode}]</span> : null}
              </span>
              {card.rarity !== null ? (
                <span className="forgeDetail__rarity">{card.rarity.toUpperCase()}</span>
              ) : null}
            </div>

            <div className="forgeDetail__text">
              {oracleParagraphs(card.oracleText).map((paragraph, index) => (
                <p key={index}>
                  <TextoComSimbolos texto={paragraph} />
                </p>
              ))}
            </div>
          </motion.div>
        )}
      </AnimatePresence>
    </div>
  )
}

function oracleParagraphs(oracleText: string | null): string[] {
  if (oracleText === null) return []
  return oracleText.split('\n').filter((line) => line.trim().length > 0)
}
