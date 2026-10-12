import { clsx } from 'clsx'
import { useLayoutEffect, useRef, useState } from 'react'
import type { CSSProperties, ReactElement } from 'react'
import { CartaVitrine } from '../../design/moderno'
import { ManaCost } from '../card/ManaCost'
import { TextoComSimbolos } from '../card/TextoComSimbolos'
import type { CartaDaPrevia } from './editorVisual'
import { larguraDaCartaEmFoco } from './editorVisual'

export interface PreviaDaCartaProps {
  /** Carta em foco. `null` só antes da primeira carta olhada. */
  carta: CartaDaPrevia | null
  className?: string
  style?: CSSProperties
}

interface Caixa {
  largura: number
  altura: number
}

/**
 * A carta em foco, grande e legível, no alto da coluna da direita.
 *
 * # Por que aqui e não num tooltip
 *
 * Numa lista de 30 linhas o flutuante pisca a cada linha atravessada e tapa
 * justamente as vizinhas que o jogador está comparando — que é a única razão de
 * ele estar passando o mouse por elas. Slot fixo não pisca, não tapa nada, e o
 * olho aprende o lugar uma vez. É a divisão que o MTGO usa.
 *
 * # Tamanho
 *
 * A caixa tem altura fixa na coluna (não salta quando a carta muda) e a carta
 * ocupa o que cabe nela, descontada a faixa do texto de regras — nunca acima
 * do nativo do Scryfall `normal` (488 px), que é o teto da arte. A inclinação
 * 3D no hover vem da `CartaVitrine`, que também respeita esse teto.
 *
 * # Por que não custa requisição
 *
 * `imageNormal` e `oracleText` já vêm em `CardSummary`, na mesma resposta que
 * desenhou a lista. Passar o mouse não fala com o servidor.
 */
export function PreviaDaCarta({ carta, className, style }: PreviaDaCartaProps): ReactElement {
  const caixaRef = useRef<HTMLElement | null>(null)
  const [caixa, setCaixa] = useState<Caixa>({ largura: 0, altura: 0 })

  // Medida antes da pintura: a carta já nasce do tamanho certo, sem pulo.
  useLayoutEffect(() => {
    const no = caixaRef.current
    if (no === null) return
    const medir = (largura: number, altura: number): void => {
      setCaixa((atual) =>
        atual.largura === largura && atual.altura === altura ? atual : { largura, altura },
      )
    }
    medir(no.clientWidth, no.clientHeight)
    const observador = new ResizeObserver(() => medir(no.clientWidth, no.clientHeight))
    observador.observe(no)
    return () => observador.disconnect()
  }, [])

  const largura = larguraDaCartaEmFoco(caixa.largura, caixa.altura)
  const estiloCarta: CSSProperties = { width: largura }

  return (
    <section
      ref={caixaRef}
      className={clsx('mod-vidro editor-painel editor-foco', className)}
      style={style}
      aria-label="Carta em foco"
      aria-live="polite"
    >
      {carta === null ? (
        <div className="editor-foco__repouso" style={estiloCarta}>
          <p>Passe o mouse por uma carta para ver o texto dela. Clique para abrir em detalhe.</p>
        </div>
      ) : (
        <>
          <div className="editor-foco__carta">
            {carta.imageNormal !== null ? (
              <CartaVitrine
                src={carta.imageNormal}
                alt={carta.nome}
                largura={largura}
                carregamento="eager"
                grausMax={7}
              />
            ) : (
              // Carta curada em Lua não tem impressão no Scryfall, então não há
              // imagem — e é justamente ela que mais precisa do texto à mostra.
              <div className="editor-foco__sem-arte" style={estiloCarta}>
                <div className="editor-foco__sem-arte-topo">
                  <span className="editor-foco__sem-arte-nome">{carta.nome}</span>
                  <ManaCost cost={carta.manaCost} size="13px" className="shrink-0" />
                </div>
                <p className="editor-foco__sem-arte-tipo">{carta.typeLine}</p>
              </div>
            )}
          </div>

          <div className="editor-foco__texto">
            {carta.oracleText.trim().length > 0 ? (
              <p className="editor-foco__oraculo">
                <TextoComSimbolos texto={carta.oracleText} />
              </p>
            ) : null}
            {carta.playable ? null : (
              <p className="editor-foco__aviso">
                Sem regras compiladas
                {carta.unsupportedReason === null ? '' : `: ${carta.unsupportedReason}`}
              </p>
            )}
          </div>
        </>
      )}
    </section>
  )
}
