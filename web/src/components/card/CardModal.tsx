import { useEffect, useRef, useState } from 'react'
import { createPortal } from 'react-dom'
import type { ReactElement } from 'react'
import { fetchCardDetail } from '../../net/api'
import type { CardDetail, CardSummary, Printing } from '../../net/api'
import { GaleriaDeImpressoes } from './GaleriaDeImpressoes'
import { Card } from './Card'
import { ManaCost } from './ManaCost'
import type { CardView } from '../../types/protocol'

/**
 * Formatos que este projeto entende, na ordem em que fazem sentido para quem
 * monta deck. O Scryfall devolve ~22 chaves de legalidade, a maioria de arena
 * ou de formatos que o motor não valida — listar todas viraria ruído.
 * Ver `crates/mtg-format` para quem é validado de verdade.
 */
const FORMATOS: readonly { chave: string; rotulo: string }[] = [
  { chave: 'standard', rotulo: 'Standard' },
  { chave: 'pioneer', rotulo: 'Pioneer' },
  { chave: 'modern', rotulo: 'Modern' },
  { chave: 'pauper', rotulo: 'Pauper' },
  { chave: 'legacy', rotulo: 'Legacy' },
  { chave: 'vintage', rotulo: 'Vintage' },
  { chave: 'commander', rotulo: 'Commander' },
]

/** Veredito do Scryfall em português, com a cor que ele merece. */
const VEREDITO: Readonly<Record<string, { texto: string; ink: string }>> = {
  legal: { texto: 'legal', ink: '#8ec89a' },
  not_legal: { texto: 'fora do formato', ink: '#7e8aa2' },
  banned: { texto: 'banida', ink: '#e4907b' },
  restricted: { texto: 'restrita', ink: '#f0b23f' },
}

export interface CardModalProps {
  /** A página inteira de resultados, não só a carta aberta. É o que permite
   *  trocar de carta sem fechar o painel — um crítico cego comparando com o
   *  cliente do MTGO cronometrou 3-4 cliques por comparação quando o painel
   *  era um beco sem saída, e num catálogo de 30 mil cartas isso inviabiliza
   *  montar deck. */
  items: readonly CardSummary[]
  /** `CardView` que a grade já montou — evita remontar e garante que o
   *  fallback procedural desenhe a mesma carta que estava na miniatura. */
  views: readonly CardView[]
  index: number
  onIndex: (index: number) => void
  onClose: () => void
}

/**
 * Carta em tamanho de leitura, com o que o banco sabe além do que cabe na
 * miniatura: legalidade por formato, identidade de cor, palavras-chave e as
 * outras impressões.
 *
 * Vai para o `body` por portal: o `CardBrowser` é um `dialog` com
 * `overflow: hidden`, e um painel centralizado preso a ele herdaria o recorte.
 *
 * Não escuta `Escape`. Quem escuta é o `CardBrowser`, que é o único que sabe se
 * a tecla deve fechar o painel ou o catálogo inteiro — dois ouvintes na
 * `window` disputariam a mesma tecla e a ordem dependeria da ordem de montagem.
 */
