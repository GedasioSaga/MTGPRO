/**
 * O sorteio das mesas de uma rodada: para cada partida, três oponentes entre
 * os OUTROS baralhos do jogador e a cadeira do baralho em teste.
 *
 * Semente fixa, mesmo sorteio: o teste confere a mesa exata e a fixture
 * reproduz a mesma rodada. O servidor recebe a mesa já sorteada; ele não
 * sorteia nada, só joga.
 */
// Extensão explícita só no import de VALOR, para o `node --test`.
import { origemDoBaralho } from '../editor/origemDoBaralho.ts'

/**
 * De onde saem os oponentes: os baralhos do jogador (o padrão de sempre), os
 * decks prontos de Commander, os decks médios do EDHREC, ou os três juntos.
 * Rodadas de grupos diferentes são séries separadas: não somam.
 */
export type GrupoDeOponentes = 'seus' | 'precon' | 'medio' | 'misturado'

export const GRUPOS_DE_OPONENTES: readonly GrupoDeOponentes[] = ['seus', 'precon', 'medio', 'misturado']

export function ehGrupoDeOponentes(valor: unknown): valor is GrupoDeOponentes {
  return typeof valor === 'string' && (GRUPOS_DE_OPONENTES as readonly string[]).includes(valor)
}

/**
 * Os oponentes possíveis do grupo, sem o baralho em teste. "Seus" exclui os
 * `precon-` e `medio-`, como era antes de eles existirem; "misturado" junta
 * todos.
 */
export function oponentesDoGrupo<T extends { id: string }>(
  baralhos: readonly T[],
  grupo: GrupoDeOponentes,
  idDoTeste: string | null,
): T[] {
  return baralhos.filter((b) => {
    if (b.id === idDoTeste) return false
    if (grupo === 'misturado') return true
    const origem = origemDoBaralho(b.id)
    return grupo === 'seus' ? origem === 'seu' : origem === grupo
  })
}

/** Partidas que uma rodada joga. */
export const PARTIDAS_POR_RODADA = 20
/** Commander de quatro: o baralho em teste mais três oponentes. */
export const JOGADORES_NA_MESA = 4
export const OPONENTES_POR_MESA = JOGADORES_NA_MESA - 1
/** Quantas partidas o servidor joga ao mesmo tempo (decisão do usuário, 02/12/2026). */
export const PARTIDAS_SIMULTANEAS = 3

const UINT32 = 0x1_0000_0000

/** Gerador de 32 bits pequeno e rápido; mesma semente, mesma sequência. */
export function mulberry32(semente: number): () => number {
  let a = semente >>> 0
  return () => {
    a = (a + 0x6d2b79f5) | 0
    let t = Math.imul(a ^ (a >>> 15), 1 | a)
    t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t
    return ((t ^ (t >>> 14)) >>> 0) / UINT32
  }
}

export interface MesaSorteada {
  /** Ids dos três baralhos oponentes, na ordem das cadeiras livres. */
  oponentes: string[]
  /** A cadeira do baralho em teste, de 0 a 3. */
  posicao: number
  /** Semente da partida no Forge (u32). */
  semente: number
}

/** `true` quando há oponentes distintos bastantes para uma mesa sem repetição. */
export function podeSortear(idsDosOponentes: readonly string[]): boolean {
  return new Set(idsDosOponentes).size >= OPONENTES_POR_MESA
}

/**
 * As mesas da rodada. Os três oponentes de cada mesa são distintos entre si
 * (Fisher-Yates parcial); entre mesas, o sorteio é livre — por isso uns
 * baralhos aparecem mais vezes que outros, e a tela diz isso.
 *
 * Lança `RangeError` com menos de três oponentes distintos: a tela confere
 * com `podeSortear` antes e mostra o motivo no botão.
 */
export function sortearMesas(
  sementeBase: number,
  idsDosOponentes: readonly string[],
  quantas: number = PARTIDAS_POR_RODADA,
): MesaSorteada[] {
  const ids = [...new Set(idsDosOponentes)]
  if (ids.length < OPONENTES_POR_MESA) {
    throw new RangeError(`precisa de ${OPONENTES_POR_MESA} oponentes distintos, há ${ids.length}`)
  }
  const aleatorio = mulberry32(sementeBase)
  const mesas: MesaSorteada[] = []
  for (let m = 0; m < quantas; m++) {
    const pool = ids.slice()
    const oponentes: string[] = []
    for (let k = 0; k < OPONENTES_POR_MESA; k++) {
      const j = k + Math.floor(aleatorio() * (pool.length - k))
      const escolhido = pool[j]
      pool[j] = pool[k]
      pool[k] = escolhido
      oponentes.push(escolhido)
    }
    const posicao = Math.floor(aleatorio() * JOGADORES_NA_MESA)
    const semente = Math.floor(aleatorio() * UINT32) >>> 0
    mesas.push({ oponentes, posicao, semente })
  }
  return mesas
}

/**
 * Quem senta na cadeira `assento` de uma mesa: o baralho em teste na
 * `posicao`, e os oponentes preenchendo as outras cadeiras em ordem.
 * Devolve `-1` para o baralho em teste, ou o índice do oponente (0 a 2).
 */
export function oponenteNaCadeira(assento: number, posicao: number): number {
  if (assento === posicao) return -1
  return assento < posicao ? assento : assento - 1
}

/** O inverso: a cadeira do oponente `indice` (0 a 2) numa mesa com o teste em `posicao`. */
export function cadeiraDoOponente(indice: number, posicao: number): number {
  return indice < posicao ? indice : indice + 1
}
