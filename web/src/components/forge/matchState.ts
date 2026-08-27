/**
 * Do `GameView` cru para o `MatchState` que a tela lê.
 *
 * O motor manda tudo em listas paralelas indexadas por assento
 * (`battlefield: ObjectId[][]`, `hands`, `graveyards`, `exiles`, `command`) mais
 * uma lista achatada de `cards`. Isso é ótimo para serializar e péssimo para
 * desenhar: cada painel que precisasse do cemitério do assento 2 teria que
 * refazer a mesma indexação, e bastaria um deles indexar por posição na lista
 * enquanto outro indexa por `PlayerId` para a tela mostrar o cemitério do
 * vizinho — um bug que só aparece quando alguém perde o jogo e sai da mesa.
 *
 * Então a indexação acontece UMA vez, aqui, e é função pura: mesmo `GameView`,
 * mesmo resultado. Sem React, sem store, testável direto.
 */

import type { CardView, GameView, ObjectId, PlayerId } from '../../types/protocol'
import type { MatchState, Seat } from './types'

/** Índice `id -> carta`. O `GameView.cards` é lista; quase todo consumo é lookup. */
export function indexCards(cards: readonly CardView[]): Record<ObjectId, CardView> {
  const byId: Record<ObjectId, CardView> = {}
  for (const card of cards) byId[card.id] = card
  return byId
}

/**
 * Resolve uma lista de identificadores em cartas, descartando o que não existe.
 *
 * Descartar em silêncio é deliberado: entre o motor mandar um `cardMoved` e
 * mandar o `GameView` novo há uma janela em que uma zona cita uma carta que
 * ainda não chegou. Estourar aí derrubaria a tela por causa de um quadro.
 *
 * Exportada: `ForgeMatch.tsx` reusa exatamente esta função para resolver
 * `view.graveyards`/`exiles`/`command` ao abrir uma zona (defeito 10) — a
 * alternativa era duplicar a mesma lógica de "descarta o que não existe" ali,
 * e duas cópias divergem na primeira mudança.
 */
export function resolve(ids: readonly ObjectId[] | undefined, byId: Record<ObjectId, CardView>): CardView[] {
  if (ids === undefined) return []
  const out: CardView[] = []
  for (const id of ids) {
    const card = byId[id]
    if (card !== undefined) out.push(card)
  }
  return out
}

/**
 * O campo de batalha de um assento.
 *
 * Vem de `view.battlefield[seat]`, mas com uma correção que o Forge também faz:
 * o que importa é quem CONTROLA a permanente, não quem é dono dela. Uma criatura
 * roubada por `Mind Control` aparece no campo de quem roubou. O motor já emite
 * `controller` em cada carta, então a lista por assento é conferida contra ele.
 */
function battlefieldOf(view: GameView, seat: PlayerId, byId: Record<ObjectId, CardView>): CardView[] {
  return resolve(view.battlefield[seat], byId).filter((c) => c.controller === seat)
}

/**
 * Monta os assentos na ordem em que eles sentam à mesa.
 *
 * `localSeat` é o assento do jogador deste cliente. Ele vem primeiro na lista
 * porque o layout inteiro é escrito do ponto de vista dele: o `FIELD_0` do
 * `match.xml` é a célula de baixo, e a célula de baixo é sempre a sua.
 */
export function buildMatchState(
  view: GameView,
  cards: Record<ObjectId, CardView>,
  localSeat: PlayerId,
): MatchState {
  // O store já mantém um índice; se ele vier vazio, reconstrói do próprio view.
  const byId = Object.keys(cards).length > 0 ? cards : indexCards(view.cards)

  const seats: Seat[] = view.players.map((player) => {
    const id = player.id
    return {
      id,
      name: player.name,
      life: player.life,
      poison: player.poison,
      isActive: player.isActive,
      hasPriority: player.hasPriority,
      hasLost: player.hasLost,
      isLocal: id === localSeat,
      handCount: player.handCount,
      libraryCount: player.libraryCount,
      graveyardCount: player.graveyardCount,
      exileCount: player.exileCount,
      commandCount: view.command[id]?.length ?? 0,
      manaPool: [
        player.manaPool.colored[0],
        player.manaPool.colored[1],
        player.manaPool.colored[2],
        player.manaPool.colored[3],
        player.manaPool.colored[4],
        player.manaPool.colorless,
      ] as const,
      battlefield: battlefieldOf(view, id, byId),
      hand: resolve(view.hands[id], byId),
    }
  })

  return { view, seats, byId, localSeat }
}

