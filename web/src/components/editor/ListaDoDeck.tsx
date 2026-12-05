import { clsx } from 'clsx'
import { AnimatePresence, motion } from 'motion/react'
import { memo, useEffect, useRef, useState } from 'react'
import type { CSSProperties, ReactElement } from 'react'
import type { Transition, Variants } from 'motion/react'
import { Botao, Seletor, useMovimentoReduzido } from '../../design/moderno'
import type { OpcaoSeletor } from '../../design/moderno'
import { AmostraDeFoil, CamadaFoil } from '../card/CamadaFoil'
import { ManaCost } from '../card/ManaCost'
import { opcaoDoAcabamento } from '../card/acabamento'
import type { CardSummary } from '../../net/api'
import type { Baralho, CartaCatalogo, EntradaDeck, Zona } from './deckModel'
import { MOTIVO_FORA_DO_CATALOGO, agruparPorTipo, totalDaZona } from './deckModel'
import { TIPO_CATALOGO, aceitaTipo, cargaAtual, encerrarArraste, iniciarArraste } from './arrastarCarta'
import { criarAnuncioDeAdicao, direcaoDaMudanca, rotuloDoGrupo, textoDoTotal } from './editorVisual'
import { Chevron, IconeCapa, IconeMais, IconeMenos } from './icones'
import type { IdDaSecao, SecaoDoMosaico } from './mosaicoDoBaralho'
import { alternarSecao, secoesDoMosaico } from './mosaicoDoBaralho'

/** A última carta que entrou no baralho, para a linha dela se anunciar. */
export interface UltimaAdicao {
  chave: string
  zona: Zona
  /** Cresce a cada adição: a mesma carta adicionada de novo brilha de novo. */
  marca: number
}

export interface ListaDoDeckProps {
  baralho: Baralho
  /** Mínimo (ou exato) do formato, para o "36 de 60 cartas". */
  alvo: number
  /** Chaves com alguma violação — o contorno vermelho na linha. */
  chavesComProblema: ReadonlySet<string>
  exigeComandante: boolean
  onAdicionar: (zona: Zona, chave: string) => void
  onRemover: (zona: Zona, chave: string) => void
  onMover: (de: Zona, para: Zona, chave: string) => void
  onEscolherArte: (zona: Zona, entrada: EntradaDeck) => void
  /** Carta sob o cursor, para a coluna da direita pôr em foco. */
  onPreview?: (carta: CartaCatalogo | null, entrada?: EntradaDeck) => void
  /** Carta do catálogo SOLTA aqui: soltar no baralho adiciona. */
  onSoltarCarta?: (carta: CardSummary, zona: Zona) => void
  ultimaAdicao?: UltimaAdicao | null
  /** Ações do estado vazio: as mesmas "Texto" e "Meus baralhos" da barra. */
  onAbrirTexto?: () => void
  onAbrirSalvos?: () => void
  /** Oferta do estado vazio quando não há baralho salvo nenhum; ausente esconde. */
  onImportarDoForge?: () => void
  /** Chave da carta que está na capa da caixa do baralho agora. */
  capa?: string | null
  /** "Usar como capa" numa linha; ausente esconde o botão. */
  onUsarComoCapa?: (chave: string) => void
  className?: string
  style?: CSSProperties
}

/**
 * Como o baralho e desenhado.
 *
 * `lista` e denso e responde "o que tenho e quanto"; `grade` mostra as cartas
 * inteiras em mosaico por tipo e responde "como este baralho e", que e a
 * leitura que Arena e MTGO dao ao deck pronto. Os dois existem porque as duas perguntas sao reais em
 * momentos diferentes da montagem.
 */
export type ModoDeVista = 'lista' | 'grade'

const VISTAS: readonly OpcaoSeletor<ModoDeVista>[] = [
  { valor: 'lista', rotulo: 'Lista', dica: 'Denso: nome, custo e quantidade' },
  { valor: 'grade', rotulo: 'Grade', dica: 'Cartas inteiras em mosaico, uma seção por tipo' },
]

/** `--mod-ease-out` e `--mod-ease-in-out` da base. */
const EASE_OUT = [0.23, 1, 0.32, 1] as const
const EASE_IN_OUT = [0.77, 0, 0.175, 1] as const