export function CardModal({
  items,
  views,
  index,
  onIndex,
  onClose,
}: CardModalProps): ReactElement {
  const [detail, setDetail] = useState<CardDetail | null>(null)
  const [erro, setErro] = useState<string | null>(null)
  const [artFalhou, setArtFalhou] = useState(false)
  /** Impressão escolhida na galeria. `null` = a que o catálogo trouxe. */
  const [arte, setArte] = useState<Printing | null>(null)
  const painelRef = useRef<HTMLDivElement | null>(null)
  const focoAnterior = useRef<Element | null>(null)

  const summary = items[index]
  const view = views[index]
  const oracleId = summary.oracleId
  const nome = summary.name

  /** Identidade da carta para a galeria. Chave dupla porque carta curada em Lua
   *  não tem `oracle_id` — e é o que remonta a galeria ao trocar de carta,
   *  descartando coleção escolhida e filtro sem um único `set` de limpeza. */
  const chaveDaCarta = `${oracleId ?? '-'}|${nome}`

  // Trocar de carta descarta a arte escolhida: a impressão da carta anterior
  // não existe nesta.
  useEffect(() => {
    setArte(null)
  }, [chaveDaCarta])

  // Setas trocam de carta. `CardBrowser` só reivindica `Escape`, então não há
  // disputa: quem está lendo uma carta espera que ← → sejam da carta.
  useEffect(() => {
    function onKeyDown(event: KeyboardEvent): void {
      if (event.key === 'ArrowRight' && index + 1 < items.length) onIndex(index + 1)
      else if (event.key === 'ArrowLeft' && index > 0) onIndex(index - 1)
    }
    window.addEventListener('keydown', onKeyDown)
    return () => window.removeEventListener('keydown', onKeyDown)
  }, [index, items.length, onIndex])

  useEffect(() => {
    setDetail(null)
    setErro(null)
    setArtFalhou(false)
    if (oracleId === null) {
      // Carta curada em Lua não tem `oracle_id` — o que a grade já sabe é tudo
      // que existe dela, e isso é um estado legítimo, não uma falha.
      return
    }
    const controller = new AbortController()
    fetchCardDetail(oracleId, controller.signal)
      .then(setDetail)
      .catch((causa: unknown) => {
        if (controller.signal.aborted) return
        setErro(causa instanceof Error ? causa.message : 'falha ao consultar a carta')
      })
    return () => controller.abort()
  }, [oracleId])

  // Foco entra no painel e volta para onde estava. Sem isso o teclado continua
  // na grade atrás do painel, e o leitor de tela nunca anuncia que algo abriu.
  useEffect(() => {
    focoAnterior.current = document.activeElement
    painelRef.current?.focus()
    return () => {
      if (focoAnterior.current instanceof HTMLElement) focoAnterior.current.focus()
    }
  }, [])

  const imagem = arte?.imageNormal ?? summary.imageNormal
  const legalidades = detail?.legalities ?? {}
  const temLegalidade = Object.keys(legalidades).length > 0

  return createPortal(
    <div
      className="fixed inset-0 z-[400] flex items-center justify-center bg-[rgba(6,6,9,0.82)] p-8 backdrop-blur-[2px]"
      onClick={onClose}
    >
      <div
        ref={painelRef}
        tabIndex={-1}
        role="dialog"
        aria-modal="true"
        aria-label={`Detalhes de ${summary.name}`}
        // O clique no painel não pode virar clique no fundo: sem isto,
        // selecionar o texto de oráculo fecharia a carta.
        onClick={(event) => event.stopPropagation()}
        // `overflow-hidden` no lugar de `overflow-y-auto`: com rolagem aqui o
        // flexbox encolhia a linha de cima ANTES de rolar, e o excedente dela
        // transbordava por cima da tira de resultados. Quem rola agora é a
        // coluna de texto, que é a única que cresce sem limite.
        className="metal-plate flex max-h-full w-full max-w-[1180px] flex-col gap-6 overflow-hidden rounded-2xl border border-edge-hair p-8 outline-none"
      >
        {/* `flex-1` + `min-h-0`: esta linha cede a altura que faltar, e cede
            DENTRO de um filho que rola. Sem o par, `min-h-0` é só transbordo
            silencioso. */}
        <div className="flex min-h-0 flex-1 gap-8">
        <div className="flex shrink-0 items-start">
          {imagem !== null && !artFalhou ? (
            <img
              src={imagem}
              alt={summary.name}
              width={340}
              height={474}
              // `max-h-full` com largura automática: em janela baixa a carta
              // encolhe junto com o painel em vez de vazar para fora dele.
              className="max-h-full w-auto max-w-[340px] rounded-xl shadow-[0_24px_60px_rgba(0,0,0,0.6)]"
              onError={() => setArtFalhou(true)}
            />
          ) : (
            // Mesma filosofia de `CardArt`: a carta desenhada pelo motor de
            // render nunca falha, então nenhuma queda de rede produz um buraco.
            <div className="max-h-full overflow-hidden">
              <Card card={view} size="large" detailOnHover={false} />
            </div>
          )}
        </div>

        <div className="flex min-h-0 min-w-0 flex-1 flex-col gap-5 overflow-y-auto pr-2">
          <header className="flex flex-wrap items-start gap-x-4 gap-y-2">
            <h2 className="font-display min-w-0 flex-1 text-[30px] leading-tight text-ink-strong">
              {summary.name}
            </h2>
            <ManaCost cost={summary.manaCost} size="21px" />

            <div className="flex items-center gap-1.5">
              <button
                type="button"
                onClick={() => onIndex(index - 1)}
                disabled={index === 0}
                title="Carta anterior (←)"
                aria-label="Carta anterior"
                className="metal-plate cursor-pointer rounded-lg px-3 py-2 text-[13px] text-ink hover:brightness-125 disabled:cursor-default disabled:opacity-30"
              >
                ‹
              </button>
              <span className="min-w-[68px] text-center text-[11px] text-ink-faint tabular-nums">
                {index + 1} / {items.length}
              </span>
              <button
                type="button"
                onClick={() => onIndex(index + 1)}
                disabled={index + 1 >= items.length}
                title="Próxima carta (→)"
                aria-label="Próxima carta"
                className="metal-plate cursor-pointer rounded-lg px-3 py-2 text-[13px] text-ink hover:brightness-125 disabled:cursor-default disabled:opacity-30"
              >
                ›
              </button>
              <button
                type="button"
                onClick={onClose}
                className="metal-plate caps ml-2 cursor-pointer rounded-lg px-4 py-2 text-[11px] tracking-wide-caps text-ink hover:brightness-125"
              >
                Fechar
              </button>
            </div>
          </header>

          <div className="flex flex-col gap-1">
            <p className="text-[14px] text-ink">{summary.typeLine}</p>
            <p className="caps text-[10.5px] tracking-[0.14em] text-ink-faint">
              {summary.setCode.toUpperCase()} · {summary.rarity}
              {summary.power !== null && summary.toughness !== null
                ? ` · ${summary.power}/${summary.toughness}`
                : ''}
            </p>
          </div>

          {summary.oracleText.length > 0 ? (
            <p className="whitespace-pre-line text-[14px] leading-relaxed text-ink">
              {summary.oracleText}
            </p>
          ) : null}

          {summary.playable ? (
            <p className="text-[12.5px] text-[#8ec89a]">
              Jogável — o compilador traduziu o texto para regras que o motor executa.
            </p>
          ) : (
            <p className="text-[12.5px] text-ink-faint">
              Sem regras: {summary.unsupportedReason ?? 'texto não compilado'}. A carta existe no
              catálogo, mas fica fora de qualquer deck.
            </p>
          )}

          <Secao titulo="Legalidade por formato">
            {erro !== null ? (
              <p className="text-[12.5px] text-ink-faint">Não deu para consultar: {erro}</p>
            ) : temLegalidade ? (
              <ul className="grid grid-cols-[repeat(auto-fill,minmax(150px,1fr))] gap-x-5 gap-y-1.5">
                {FORMATOS.map((formato) => {
                  const bruto = legalidades[formato.chave]
                  if (bruto === undefined) return null
                  const veredito = VEREDITO[bruto] ?? { texto: bruto, ink: '#7e8aa2' }
                  return (
                    <li key={formato.chave} className="flex justify-between gap-3 text-[12.5px]">
                      <span className="text-ink-muted">{formato.rotulo}</span>
                      <span style={{ color: veredito.ink }}>{veredito.texto}</span>
                    </li>
                  )
                })}
              </ul>
            ) : (
              <p className="text-[12.5px] text-ink-faint">
                {oracleId === null
                  ? 'Carta curada em Lua: legalidade vem da validação estrutural, não do Scryfall.'
                  : 'consultando…'}
              </p>
            )}
          </Secao>

          {detail !== null && detail.keywords.length > 0 ? (
            <Secao titulo="Palavras-chave">
              <p className="text-[12.5px] text-ink">{detail.keywords.join(' · ')}</p>
            </Secao>
          ) : null}

          <Secao titulo="Outras artes">
            <GaleriaDeImpressoes
              key={chaveDaCarta}
              oracleId={oracleId}
              nome={nome}
              selecionadaId={arte?.printingId ?? null}
              onEscolher={(p) => {
                setArte(p)
                setArtFalhou(false)
              }}
            />
          </Secao>
        </div>
        </div>

        <TiraDeResultados items={items} index={index} onIndex={onIndex} />
      </div>
    </div>,
    document.body,
  )
}

