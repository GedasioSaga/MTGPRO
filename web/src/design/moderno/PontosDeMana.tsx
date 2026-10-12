import { clsx } from 'clsx'
import type { ReactElement } from 'react'
import { ManaSymbol } from '../../components/card/ManaCost'
import type { ManaToken } from '../../components/card/cardVisuals'
import { descreverCores, normalizarCores } from './contas'
import type { CorDeMana } from './contas'

export interface PontosDeManaProps {
  /** `"RG"`, `["G", "R"]` ou a saída de `colorsFromMask`. Ordem e repetição não importam. */
  cores: string | readonly string[]
  /** Diâmetro em px. Padrão 10. */
  tamanho?: number
  /** Texto para leitor de tela. Padrão: "Cores: vermelho e verde". */
  rotulo?: string
  className?: string
}

function tokenDaCor(cor: CorDeMana): ManaToken {
  return cor === 'C' ? { kind: 'colorless' } : { kind: 'color', color: cor }
}

/**
 * Identidade de cor com os símbolos oficiais de mana (Mana font), na ordem
 * WUBRG. Sem cor nenhuma não desenha nada; só incolor desenha o símbolo de
 * incolor. O glifo distingue a cor sem depender dela, por isso não há mais
 * a variante com letra.
 */
export function PontosDeMana({
  cores,
  tamanho = 10,
  rotulo,
  className,
}: PontosDeManaProps): ReactElement | null {
  const lista = normalizarCores(cores)
  if (lista.length === 0) return null
  return (
    <span role="img" aria-label={rotulo ?? descreverCores(lista)} className={clsx('mod-mana', className)}>
      {lista.map((cor) => (
        <ManaSymbol key={cor} token={tokenDaCor(cor)} size={`${tamanho}px`} />
      ))}
    </span>
  )
}
