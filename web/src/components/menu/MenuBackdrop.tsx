import { useEffect, useRef } from 'react'
import type { ReactElement } from 'react'
import { BolasPlate } from './BolasPlate'

/**
 * A cena atrás do menu: os três planos de arte, a cunha de sombra, a névoa, o
 * grão e a vinheta.
 *
 * Dono do paralaxe, e dono sozinho: UM `pointermove`, UM `requestAnimationFrame`
 * e duas `setProperty` num único elemento. Os planos leem `--px`/`--py` por
 * herança e cada um aplica a própria profundidade, então o quadro custa três
 * transforms de compositor e zero layout.
 *
 * A cunha NÃO entra nesse jogo. Ela é garantia de legibilidade, não estética: se
 * dessincronizasse do texto por um quadro, o piso de contraste da coluna cairia
 * junto.
 */

/** Assentamento exponencial: ~180ms para o olhar alcançar o ponteiro. */
const LERP = 0.12
/** Abaixo disso o movimento não é mais visível e o laço para. */
const EPSILON = 0.0004

export interface MenuBackdropProps {
  /** Com movimento reduzido nada é ANEXADO — não basta zerar o efeito. */
  reduced: boolean
}

export function MenuBackdrop({ reduced }: MenuBackdropProps): ReactElement {
  const rootRef = useRef<HTMLDivElement | null>(null)

  useEffect(() => {
    if (reduced || rootRef.current === null) return
    const root: HTMLDivElement = rootRef.current

    let targetX = 0
    let targetY = 0
    let x = 0
    let y = 0
    let frame: number | null = null

    const schedule = (): void => {
      if (frame === null) frame = requestAnimationFrame(tick)
    }

    function tick(): void {
      frame = null
      x += (targetX - x) * LERP
      y += (targetY - y) * LERP
      root.style.setProperty('--px', x.toFixed(4))
      root.style.setProperty('--py', y.toFixed(4))
      if (Math.abs(targetX - x) > EPSILON || Math.abs(targetY - y) > EPSILON) schedule()
    }

    const onMove = (event: PointerEvent): void => {
      targetX = event.clientX / window.innerWidth - 0.5
      targetY = event.clientY / window.innerHeight - 0.5
      schedule()
    }

    window.addEventListener('pointermove', onMove, { passive: true })
    return () => {
      window.removeEventListener('pointermove', onMove)
      if (frame !== null) cancelAnimationFrame(frame)
    }
  }, [reduced])

  return (
    <div className="menu-backdrop" ref={rootRef} aria-hidden="true">
      <BolasPlate />
      {/* Névoa dianteira: `radial-gradient` e não `blur()`. Gradiente já é macio
          e custa uma pintura, uma vez; desfoque custa por quadro. */}
      <span className="menu-mist" />
      {/* Grão ANTES da cunha: é ele que quebra o banding do gradiente
          quase-preto da cunha em 8 bits, e o que dá uma superfície só ao que a
          foto e ao que o desenho cobrem. O grão da arte é outro, mais forte e
          confinado a ela — ver `.menu-photo::after`. */}
      <span className="menu-grain" />
      <span className="menu-wedge" />
      <span className="menu-vignette" />
    </div>
  )
}
