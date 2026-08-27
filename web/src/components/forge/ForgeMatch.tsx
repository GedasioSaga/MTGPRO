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

import { useCallback, useEffect, useMemo, useRef, useState } from 'react'
import type { ReactElement, ReactNode } from 'react'
import type { CardView, ChoiceFrame, ChoiceOption, GameView, ObjectId, PlayerId } from '../../types/protocol'
import { findPassOption, useMatchStore } from '../../state/matchStore'
import { TargetArrows } from '../board/TargetArrows'
import { CardBrowser } from '../hud/CardBrowser'
import { StatsPanel } from '../hud/StatsPanel'
import { AutoSize } from './AutoSize'
import { Dock } from './dock/Dock'
import { Field } from './field/Field'
import { Hand } from './hand/Hand'
import { PlayArea } from './play/PlayArea'
import { useFocusStore } from './focusStore'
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
import type { DockButtonId, TargetingArcsState } from './panels'
import { DEFAULT_MATCH_LAYOUT, docTitle, seatLayout, seatOfDoc } from './layout'
import type { DockLayout, DocId } from './layout'
import { MENU_BAR_H, MenuBar } from './MenuBar'
import { buildMatchState, seatOrderFrom, UnseenTracker } from './matchState'
import { PLAY_AREA, SKIN } from './skin'
import type { MatchState } from './types'
import './forge.css'

/**
 * Botões do dock sem despachante de ação no protocolo hoje. `human.rs` não
 * expõe macro, auto-yield, alpha strike, concede nem offer draw — desenhar
 * o botão como se funcionasse seria a UI mentindo. `VDock.java:663` usa
 * alfa 0.38 para "existe, mas está desligado"; `DockPanel` já aplica isso
 * sozinho quando `disabled[id]` é `true`.
 */
const DOCK_DISABLED_STATIC: Partial<Record<DockButtonId, boolean>> = {
  autoPass: true,
  yieldSettings: true,
  macroRecord: true,
  macroPlay: true,
  alphaStrike: true,
  autoYieldsAndTriggers: true,
  concede: true,
  offerDraw: true,
}

const NO_PROTOCOL_REASON: Partial<Record<DockButtonId, string>> = {
  autoPass: 'Sem suporte no protocolo hoje',
  yieldSettings: 'Sem suporte no protocolo hoje',
  macroRecord: 'Sem suporte no protocolo hoje',
  macroPlay: 'Sem suporte no protocolo hoje',
  alphaStrike: 'Sem suporte no protocolo hoje',
  autoYieldsAndTriggers: 'Sem suporte no protocolo hoje',
  concede: 'Sem suporte no protocolo hoje',
  offerDraw: 'Sem suporte no protocolo hoje',
}

/**
 * Cruza `choice.options` com os objetos que cada uma toca — mão OU campo,
 * de qualquer assento. `ChoiceOption.objects` já vem pronto para isto
 * (`protocol.ts:521`: "para destacar as cartas no campo") — não precisamos
 * adivinhar qual carta representa qual opção, o servidor já disse.
 *
 * Uma carta pode aparecer em mais de uma opção (dois caminhos para lançar o
 * mesmo feitiço, por exemplo); por isso o valor é a lista inteira. Quem
 * decide o que fazer com mais de uma é `handleCardChoice` abaixo — o
 * cliente nunca escolhe sozinho entre elas.
 */
function linkChoiceToObjects(choice: ChoiceFrame | null): ReadonlyMap<ObjectId, ChoiceOption[]> {
  const links = new Map<ObjectId, ChoiceOption[]>()
  if (choice === null) return links
  for (const option of choice.options) {
    for (const object of option.objects) {
      const existing = links.get(object)
      if (existing !== undefined) existing.push(option)
      else links.set(object, [option])
    }
  }
  return links
}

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

/**
 * O assento que este cliente controla.
 *
 * Fixo em 0 hoje: quem assiste é sempre o primeiro jogador, e o servidor só
 * aceita UM assento humano por conexão (`protocol.rs:24-29`). Existe como
 * constante nomeada, e não como `0` solto em três lugares, porque no dia em que
 * o servidor disser qual assento é o seu, este é o único ponto que muda — e
 * porque `0` espalhado pelo arquivo não se distingue de um índice qualquer.
 */
const LOCAL_SEAT: PlayerId = 0

