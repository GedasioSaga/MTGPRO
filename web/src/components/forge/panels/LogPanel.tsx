/**
 * O log da partida (`GameLogPanel.java:149-232`).
 *
 * Diferente de `hud/GameLog.tsx` — que reconstrói o histórico observando o
 * stream de `MatchEvent` para ganhar ícone por tipo —, este painel é a leitura
 * LITERAL do que o Forge desenha: uma linha por `view.logTail[i]`, zebra
 * alternando `SKIN.ZEBRA` e um tom mais escuro medido no screenshot, entrada
 * de turno em negrito, e miniatura embutida quando a linha cita uma carta
 * (`GameLogPanel.java:203-205`).
 *
 * "Cita uma carta" aqui significa citar pelo IDENTIFICADOR — o motor grava a
 * linha com `"Nome da Carta (123)"`, e `123` é o `ObjectId` real. Casar por
 * NOME seria arriscado (duas cópias de "Mountain" têm nomes iguais e ids
 * diferentes); casar pelo id que já está no texto é exato e é o mesmo dado
 * que o resto da tela já indexa em `match.byId`.
 */

import type { CSSProperties, ReactElement } from 'react'
import { useEffect, useMemo, useRef } from 'react'
import { motion, useReducedMotion } from 'motion/react'
import { EASE } from '../../../fx/fxMotion'
import { CardFace } from '../play/CardFace'
import { SKIN, FONT_SIZE, FORGE_FONT_STACK } from '../skin'
import type { PanelProps } from '../types'
import './panels.css'

/** Medido em `docs/ref/forge/interface-overview.png`: o tom escuro da zebra
 *  do log, mais fundo que `SKIN.ZEBRA` (#213D49). Não está em `skin.ts`
 *  porque o levantamento de cor daquele arquivo cobriu só as 16 entradas do
 *  enum `FSkin.Colors` — a zebra alternada é decisão de layout do painel de
 *  log, não uma cor do skin em si. */
const ZEBRA_DARK_CSS = 'rgb(23 42 51)'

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
  const chrome: CSSProperties = {
    background: SKIN.THEME.css,
    color: SKIN.TEXT.css,
    fontFamily: FORGE_FONT_STACK,
    fontSize: FONT_SIZE.default,
  }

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

  return (
    <div className="forgePanel forgeLog" style={chrome}>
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
  const reduceMotion = useReducedMotion() === true
  const cardId = useMemo(() => referencedCardId(line, byId), [line, byId])
  const card = cardId !== null ? byId[cardId] : undefined
  const bold = isTurnLine(line)
  const rowStyle: CSSProperties = {
    background: index % 2 === 0 ? SKIN.ZEBRA.css : ZEBRA_DARK_CSS,
  }

  const content = (
    <div
      className={bold ? 'forgeLog__row forgeLog__row--turn' : 'forgeLog__row'}
      style={rowStyle}
      onMouseEnter={() => (card !== undefined ? onFocus(card) : undefined)}
      onMouseLeave={() => (card !== undefined ? onFocus(null) : undefined)}
    >
      {card !== undefined ? (
        <div className="forgeThumb">
          <CardFace card={card} size="micro" fill />
        </div>
      ) : null}
      <span className="forgeLog__text">{line}</span>
    </div>
  )

  if (!animateIn) return content

  return (
    <motion.div
      initial={reduceMotion ? { opacity: 0 } : { opacity: 0, y: 10 }}
      animate={{ opacity: 1, y: 0 }}
      transition={{ duration: reduceMotion ? 0.1 : 0.18, ease: EASE.out }}
    >
      {content}
    </motion.div>
  )
}