/**
 * A linha nova entra deslizando do lado do catálogo (a esquerda, de onde a
 * carta veio) e as vizinhas abrem espaço com `layout`: o olho vê ONDE ela
 * caiu no grupo. Entrar é `ease-out`; abrir espaço é movimento dentro da tela,
 * `ease-in-out`. Sair é mais rápido que entrar.
 *
 * O deslize usa `x`, e não uma string de `transform`, de propósito: com
 * `layout` ligado o `motion` é dono do `transform` do elemento (é por ele que
 * a projeção abre espaço), e uma string concorreria com ela. Uma linha por
 * adição, 240 ms — o custo de rodar na thread principal é desprezível aqui.
 */
const TRANSICAO_LINHA: Transition = {
  duration: 0.24,
  ease: EASE_OUT,
  layout: { duration: 0.22, ease: EASE_IN_OUT },
}
const SAIDA_LINHA: Transition = { duration: 0.14, ease: EASE_OUT }
const FADE: Transition = { duration: 0.16, ease: 'easeOut' }

/**
 * O baralho em construção, agrupado por tipo.
 *
 * Agrupar por tipo e não por cor ou custo é o que MTGO, Arena e Moxfield fazem,
 * e pelo mesmo motivo: a pergunta que se faz olhando a lista é "tenho criatura
 * de menos?", não "tenho verde de menos?" — essa outra o painel de análise
 * responde melhor com a curva e a identidade.
 *
 * `memo` porque passar o mouse pela busca troca a carta em foco no editor, e
 * re-renderizar esta lista a cada linha atravessada faria o `layout` medir
 * todas as linhas à toa.
 */
