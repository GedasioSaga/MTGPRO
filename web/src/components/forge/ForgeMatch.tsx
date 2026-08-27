/**
 * A tela de partida inteira: barra de menu em cima, dock ocupando o resto.
 *
 * É o único lugar que conhece todas as peças. O dock não sabe o que é um campo
 * de batalha, o campo não sabe que existe um painel de pilha, e nenhum deles
 * sabe de onde vem o estado — quem costura é este arquivo, e por isso é aqui
 * que se olha quando alguma coisa aparece no lugar errado.
 *
 * A divisão vertical não é estética: as frações do `match.xml` são da área de
 * conteúdo, e a área de conteúdo é o que sobra abaixo da barra de menu (no
 * Forge, `pnlContent` já desconta a barra antes de converter fração em pixel —
 * `SResizingUtil.java:145-191`). O `[data-dock-root]` marca essa área para que
 * o portão de validade meça contra ela e não contra o viewport.
 */

import { useCallback, useMemo, useRef, useState } from 'react'
import type { ReactElement, ReactNode } from 'react'
import type { CardView, PlayerId } from '../../types/protocol'
import { useMatchStore } from '../../state/matchStore'
import { TargetArrows } from '../board/TargetArrows'
import { AutoSize } from './AutoSize'
import { Dock } from './dock/Dock'
import { Field } from './field/Field'
import { Hand } from './hand/Hand'
import { PlayArea } from './play/PlayArea'
import {
  CardDetailPanel,
  CardPicturePanel,
  CombatPanel,
  DependenciesPanel,
  DevPanel,
  DockPanel,
  LogPanel,
  PromptPanel,
  StackPanel,
} from './panels'
import { DEFAULT_MATCH_LAYOUT, docTitle, seatLayout, seatOfDoc } from './layout'
import type { DockLayout, DocId } from './layout'
import { MENU_BAR_H, MenuBar } from './MenuBar'
import { buildMatchState, defaultFocus, UnseenTracker } from './matchState'
import { PLAY_AREA, SKIN } from './skin'
import type { MatchState } from './types'
import './forge.css'

export interface ForgeMatchProps {
  onVoltarAoMenu: () => void
}

/**
 * Fases em que cada assento armou parada, por assento.
 *
 * Chave é `PlayerId`; valor é o conjunto de `PHASE_TRACK[].key`. Vive no topo
 * porque a trilha de fases de CADA campo lê a própria e escreve na própria — e
 * duas trilhas na tela ao mesmo tempo (a sua e a do oponente em foco) não podem
 * compartilhar um conjunto só.
 */
type StopsPorAssento = Readonly<Record<PlayerId, ReadonlySet<string>>>

const SEM_PARADAS: ReadonlySet<string> = new Set()

