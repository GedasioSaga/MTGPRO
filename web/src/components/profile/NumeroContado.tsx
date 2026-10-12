import { animate, motion, useMotionValue, useTransform } from 'motion/react'
import { useEffect } from 'react'
import type { ReactElement } from 'react'
import { useMovimentoReduzido } from '../../design/moderno'
import {
  CURVA_SAIDA,
  DURACAO_CONTAGEM_PADRAO_MS,
  formatarNumeroContado,
  lerDuracaoMs,
} from './perfilVisual'

/**
 * Um número que conta de zero até o valor quando a tela abre.
 *
 * O texto é um `MotionValue` renderizado direto pelo `motion`: a contagem não
 * re-renderiza o React a cada quadro. A duração lê `--duration-slower` na raiz,
 * então a preferência "Ritmo da interface" vale aqui também.
 *
 * Leitor de tela ouve só o valor final (o texto animado é `aria-hidden`).
 * Movimento reduzido: o número já nasce no valor, sem contar.
 */

export interface NumeroContadoProps {
  valor: number
  /** 0 para inteiro, 1 para uma casa com vírgula (turnos médios). */
  casas?: 0 | 1
  sufixo?: string
  /** Começa junto com a entrada em cascata do cartão. */
  atrasoMs?: number
  className?: string
}

export function NumeroContado({
  valor,
  casas = 0,
  sufixo = '',
  atrasoMs = 0,
  className,
}: NumeroContadoProps): ReactElement {
  const reduzido = useMovimentoReduzido()
  const contagem = useMotionValue(reduzido ? valor : 0)
  const texto = useTransform(contagem, (v) => formatarNumeroContado(v, casas, sufixo))

  useEffect(() => {
    if (reduzido || valor <= 0) {
      contagem.set(valor)
      return
    }
    contagem.set(0)
    const duracaoMs = lerDuracaoMs(
      getComputedStyle(document.documentElement).getPropertyValue('--duration-slower'),
      DURACAO_CONTAGEM_PADRAO_MS,
    )
    const controle = animate(contagem, valor, {
      duration: duracaoMs / 1000,
      delay: atrasoMs / 1000,
      ease: CURVA_SAIDA,
    })
    return () => controle.stop()
  }, [contagem, valor, reduzido, atrasoMs])

  return (
    <span className={className}>
      <motion.span aria-hidden="true">{texto}</motion.span>
      <span className="sr-only">{formatarNumeroContado(valor, casas, sufixo)}</span>
    </span>
  )
}
