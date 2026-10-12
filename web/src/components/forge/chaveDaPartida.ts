/**
 * Um número por partida, para servir de `key` da mesa (`MatchScreen`).
 *
 * A mesa guarda estado que é DA PARTIDA e não da tela: paradas armadas,
 * Auto-Pass, Auto Yields, macros, o contador de novidades por aba. "Jogar de
 * novo" carregava tudo isso para a partida seguinte (revisão R2,
 * `ForgeMatch.tsx:349`) — inclusive paradas que o servidor novo não conhece,
 * porque `HumanAgent.paradas_armadas` é por conexão. Remontar por partida zera
 * tudo de uma vez, sem uma lista de `set*(inicial)` que esquece o próximo
 * estado que alguém criar.
 *
 * A partida é o `setup` da store: `start` grava um objeto novo a cada partida
 * (inclusive em "Jogar de novo", que repete os baralhos), e nada mais o troca.
 * A semente não serve de chave — dois `start` podem repetir a mesma.
 */

const chaves = new WeakMap<object, number>()
let proxima = 1

/** `0` sem partida; um número novo para cada `setup` novo. */
export function chaveDaPartida(setup: object | null): number {
  if (setup === null) return 0
  const existente = chaves.get(setup)
  if (existente !== undefined) return existente
  const nova = proxima
  proxima += 1
  chaves.set(setup, nova)
  return nova
}
