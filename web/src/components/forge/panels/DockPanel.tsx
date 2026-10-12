/**
 * O dock de botões de ação (`VDock.java:75,96,305-315`).
 *
 * Grade horizontal centralizada, botões de 30x30px com 10px de espaçamento,
 * na ordem exata do enum `DockButtonId`. "Concede" e "Offer Draw" existem no
 * Forge mas ficam OCULTOS por padrão (`VDock.java:314-315`) — aqui entram na
 * lista com `hidden: true` e só aparecem com `showHiddenButtons`.
 *
 * Sem sprite disponível para os ícones (pedido explícito da tarefa): cada um
 * é um SVG inline, geométrico, no mesmo estilo de `hud/GameLog.tsx`.
 *
 * Este painel não decide o que cada botão FAZ — motor de jogo, macro gravado
 * e configuração de auto-yield vivem fora do escopo de UI. Ele só desenha o
 * estado (ligado/desligado/desabilitado) e emite `onAction`.
 *
 * EXCEÇÃO: os três primeiros botões (pausar/continuar, avançar um evento,
 * ciclar velocidade). Eles não vêm do Forge — vieram do trilho flutuante que
 * era `hud/PlaybackBar.tsx` (defeito 3 da análise de jogabilidade) — e o
 * estado que controlam (`playing`, `speed`, `connection`) já mora inteiro em
 * `matchStore`, do mesmo jeito que a pastilha antiga lia e escrevia. Por
 * isso eles leem `useMatchStore` e disparam a ação direto, sem passar por
 * `onAction`: `ForgeMatch.tsx` não precisa saber que existem, e a costura com
 * a tela de partida fica em zero. Pausar e avançar ficam apagados com você
 * na mesa (`MatchStore.podePausar`).
 */

import type { CSSProperties, ReactElement, ReactNode } from 'react'
import { clsx } from 'clsx'
import { MAX_SPEED, useMatchStore } from '../../../state/matchStore'
import type { PanelProps } from '../types'
import './panels.css'

/**
 * `EDockButtonId` do Forge, mesma ordem de `VDock.java:305-315` — com três a
 * mais no início que o Forge não tem: `playPause`, `stepEvent` e
 * `speedCycle`, o transporte que saiu do trilho flutuante (ver o comentário
 * no topo do arquivo).
 */
export type DockButtonId =
  | 'playPause'
  | 'stepEvent'
  | 'speedCycle'
  | 'autoPass'
  | 'yieldSettings'
  | 'macroRecord'
  | 'macroPlay'
  | 'endTurn'
  | 'alphaStrike'
  | 'targetingArcs'
  | 'autoYieldsAndTriggers'
  | 'viewDeckList'
  | 'concede'
  | 'offerDraw'

/** Os três estados que "Targeting Arcs" cicla, com o ícone mudando junto. */
export type TargetingArcsState = 'off' | 'mouseover' | 'on'

export interface DockPanelProps extends PanelProps {
  /** Botões de alternância (ligado destaca em ciano, `.forgeDock__btn--on`). */
  toggled?: Partial<Record<DockButtonId, boolean>>
  /** Opacidade 0.38, mesmo valor de `VDock.java:663`. */
  disabled?: Partial<Record<DockButtonId, boolean>>
  /** Por que cada botão desabilitado está desligado — vira o `title`. Botão
   *  que parece ativo e não faz nada é pior que ausente; o motivo escrito
   *  evita o jogador clicar de novo achando que travou. */
  disabledReason?: Partial<Record<DockButtonId, string>>
  /** Estado corrente do ciclo de "Targeting Arcs". */
  targetingArcs?: TargetingArcsState
  /** Concede/Offer Draw ficam ocultos por padrão (VDock.java:314-315). */
  showHiddenButtons?: boolean
  onAction?: (id: DockButtonId) => void
}

interface DockButtonSpec {
  id: DockButtonId
  label: string
  hidden?: boolean
}

