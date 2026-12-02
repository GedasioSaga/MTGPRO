import { useCallback, useState } from 'react'
import { MenuScreen } from './components/menu/MenuScreen'
import { TelaEmObra } from './components/menu/TelaEmObra'
import type { MenuId } from './components/menu/menuItems'
import { MatchScreen } from './components/match/MatchScreen'
import { EditorScreen } from './components/editor/EditorScreen'
import type { Baralho } from './components/editor/deckModel'
import { idDeLobby } from './components/hud/deckEmbutido'
import { pedirBaralhoNoLobby } from './components/hud/pedidoDeBaralho'
import { ProfileScreen } from './components/profile/ProfileScreen'
import { ConfigScreen } from './components/config/ConfigScreen'
import { MaterialDefs } from './design/materials'
import { useMovimentoReduzido } from './design/moderno'
import { MIN_DURATION_MS } from './fx/fxMotion'
import { duration } from './design/tokens'
import { useMatchStore } from './state/matchStore'
import { FIXTURE } from './dev/applyFixture'
import { FIXTURE_LAB, fonteDaFixtureDoLab } from './dev/fixtureLaboratorio'
import { LaboratorioScreen } from './components/laboratorio/LaboratorioScreen'
import type { FonteDoLab } from './components/laboratorio/useLaboratorio'
import './App.css'

// `?fixture=laboratorio[-pronto|-rodando|-perdida]` abre o Laboratório com
// baralhos e servidor falsos — como `?fixture=` abre a mesa sem o motor.
const FONTE_DO_LAB: FonteDoLab | undefined = FIXTURE_LAB === null ? undefined : fonteDaFixtureDoLab(FIXTURE_LAB)

/**
 * Seis telas, nenhum roteador: os destinos não justificam uma dependência, e a
 * máquina inteira cabe aqui.
 *
 * `igniting` existe por um motivo funcional, não estético: ela mantém as duas
 * telas montadas para o custo de primeira montagem da mesa (`ForgeMatch`) ser
 * pago DEBAIXO do menu que se dissolve, e não como um engasgo depois dele.
 *
 * Cada destino do menu tem agora tela própria — o nome do estado é o próprio
 * `MenuId`. Só `encerrada` continua na sala parametrizada, porque a despedida
 * do navegador não é uma tela, é um aviso.
 */
type Screen =
  | { kind: 'menu' }
  | { kind: 'igniting' }
  | { kind: 'match' }
  | { kind: 'editor' }
  | { kind: 'profile' }
  | { kind: 'config' }
  | { kind: 'laboratorio' }
  | { kind: 'encerrada' }

export default function App() {
  // No menu não há partida, então isto resolve para 0 — âmbar, que é exatamente
  // o acento desta tela. `data-active-player` alimenta `--accent` no tema.
  const activePlayer = useMatchStore((s) => s.view?.activePlayer ?? 0)
  // Sistema OU preferência "Movimento: Reduzido" — o mesmo critério do menu,
  // que já encurta a dissolução para 120 ms; esperar os 700 ms cheios aqui
  // deixava a tela parada depois do fade.
  const reduced = useMovimentoReduzido()
  // Com `?fixture=` na URL a aplicação abre direto na mesa. É como o portão de
  // validade e o juiz cego chegam sempre à MESMA tela, sem passar pelo menu e
  // sem depender do motor ter subido.
  const [screen, setScreen] = useState<Screen>(
    FIXTURE_LAB !== null ? { kind: 'laboratorio' } : FIXTURE === null ? { kind: 'menu' } : { kind: 'match' },
  )
  const [lastChosen, setLastChosen] = useState<MenuId | null>(null)

  // Identidade estável: toda tela filha registra `Escape` num efeito com esta
  // função na dependência, e um retorno novo por render religaria o ouvinte.
  const voltarAoMenu = useCallback(() => setScreen({ kind: 'menu' }), [])
  // Do lobby direto para o Editor: o atalho da grade quando nenhum baralho
  // serve no formato escolhido.
  const abrirEditor = useCallback(() => setScreen({ kind: 'editor' }), [])

  // "Jogar" numa caixa do Editor: direto para o lobby, sem passar pelo menu
  // (não há menu montado para dissolver), com o baralho no Jogador 1.
  const jogarComBaralho = useCallback((baralho: Baralho) => {
    pedirBaralhoNoLobby({ idDeLobby: idDeLobby(baralho), formato: baralho.formato })
    setLastChosen('duelo')
    setScreen({ kind: 'match' })
  }, [])

  function choose(id: MenuId): void {
    setLastChosen(id)
    // A confirmação e a saída são da própria navegação, que só volta a falar
    // conosco por `onFarewell`.
    if (id === 'sair') return
    if (id === 'duelo') {
      setScreen({ kind: 'igniting' })
      // Com movimento reduzido a ignição inteira é pulada e sobra o crossfade.
      const wait = reduced ? MIN_DURATION_MS : duration.dramatic
      window.setTimeout(() => setScreen({ kind: 'match' }), wait)
      return
    }
    // Sobram os três destinos com tela própria, e o id É o nome do estado.
    setScreen({ kind: id })
  }

  const showMenu = screen.kind === 'menu' || screen.kind === 'igniting'
  const showMatch = screen.kind === 'igniting' || screen.kind === 'match'

  return (
    <div className="app-shell" data-active-player={activePlayer}>
      {/* Biblioteca de filtros: ids globais, montada UMA vez e antes de todo
          consumidor — `filter="url(#…)"` so resolve o que ja existe no DOM. */}
      <MaterialDefs />

      {showMatch ? <MatchScreen onVoltarAoMenu={voltarAoMenu} onAbrirEditor={abrirEditor} /> : null}

      {showMenu ? (
        <MenuScreen
          igniting={screen.kind === 'igniting'}
          returnFocus={lastChosen}
          onChoose={choose}
          onFarewell={() => {
            setLastChosen('sair')
            setScreen({ kind: 'encerrada' })
          }}
        />
      ) : null}

      {screen.kind === 'editor' ? <EditorScreen onBack={voltarAoMenu} onJogar={jogarComBaralho} /> : null}
      {screen.kind === 'profile' ? <ProfileScreen onBack={voltarAoMenu} /> : null}
      {screen.kind === 'config' ? <ConfigScreen onBack={voltarAoMenu} /> : null}
      {screen.kind === 'laboratorio' ? (
        <LaboratorioScreen onBack={voltarAoMenu} onAbrirEditor={abrirEditor} fonte={FONTE_DO_LAB} />
      ) : null}
      {screen.kind === 'encerrada' ? <TelaEmObra onBack={voltarAoMenu} /> : null}
    </div>
  )
}
