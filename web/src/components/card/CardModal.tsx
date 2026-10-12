import { clsx } from 'clsx'
import { useEffect, useRef, useState } from 'react'
import { createPortal } from 'react-dom'
import type { ReactElement, ReactNode } from 'react'
import { Botao, Pilula } from '../../design/moderno'
import type { TomPilula } from '../../design/moderno'
import { fetchCardDetail } from '../../net/api'
import type { CardDetail, CardSummary, Printing } from '../../net/api'
import { SetaDireita, SetaEsquerda } from '../editor/icones'
import { CamadaFoil } from './CamadaFoil'
import { GaleriaDeImpressoes } from './GaleriaDeImpressoes'
import { SeletorDeAcabamento } from './SeletorDeAcabamento'
import { acabamentoAoTrocarDeImpressao, opcoesDeAcabamento } from './acabamento'
import type { Acabamento } from './acabamento'
import { Card } from './Card'
import { ManaCost } from './ManaCost'
import { SimboloDeColecao } from './SimboloDeColecao'
import { TextoComSimbolos } from './TextoComSimbolos'
import type { CardView } from '../../types/protocol'
import './cardModal.css'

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

interface Veredito {
  texto: string
  tom: TomPilula
  /** Classe extra para o tom que a `Pilula` não tem (o âmbar de aviso). */
  classe?: string
}