export const ListaDoDeck = memo(function ListaDoDeck({
  baralho,
  alvo,
  chavesComProblema,
  exigeComandante,
  onAdicionar,
  onRemover,
  onMover,
  onEscolherArte,
  onPreview,
  onSoltarCarta,
  ultimaAdicao = null,
  onAbrirTexto,
  onAbrirSalvos,
  onImportarDoForge,
  capa = null,
  onUsarComoCapa,
  className,
  style,
}: ListaDoDeckProps): ReactElement {
  const [modo, setModo] = useState<ModoDeVista>('lista')
  /** Cursor sobre a coluna, arrastando algo do catalogo. */
  const [alvoDeSolta, setAlvoDeSolta] = useState(false)
  // Mora aqui, e não na linha: alternar Lista/Grade remonta as linhas, e a
  // memória de qual adição já se anunciou precisa sobreviver a isso.
  const [anunciarAdicao] = useState(criarAnuncioDeAdicao)
  // Também aqui, e não no mosaico: a seção recolhida continua recolhida depois
  // de passar pela Lista.
  const [recolhidas, setRecolhidas] = useState<ReadonlySet<IdDaSecao>>(() => new Set())
  const totalPrincipal = totalDaZona(baralho.principal) + (baralho.comandante === null ? 0 : 1)
  const grupos = agruparPorTipo(baralho.principal)

  const acoes = { onAdicionar, onRemover, onMover, onEscolherArte, onPreview, anunciarAdicao, capa, onUsarComoCapa }

  return (
    <section
      className={clsx(
        'mod-vidro editor-painel editor-baralho-painel',
        alvoDeSolta && 'editor-solta-ativa',
        className,
      )}
      style={style}
      aria-label="Cartas do baralho"
      onDragOver={(e) => {
        if (onSoltarCarta === undefined || !aceitaTipo(e, TIPO_CATALOGO)) return
        e.preventDefault()
        e.dataTransfer.dropEffect = 'copy'
        setAlvoDeSolta(true)
      }}
      onDragLeave={(e) => {
        if (e.currentTarget.contains(e.relatedTarget as Node | null)) return
        setAlvoDeSolta(false)
      }}
      onDrop={(e) => {
        setAlvoDeSolta(false)
        const carga = cargaAtual()
        if (carga === null || carga.origem !== 'catalogo' || onSoltarCarta === undefined) return
        e.preventDefault()
        // Solta na coluna sempre vai para o deck principal. A reserva tem alvo
        // proprio (o botao SB) porque adivinhar zona pelo pixel do ponteiro
        // erraria calado, e o custo do erro e uma carta no lugar errado.
        onSoltarCarta(carga.carta, 'principal')
        encerrarArraste()
      }}
    >
      <header className="editor-painel__topo">
        <h2 className="editor-painel__titulo">Baralho</h2>
        <span className="editor-painel__conta" data-testid="editor-total">
          {textoDoTotal(totalPrincipal, alvo, totalDaZona(baralho.reserva))}
        </span>
        <Seletor
          rotulo="Como ver o baralho"
          opcoes={VISTAS}
          valor={modo}
          onEscolher={setModo}
          compacto
          className="editor-painel__direita"
        />
      </header>

      {modo === 'grade' ? (
        <div className="editor-rolagem editor-vista" key="grade">
          {grupos.length === 0 && baralho.comandante === null ? (
            <EstadoVazio
              onAbrirTexto={onAbrirTexto}
              onAbrirSalvos={onAbrirSalvos}
              onImportarDoForge={onImportarDoForge}
            />
          ) : (
            <MosaicoDoDeck
              secoes={secoesDoMosaico(baralho, exigeComandante)}
              recolhidas={recolhidas}
              onAlternar={(id) => setRecolhidas((atual) => alternarSecao(atual, id))}
              chavesComProblema={chavesComProblema}
              ultimaAdicao={ultimaAdicao}
              anunciarAdicao={anunciarAdicao}
              onRemover={onRemover}
              onEscolherArte={onEscolherArte}
              onPreview={onPreview}
            />
          )}
        </div>
      ) : (
        <motion.div layoutScroll className="editor-rolagem editor-vista" key="lista">
          <AnimatePresence initial={false}>
            {/* Também fora do Commander quando há comandante: a carta conta no
                total, e esconder o grupo deixava um número sem explicação. */}
            {exigeComandante || baralho.comandante !== null ? (
              <Grupo
                key="comandante"
                titulo="Comandante"
                total={baralho.comandante === null ? 0 : 1}
                entradas={baralho.comandante === null ? [] : [baralho.comandante]}
                zona="comandante"
                chavesComProblema={chavesComProblema}
                ultimaAdicao={ultimaAdicao}
                acoes={acoes}
                vazio="Nenhum declarado. Use ★ numa carta da busca que pode ser comandante."
              />
            ) : null}

            {grupos.map((grupo) => (
              <Grupo
                key={grupo.tipo}
                titulo={rotuloDoGrupo(grupo.tipo)}
                total={totalDaZona(grupo.entradas)}
                entradas={grupo.entradas}
                zona="principal"
                chavesComProblema={chavesComProblema}
                ultimaAdicao={ultimaAdicao}
                acoes={acoes}
              />
            ))}

            {baralho.reserva.length > 0 ? (
              <Grupo
                key="reserva"
                titulo="Reserva"
                total={totalDaZona(baralho.reserva)}
                entradas={baralho.reserva}
                zona="reserva"
                chavesComProblema={chavesComProblema}
                ultimaAdicao={ultimaAdicao}
                acoes={acoes}
              />
            ) : null}
          </AnimatePresence>

          {baralho.principal.length === 0 ? (
            <EstadoVazio
              onAbrirTexto={onAbrirTexto}
              onAbrirSalvos={onAbrirSalvos}
              onImportarDoForge={onImportarDoForge}
            />
          ) : null}
        </motion.div>
      )}

      {/* Feedback do destino durante a pausa antes de soltar: diz o que soltar
          FAZ, não só que dá para soltar. */}
      <div className="editor-dica-solta" aria-hidden="true">
        <span className="editor-dica-solta__rotulo">Solte para adicionar ao baralho</span>
      </div>
    </section>
  )
})

interface AcoesDaLinha {
  onAdicionar: (zona: Zona, chave: string) => void
  onRemover: (zona: Zona, chave: string) => void
  onMover: (de: Zona, para: Zona, chave: string) => void
  onEscolherArte: (zona: Zona, entrada: EntradaDeck) => void
  onPreview?: (carta: CartaCatalogo | null, entrada?: EntradaDeck) => void
  /** `true` só na primeira vez que a adição de `marca` aparece numa linha. */
  anunciarAdicao: (marca: number) => boolean
  capa: string | null
  onUsarComoCapa?: (chave: string) => void
}

interface GrupoProps {
  titulo: string
  total: number
  entradas: readonly EntradaDeck[]
  zona: Zona
  chavesComProblema: ReadonlySet<string>
  ultimaAdicao: UltimaAdicao | null
  acoes: AcoesDaLinha
  /** Texto quando o grupo existe mas está vazio (só o comandante). */
  vazio?: string
}

