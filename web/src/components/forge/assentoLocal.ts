/**
 * O assento que este cliente controla (`ForgeMatch.tsx`). Puro, para ter teste.
 */
import type { PlayerId } from '../../types/protocol'

/** De onde a mesa é vista quando ninguém joga nela: mesa só de bots, sem `setup`, ou a demo. */
const ASSENTO_SEM_HUMANO: PlayerId = 0

/**
 * O índice do assento humano em `setup.seats`. Esse é o mesmo número que o
 * servidor guarda como `assento_humano` (`routes.rs`) e o `PlayerId` dele no
 * `GameView`, porque `setup.seats` é o `seats` do `start` sem reordenar. Era
 * fixo em 0, mas o lobby deixa sentar em qualquer assento ("Eu jogo aqui",
 * `MatchSetup.tsx`). Com você no Jogador 3, a mesa mostrava a mão do bot do
 * assento 0 como sua, e o servidor derrubava a partida no primeiro
 * `armStop`/`concede` de um assento que não era o seu.
 *
 * Na demo (`offline`) é sempre 0, e o `setup` não vale. Ela entra depois de
 * `start(setup)`, quando o servidor não responde (`matchSocket.ts::fallbackToDemo`),
 * então o `setup` do lobby continua na store; mas a demo é um duelo gravado
 * (`demoMatch.ts`), não a mesa pedida. Com você no Jogador 3 de uma mesa de 4,
 * o assento 2 não existe nela e a mão sumia; no assento 1 de um duelo, a mão
 * do bot gravado aparecia como sua.
 */
export function assentoLocalDaMesa(
  setup: { seats: readonly { human?: boolean }[] } | null,
  offline: boolean,
): PlayerId {
  if (offline || setup === null) return ASSENTO_SEM_HUMANO
  const humano = setup.seats.findIndex((assento) => assento.human === true)
  return humano < 0 ? ASSENTO_SEM_HUMANO : humano
}
