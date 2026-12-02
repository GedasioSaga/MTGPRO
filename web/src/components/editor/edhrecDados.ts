/**
 * O que as rotas do EDHREC e dos decks prontos devolvem, lido com desconfiança.
 *
 *   GET /api/edhrec/comandante?nome=  -> RespostaDoComandante
 *   GET /api/edhrec/deck-medio?nome=  -> DeckMedio
 *   GET /api/precons                  -> ListaDePrecons
 *   GET /api/precons/<arquivo>        -> Precon
 *
 * O servidor busca na internet e guarda em cache; sem rede e sem cache ele
 * responde 503 com a mensagem em português. Aqui só há leitura pura, sem
 * rede: a ida ao servidor mora em `edhrecApi.ts`, e o teste lê JSON falso.
 *
 * Corpo fora do formato lança `Error` com frase de tela — o chamador mostra a
 * frase, nunca um `undefined` no meio da lista.
 */

export interface CartaDoEdhrec {
  nome: string
  /** Fração dos decks do comandante que usam a carta, de 0 a 1. */
  inclusao: number
  /** De -1 a 1; `null` quando o EDHREC não calcula. */
  sinergia: number | null
  categoria: string
}

export interface RespostaDoComandante {
  comandante: string
  slug: string
  /** Quantos decks a amostra do EDHREC tem; `null` quando ele não diz. */
  decks: number | null
  cartas: CartaDoEdhrec[]
  atualizadoEm: string
  daCache: boolean
}

export interface CartaComQuantidade {
  nome: string
  quantidade: number
}

export interface DeckMedio {
  comandante: string
  cartas: CartaComQuantidade[]
  atualizadoEm: string
  daCache: boolean
}

export interface PreconListado {
  arquivo: string
  nome: string
  colecao: string
  data: string
}

export interface ListaDePrecons {
  decks: PreconListado[]
  atualizadoEm: string
  daCache: boolean
}

export interface Precon {
  nome: string
  comandantes: string[]
  cartas: CartaComQuantidade[]
}

function ehObjeto(v: unknown): v is Record<string, unknown> {
  return typeof v === 'object' && v !== null && !Array.isArray(v)
}

function texto(v: unknown): string {
  return typeof v === 'string' ? v : ''
}

function limitar(v: number, min: number, max: number): number {
  return Math.min(max, Math.max(min, v))
}

function objeto(corpo: unknown, rota: string): Record<string, unknown> {
  if (!ehObjeto(corpo)) throw new Error(`${rota} respondeu num formato que o MTGPRO não conhece`)
  return corpo
}

function cartasComQuantidade(v: unknown): CartaComQuantidade[] {
  if (!Array.isArray(v)) return []
  const saida: CartaComQuantidade[] = []
  for (const item of v) {
    if (!ehObjeto(item)) continue
    const nome = texto(item.nome).trim()
    const quantidade = typeof item.quantidade === 'number' ? Math.floor(item.quantidade) : 0
    if (nome.length > 0 && quantidade > 0) saida.push({ nome, quantidade })
  }
  return saida
}

export function lerRespostaDoComandante(corpo: unknown): RespostaDoComandante {
  const r = objeto(corpo, '/api/edhrec/comandante')
  const cartas: CartaDoEdhrec[] = []
  if (Array.isArray(r.cartas)) {
    for (const item of r.cartas) {
      if (!ehObjeto(item)) continue
      const nome = texto(item.nome).trim()
      if (nome.length === 0 || typeof item.inclusao !== 'number' || !Number.isFinite(item.inclusao)) continue
      const sinergia =
        typeof item.sinergia === 'number' && Number.isFinite(item.sinergia) ? limitar(item.sinergia, -1, 1) : null
      cartas.push({
        nome,
        inclusao: limitar(item.inclusao, 0, 1),
        sinergia,
        categoria: texto(item.categoria).trim() || 'Outras',
      })
    }
  }
  const decks = typeof r.decks === 'number' && Number.isFinite(r.decks) && r.decks >= 0 ? Math.floor(r.decks) : null
  return {
    comandante: texto(r.comandante),
    slug: texto(r.slug),
    decks,
    cartas,
    atualizadoEm: texto(r.atualizadoEm),
    daCache: r.daCache === true,
  }
}

export function lerDeckMedio(corpo: unknown): DeckMedio {
  const r = objeto(corpo, '/api/edhrec/deck-medio')
  const cartas = cartasComQuantidade(r.cartas)
  if (cartas.length === 0) throw new Error('o EDHREC não devolveu carta nenhuma para este comandante')
  return { comandante: texto(r.comandante), cartas, atualizadoEm: texto(r.atualizadoEm), daCache: r.daCache === true }
}

export function lerListaDePrecons(corpo: unknown): ListaDePrecons {
  const r = objeto(corpo, '/api/precons')
  const decks: PreconListado[] = []
  if (Array.isArray(r.decks)) {
    for (const item of r.decks) {
      if (!ehObjeto(item)) continue
      const arquivo = texto(item.arquivo).trim()
      if (arquivo.length === 0) continue
      decks.push({ arquivo, nome: texto(item.nome).trim() || arquivo, colecao: texto(item.colecao), data: texto(item.data) })
    }
  }
  return { decks, atualizadoEm: texto(r.atualizadoEm), daCache: r.daCache === true }
}

export function lerPrecon(corpo: unknown): Precon {
  const r = objeto(corpo, '/api/precons/<arquivo>')
  const comandantes = Array.isArray(r.comandantes)
    ? r.comandantes.filter((c): c is string => typeof c === 'string' && c.trim().length > 0).map((c) => c.trim())
    : []
  const cartas = cartasComQuantidade(r.cartas)
  if (cartas.length === 0 && comandantes.length === 0) throw new Error('o deck pronto veio sem carta nenhuma')
  return { nome: texto(r.nome).trim(), comandantes, cartas }
}

/** Cache com mais dias que isso ganha aviso: a amostra do EDHREC muda toda semana. */
export const DIAS_ATE_CACHE_ANTIGO = 7
const DIA_MS = 86_400_000

/**
 * A frase de aviso quando os dados são velhos (7 dias ou mais); `null` quando
 * não há o que avisar. Quem diz a idade é `atualizadoEm`, não `daCache`: o
 * servidor marca `daCache` em toda resposta que saiu do disco, fresca ou não.
 * Sem data legível, só avisa o que veio do disco — aí não dá para prometer
 * que está em dia.
 */
export function avisoDoCache(daCache: boolean, atualizadoEm: string, agora: Date = new Date()): string | null {
  const quando = new Date(atualizadoEm)
  if (Number.isNaN(quando.getTime())) return daCache ? 'Resposta guardada sem data: pode estar desatualizada.' : null
  const dias = Math.floor((agora.getTime() - quando.getTime()) / DIA_MS)
  if (dias < DIAS_ATE_CACHE_ANTIGO) return null
  const dia = `${String(quando.getDate()).padStart(2, '0')}/${String(quando.getMonth() + 1).padStart(2, '0')}`
  return `Dados guardados em ${dia} (há ${dias} dias): o EDHREC pode ter mudado desde então.`
}
