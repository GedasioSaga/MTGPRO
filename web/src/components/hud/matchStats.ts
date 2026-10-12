// `.ts` explícito: este arquivo roda tanto pelo bundler (Vite) quanto direto
// pelo `node --experimental-strip-types` no teste — o resolvedor ESM nativo
// do Node exige extensão em import de valor (import `type` é apagado antes de
// resolver, por isso `types/protocol` abaixo não precisa).
import { seatAccent } from '../../design/tokens.ts'
import type { GameView, MatchEvent, PlayerId } from '../../types/protocol'

/** Vida de cada jogador num instante da partida, indexada por assento. */
export interface LifeSample {
  turn: number
  life: number[]
}

/** Dano que cada jogador causou dentro de um turno, indexado por assento. */
export interface TurnDamage {
  turn: number
  dealt: number[]
}

export interface MatchStats {
  samples: LifeSample[]
  damage: TurnDamage[]
}

export const EMPTY_STATS: MatchStats = { samples: [], damage: [] }

/** Vida de referência usada como piso do gráfico e valor inicial de fallback. */
export const REFERENCE_LIFE = 20

/**
 * Quantos assentos a partida tem. `view` já carrega todos os jogadores (2 a 4
 * em Commander) — aqui só se lê o tamanho, com piso de 2 para o estado anterior
 * ao início da partida (`view` nulo).
 */
export function seatCountOf(view: GameView | null): number {
  return view && view.players.length >= 2 ? view.players.length : 2
}

function isSeat(player: PlayerId, seatCount: number): boolean {
  return Number.isInteger(player) && player >= 0 && player < seatCount
}

/**
 * Quem causou o dano. Em duelo dava para chutar "foi o outro" porque só havia
 * um outro. Em mesa de 3-4 isso não escolhe ninguém — por isso aqui se busca
 * o controlador da carta-fonte no snapshot atual. Se a fonte já não está mais
 * em jogo (foi pro cemitério antes do evento chegar), cai para o jogador
 * ativo, que é quem majoritariamente causa dano fora do próprio turno de
 * ninguém. Sem nenhuma das duas pistas, não adivinha — devolve `null` e o
 * dano fica de fora do total em vez de ser atribuído a esmo.
 */
function findDealer(view: GameView | null, sourceId: number, victim: PlayerId): PlayerId | null {
  const source = view?.cards.find((card) => card.id === sourceId)
  if (source) return source.controller
  if (view && view.activePlayer !== victim) return view.activePlayer
  return null
}

/** Acumula um `MatchEvent` no histórico. Pura: mesma entrada, mesma saída. */
export function reduceStats(
  current: MatchStats,
  event: MatchEvent,
  turn: number,
  view: GameView | null,
): MatchStats {
  const seatCount = seatCountOf(view)

  switch (event.type) {
    case 'lifeChanged': {
      if (!isSeat(event.player, seatCount)) return current
      const last = current.samples[current.samples.length - 1]
      const life = last ? last.life.slice() : Array<number>(seatCount).fill(event.total)
      life[event.player] = event.total
      return { ...current, samples: [...current.samples, { turn, life }] }
    }

    case 'damageToPlayer': {
      if (!isSeat(event.player, seatCount)) return current
      const dealer = findDealer(view, event.source, event.player)
      if (dealer === null || !isSeat(dealer, seatCount)) return current
      const damage = current.damage.slice()
      const index = damage.findIndex((entry) => entry.turn === turn)
      if (index === -1) {
        const dealt = Array<number>(seatCount).fill(0)
        dealt[dealer] = event.amount
        damage.push({ turn, dealt })
      } else {
        const dealt = damage[index].dealt.slice()
        dealt[dealer] += event.amount
        damage[index] = { turn, dealt }
      }
      return { ...current, damage }
    }

    default:
      return current
  }
}

// ---------------------------------------------------------------------------
// Leitura da view — um valor por assento, para quantos assentos existirem.
// ---------------------------------------------------------------------------

export function playerNames(view: GameView | null, seatCount: number): string[] {
  return Array.from({ length: seatCount }, (_, seat) => view?.players[seat]?.name ?? `Jogador ${seat + 1}`)
}

export function currentLives(view: GameView | null, samples: LifeSample[], seatCount: number): number[] {
  if (view && view.players.length >= seatCount) {
    return Array.from({ length: seatCount }, (_, seat) => view.players[seat]?.life ?? 0)
  }
  const last = samples[samples.length - 1]
  return last ? last.life : Array<number>(seatCount).fill(REFERENCE_LIFE)
}

