import { clsx } from 'clsx'
import type { ButtonHTMLAttributes, ReactElement, Ref } from 'react'

export type VarianteBotao = 'primario' | 'secundario' | 'perigo' | 'fantasma'
export type TamanhoBotao = 'compacto' | 'normal' | 'grande'

export interface BotaoProps extends ButtonHTMLAttributes<HTMLButtonElement> {
  /**
   * `primario`: ciano, uma por tela (Iniciar duelo, Salvar). `secundario`:
   * vidro. `perigo`: apagar, abandonar. `fantasma`: ação de texto ciano
   * ("Trocar", "copiar"). Padrão `secundario`.
   */
  variante?: VarianteBotao
  /** 36 / 44 / 56 px de altura. Padrão `normal`. */
  tamanho?: TamanhoBotao
  ref?: Ref<HTMLButtonElement>
}

/**
 * Botão da base moderna. `type="button"` por padrão — dentro de `<form>` um
 * botão sem tipo submete, e nenhuma tela daqui quer isso por acidente.
 * Pressão com `scale(0.97)`; hover só em ponteiro fino.
 */
export function Botao({
  variante = 'secundario',
  tamanho = 'normal',
  type = 'button',
  className,
  ref,
  ...resto
}: BotaoProps): ReactElement {
  return (
    <button
      ref={ref}
      type={type}
      className={clsx(
        'mod-botao',
        `mod-botao--${variante}`,
        tamanho !== 'normal' && `mod-botao--${tamanho}`,
        className,
      )}
      {...resto}
    />
  )
}
