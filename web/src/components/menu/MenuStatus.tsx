import { useEffect, useState } from 'react'
import type { ReactElement } from 'react'
import { fetchCatalogStats, fetchDecks, fetchFormats } from '../../net/api'

/**
 * O que o motor tem para oferecer agora, na faixa do rodapé.
 *
 * Existe por um veredito de comparação cega contra o cliente do MTGO: a tela de
 * menu gastava ~70% da área em arte e não dizia **nada** sobre o estado do
 * sistema, então o jogador que abre o programa pela quadragésima vez precisava
 * clicar para descobrir qualquer coisa — inclusive se o motor estava no ar.
 *
 * A faixa não inventa perfil nem histórico: mostra só o que o servidor
 * realmente responde. Número que não temos é número que não aparece.
 */

interface Estado {
  cartas: number
  jogaveis: number
  baralhos: number
  formatos: number
}

type Fase = { tipo: 'consultando' } | { tipo: 'no-ar'; estado: Estado } | { tipo: 'fora' }

export function MenuStatus(): ReactElement {
  const [fase, setFase] = useState<Fase>({ tipo: 'consultando' })

  useEffect(() => {
    const controller = new AbortController()
    Promise.all([
      fetchCatalogStats(controller.signal),
      fetchDecks(controller.signal),
      fetchFormats(controller.signal),
    ])
      .then(([stats, decks, formats]) => {
        setFase({
          tipo: 'no-ar',
          estado: {
            cartas: stats.total,
            jogaveis: stats.playable,
            baralhos: decks.length,
            formatos: formats.length,
          },
        })
      })
      .catch(() => {
        if (controller.signal.aborted) return
        // Motor fora do ar é informação, não erro a esconder: é exatamente o
        // que explica "Duelo" não funcionar daqui a três segundos.
        setFase({ tipo: 'fora' })
      })
    return () => controller.abort()
  }, [])

  if (fase.tipo === 'consultando') {
    return <span className="menu-rodape__status">consultando o motor…</span>
  }

  if (fase.tipo === 'fora') {
    return (
      <span className="menu-rodape__status" data-fora="true">
        <span className="menu-rodape__ponto" data-fora="true" aria-hidden="true" />
        motor fora do ar — inicie <code>mtg-server</code> para duelar
      </span>
    )
  }

  const { cartas, jogaveis, baralhos, formatos } = fase.estado
  const pct = cartas > 0 ? Math.round((jogaveis / cartas) * 100) : 0

  return (
    <span className="menu-rodape__status">
      <span className="menu-rodape__ponto" aria-hidden="true" />
      <Dado valor={cartas.toLocaleString('pt-BR')} rotulo="cartas" />
      <Dado valor={jogaveis.toLocaleString('pt-BR')} rotulo={`jogáveis (${pct}%)`} />
      <Dado valor={String(baralhos)} rotulo={baralhos === 1 ? 'baralho' : 'baralhos'} />
      <Dado valor={String(formatos)} rotulo={formatos === 1 ? 'formato' : 'formatos'} />
    </span>
  )
}

function Dado({ valor, rotulo }: { valor: string; rotulo: string }): ReactElement {
  return (
    <span className="menu-rodape__dado">
      <strong className="mod-numero">{valor}</strong> {rotulo}
    </span>
  )
}
