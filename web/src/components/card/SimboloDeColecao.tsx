import type { ReactElement } from 'react'
import clsx from 'clsx'
import { classeDaColecao, classeDaRaridade, rotuloDaColecao } from './simbolos'
import './card.css'

export interface SimboloDeColecaoProps {
  /** Código da coleção, em qualquer caixa: `"LTR"`, `"ltr"`. */
  setCode: string | null | undefined
  /**
   * Pinta o símbolo na cor da raridade, com o degradê e o filete da carta
   * impressa. Sem ela o símbolo herda a cor do texto em volta (o chip ativo
   * da galeria fica ciano junto com a sigla).
   */
  raridade?: string | null
  /**
   * `true` quando a sigla já está escrita ao lado: o símbolo vira enfeite e
   * sai da árvore de acessibilidade, para o leitor de tela não ler duas vezes.
   */
  decorativo?: boolean
  className?: string
}

/**
 * Símbolo oficial da coleção (Keyrune, de Andrew Gioia), na cor da raridade.
 *
 * Coleção que o Keyrune não desenha devolve `null`: quem chama mantém a
 * sigla em texto, que já estava lá. Com raridade, o símbolo leva o degradê
 * da carta impressa (`ss-grad`) e um halo fino (`card.css`): claro na comum,
 * que sem ele sumiria no vidro escuro do app, e escuro nas outras. O
 * `ss-border` do pacote não serve aqui: junto com o degradê, o traço preto
 * cobre o símbolo inteiro.
 */
export function SimboloDeColecao({
  setCode,
  raridade,
  decorativo = false,
  className,
}: SimboloDeColecaoProps): ReactElement | null {
  const classe = classeDaColecao(setCode)
  if (classe === null || setCode === null || setCode === undefined) return null
  const corDaRaridade = classeDaRaridade(raridade)
  const rotulo = rotuloDaColecao(setCode, raridade)
  return (
    <i
      className={clsx(
        'ss',
        classe,
        corDaRaridade !== null && [corDaRaridade, 'ss-grad'],
        'mtgc-colecao',
        className,
      )}
      title={rotulo}
      {...(decorativo ? { 'aria-hidden': true } : { role: 'img', 'aria-label': rotulo })}
    />
  )
}