/** Um grupo do baralho: cabeçalho que gruda no topo e as linhas. */
function Grupo({
  titulo,
  total,
  entradas,
  zona,
  chavesComProblema,
  ultimaAdicao,
  acoes,
  vazio,
}: GrupoProps): ReactElement {
  const reduzido = useMovimentoReduzido()
  return (
    <motion.div
      layout={reduzido ? false : 'position'}
      className="editor-grupo"
      initial={reduzido ? { opacity: 0 } : { opacity: 0, x: -14 }}
      animate={{ opacity: 1, x: 0 }}
      exit={{ opacity: 0, transition: reduzido ? FADE : SAIDA_LINHA }}
      transition={reduzido ? FADE : TRANSICAO_LINHA}
    >
      <h3 className="editor-grupo-titulo">
        {titulo}
        <span className="editor-grupo-total">{total}</span>
      </h3>
      {entradas.length === 0 && vazio !== undefined ? (
        <p className="editor-grupo-vazio">{vazio}</p>
      ) : (
        <ul className="editor-grupo__linhas">
          <AnimatePresence initial={false}>
            {entradas.map((entrada) => (
              <Linha
                key={entrada.carta.chave}
                entrada={entrada}
                zona={zona}
                comProblema={chavesComProblema.has(entrada.carta.chave)}
                marca={
                  ultimaAdicao !== null &&
                  ultimaAdicao.chave === entrada.carta.chave &&
                  ultimaAdicao.zona === zona
                    ? ultimaAdicao.marca
                    : null
                }
                reduzido={reduzido}
                {...acoes}
              />
            ))}
          </AnimatePresence>
        </ul>
      )}
    </motion.div>
  )
}

interface LinhaProps extends AcoesDaLinha {
  entrada: EntradaDeck
  zona: Zona
  comProblema: boolean
  /** Marca da última adição, quando foi ESTA carta; senão `null`. */
  marca: number | null
  reduzido: boolean
}

