/**
 * O assento que este cliente controla (`ForgeMatch.tsx`). Puro, para ter teste.
 */
import type { PlayerId } from '../../types/protocol'

/** De onde a mesa é vista quando ninguém joga nela: mesa só de bots, ou a demo sem `setup`. */
const ASSENTO_SEM_HUMANO: PlayerId = 0

/**
 * O índice do assento humano em `setup.seats`. Esse é o mesmo número que o
 * servidor guarda como `assento_humano` (`routes.rs`) e o `PlayerId` dele no
 * `GameView`, porque `setup.seats` é o `seats` do `start` sem reordenar. Era
 * fixo em 0, mas o lobby deixa sentar em qualquer assento ("Eu jogo aqui",
 * `MatchSetup.tsx`). Com você no Jogador 3, a mesa mostrava a mão do bot do
 * assento 0 como sua, e o servidor derrubava a partida no primeiro
 * `armStop`/`concede` de um assento que não era o seu.
 */
export function assentoLocalDaMesa(setup: { seats: readonly { human?: boolean }[] } | null): PlayerId {
  if (setup === null) return ASSENTO_SEM_HUMANO
  const humano = setup.seats.findIndex((assento) => assento.human === true)
  return humano < 0 ? ASSENTO_SEM_HUMANO : humano
}