/** Veredito do Scryfall em português, com o tom de pílula que ele merece. */
const VEREDITO: Readonly<Record<string, Veredito>> = {
  legal: { texto: 'legal', tom: 'sucesso' },
  not_legal: { texto: 'fora do formato', tom: 'neutro' },
  banned: { texto: 'banida', tom: 'derrota' },
  restricted: { texto: 'restrita', tom: 'neutro', classe: 'ficha__pilula--aviso' },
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
 * outras impressões. Visual em `cardModal.css`.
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
  /** A impressão que a galeria destaca — a escolhida ou, sem escolha, a do catálogo. */
  const [destaque, setDestaque] = useState<Printing | null>(null)
  /**
   * O acabamento que o jogador pediu para VER, preso à impressão em que foi
   * pedido. Aqui é só olhar: quem grava acabamento no baralho é a troca de
   * arte do editor. Outra impressão em destaque volta ao padrão dela.
   */
  const [visto, setVisto] = useState<{ printingId: string; acabamento: Acabamento | null } | null>(null)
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
  const opcoesDoDestaque =
    destaque === null ? null : opcoesDeAcabamento(destaque.finishes, destaque.promoTypes)
  // Sem pedido, o padrão da impressão: normal quando ela tem, senão o único
  // acabamento em que saiu (uma impressão só-galaxy aparece em galaxy).
  const acabamento =
    destaque !== null && visto !== null && visto.printingId === destaque.printingId
      ? visto.acabamento
      : acabamentoAoTrocarDeImpressao(null, opcoesDoDestaque)
  const legalidades = detail?.legalities ?? {}
  const temLegalidade = Object.keys(legalidades).length > 0
  const temPT = summary.power !== null && summary.toughness !== null

  return createPortal(
    <div className="ficha" onClick={onClose}>
      <div
        ref={painelRef}
        tabIndex={-1}
        role="dialog"
        aria-modal="true"
        aria-label={`Detalhes de ${summary.name}`}
        // O clique no painel não pode virar clique no fundo: sem isto,
        // selecionar o texto de oráculo fecharia a carta.
        onClick={(event) => event.stopPropagation()}
        className="mod-vidro mod-vidro--forte ficha__painel"
      >
        <div className="ficha__corpo">
          <div className="ficha__arte">
            {imagem !== null && !artFalhou ? (
              <div className={clsx('ficha__carta', acabamento !== null && 'foil-gatilho')}>
                <img
                  src={imagem}
                  alt={summary.name}
                  width={340}
                  height={474}
                  className="ficha__imagem"
                  onError={() => setArtFalhou(true)}
                />
                <CamadaFoil acabamento={acabamento} contexto="carta" />
              </div>
            ) : (
              // Mesma filosofia de `CardArt`: a carta desenhada pelo motor de
              // render nunca falha, então nenhuma queda de rede produz um buraco.
              <div className="ficha__procedural">
                <Card card={view} size="large" detailOnHover={false} />
              </div>
            )}

            {/* Só com escolha de verdade: impressão com um acabamento só não
                tem o que comparar, e a galeria já diz qual é no ladrilho. */}
            {destaque !== null && opcoesDoDestaque !== null && opcoesDoDestaque.length > 1 ? (
              <div className="ficha__acabamento">
                <SeletorDeAcabamento
                  opcoes={opcoesDoDestaque}
                  valor={acabamento}
                  onEscolher={(proximo) => setVisto({ printingId: destaque.printingId, acabamento: proximo })}
                  rotulo={`Ver ${summary.name} em cada acabamento desta impressão`}
                />
                <p className="acabamentos-nota">
                  Só para ver. Para usar no baralho, troque a arte da carta no editor.
                </p>
              </div>
            ) : null}
          </div>

          <div className="ficha__texto">
            <header className="ficha__topo">
              <div className="ficha__titulos">
                <div className="ficha__linha-nome">
                  <h2 className="ficha__nome">{summary.name}</h2>
                  <ManaCost cost={summary.manaCost} size="20px" />
                </div>
                <p className="ficha__tipo">{summary.typeLine}</p>
                <p className="mod-rotulo ficha__meta">
                  <SimboloDeColecao setCode={summary.setCode} raridade={summary.rarity} decorativo />
                  {summary.setCode.toUpperCase()} · {summary.rarity}
                  {temPT ? ` · ${summary.power}/${summary.toughness}` : ''}
                </p>
              </div>

              <div className="ficha__nav">
                <Botao
                  tamanho="compacto"
                  onClick={() => onIndex(index - 1)}
                  disabled={index === 0}
                  title="Carta anterior (←)"
                  aria-label="Carta anterior"
                  className="ficha__seta"
                >
                  <SetaEsquerda />
                </Botao>
                <span className="mod-numero ficha__posicao">
                  {index + 1} / {items.length}
                </span>
                <Botao
                  tamanho="compacto"
                  onClick={() => onIndex(index + 1)}
                  disabled={index + 1 >= items.length}
                  title="Próxima carta (→)"
                  aria-label="Próxima carta"
                  className="ficha__seta"
                >
                  <SetaDireita />
                </Botao>
                <Botao tamanho="compacto" onClick={onClose} className="ficha__fechar">
                  Fechar
                </Botao>
              </div>
            </header>

            {summary.oracleText.length > 0 ? (
              <p className="ficha__oraculo">
                <TextoComSimbolos texto={summary.oracleText} />
              </p>
            ) : null}

            {summary.playable ? (
              <div className="ficha__estado">
                <Pilula tom="sucesso" ponto>
                  Jogável
                </Pilula>
                <p className="ficha__estado-texto">
                  O compilador traduziu o texto para regras que o motor executa.
                </p>
              </div>
            ) : (
              <div className="ficha__estado">
                <Pilula ponto>Sem regras</Pilula>
                <p className="ficha__estado-texto">
                  Motivo: {summary.unsupportedReason ?? 'texto não compilado'}. A carta existe no
                  catálogo, mas fica fora de qualquer deck.
                </p>
              </div>
            )}

            <Secao titulo="Legalidade por formato">
              {erro !== null ? (
                <p className="ficha__nota ficha__nota--erro">Não deu para consultar: {erro}</p>
              ) : temLegalidade ? (
                <ul className="ficha__legalidade">
                  {FORMATOS.map((formato) => {
                    const bruto = legalidades[formato.chave]
                    if (bruto === undefined) return null
                    const veredito = VEREDITO[bruto] ?? { texto: bruto, tom: 'neutro' }
                    return (
                      <li key={formato.chave} className="ficha__formato">
                        <span>{formato.rotulo}</span>
                        <Pilula tom={veredito.tom} ponto className={veredito.classe}>
                          {veredito.texto}
                        </Pilula>
                      </li>
                    )
                  })}
                </ul>
              ) : (
                <p className="ficha__nota">
                  {oracleId === null
                    ? 'Carta curada em Lua: legalidade vem da validação estrutural, não do Scryfall.'
                    : 'consultando…'}
                </p>
              )}
            </Secao>

            {detail !== null && detail.keywords.length > 0 ? (
              <Secao titulo="Palavras-chave">
                <ul className="ficha__palavras">
                  {detail.keywords.map((palavra) => (
                    <li key={palavra}>
                      <Pilula>{palavra}</Pilula>
                    </li>
                  ))}
                </ul>
              </Secao>
            ) : null}

            <Secao titulo="Outras artes">
              <GaleriaDeImpressoes
                key={chaveDaCarta}
                oracleId={oracleId}
                nome={nome}
                selecionadaId={arte?.printingId ?? null}
                imagemExibida={summary.imageNormal}
                onEscolher={(p) => {
                  setArte(p)
                  setArtFalhou(false)
                }}
                onDestaque={setDestaque}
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
    <div className="ficha__tira">
      <h3 className="mod-rotulo ficha__tira-titulo">Outros resultados desta busca</h3>
      <div ref={tiraRef} className="ficha__tira-lista">
        {items.map((item, i) => {
          const ativo = i === index
          return (
            <button
              key={item.oracleId ?? item.name}
              type="button"
              data-ativo={ativo}
              aria-current={ativo ? 'true' : undefined}
              onClick={() => onIndex(i)}
              title={item.name}
              className={clsx(
                'mod-vidro mod-vidro--item mod-vidro--interativo ficha__resultado',
                ativo && 'mod-vidro--realce',
              )}
            >
              <span className="ficha__resultado-nome">{item.name}</span>
              <span className="ficha__resultado-meta">
                <SimboloDeColecao setCode={item.setCode} raridade={item.rarity} decorativo />
                {item.setCode.toUpperCase()}
                <ManaCost cost={item.manaCost} size="12px" />
              </span>
            </button>
          )
        })}
      </div>
    </div>
  )
}

function Secao({ titulo, children }: { titulo: string; children: ReactNode }): ReactElement {
  return (
    <section className="ficha__secao">
      <h3 className="mod-rotulo ficha__secao-titulo">{titulo}</h3>
      {children}
    </section>
  )
}
