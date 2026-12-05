/**
 * O cliente HTTP do Laboratório (`/api/lab/rodadas`).
 *
 * A tela fala com uma interface (`ClienteDoLab`), não com `fetch`: a fixture
 * (`dev/fixtureLaboratorio.ts`) troca o servidor por um falso que termina
 * partidas ao longo do tempo, sem Forge nem rede.
 *
 * A resposta do servidor é tratada como entrada hostil: `normalizarRodada`
 * confere a forma antes de qualquer conta, e campo ausente vira o valor
 * neutro em vez de derrubar a tela.
 */
import type {
  AssentoDoResumo,
  EstadoDaPartidaApi,
  EstadoDaRodadaApi,
  MotivoDaDerrota,
  PartidaDaRodadaApi,
  PedidoDeRodada,
  ResumoDaPartida,
  RodadaApi,
} from './labTipos.ts'
import { MOTIVOS_DA_DERROTA } from './labTipos.ts'

export interface ClienteDoLab {
  /** Cria a rodada e devolve o id. */
  criar(pedido: PedidoDeRodada): Promise<string>
  /** O estado da rodada; `null` quando o servidor não a conhece (404). */
  consultar(id: string, signal?: AbortSignal): Promise<RodadaApi | null>
  cancelar(id: string): Promise<void>
}

/** Erro com a frase que a tela mostra. */
export class ErroDoLab extends Error {
  readonly status: number | null

  constructor(mensagem: string, status: number | null = null) {
    super(mensagem)
    this.name = 'ErroDoLab'
    this.status = status
  }
}

const SEM_SERVIDOR = 'Não deu para falar com o servidor do MTGPRO. Ele está rodando?'

async function textoDoErro(resposta: Response): Promise<string> {
  try {
    const texto = (await resposta.text()).trim()
    return texto.length > 0 ? texto.slice(0, 300) : resposta.statusText
  } catch {
    return resposta.statusText
  }
}

export function clienteHttp(base: string, buscar: typeof fetch = (...a) => fetch(...a)): ClienteDoLab {
  const url = (resto: string): string => `${base}/api/lab/rodadas${resto}`

  async function pedir(caminho: string, init: RequestInit): Promise<Response> {
    try {
      return await buscar(url(caminho), init)
    } catch (erro) {
      if (erro instanceof DOMException && erro.name === 'AbortError') throw erro
      throw new ErroDoLab(SEM_SERVIDOR)
    }
  }

  return {
    async criar(pedido) {
      const resposta = await pedir('', {
        method: 'POST',
        headers: { 'content-type': 'application/json' },
        body: JSON.stringify(pedido),
      })
      if (!resposta.ok) {
        throw new ErroDoLab(`O servidor recusou a rodada (HTTP ${resposta.status}): ${await textoDoErro(resposta)}`, resposta.status)
      }
      const corpo: unknown = await resposta.json().catch(() => null)
      const id = typeof corpo === 'object' && corpo !== null ? (corpo as { id?: unknown }).id : undefined
      if (typeof id !== 'string' || id.length === 0) throw new ErroDoLab('O servidor aceitou a rodada mas não devolveu o id dela.')
      return id
    },

    async consultar(id, signal) {
      const resposta = await pedir(`/${encodeURIComponent(id)}`, { signal })
      if (resposta.status === 404) return null
      if (!resposta.ok) {
        throw new ErroDoLab(`O servidor não respondeu a rodada (HTTP ${resposta.status}): ${await textoDoErro(resposta)}`, resposta.status)
      }
      const rodada = normalizarRodada(await resposta.json().catch(() => null))
      if (rodada === null) throw new ErroDoLab('O servidor respondeu a rodada num formato que esta tela não entende.')
      return rodada
    },

    async cancelar(id) {
      const resposta = await pedir(`/${encodeURIComponent(id)}`, { method: 'DELETE' })
      // 404: a rodada já não existe — para quem quer cancelar, dá no mesmo.
      if (!resposta.ok && resposta.status !== 404) {
        throw new ErroDoLab(`O servidor não cancelou a rodada (HTTP ${resposta.status}): ${await textoDoErro(resposta)}`, resposta.status)
      }
    },
  }
}

// ---------------------------------------------------------------------------
// Forma da resposta
// ---------------------------------------------------------------------------

const ESTADOS_DA_RODADA: readonly EstadoDaRodadaApi[] = ['rodando', 'pronta', 'cancelada', 'erro']
const ESTADOS_DA_PARTIDA: readonly EstadoDaPartidaApi[] = ['esperando', 'rodando', 'pronta', 'falhou']

function objeto(v: unknown): Record<string, unknown> | null {
  return typeof v === 'object' && v !== null && !Array.isArray(v) ? (v as Record<string, unknown>) : null
}

function inteiro(v: unknown, padrao = 0): number {
  return typeof v === 'number' && Number.isFinite(v) ? Math.trunc(v) : padrao
}

