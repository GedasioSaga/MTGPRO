/**
 * Injeta a mesa congelada na store quando a URL pede.
 *
 * Efeito de módulo, não efeito de componente, e isso é deliberado: a store
 * precisa já estar preenchida quando o primeiro render acontecer. Se a
 * injeção fosse num `useEffect`, o primeiro quadro sairia com `view === null`,
 * a tela de abertura apareceria, e a medição capturaria o quadro errado ou
 * dependeria de esperar o quadro certo — instabilidade que o portão de validade
 * não pode ter.
 *
 * Sem `?fixture=` na URL isto não faz nada, então o caminho de quem joga não
 * paga nada por existir.
 */

import { useMatchStore } from '../state/matchStore'
import { fixtureFromLocation } from './fixtureMatch'
import { indexCards } from '../components/forge/matchState'
import { SKIN } from '../components/forge/skin'

/** A fixture pedida nesta sessão, ou `null`. Lida uma vez. */
export const FIXTURE = typeof window === 'undefined'
  ? null
  : fixtureFromLocation(window.location.search)

if (FIXTURE !== null) {
  // A paleta exposta para o portão de validade conferir de fora.
  //
  // O portão precisa saber se as cores derivaram, e ler isso do bundle não é
  // possível a partir do Playwright. Publicar aqui é o caminho mais direto — e
  // fica atrás do `?fixture=`, então nunca aparece para quem joga.
  ;(window as unknown as { __FORGE_SKIN__: typeof SKIN }).__FORGE_SKIN__ = SKIN

  useMatchStore.setState({
    view: FIXTURE,
    cards: indexCards(FIXTURE.cards),
    playerNames: FIXTURE.players.map((p) => p.name),
    // `connection: 'live'` e `playing: false` juntos: a mesa está em cena
    // (senão a tela de abertura cobriria tudo, porque ela aparece com
    // `connection === 'idle'`) e parada (senão a animação andaria e cada
    // captura pegaria um quadro diferente).
    connection: 'live',
    playing: false,
    offline: true,
    outcome: FIXTURE.outcome,
    turnsPlayed: FIXTURE.turn,
    log: [...FIXTURE.logTail],
  })
}
