import { useEffect } from 'react'
import { useSpring } from 'motion/react'
import type { MotionValue, SpringOptions } from 'motion/react'
import { normalizarPonteiro } from './contas'
import { useMovimentoReduzido } from './useMovimentoReduzido'

/**
 * Mola sem ultrapassagem (amortecimento acima do crítico): o fundo alcança o
 * ponteiro em ~300 ms e assenta sem balançar. Balanço em plano de fundo lê
 * como tontura, não como vida.
 */
export const MOLA_PARALLAX: SpringOptions = { stiffness: 60, damping: 20, mass: 1 }

export interface OpcoesParallax {
  /** `false` desliga sem desmontar quem usa. Padrão `true`. */
  ativo?: boolean
  /** Passe uma CONSTANTE de módulo: objeto novo a cada render recria a mola. */
  mola?: SpringOptions
}

export interface Parallax {
  /** Posição do ponteiro em `[-1, 1]`, já com mola. Centro da janela = 0. */
  x: MotionValue<number>
  y: MotionValue<number>
  /** Se está de fato ouvindo o ponteiro (ativo, sem movimento reduzido). */
  ligado: boolean
}

/**
 * Parallax pelo ponteiro, com mola.
 *
 * Um ouvinte na janela e dois valores de `motion`: nada re-renderiza quando o
 * ponteiro anda. Quem consome monta o próprio `transform` com `useTransform`
 * (string inteira, que o compositor acelera) e escolhe a profundidade com
 * `deslocamentoParallax`.
 *
 * Só mouse: no toque o "ponteiro" pula de um dedo para outro e o fundo daria
 * saltos. Com movimento reduzido nada é anexado e os valores ficam em zero.
 * Quando o ponteiro sai da janela, o plano volta ao centro devagar.
 */
export function useParallaxPonteiro({
  ativo = true,
  mola = MOLA_PARALLAX,
}: OpcoesParallax = {}): Parallax {
  const reduzido = useMovimentoReduzido()
  const x = useSpring(0, mola)
  const y = useSpring(0, mola)
  const ligado = ativo && !reduzido

  useEffect(() => {
    if (!ligado) {
      x.jump(0)
      y.jump(0)
      return
    }
    if (!window.matchMedia('(hover: hover) and (pointer: fine)').matches) return

    function aoMover(evento: PointerEvent): void {
      if (evento.pointerType !== 'mouse') return
      const p = normalizarPonteiro(
        evento.clientX,
        evento.clientY,
        window.innerWidth,
        window.innerHeight,
      )
      x.set(p.x)
      y.set(p.y)
    }

    // `relatedTarget` nulo: o ponteiro saiu da janela, não de um elemento.
    function aoSair(evento: PointerEvent): void {
      if (evento.relatedTarget !== null) return
      x.set(0)
      y.set(0)
    }

    window.addEventListener('pointermove', aoMover, { passive: true })
    window.addEventListener('pointerout', aoSair, { passive: true })
    return () => {
      window.removeEventListener('pointermove', aoMover)
      window.removeEventListener('pointerout', aoSair)
    }
  }, [ligado, x, y])

  return { x, y, ligado }
}