/**
 * Portão das setas de alvo: assina `useFocusStore` sozinho, isolado num
 * componente próprio.
 *
 * "on" sempre mostra; "mouseover" só mostra quando há carta em foco — e essa
 * segunda condição depende de `focused`. Se `ForgeMatch` lesse `focused`
 * diretamente para decidir isto, voltaria a re-renderizar a tela inteira a
 * cada hover, o mesmo problema que tirar `focused` do `MatchState` resolveu.
 * Isolado aqui, só este componente (que não desenha nada por si, só decide
 * se `TargetArrows` entra) re-renderiza.
 */
function TargetArrowsGate({
  view,
  mode,
}: {
  view: GameView
  mode: TargetingArcsState
}): ReactElement | null {
  const focused = useFocusStore((s) => s.focused)
  if (mode === 'on' || (mode === 'mouseover' && focused !== null)) {
    return <TargetArrows view={view} />
  }
  return null
}

export function ForgeMatch({ onVoltarAoMenu }: ForgeMatchProps): ReactElement | null {
  const view = useMatchStore((s) => s.view)
  const cards = useMatchStore((s) => s.cards)
  const choice = useMatchStore((s) => s.choice)
  const answerChoice = useMatchStore((s) => s.answerChoice)

  // Identidade estável (ver `focusStore.ts`) — passar isto como `onFocus`
  // para baixo não muda de referência entre renders, e ler `setFocus` (sem
  // ler `focused`) não inscreve este componente para re-renderizar a cada
  // hover.
  const onFocus = useFocusStore((s) => s.setFocus)

  // A opção que passa a prioridade — mesma conta que o botão "End Turn" do
  // dock usa (handleDockAction abaixo). Uma só fonte de verdade.
  const passOption = useMemo(() => findPassOption(choice), [choice])
  const choiceLinks = useMemo(() => linkChoiceToObjects(choice), [choice])

  // Carta com o menuzinho de desempate aberto — no máximo uma na mesa, por
  // isso mora aqui e não em cada `Hand`/`PlayArea` (evitaria duas abertas ao
  // mesmo tempo sem um dono central coordenando).
  const [pickerCardId, setPickerCardId] = useState<ObjectId | null>(null)
  // Pergunta nova (ou respondida): o menu de uma pergunta anterior não pode
  // sobreviver para a próxima, senão reabriria sozinho sem clique nenhum.
  useEffect(() => setPickerCardId(null), [choice])

  // Estado do fim de turno.
  //
  // O motor não tem uma ação de "encerrar turno" — `crates/mtg-core/src/
  // action.rs:145` só declara `PassPriority`. "Pular para o turno do
  // oponente" é, portanto, responder "Passar" repetidamente em nome do
  // jogador, até `view.turn` mudar ou até aparecer uma pergunta que não
  // tenha essa opção (aí o modo solta o controle em vez de travar uma
  // decisão obrigatória).
  //
  // Uma fonte de verdade para os DOIS botões "End Turn" (o do `PromptPanel`
  // e o do `DockPanel`): os dois chamam `handleEndTurnRequest` abaixo, e o
  // dock mostra o estado via `toggled`/`disabledReason` — props que já
  // existiam, sem precisar mexer em `DockPanel.tsx`.
  const [endTurnArmed, setEndTurnArmed] = useState(false)
  const [skipMode, setSkipMode] = useState(false)
  const skipStartTurnRef = useRef<number | null>(null)

  // Pergunta nova: a confirmação de uma pergunta anterior não sobrevive para
  // a próxima — senão um "tem certeza?" armado ficaria pendurado numa
  // pergunta totalmente diferente da que o armou.
  useEffect(() => setEndTurnArmed(false), [choice])

  // O motor da máquina: enquanto `skipMode` estiver ligado, toda pergunta que
  // chegar é respondida sozinha com a opção de passar. Sem opção de passar
  // (decisão obrigatória no meio do caminho, ex.: ordenar bloqueadores), o
  // modo desliga e devolve o controle — em vez de travar o jogo.
  useEffect(() => {
    if (!skipMode || choice === null) return
    const pass = findPassOption(choice)
    if (pass === null) {
      setSkipMode(false)
      return
    }
    answerChoice(pass.index)
  }, [skipMode, choice, answerChoice])

  // O turno virou: chegamos no turno do oponente, que era o objetivo — o
  // modo desliga sozinho.
  useEffect(() => {
    if (!skipMode || skipStartTurnRef.current === null) return
    if (view !== null && view.turn !== skipStartTurnRef.current) setSkipMode(false)
  }, [skipMode, view])

  // Toda resposta que o JOGADOR deu — OK, uma carta, um item da lista —
  // desarma a confirmação e desliga o modo de pular ("desligue o modo também
  // se o jogador clicar em qualquer coisa", regra 2 da tarefa). Só o efeito
  // acima (a máquina respondendo por conta própria) chama `answerChoice`
  // direto, sem passar por aqui — senão a própria resposta automática se
  // desligaria a cada pergunta.
  const handleAnswer = useCallback(
    (index: number) => {
      setSkipMode(false)
      setEndTurnArmed(false)
      answerChoice(index)
    },
    [answerChoice],
  )

  // Primeiro clique arma o aviso ("tem certeza?"); segundo clique confirma e
  // liga o modo; clique com o modo já ligado desliga. As três fases cabem no
  // mesmo botão — dock e prompt chamam esta função, nunca respondem sozinhos.
  const handleEndTurnRequest = useCallback(() => {
    if (skipMode) {
      setSkipMode(false)
      return
    }
    if (passOption === null) return
    if (!endTurnArmed) {
      setEndTurnArmed(true)
      return
    }
    setEndTurnArmed(false)
    skipStartTurnRef.current = view?.turn ?? null
    setSkipMode(true)
  }, [skipMode, passOption, endTurnArmed, view])

  const handleCardChoice = useCallback(
    (card: CardView, options: ChoiceOption[]) => {
      if (options.length === 1) {
        handleAnswer(options[0].index)
        return
      }
      // Mesma carta tocando mais de uma opção: o cliente NUNCA escolhe
      // sozinho (regra dura da tarefa) — só abre/fecha o menuzinho.
      setPickerCardId((current) => (current === card.id ? null : card.id))
    },
    [handleAnswer],
  )

  // OFF/MOUSEOVER/ON — puramente local, não é preferência do Forge real
  // (`FPref.UI_TARGETING_OVERLAY`) porque não há onde persistir isso ainda.
  const [targetingArcs, setTargetingArcs] = useState<TargetingArcsState>('off')
  // Navegador de cartas existente (`hud/CardBrowser.tsx`) reaproveitado para
  // "View Deck List" — não é o deck do jogador especificamente, é o que já
  // existe; a tarefa aceita essa leitura ("abra o que já existir").
  const [deckBrowserOpen, setDeckBrowserOpen] = useState(false)

  // Enquanto `skipMode` está ligado o botão fica clicável mesmo sem
  // `passOption` — é o único jeito de o jogador PARAR o modo no meio de uma
  // janela sem pergunta pendente (eventos ainda escoando entre um "Passar" e
  // o próximo).
  const dockDisabled = useMemo<Partial<Record<DockButtonId, boolean>>>(
    () => ({ ...DOCK_DISABLED_STATIC, endTurn: !skipMode && passOption === null }),
    [passOption, skipMode],
  )
  const dockDisabledReason = useMemo<Partial<Record<DockButtonId, string>>>(() => {
    const base =
      passOption !== null ? NO_PROTOCOL_REASON : { ...NO_PROTOCOL_REASON, endTurn: 'Nenhuma prioridade para passar agora' }
    if (skipMode) return { ...base, endTurn: 'Pulando até o turno do oponente — clique para parar' }
    if (endTurnArmed) return { ...base, endTurn: 'Clique de novo para confirmar' }
    return base
  }, [passOption, skipMode, endTurnArmed])
  // Realce ligado/desligado (mesma cor de aba ativa do skin) para o botão
  // mostrar que a confirmação está armada ou que o modo está rodando —
  // requisito 4 da tarefa, sem precisar de estado novo em `DockPanel`.
  const dockToggled = useMemo<Partial<Record<DockButtonId, boolean>>>(
    () => ({ endTurn: endTurnArmed || skipMode }),
    [endTurnArmed, skipMode],
  )

  const handleDockAction = useCallback(
    (id: DockButtonId) => {
      switch (id) {
        case 'endTurn':
          handleEndTurnRequest()
          return
        case 'targetingArcs':
          setTargetingArcs((current) =>
            current === 'off' ? 'mouseover' : current === 'mouseover' ? 'on' : 'off',
          )
          return
        case 'viewDeckList':
          setDeckBrowserOpen(true)
          return
        default:
          // autoPass, yieldSettings, macroRecord, macroPlay, alphaStrike,
          // autoYieldsAndTriggers, concede, offerDraw: `dockDisabled` já
          // desenha estes desligados — este clique não deveria nem chegar
          // aqui. Sobra só como rede de segurança.
          return
      }
    },
    [handleEndTurnRequest],
  )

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

  // A ordem em que os assentos aparecem: o local primeiro, e os oponentes em
  // ordem de TURNO a partir dele. Não é ordem de identificador — com um humano
  // no assento 2 as duas divergem, e é a de turno que faz a aba vizinha à sua
  // ser a de quem joga em seguida.
  const ordemDeAssentos = useMemo(
    () => seatOrderFrom(view?.players.map((p) => p.id) ?? [0, 1], LOCAL_SEAT),
    [view],
  )

  const [layout, setLayout] = useState<DockLayout>(() =>
    seatLayout(DEFAULT_MATCH_LAYOUT, ordemDeAssentos),
  )

  // O layout acompanha os assentos: quando um jogador perde e sai da mesa, a
  // aba dele some. Sem isto sobraria uma aba apontando para um assento que não
  // existe mais, e clicar nela mostraria um campo vazio.
  const layoutParaAssentos = useMemo(
    () => seatLayout(layout, ordemDeAssentos),
    [layout, ordemDeAssentos],
  )

  // NÃO depende de `focused` — é exatamente essa dependência que fazia
  // `match` trocar de identidade a cada hover e re-renderizar dock, campos,
  // mão e os nove painéis. Quem precisa da carta em foco (`CardDetailPanel`,
  // `CardPicturePanel`) lê `useFocusStore` diretamente; ver `focusStore.ts`.
  const match: MatchState | null = useMemo(() => {
    if (view === null) return null
    return buildMatchState(view, cards, LOCAL_SEAT)
  }, [view, cards])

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
          // A mao NAO recua para alinhar com o campo de batalha, e isso foi
          // decidido olhando o resultado, nao no papel.
          //
          // As duas celulas tem a mesma largura (`0.2..0.8` no `match.xml`), mas
          // o campo gasta `FIELD.SIDE_W + FIELD.PHASE_W` da dele com avatar e
          // trilha de fases antes de desenhar carta, entao a mao comeca 15% mais
          // a esquerda. Recuar a mao alinha as duas — e foi testado: ela perde
          // 15% de largura, sete cartas de 137px param de caber numa fileira, e
          // o empacotador passa a preferir cartas grandes em DUAS fileiras
          // sobrepostas. A ocupacao cai de 99% para 55%.
          //
          // Entre mao desalinhada e mao embrulhada, o dono do projeto escolheu
          // desalinhada em 27/08/2026. Nao refaca sem medir de novo.
          <AutoSize>
            {({ width, height }) => (
              <Hand
                cards={assento.hand}
                width={width}
                height={height}
                onFocus={onFocus}
                choiceLinks={choiceLinks}
                pickerCardId={pickerCardId}
                onCardChoice={handleCardChoice}
              />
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
                choiceLinks={choiceLinks}
                pickerCardId={pickerCardId}
                onCardChoice={handleCardChoice}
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
            choice={choice}
            passOption={passOption}
            onAnswer={handleAnswer}
            endTurnArmed={endTurnArmed}
            skipMode={skipMode}
            onRequestEndTurn={handleEndTurnRequest}
          />
        )
      case 'BUTTON_DOCK':
        return (
          <DockPanel
            {...painel}
            toggled={dockToggled}
            disabled={dockDisabled}
            disabledReason={dockDisabledReason}
            targetingArcs={targetingArcs}
            onAction={handleDockAction}
          />
        )
      case 'REPORT_STACK': return <StackPanel {...painel} />
      case 'REPORT_COMBAT': return <CombatPanel {...painel} />
      case 'REPORT_LOG': return <LogPanel {...painel} />
      case 'REPORT_DEPENDENCIES': return <DependenciesPanel {...painel} />
      // A leitura de partida vivia num trilho flutuante na borda da tela.
      // Ela E um relatorio, entao mora com os relatorios — e assim o dock
      // passa a poder move-la, empilha-la e redimensiona-la como qualquer
      // outro painel, o que um trilho flutuante nunca permitiu.
      case 'REPORT_STATS': return <StatsPanel />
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
            `data-card-id` e `data-player-id`, que campo e mão emitem.
            `targetingArcs` (botão do dock) controla quando elas aparecem:
            sempre em "on", só com algo em foco em "mouseover" — o foco cru do
            `useFocusStore` (`TargetArrowsGate`), não o que `CardDetailPanel`/
            `CardPicturePanel` mostram (que cai num padrão via `defaultFocus`
            quando nada está sob o cursor — "mouseover" precisa saber quando
            NADA está sob o cursor, o padrão mentiria isso). `TargetArrowsGate`
            assina o store sozinho para que este hover não re-renderize
            `ForgeMatch` inteiro outra vez — ver o comentário no componente. */}
        <TargetArrowsGate view={match.view} mode={targetingArcs} />
      </div>

      <CardBrowser open={deckBrowserOpen} onClose={() => setDeckBrowserOpen(false)} />
    </div>
  )
}
