/**
 * O que acontece com a mesa quando você concede (`ForgeMatch.tsx`,
 * `handleConcedeRequest`). Puro, para ter teste.
 */

/**
 * Quantos oponentes ainda vivos seguem na mesa se você sair. Dois ou mais: a
 * partida continua entre eles (mesa de 3-4) e a tela oferece assistir até o
 * fim. Um só (duelo, ou mesa já reduzida): conceder termina a partida com a
 * vitória dele, e a tela vai direto ao menu, como sempre foi.
 */
export function oponentesQueSeguem(jogadores: readonly { id: number; hasLost: boolean }[], assentoLocal: number): number {
  return jogadores.filter((j) => j.id !== assentoLocal && !j.hasLost).length
}

export function concessaoDeixaAMesaSeguindo(
  jogadores: readonly { id: number; hasLost: boolean }[],
  assentoLocal: number,
): boolean {
  return oponentesQueSeguem(jogadores, assentoLocal) >= 2
}
