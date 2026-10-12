import { clsx } from 'clsx'
import { AnimatePresence, animate, motion, useMotionValue, useTransform } from 'motion/react'
import type { MotionValue, Transition } from 'motion/react'
import {
  useEffect,
  useLayoutEffect,
  useMemo,
  useRef,
  useState,
  useSyncExternalStore,
} from 'react'
import type { FocusEvent, KeyboardEvent, ReactElement, RefObject } from 'react'
import { assinarArte, pedirArtePorNome, urlEmCache } from '../card/artLookup'
import { wholeCardImageUrl } from '../card/cardImage'
import {
  ALTURA_NATIVA_CARTA,
  CartaVitrine,
  LARGURA_NATIVA_CARTA,
  deslocamentoParallax,
  estiloCascata,
  useMovimentoReduzido,
  useParallaxPonteiro,
} from '../../design/moderno'
import {
  CARTAS_DA_VITRINE,
  INTERVALO_VITRINE_MS,
  LARGURA_DO_LEQUE,
  creditoDaArte,
  indicesDoLeque,
  opacidadeDoLeque,
  poseDoLeque,
  proximoIndice,
  tamanhosDaVitrine,
  trioPronto,
} from './vitrine'
import type { CartaDaVitrine, EstadoImagem, Lado } from './vitrine'

/**
 * A vitrine do menu: três cartas reais do catálogo em leque, a do centro
 * trocando a cada 8 s.
 *
 * Imagem pela mesma via do resto do app (`artLookup` em lote contra o catálogo,
 * `normal` do Scryfall) e NUNCA acima do nativo — `CartaVitrine` garante o teto
 * e a inclinação no hover. O leque abre com mola na entrada, segue o mouse com
 * parallax e troca a carta por crossfade, só depois que as três imagens do
 * próximo leque decodificaram.
 *
 * Pausa com o ponteiro em cima, com o foco dentro, com a aba oculta e durante
 * a ignição. Os pontos escolhem a carta; nada aqui é anunciado ao leitor de
 * tela a cada troca (uma vitrine falando sozinha a cada 8 s é hostil).
 */

/**
 * O leque abre com um fio de quique: entrada decorativa, que nada espera. Sai
 * junto com o título (120 ms) para as duas metades da tela chegarem juntas.
 */
const MOLA_LEQUE: Transition = { type: 'spring', visualDuration: 0.5, bounce: 0.18, delay: 0.12 }
/** O leque segue o ponteiro: até 14 px e 6 graus. */
const PARALLAX_PX = 14
const PARALLAX_GRAUS = 6
const PERSPECTIVA_LEQUE = 1400

/** Crossfade da troca. A nova carta assenta 2% de baixo; a velha só some. */
const ENTRADA_FACE: Transition = { duration: 0.55, ease: [0.23, 1, 0.32, 1] }
const SAIDA_FACE: Transition = { duration: 0.4, ease: [0.23, 1, 0.32, 1] }
/** Movimento reduzido: fade curto, sem deslocamento. */
const FADE_CURTO: Transition = { duration: 0.16, ease: 'easeOut' }
const TROCA_LEGENDA: Transition = { duration: 0.3, ease: [0.23, 1, 0.32, 1] }

const FACE_PARADA = 'translate3d(0%, 0%, 0) scale(1)'
const FACE_CHEGANDO = 'translate3d(0%, 2%, 0) scale(0.985)'

const TOTAL = CARTAS_DA_VITRINE.length
const SEPARADOR = '\n'

export interface VitrineDeCartasProps {
  /** A fonte chegou e a tela entrou: hora de abrir o leque. */
  entrou: boolean
  /** Ignição em curso: para de trocar de carta. */
  parado: boolean
  /** Índice da cascata da legenda, depois do menu. */
  cascata: number
}

