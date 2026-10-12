import {
  ALTURA_NATIVA_CARTA,
  LARGURA_NATIVA_CARTA,
  larguraSegura,
  limitar,
} from '../../design/moderno/contas.ts'

/**
 * As contas da vitrine do menu, sem DOM e sem React.
 *
 * A vitrine mostra três cartas reais em leque — a do centro maior, as duas
 * vizinhas inclinadas atrás dela — e troca a do centro a cada
 * `INTERVALO_VITRINE_MS`. Tudo o que ela calcula (quem fica em cada vaga, a
 * pose do leque enquanto abre, o tamanho que cabe na caixa, quando pode trocar
 * e de quem é a arte) mora aqui para ser testado com `node:test`.
 */

// ---------------------------------------------------------------------------
// As cartas
// ---------------------------------------------------------------------------

export interface CartaDaVitrine {
  /** Nome exato no catálogo: é por ele que `artLookup` resolve a imagem. */
  readonly nome: string
  /**
   * Id da impressão no Scryfall cuja arte é de `artista`. O crédito só aparece
   * quando a imagem que o catálogo devolveu é ESTA impressão: se um dia o
   * catálogo passar a servir outra arte, a legenda mostra só o nome em vez de
   * creditar a pessoa errada.
   */
  readonly impressao: string
  readonly artista: string
}

/**
 * Cinco cartas do catálogo, conferidas contra `/api/cards/lookup` e o Scryfall
 * em 11/10/2026. A ordem decide o leque de abertura: o centro é a primeira, a
 * esquerda é a última e a direita é a segunda — Ezuri, Nicol Bolas e Ayara,
 * como no desenho aprovado.
 */
export const CARTAS_DA_VITRINE: readonly CartaDaVitrine[] = [
  {
    nome: 'Nicol Bolas, Dragon-God',
    impressao: 'c5408607-af8f-48fe-bc40-32828d1976de',
    artista: 'Raymond Swanland',
  },
  {
    nome: 'Ayara, First of Locthwain',
    impressao: 'ed0ace28-9a33-4f0d-b8c8-f5517f20ccf1',
    artista: 'Ryan Pancoast',
  },
  {
    nome: 'Emmara, Soul of the Accord',
    impressao: '41b930ee-e16b-4612-87de-c03ecc6ff6db',
    artista: 'Mark Winters',
  },
  {
    nome: 'Adeliz, the Cinder Wind',
    impressao: 'b3c950e2-a43b-47f8-9ad6-1909ccc7acbf',
    artista: 'Zezhou Chen',
  },
  {
    nome: 'Ezuri, Renegade Leader',
    impressao: '8a448dbf-08a1-4145-a4b2-0265cc9f2e53',
    artista: 'Victor Adame Minguez',
  },
]

/** Quanto a carta do centro fica antes de ceder a vez. */
export const INTERVALO_VITRINE_MS = 8000

// ---------------------------------------------------------------------------
// Quem fica em cada vaga
// ---------------------------------------------------------------------------

export type Lado = 'esquerda' | 'centro' | 'direita'

export interface Leque {
  esquerda: number
  centro: number
  direita: number
}

/** Volta ao começo da lista; lista vazia fica sempre no zero. */
function ciclo(indice: number, total: number): number {
  if (!(total > 0) || !Number.isFinite(indice)) return 0
  const inteiro = Math.trunc(indice)
  return ((inteiro % total) + total) % total
}

/** As três cartas visíveis quando `indice` está no centro. */
export function indicesDoLeque(indice: number, total: number): Leque {
  const centro = ciclo(indice, total)
  return {
    esquerda: ciclo(centro - 1, total),
    centro,
    direita: ciclo(centro + 1, total),
  }
}

export function proximoIndice(indice: number, total: number): number {
  return ciclo(ciclo(indice, total) + 1, total)
}

// ---------------------------------------------------------------------------
// Imagens: quando a troca pode acontecer
// ---------------------------------------------------------------------------

/**
 * `sem-url`: o catálogo ainda não respondeu ou não tem imagem (a vaga mostra o
 * nome num quadro de vidro, então não há o que esperar). `carregando`: a URL
 * existe e o arquivo ainda não decodificou.
 */
export type EstadoImagem = 'sem-url' | 'carregando' | 'pronta' | 'falhou'

/**
 * A troca só acontece quando as três imagens do PRÓXIMO leque já decodificaram
 * (ou falharam de vez): um crossfade para um quadro vazio seria pior que
 * esperar mais um pouco.
 */
export function trioPronto(indice: number, estados: readonly EstadoImagem[]): boolean {
  if (estados.length === 0) return false
  const { esquerda, centro, direita } = indicesDoLeque(indice, estados.length)
  return [esquerda, centro, direita].every((i) => estados[i] !== 'carregando')
}

// ---------------------------------------------------------------------------
// Crédito da arte
// ---------------------------------------------------------------------------

const IMAGEM_SCRYFALL =
  /^https:\/\/cards\.scryfall\.io\/[a-z_]+\/(?:front|back)\/[0-9a-f]\/[0-9a-f]\/([0-9a-f-]{36})\.(?:jpg|png)(?:\?.*)?$/

