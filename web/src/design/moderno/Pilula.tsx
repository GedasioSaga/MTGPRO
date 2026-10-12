import { clsx } from 'clsx'
import type { HTMLAttributes, ReactElement } from 'react'

export type TomPilula = 'neutro' | 'ciano' | 'vitoria' | 'derrota' | 'sucesso'

export interface PilulaProps extends HTMLAttributes<HTMLSpanElement> {
  /** Padrão `neutro`. */
  tom?: TomPilula
  /**
   * Bolinha antes do texto. `true` pinta na cor do tom; uma string pinta na
   * cor dada (use token: `'var(--mod-mana-r)'`).
   */
  ponto?: boolean | string
}

/**
 * Pílula de leitura: contador, selo de Vitória/Derrota, "Você joga aqui",
 * "Prévia ao vivo". Não é botão — pílula clicável é um `<button>` com
 * `mod-pilula mod-pressionavel`.
 */
export function Pilula({
  tom = 'neutro',
  ponto = false,
  className,
  children,
  ...resto
}: PilulaProps): ReactElement {
  return (
    <span className={clsx('mod-pilula', tom !== 'neutro' && `mod-pilula--${tom}`, className)} {...resto}>
      {ponto !== false ? (
        <span
          className="mod-pilula__ponto"
          style={typeof ponto === 'string' ? { backgroundColor: ponto } : undefined}
          aria-hidden="true"
        />
      ) : null}
      {children}
    </span>
  )
}