function Linha({
  entrada,
  zona,
  comProblema,
  marca,
  reduzido,
  onAdicionar,
  onRemover,
  onMover,
  onEscolherArte,
  onPreview,
  anunciarAdicao,
  capa,
  onUsarComoCapa,
}: LinhaProps): ReactElement {
  const { carta } = entrada
  const ehCapa = capa === carta.chave
  const destino: Zona = zona === 'reserva' ? 'principal' : 'reserva'
  // A impressao escolhida vence a padrao: quem trocou a arte quer VER a arte
  // que escolheu, tanto na miniatura quanto na previa.
  const miniatura = entrada.imagemEscolhida ?? carta.imageArtCrop
  const acabamento = opcaoDoAcabamento(entrada.acabamento ?? null)
  const linhaRef = useRef<HTMLDivElement | null>(null)
  /** Marca do brilho em curso; nasce `null` em toda montagem. */
  const [brilho, setBrilho] = useState<number | null>(null)

  // Carta que acabou de entrar e caiu fora da vista: a lista rola até ela e a
  // linha brilha. Só na adição — `anunciarAdicao` cala a mesma marca vista de
  // novo, como na remontagem ao alternar Lista/Grade. `nearest` não mexe em
  // nada quando a linha já está à mostra.
  useEffect(() => {
    if (marca === null || !anunciarAdicao(marca)) return
    linhaRef.current?.scrollIntoView({ block: 'nearest', behavior: reduzido ? 'auto' : 'smooth' })
    setBrilho(marca)
  }, [marca, reduzido, anunciarAdicao])

  return (
    <motion.li
      layout={reduzido ? false : 'position'}
      className="editor-linha-casca"
      initial={reduzido ? { opacity: 0 } : { opacity: 0, x: -14 }}
      animate={{ opacity: 1, x: 0 }}
      exit={reduzido ? { opacity: 0, transition: FADE } : { opacity: 0, x: -8, transition: SAIDA_LINHA }}
      transition={reduzido ? FADE : TRANSICAO_LINHA}
    >
      {/* O arrasto nativo mora num `div` comum: o `motion.li` trata
          `onDragStart` como gesto dele e o evento HTML nunca chegaria. */}
      <div
        ref={linhaRef}
        data-espiar={entrada.imagemEscolhida ?? carta.imageNormal ?? undefined}
        className={clsx(
          'editor-linha-deck',
          comProblema && 'editor-linha-ilegal',
          acabamento.estilo !== null && 'foil-gatilho',
        )}
        draggable
        onDragStart={(e) =>
          iniciarArraste(e, { origem: 'deck', zona, chave: carta.chave, nome: carta.nome })
        }
        onDragEnd={encerrarArraste}
        onMouseEnter={() => onPreview?.(carta, entrada)}
        onFocus={() => onPreview?.(carta, entrada)}
        onMouseLeave={() => onPreview?.(null)}
        onBlur={() => onPreview?.(null)}
      >
        {brilho !== null ? <span key={brilho} className="editor-linha__brilho" aria-hidden="true" /> : null}

        <Quantidade valor={entrada.quantidade} reduzido={reduzido} />

        {miniatura === null ? (
          <span className="editor-mini editor-mini--vazia" aria-hidden />
        ) : (
          <img src={miniatura} alt="" loading="lazy" className="editor-mini" />
        )}

        <button
          type="button"
          title={acabamento.estilo === null ? 'Escolher a arte e o acabamento' : `${acabamento.rotulo} — trocar arte ou acabamento`}
          aria-label={`Escolher a arte e o acabamento de ${carta.nome}${acabamento.estilo === null ? '' : `, hoje ${acabamento.rotulo}`}`}
          onClick={() => onEscolherArte(zona, entrada)}
          className="editor-nome"
        >
          <span className="truncate">{carta.nome}</span>
          {/* O acabamento na lista: só a amostra, porque a linha não tem largura
              para o nome dele; o nome inteiro está no `title` e no rótulo. */}
          <AmostraDeFoil acabamento={entrada.acabamento} />
          {carta.foraDoCatalogo === true ? (
            // Escrito, não só um ícone: é carta que nem imagem tem, e o jogador
            // precisa saber que é o catálogo que não a conhece.
            <span className="editor-nome__fora" title={MOTIVO_FORA_DO_CATALOGO}>
              fora do catálogo
            </span>
          ) : null}
          {/*
            O nome SEMPRE foi o botão que abre a galeria de impressões, e nada
            na tela dizia isso — um critic de contexto fresco comparou o editor
            com a coleção do Magic Online e apontou "não dá para ver as outras
            versões" como o maior vão, sem saber que o recurso já existia.
            Recurso invisível é recurso que não existe.

            Fica `aria-hidden` porque o botão que o contém já se anuncia por
            `aria-label` ("Escolher a arte de X"): quem usa leitor de tela nunca
            teve esse problema, e ler o glifo de novo só repetiria a informação.
          */}
          <span className="editor-tem-artes" aria-hidden>
            ⧉
          </span>
        </button>

        <ManaCost cost={carta.manaCost} size="13px" className="editor-linha-deck__custo" />

        <div className="editor-linha-deck__acoes">
          {/* Some até o hover/foco da linha, menos na carta que JÁ é a capa:
              ali ele vira o indicador de qual carta está na caixa. */}
          {onUsarComoCapa === undefined ? null : (
            <button
              type="button"
              aria-pressed={ehCapa}
              aria-label={ehCapa ? `${carta.nome} é a capa do baralho` : `Usar ${carta.nome} como capa`}
              title={ehCapa ? 'É a capa do baralho' : 'Usar como capa'}
              onClick={() => onUsarComoCapa(carta.chave)}
              className="editor-icone editor-capa mod-pressionavel"
            >
              <IconeCapa />
            </button>
          )}
          <button
            type="button"
            aria-label={`Remover uma cópia de ${carta.nome}`}
            title="Remover uma cópia"
            onClick={() => onRemover(zona, carta.chave)}
            className="editor-icone mod-pressionavel"
          >
            <IconeMenos />
          </button>
          {zona === 'comandante' ? null : (
            <>
              <button
                type="button"
                aria-label={`Adicionar uma cópia de ${carta.nome}`}
                title="Adicionar uma cópia"
                onClick={() => onAdicionar(zona, carta.chave)}
                className="editor-icone mod-pressionavel"
              >
                <IconeMais />
              </button>
              <button
                type="button"
                aria-label={
                  zona === 'reserva'
                    ? `Mover ${carta.nome} para o deck principal`
                    : `Mover ${carta.nome} para a reserva`
                }
                title={zona === 'reserva' ? 'Mover para o principal' : 'Mover para a reserva'}
                onClick={() => onMover(zona, destino, carta.chave)}
                className="editor-icone editor-icone--texto mod-pressionavel"
              >
                {zona === 'reserva' ? '↑' : 'SB'}
              </button>
            </>
          )}
        </div>
      </div>
    </motion.li>
  )
}

