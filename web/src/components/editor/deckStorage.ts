/**
 * Onde os baralhos montados aqui ficam guardados.
 *
 * `localStorage`, e não o servidor, porque a lista de decks do `mtg-server` é
 * carregada dos `.lua` na subida e não tem rota de escrita: gravar no servidor
 * exigiria uma tabela, uma rota de escrita e uma decisão sobre de quem é o
 * deck — coisas que a v1 não precisa para o jogador montar e usar um baralho.
 *
 * A consequência, que é honesta dizer em voz alta: um baralho salvo aqui vive
 * neste navegador e não aparece na lista de `MatchSetup`, que lê
 * `GET /api/decks`. Exportar em texto é a ponte que existe hoje.
 *
 * Falha de escrita não derruba a tela: `localStorage` estoura cota, é bloqueado
 * em janela anônima de alguns navegadores e some quando o usuário limpa dados.
 * Todo caminho aqui devolve resultado, nunca lança.
 */
import type { Baralho, EntradaDeck } from './deckModel'

const CHAVE = 'mtgpro.baralhos.v1'

export interface ResultadoDeGravacao {
  ok: boolean
  erro: string | null
}

/** Todos os baralhos guardados, do mais recente para o mais antigo. */
export function listarBaralhos(): Baralho[] {
  const cru = ler()
  return Object.values(cru).sort((a, b) => b.atualizadoEm.localeCompare(a.atualizadoEm))
}

export function salvarBaralho(baralho: Baralho): ResultadoDeGravacao {
  const todos = ler()
  todos[baralho.id] = baralho
  return escrever(todos)
}

export function apagarBaralho(id: string): ResultadoDeGravacao {
  const todos = ler()
  if (!(id in todos)) return { ok: true, erro: null }
  delete todos[id]
  return escrever(todos)
}

function ler(): Record<string, Baralho> {
  try {
    const bruto = window.localStorage.getItem(CHAVE)
    if (bruto === null) return {}
    const dados: unknown = JSON.parse(bruto)
    if (typeof dados !== 'object' || dados === null || Array.isArray(dados)) return {}
    const saida: Record<string, Baralho> = {}
    for (const [id, valor] of Object.entries(dados as Record<string, unknown>)) {
      const baralho = normalizarBaralho(id, valor)
      if (baralho !== null) saida[id] = baralho
    }
    return saida
  } catch {
    // JSON corrompido por versão antiga ou edição manual: começar do zero é
    // melhor que derrubar o editor na montagem.
    return {}
  }
}

function escrever(todos: Record<string, Baralho>): ResultadoDeGravacao {
  try {
    window.localStorage.setItem(CHAVE, JSON.stringify(todos))
    return { ok: true, erro: null }
  } catch (causa: unknown) {
    const detalhe = causa instanceof Error ? causa.message : 'motivo desconhecido'
    return { ok: false, erro: `não deu para gravar no navegador: ${detalhe}` }
  }
}

/**
 * O que veio do `localStorage` é entrada externa como qualquer outra — pode
 * ter sido escrito por uma versão anterior do editor. Campo faltando derruba o
 * baralho inteiro em vez de virar `undefined` no meio da tela.
 */
function normalizarBaralho(id: string, valor: unknown): Baralho | null {
  if (typeof valor !== 'object' || valor === null) return null
  const r = valor as Record<string, unknown>
  if (typeof r.nome !== 'string' || typeof r.formato !== 'string') return null
  const principal = normalizarEntradas(r.principal)
  const reserva = normalizarEntradas(r.reserva)
  const comandante = normalizarEntradas(r.comandante === null ? [] : [r.comandante])
  return {
    id: typeof r.id === 'string' ? r.id : id,
    nome: r.nome,
    formato: r.formato,
    principal,
    reserva,
    comandante: comandante[0] ?? null,
    atualizadoEm: typeof r.atualizadoEm === 'string' ? r.atualizadoEm : new Date(0).toISOString(),
  }
}

function normalizarEntradas(valor: unknown): EntradaDeck[] {
  if (!Array.isArray(valor)) return []
  const saida: EntradaDeck[] = []
  for (const item of valor) {
    if (typeof item !== 'object' || item === null) continue
    const r = item as Record<string, unknown>
    const carta = r.carta
    if (typeof carta !== 'object' || carta === null) continue
    const c = carta as Record<string, unknown>
    if (typeof c.nome !== 'string' || typeof c.chave !== 'string') continue
    const quantidade = typeof r.quantidade === 'number' ? Math.floor(r.quantidade) : 0
    if (quantidade <= 0) continue
    saida.push({
      carta: {
        chave: c.chave,
        oracleId: typeof c.oracleId === 'string' ? c.oracleId : null,
        nome: c.nome,
        manaCost: texto(c.manaCost),
        manaValue: typeof c.manaValue === 'number' ? c.manaValue : 0,
        colors: letras(c.colors),
        colorIdentity: letras(c.colorIdentity),
        typeLine: texto(c.typeLine),
        rarity: texto(c.rarity, 'common'),
        setCode: texto(c.setCode),
        playable: c.playable === true,
        unsupportedReason: typeof c.unsupportedReason === 'string' ? c.unsupportedReason : null,
        imageArtCrop: typeof c.imageArtCrop === 'string' ? c.imageArtCrop : null,
        imageNormal: typeof c.imageNormal === 'string' ? c.imageNormal : null,
        oracleText: typeof c.oracleText === 'string' ? c.oracleText : '',
        power: inteiroOuNulo(c.power),
        toughness: inteiroOuNulo(c.toughness),
        legalities: mapaDeTexto(c.legalities),
      },
      quantidade,
      printingId: typeof r.printingId === 'string' ? r.printingId : null,
      imagemEscolhida: typeof r.imagemEscolhida === 'string' ? r.imagemEscolhida : null,
    })
  }
  return saida
}

function texto(valor: unknown, padrao = ''): string {
  return typeof valor === 'string' ? valor : padrao
}

function inteiroOuNulo(valor: unknown): number | null {
  return typeof valor === 'number' && Number.isInteger(valor) ? valor : null
}

function letras(valor: unknown): string[] {
  return Array.isArray(valor) ? valor.filter((v): v is string => typeof v === 'string') : []
}

function mapaDeTexto(valor: unknown): Record<string, string> {
  if (typeof valor !== 'object' || valor === null || Array.isArray(valor)) return {}
  const saida: Record<string, string> = {}
  for (const [chave, item] of Object.entries(valor as Record<string, unknown>)) {
    if (typeof item === 'string') saida[chave] = item
  }
  return saida
}
