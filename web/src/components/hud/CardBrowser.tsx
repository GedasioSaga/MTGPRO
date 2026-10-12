import { useCallback, useEffect, useId, useMemo, useRef, useState } from 'react'
import type { ReactElement } from 'react'
import { Botao, Seletor } from '../../design/moderno'
import type { OpcaoSeletor } from '../../design/moderno'
import { fetchCardPage, fetchCatalogStats } from '../../net/api'
import type { CardSummary, CatalogStats } from '../../net/api'
import type { CardView, ColorSet } from '../../types/protocol'
import { Card } from '../card/Card'
import { CardModal } from '../card/CardModal'
import { SimboloDeColecao } from '../card/SimboloDeColecao'
import './cardBrowser.css'

/** Cartas por página. Três fileiras cheias a 1920px. */
const PAGE_SIZE = 24
/** Espera entre a última tecla e a busca — evita uma requisição por letra. */
const DEBOUNCE_MS = 260

/** Filtro de jogabilidade. `all` não manda o campo e o servidor não filtra. */
type PlayableFilter = 'all' | 'yes' | 'no'

const OPCOES_JOGABILIDADE: readonly OpcaoSeletor<PlayableFilter>[] = [
  { valor: 'all', rotulo: 'Todas' },
  { valor: 'yes', rotulo: 'Jogáveis' },
  { valor: 'no', rotulo: 'Não jogáveis' },
]

/**
 * Letra WUBRG na ordem em que o bit aparece em `ColorSet` — o índice aqui É o
 * bit. Escrito à mão porque a inicial de `Blue` colide com a de `Black`.
 */
const COLOR_BITS: readonly string[] = ['W', 'U', 'B', 'R', 'G']

/** Exportado para o editor de deck usar os mesmos cinco chips de cor: dois
 *  conjuntos de tinta WUBRG na mesma aplicação divergiriam na primeira mudança. */
export const COLOR_CHIPS: readonly { letter: string; label: string; ink: string }[] = [
  { letter: 'W', label: 'Branco', ink: '#f4efd8' },
  { letter: 'U', label: 'Azul', ink: '#8fc3e8' },
  { letter: 'B', label: 'Preto', ink: '#9b93a8' },
  { letter: 'R', label: 'Vermelho', ink: '#e4907b' },
  { letter: 'G', label: 'Verde', ink: '#8ec89a' },
]

function colorMask(letters: readonly string[]): ColorSet {
  let mask = 0
  for (const letter of letters) {
    const bit = COLOR_BITS.indexOf(letter.toUpperCase())
    if (bit >= 0) mask |= 1 << bit
  }
  return mask
}

/**
 * `CardSummary` (metadado do catálogo) vira `CardView` (o que o componente
 * `Card` desenha). Tudo que é estado de partida — dano, virada, enjoo — entra
 * zerado: aqui a carta não está em jogo, está numa vitrine.
 */
export function toCardView(card: CardSummary, id: number): CardView {
  return {
    id,
    name: card.name,
    manaCost: card.manaCost.length > 0 ? card.manaCost : null,
    manaValue: card.manaValue,
    typeLine: card.typeLine.length > 0 ? card.typeLine : null,
    oracleText: card.oracleText.length > 0 ? card.oracleText : null,
    flavorText: null,
    colors: colorMask(card.colors),
    power: card.power,
    toughness: card.toughness,
    basePower: card.power,
    baseToughness: card.toughness,
    loyalty: null,
    damage: 0,
    tapped: false,
    faceDown: false,
    summoningSick: false,
    attacking: null,
    blocking: [],
    blockedBy: [],
    counters: [],
    keywords: [],
    attachedTo: null,
    attachments: [],
    isToken: false,
    controller: 0,
    owner: 0,
    zone: 'Library',
    // A URL do CDN vem pronta do servidor; `scryfallArtUrl` a repassa inteira.
    artKey: card.imageArtCrop,
    rarity: card.rarity,
    setCode: card.setCode,
    isLegalTarget: false,
    isActionable: false,
    isCommander: false,
    commanderTax: null,
  }
}

export interface CardBrowserProps {
  open: boolean
  onClose: () => void
}

/**
 * Navegador do catálogo amplo — as ~32 mil cartas importadas do Scryfall,
 * servidas por `GET /api/cards`.
 *
 * Não confundir com `/api/catalog`, que é o punhado de cartas curadas em Lua e
 * alimenta o seletor de tapete. Aqui a busca é do servidor: o cliente nunca
 * carrega o catálogo inteiro, só a página que está mostrando.
 */