/**
 * O número entra pelo lado para onde a contagem andou, como um odômetro. Só a
 * ENTRADA anima, e curta (140 ms): somar cópia é gesto de dezenas de vezes por
 * baralho, e com saída animada três cliques rápidos empilhavam três números
 * borrados. Sem saída, cada clique interrompe o anterior de forma limpa.
 */
const ROLAGEM: Variants = {
  entra: (direcao: number) => ({ opacity: 0, transform: `translateY(${direcao * 60}%)` }),
  parado: { opacity: 1, transform: 'translateY(0%)' },
}
const TRANSICAO_ROLAGEM: Transition = { duration: 0.14, ease: EASE_OUT }

/** A pílula "4×" com o número que rola na direção da mudança. */
function Quantidade({ valor, reduzido }: { valor: number; reduzido: boolean }): ReactElement {
  // Ajuste de estado durante a renderização (padrão do React para "valor
  // anterior"): a direção nasce no mesmo render em que o número muda. No
  // primeiro render ela é 0 — abrir um baralho não faz número nenhum rolar.
  const [historico, setHistorico] = useState({ valor, direcao: 0 })
  if (historico.valor !== valor) {
    setHistorico({ valor, direcao: direcaoDaMudanca(historico.valor, valor) })
  }

  return (
    <span className="editor-qtd">
      <span className="sr-only">{valor} cópias</span>
      <span aria-hidden="true">
        {reduzido ? (
          <span>{valor}×</span>
        ) : (
          <motion.span
            key={valor}
            className="editor-qtd__numero"
            custom={historico.direcao}
            variants={ROLAGEM}
            initial={historico.direcao === 0 ? false : 'entra'}
            animate="parado"
            transition={TRANSICAO_ROLAGEM}
          >
            {valor}×
          </motion.span>
        )}
      </span>
    </span>
  )
}

interface EstadoVazioProps {
  onAbrirTexto?: () => void
  onAbrirSalvos?: () => void
  onImportarDoForge?: () => void
}

/**
 * Baralho vazio é convite, não ausência: diz como começar e oferece os dois
 * atalhos que já existem na barra (colar uma lista, abrir um salvo). As três
 * cartas em silhueta se abrem em leque quando uma carta é arrastada para cá.
 */
function EstadoVazio({ onAbrirTexto, onAbrirSalvos, onImportarDoForge }: EstadoVazioProps): ReactElement {
  return (
    <div className="editor-vazio">
      <div className="editor-vazio__cartas" aria-hidden="true">
        <span className="editor-vazio__carta" />
        <span className="editor-vazio__carta" />
        <span className="editor-vazio__carta" />
      </div>
      <p className="editor-vazio__titulo">Baralho vazio</p>
      <p className="editor-vazio__texto">
        Busque uma carta à esquerda e clique em <strong>+</strong>, ou arraste a linha para cá.
      </p>
      {onAbrirTexto !== undefined || onAbrirSalvos !== undefined || onImportarDoForge !== undefined ? (
        <div className="editor-vazio__acoes">
          {/* Só aparece sem baralho salvo nenhum: é a primeira visita de quem
              já tem os decks montados no Forge. */}
          {onImportarDoForge !== undefined ? (
            <Botao variante="primario" tamanho="compacto" onClick={onImportarDoForge}>
              Importar do Forge
            </Botao>
          ) : null}
          {onAbrirTexto !== undefined ? (
            <Botao tamanho="compacto" onClick={onAbrirTexto}>
              Colar uma lista
            </Botao>
          ) : null}
          {onAbrirSalvos !== undefined ? (
            <Botao variante="fantasma" tamanho="compacto" onClick={onAbrirSalvos}>
              Abrir um salvo
            </Botao>
          ) : null}
        </div>
      ) : null}
    </div>
  )
}