export function VitrineDeCartas({ entrou, parado, cascata }: VitrineDeCartasProps): ReactElement {
  const reduzido = useMovimentoReduzido()
  const caixaRef = useRef<HTMLElement | null>(null)
  const caixa = useCaixa(caixaRef)
  const tamanhos = tamanhosDaVitrine(caixa.largura, caixa.altura)

  const urls = useUrlsDaVitrine()
  const estados = useEstadosDasImagens(urls)

  const [indice, setIndice] = useState(0)
  const [ponteiroDentro, setPonteiroDentro] = useState(false)
  const [focoDentro, setFocoDentro] = useState(false)
  const abaOculta = useAbaOculta()
  const pontosRef = useRef<(HTMLButtonElement | null)[]>([])

  const leque = indicesDoLeque(indice, TOTAL)
  const proximo = proximoIndice(indice, TOTAL)
  const proximoPronto = trioPronto(proximo, estados)
  const pausado = parado || ponteiroDentro || focoDentro || abaOculta

  // Um só temporizador: recomeça a cada troca (automática ou pelos pontos) e
  // só é armado quando o próximo leque já tem as três imagens.
  useEffect(() => {
    if (pausado || !proximoPronto) return
    const id = window.setTimeout(() => setIndice((i) => proximoIndice(i, TOTAL)), INTERVALO_VITRINE_MS)
    return () => window.clearTimeout(id)
  }, [indice, pausado, proximoPronto])

  const abertura = useAbertura(entrou, reduzido)
  // Ligado mesmo na ignição: desligar devolveria o leque ao centro num salto.
  const { x, y } = useParallaxPonteiro()
  const transformParallax = useTransform(() => {
    const px = x.get()
    const py = y.get()
    return (
      `perspective(${PERSPECTIVA_LEQUE}px) ` +
      `translate3d(${deslocamentoParallax(px, PARALLAX_PX)}px, ${deslocamentoParallax(py, PARALLAX_PX)}px, 0) ` +
      `rotateX(${deslocamentoParallax(py, -PARALLAX_GRAUS)}deg) rotateY(${deslocamentoParallax(px, PARALLAX_GRAUS)}deg)`
    )
  })

  function escolher(alvo: number, focar: boolean): void {
    setIndice(alvo)
    if (focar) pontosRef.current[alvo]?.focus()
  }

  // Os pontos são UMA parada de Tab: setas andam e escolhem, como abas.
  function aoTeclarPontos(evento: KeyboardEvent<HTMLDivElement>): void {
    if (evento.ctrlKey || evento.metaKey || evento.altKey) return
    const destinos: Record<string, number> = {
      ArrowRight: proximoIndice(indice, TOTAL),
      ArrowLeft: leque.esquerda,
      Home: 0,
      End: TOTAL - 1,
    }
    const alvo = destinos[evento.key]
    if (alvo === undefined) return
    evento.preventDefault()
    escolher(alvo, true)
  }

  function aoSairDoFoco(evento: FocusEvent<HTMLElement>): void {
    const proximoFoco = evento.relatedTarget
    if (proximoFoco instanceof Node && evento.currentTarget.contains(proximoFoco)) return
    setFocoDentro(false)
  }

  const carta = CARTAS_DA_VITRINE[leque.centro]
  const credito = creditoDaArte(urls[leque.centro], carta)
  const larguraLeque = tamanhos === null ? 0 : Math.ceil(tamanhos.central * LARGURA_DO_LEQUE)
  const alturaLeque =
    tamanhos === null ? 0 : alturaDaCarta(tamanhos.central)

  return (
    <section
      ref={caixaRef}
      className="menu-vitrine"
      aria-label="Vitrine de cartas do catálogo"
      onPointerEnter={() => setPonteiroDentro(true)}
      onPointerLeave={() => setPonteiroDentro(false)}
      onFocus={() => setFocoDentro(true)}
      onBlur={aoSairDoFoco}
    >
      {tamanhos === null ? null : (
        <div className={clsx('menu-vitrine__corpo', reduzido && entrou && 'mod-entrada')}>
          <div
            className="menu-leque"
            style={{ width: larguraLeque, height: alturaLeque }}
            aria-hidden="true"
          >
            <motion.div className="menu-leque__parallax" style={{ transform: transformParallax }}>
              {/* Laterais antes da central no DOM: ficam atrás dela. */}
              <VagaDoLeque
                lado="esquerda"
                carta={CARTAS_DA_VITRINE[leque.esquerda]}
                url={urls[leque.esquerda]}
                largura={tamanhos.lateral}
                abertura={abertura}
                reduzido={reduzido}
              />
              <VagaDoLeque
                lado="direita"
                carta={CARTAS_DA_VITRINE[leque.direita]}
                url={urls[leque.direita]}
                largura={tamanhos.lateral}
                abertura={abertura}
                reduzido={reduzido}
              />
              <VagaDoLeque
                lado="centro"
                carta={carta}
                url={urls[leque.centro]}
                largura={tamanhos.central}
                abertura={abertura}
                reduzido={reduzido}
              />
            </motion.div>
          </div>

          <div
            className={clsx('menu-vitrine__rodape', entrou ? 'mod-entrada' : 'menu-espera')}
            style={estiloCascata(cascata)}
          >
            <div className="menu-vitrine__legenda">
              <AnimatePresence initial={false}>
                <motion.p
                  key={carta.nome}
                  className="menu-vitrine__texto"
                  initial={{ opacity: 0 }}
                  animate={{ opacity: 1 }}
                  exit={{ opacity: 0 }}
                  transition={reduzido ? FADE_CURTO : TROCA_LEGENDA}
                >
                  <span className="menu-vitrine__nome">{carta.nome}</span>
                  <span className="menu-vitrine__credito">
                    {credito === null ? 'carta do catálogo' : `carta do catálogo · arte de ${credito}`}
                  </span>
                </motion.p>
              </AnimatePresence>
            </div>

            <div
              className="menu-vitrine__pontos"
              role="group"
              aria-label="Escolher a carta da vitrine"
              onKeyDown={aoTeclarPontos}
            >
              {CARTAS_DA_VITRINE.map((c, i) => (
                <button
                  key={c.nome}
                  ref={(no) => {
                    pontosRef.current[i] = no
                  }}
                  type="button"
                  className="menu-vitrine__ponto"
                  aria-label={`Mostrar ${c.nome}`}
                  aria-current={i === leque.centro ? 'true' : undefined}
                  tabIndex={i === leque.centro ? 0 : -1}
                  onClick={() => escolher(i, false)}
                >
                  <span className="menu-vitrine__marca" aria-hidden="true" />
                </button>
              ))}
            </div>
          </div>
        </div>
      )}
    </section>
  )
}