/** O id da impressão dentro de uma URL do CDN do Scryfall, ou `null`. */
export function idDaImagemScryfall(url: string | null): string | null {
  if (url === null) return null
  const achado = IMAGEM_SCRYFALL.exec(url)
  return achado === null ? null : achado[1]
}

/** O artista, só quando a imagem mostrada é a impressão conferida. */
export function creditoDaArte(url: string | null, carta: CartaDaVitrine): string | null {
  return idDaImagemScryfall(url) === carta.impressao ? carta.artista : null
}

// ---------------------------------------------------------------------------
// Tamanho que cabe
// ---------------------------------------------------------------------------

/** O desenho aprovado: central 320, laterais 250. Nunca acima disso. */
export const CENTRAL_MAX_PX = 320
export const LATERAL_MAX_PX = 250
/** Abaixo disto a carta vira miniatura ilegível e a vitrine sai de cena. */
export const CENTRAL_MIN_PX = 140

const PROPORCAO = ALTURA_NATIVA_CARTA / LARGURA_NATIVA_CARTA
/**
 * Largura do leque aberto, em larguras da central: as laterais saem 92% da
 * própria largura de trás dela e a quina de cima, girada 9°, avança mais um
 * pouco. 2,6 cobre isso com folga.
 */
export const LARGURA_DO_LEQUE = 2.6
/** Legenda, pontos e o respiro entre eles e o leque. */
const RESERVA_LEGENDA_PX = 112
/** Folga para a mola passar do ponto e para o parallax inclinar o leque. */
const FOLGA_VERTICAL = 1.08

export interface TamanhosDaVitrine {
  central: number
  lateral: number
}

/**
 * Largura das cartas para a caixa disponível, presa ao desenho (320/250) e à
 * largura nativa da imagem (488). `null` quando não cabe uma carta legível.
 */
export function tamanhosDaVitrine(largura: number, altura: number): TamanhosDaVitrine | null {
  if (!(largura > 0) || !(altura > 0)) return null
  const pelaLargura = largura / LARGURA_DO_LEQUE
  const pelaAltura = (altura - RESERVA_LEGENDA_PX) / (PROPORCAO * FOLGA_VERTICAL)
  const central = Math.floor(Math.min(CENTRAL_MAX_PX, pelaLargura, pelaAltura))
  if (central < CENTRAL_MIN_PX) return null
  return {
    central: larguraSegura(central, LARGURA_NATIVA_CARTA),
    lateral: larguraSegura(
      Math.round((central * LATERAL_MAX_PX) / CENTRAL_MAX_PX),
      LARGURA_NATIVA_CARTA,
    ),
  }
}

// ---------------------------------------------------------------------------
// Pose do leque enquanto abre
// ---------------------------------------------------------------------------

/** Inclinação das laterais com o leque aberto. */
export const ROTACAO_LATERAL_GRAUS = 9
/** Quanto a lateral sai de trás da central, em % da PRÓPRIA largura. */
const AFASTAMENTO_LATERAL_PCT = 92
/** As laterais sobem um fio: com o giro pela base, a quina de baixo afundaria. */
const SUBIDA_LATERAL_PCT = -3
/** Fechado, o monte está um pouco abaixo e menor: ele sobe enquanto abre. */
const QUEDA_FECHADO_PCT = 5
const ESCALA_FECHADO = 0.94
/** A mola passa do ponto; o giro acompanha, mas nunca dispara. */
const ABERTURA_MAX = 1.15

function fixo(valor: number): string {
  // `toFixed` evita string gigante de ponto flutuante a cada quadro, e o `+`
  // tira o "-0" que o CSS aceitaria mas deixa o teste confuso.
  return String(+valor.toFixed(3))
}

/**
 * `transform` de uma vaga com o leque `abertura` aberto (0 = monte fechado,
 * 1 = leque do desenho). Tudo em porcentagem do próprio elemento: a pose não
 * depende do tamanho da carta, então redimensionar a janela não a invalida.
 * O giro é pela base (`transform-origin` no CSS), como um leque na mão.
 */
export function poseDoLeque(lado: Lado, abertura: number): string {
  const a = limitar(abertura, 0, ABERTURA_MAX)
  const subida = (1 - limitar(a, 0, 1)) * QUEDA_FECHADO_PCT
  const escala = ESCALA_FECHADO + (1 - ESCALA_FECHADO) * limitar(a, 0, 1)
  if (lado === 'centro') {
    return `translate3d(0%, ${fixo(subida)}%, 0) scale(${fixo(escala)})`
  }
  const sinal = lado === 'esquerda' ? -1 : 1
  const x = sinal * AFASTAMENTO_LATERAL_PCT * a
  const y = SUBIDA_LATERAL_PCT * a + subida
  const giro = sinal * ROTACAO_LATERAL_GRAUS * a
  return `translate3d(${fixo(x)}%, ${fixo(y)}%, 0) rotate(${fixo(giro)}deg) scale(${fixo(escala)})`
}

/** A central acende primeiro; as laterais aparecem quando já saíram de trás. */
export function opacidadeDoLeque(lado: Lado, abertura: number): number {
  const a = limitar(abertura, 0, 1)
  if (lado === 'centro') return limitar(a * 2.5, 0, 1)
  return limitar((a - 0.15) * 2, 0, 1)
}
