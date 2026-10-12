/**
 * Como o catálogo do editor mostra os resultados, e a memória dessa escolha.
 *
 * Dois modos respondem a duas perguntas: `lista` é densa e serve para varrer
 * dezenas de candidatas por minuto ("qual eu adiciono agora"); `cartas` mostra
 * só a imagem inteira, em grade, para quem escolhe pela carta ("que carta é
 * essa"). O zoom só existe no modo `cartas` — na lista não há o que ampliar.
 *
 * Lógica pura: nada aqui toca `window` sem guarda, para o `node --test` rodar
 * sem DOM. Ler e gravar recebem o armazenamento por parâmetro.
 */

export type ModoDoCatalogo = 'lista' | 'cartas'
export type ZoomDoCatalogo = 'p' | 'm' | 'g'

export interface VistaDoCatalogo {
  modo: ModoDoCatalogo
  zoom: ZoomDoCatalogo
}

/** Sem preferência guardada (ou sem armazenamento): a lista de sempre. */
export const VISTA_PADRAO: VistaDoCatalogo = { modo: 'lista', zoom: 'm' }

export const CHAVE_DA_VISTA = 'mtgpro.editor.catalogo.vista.v1'

/**
 * Largura mínima da coluna da grade em cada zoom, em px. A grade é
 * `repeat(auto-fill, minmax(N, 1fr))`: o número de colunas sai da largura do
 * painel, e a sobra é dividida entre elas.
 *
 * Os números saem das larguras reais do painel (conteúdo da grade medido no
 * navegador: 326 px em 1280, 422 px em 1600, 518 px em 1920), não de um chute
 * redondo: M dá 3 por
 * linha em 1600 e em 1920, como pedido, e em 1280 cada zoom ainda dá um número
 * diferente de colunas (3 / 2 / 1) — um zoom que não muda nada seria controle
 * que mente. O teto é o nativo do Scryfall `normal` (488 px), que G nunca passa.
 */
export const LARGURA_MINIMA_DA_CARTA: Readonly<Record<ZoomDoCatalogo, number>> = {
  p: 92,
  m: 128,
  g: 176,
}

/** O pedaço de `Storage` que a preferência usa — o teste passa um falso. */
export interface Armazenamento {
  getItem(chave: string): string | null
  setItem(chave: string, valor: string): void
}

const MODOS: readonly ModoDoCatalogo[] = ['lista', 'cartas']
const ZOOMS: readonly ZoomDoCatalogo[] = ['p', 'm', 'g']

function ehModo(valor: unknown): valor is ModoDoCatalogo {
  return typeof valor === 'string' && (MODOS as readonly string[]).includes(valor)
}

function ehZoom(valor: unknown): valor is ZoomDoCatalogo {
  return typeof valor === 'string' && (ZOOMS as readonly string[]).includes(valor)
}

/**
 * O que veio do armazenamento é entrada externa: pode ser de uma versão
 * antiga, editado à mão ou lixo. Cada campo inválido cai no padrão sozinho —
 * um zoom corrompido não apaga o modo que estava certo.
 */
export function normalizarVista(dado: unknown): VistaDoCatalogo {
  if (typeof dado !== 'object' || dado === null || Array.isArray(dado)) return { ...VISTA_PADRAO }
  const bruto = dado as Record<string, unknown>
  return {
    modo: ehModo(bruto.modo) ? bruto.modo : VISTA_PADRAO.modo,
    zoom: ehZoom(bruto.zoom) ? bruto.zoom : VISTA_PADRAO.zoom,
  }
}

/** Nunca lança: armazenamento ausente, bloqueado ou com JSON quebrado dá o padrão. */
export function lerVista(armazenamento: Armazenamento | null): VistaDoCatalogo {
  if (armazenamento === null) return { ...VISTA_PADRAO }
  try {
    const bruto = armazenamento.getItem(CHAVE_DA_VISTA)
    if (bruto === null) return { ...VISTA_PADRAO }
    return normalizarVista(JSON.parse(bruto))
  } catch {
    return { ...VISTA_PADRAO }
  }
}

/**
 * `true` se gravou. Falhar não é erro de tela: a escolha vale nesta sessão e só
 * não sobrevive ao recarregar (cota cheia, janela anônima, dados bloqueados).
 */
export function gravarVista(armazenamento: Armazenamento | null, vista: VistaDoCatalogo): boolean {
  if (armazenamento === null) return false
  try {
    armazenamento.setItem(CHAVE_DA_VISTA, JSON.stringify({ modo: vista.modo, zoom: vista.zoom }))
    return true
  } catch {
    return false
  }
}

/**
 * O `localStorage` do navegador, ou `null` onde não há. Ler a propriedade já
 * pode lançar (`SecurityError` com dados de site bloqueados), daí o `try`.
 */
export function armazenamentoDoNavegador(): Armazenamento | null {
  try {
    return typeof window === 'undefined' ? null : window.localStorage
  } catch {
    return null
  }
}