/**
 * Os outros resultados da busca, dentro do próprio painel.
 *
 * Sem isto o painel é um beco sem saída: ver a próxima carta custa fechar,
 * reencontrar a grade e clicar de novo — e a carta que se queria comparar sai
 * da vista no caminho. Com a tira, comparar é um clique e a referência anterior
 * continua a um clique de distância.
 */
function TiraDeResultados({
  items,
  index,
  onIndex,
}: {
  items: readonly CardSummary[]
  index: number
  onIndex: (index: number) => void
}): ReactElement | null {
  const tiraRef = useRef<HTMLDivElement | null>(null)

  // A carta aberta tem de estar visível na tira, senão a navegação por seta
  // rola para fora e o usuário perde a referência de onde está.
  useEffect(() => {
    const ativo = tiraRef.current?.querySelector('[data-ativo="true"]')
    ativo?.scrollIntoView({ block: 'nearest', inline: 'center' })
  }, [index])

  if (items.length < 2) return null

  return (
    // `shrink-0`: a tira é a âncora de navegação do painel e não pode ser a
    // peça que o flexbox sacrifica quando a coluna de texto cresce.
    <div className="flex shrink-0 flex-col gap-2 border-t border-edge-hair pt-4">
      <h3 className="caps text-[10px] tracking-[0.18em] text-ink-muted">
        Outros resultados desta busca
      </h3>
      <div ref={tiraRef} className="flex gap-2 overflow-x-auto pb-1">
        {items.map((item, i) => (
          <button
            key={item.oracleId ?? item.name}
            type="button"
            data-ativo={i === index}
            onClick={() => onIndex(i)}
            title={item.name}
            className={
              i === index
                ? 'shrink-0 cursor-pointer rounded-md border border-[#f0b23f] bg-[rgba(240,178,63,0.12)] px-3 py-2 text-[11.5px] text-ink-strong'
                : 'shrink-0 cursor-pointer rounded-md border border-edge-hair bg-transparent px-3 py-2 text-[11.5px] text-ink-muted hover:text-ink-strong'
            }
          >
            <span className="block max-w-[150px] truncate">{item.name}</span>
            <span className="caps block text-[9.5px] tracking-[0.12em] text-ink-faint">
              {item.setCode.toUpperCase()} · {item.manaCost.length > 0 ? item.manaCost : '—'}
            </span>
          </button>
        ))}
      </div>
    </div>
  )
}

function Secao({ titulo, children }: { titulo: string; children: React.ReactNode }): ReactElement {
  return (
    <section className="flex flex-col gap-2 border-t border-edge-hair pt-4">
      <h3 className="caps text-[10px] tracking-[0.18em] text-ink-muted">{titulo}</h3>
      {children}
    </section>
  )
}
