/**
 * Cliente de `POST /api/cards/lookup` — resolver nomes exatos em lote.
 *
 * Mora aqui, e não em `net/api.ts`, porque é a única rota do servidor que só o
 * editor consome: a busca (`GET /api/cards`) devolve `CardSummary`, que não
 * traz `legalities` nem `color_identity`, e sem essas duas colunas não dá para
 * dizer se o deck é legal nem qual é a identidade do comandante. Pedir carta a
 * carta funcionaria e custaria uma requisição por linha de decklist.
 */
import { API_BASE, fetchCardPage, fetchPrintings } from '../../net/api'
import type { CardSummary } from '../../net/api'
import type { CartaCatalogo } from './deckModel'
import { chaveDaCarta } from './deckModel'
import type { DependenciasDeResolucao, ImpressaoEscolhida } from './resolverImportacao'

/** Teto de candidatas da busca larga da importação — é o `MAX_PAGE_LIMIT` da rota. */
const CANDIDATAS_DA_BUSCA = 200

/**
 * As três consultas que a importação faz, ligadas às rotas de verdade. Ficam
 * aqui, e não em `resolverImportacao.ts`, para aquele módulo continuar puro e
 * testável sem servidor.
 */
export const dependenciasDeResolucao: DependenciasDeResolucao = {
  buscarPorNomes: (nomes) => buscarCartasPorNome(nomes),
  async buscarPorTexto(texto) {
    const pagina = await fetchCardPage({ text: texto, limit: CANDIDATAS_DA_BUSCA, offset: 0 })
    return pagina.items.map((c) => c.name)
  },
  buscarImpressao,
}

/**
 * A impressão de `(SET) 123`. Com número, só a impressão com aquele número —
 * outra arte da mesma coleção seria escolha nossa, não do jogador; sem número
 * (o `.dck` do Forge só diz a coleção), a primeira da coleção.
 */
async function buscarImpressao(
  carta: CartaCatalogo,
  colecao: string,
  coletor: string | null,
): Promise<ImpressaoEscolhida | null> {
  const pagina = await fetchPrintings({ oracleId: carta.oracleId, name: carta.nome, setCode: colecao })
  const alvo = coletor?.toLowerCase() ?? null
  const impressao =
    alvo === null
      ? pagina.items[0]
      : pagina.items.find((p) => p.collectorNum.toLowerCase() === alvo)
  if (impressao === undefined) return null
  return { printingId: impressao.printingId, imagem: impressao.imageNormal }
}

export interface ResultadoDeBusca {
  /** As cartas que o catálogo conhece, na ordem alfabética que o banco devolve. */
  cartas: CartaCatalogo[]
  /** Nomes pedidos que o catálogo não conhece, na ordem em que foram pedidos. */
  ausentes: string[]
}

/**
 * Teto de nomes por requisição. Espelha `MAX_LOOKUP_NAMES` do servidor — pedir
 * mais que isso levaria 400, então o cliente quebra em lotes antes.
 */
const MAX_POR_LOTE = 300

export async function buscarCartasPorNome(
  nomes: readonly string[],
  signal?: AbortSignal,
): Promise<ResultadoDeBusca> {
  const cartas: CartaCatalogo[] = []
  const ausentes: string[] = []

  for (let inicio = 0; inicio < nomes.length; inicio += MAX_POR_LOTE) {
    const lote = nomes.slice(inicio, inicio + MAX_POR_LOTE)
    const res = await fetch(`${API_BASE}/api/cards/lookup`, {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ names: lote }),
      signal,
    })
    if (!res.ok) throw new Error(`/api/cards/lookup respondeu ${res.status}`)
    const corpo: unknown = await res.json()
    if (typeof corpo !== 'object' || corpo === null) continue
    const r = corpo as Record<string, unknown>
    if (Array.isArray(r.items)) {
      for (const item of r.items) {
        const carta = normalizarCarta(item)
        if (carta !== null) cartas.push(carta)
      }
    }
    if (Array.isArray(r.missing)) {
      for (const nome of r.missing) if (typeof nome === 'string') ausentes.push(nome)
    }
  }

  return { cartas, ausentes }
}

/** Uma carta só — o caminho de "cliquei em adicionar" na grade de busca. */
export async function buscarUmaCarta(
  nome: string,
  signal?: AbortSignal,
): Promise<CartaCatalogo | null> {
  const { cartas } = await buscarCartasPorNome([nome], signal)
  return cartas[0] ?? null
}

