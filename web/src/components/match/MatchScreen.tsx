import { useEffect, useState } from 'react'
import type { ReactElement, ReactNode } from 'react'
import { ForgeMatch } from '../forge/ForgeMatch'
import { GameLog } from '../hud/GameLog'
import { Hud } from '../hud/Hud'
import { MatchSetup } from '../hud/MatchSetup'
import { StatsPanel } from '../hud/StatsPanel'
import { ChoicePanel } from './ChoicePanel'
import { FxLayer } from '../../fx/FxLayer'
import { useMatchStore } from '../../state/matchStore'

/**
 * A mesa: tudo que existe enquanto uma partida está em cena.
 *
 * Saiu do `App` para que os atalhos morem AQUI. Eles escutam a janela inteira, e
 * escutando a janela inteira a partir do topo do aplicativo, digitar "r" no menu
 * abriria o registro de uma partida que não existe.
 */

/** Tecla que abre/fecha cada painel. Espaço, seta e 1-4 já são da PlaybackBar. */
const LOG_KEY = 'r'
const STATS_KEY = 'l'

function isTyping(target: EventTarget | null): boolean {
  return (
    target instanceof HTMLElement &&
    (target.tagName === 'INPUT' || target.tagName === 'TEXTAREA' || target.isContentEditable)
  )
}

export interface MatchScreenProps {
  /** Volta ao menu. Desmontar a mesa já chama `teardown` — ver o efeito abaixo. */
  onVoltarAoMenu: () => void
}

export function MatchScreen({ onVoltarAoMenu }: MatchScreenProps): ReactElement {
  const teardown = useMatchStore((s) => s.teardown)
  // Fechados por padrão: a mesa é o espetáculo, telemetria é consulta.
  const [logOpen, setLogOpen] = useState(false)
  const [statsOpen, setStatsOpen] = useState(false)

  // Isto é um simulador: ninguém joga, mas alguém escolhe o confronto. Quem
  // dispara `start` é a tela de abertura; daí em diante o HUD assume.
  useEffect(() => teardown, [teardown])

  useEffect(() => {
    function onKeyDown(event: KeyboardEvent): void {
      if (event.ctrlKey || event.metaKey || event.altKey) return
      if (isTyping(event.target)) return

      if (event.key === 'Escape') {
        setLogOpen(false)
        setStatsOpen(false)
        return
      }
      const key = event.key.toLowerCase()
      if (key === LOG_KEY) setLogOpen((value) => !value)
      else if (key === STATS_KEY) setStatsOpen((value) => !value)
    }
    window.addEventListener('keydown', onKeyDown)
    return () => window.removeEventListener('keydown', onKeyDown)
  }, [])

  return (
    <>
      {/* Sem `table-felt`: o feltro era da mesa antiga, que desenhava o tapete
          ela mesma. A tela do Forge é uma janela de painéis, e o fundo dela
          vive em `forge.css`. */}
      <div className="app-shell__table" data-fx-shake>
        <ForgeMatch onVoltarAoMenu={onVoltarAoMenu} />
      </div>

      <Rail
        side="left"
        title="Registro"
        hotkey={LOG_KEY}
        open={logOpen}
        onToggle={() => setLogOpen((value) => !value)}
      >
        <GameLog />
      </Rail>

      <Rail
        side="right"
        title="Leitura"
        hotkey={STATS_KEY}
        open={statsOpen}
        onToggle={() => setStatsOpen((value) => !value)}
      >
        <StatsPanel className="app-rail__card" />
      </Rail>

      <Hud />
      <FxLayer />
      {/* Depois do `FxLayer` e antes do `MatchSetup`: a pergunta cobre a mesa
          e os efeitos, mas nao a tela de abertura, que so aparece quando nao
          ha partida — e sem partida nao ha pergunta. */}
      <ChoicePanel />
      <MatchSetup onVoltarAoMenu={onVoltarAoMenu} />

      {/* A saída da partida agora é o `x` da aba na barra de menu, como no
          Forge. O botão flutuante saiu daqui porque ele pousava exatamente
          sobre a célula superior esquerda do dock — o painel de pilha — e
          cobria as abas dela. */}
    </>
  )
}

interface RailProps {
  side: 'left' | 'right'
  title: string
  hotkey: string
  open: boolean
  onToggle: () => void
  children: ReactNode
}

/**
 * Painel de telemetria em overlay.
 *
 * Deixou de ser coluna do grid: fechado, devolve a largura INTEIRA à mesa e
 * some numa aba fina na borda; aberto, desliza por cima do tabuleiro com fundo
 * translúcido. A mesa nunca reflui — o que muda é só o que está por cima dela.
 */
function Rail({ side, title, hotkey, open, onToggle, children }: RailProps) {
  const id = `rail-${side}`
  const label = open ? `Fechar ${title.toLowerCase()}` : `Abrir ${title.toLowerCase()}`

  return (
    <>
      <button
        type="button"
        className="app-rail-tab"
        data-side={side}
        data-open={open}
        aria-expanded={open}
        aria-controls={id}
        title={`${label} (${hotkey.toUpperCase()})`}
        onClick={onToggle}
      >
        <span className="app-rail-tab__text">{title}</span>
        <span className="app-rail-tab__key" aria-hidden="true">
          {hotkey.toUpperCase()}
        </span>
      </button>

      <aside
        className="app-rail"
        id={id}
        data-side={side}
        data-open={open}
        aria-label={title}
        inert={!open}
      >
        <div className="app-rail__head">
          <span className="app-rail__title">{title}</span>
          <button type="button" className="app-rail__close" onClick={onToggle} title={label}>
            {side === 'left' ? '‹' : '›'}
          </button>
        </div>
        <div className="app-rail__body">{children}</div>
      </aside>
    </>
  )
}
