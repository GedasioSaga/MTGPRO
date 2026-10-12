import { clsx } from 'clsx'
import { useEffect, useMemo, useState } from 'react'
import type { ReactElement } from 'react'
import { usePreferenciasStore } from '../../state/preferenciasStore'
import { estiloDaBrasa, gerarBrasas } from './contas'
import { useMovimentoReduzido } from './useMovimentoReduzido'

export interface BrasasProps {
  /** Quantas brasas no céu. Padrão 26, teto 80. */
  quantidade?: number
  /** Mesma semente, mesmo céu — duas telas com sementes diferentes não se repetem. */
  semente?: number
  className?: string
}

/**
 * Brasas subindo devagar, em CSS puro.
 *
 * Cada brasa é uma coluna com a altura da camada, nascendo logo abaixo dela, e
 * sobe com `transform` numa animação CSS: nada de `requestAnimationFrame`,
 * nada de canvas, nenhum quadro de JS. As posições saem de `gerarBrasas`, com
 * semente, então re-renderizar não embaralha o céu.
 *
 * Fora do DOM — e portanto de graça — quando a preferência "Partículas e
 * brasas" está desligada ou quando há movimento reduzido. Pausam com a aba
 * oculta. Mesmo posicionamento de `FundoAurora`: filho de `.mod-tela`,
 * `z-index: -1`; depois da aurora no JSX para ficar por cima dela.
 */
export function Brasas({ quantidade = 26, semente = 7, className }: BrasasProps): ReactElement | null {
  const reduzido = useMovimentoReduzido()
  const ligadas = usePreferenciasStore((s) => s.particulas)
  const ativo = ligadas && !reduzido
  const brasas = useMemo(() => gerarBrasas(quantidade, semente), [quantidade, semente])
  const [oculta, setOculta] = useState(() => document.hidden)

  useEffect(() => {
    if (!ativo) return
    function aoMudar(): void {
      setOculta(document.hidden)
    }
    aoMudar()
    document.addEventListener('visibilitychange', aoMudar)
    return () => document.removeEventListener('visibilitychange', aoMudar)
  }, [ativo])

  if (!ativo) return null

  return (
    <div
      className={clsx('mod-brasas', className)}
      data-pausado={oculta ? '' : undefined}
      aria-hidden="true"
    >
      {brasas.map((brasa, i) => (
        // A lista é fixa para a semente: o índice É a identidade da brasa.
        <span key={i} className="mod-brasas__coluna" style={estiloDaBrasa(brasa)}>
          <span className="mod-brasas__ponto" />
        </span>
      ))}
    </div>
  )
}
