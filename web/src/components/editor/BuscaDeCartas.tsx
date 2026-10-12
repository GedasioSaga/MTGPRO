import { clsx } from 'clsx'
import { AnimatePresence, motion } from 'motion/react'
import { Fragment, useCallback, useEffect, useMemo, useState } from 'react'
import type { CSSProperties, MouseEvent, ReactElement } from 'react'
import type { Transition } from 'motion/react'
import { fetchCardPage } from '../../net/api'
import type { CardSearch, CardSummary, ColorMode } from '../../net/api'
import { Seletor, estiloCascata, useMovimentoReduzido } from '../../design/moderno'
import type { OpcaoSeletor } from '../../design/moderno'
import type { CardView } from '../../types/protocol'
import { COLOR_CHIPS, toCardView } from '../hud/CardBrowser'
import { Card } from '../card/Card'
import { CardModal } from '../card/CardModal'
import { ManaCost } from '../card/ManaCost'
import { SimboloDeColecao } from '../card/SimboloDeColecao'
import { classeDoTipo } from '../card/simbolos'
import { chaveDaCarta } from './deckModel'
import { TIPO_DECK, aceitaTipo, cargaAtual, encerrarArraste, iniciarArraste } from './arrastarCarta'
import type { Zona } from './deckModel'
import { Chevron, IconeBusca, IconeFiltros, IconeMais, SetaDireita, SetaEsquerda } from './icones'
import {
  LARGURA_MINIMA_DA_CARTA,
  armazenamentoDoNavegador,
  gravarVista,
  lerVista,
} from './modoDoCatalogo'
import type { ModoDoCatalogo, VistaDoCatalogo, ZoomDoCatalogo } from './modoDoCatalogo'
import { LIMITE_DOS_BASICOS, LINHA_DOS_BASICOS, filtrarBasicos } from './terrenosBasicos'

/**
 * Resultados por página. Trinta linhas de texto cabem numa coluna de 1080px de
 * altura; a grade de arte do `CardBrowser` mostra 24 e ocupa a tela inteira,
 * porque lá a pergunta é "que carta é essa" e aqui é "qual eu adiciono agora".
 */
const POR_PAGINA = 30
/** Espera entre a última tecla e a busca — evita uma requisição por letra. */
const ESPERA_MS = 260

type FiltroJogavel = 'todas' | 'sim' | 'nao'

