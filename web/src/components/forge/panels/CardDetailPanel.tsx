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
 */

import type { CSSProperties, ReactElement } from 'react'
import { AnimatePresence, motion, useReducedMotion } from 'motion/react'
import { EASE } from '../../../fx/fxMotion'
import { ManaCost } from '../../card/ManaCost'
import type { CardView } from '../../../types/protocol'
import { SKIN, FONT_SIZE, FORGE_FONT_STACK } from '../skin'
import type { PanelProps } from '../types'
import './panels.css'

export interface CardDetailPanelProps extends PanelProps {
  /** Emitido no clique quando a carta em foco tem duas faces. Ver nota acima
   *  sobre por que este painel não desenha a segunda face sozinho. */
  onFlip?: (card: CardView) => void
}

export function CardDetailPanel({ match, onFlip }: CardDetailPanelProps): ReactElement {
  const reduceMotion = useReducedMotion() === true
  const card = match.focused

  const chrome: CSSProperties = {
    background: SKIN.THEME.css,
    color: SKIN.TEXT.css,
    fontFamily: FORGE_FONT_STACK,
    fontSize: FONT_SIZE.default,
  }

  return (
    <div className="forgePanel forgeDetail" style={chrome}>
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
                <p key={index}>{paragraph}</p>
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