function inteiroOuNulo(v: unknown): number | null {
  return typeof v === 'number' && Number.isFinite(v) ? Math.trunc(v) : null
}

function textos(v: unknown): string[] {
  return Array.isArray(v) ? v.filter((x): x is string => typeof x === 'string') : []
}

function inteiros(v: unknown): number[] {
  return Array.isArray(v) ? v.filter((x): x is number => typeof x === 'number' && Number.isFinite(x)).map(Math.trunc) : []
}

function contagem(v: unknown): Record<string, number> {
  const o = objeto(v)
  const saida: Record<string, number> = {}
  if (o === null) return saida
  for (const [nome, n] of Object.entries(o)) if (typeof n === 'number' && Number.isFinite(n)) saida[nome] = n
  return saida
}

/** Turno por carta: só inteiros >= 0. Ausente ou torto (não é objeto) fica de fora: ponte antiga. */
function turnosPorCarta(v: unknown): Pick<AssentoDoResumo, 'firstSeen'> {
  const o = objeto(v)
  if (o === null) return {}
  const saida: Record<string, number> = {}
  for (const [nome, n] of Object.entries(o)) {
    if (typeof n === 'number' && Number.isFinite(n) && n >= 0) saida[nome] = Math.trunc(n)
  }
  return { firstSeen: saida }
}

/** A lista de cartas que a IA não joga. Ausente ou torta (não é lista) fica de fora: ponte antiga. */
function cartasQueAIaNaoJoga(v: unknown): Pick<AssentoDoResumo, 'aiUnplayable'> {
  return Array.isArray(v) ? { aiUnplayable: textos(v) } : {}
}

function assentoDoResumo(v: unknown): AssentoDoResumo | null {
  const o = objeto(v)
  if (o === null || typeof o.seat !== 'number') return null
  const motivo = MOTIVOS_DA_DERROTA.includes(o.lossReason as MotivoDaDerrota) ? (o.lossReason as MotivoDaDerrota) : null
  return {
    ...cartasQueAIaNaoJoga(o.aiUnplayable),
    ...turnosPorCarta(o.firstSeen),
    seat: inteiro(o.seat),
    name: typeof o.name === 'string' ? o.name : '',
    won: o.won === true,
    lossReason: motivo,
    finalLife: inteiro(o.finalLife),
    mulligans: Math.max(0, inteiro(o.mulligans)),
    openingHand: textos(o.openingHand),
    landsInOpeningHand: Math.max(0, inteiro(o.landsInOpeningHand)),
    landsByTurn: inteiros(o.landsByTurn),
    commanderCastTurns: inteiros(o.commanderCastTurns),
    drawn: contagem(o.drawn),
    cast: contagem(o.cast),
    landsPlayed: contagem(o.landsPlayed),
    damageDealt: inteiro(o.damageDealt),
    lossRound: typeof o.lossRound === 'number' && Number.isFinite(o.lossRound) ? Math.trunc(o.lossRound) : null,
  }
}

export function normalizarResumo(v: unknown): ResumoDaPartida | null {
  const o = objeto(v)
  if (o === null || !Array.isArray(o.seats)) return null
  const seats = o.seats.map(assentoDoResumo).filter((s): s is AssentoDoResumo => s !== null)
  if (seats.length === 0) return null
  return {
    winnerSeat: inteiroOuNulo(o.winnerSeat),
    turns: Math.max(0, inteiro(o.turns)),
    rounds: Math.max(0, inteiro(o.rounds)),
    seats,
  }
}

function partida(v: unknown): PartidaDaRodadaApi | null {
  const o = objeto(v)
  if (o === null || typeof o.indice !== 'number') return null
  const estado = ESTADOS_DA_PARTIDA.includes(o.estado as EstadoDaPartidaApi) ? (o.estado as EstadoDaPartidaApi) : 'esperando'
  return {
    indice: inteiro(o.indice),
    estado,
    oponentes: textos(o.oponentes),
    posicao: inteiro(o.posicao),
    turno: inteiroOuNulo(o.turno),
    duracaoMs: inteiroOuNulo(o.duracaoMs),
    erro: typeof o.erro === 'string' ? o.erro : null,
    substitutaDe: inteiroOuNulo(o.substitutaDe),
    resumo: normalizarResumo(o.resumo),
  }
}

/** A rodada, se a forma confere; `null` se não dá para confiar nela. */
export function normalizarRodada(v: unknown): RodadaApi | null {
  const o = objeto(v)
  if (o === null || typeof o.id !== 'string' || !Array.isArray(o.partidas)) return null
  if (!ESTADOS_DA_RODADA.includes(o.estado as EstadoDaRodadaApi)) return null
  return {
    id: o.id,
    estado: o.estado as EstadoDaRodadaApi,
    total: Math.max(0, inteiro(o.total)),
    partidas: o.partidas.map(partida).filter((p): p is PartidaDaRodadaApi => p !== null),
    erro: typeof o.erro === 'string' ? o.erro : null,
  }
}
