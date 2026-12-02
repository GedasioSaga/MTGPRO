/**
 * De onde um baralho guardado veio, lido pelo prefixo do id.
 *
 * Os decks prontos de Commander (`GET /api/precons`) e os decks médios do
 * EDHREC (`GET /api/edhrec/deck-medio`) entram como baralhos comuns do
 * Editor, mas com id `precon-…` e `medio-…`. O prefixo é o que separa os três
 * grupos na lista do Editor, no lobby e no sorteio do Laboratório — sem campo
 * novo no baralho, então baralho gravado antes continua "seu".
 */

export type OrigemDoBaralho = 'seu' | 'precon' | 'medio'

export const PREFIXO_DO_PRECON = 'precon-'
export const PREFIXO_DO_MEDIO = 'medio-'

/** A ordem em que os grupos aparecem: os do jogador primeiro. */
export const ORIGENS_DO_BARALHO: readonly OrigemDoBaralho[] = ['seu', 'precon', 'medio']

/** Título do grupo nas listas. */
export const TITULO_DO_GRUPO: Readonly<Record<OrigemDoBaralho, string>> = {
  seu: 'Seus baralhos',
  precon: 'Decks prontos',
  medio: 'Decks médios do EDHREC',
}

/** Como a legenda da caixa diz de onde o baralho veio. */
export const ROTULO_DA_ORIGEM: Readonly<Record<OrigemDoBaralho, string>> = {
  seu: 'Meu baralho',
  precon: 'Deck pronto',
  medio: 'Deck médio do EDHREC',
}

export function origemDoBaralho(id: string): OrigemDoBaralho {
  if (id.startsWith(PREFIXO_DO_PRECON)) return 'precon'
  if (id.startsWith(PREFIXO_DO_MEDIO)) return 'medio'
  return 'seu'
}

/** Separa a lista nos três grupos, mantendo a ordem de cada um. */
export function separarPorOrigem<T>(itens: readonly T[], idDe: (item: T) => string): Record<OrigemDoBaralho, T[]> {
  const grupos: Record<OrigemDoBaralho, T[]> = { seu: [], precon: [], medio: [] }
  for (const item of itens) grupos[origemDoBaralho(idDe(item))].push(item)
  return grupos
}