/** O símbolo da Mana font de cada seção, o mesmo que a mesa usa para o tipo. */
const ICONE_DA_SECAO: Readonly<Record<IdDaSecao, string>> = {
  comandante: 'commander',
  Criatura: 'creature',
  Instantâneo: 'instant',
  Feitiço: 'sorcery',
  Encantamento: 'enchantment',
  Artefato: 'artifact',
  Planeswalker: 'planeswalker',
  Terreno: 'land',
  Outro: 'multiple',
  reserva: 'saga',
}

interface MosaicoDoDeckProps {
  secoes: readonly SecaoDoMosaico[]
  recolhidas: ReadonlySet<IdDaSecao>
  onAlternar: (id: IdDaSecao) => void
  chavesComProblema: ReadonlySet<string>
  ultimaAdicao: UltimaAdicao | null
  anunciarAdicao: (marca: number) => boolean
  onRemover: (zona: Zona, chave: string) => void
  onEscolherArte: (zona: Zona, entrada: EntradaDeck) => void
  onPreview?: (carta: CartaCatalogo | null, entrada?: EntradaDeck) => void
}

/**
 * O baralho em mosaico: uma seção por tipo, de cima para baixo, com as cartas
 * INTEIRAS numa grade que quebra linha pela largura do painel.
 *
 * Substitui as pilhas lado a lado, que rolavam para o lado (pedido de
 * 04/12/2026). Rolar de cima para baixo é o gesto que o painel já tem, e o
 * cabeçalho de cada seção gruda no topo e recolhe — "não quero ver os 37
 * terrenos agora" é um clique, não uma rolagem.
 *
 * A quantidade vira selo `×N` em vez de N cartas repetidas: o Commander é
 * singleton e no resto o selo é mais rápido de ler que contar cópias.
 */
function MosaicoDoDeck({
  secoes,
  recolhidas,
  onAlternar,
  chavesComProblema,
  ultimaAdicao,
  anunciarAdicao,
  onRemover,
  onEscolherArte,
  onPreview,
}: MosaicoDoDeckProps): ReactElement {
  const reduzido = useMovimentoReduzido()
  return (
    <div className="editor-mosaico">
      {secoes.map((secao) => {
        const aberta = !recolhidas.has(secao.id)
        const idDaGrade = `editor-mosaico-${secao.zona}-${ICONE_DA_SECAO[secao.id]}`
        return (
          <section key={secao.id} className="editor-secao" aria-label={`${secao.rotulo}, ${secao.total} carta(s)`}>
            <h3 className="editor-secao__cabeca">
              <button
                type="button"
                className="editor-secao__alternar"
                aria-expanded={aberta}
                aria-controls={idDaGrade}
                onClick={() => onAlternar(secao.id)}
              >
                <i className={`ms ms-${ICONE_DA_SECAO[secao.id]} editor-secao__icone`} aria-hidden="true" />
                <span className="editor-secao__rotulo">{secao.rotulo}</span>
                <span className="editor-grupo-total">{secao.total}</span>
                <Chevron className="editor-secao__chevron" />
              </button>
            </h3>
            {secao.entradas.length === 0 ? (
              aberta ? (
                <p id={idDaGrade} className="editor-grupo-vazio">
                  Nenhum declarado. Use ★ numa carta da busca que pode ser comandante.
                </p>
              ) : null
            ) : (
              <ul id={idDaGrade} className="editor-mosaico__grade" hidden={!aberta}>
                {secao.entradas.map((entrada) => (
                  <CartaDoMosaico
                    key={entrada.carta.chave}
                    entrada={entrada}
                    zona={secao.zona}
                    comProblema={chavesComProblema.has(entrada.carta.chave)}
                    marca={
                      ultimaAdicao !== null &&
                      ultimaAdicao.chave === entrada.carta.chave &&
                      ultimaAdicao.zona === secao.zona
                        ? ultimaAdicao.marca
                        : null
                    }
                    reduzido={reduzido}
                    anunciarAdicao={anunciarAdicao}
                    onRemover={onRemover}
                    onEscolherArte={onEscolherArte}
                    onPreview={onPreview}
                  />
                ))}
              </ul>
            )}
          </section>
        )
      })}
    </div>
  )
}

interface CartaDoMosaicoProps {
  entrada: EntradaDeck
  zona: Zona
  comProblema: boolean
  /** Marca da última adição, quando foi ESTA carta; senão `null`. */
  marca: number | null
  reduzido: boolean
  anunciarAdicao: (marca: number) => boolean
  onRemover: (zona: Zona, chave: string) => void
  onEscolherArte: (zona: Zona, entrada: EntradaDeck) => void
  onPreview?: (carta: CartaCatalogo | null, entrada?: EntradaDeck) => void
}

