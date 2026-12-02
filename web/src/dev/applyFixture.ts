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
import { choiceFromLocation, fixtureFromLocation } from './fixtureMatch'
import { indexCards } from '../components/forge/matchState'
import { SKIN } from '../components/forge/skin'
import { normalizarAcabamento } from '../components/card/acabamento'
import { definirVisualDeFixture } from '../components/card/useVisualDaCarta'
import { chaveDoNome, visualDaCarta } from '../components/card/visualNaMesa'
import type { VisualDaCarta } from '../components/card/visualNaMesa'

/** O assento do jogador local nas fixtures (`LOCAL` em `fixtureMatch.ts`). */
const ASSENTO_LOCAL = 0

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

  const mesa = FIXTURE
  // A pergunta da fixture, quando ela abre uma (`FIXTURE_CHOICES`). Sem motor
  // do outro lado, responder não pode ir para um socket que não existe (a
  // tela marcaria a conexão perdida): a resposta fica anotada em
  // `window.__RESPOSTAS_DA_FIXTURE__`, para quem confere de fora ler, e a
  // pergunta fecha como fecharia de verdade.
  const pergunta = choiceFromLocation(window.location.search)
  const respostas: number[] = []
  ;(window as unknown as { __RESPOSTAS_DA_FIXTURE__: number[] }).__RESPOSTAS_DA_FIXTURE__ = respostas
  const responder = (index: number): void => {
    respostas.push(index)
    useMatchStore.setState({ choice: null, choiceRecebidaEm: null })
  }
  // A divisão (`choice.divide`) não passa por `answerChoice`: vai por `divide`
  // e, sem motor, ficaria aberta para sempre. Anotada à parte, mesma ideia.
  const divisoes: number[][] = []
  // `window` não declara o campo de conferência; mesmo padrão das linhas acima.
  ;(window as unknown as { __DIVISOES_DA_FIXTURE__: number[][] }).__DIVISOES_DA_FIXTURE__ = divisoes
  const dividir = (amounts: readonly number[]): void => {
    divisoes.push([...amounts])
    useMatchStore.setState({ choice: null, choiceRecebidaEm: null })
  }
  const aplicar = (): void =>
    useMatchStore.setState({
      view: mesa,
      cards: indexCards(mesa.cards),
      playerNames: mesa.players.map((p) => p.name),
      // `connection: 'live'` e `playing: false` juntos: a mesa está em cena
      // (senão a tela de abertura cobriria tudo, porque ela aparece com
      // `connection === 'idle'`) e parada (senão a animação andaria e cada
      // captura pegaria um quadro diferente).
      connection: 'live',
      playing: false,
      offline: true,
      outcome: mesa.outcome,
      turnsPlayed: mesa.turn,
      ...(pergunta === null
        ? {}
        : { choice: pergunta, choiceRecebidaEm: Date.now(), answerChoice: responder, divide: dividir }),
    })
  aplicar()

  // Quadro novo vindo "do motor", para medir a mesa sob atualização sem ponte
  // (`perfilarFichas.cjs`). Recebe o quadro como TEXTO e decodifica aqui, na
  // mesma tarefa, como o socket faria: todo `CardView` chega como objeto
  // novo, igual a `viewPatch` em `state/partida.ts`. Atrás do `?fixture=`.
  // `atual()` devolve o quadro em cena, como texto, para o script montar o próximo.
  ;(window as unknown as { __QUADRO_DA_FIXTURE__: unknown }).__QUADRO_DA_FIXTURE__ = {
    aplicar(texto: string): void {
      const view = JSON.parse(texto) as typeof mesa
      useMatchStore.setState({ view, cards: indexCards(view.cards), outcome: view.outcome, turnsPlayed: view.turn })
    },
    atual(): string {
      return JSON.stringify(useMatchStore.getState().view)
    },
  }

  // Em desenvolvimento o `StrictMode` monta, desmonta e remonta cada efeito, e
  // a desmontagem do `MatchScreen` chama `teardown` — que zera a store e
  // apagava a mesa congelada antes do primeiro quadro (a URL caía no lobby).
  // Reaplica UMA vez e para de ouvir: sair da mesa depois disso continua
  // levando ao menu, como sempre.
  const pararDeOuvir = useMatchStore.subscribe((estado) => {
    if (estado.view !== null) return
    pararDeOuvir()
    aplicar()
  })

  // `&foil=galaxyfoil` (ou qualquer acabamento de `card/acabamento.ts`): todas
  // as cartas do jogador local ficam com esse acabamento. A mesa congelada não
  // tem baralho do Editor de onde tirar a escolha, e medir a fluidez da mesa
  // com foil (mão de 7, campo cheio) precisa de uma mesa que não mude.
  //
  // `&foilEstresse=1` passa por cima da regra e põe o acabamento em TODA carta
  // visível, de todo jogador, fichas inclusive: é a mesa mais cara possível,
  // muito além da mão de 7 e do campo de 10 que o jogador de fato terá.
  const parametros = new URLSearchParams(window.location.search)
  const foil = normalizarAcabamento(parametros.get('foil'))
  if (foil !== null) {
    const estresse = parametros.get('foilEstresse') === '1'
    const porNome = new Map<string, VisualDaCarta>()
    for (const carta of FIXTURE.cards) {
      if (carta.owner === ASSENTO_LOCAL && carta.name !== null) {
        porNome.set(chaveDoNome(carta.name), { imagem: null, acabamento: foil })
      }
    }
    const regra = { dono: ASSENTO_LOCAL, porNome }
    definirVisualDeFixture((carta) =>
      estresse
        ? carta.name === null || carta.faceDown
          ? null
          : { imagem: null, acabamento: foil }
        : visualDaCarta(regra, carta),
    )
  }
}
