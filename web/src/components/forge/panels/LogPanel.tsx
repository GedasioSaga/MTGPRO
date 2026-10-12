/**
 * O log da partida (`GameLogPanel.java:149-232`).
 *
 * Diferente de `hud/GameLog.tsx` — que reconstrói o histórico observando o
 * stream de `MatchEvent` para ganhar ícone por tipo —, este painel é a leitura
 * LITERAL do que o Forge desenha: uma linha por `view.logTail[i]`, zebra
 * alternada (na pele moderna, quase apagada — `.forgeLog__row--par`), entrada
 * de turno em destaque, e miniatura embutida quando a linha cita uma carta
 * (`GameLogPanel.java:203-205`).
 *
 * "Cita uma carta" aqui significa citar pelo IDENTIFICADOR — o motor grava a
 * linha com `"Nome da Carta (123)"`, e `123` é o `ObjectId` real. Casar por
 * NOME seria arriscado (duas cópias de "Mountain" têm nomes iguais e ids
 * diferentes); casar pelo id que já está no texto é exato e é o mesmo dado
 * que o resto da tela já indexa em `match.byId`.
 */

import type { ReactElement } from 'react'
import { useEffect, useMemo, useRef } from 'react'
import { clsx } from 'clsx'
import { motion } from 'motion/react'
import { useMovimentoReduzido } from '../../../design/moderno'
import { EASE } from '../../../fx/fxMotion'
import { TextoComSimbolos } from '../../card/TextoComSimbolos'
import { CardFace } from '../play/CardFace'
import type { PanelProps } from '../types'
import './panels.css'

/** `"Nome da carta (123)"` → captura o id, que é o que casamos contra
 *  `match.byId`. O nome pode conter apóstrofo e vírgula ("Sun's ...",
 *  "Goblin Token (200), Goblin Token (199)"), então o padrão não tenta
 *  validar o nome — só ancora no `(` `)` com dígitos dentro. */
const CARD_ID_REF = /\((\d+)\)/g

function referencedCardId(line: string, byId: PanelProps['match']['byId']): number | null {
  CARD_ID_REF.lastIndex = 0
  let found: RegExpExecArray | null
  while ((found = CARD_ID_REF.exec(line)) !== null) {
    const id = Number(found[1])
    if (byId[id] !== undefined) return id
  }
  return null
}

function isTurnLine(line: string): boolean {
  // `VLog.java:222-224` — entrada de início de turno em negrito.
  return /^Turn \d+/.test(line)
}

export function LogPanel({ match, onFocus }: PanelProps): ReactElement {
  const scrollRef = useRef<HTMLDivElement>(null)
  const logTail = match.view.logTail

  useEffect(() => {
    const el = scrollRef.current
    if (el === null) return
    el.scrollTo({ top: el.scrollHeight, behavior: 'smooth' })
    // `logTail` é a única dependência real: o motor manda um array novo a
    // cada `GameView`, então a referência já diz "mudou" sem precisar
    // decompor em length + última linha.
  }, [logTail])

  const lastIndex = logTail.length - 1

  if (logTail.length === 0) {
    return (
      <div className="forgePanel forgeLog">
        <p className="forgePanel__empty">O registro da partida aparece aqui.</p>
      </div>
    )
  }

  return (
    <div className="forgePanel forgeLog">
      <div className="forgeLog__list" ref={scrollRef}>
        {logTail.map((line, index) => (
          <LogRow
            // A última linha remonta a cada nova entrada (a chave muda com o
            // texto), o que dispara a animação de entrada abaixo sem precisar
            // de um `ref`/estado paralelo só para saber "isto é novo".
            key={index === lastIndex ? `tail-${logTail.length}-${line}` : `fixed-${index}`}
            line={line}
            index={index}
            animateIn={index === lastIndex}
            byId={match.byId}
            onFocus={onFocus}
          />
        ))}
      </div>
    </div>
  )
}

function LogRow({
  line,
  index,
  animateIn,
  byId,
  onFocus,
}: {
  line: string
  index: number
  animateIn: boolean
  byId: PanelProps['match']['byId']
  onFocus: PanelProps['onFocus']
}): ReactElement {
  const reduceMotion = useMovimentoReduzido()
  const cardId = useMemo(() => referencedCardId(line, byId), [line, byId])
  const card = cardId !== null ? byId[cardId] : undefined
  const bold = isTurnLine(line)

  const content = (
    <div
      className={clsx('forgeLog__row', index % 2 === 0 && 'forgeLog__row--par', bold && 'forgeLog__row--turn')}
      onMouseEnter={() => (card !== undefined ? onFocus(card) : undefined)}
      onMouseLeave={() => (card !== undefined ? onFocus(null) : undefined)}
    >
      {card !== undefined ? (
        <div className="forgeThumb">
          <CardFace card={card} size="micro" fill />
        </div>
      ) : null}
      <span className="forgeLog__text">
        {/* Sem itálico: no log, "(123)" é o id do objeto, não lembrete. */}
        <TextoComSimbolos texto={line} lembretes={false} />
      </span>
    </div>
  )

  if (!animateIn) return content

  // Linha nova sobe 8 px e acende. `transform` como string inteira: o motion
  // a acelera no compositor; `y` solto ele animaria pela thread principal.
  return (
    <motion.div
      initial={reduceMotion ? { opacity: 0 } : { opacity: 0, transform: 'translateY(8px)' }}
      animate={reduceMotion ? { opacity: 1 } : { opacity: 1, transform: 'translateY(0px)' }}
      transition={{ duration: reduceMotion ? 0.1 : 0.16, ease: EASE.out }}
    >
      {content}
    </motion.div>
  )
}