export function handCounts(view: GameView | null, seatCount: number): number[] {
  return Array.from({ length: seatCount }, (_, seat) => view?.players[seat]?.handCount ?? 0)
}

export function permanentCounts(view: GameView | null, seatCount: number): number[] {
  return Array.from({ length: seatCount }, (_, seat) => view?.battlefield[seat]?.length ?? 0)
}

/** A vida de cada assento no FIM de cada turno — um ponto por turno no gráfico. */
export interface LifeByTurn {
  turns: number[]
  /** `lives[assento][i]` é a vida do assento ao fim de `turns[i]`. */
  lives: number[][]
}

/**
 * Um ponto por turno, do primeiro turno amostrado até `currentTurn`. As
 * amostras chegam uma por mudança de vida, várias num mesmo turno; o gráfico
 * "por turno" lê só o valor com que cada turno terminou. Turno sem mudança
 * repete o anterior — a linha fica reta, que é o que aconteceu.
 *
 * `currentLives`, quando vem, é a vida que a MESA mostra agora (a visão), e
 * vira o ponto do turno corrente. As amostras saem dos eventos, que andam à
 * frente da visão dentro de um lote: sem isto o ponto final do gráfico e o
 * número da legenda divergiam por um instante.
 */
export function lifeByTurn(
  samples: LifeSample[],
  seatCount: number,
  currentTurn: number,
  currentLives?: number[],
): LifeByTurn {
  const lives: number[][] = Array.from({ length: seatCount }, () => [])
  if (samples.length === 0) return { turns: [], lives }
  const first = samples[0].turn
  const last = Math.max(currentTurn, samples[samples.length - 1].turn)
  const turns: number[] = []
  let cursor = 0
  for (let turn = first; turn <= last; turn += 1) {
    while (cursor + 1 < samples.length && samples[cursor + 1].turn <= turn) cursor += 1
    turns.push(turn)
    for (let seat = 0; seat < seatCount; seat += 1) lives[seat].push(samples[cursor].life[seat] ?? 0)
  }
  if (currentLives !== undefined && turns[turns.length - 1] === currentTurn) {
    for (let seat = 0; seat < seatCount; seat += 1) {
      const now = currentLives[seat]
      if (now !== undefined) lives[seat][turns.length - 1] = now
    }
  }
  return { turns, lives }
}

/** Dano causado por cada assento num turno; zeros quando ninguém causou. */
export function damageInTurn(damage: TurnDamage[], turn: number, seatCount: number): number[] {
  const entry = damage.find((d) => d.turn === turn)
  return Array.from({ length: seatCount }, (_, seat) => entry?.dealt[seat] ?? 0)
}

export function damageTotals(damage: TurnDamage[], seatCount: number): number[] {
  return damage.reduce<number[]>(
    (acc, entry) => acc.map((value, seat) => value + (entry.dealt[seat] ?? 0)),
    Array<number>(seatCount).fill(0),
  )
}

/**
 * Cor de identidade do assento, para o gráfico de vida e a legenda.
 *
 * Lê `seatAccent`, que é a ÚNICA tabela de cor de assento do projeto.
 * Existiu por um tempo uma segunda tabela aqui, montada com as cores de mana,
 * porque `seatAccent` tinha só dois tons e `% 2` fazia o assento 2 repetir a
 * cor do 0 — dois jogadores liam como um só numa mesa de quatro. A raiz foi
 * corrigida em 27/08/2026 (`seatAccent` passou a ter quatro), e a segunda
 * tabela saiu junto: duas tabelas de cor divergindo é exatamente o defeito que
 * o comentário de `seatSwatch` documenta ter custado caro antes.
 *
 * A função continua existindo, e não foi substituída por uma chamada direta,
 * porque ela é o ponto onde os testes travam a regressão: cor distinta por
 * assento e determinística pelo índice.
 */
export function seatColor(seat: number): { core: string; bright: string } {
  // Indexa `seatAccent` direto, e nao `seatSwatch` de `board/boardVisuals.tsx`:
  // aquele arquivo tem JSX, e o `node --test --experimental-strip-types` que roda
  // estes testes nao processa JSX. Mesma tabela, caminho que o teste alcanca.
  const swatch = seatAccent[seat % seatAccent.length]
  return { core: swatch.core, bright: swatch.bright }
}