const ABAS_JOGAVEL: readonly OpcaoSeletor<FiltroJogavel>[] = [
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

const MODOS: readonly OpcaoSeletor<ModoDoCatalogo>[] = [
  { valor: 'lista', rotulo: 'Lista', dica: 'Denso: nome, custo, tipo e coleção' },
  { valor: 'cartas', rotulo: 'Cartas', dica: 'Só a imagem da carta, em grade' },
]

const ZOOMS: readonly OpcaoSeletor<ZoomDoCatalogo>[] = [
  { valor: 'p', rotulo: 'P', dica: 'Pequeno: mais cartas por linha' },
  { valor: 'm', rotulo: 'M', dica: 'Médio' },
  { valor: 'g', rotulo: 'G', dica: 'Grande: dá para ler a carta' },
]

/** `--mod-ease-out` da base. */
const EASE_OUT = [0.23, 1, 0.32, 1] as const
/** Abrir os filtros empurra a lista: curto, e a altura é a única saída aqui. */
const ABRIR_FILTROS: Transition = { duration: 0.22, ease: EASE_OUT }
const FADE: Transition = { duration: 0.16, ease: 'easeOut' }

export interface BuscaDeCartasProps {
  /** Cópias que o baralho inteiro já tem da carta, para a linha mostrar. */
  copiasDe: (chave: string) => number
  onAdicionar: (carta: CardSummary, zona: Zona) => void
  /** Só o Commander tem zona de comando; sem ela o botão não faz sentido. */
  permiteComandante: boolean
  /**
   * Carta sob o cursor (ou sob o foco do teclado), para a coluna da direita
   * pôr em foco. `null` quando o ponteiro sai da lista.
   *
   * A carta em foco vive LÁ, e não num tooltip que segue o cursor, porque numa
   * lista de 30 linhas o flutuante pisca a cada linha e tapa justamente as
   * vizinhas que o jogador está comparando. É a divisão que o MTGO usa.
   */
  onPreview?: (carta: CardSummary | null) => void
  /**
   * Chamado quando uma carta do baralho e SOLTA aqui: soltar no catalogo tira
   * do deck. E o gesto inverso do arrastar-para-dentro.
   */
  onRemoverDoDeck?: (zona: Zona, chave: string) => void
  className?: string
  style?: CSSProperties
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
  className,
  style,
}: BuscaDeCartasProps): ReactElement {
  const reduzido = useMovimentoReduzido()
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
  /**
   * O atalho "Terreno básico": só os cinco. Exclui os outros chips de tipo
   * porque a semântica deles é "algum dos tipos" — Criatura + Terreno básico
   * leria como "criaturas OU básicos", e isso o servidor não sabe responder.
   */
  const [soBasicos, setSoBasicos] = useState(false)

  /** Quantos filtros além do texto estão ativos — o selo do botão mostra. */
  const ativos =
    cores.length +
    tipos.length +
    (soBasicos ? 1 : 0) +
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
  /**
   * Páginas que já chegaram. Só a PRIMEIRA entra em cascata: a busca troca a
   * lista dezenas de vezes por minuto, e animar cada troca seria atraso.
   */
  const [cargas, setCargas] = useState(0)

  /** Índice da carta aberta no painel; `null` = painel fechado. */
  const [aberta, setAberta] = useState<number | null>(null)

  /** Lista ou cartas, e o zoom da grade. Lida uma vez, na montagem. */
  const [vista, setVista] = useState<VistaDoCatalogo>(() => lerVista(armazenamentoDoNavegador()))
  /**
   * Trocar de modo remonta os itens, e a cascata da primeira página tocaria de
   * novo a cada troca. A troca é instantânea, como Lista ↔ Grade no baralho:
   * vem também das setas do seletor, e ação de teclado não anima.
   */
  const [trocouDeModo, setTrocouDeModo] = useState(false)

  function mudarVista(nova: VistaDoCatalogo): void {
    setVista(nova)
    // Falhar ao gravar não é erro de tela: a escolha vale até recarregar.
    gravarVista(armazenamentoDoNavegador(), nova)
  }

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
  }, [comAtraso, cores, jogavel, tipos, soBasicos, custo, colecaoComAtraso, modoCor, oraculoComAtraso, subtipoComAtraso, raridade])

  useEffect(() => {
    const controle = new AbortController()
    setCarregando(true)
    const busca: CardSearch = {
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
    }
    // Básico é incolor (`colors` vazio): mandar a cor ao servidor zeraria o
    // resultado. A cor e o subtipo digitado recortam no cliente, em cima das
    // sete cartas que `Basic Land` devolve (`terrenosBasicos.ts`).
    const consulta: CardSearch = soBasicos
      ? {
          ...busca,
          colors: [],
          colorMode: 'intersects',
          types: [],
          typeText: LINHA_DOS_BASICOS,
          limit: LIMITE_DOS_BASICOS,
          offset: 0,
        }
      : busca
    fetchCardPage(consulta, controle.signal)
      .then((pagina) => {
        const recebidos = soBasicos
          ? filtrarBasicos(pagina.items, { cores, linha: subtipoComAtraso })
          : pagina.items
        setItens(recebidos)
        setTotal(soBasicos ? recebidos.length : pagina.total)
        setErro(null)
        setCargas((n) => n + 1)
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
  }, [comAtraso, cores, jogavel, tipos, soBasicos, custo, colecaoComAtraso, modoCor, oraculoComAtraso, subtipoComAtraso, raridade, offset])

  function alternarTipo(valor: string): void {
    setSoBasicos(false)
    setTipos((atual) =>
      atual.includes(valor) ? atual.filter((t) => t !== valor) : [...atual, valor],
    )
  }

  function alternarBasicos(): void {
    const ligar = !soBasicos
    setSoBasicos(ligar)
    if (ligar) setTipos([])
  }

  function limparFiltros(): void {
    setCores([])
    setTipos([])
    setSoBasicos(false)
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
  const cascata = cargas === 1 && !trocouDeModo

  return (
    <section
      className={clsx(
        'mod-vidro editor-painel editor-catalogo',
        alvoDeDescarte && 'editor-descarte-ativo',
        className,
      )}
      style={style}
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
      <header className="editor-painel__topo">
        <h2 className="editor-painel__titulo">Catálogo</h2>
        <span className="editor-painel__conta">
          {carregando ? 'buscando…' : `${total.toLocaleString('pt-BR')} resultado(s)`}
        </span>
        <Seletor
          rotulo="Como ver o catálogo"
          opcoes={MODOS}
          valor={vista.modo}
          onEscolher={(modo) => {
            setTrocouDeModo(true)
            mudarVista({ ...vista, modo })
          }}
          compacto
          className="editor-painel__direita"
        />
      </header>

      {/* Faixa própria, e não no topo: os dois seletores lado a lado não cabem
          com "N resultado(s)" no painel de 1280 a 1600 sem cortar a contagem.
          Fica logo abaixo do seletor de modo porque é uma opção dele. */}
      {vista.modo === 'cartas' ? (
        <div className="editor-grade-zoom">
          <span className="editor-grade-zoom__rotulo" id="editor-grade-zoom-rotulo">
            Tamanho
          </span>
          <Seletor
            rotulo="Tamanho das cartas"
            aria-labelledby="editor-grade-zoom-rotulo"
            opcoes={ZOOMS}
            valor={vista.zoom}
            onEscolher={(zoom) => mudarVista({ ...vista, zoom })}
            compacto
          />
        </div>
      ) : null}

      <div className="editor-catalogo__controles">
        <div className="editor-catalogo__busca">
          <div className="editor-campo-busca">
            <IconeBusca className="editor-campo-busca__icone" />
            <input
              type="search"
              value={texto}
              onChange={(evento) => setTexto(evento.target.value)}
              placeholder="nome ou texto: dragon, counter target spell…"
              autoComplete="off"
              aria-label="Buscar por nome ou texto"
              className="mod-campo editor-campo-busca__campo"
            />
          </div>

          <button
            type="button"
            aria-expanded={filtrosAbertos}
            aria-controls="editor-filtros"
            onClick={() => setFiltrosAbertos((v) => !v)}
            className={clsx(
              'editor-botao-filtros mod-pressionavel',
              (ativos > 0 || filtrosAbertos) && 'editor-botao-filtros--ativo',
            )}
          >
            <IconeFiltros className="editor-botao-filtros__icone" />
            Filtros
            {ativos > 0 ? <span className="editor-botao-filtros__selo">{ativos}</span> : null}
          </button>
        </div>

        <div className="editor-catalogo__linha">
          <div className="editor-cores" role="group" aria-label="Cor">
            {COLOR_CHIPS.map((chip) => {
              const ligado = cores.includes(chip.letter)
              return (
                <button
                  key={chip.letter}
                  type="button"
                  aria-pressed={ligado}
                  aria-label={chip.label}
                  title={chip.label}
                  onClick={() => alternarCor(chip.letter)}
                  className={clsx('editor-cor mod-pressionavel', `editor-cor--${chip.letter.toLowerCase()}`)}
                >
                  <i
                    className={`ms ms-${chip.letter.toLowerCase()} ms-cost editor-cor__simbolo`}
                    aria-hidden="true"
                  />
                </button>
              )
            })}
          </div>

          <Seletor
            rotulo="Jogabilidade"
            opcoes={ABAS_JOGAVEL}
            valor={jogavel}
            onEscolher={setJogavel}
            compacto
          />
        </div>

        <AnimatePresence initial={false}>
          {filtrosAbertos ? (
            <motion.div
              key="filtros"
              id="editor-filtros"
              className="editor-filtros-casca"
              initial={reduzido ? { opacity: 0 } : { height: 0, opacity: 0 }}
              animate={reduzido ? { opacity: 1 } : { height: 'auto', opacity: 1 }}
              exit={reduzido ? { opacity: 0 } : { height: 0, opacity: 0 }}
              transition={reduzido ? FADE : ABRIR_FILTROS}
            >
              <div className="editor-filtros">
                <label className="editor-filtro">
                  {/* Separado da busca de cima de propósito: procurar "flying" lá
                      traz Flying Men pelo NOME, que não é o que quem procura
                      habilidade quer. É a distinção entre a caixa larga e o `o:`
                      do Scryfall. */}
                  <span className="editor-filtro__rotulo">No texto de regras</span>
                  <input
                    type="text"
                    value={oraculo}
                    onChange={(e) => setOraculo(e.target.value)}
                    placeholder="flying, draw a card, sacrifice…"
                    autoComplete="off"
                    className="mod-campo editor-campo-pequeno"
                  />
                </label>

                <label className="editor-filtro">
                  <span className="editor-filtro__rotulo">Combinação de cores</span>
                  <span className="editor-select">
                    <select
                      value={modoCor}
                      onChange={(e) => setModoCor(e.target.value as ColorMode)}
                      className="mod-campo editor-campo-pequeno editor-select__campo"
                    >
                      <option value="intersects">Contém alguma das marcadas</option>
                      <option value="exactly">Exatamente estas cores</option>
                      <option value="including">Inclui estas, pode ter outras</option>
                      <option value="atmost">No máximo estas (incolor entra)</option>
                    </select>
                    <Chevron className="editor-select__chevron" />
                  </span>
                </label>

                <div className="editor-filtro" role="group" aria-labelledby="editor-filtro-tipo">
                  <p className="editor-filtro__rotulo" id="editor-filtro-tipo">
                    Tipo
                  </p>
                  <div className="editor-chips">
                    {TIPOS.map((t) => {
                      const ligado = tipos.includes(t.valor)
                      return (
                        <Fragment key={t.valor}>
                          <button
                            type="button"
                            aria-pressed={ligado}
                            onClick={() => alternarTipo(t.valor)}
                            className="editor-chip mod-pressionavel"
                          >
                            <i className={clsx('ms', classeDoTipo(t.valor), 'editor-chip__icone')} aria-hidden="true" />
                            {t.rotulo}
                          </button>
                          {/* Colado no Terreno: é o recorte dele que o jogador
                              procura quando completa a base de mana. */}
                          {t.valor === 'land' ? (
                            <button
                              type="button"
                              aria-pressed={soBasicos}
                              onClick={alternarBasicos}
                              title="Só Plains, Island, Swamp, Mountain e Forest"
                              className="editor-chip mod-pressionavel"
                            >
                              <i className={clsx('ms', classeDoTipo('land'), 'editor-chip__icone')} aria-hidden="true" />
                              Terreno básico
                            </button>
                          ) : null}
                        </Fragment>
                      )
                    })}
                  </div>
                </div>

                <div className="editor-filtro" role="group" aria-labelledby="editor-filtro-custo">
                  {/* Custo EXATO, e o rótulo diz isso. A rota tem `mana_value_max`
                      no `CardQuery` mas o fixa em `None`, então "até N" não existe
                      do lado do cliente — oferecer o botão seria filtro que mente. */}
                  <p className="editor-filtro__rotulo" id="editor-filtro-custo">
                    Custo de mana (exato)
                  </p>
                  <div className="editor-chips">
                    {CUSTOS.map((n) => {
                      const ligado = custo === n
                      return (
                        <button
                          key={n}
                          type="button"
                          aria-pressed={ligado}
                          onClick={() => setCusto(ligado ? null : n)}
                          className="editor-chip editor-chip--numero mod-pressionavel"
                        >
                          {n}
                        </button>
                      )
                    })}
                  </div>
                </div>

                <div className="editor-filtro" role="group" aria-labelledby="editor-filtro-raridade">
                  <p className="editor-filtro__rotulo" id="editor-filtro-raridade">
                    Raridade
                  </p>
                  <div className="editor-chips">
                    {RARIDADES.map((r) => {
                      const ligado = raridade === r.valor
                      return (
                        <button
                          key={r.valor}
                          type="button"
                          aria-pressed={ligado}
                          onClick={() => setRaridade(ligado ? null : r.valor)}
                          className="editor-chip mod-pressionavel"
                        >
                          {r.rotulo}
                        </button>
                      )
                    })}
                  </div>
                </div>

                <label className="editor-filtro">
                  {/* Subtipo não cabe em `type=`: `CardType` só tem os tipos
                      maiores. A linha de tipo por substring é o que alcança
                      "Dragon", "Equipment", "Saga". */}
                  <span className="editor-filtro__rotulo">Subtipo ou linha de tipo</span>
                  <input
                    type="text"
                    value={subtipo}
                    onChange={(e) => setSubtipo(e.target.value)}
                    placeholder="Dragon, Equipment, Saga…"
                    autoComplete="off"
                    className="mod-campo editor-campo-pequeno"
                  />
                </label>

                <div className="editor-filtro editor-filtro--linha">
                  <label className="editor-filtro editor-filtro--cresce">
                    <span className="editor-filtro__rotulo">Coleção</span>
                    <input
                      type="text"
                      value={colecao}
                      onChange={(e) => setColecao(e.target.value)}
                      placeholder="cmm, war, ltr…"
                      autoComplete="off"
                      maxLength={8}
                      className="mod-campo editor-campo-pequeno"
                    />
                  </label>
                  <button
                    type="button"
                    onClick={limparFiltros}
                    disabled={ativos === 0}
                    title={ativos === 0 ? 'Nenhum filtro ativo para limpar' : undefined}
                    className="mod-botao mod-botao--fantasma editor-filtros__limpar"
                  >
                    Limpar filtros
                  </button>
                </div>
              </div>
            </motion.div>
          ) : null}
        </AnimatePresence>
      </div>

      <div
        className={clsx(
          'editor-rolagem editor-catalogo__resultados',
          vista.modo === 'cartas' && 'editor-grade-rolagem',
        )}
        data-testid="editor-resultados"
      >
        {erro !== null ? (
          <p className="editor-aviso-lista editor-aviso-lista--erro" role="alert">
            Não deu para consultar o catálogo: {erro}. O <code>mtg-server</code> está no ar?
          </p>
        ) : itens.length === 0 && !carregando ? (
          <div className="editor-aviso-lista">
            <p>Nenhuma carta para esses filtros.</p>
            {ativos > 0 ? (
              <button type="button" onClick={limparFiltros} className="mod-botao mod-botao--fantasma">
                Limpar filtros
              </button>
            ) : null}
          </div>
        ) : vista.modo === 'cartas' ? (
          <ul
            className="editor-grade-cartas"
            data-zoom={vista.zoom}
            style={{ '--carta-min': `${LARGURA_MINIMA_DA_CARTA[vista.zoom]}px` } as CSSProperties}
            aria-busy={carregando}
          >
            {itens.map((carta, indice) => {
              const chave = chaveDaCarta(carta.oracleId, carta.name)
              return (
                <CartaDaGrade
                  key={chave}
                  carta={carta}
                  view={views[indice]}
                  copias={copiasDe(chave)}
                  permiteComandante={permiteComandante}
                  onAdicionar={onAdicionar}
                  onAbrir={() => setAberta(indice)}
                  onPrevia={previa}
                  cascata={cascata}
                  indice={indice}
                />
              )
            })}
          </ul>
        ) : (
          <ul className="editor-resultados" aria-busy={carregando}>
            {itens.map((carta, indice) => {
              const chave = chaveDaCarta(carta.oracleId, carta.name)
              const copias = copiasDe(chave)
              return (
                <li
                  key={chave}
                  className={clsx('editor-linha-busca', cascata && 'mod-entrada')}
                  style={cascata ? estiloCascata(indice) : undefined}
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
                    <span className="editor-arte-mini editor-arte-mini--vazia" aria-hidden />
                  ) : (
                    <img
                      src={carta.imageArtCrop}
                      alt=""
                      loading="lazy"
                      draggable={false}
                      className="editor-arte-mini"
                    />
                  )}

                  <div className="editor-linha-busca__info">
                    <div className="editor-linha-busca__nome">
                      <span className="truncate" title={carta.name}>
                        {carta.name}
                      </span>
                      <ManaCost cost={carta.manaCost} size="14px" className="shrink-0" />
                    </div>
                    <div className="editor-linha-busca__meta">
                      <span className="truncate" title={carta.typeLine}>
                        {carta.typeLine}
                      </span>
                      <span className="shrink-0">
                        · <SimboloDeColecao setCode={carta.setCode} raridade={carta.rarity} decorativo />
                        {carta.setCode.toUpperCase()}
                      </span>
                      {carta.playable ? null : (
                        <span
                          className="editor-linha-busca__sem-regras"
                          title={carta.unsupportedReason ?? 'texto não compilado'}
                        >
                          · sem regras
                        </span>
                      )}
                      {copias > 0 ? (
                        <span className="editor-linha-busca__copias">{copias}x no deck</span>
                      ) : null}
                    </div>
                  </div>

                  <AcoesDaCarta
                    carta={carta}
                    permiteComandante={permiteComandante}
                    onAdicionar={onAdicionar}
                    className="editor-linha-busca__acoes"
                  />
                </li>
              )
            })}
          </ul>
        )}
      </div>

      <footer className="editor-paginacao">
        <button
          type="button"
          onClick={() => setOffset((valor) => Math.max(0, valor - POR_PAGINA))}
          disabled={offset === 0}
          aria-label="Página anterior"
          title="Página anterior"
          className="mod-botao mod-botao--secundario mod-botao--compacto editor-paginacao__botao"
        >
          <SetaEsquerda />
        </button>
        <span className="editor-paginacao__texto mod-numero">
          {pagina} / {paginas.toLocaleString('pt-BR')}
        </span>
        <button
          type="button"
          onClick={() => setOffset((valor) => (valor + POR_PAGINA < total ? valor + POR_PAGINA : valor))}
          disabled={offset + POR_PAGINA >= total}
          aria-label="Próxima página"
          title="Próxima página"
          className="mod-botao mod-botao--secundario mod-botao--compacto editor-paginacao__botao"
        >
          <SetaDireita />
        </button>
      </footer>

      <div className="editor-dica-solta editor-dica-solta--remover" aria-hidden="true">
        <span className="editor-dica-solta__rotulo">Solte para tirar do baralho</span>
      </div>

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

interface AcoesDaCartaProps {
  carta: CardSummary
  permiteComandante: boolean
  onAdicionar: (carta: CardSummary, zona: Zona) => void
  className: string
}

/**
 * `+`, `SB` e `★` de uma carta do catálogo: os mesmos na linha da lista e por
 * cima da carta na grade. O `★` só existe no Commander e só para criatura
 * lendária — oferecê-lo para outra carta seria um botão que o formato recusa.
 */
function AcoesDaCarta({ carta, permiteComandante, onAdicionar, className }: AcoesDaCartaProps): ReactElement {
  const tipo = carta.typeLine.toLowerCase()
  const lendaria = tipo.includes('legendary') && tipo.includes('creature')

  function adicionar(evento: MouseEvent, zona: Zona): void {
    // Sem isto, somar ao deck abriria o painel junto: na lista o clique do
    // botao sobe para a linha, que e o gatilho da ficha.
    evento.stopPropagation()
    onAdicionar(carta, zona)
  }

  return (
    <div className={className}>
      <button
        type="button"
        title="Adicionar ao deck principal"
        aria-label={`Adicionar ${carta.name} ao deck principal`}
        onClick={(e) => adicionar(e, 'principal')}
        className="editor-acao-linha editor-acao-linha--mais mod-pressionavel"
      >
        <IconeMais />
      </button>
      <button
        type="button"
        title="Adicionar à reserva"
        aria-label={`Adicionar ${carta.name} à reserva`}
        onClick={(e) => adicionar(e, 'reserva')}
        className="editor-acao-linha editor-acao-linha--texto mod-pressionavel"
      >
        SB
      </button>
      {permiteComandante && lendaria ? (
        <button
          type="button"
          title="Tornar comandante"
          aria-label={`Tornar ${carta.name} o comandante`}
          onClick={(e) => adicionar(e, 'comandante')}
          className="editor-acao-linha editor-acao-linha--texto mod-pressionavel"
        >
          ★
        </button>
      ) : null}
    </div>
  )
}

interface CartaDaGradeProps {
  carta: CardSummary
  /** A mesma `CardView` que a ficha recebe; desenha a carta que não tem imagem. */
  view: CardView | undefined
  copias: number
  permiteComandante: boolean
  onAdicionar: (carta: CardSummary, zona: Zona) => void
  onAbrir: () => void
  onPrevia: (carta: CardSummary | null) => void
  cascata: boolean
  indice: number
}

/**
 * Uma carta do modo Cartas: só a imagem inteira, e os mesmos gatilhos da linha.
 *
 * A carta é um `<button>` de verdade (clique, Enter e Espaço abrem a ficha) e as
 * ações ficam AO LADO dele, não dentro: botão dentro de botão é interativo
 * aninhado, que o leitor de tela lê como um controle só. Por isso a prévia mora
 * no `<li>` — passar do corpo da carta para o `+` não pode apagar a prévia.
 */
function CartaDaGrade({
  carta,
  view,
  copias,
  permiteComandante,
  onAdicionar,
  onAbrir,
  onPrevia,
  cascata,
  indice,
}: CartaDaGradeProps): ReactElement {
  // Imagem que falha ao carregar (sem rede, CDN fora do ar) vira o mesmo
  // desenho da carta sem imagem, e não o ícone de imagem quebrada.
  const [imagemFalhou, setImagemFalhou] = useState(false)
  const imagem = imagemFalhou ? null : carta.imageNormal
  const rotulo = [
    `Ver ${carta.name} em detalhe`,
    copias > 0 ? `${copias} no deck` : null,
    carta.playable ? null : 'sem regras',
  ]
    .filter((parte) => parte !== null)
    .join(', ')

  return (
    <li
      className={clsx('editor-grade-item', cascata && 'mod-entrada')}
      style={cascata ? estiloCascata(indice) : undefined}
      onMouseEnter={() => onPrevia(carta)}
      onMouseLeave={() => onPrevia(null)}
      // Foco também dispara a prévia: quem navega por teclado vê a mesma coisa
      // que quem navega pelo mouse. Andar do corpo da carta para o `+` dela não
      // é sair da carta.
      onFocus={() => onPrevia(carta)}
      onBlur={(e) => {
        if (e.currentTarget.contains(e.relatedTarget as Node | null)) return
        onPrevia(null)
      }}
    >
      <div className="editor-grade-casca">
        <button
          type="button"
          aria-label={rotulo}
          onClick={onAbrir}
          draggable
          onDragStart={(e) => iniciarArraste(e, { origem: 'catalogo', carta })}
          onDragEnd={encerrarArraste}
          className="editor-grade-carta"
        >
          {imagem !== null ? (
            <img
              src={imagem}
              alt=""
              loading="lazy"
              decoding="async"
              draggable={false}
              onError={() => setImagemFalhou(true)}
              className="editor-grade-carta__imagem"
            />
          ) : view !== undefined ? (
            <Card card={view} size="small" fill detailOnHover={false} />
          ) : null}
        </button>
        {copias > 0 ? (
          <span className="editor-grade-copias" aria-hidden="true">
            {copias}x
          </span>
        ) : null}
        {carta.playable ? null : (
          <span className="editor-grade-sem-regras" aria-hidden="true">
            sem regras
          </span>
        )}
        <AcoesDaCarta
          carta={carta}
          permiteComandante={permiteComandante}
          onAdicionar={onAdicionar}
          className="editor-grade-acoes"
        />
      </div>
    </li>
  )
}