// ---------------------------------------------------------------------------
// Vaga do leque
// ---------------------------------------------------------------------------

interface VagaDoLequeProps {
  lado: Lado
  carta: CartaDaVitrine
  url: string | null
  largura: number
  abertura: MotionValue<number>
  reduzido: boolean
}

/**
 * Uma das três vagas. A POSE (onde a vaga fica no leque) vem da abertura; a
 * CARTA dentro dela troca por crossfade — as duas faces ficam empilhadas no
 * mesmo lugar enquanto uma some e a outra aparece.
 */
function VagaDoLeque({ lado, carta, url, largura, abertura, reduzido }: VagaDoLequeProps): ReactElement {
  const transform = useTransform(() => poseDoLeque(lado, abertura.get()))
  const opacity = useTransform(() => opacidadeDoLeque(lado, abertura.get()))
  const altura = alturaDaCarta(largura)
  const classeCarta = lado === 'centro' ? undefined : 'menu-leque__carta--lado'

  return (
    <motion.div
      className={`menu-leque__vaga menu-leque__vaga--${lado}`}
      style={{ width: largura, height: altura, marginLeft: -largura / 2, transform, opacity }}
    >
      <AnimatePresence initial={false}>
        <motion.div
          key={carta.nome}
          className="menu-leque__face"
          initial={reduzido ? { opacity: 0 } : { opacity: 0, transform: FACE_CHEGANDO }}
          animate={{ opacity: 1, transform: FACE_PARADA, transition: reduzido ? FADE_CURTO : ENTRADA_FACE }}
          exit={{ opacity: 0, transition: reduzido ? FADE_CURTO : SAIDA_FACE }}
        >
          {url === null ? (
            // Catálogo ainda sem resposta (ou motor fora do ar): o quadro do
            // tamanho certo com o nome, igual ao da `CartaVitrine` quando falha.
            <div className={clsx('mod-carta', classeCarta)} style={{ width: largura, height: altura }}>
              <span className="mod-carta__vazia">{carta.nome}</span>
            </div>
          ) : (
            <CartaVitrine
              src={url}
              alt={carta.nome}
              largura={largura}
              carregamento="eager"
              className={classeCarta}
            />
          )}
        </motion.div>
      </AnimatePresence>
    </motion.div>
  )
}

