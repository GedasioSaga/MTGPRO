import { clsx } from 'clsx'
import type { CSSProperties, ReactElement } from 'react'
import { descreverCores, normalizarCores } from './contas'

export interface PontosDeManaProps {
  /** `"RG"`, `["G", "R"]` ou a saída de `colorsFromMask`. Ordem e repetição não importam. */
  cores: string | readonly string[]
  /** Diâmetro em px. Padrão 10. */
  tamanho?: number
  /** Texto para leitor de tela. Padrão: "Cores: vermelho e verde". */
  rotulo?: string
  /**
   * Escreve a letra (W, U, B, R, G, C) dentro de cada bolinha, para quem não
   * distingue as cores. Pede `tamanho` de 14 px ou mais. Padrão `false`.
   */
  comLetra?: boolean
  className?: string
}

/**
 * Identidade de cor em bolinhas, na ordem WUBRG. Sem cor nenhuma não desenha
 * nada; só incolor desenha uma bolinha cinza.
 */
export function PontosDeMana({
  cores,
  tamanho = 10,
  rotulo,
  comLetra = false,
  className,
}: PontosDeManaProps): ReactElement | null {
  const lista = normalizarCores(cores)
  if (lista.length === 0) return null
  const estilo = { '--mod-mana-tam': `${tamanho}px` } as CSSProperties
  return (
    <span
      role="img"
      aria-label={rotulo ?? descreverCores(lista)}
      className={clsx('mod-mana', comLetra && 'mod-mana--letra', className)}
      style={estilo}
    >
      {lista.map((cor) => (
        <span key={cor} className={`mod-mana__ponto mod-mana__ponto--${cor.toLowerCase()}`}>
          {comLetra ? cor : null}
        </span>
      ))}
    </span>
  )
}
