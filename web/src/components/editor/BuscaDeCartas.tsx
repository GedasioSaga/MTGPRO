import { clsx } from 'clsx'
import { useCallback, useEffect, useMemo, useState } from 'react'
import type { ReactElement } from 'react'
import { fetchCardPage } from '../../net/api'
import type { CardSummary, ColorMode } from '../../net/api'
import { COLOR_CHIPS, toCardView } from '../hud/CardBrowser'
import { CardModal } from '../card/CardModal'
import { ManaCost } from '../card/ManaCost'
import { chaveDaCarta } from './deckModel'
import { TIPO_DECK, aceitaTipo, cargaAtual, encerrarArraste, iniciarArraste } from './arrastarCarta'
import type { Zona } from './deckModel'

/**
 * Resultados por página. Trinta linhas de texto cabem numa coluna de 1080px de
 * altura; a grade de arte do `CardBrowser` mostra 24 e ocupa a tela inteira,
 * porque lá a pergunta é "que carta é essa" e aqui é "qual eu adiciono agora".
 */
const POR_PAGINA = 30
/** Espera entre a última tecla e a busca — evita uma requisição por letra. */
const ESPERA_MS = 260

type FiltroJogavel = 'todas' | 'sim' | 'nao'

const ABAS_JOGAVEL: readonly { valor: FiltroJogavel; rotulo: string }[] = [
  { valor: 'todas', rotulo: 'Todas' },
  { valor: 'sim', rotulo: 'Jogáveis' },
  { valor: 'nao', rotulo: 'Sem regras' },
]

/**
 * Os tipos que `GET /api/cards` aceita em `type=`, na grafia que ela espera.
 *
 * A rota casa por **algum** dos tipos marcados, não por todos: marcar Criatura
 * e Terreno traz os dois conjuntos, e não só o terreno-criatura. É a mesma
 * semântica do `t:` do Scryfall com `or`.
 */
const TIPOS: readonly { valor: string; rotulo: string }[] = [
  { valor: 'creature', rotulo: 'Criatura' },
  { valor: 'instant', rotulo: 'Instantânea' },
  { valor: 'sorcery', rotulo: 'Feitiço' },
  { valor: 'artifact', rotulo: 'Artefato' },
  { valor: 'enchantment', rotulo: 'Encantamento' },
  { valor: 'planeswalker', rotulo: 'Planeswalker' },
  { valor: 'land', rotulo: 'Terreno' },
  { valor: 'battle', rotulo: 'Batalha' },
]

/** Custos oferecidos como botão. Acima de 7 a cauda é longa e rala demais. */
const CUSTOS: readonly number[] = [0, 1, 2, 3, 4, 5, 6, 7]

const RARIDADES: readonly { valor: string; rotulo: string }[] = [
  { valor: 'common', rotulo: 'Comum' },
  { valor: 'uncommon', rotulo: 'Incomum' },
  { valor: 'rare', rotulo: 'Rara' },
  { valor: 'mythic', rotulo: 'Mítica' },
]

export interface BuscaDeCartasProps {
  /** Cópias que o baralho inteiro já tem da carta, para a linha mostrar. */
  copiasDe: (chave: string) => number
  onAdicionar: (carta: CardSummary, zona: Zona) => void
  /** Só o Commander tem zona de comando; sem ela o botão não faz sentido. */
  permiteComandante: boolean
  /**
   * Carta sob o cursor (ou sob o foco do teclado), para a coluna da direita
   * desenhar a prévia. `null` quando o ponteiro sai da lista.
   *
   * A prévia vive LÁ, e não num tooltip que segue o cursor, porque numa lista
   * de 30 linhas o flutuante pisca a cada linha e tapa justamente as vizinhas
   * que o jogador está comparando. É a divisão que o MTGO usa.
   */
  onPreview?: (carta: CardSummary | null) => void
  /**
   * Chamado quando uma carta do baralho e SOLTA aqui: soltar no catalogo tira
   * do deck. E o gesto inverso do arrastar-para-dentro.
   */
  onRemoverDoDeck?: (zona: Zona, chave: string) => void
}

/**
 * O lado esquerdo do editor: achar a carta e mandá-la para o baralho.
 *
 * A busca é a mesma de `CardBrowser` — `GET /api/cards`, com texto, cor e
 * jogabilidade —, e é de propósito que a apresentação seja outra: aqui o
 * jogador percorre dezenas de candidatas por minuto, e uma grade de arte
 * mostraria seis por vez. A referência é a coleção do MTGO, que é uma tabela.
 */