const BUTTONS: readonly DockButtonSpec[] = [
  { id: 'playPause', label: 'Pausar/Continuar' },
  { id: 'stepEvent', label: 'Avançar um evento' },
  { id: 'speedCycle', label: 'Velocidade' },
  { id: 'autoPass', label: 'Auto-Pass' },
  { id: 'yieldSettings', label: 'Yield Settings' },
  { id: 'macroRecord', label: 'Macro Record' },
  { id: 'macroPlay', label: 'Macro Play' },
  { id: 'endTurn', label: 'End Turn' },
  { id: 'alphaStrike', label: 'Alpha Strike' },
  { id: 'targetingArcs', label: 'Targeting Arcs' },
  { id: 'autoYieldsAndTriggers', label: 'Auto Yields & Triggers' },
  { id: 'viewDeckList', label: 'View Deck List' },
  { id: 'concede', label: 'Concede', hidden: true },
  { id: 'offerDraw', label: 'Offer Draw', hidden: true },
]

const BUTTON_SIZE = 30
const BUTTON_GAP = 10

/**
 * Os cinco degraus que `speedCycle` percorre, na ordem do clique. `matchStore`
 * aceita qualquer valor entre 0.25 e `MAX_SPEED` (`clampSpeed`), mas só estes
 * cinco têm glifo — os mesmos que a pastilha antiga oferecia como botão.
 * `number[]`, e não uma tupla literal: é o que deixa `SPEED_STEPS.indexOf
 * (speed)` aceitar `speed: number` sem precisar de `as` para estreitar o
 * tipo.
 */
const SPEED_STEPS: readonly number[] = [0.5, 1, 2, 4, MAX_SPEED]

/** Alias local só para o nome ficar autoexplicativo nos dois lugares que o
 *  usam (`SpeedIcon`, `speedLabel`) — mesmo valor de `MAX_SPEED`. */
const INSTANT_SPEED = MAX_SPEED

/** Próximo degrau no ciclo. Roda um `indexOf` em vez de `Math.min`/`Math.max`
 *  porque os degraus não são igualmente espaçados (0.5, 1, 2, 4, 8): a conta
 *  certa é "próxima posição da lista", não "próximo múltiplo". Velocidade
 *  fora da lista (não deveria acontecer — só este botão e os atalhos de
 *  teclado escrevem `speed`, e os dois só usam estes cinco valores) volta
 *  para o primeiro degrau em vez de travar em -1 + 1 = 0 por acidente. */
function nextSpeed(current: number): number {
  const index = SPEED_STEPS.indexOf(current)
  if (index === -1) return SPEED_STEPS[0]
  return SPEED_STEPS[(index + 1) % SPEED_STEPS.length]
}

/** Rótulo curto o bastante para caber no ícone de 18px. */
function speedGlyph(value: number): string {
  if (value === 0.5) return '½'
  return String(value)
}

/** Rótulo completo, para o tooltip — aqui o espaço sobra. */
function speedLabel(value: number): string {
  return value === INSTANT_SPEED ? 'Instantâneo' : `${speedGlyph(value)}×`
}

