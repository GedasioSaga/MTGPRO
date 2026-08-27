/**
 * Mede o próprio espaço e entrega o número a quem precisa dele.
 *
 * Existe por uma diferença real de natureza entre as peças da tela. O dock e o
 * campo de jogador trabalham em PROPORÇÃO — "esta célula ocupa 60% da largura",
 * "o avatar ocupa 10% do campo" — e CSS resolve proporção sozinho, sem que
 * ninguém precise saber quanto deu em pixel.
 *
 * O empacotador do campo de batalha e o da mão não podem trabalhar assim. Eles
 * resolvem a largura da carta por busca binária contra a área disponível
 * (`PlayArea.java:471-497`), e busca binária precisa de um número. Não existe
 * versão em porcentagem dessa conta.
 *
 * Então alguém tem que traduzir proporção em pixel, e esse alguém é aqui. Um
 * `ResizeObserver` porque a área muda por três caminhos diferentes — a janela
 * redimensiona, o usuário arrasta uma divisória do dock, uma aba troca e o
 * conteúdo é outro — e só o observador pega os três. Escutar `window.resize`
 * pegaria só o primeiro, e o bug apareceria exatamente quando o usuário mexesse
 * no dock, que é a feature principal da tela.
 */

import { useEffect, useRef, useState } from 'react'
import type { ReactElement, ReactNode } from 'react'

export interface AutoSizeProps {
  /** Recebe a área medida. Só é chamado depois da primeira medição. */
  children: (size: { width: number; height: number }) => ReactNode
  className?: string
}

export function AutoSize({ children, className }: AutoSizeProps): ReactElement {
  const ref = useRef<HTMLDivElement | null>(null)
  const [size, setSize] = useState({ width: 0, height: 0 })

  useEffect(() => {
    const node = ref.current
    if (node === null) return

    const observer = new ResizeObserver((entries) => {
      const box = entries[0]?.contentRect
      if (box === undefined) return
      // Arredondar aqui, e não em cada consumidor, mantém a conta de
      // empacotamento em inteiro do começo ao fim. Fração de pixel entrando na
      // busca binária produz largura de carta com casa decimal, e daí em diante
      // toda posição carrega esse resto.
      const width = Math.round(box.width)
      const height = Math.round(box.height)
      setSize((atual) =>
        atual.width === width && atual.height === height ? atual : { width, height },
      )
    })
    observer.observe(node)
    return () => observer.disconnect()
  }, [])

  return (
    <div ref={ref} className={className} style={{ width: '100%', height: '100%', minWidth: 0, minHeight: 0 }}>
      {/* Antes da primeira medição não há o que desenhar: renderizar com área
          zero faria o empacotador escolher a largura mínima e, no quadro
          seguinte, tudo saltaria para o tamanho certo. Um quadro em branco é
          menos visível que um salto. */}
      {size.width > 0 && size.height > 0 ? children(size) : null}
    </div>
  )
}