export function BuscaDeCartas({
  copiasDe,
  onAdicionar,
  permiteComandante,
  onPreview,
  onRemoverDoDeck,
}: BuscaDeCartasProps): ReactElement {
  /** Cursor sobre a area, arrastando algo do baralho. */
  const [alvoDeDescarte, setAlvoDeDescarte] = useState(false)
  const [texto, setTexto] = useState('')
  const [comAtraso, setComAtraso] = useState('')
  const [cores, setCores] = useState<readonly string[]>([])
  const [jogavel, setJogavel] = useState<FiltroJogavel>('sim')
  const [offset, setOffset] = useState(0)

  const [tipos, setTipos] = useState<readonly string[]>([])
  const [custo, setCusto] = useState<number | null>(null)
  const [colecao, setColecao] = useState('')
  const [colecaoComAtraso, setColecaoComAtraso] = useState('')
  const [filtrosAbertos, setFiltrosAbertos] = useState(false)
  const [modoCor, setModoCor] = useState<ColorMode>('intersects')
  const [oraculo, setOraculo] = useState('')
  const [oraculoComAtraso, setOraculoComAtraso] = useState('')
  const [subtipo, setSubtipo] = useState('')
  const [subtipoComAtraso, setSubtipoComAtraso] = useState('')
  const [raridade, setRaridade] = useState<string | null>(null)

  /** Quantos filtros além do texto estão ativos — o selo do botão mostra. */
  const ativos =
    cores.length +
    tipos.length +
    (custo === null ? 0 : 1) +
    (colecaoComAtraso.trim() === '' ? 0 : 1) +
    (oraculoComAtraso.trim() === '' ? 0 : 1) +
    (subtipoComAtraso.trim() === '' ? 0 : 1) +
    (raridade === null ? 0 : 1) +
    (modoCor === 'intersects' ? 0 : 1)

  const [itens, setItens] = useState<readonly CardSummary[]>([])
  const [total, setTotal] = useState(0)
  const [carregando, setCarregando] = useState(false)
  const [erro, setErro] = useState<string | null>(null)

  /** Índice da carta aberta no painel; `null` = painel fechado. */
  const [aberta, setAberta] = useState<number | null>(null)

  // O painel recebe a PÁGINA inteira, não a carta clicada. É o que lhe dá a
  // navegação `‹ 3/30 ›` e a tira de outros resultados de graça — e foi
  // exatamente isso que fez este painel vencer a coleção do MTGO na comparação
  // cega. Passar uma carta só o transformaria de novo em beco sem saída.
  const views = useMemo(() => itens.map((c, i) => toCardView(c, offset + i)), [itens, offset])

  // Fechar a página de busca embaixo do painel deixaria um índice apontando
  // para carta que não existe mais.
  useEffect(() => setAberta(null), [itens])

  // O `CardModal` não escuta `Escape` de propósito: quem escuta é o dono, que é
  // o único que sabe se a tecla fecha o painel ou a tela inteira. Aqui o dono é
  // esta busca, e a fase de captura garante que o `Esc` do painel não escape
  // para o `VoltarAoMenu` da tela e abandone o editor.
  useEffect(() => {
    if (aberta === null) return
    const fecha = (e: KeyboardEvent): void => {
      if (e.key !== 'Escape') return
      e.stopPropagation()
      setAberta(null)
    }
    window.addEventListener('keydown', fecha, true)
    return () => window.removeEventListener('keydown', fecha, true)
  }, [aberta])

  const previa = useCallback(
    (carta: CardSummary | null) => {
      if (onPreview !== undefined) onPreview(carta)
    },
    [onPreview],
  )

  useEffect(() => {
    const timer = window.setTimeout(() => setComAtraso(texto), ESPERA_MS)
    return () => window.clearTimeout(timer)
  }, [texto])

  // Codigo de colecao tambem e digitado letra a letra, e cada letra sozinha
  // ('c', 'cm', 'cmm') e uma busca valida que ninguem pediu.
  useEffect(() => {
    const timer = window.setTimeout(() => setColecaoComAtraso(colecao), ESPERA_MS)
    return () => window.clearTimeout(timer)
  }, [colecao])

  useEffect(() => {
    const timer = window.setTimeout(() => setOraculoComAtraso(oraculo), ESPERA_MS)
    return () => window.clearTimeout(timer)
  }, [oraculo])

  useEffect(() => {
    const timer = window.setTimeout(() => setSubtipoComAtraso(subtipo), ESPERA_MS)
    return () => window.clearTimeout(timer)
  }, [subtipo])

  // Filtro novo recomeça da primeira página: manter o offset alto mostraria
  // "nenhum resultado" numa busca cheia de resultados.
  useEffect(() => {
    setOffset(0)
  }, [comAtraso, cores, jogavel, tipos, custo, colecaoComAtraso, modoCor, oraculoComAtraso, subtipoComAtraso, raridade])

  useEffect(() => {
    const controle = new AbortController()
    setCarregando(true)
    fetchCardPage(
      {
        text: comAtraso,
        colors: cores,
        playable: jogavel === 'todas' ? undefined : jogavel === 'sim',
        types: tipos,
        manaValue: custo ?? undefined,
        setCode: colecaoComAtraso,
        colorMode: modoCor,
        oracle: oraculoComAtraso,
        typeText: subtipoComAtraso,
        rarity: raridade ?? undefined,
        limit: POR_PAGINA,
        offset,
      },
      controle.signal,
    )
      .then((pagina) => {
        setItens(pagina.items)
        setTotal(pagina.total)
        setErro(null)
      })
      .catch((causa: unknown) => {
        if (controle.signal.aborted) return
        setItens([])
        setTotal(0)
        setErro(causa instanceof Error ? causa.message : 'falha ao consultar o catálogo')
      })
      .finally(() => {
        if (!controle.signal.aborted) setCarregando(false)
      })
    return () => controle.abort()
  }, [comAtraso, cores, jogavel, tipos, custo, colecaoComAtraso, modoCor, oraculoComAtraso, subtipoComAtraso, raridade, offset])

  function alternarTipo(valor: string): void {
    setTipos((atual) =>
      atual.includes(valor) ? atual.filter((t) => t !== valor) : [...atual, valor],
    )
  }

  function limparFiltros(): void {
    setCores([])
    setTipos([])
    setCusto(null)
    setColecao('')
    setModoCor('intersects')
    setOraculo('')
    setSubtipo('')
    setRaridade(null)
  }

  function alternarCor(letra: string): void {
    setCores((atual) =>
      atual.includes(letra) ? atual.filter((c) => c !== letra) : [...atual, letra],
    )
  }

  const pagina = Math.floor(offset / POR_PAGINA) + 1
  const paginas = Math.max(1, Math.ceil(total / POR_PAGINA))

  return (
    <section
      className={clsx('editor-coluna', alvoDeDescarte && 'editor-descarte-ativo')}
      aria-label="Buscar cartas"
      onDragOver={(e) => {
        if (onRemoverDoDeck === undefined || !aceitaTipo(e, TIPO_DECK)) return
        // Sem o preventDefault o navegador recusa o drop e o cursor mente.
        e.preventDefault()
        e.dataTransfer.dropEffect = 'move'
        setAlvoDeDescarte(true)
      }}
      onDragLeave={(e) => {
        // So apaga o realce quando o ponteiro sai da secao INTEIRA; sem esta
        // guarda ele pisca a cada linha atravessada por dentro.
        if (e.currentTarget.contains(e.relatedTarget as Node | null)) return
        setAlvoDeDescarte(false)
      }}
      onDrop={(e) => {
        setAlvoDeDescarte(false)
        const carga = cargaAtual()
        if (carga === null || carga.origem !== 'deck' || onRemoverDoDeck === undefined) return
        e.preventDefault()
        onRemoverDoDeck(carga.zona, carga.chave)
        encerrarArraste()
      }}
    >
      <header className="editor-coluna-topo">
        <h2 className="caps text-hud text-ink-muted">Catálogo</h2>
        <span className="text-[11.5px] text-ink-faint">
          {carregando ? 'buscando…' : `${total.toLocaleString('pt-BR')} resultado(s)`}
        </span>
      </header>

      <div className="flex flex-col gap-3 border-b border-edge-hair px-4 py-3">
        <input
          type="search"
          value={texto}
          onChange={(evento) => setTexto(evento.target.value)}
          placeholder="nome ou texto: dragon, counter target spell…"
          autoComplete="off"
          aria-label="Buscar por nome ou texto"
          className="metal-well w-full rounded-md px-3 py-2 text-[13px] text-ink-strong outline-none placeholder:text-ink-faint focus:ring-1 focus:ring-accent/60"
        />

        <div className="flex flex-wrap items-center gap-x-4 gap-y-2">
          <div className="flex gap-1" role="group" aria-label="Cor">
            {COLOR_CHIPS.map((chip) => {
              const ligado = cores.includes(chip.letter)
              return (
                <button
                  key={chip.letter}
                  type="button"
                  aria-pressed={ligado}
                  title={chip.label}
                  onClick={() => alternarCor(chip.letter)}
                  className={clsx(
                    'grid size-7 cursor-pointer place-items-center rounded-full text-[11px] font-semibold',
                    'ring-1 ring-inset transition-[background-color,color] duration-[var(--duration-micro)]',
                    ligado ? 'ring-accent/70' : 'ring-edge-hair hover:bg-white/8',
                  )}
                  style={ligado ? { background: chip.ink, color: '#16161b' } : { color: chip.ink }}
                >
                  {chip.letter}
                </button>
              )
            })}
          </div>

          <div className="metal-well flex gap-1 rounded-md p-0.5" role="radiogroup" aria-label="Jogabilidade">
            {ABAS_JOGAVEL.map((aba) => (
              <button
                key={aba.valor}
                type="button"
                role="radio"
                aria-checked={jogavel === aba.valor}
                onClick={() => setJogavel(aba.valor)}
                className={clsx(
                  'cursor-pointer rounded-sm px-2.5 py-1 text-[11px] font-semibold',
                  'transition-[background-color,color] duration-[var(--duration-micro)]',
                  jogavel === aba.valor
                    ? 'bg-accent text-ink-inverse'
                    : 'text-ink-muted hover:bg-white/8 hover:text-ink-strong',
                )}
              >
                {aba.rotulo}
              </button>
            ))}
          </div>

          <button
            type="button"
            aria-expanded={filtrosAbertos}
            aria-controls="editor-filtros"
            onClick={() => setFiltrosAbertos((v) => !v)}
            className={clsx(
              'ml-auto cursor-pointer rounded-md px-2.5 py-1 text-[11px] font-semibold',
              'border transition-[background-color,color] duration-[var(--duration-micro)]',
              ativos > 0 || filtrosAbertos
                ? 'border-accent/60 text-accent-bright'
                : 'border-edge-hair text-ink-muted hover:text-ink-strong',
            )}
          >
            Filtros
            {ativos > 0 ? (
              <span className="ml-1.5 rounded-full bg-accent px-1.5 text-[10px] text-ink-inverse">
                {ativos}
              </span>
            ) : null}
          </button>
        </div>

        {filtrosAbertos ? (
          <div id="editor-filtros" className="editor-filtros">
            <label>
              {/* Separado da busca de cima de propósito: procurar "flying" lá
                  traz Flying Men pelo NOME, que não é o que quem procura
                  habilidade quer. É a distinção entre a caixa larga e o `o:`
                  do Scryfall. */}
              <span className="editor-filtro-rotulo">No texto de regras</span>
              <input
                type="text"
                value={oraculo}
                onChange={(e) => setOraculo(e.target.value)}
                placeholder="flying, draw a card, sacrifice…"
                autoComplete="off"
                className="metal-well w-full rounded-md px-2.5 py-1.5 text-[12px] text-ink-strong outline-none placeholder:text-ink-faint focus:ring-1 focus:ring-accent/60"
              />
            </label>

            <label>
              <span className="editor-filtro-rotulo">Combinação de cores</span>
              <select
                value={modoCor}
                onChange={(e) => setModoCor(e.target.value as ColorMode)}
                className="metal-well w-full cursor-pointer rounded-md px-2.5 py-1.5 text-[12px] text-ink-strong outline-none focus:ring-1 focus:ring-accent/60"
              >
                <option value="intersects">Contém alguma das marcadas</option>
                <option value="exactly">Exatamente estas cores</option>
                <option value="including">Inclui estas, pode ter outras</option>
                <option value="atmost">No máximo estas (incolor entra)</option>
              </select>
            </label>

            <div>
              <p className="editor-filtro-rotulo">Tipo</p>
              <div className="flex flex-wrap gap-1">
                {TIPOS.map((t) => {
                  const ligado = tipos.includes(t.valor)
                  return (
                    <button
                      key={t.valor}
                      type="button"
                      aria-pressed={ligado}
                      onClick={() => alternarTipo(t.valor)}
                      className={clsx('editor-chip', ligado && 'editor-chip-ligado')}
                    >
                      {t.rotulo}
                    </button>
                  )
                })}
              </div>
            </div>

            <div>
              {/* Custo EXATO, e o rótulo diz isso. A rota tem `mana_value_max`
                  no `CardQuery` mas o fixa em `None`, então "até N" não existe
                  do lado do cliente — oferecer o botão seria filtro que mente. */}
              <p className="editor-filtro-rotulo">Custo de mana (exato)</p>
              <div className="flex flex-wrap gap-1">
                {CUSTOS.map((n) => {
                  const ligado = custo === n
                  return (
                    <button
                      key={n}
                      type="button"
                      aria-pressed={ligado}
                      onClick={() => setCusto(ligado ? null : n)}
                      className={clsx('editor-chip w-8 justify-center', ligado && 'editor-chip-ligado')}
                    >
                      {n === 7 ? '7' : n}
                    </button>
                  )
                })}
              </div>
            </div>

            <div>
              <p className="editor-filtro-rotulo">Raridade</p>
              <div className="flex flex-wrap gap-1">
                {RARIDADES.map((r) => {
                  const ligado = raridade === r.valor
                  return (
                    <button
                      key={r.valor}
                      type="button"
                      aria-pressed={ligado}
                      onClick={() => setRaridade(ligado ? null : r.valor)}
                      className={clsx('editor-chip', ligado && 'editor-chip-ligado')}
                    >
                      {r.rotulo}
                    </button>
                  )
                })}
              </div>
            </div>

            <label>
              {/* Subtipo não cabe em `type=`: `CardType` só tem os tipos
                  maiores. A linha de tipo por substring é o que alcança
                  "Dragon", "Equipment", "Saga". */}
              <span className="editor-filtro-rotulo">Subtipo ou linha de tipo</span>
              <input
                type="text"
                value={subtipo}
                onChange={(e) => setSubtipo(e.target.value)}
                placeholder="Dragon, Equipment, Saga…"
                autoComplete="off"
                className="metal-well w-full rounded-md px-2.5 py-1.5 text-[12px] text-ink-strong outline-none placeholder:text-ink-faint focus:ring-1 focus:ring-accent/60"
              />
            </label>

            <div className="flex items-end gap-2">
              <label className="flex-1">
                <span className="editor-filtro-rotulo">Coleção</span>
                <input
                  type="text"
                  value={colecao}
                  onChange={(e) => setColecao(e.target.value)}
                  placeholder="cmm, war, ltr…"
                  autoComplete="off"
                  maxLength={8}
                  className="metal-well w-full rounded-md px-2.5 py-1.5 text-[12px] text-ink-strong outline-none placeholder:text-ink-faint focus:ring-1 focus:ring-accent/60"
                />
              </label>
              <button
                type="button"
                onClick={limparFiltros}
                disabled={ativos === 0}
                className="editor-chip disabled:cursor-default disabled:opacity-35"
              >
                Limpar
              </button>
            </div>
          </div>
        ) : null}
      </div>

      <div className="editor-rolagem" data-testid="editor-resultados">
        {erro !== null ? (
          <p className="px-4 py-3 text-[12.5px] text-ink-muted">
            Não deu para consultar o catálogo: {erro}. O <code>mtg-server</code> está no ar?
          </p>
        ) : itens.length === 0 && !carregando ? (
          <p className="px-4 py-3 text-[12.5px] text-ink-muted">Nenhuma carta para esses filtros.</p>
        ) : (
          <ul className="m-0 list-none p-0">
            {itens.map((carta, indice) => {
              const chave = chaveDaCarta(carta.oracleId, carta.name)
              const copias = copiasDe(chave)
              const lendaria =
                carta.typeLine.toLowerCase().includes('legendary') &&
                carta.typeLine.toLowerCase().includes('creature')
              return (
                <li
                  key={chave}
                  className="editor-linha-busca"
                  // A linha inteira é o gatilho, e não um botão "detalhes": num
                  // catálogo de 33 mil cartas o jogador abre dezenas por minuto,
                  // e um alvo de 16px por linha custa mais que a linha toda.
                  role="button"
                  tabIndex={0}
                  aria-label={`Ver ${carta.name} em detalhe`}
                  onClick={() => setAberta(indice)}
                  onKeyDown={(e) => {
                    if (e.key !== 'Enter' && e.key !== ' ') return
                    e.preventDefault()
                    setAberta(indice)
                  }}
                  // Foco também dispara a prévia: quem navega por teclado vê a
                  // mesma coisa que quem navega pelo mouse.
                  draggable
                  onDragStart={(e) => iniciarArraste(e, { origem: 'catalogo', carta })}
                  onDragEnd={encerrarArraste}
                  onMouseEnter={() => previa(carta)}
                  onFocus={() => previa(carta)}
                  onMouseLeave={() => previa(null)}
                  onBlur={() => previa(null)}
                >
                  {carta.imageArtCrop === null ? (
                    <span className="editor-arte-vazia" aria-hidden />
                  ) : (
                    <img
                      src={carta.imageArtCrop}
                      alt=""
                      loading="lazy"
                      className="editor-arte-mini"
                    />
                  )}

                  <div className="min-w-0">
                    <div className="flex items-baseline gap-2">
                      <span className="truncate text-[12.5px] font-semibold text-ink-strong" title={carta.name}>
                        {carta.name}
                      </span>
                      <ManaCost cost={carta.manaCost} size="13px" className="shrink-0" />
                      {copias > 0 ? (
                        <span className="ml-auto shrink-0 text-[11px] text-accent-bright">
                          {copias}x no deck
                        </span>
                      ) : null}
                    </div>
                    <div className="flex items-center gap-2 text-[10.5px] text-ink-faint">
                      <span className="truncate" title={carta.typeLine}>
                        {carta.typeLine}
                      </span>
                      <span className="shrink-0">· {carta.setCode.toUpperCase()}</span>
                      {carta.playable ? null : (
                        <span
                          className="shrink-0 text-[#c9a227]"
                          title={carta.unsupportedReason ?? 'texto não compilado'}
                        >
                          · sem regras
                        </span>
                      )}
                    </div>
                  </div>

                  <div className="editor-acoes">
                    <button
                      type="button"
                      title="Adicionar ao deck principal"
                      aria-label={`Adicionar ${carta.name} ao deck principal`}
                      onClick={(e) => {
                        // Sem isto, somar ao deck abriria o painel junto:
                        // o clique do botao sobe para a linha, que e o gatilho.
                        e.stopPropagation()
                        onAdicionar(carta, 'principal')
                      }}
                      className="editor-botao-mini"
                    >
                      +
                    </button>
                    <button
                      type="button"
                      title="Adicionar à reserva"
                      aria-label={`Adicionar ${carta.name} à reserva`}
                      onClick={(e) => {
                        // Sem isto, somar ao deck abriria o painel junto:
                        // o clique do botao sobe para a linha, que e o gatilho.
                        e.stopPropagation()
                        onAdicionar(carta, 'reserva')
                      }}
                      className="editor-botao-mini"
                    >
                      SB
                    </button>
                    {permiteComandante && lendaria ? (
                      <button
                        type="button"
                        title="Tornar comandante"
                        aria-label={`Tornar ${carta.name} o comandante`}
                        onClick={(e) => {
                        // Sem isto, somar ao deck abriria o painel junto:
                        // o clique do botao sobe para a linha, que e o gatilho.
                        e.stopPropagation()
                        onAdicionar(carta, 'comandante')
                      }}
                        className="editor-botao-mini"
                      >
                        ★
                      </button>
                    ) : null}
                  </div>
                </li>
              )
            })}
          </ul>
        )}
      </div>

      <footer className="flex shrink-0 items-center justify-center gap-3 border-t border-edge-hair px-4 py-2.5">
        <button
          type="button"
          onClick={() => setOffset((valor) => Math.max(0, valor - POR_PAGINA))}
          disabled={offset === 0}
          className="metal-plate caps cursor-pointer rounded-md px-3 py-1.5 text-[11px] text-ink disabled:cursor-default disabled:opacity-35"
        >
          Anterior
        </button>
        <span className="text-[11.5px] text-ink-muted">
          {pagina} / {paginas.toLocaleString('pt-BR')}
        </span>
        <button
          type="button"
          onClick={() => setOffset((valor) => (valor + POR_PAGINA < total ? valor + POR_PAGINA : valor))}
          disabled={offset + POR_PAGINA >= total}
          className="metal-plate caps cursor-pointer rounded-md px-3 py-1.5 text-[11px] text-ink disabled:cursor-default disabled:opacity-35"
        >
          Próxima
        </button>
      </footer>

      {aberta !== null && views[aberta] !== undefined ? (
        <CardModal
          items={itens}
          views={views}
          index={aberta}
          onIndex={setAberta}
          onClose={() => setAberta(null)}
        />
      ) : null}
    </section>
  )
}
