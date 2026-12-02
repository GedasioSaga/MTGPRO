/**
 * A coluna de palavras-chave da carta no campo: voar, toque mortífero,
 * indestrutível e companhia, colada na borda direita da carta, acima do selo
 * de P/T. Vale para a palavra impressa e para a concedida por outra carta
 * ("Demônios que você controla têm ameaçar, vínculo com a vida e ímpeto"): o
 * motor já manda as duas juntas em `CardView.keywords`.
 *
 * Quem decide QUANDO desenhar é `CardFace` (só no campo, de face para cima,
 * imagem pronta) e `CardPanel` (só a carta da frente da pilha,
 * `trilhoDePalavras.ts::desenhaPalavrasChave`). Aqui só o QUÊ: os ícones que
 * cabem, e o "+N" quando não cabem todos.
 *
 * Barato de propósito, porque a mesa pode ter cem fichas: o mapeamento é
 * lembrado por array (`palavrasChave.ts`), o desenho de cada ícone é um
 * `<use>` do sprite único (`glifosDePalavraChave.ts`), e nada se mexe sozinho
 * (a coluna só desliza junto com a carta quando ela vira).
 */

import { memo, useLayoutEffect, useMemo } from 'react'
import type { CSSProperties, ReactElement } from 'react'
import { keywordBadges } from '../../card/palavrasChave'
import { garantirSpriteDePalavras, idDoGlifo } from './glifosDePalavraChave'
import { capacidadeDoTrilho, dividirTrilho, ladoDoIcone } from './trilhoDePalavras'
import './play.css'

export interface TrilhoDePalavrasChaveProps {
  keywords: readonly string[]
  /** Largura da carta na mesa (px), a mesma de `--cw`. */
  largura: number
}

export const TrilhoDePalavrasChave = memo(function TrilhoDePalavrasChave({
  keywords,
  largura,
}: TrilhoDePalavrasChaveProps): ReactElement | null {
  // Antes da pintura: um `<use>` apontando para um símbolo que ainda não
  // existe sairia vazio no primeiro quadro.
  useLayoutEffect(garantirSpriteDePalavras, [])

  const badges = keywordBadges(keywords)
  const capacidade = capacidadeDoTrilho(largura)
  const { visiveis, ocultos } = useMemo(() => dividirTrilho(badges, capacidade), [badges, capacidade])
  const estilo = useMemo(
    () => ({ '--kw-lado': `${ladoDoIcone(largura)}px` }) as CSSProperties,
    [largura],
  )

  if (badges.length === 0) return null

  // `aria-hidden`: quem lê a tela já ouve as palavras-chave no rótulo da
  // própria carta (`describeCardFace`). A dica (`title`) é para o ponteiro.
  return (
    <div className="forgeKw" style={estilo} aria-hidden="true">
      {visiveis.map((badge) => (
        <span key={badge.icon} className="forgeKw__item" title={badge.titulo}>
          <svg className="forgeKw__glifo" focusable="false">
            <use href={`#${idDoGlifo(badge.icon)}`} />
          </svg>
        </span>
      ))}
      {ocultos.length > 0 ? (
        <span className="forgeKw__item forgeKw__mais" title={ocultos.map((badge) => badge.titulo).join('\n')}>
          +{ocultos.length}
        </span>
      ) : null}
    </div>
  )
})