export function CardBrowser({ open, onClose }: CardBrowserProps): ReactElement | null {
  const [text, setText] = useState('')
  const [debounced, setDebounced] = useState('')
  const [colors, setColors] = useState<readonly string[]>([])
  const [playable, setPlayable] = useState<PlayableFilter>('all')
  const [offset, setOffset] = useState(0)

  const [items, setItems] = useState<readonly CardSummary[]>([])
  const [total, setTotal] = useState(0)
  const [stats, setStats] = useState<CatalogStats | null>(null)
  const [loading, setLoading] = useState(false)
  const [error, setError] = useState<string | null>(null)
  /** Índice na página corrente, não `oracleId`: carta curada em Lua não tem
   *  `oracleId`, e duas dessas colidiriam em `null`. */
  const [selecionada, setSelecionada] = useState<number | null>(null)
  const resultsRef = useRef<HTMLDivElement | null>(null)
  const corId = useId()

  useEffect(() => {
    const timer = window.setTimeout(() => setDebounced(text), DEBOUNCE_MS)
    return () => window.clearTimeout(timer)
  }, [text])

  // Filtro novo recomeça da primeira página: manter o offset alto mostraria
  // "nenhum resultado" numa busca que tem resultados de sobra.
  useEffect(() => {
    setOffset(0)
  }, [debounced, colors, playable])

  useEffect(() => {
    if (!open) return
    const controller = new AbortController()
    setLoading(true)
    fetchCardPage(
      {
        text: debounced,
        colors,
        playable: playable === 'all' ? undefined : playable === 'yes',
        limit: PAGE_SIZE,
        offset,
      },
      controller.signal,
    )
      .then((page) => {
        setItems(page.items)
        setTotal(page.total)
        setError(null)
      })
      .catch((cause: unknown) => {
        if (controller.signal.aborted) return
        setItems([])
        setTotal(0)
        setError(cause instanceof Error ? cause.message : 'falha ao consultar o catálogo')
      })
      .finally(() => {
        if (!controller.signal.aborted) setLoading(false)
      })
    return () => controller.abort()
  }, [open, debounced, colors, playable, offset])

  useEffect(() => {
    if (!open) return
    const controller = new AbortController()
    fetchCatalogStats(controller.signal)
      .then(setStats)
      .catch(() => {
        // O cabeçalho fica sem o total do catálogo; a busca continua de pé.
      })
    return () => controller.abort()
  }, [open])

  // Um ouvinte só para as duas camadas. O `CardModal` não escuta `Escape`
  // porque dois ouvintes na `window` disputariam a tecla e quem ganharia
  // dependeria da ordem de montagem — aqui a precedência está escrita.
  useEffect(() => {
    if (!open) return
    function onKeyDown(event: KeyboardEvent): void {
      if (event.key !== 'Escape') return
      if (selecionada !== null) {
        setSelecionada(null)
        return
      }
      onClose()
    }
    window.addEventListener('keydown', onKeyDown)
    return () => window.removeEventListener('keydown', onKeyDown)
  }, [open, onClose, selecionada])

  const toggleColor = useCallback((letter: string) => {
    setColors((current) =>
      current.includes(letter) ? current.filter((c) => c !== letter) : [...current, letter],
    )
  }, [])

  // Resultado novo comeca do topo. Sem isso, avancar de pagina no fim da
  // rolagem mostra a pagina seguinte ja rolada, com a primeira fileira cortada
  // acima da area visivel — parece resultado faltando.
  useEffect(() => {
    resultsRef.current?.scrollTo({ top: 0 })
    // O índice selecionado aponta para a página anterior. Mantê-lo abriria o
    // painel de uma carta que não é mais a que estava ali.
    setSelecionada(null)
  }, [items])

  const views = useMemo(() => items.map((card, i) => toCardView(card, offset + i)), [items, offset])

  if (!open) return null

  const pageCount = Math.max(1, Math.ceil(total / PAGE_SIZE))
  const page = Math.floor(offset / PAGE_SIZE) + 1

  return (
    <div className="mod-tela catalogo" role="dialog" aria-modal="true" aria-label="Catálogo de cartas">
      <header className="catalogo__topo">
        <div className="catalogo__titulos">
          <p className="mod-rotulo">Catálogo</p>
          <h1 className="mod-titulo-tela">Cartas</h1>
        </div>

        <p className="catalogo__stats" data-testid="catalog-stats">
          {stats === null
            ? 'consultando o catálogo…'
            : `${stats.total.toLocaleString('pt-BR')} cartas no banco · ${stats.playable.toLocaleString('pt-BR')} jogáveis`}
        </p>

        <Botao onClick={onClose} className="catalogo__voltar">
          Voltar
        </Botao>
      </header>

      <div className="catalogo__filtros">
        <div className="catalogo__busca">
          <label htmlFor="catalog-search" className="catalogo__rotulo">
            Buscar por nome ou texto
          </label>
          <input
            id="catalog-search"
            type="search"
            value={text}
            onChange={(event) => setText(event.target.value)}
            placeholder="dragon, counter target spell, lightning…"
            autoComplete="off"
            className="mod-campo catalogo__campo"
          />
        </div>

        <div className="catalogo__grupo">
          <span id={corId} className="catalogo__rotulo">
            Cor
          </span>
          <div className="catalogo__cores" role="group" aria-labelledby={corId}>
            {COLOR_CHIPS.map((chip) => {
              const on = colors.includes(chip.letter)
              return (
                <button
                  key={chip.letter}
                  type="button"
                  aria-pressed={on}
                  aria-label={`${chip.label} (${chip.letter})`}
                  title={chip.label}
                  onClick={() => toggleColor(chip.letter)}
                  className="catalogo__cor mod-pressionavel"
                >
                  <i
                    className={`ms ms-${chip.letter.toLowerCase()} ms-cost catalogo__simbolo`}
                    aria-hidden="true"
                  />
                </button>
              )
            })}
          </div>
        </div>

        <div className="catalogo__grupo">
          <span className="catalogo__rotulo">Jogabilidade</span>
          <Seletor
            rotulo="Jogabilidade"
            opcoes={OPCOES_JOGABILIDADE}
            valor={playable}
            onEscolher={setPlayable}
            compacto
          />
        </div>

        <p className="catalogo__contagem" data-testid="catalog-result-count">
          {loading ? 'buscando…' : `${total.toLocaleString('pt-BR')} resultado(s)`}
        </p>
      </div>

      <div ref={resultsRef} className="catalogo__resultados">
        {error !== null ? (
          <p className="catalogo__estado catalogo__estado--erro" role="alert">
            Não deu para consultar o catálogo: {error}. O <code>mtg-server</code> está no ar?
          </p>
        ) : views.length === 0 && !loading ? (
          <p className="catalogo__estado">
            Nenhuma carta para esses filtros. Tire uma cor ou encurte a busca.
          </p>
        ) : (
          <div className="catalogo__grade" data-testid="catalog-grid">
            {views.map((view, index) => {
              const source = items[index]
              return (
                <figure key={source.oracleId ?? source.name} className="catalogo__item">
                  <button
                    type="button"
                    onClick={() => setSelecionada(index)}
                    aria-label={`Abrir ${source.name}`}
                    className="catalogo__carta"
                  >
                    <Card card={view} size="medium" />
                  </button>
                  <figcaption className="catalogo__legenda">
                    <span className="catalogo__nome" title={source.name}>
                      {source.name}
                    </span>
                    <span className="catalogo__edicao">
                      <SimboloDeColecao setCode={source.setCode} raridade={source.rarity} decorativo />
                      {source.setCode.toUpperCase()} · {source.rarity}
                    </span>
                    {source.playable ? (
                      <span className="catalogo__jogavel">jogável</span>
                    ) : (
                      <span
                        className="catalogo__semRegras"
                        title={source.unsupportedReason ?? 'texto não compilado'}
                      >
                        sem regras: {source.unsupportedReason ?? 'não compilada'}
                      </span>
                    )}
                  </figcaption>
                </figure>
              )
            })}
          </div>
        )}
      </div>

      <footer className="catalogo__rodape">
        <Botao
          tamanho="compacto"
          onClick={() => setOffset((value) => Math.max(0, value - PAGE_SIZE))}
          disabled={offset === 0}
        >
          Anterior
        </Botao>
        <span className="catalogo__pagina mod-numero" data-testid="catalog-page">
          Página {page} de {pageCount.toLocaleString('pt-BR')}
        </span>
        <Botao
          tamanho="compacto"
          onClick={() => setOffset((value) => (value + PAGE_SIZE < total ? value + PAGE_SIZE : value))}
          disabled={offset + PAGE_SIZE >= total}
        >
          Próxima
        </Botao>
      </footer>

      {selecionada !== null && items[selecionada] !== undefined ? (
        <CardModal
          items={items}
          views={views}
          index={selecionada}
          onIndex={setSelecionada}
          onClose={() => setSelecionada(null)}
        />
      ) : null}
    </div>
  )
}