export function DockPanel({
  toggled = {},
  disabled = {},
  disabledReason = {},
  targetingArcs = 'off',
  showHiddenButtons = false,
  onAction,
}: DockPanelProps): ReactElement {
  // Só a geometria da grade vai inline; cor e fonte são do `panels.css`.
  const chrome: CSSProperties = gridVars()

  // Os três botões de transporte leem e escrevem `matchStore` direto (ver o
  // comentário no topo do arquivo) — nada disto passa por `onAction`.
  const playing = useMatchStore((s) => s.playing)
  const speed = useMatchStore((s) => s.speed)
  const connection = useMatchStore((s) => s.connection)
  const pause = useMatchStore((s) => s.pause)
  const resume = useMatchStore((s) => s.resume)
  const setSpeed = useMatchStore((s) => s.setSpeed)
  const step = useMatchStore((s) => s.step)
  const podePausar = useMatchStore((s) => s.podePausar)
  // Partida encerrada (ou que caiu com a conexão) não tem o que pausar,
  // retomar ou avançar. Com você na mesa também não: o servidor ignora a
  // pausa, e parar só a tela esconderia a sua pergunta enquanto o prazo dela
  // corre lá (`MatchStore.podePausar`).
  const partidaAcabou = connection === 'done' || connection === 'lost'
  const transportDisabled = partidaAcabou || !podePausar
  // O motivo só aparece quando é ele que apaga: com a partida encerrada, o
  // botão apagado já se explica.
  const motivoSemTransporte = !partidaAcabou && !podePausar ? MOTIVO_SEM_PAUSA_COM_HUMANO : null

  const visible = BUTTONS.filter((button) => !button.hidden || showHiddenButtons)

  return (
    <div className="forgePanel forgeDock" style={chrome}>
      <div className="forgeDock__grid">
        {visible.map((button) => {
          const isOn =
            button.id === 'targetingArcs'
              ? targetingArcs !== 'off'
              : button.id === 'playPause'
                ? playing
                : toggled[button.id] === true
          // `speedCycle` nunca desabilita (a pastilha antiga também deixava
          // trocar velocidade com a partida encerrada — só pausar/continuar/
          // avançar perdem sentido aí).
          const ehTransporte = button.id === 'playPause' || button.id === 'stepEvent'
          const isDisabled = disabled[button.id] === true || (ehTransporte && transportDisabled)
          const motivo = ehTransporte && motivoSemTransporte !== null ? motivoSemTransporte : disabledReason[button.id]
          const tooltip = dockTooltip(button, targetingArcs, motivo, { playing, speed })
          return (
            <button
              key={button.id}
              type="button"
              className={clsx('forgeDock__btn', isOn && 'forgeDock__btn--on')}
              disabled={isDisabled}
              title={tooltip}
              aria-label={tooltip}
              /*
               * Botão de ESTADO anuncia o estado nos dois sentidos; botão de
               * AÇÃO não anuncia nenhum.
               *
               * Antes a condição terminava em `|| isOn`, e o efeito era que um
               * toggle DESLIGADO perdia o atributo: `Auto-Pass` desligado ficava
               * indistinguível de um botão comum para leitor de tela, enquanto
               * `Targeting Arcs` — no mesmo dock, com a mesma função — anunciava
               * "off". Quem decide agora é a presença da chave em `toggled`, que
               * é exatamente o mapa dos botões que carregam estado.
               */
              aria-pressed={
                button.id === 'targetingArcs' ||
                button.id === 'playPause' ||
                button.id in toggled
                  ? isOn
                  : undefined
              }
              onClick={() => {
                switch (button.id) {
                  case 'playPause':
                    if (playing) pause()
                    else resume()
                    return
                  case 'stepEvent':
                    step()
                    return
                  case 'speedCycle':
                    setSpeed(nextSpeed(speed))
                    return
                  default:
                    onAction?.(button.id)
                }
              }}
            >
              <DockIcon id={button.id} targetingArcs={targetingArcs} playing={playing} speed={speed} />
            </button>
          )
        })}
      </div>
    </div>
  )
}

/** Por que pausar/avançar estão apagados com você na mesa. */
const MOTIVO_SEM_PAUSA_COM_HUMANO = 'com você na mesa a partida não pausa: o prazo da sua decisão corre no servidor'

function dockTooltip(
  button: DockButtonSpec,
  targetingArcs: TargetingArcsState,
  reason: string | undefined,
  transport: { playing: boolean; speed: number },
): string {
  const base = ((): string => {
    switch (button.id) {
      case 'targetingArcs':
        return `${button.label} (${targetingArcs})`
      case 'playPause':
        return transport.playing ? 'Pausar' : 'Continuar'
      case 'stepEvent':
        return button.label
      case 'speedCycle':
        return `Velocidade: ${speedLabel(transport.speed)} — clique para mudar`
      default:
        return button.label
    }
  })()
  return reason === undefined ? base : `${base} — ${reason}`
}