export function ForgeMatch({ onVoltarAoMenu }: ForgeMatchProps): ReactElement | null {
  const view = useMatchStore((s) => s.view)
  const cards = useMatchStore((s) => s.cards)

  const [focused, setFocused] = useState<CardView | null>(null)
  const onFocus = useCallback((card: CardView | null) => setFocused(card), [])

  const [stops, setStops] = useState<StopsPorAssento>({})
  const toggleStop = useCallback((seat: PlayerId, phaseKey: string) => {
    setStops((atual) => {
      const doAssento = new Set(atual[seat] ?? SEM_PARADAS)
      if (doAssento.has(phaseKey)) doAssento.delete(phaseKey)
      else doAssento.add(phaseKey)
      return { ...atual, [seat]: doAssento }
    })
  }, [])

  // Quantas permanentes de cada oponente ainda não foram olhadas. Vive num ref
  // porque é memória entre renders, não estado que provoca render: mudar o
  // contador não pode, sozinho, redesenhar a mesa.
  const unseen = useRef(new UnseenTracker())

  const seats = view?.players.length ?? 2
  const [layout, setLayout] = useState<DockLayout>(() =>
    seatLayout(DEFAULT_MATCH_LAYOUT, seats),
  )

  // O layout acompanha a contagem de assentos: quando um jogador perde e sai da
  // mesa, a aba dele some. Sem isto sobraria uma aba apontando para um assento
  // que não existe mais, e clicar nela mostraria um campo vazio.
  const layoutParaAssentos = useMemo(() => seatLayout(layout, seats), [layout, seats])

  const match: MatchState | null = useMemo(() => {
    if (view === null) return null
    // Sem cursor sobre carta nenhuma, os painéis de detalhe e imagem mostram o
    // que importa agora em vez de "nada em foco" — ver `defaultFocus`.
    const emFoco = focused ?? defaultFocus(view, cards)
    // O assento local é sempre 0 hoje: o cliente que assiste é o do primeiro
    // jogador. Quando existir jogador humano em rede isto vem do servidor.
    return buildMatchState(view, cards, 0, emFoco)
  }, [view, cards, focused])

  const title = useCallback(
    (id: DocId): string => {
      if (match === null) return id
      return docTitle(id, {
        playerName: (s) => match.seats.find((x) => x.id === s)?.name ?? `Assento ${s}`,
        stackCount: match.view.stack.length,
        combatCount: match.view.cards.filter((c) => c.attacking !== null).length,
        unseen: (s) => {
          const assento = match.seats.find((x) => x.id === s)
          return assento === undefined ? 0 : unseen.current.count(s, assento.battlefield)
        },
      })
    },
    [match],
  )

  // Sem partida não há tela de partida. Quem cuida do vazio é o `MatchScreen`,
  // que monta a tela de abertura por cima.
  if (match === null) return null

  const painel = { match, onFocus }

  const render = (id: DocId): ReactNode => {
    const seat = seatOfDoc(id)

    if (seat !== null) {
      const assento = match.seats.find((s) => s.id === seat)
      if (assento === undefined) return null

      if (id.startsWith('HAND_')) {
        return (
          <AutoSize>
            {({ width, height }) => (
              <Hand cards={assento.hand} width={width} height={height} onFocus={onFocus} />
            )}
          </AutoSize>
        )
      }

      // Olhar para o campo é o que zera o contador de novidades da aba.
      unseen.current.markSeen(seat, assento.battlefield)
      return (
        <Field
          seat={assento}
          currentStep={match.view.step}
          // Espelhado quando não é o assento local: o campo do oponente fica no
          // topo da tela e é desenhado de cabeça para baixo, para que as
          // criaturas dos dois lados se encarem no meio.
          mirror={!assento.isLocal}
          armedStops={stops[seat] ?? SEM_PARADAS}
          onToggleStop={(phaseKey) => toggleStop(seat, phaseKey)}
        >
          <AutoSize>
            {({ width, height }) => (
              <PlayArea
                cards={assento.battlefield}
                width={width}
                height={height}
                mirror={!assento.isLocal}
                maxStackDepth={PLAY_AREA.DEFAULT_STACK_DEPTH}
                grouping="stack"
              />
            )}
          </AutoSize>
        </Field>
      )
    }

    switch (id) {
      case 'REPORT_MESSAGE':
        return (
          <PromptPanel
            {...painel}
            title={`Turno ${match.view.turn} — ${match.view.stepLabel}`}
            // `VPrompt.java:80`: o rótulo do botão da direita vira "End Turn"
            // quando a ação pendente é passar o turno.
            cancelLabel={match.view.priorityPlayer === match.localSeat ? 'End Turn' : 'Cancel'}
          />
        )
      case 'BUTTON_DOCK': return <DockPanel {...painel} />
      case 'REPORT_STACK': return <StackPanel {...painel} />
      case 'REPORT_COMBAT': return <CombatPanel {...painel} />
      case 'REPORT_LOG': return <LogPanel {...painel} />
      case 'REPORT_DEPENDENCIES': return <DependenciesPanel {...painel} />
      case 'CARD_DETAIL': return <CardDetailPanel {...painel} />
      case 'CARD_PICTURE': return <CardPicturePanel {...painel} />
      case 'DEV_MODE': return <DevPanel {...painel} />
      default: return null
    }
  }

  return (
    <div className="forge-match" style={{ background: SKIN.THEME2.css }}>
      <MenuBar seats={seats} onClose={onVoltarAoMenu} />

      <div
        className="forge-match__content"
        data-dock-root
        style={{ height: `calc(100% - ${MENU_BAR_H}px)` }}
      >
        <Dock
          layout={layoutParaAssentos}
          render={render}
          onLayoutChange={setLayout}
          title={title}
        />

        {/* Por cima de tudo e sem capturar clique: as setas ancoram em
            `data-card-id` e `data-player-id`, que campo e mão emitem. */}
        <TargetArrows view={match.view} />
      </div>
    </div>
  )
}