/**
 * Os assentos na ordem de exibição: o local primeiro, depois os oponentes na
 * ordem de turno a partir dele.
 *
 * O Forge reordena assim em multiplayer (`CMatchUI.sortPlayersForMultiplayer`,
 * chamado em `CMatchUI.java:1223`) e a razão é prática: com os oponentes em
 * ordem de turno, a aba vizinha à sua é sempre a de quem joga em seguida.
 */
export function seatsInDisplayOrder(state: MatchState): Seat[] {
  const ordem = seatOrderFrom(state.seats.map((s) => s.id), state.localSeat)
  const porId = new Map(state.seats.map((s) => [s.id, s]))
  const out: Seat[] = []
  for (const id of ordem) {
    const assento = porId.get(id)
    if (assento !== undefined) out.push(assento)
  }
  return out
}

/**
 * A mesma rotação, sobre identificadores crus.
 *
 * Existe separada porque o dock precisa da ordem ANTES de o `MatchState`
 * existir: quem monta as abas de campo roda antes de os assentos serem
 * resolvidos, e passar o estado inteiro só para tirar dele uma lista de números
 * inverteria a dependência à toa.
 */
export function seatOrderFrom(
  ids: readonly PlayerId[],
  localSeat: PlayerId,
): PlayerId[] {
  const n = ids.length
  if (n === 0) return []
  const start = ids.indexOf(localSeat)
  const from = start < 0 ? 0 : start
  const out: PlayerId[] = []
  for (let i = 0; i < n; i++) out.push(ids[(from + i) % n])
  return out
}

/**
 * O que os painéis de detalhe e de imagem mostram quando o cursor não está
 * sobre nada.
 *
 * O Forge deixa esses dois painéis VAZIOS até alguém passar o mouse numa carta
 * — eles guardam a última carta apontada e mais nada. Isso funciona para quem
 * está com a mão no mouse o tempo todo, e desperdiça um quinto da tela para
 * quem acabou de olhar. Vinte por cento da área dizendo "nada em foco" é área
 * que não paga aluguel.
 *
 * Aqui eles têm um padrão, e a ordem não é arbitrária — é a ordem em que a
 * pergunta "o que está acontecendo agora?" se responde:
 *
 *   1. o topo da pilha, se houver — é o que vai resolver primeiro e é a única
 *      coisa da mesa que ainda pode ser respondida;
 *   2. um atacante declarado, se houver — no passo de combate é o que decide
 *      vida;
 *   3. nada, se a mesa estiver realmente parada.
 *
 * Esta é uma diferença deliberada em relação ao original, não um descuido de
 * porte.
 */
export function defaultFocus(
  view: GameView,
  byId: Record<ObjectId, CardView>,
): CardView | null {
  const topo = view.stack.at(-1)
  if (topo !== undefined) {
    const fonte = byId[topo.sourceCard]
    if (fonte !== undefined) return fonte
  }
  for (const card of view.cards) {
    if (card.attacking !== null) return card
  }
  return null
}

/**
 * Quantas cartas mudaram no campo de um assento desde a última vez que o
 * jogador olhou para ele.
 *
 * É o `(3 new)` que a aba de campo de oponente mostra. Com três oponentes em
 * abas, sem esse contador o jogador não teria como saber que algo aconteceu na
 * mesa que ele não está vendo — e "não saber que algo aconteceu" é a única
 * desvantagem real de abas contra painéis lado a lado. O contador é o que paga
 * essa dívida.
 *
 * Guarda os identificadores vistos por assento; a diferença é quantos são novos.
 */
export class UnseenTracker {
  private seen = new Map<PlayerId, Set<ObjectId>>()

  /** Chame quando o jogador passar a ver o campo do assento. */
  markSeen(seat: PlayerId, cards: readonly CardView[]): void {
    this.seen.set(seat, new Set(cards.map((c) => c.id)))
  }

  /** Quantas permanentes do assento ainda não foram vistas. */
  count(seat: PlayerId, cards: readonly CardView[]): number {
    const seen = this.seen.get(seat)
    // Primeiro olhar não é novidade: a mesa inicial não deve piscar "12 new".
    if (seen === undefined) {
      this.markSeen(seat, cards)
      return 0
    }
    let n = 0
    for (const card of cards) if (!seen.has(card.id)) n++
    return n
  }

  forget(seat: PlayerId): void {
    this.seen.delete(seat)
  }
}