/** Bridge tipado para as duas custom properties que `panels.css` lê — mesmo
 *  padrão de `CardDetail.tsx` (`CSSProperties & { '--x'?: string }`), sem
 *  precisar do cast `as CSSProperties` que `boardVisuals.tsx#cssVars` usa. */
function gridVars(): CSSProperties & { '--dock-btn-size'?: string; '--dock-btn-gap'?: string } {
  return { '--dock-btn-size': `${BUTTON_SIZE}px`, '--dock-btn-gap': `${BUTTON_GAP}px` }
}

function Svg({ children }: { children: ReactNode }): ReactElement {
  return (
    <svg viewBox="0 0 24 24" fill="none" className="forgeDock__icon" aria-hidden="true">
      {children}
    </svg>
  )
}

function DockIcon({
  id,
  targetingArcs,
  playing,
  speed,
}: {
  id: DockButtonId
  targetingArcs: TargetingArcsState
  playing: boolean
  speed: number
}): ReactElement {
  switch (id) {
    case 'playPause':
      return playing ? <PauseIcon /> : <PlayIcon />
    case 'stepEvent':
      return <StepIcon />
    case 'speedCycle':
      return <SpeedIcon value={speed} />
    case 'autoPass':
      return (
        <Svg>
          <path d="M4 5v14l8-7-8-7Z" fill="currentColor" />
          <path d="M13 5v14l8-7-8-7Z" fill="currentColor" opacity="0.6" />
        </Svg>
      )
    case 'yieldSettings':
      return (
        <Svg>
          <circle cx="12" cy="12" r="3" stroke="currentColor" strokeWidth="1.6" />
          <path
            d="M12 3.5v2.2M12 18.3v2.2M20.5 12h-2.2M5.7 12H3.5M17.7 6.3l-1.6 1.6M7.9 16.1l-1.6 1.6M17.7 17.7l-1.6-1.6M7.9 7.9 6.3 6.3"
            stroke="currentColor"
            strokeWidth="1.5"
            strokeLinecap="round"
          />
        </Svg>
      )
    case 'macroRecord':
      return (
        <Svg>
          <circle cx="12" cy="12" r="7" stroke="currentColor" strokeWidth="1.6" />
          <circle cx="12" cy="12" r="4" fill="currentColor" />
        </Svg>
      )
    case 'macroPlay':
      return (
        <Svg>
          <circle cx="12" cy="12" r="7" stroke="currentColor" strokeWidth="1.6" />
          <path d="M10 8.5v7l6-3.5-6-3.5Z" fill="currentColor" />
        </Svg>
      )
    case 'endTurn':
      return (
        <Svg>
          <path
            d="M6 4v16M6 5h11l-2.5 3.5L17 12H6"
            stroke="currentColor"
            strokeWidth="1.6"
            strokeLinejoin="round"
          />
        </Svg>
      )
    case 'alphaStrike':
      return (
        <Svg>
          <path
            d="M4 20 15 9M13 5 19 5 19 11M6 18l-1 3 3-1"
            stroke="currentColor"
            strokeWidth="1.7"
            strokeLinecap="round"
            strokeLinejoin="round"
          />
          <path
            d="M12 20 20 12M17 5.5 21 9.5"
            stroke="currentColor"
            strokeWidth="1.4"
            strokeLinecap="round"
            opacity="0.7"
          />
        </Svg>
      )
    case 'targetingArcs':
      return <TargetingArcsIcon state={targetingArcs} />
    case 'autoYieldsAndTriggers':
      return (
        <Svg>
          <path
            d="M12 3.5c-4.5 1-4.5 5-4.5 8.5 0 2-.7 3-2 4h13c-1.3-1-2-2-2-4 0-3.5 0-7.5-4.5-8.5Z"
            stroke="currentColor"
            strokeWidth="1.5"
            strokeLinejoin="round"
          />
          <path d="M10 18.5a2 2 0 0 0 4 0" stroke="currentColor" strokeWidth="1.5" strokeLinecap="round" />
        </Svg>
      )
    case 'viewDeckList':
      return (
        <Svg>
          <rect x="4.5" y="3.5" width="15" height="17" rx="1.4" stroke="currentColor" strokeWidth="1.4" />
          <path d="M7.5 8h9M7.5 12h9M7.5 16h5.5" stroke="currentColor" strokeWidth="1.3" strokeLinecap="round" />
        </Svg>
      )
    case 'concede':
      return (
        <Svg>
          <path d="M6 3v18" stroke="currentColor" strokeWidth="1.6" strokeLinecap="round" />
          <path d="M6 4.5h11l-2.5 3 2.5 3H6Z" fill="currentColor" />
        </Svg>
      )
    case 'offerDraw':
      return (
        <Svg>
          <path
            d="M3.5 13.5 8 9l2.5 2 3-3.5L18 12M3.5 17.5h17"
            stroke="currentColor"
            strokeWidth="1.5"
            strokeLinecap="round"
            strokeLinejoin="round"
          />
        </Svg>
      )
  }
}