/**
 * O que a busca já sabe da carta, sem ida ao servidor. Serve como esqueleto até
 * o `lookup` responder — `colorIdentity` fica com as cores do custo, que é a
 * melhor aproximação disponível, e `legalities` fica vazio, o que a validação
 * lê como "sem veredito", nunca como "ilegal".
 */
export function cartaDoResumo(resumo: CardSummary): CartaCatalogo {
  return {
    chave: chaveDaCarta(resumo.oracleId, resumo.name),
    oracleId: resumo.oracleId,
    nome: resumo.name,
    manaCost: resumo.manaCost,
    manaValue: resumo.manaValue,
    colors: resumo.colors,
    colorIdentity: resumo.colors,
    typeLine: resumo.typeLine,
    rarity: resumo.rarity,
    setCode: resumo.setCode,
    playable: resumo.playable,
    unsupportedReason: resumo.unsupportedReason,
    imageArtCrop: resumo.imageArtCrop,
    imageNormal: resumo.imageNormal,
    oracleText: resumo.oracleText,
    power: resumo.power,
    toughness: resumo.toughness,
    legalities: {},
  }
}

function normalizarCarta(valor: unknown): CartaCatalogo | null {
  if (typeof valor !== 'object' || valor === null) return null
  const r = valor as Record<string, unknown>
  if (typeof r.name !== 'string' || r.name.length === 0) return null
  const oracleId = typeof r.oracle_id === 'string' && r.oracle_id.length > 0 ? r.oracle_id : null
  return {
    chave: chaveDaCarta(oracleId, r.name),
    oracleId,
    nome: r.name,
    manaCost: texto(r.mana_cost),
    manaValue: numero(r.mana_value),
    colors: Array.isArray(r.colors) ? r.colors.filter((c): c is string => typeof c === 'string') : [],
    colorIdentity: identidade(r.color_identity),
    typeLine: texto(r.type_line),
    rarity: texto(r.rarity, 'common'),
    setCode: texto(r.set_code),
    playable: r.playable === true,
    unsupportedReason:
      typeof r.unsupported_reason === 'string' && r.unsupported_reason.length > 0
        ? r.unsupported_reason
        : null,
    imageArtCrop: textoOuNulo(r.image_art_crop),
    imageNormal: textoOuNulo(r.image_normal),
    oracleText: texto(r.oracle_text),
    power: inteiroOuNulo(r.power),
    toughness: inteiroOuNulo(r.toughness),
    legalities: legalidades(r.legalities),
  }
}

/**
 * `color_identity` é coluna TEXT: chega como `"WU"` de uma carga e como
 * `["W","U"]` de outra, porque guarda o que o Scryfall mandou na importação.
 */
function identidade(valor: unknown): string[] {
  if (typeof valor === 'string') {
    const limpo = valor.trim()
    if (limpo.startsWith('[')) return listaJson(limpo)
    return limpo.split('').filter((c) => 'WUBRG'.includes(c.toUpperCase()))
  }
  if (Array.isArray(valor)) return valor.filter((c): c is string => typeof c === 'string')
  return []
}

function listaJson(bruto: string): string[] {
  try {
    const dados: unknown = JSON.parse(bruto)
    return Array.isArray(dados) ? dados.filter((c): c is string => typeof c === 'string') : []
  } catch {
    return []
  }
}

/** `legalities` é o JSON do Scryfall guardado como texto. */
function legalidades(valor: unknown): Record<string, string> {
  if (typeof valor !== 'string' || valor.length === 0) return {}
  try {
    const dados: unknown = JSON.parse(valor)
    if (typeof dados !== 'object' || dados === null || Array.isArray(dados)) return {}
    const saida: Record<string, string> = {}
    for (const [formato, veredito] of Object.entries(dados as Record<string, unknown>)) {
      if (typeof veredito === 'string') saida[formato] = veredito
    }
    return saida
  } catch {
    return {}
  }
}

function texto(valor: unknown, padrao = ''): string {
  return typeof valor === 'string' ? valor : padrao
}

function textoOuNulo(valor: unknown): string | null {
  return typeof valor === 'string' && valor.length > 0 ? valor : null
}

function numero(valor: unknown): number {
  return typeof valor === 'number' && Number.isFinite(valor) ? valor : 0
}

/** Poder/resistência: `*` chega como `null` do servidor e continua `null`. */
function inteiroOuNulo(valor: unknown): number | null {
  return typeof valor === 'number' && Number.isInteger(valor) ? valor : null
}