function CartaDoMosaico({
  entrada,
  zona,
  comProblema,
  marca,
  reduzido,
  anunciarAdicao,
  onRemover,
  onEscolherArte,
  onPreview,
}: CartaDoMosaicoProps): ReactElement {
  const { carta } = entrada
  const arte = entrada.imagemEscolhida ?? carta.imageNormal ?? carta.imageArtCrop
  const acabamento = opcaoDoAcabamento(entrada.acabamento ?? null)
  const itemRef = useRef<HTMLLIElement | null>(null)
  const [brilho, setBrilho] = useState<number | null>(null)

  // A carta que acabou de entrar: o mosaico rola até ela e ela brilha, como a
  // linha na Lista. `nearest` não mexe em nada quando ela já está à mostra.
  useEffect(() => {
    if (marca === null || !anunciarAdicao(marca)) return
    itemRef.current?.scrollIntoView({ block: 'nearest', behavior: reduzido ? 'auto' : 'smooth' })
    setBrilho(marca)
  }, [marca, reduzido, anunciarAdicao])

  return (
    <li
      ref={itemRef}
      className={clsx('editor-mosaico__item', comProblema && 'editor-mosaico__item--ilegal')}
      data-espiar={arte ?? undefined}
    >
      <button
        type="button"
        aria-label={`${carta.nome}, ${entrada.quantidade} cópia(s)${
          acabamento.estilo === null ? '' : `, ${acabamento.rotulo}`
        }. Enter escolhe a arte; Delete tira uma cópia.`}
        onClick={() => onEscolherArte(zona, entrada)}
        onKeyDown={(e) => {
          if (e.key !== 'Delete' && e.key !== 'Backspace') return
          e.preventDefault()
          // O foco passa para a vizinha antes de a carta sair: tirar várias
          // seguidas pelo teclado não devolve o foco ao topo da página.
          if (entrada.quantidade === 1) focarVizinha(itemRef.current)
          onRemover(zona, carta.chave)
        }}
        draggable
        onDragStart={(e) => iniciarArraste(e, { origem: 'deck', zona, chave: carta.chave, nome: carta.nome })}
        onDragEnd={encerrarArraste}
        onMouseEnter={() => onPreview?.(carta, entrada)}
        onFocus={() => onPreview?.(carta, entrada)}
        onMouseLeave={() => onPreview?.(null)}
        onBlur={() => onPreview?.(null)}
        className={clsx('editor-mosaico__carta', acabamento.estilo !== null && 'foil-gatilho')}
      >
        {arte === null ? (
          // Carta curada em Lua, ou fora do catálogo: sem imagem, o nome é a
          // única coisa que a identifica no mosaico.
          <span className="editor-pilha-sem-arte">{carta.nome}</span>
        ) : (
          <>
            <img src={arte} alt="" loading="lazy" decoding="async" draggable={false} />
            <CamadaFoil acabamento={entrada.acabamento} contexto="carta" />
          </>
        )}
        {brilho !== null ? <span key={brilho} className="editor-mosaico__brilho" aria-hidden="true" /> : null}
      </button>
      {entrada.quantidade > 1 ? (
        <span className="editor-pilha-qtd editor-mosaico__qtd" aria-hidden="true">
          ×{entrada.quantidade}
        </span>
      ) : null}
      {/* Fora da tabulação: pelo teclado o Delete na carta faz o mesmo, e um
          segundo alvo por carta dobraria os Tabs do mosaico. */}
      <button
        type="button"
        tabIndex={-1}
        aria-label={`Tirar uma cópia de ${carta.nome}`}
        title="Tirar uma cópia"
        onClick={() => onRemover(zona, carta.chave)}
        className="editor-mosaico__tirar mod-pressionavel"
      >
        <IconeMenos />
      </button>
    </li>
  )
}

/** Foca a carta seguinte do mosaico (ou a anterior, na última). */
function focarVizinha(item: HTMLLIElement | null): void {
  const vizinha = (item?.nextElementSibling ?? item?.previousElementSibling) as HTMLElement | null
  vizinha?.querySelector<HTMLButtonElement>('.editor-mosaico__carta')?.focus()
}