/** Alvo de mira, com o preenchimento crescendo a cada estado do ciclo. */
function TargetingArcsIcon({ state }: { state: TargetingArcsState }): ReactElement {
  const fillOpacity = state === 'off' ? 0 : state === 'mouseover' ? 0.4 : 0.85
  return (
    <Svg>
      <circle cx="12" cy="12" r="8" stroke="currentColor" strokeWidth="1.5" />
      <circle cx="12" cy="12" r="4.5" stroke="currentColor" strokeWidth="1.3" />
      <circle cx="12" cy="12" r="4.5" fill="currentColor" fillOpacity={fillOpacity} />
      <path d="M12 2v3M12 19v3M2 12h3M19 12h3" stroke="currentColor" strokeWidth="1.3" strokeLinecap="round" />
    </Svg>
  )
}

/* --------------------------------------------------------------------- */
/* Transporte (ex-hud/PlaybackBar.tsx) — mesmos traços que a pastilha      */
/* flutuante usava, só realocados aqui.                                   */
/* --------------------------------------------------------------------- */

function PlayIcon(): ReactElement {
  return (
    <Svg>
      <path d="M7 5.5v13l12-6.5-12-6.5Z" fill="currentColor" />
    </Svg>
  )
}

function PauseIcon(): ReactElement {
  return (
    <Svg>
      <rect x="6.5" y="5" width="4" height="14" rx="1" fill="currentColor" />
      <rect x="13.5" y="5" width="4" height="14" rx="1" fill="currentColor" />
    </Svg>
  )
}

function StepIcon(): ReactElement {
  return (
    <Svg>
      <path d="M6 5.5v13l9-6.5-9-6.5Z" fill="currentColor" />
      <rect x="16.5" y="5" width="2.2" height="14" rx="1" fill="currentColor" />
    </Svg>
  )
}

/**
 * Ícone do ciclo de velocidade. É o único ícone do dock que não é puramente
 * geométrico — carrega o número do degrau atual como texto, porque é o único
 * jeito de cumprir "velocidade visível sem hover" sem inventar um segundo
 * lugar na tela para mostrar o valor. No teto (`INSTANT_SPEED`) volta ao
 * raio que a pastilha antiga já usava para "instantâneo", porque ali não há
 * dígito curto o bastante para caber.
 */
function SpeedIcon({ value }: { value: number }): ReactElement {
  if (value >= INSTANT_SPEED) {
    return (
      <Svg>
        <path d="M13 3 5 13.5h5.2L10.5 21 19 9.5h-5.4L13 3Z" fill="currentColor" />
      </Svg>
    )
  }
  return (
    <Svg>
      <text
        x="12"
        y="12.5"
        textAnchor="middle"
        dominantBaseline="middle"
        fontSize="11"
        fontWeight="700"
        fill="currentColor"
      >
        {speedGlyph(value)}
      </text>
    </Svg>
  )
}
