/**
 * A imagem grande da carta em foco (`VPicture.java`).
 *
 * Centralizada, preenchendo o painel menos 6px de respiro. Clique vira; roda
 * do mouse amplia. Reaproveita `forge/play/CardFace` — a carta impressa de
 * verdade, com fallback pra carta montada enquanto a imagem não chega — em
 * vez de desenhar arte própria; é o caso onde essa troca mais rende, porque
 * é a carta GRANDE.
 *
 * A caixa de 5:7 dentro do painel usa `container-type: size` +
 * `min(100%, 100cqh * 5/7)` (`panels.css`) para escolher a maior largura que
 * ainda cabe nas duas dimensões — sem isso `CardFace` com `fill` (que
 * preenche 100%x100% do pai sem olhar para a proporção) esticaria fora de
 * 5:7 sempre que o painel não for, ele mesmo, um retângulo 5:7.
 *
 * Sobre "clicar vira quando tem duas faces": mesma limitação de dado que
 * `CardDetailPanel.tsx` documenta — `CardView` não carrega uma segunda face,
 * então o painel emite `onFlip` em vez de fabricar um verso.
 *
 * A carta em foco vem de `useFocusStore` (`forge/focusStore.ts`), não de
 * `match` — mesmo motivo de `CardDetailPanel.tsx`: assinar o store aqui é o
 * que faz só este painel re-renderizar a cada hover, em vez da tela inteira.
 */

import type { ReactElement, WheelEvent as ReactWheelEvent } from 'react'
import { useCallback, useEffect, useMemo, useRef, useState } from 'react'
import { AnimatePresence, motion } from 'motion/react'
import { useMovimentoReduzido } from '../../../design/moderno'
import { EASE } from '../../../fx/fxMotion'
import { CardFace } from '../play/CardFace'
import type { CardView } from '../../../types/protocol'
import { useFocusStore } from '../focusStore'
import { defaultFocus } from '../matchState'
import type { PanelProps } from '../types'
import { zoomAposRedimensionar, zoomAposRoda } from './zoomDaCarta'
import './panels.css'

export interface CardPicturePanelProps extends PanelProps {
  /** Emitido no clique quando a carta em foco tem duas faces. Ver nota do
   *  arquivo sobre por que este painel não desenha a segunda face sozinho. */
  onFlip?: (card: CardView) => void
}

export function CardPicturePanel({ match, onFlip }: CardPicturePanelProps): ReactElement {
  const reduceMotion = useMovimentoReduzido()
  /** O palco da carta em foco agora — o mais novo, não o que está saindo. */
  const stageRef = useRef<HTMLDivElement | null>(null)
  const focused = useFocusStore((s) => s.focused)
  // Sem cursor sobre carta nenhuma, mostra o que importa agora em vez de
  // "nada em foco" — ver o comentário grande em `defaultFocus`.
  const fallback = useMemo(() => defaultFocus(match.view, match.byId), [match.view, match.byId])
  const card = focused ?? fallback
  const [zoom, setZoom] = useState(1)

  // Zoom é por carta: trocar o foco sem resetar deixaria a próxima carta
  // nascendo do tamanho que a anterior tinha quando o mouse saiu de cima.
  useEffect(() => {
    setZoom(1)
  }, [card?.id])

  // Um registro POR PALCO, e não o ref de objeto direto no `motion.div`: com
  // `AnimatePresence` o palco da carta nova monta antes de o da antiga acabar
  // de sair, e a desmontagem tardia da antiga zerava o ref compartilhado — a
  // roda passava a ler largura 0 e o zoom travava em 1 depois da primeira
  // troca de carta. Cada palco só limpa o ref se ainda for ele ali.
  //
  // O observador mora no mesmo registro: alargar o painel com a carta
  // ampliada refaz o teto nativo na hora, sem esperar a roda girar de novo.
  const registrarPalco = useCallback((no: HTMLDivElement | null): (() => void) | undefined => {
    if (no === null) return undefined
    stageRef.current = no
    const observador = new ResizeObserver(() => {
      if (stageRef.current !== no) return
      setZoom((atual) => zoomAposRedimensionar(atual, no.offsetWidth))
    })
    observador.observe(no)
    return () => {
      observador.disconnect()
      if (stageRef.current === no) stageRef.current = null
    }
  }, [])

  function handleWheel(event: ReactWheelEvent<HTMLDivElement>): void {
    if (card === null) return
    event.preventDefault()
    // `offsetWidth` é a largura de LAYOUT, sem o zoom aplicado: é a base de
    // que o teto nativo (`zoomDaCarta.ts`) precisa. Lida antes do
    // `setZoom`, porque o atualizador roda depois e o evento já terá passado.
    const larguraBase = stageRef.current?.offsetWidth ?? 0
    const deltaY = event.deltaY
    setZoom((current) => zoomAposRoda(current, deltaY, larguraBase))
  }

  return (
    <div className="forgePanel forgePicture" onWheel={handleWheel}>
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
          // Zoom por `transform` em string inteira (acelerado no compositor).
          // Com movimento reduzido o zoom continua valendo — só deixa de
          // deslizar até o valor novo.
          <motion.div
            key={card.id}
            ref={registrarPalco}
            className="forgePicture__stage"
            initial={{ opacity: 0 }}
            animate={{ opacity: 1, transform: `scale(${zoom})` }}
            exit={{ opacity: 0 }}
            transition={{ duration: reduceMotion ? 0 : 0.16, ease: EASE.out }}
            onClick={() => onFlip?.(card)}
          >
            <CardFace card={card} size="large" fill detailOnHover={false} />
          </motion.div>
        )}
      </AnimatePresence>
    </div>
  )
}