function alturaDaCarta(largura: number): number {
  return Math.round((largura * ALTURA_NATIVA_CARTA) / LARGURA_NATIVA_CARTA)
}

// ---------------------------------------------------------------------------
// Ganchos
// ---------------------------------------------------------------------------

/**
 * Abertura do leque, de 0 (monte fechado) a 1. Com movimento reduzido salta
 * para aberto — quem dá o fade curto é a `.mod-entrada` do corpo.
 */
function useAbertura(entrou: boolean, reduzido: boolean): MotionValue<number> {
  const abertura = useMotionValue(0)
  useEffect(() => {
    if (!entrou) return
    if (reduzido) {
      abertura.jump(1)
      return
    }
    const controle = animate(abertura, 1, MOLA_LEQUE)
    return () => controle.stop()
  }, [entrou, reduzido, abertura])
  return abertura
}

function lerUrls(): string {
  return CARTAS_DA_VITRINE.map((c) => wholeCardImageUrl(urlEmCache(c.nome)) ?? '').join(SEPARADOR)
}

const SEM_URLS = (): string => ''

/**
 * URL `normal` de cada carta da vitrine, pelo mesmo lote que a mesa e o editor
 * usam. O retrato é UMA string: `useSyncExternalStore` compara por identidade,
 * e uma lista nova a cada leitura faria o React renderizar sem fim.
 */
function useUrlsDaVitrine(): readonly (string | null)[] {
  useEffect(() => {
    for (const carta of CARTAS_DA_VITRINE) pedirArtePorNome(carta.nome)
  }, [])
  const juntas = useSyncExternalStore(assinarArte, lerUrls, SEM_URLS)
  return useMemo(() => {
    const partes = juntas.split(SEPARADOR)
    return CARTAS_DA_VITRINE.map((_, i) => {
      const url = partes[i]
      return url === undefined || url.length === 0 ? null : url
    })
  }, [juntas])
}

/**
 * Pré-carrega as cinco imagens assim que as URLs chegam, e diz quais já
 * decodificaram. O `<img>` da vaga reaproveita o cache do navegador: na troca a
 * carta nova já aparece inteira, sem o quadro vazio.
 */
function useEstadosDasImagens(urls: readonly (string | null)[]): readonly EstadoImagem[] {
  const [prontas, setProntas] = useState<Readonly<Record<string, 'pronta' | 'falhou'>>>({})
  const iniciadas = useRef(new Set<string>())
  const montada = useRef(true)

  useEffect(() => {
    montada.current = true
    return () => {
      montada.current = false
    }
  }, [])

  useEffect(() => {
    for (const url of urls) {
      if (url === null || iniciadas.current.has(url)) continue
      iniciadas.current.add(url)
      const imagem = new Image()
      imagem.decoding = 'async'
      imagem.src = url
      const marcar = (estado: 'pronta' | 'falhou'): void => {
        if (montada.current) setProntas((atual) => ({ ...atual, [url]: estado }))
      }
      imagem.decode().then(
        () => marcar('pronta'),
        () => marcar('falhou'),
      )
    }
  }, [urls])

  return useMemo(
    () => urls.map((url): EstadoImagem => (url === null ? 'sem-url' : (prontas[url] ?? 'carregando'))),
    [urls, prontas],
  )
}

/** Largura e altura da caixa da vitrine, sem transform (a ignição a escala). */
function useCaixa(ref: RefObject<HTMLElement | null>): { largura: number; altura: number } {
  const [caixa, setCaixa] = useState({ largura: 0, altura: 0 })
  useLayoutEffect(() => {
    const elemento = ref.current
    if (elemento === null) return
    const medir = (): void => {
      const largura = elemento.clientWidth
      const altura = elemento.clientHeight
      setCaixa((atual) =>
        atual.largura === largura && atual.altura === altura ? atual : { largura, altura },
      )
    }
    medir()
    const observador = new ResizeObserver(medir)
    observador.observe(elemento)
    return () => observador.disconnect()
  }, [ref])
  return caixa
}

function useAbaOculta(): boolean {
  const [oculta, setOculta] = useState(() => document.hidden)
  useEffect(() => {
    const aoMudar = (): void => setOculta(document.hidden)
    document.addEventListener('visibilitychange', aoMudar)
    return () => document.removeEventListener('visibilitychange', aoMudar)
  }, [])
  return oculta
}
