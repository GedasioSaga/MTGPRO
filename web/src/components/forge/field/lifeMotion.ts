/**
 * Movimento do número de vida — separado de `Field.tsx` porque nenhuma das
 * duas funções aqui desenha nada; elas só decidem QUAL número mostrar e QUAL
 * pulso disparar a cada quadro, o que é testável sem montar componente.
 */

import { useEffect, useRef, useState } from 'react'
import { useMotionValue, useMotionValueEvent, useSpring } from 'motion/react'

/**
 * Conta a vida de um valor para o outro em vez de cortar direto — é a única
 * diferença deliberada do Forge original (pedida explicitamente: "movimento
 * mais fluido e bonito").
 *
 * Com `useReducedMotion` ligado, devolve o valor final direto: nada de
 * `jump()` no motion value só para manter subscriber consistente, porque o
 * `display` interno é ignorado no retorno.
 */
export function useAnimatedLife(life: number, reduced: boolean): number {
  const target = useMotionValue(life)
  const spring = useSpring(target, { stiffness: 260, damping: 30, mass: 0.9 })
  const [display, setDisplay] = useState(life)

  useEffect(() => {
    if (reduced) {
      target.jump(life)
    } else {
      target.set(life)
    }
  }, [life, reduced, target])

  useMotionValueEvent(spring, 'change', (latest) => setDisplay(Math.round(latest)))

  return reduced ? life : display
}

export type LifeFlash = 'gain' | 'loss' | null

/** Duração do pulso de cor — dentro da faixa 120-220ms pedida na especificação. */
const FLASH_MS = 200

/**
 * Pulso curto quando a vida muda: vermelho ao perder, verde-água ao ganhar.
 * Com movimento reduzido nunca dispara — o corte já é seco por si só.
 */
export function useLifeFlash(life: number, reduced: boolean): LifeFlash {
  const prevRef = useRef(life)
  const [flash, setFlash] = useState<LifeFlash>(null)

  useEffect(() => {
    const prev = prevRef.current
    prevRef.current = life
    if (reduced || life === prev) return
    setFlash(life > prev ? 'gain' : 'loss')
    const timer = window.setTimeout(() => setFlash(null), FLASH_MS)
    return () => window.clearTimeout(timer)
  }, [life, reduced])

  return flash
}
