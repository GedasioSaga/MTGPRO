import { clsx } from 'clsx'
import { motion, useTransform } from 'motion/react'
import type { CSSProperties, ReactElement } from 'react'
import { deslocamentoParallax, limitar } from './contas'
import { useMovimentoReduzido } from './useMovimentoReduzido'
import { useParallaxPonteiro } from './useParallaxPonteiro'

/** Quanto as manchas andam no extremo do parallax, ao contrário do ponteiro. */
const PROFUNDIDADE_PX = -28

/** Uma mancha por cor de mana; posição, tamanho e ciclo moram no CSS. */
const MANCHAS = ['w', 'u', 'b', 'r', 'g'] as const

export interface FundoAuroraProps {
  /**
   * 0 a 1; multiplica a opacidade das manchas. `1` é o menu. Tela de trabalho
   * (configurações, editor) fica bem em torno de `0.6`.
   */
  intensidade?: number
  /** As manchas seguem o ponteiro com mola, no sentido contrário. */
  parallax?: boolean
  className?: string
}

/**
 * Fundo vivo procedural: aurora escura com as cinco cores de mana.
 *
 * Cinco gradientes radiais derivando em ciclos de 46–64 s, só `transform`, em
 * animação CSS — roda fora da thread principal e não disputa quadro com a
 * tela. Nunca uma imagem esticada.
 *
 * Coloque como filho de `.mod-tela` (ou de qualquer contêiner com
 * `isolation: isolate`): ela preenche com `inset: 0` e fica em `z-index: -1`,
 * atrás do conteúdo, sem ninguém precisar de z-index.
 *
 * Movimento reduzido: as manchas param onde estão (a cor continua, o movimento
 * não) e o parallax não é ligado.
 */
export function FundoAurora({
  intensidade = 1,
  parallax = false,
  className,
}: FundoAuroraProps): ReactElement {
  const reduzido = useMovimentoReduzido()
  const { x, y } = useParallaxPonteiro({ ativo: parallax })
  const transform = useTransform(
    () =>
      `translate3d(${deslocamentoParallax(x.get(), PROFUNDIDADE_PX)}px, ${deslocamentoParallax(y.get(), PROFUNDIDADE_PX)}px, 0)`,
  )
  const estilo = { '--aurora-intensidade': String(limitar(intensidade, 0, 1)) } as CSSProperties

  return (
    <div
      className={clsx('mod-aurora', className)}
      style={estilo}
      data-parado={reduzido ? '' : undefined}
      aria-hidden="true"
    >
      <motion.div className="mod-aurora__camada" style={{ transform }}>
        {MANCHAS.map((cor) => (
          <span key={cor} className={`mod-aurora__mancha mod-aurora__mancha--${cor}`} />
        ))}
      </motion.div>
      <span className="mod-aurora__veu" />
      <span className="mod-aurora__grao" />
    </div>
  )
}
