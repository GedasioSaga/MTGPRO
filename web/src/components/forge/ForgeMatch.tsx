/**
 * A tela de partida inteira: só o dock, ocupando 100% da área.
 *
 * É o único lugar que conhece todas as peças. O dock não sabe o que é um campo
 * de batalha, o campo não sabe que existe um painel de pilha, e nenhum deles
 * sabe de onde vem o estado — quem costura é este arquivo, e por isso é aqui
 * que se olha quando alguma coisa aparece no lugar errado.
 *
 * Até 27/08/2026 havia uma barra de menu (`MenuBar.tsx`, apagada) em cima do
 * dock, com abas para Início/Editor/Perfil/Ajustes sempre desabilitadas
 * durante a partida — 28px que não faziam nada, e o Forge desktop não tem
 * barra de app na tela de duelo. Palavras do dono do projeto: "essa parte de
 * cima não precisa existir, caso eu queira desistir do duelo bota aqui",
 * apontando para o dock. A saída da partida virou o botão "Concede" do dock
 * (ver `handleConcedeRequest` abaixo). Sem barra, as frações do `match.xml`
 * valem para a área inteira — não sobra nada para descontar antes de
 * converter fração em pixel. O `[data-dock-root]` marca essa área para que o
 * portão de validade meça contra ela e não contra o viewport.
 */

import { useCallback, useEffect, useMemo, useRef, useState } from 'react'
import type { ReactElement, ReactNode } from 'react'
import type { CardView, ChoiceFrame, ChoiceOption, GameView, ObjectId, PlayerId, Step } from '../../types/protocol'
import { defenderObject, defenderPlayer, isPlaneswalker } from '../../types/protocol'
import { findPassOption, useMatchStore } from '../../state/matchStore'
import type { CombatDraft } from '../board/TargetArrows'
import { TargetArrows } from '../board/TargetArrows'
import { CardBrowser } from '../hud/CardBrowser'
import { StatsPanel } from '../hud/StatsPanel'
import { AutoSize } from './AutoSize'
import { Dock } from './dock/Dock'
import { Field } from './field/Field'
import { Hand } from './hand/Hand'
import { PlayArea } from './play/PlayArea'
import { ZoneModal } from './field/ZoneModal'
import type { FieldZoneKey } from './field/PlayerDetailsPanel'
import { useFocusStore } from './focusStore'
import { abrir, alvosCandidatos, escolher, opcoesComoFonte } from './input/modoAlvo'
import type { Efeito, ModoAlvo } from './input/modoAlvo'
import {
  abrirAtaque,
  abrirBloqueio,
  acaoDeCliqueAtaque,
  acaoDeCliqueBloqueio,
  atacantesRelevantes,
  clicarAtaque,
  clicarBloqueio,
  defensoresLegais,
  paresAtaque,
  paresBloqueio,
} from './input/modoCombate'
import type { AtacanteEmCombate, JogadorNaPartida, ModoAtaque, ModoBloqueio, PermanenteControlado } from './input/modoCombate'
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
import type { DockButtonId, EmCombate, TargetingArcsState } from './panels'
import { DEFAULT_MATCH_LAYOUT, docTitle, seatLayout, seatOfDoc } from './layout'
import type { DockLayout, DocId } from './layout'
import { buildMatchState, resolve, seatOrderFrom, UnseenTracker } from './matchState'
import { PLAY_AREA, SKIN } from './skin'
import type { MatchState } from './types'
import './forge.css'

/**
 * Botões do dock sem despachante de ação no protocolo hoje. `human.rs` não
 * expõe macro, auto-yield, alpha strike nem offer draw — desenhar o botão
 * como se funcionasse seria a UI mentindo. `VDock.java:663` usa alfa 0.38
 * para "existe, mas está desligado"; `DockPanel` já aplica isso sozinho
 * quando `disabled[id]` é `true`.
 *
 * `concede` NÃO está aqui: abandonar o duelo não depende do protocolo do
 * motor — é só sair da tela de partida, e isso o cliente já sabe fazer
 * (`onVoltarAoMenu`). Ver `handleConcedeRequest` abaixo.
 */
const DOCK_DISABLED_STATIC: Partial<Record<DockButtonId, boolean>> = {
  autoPass: true,
  yieldSettings: true,
  macroRecord: true,
  macroPlay: true,
  alphaStrike: true,
  autoYieldsAndTriggers: true,
  offerDraw: true,
}

const NO_PROTOCOL_REASON: Partial<Record<DockButtonId, string>> = {
  autoPass: 'Sem suporte no protocolo hoje',
  yieldSettings: 'Sem suporte no protocolo hoje',
  macroRecord: 'Sem suporte no protocolo hoje',
  macroPlay: 'Sem suporte no protocolo hoje',
  alphaStrike: 'Sem suporte no protocolo hoje',
  autoYieldsAndTriggers: 'Sem suporte no protocolo hoje',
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
  combatDraft,
}: {
  view: GameView
  mode: TargetingArcsState
  /** Ataque/bloqueio em construção (defeito 9) — força a exibição mesmo com
   *  `targetingArcs` em "off": a seta é o próprio mecanismo de montar o
   *  combate, não um adorno opcional que a preferência geral deveria esconder. */
  combatDraft?: CombatDraft
}): ReactElement | null {
  const focused = useFocusStore((s) => s.focused)
  const mostrar = mode === 'on' || (mode === 'mouseover' && focused !== null) || combatDraft !== undefined
  if (mostrar) {
    return <TargetArrows view={view} combatDraft={combatDraft} />
  }
  return null
}

export function ForgeMatch({ onVoltarAoMenu }: ForgeMatchProps): ReactElement | null {
  const view = useMatchStore((s) => s.view)
  const cards = useMatchStore((s) => s.cards)
  const choice = useMatchStore((s) => s.choice)
  const answerChoice = useMatchStore((s) => s.answerChoice)
  const rejected = useMatchStore((s) => s.rejected)
  const declareAttack = useMatchStore((s) => s.declareAttack)
  const declareBlock = useMatchStore((s) => s.declareBlock)
  const armStop = useMatchStore((s) => s.armStop)

  // Identidade estável (ver `focusStore.ts`) — passar isto como `onFocus`
  // para baixo não muda de referência entre renders, e ler `setFocus` (sem
  // ler `focused`) não inscreve este componente para re-renderizar a cada
  // hover.
  const onFocus = useFocusStore((s) => s.setFocus)

  // A opção que passa a prioridade — mesma conta que o botão "End Turn" do
  // dock usa (handleDockAction abaixo). Uma só fonte de verdade.
  const passOption = useMemo(() => findPassOption(choice), [choice])
  const linksDaPergunta = useMemo(() => linkChoiceToObjects(choice), [choice])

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

  // Confirmação de abandonar o duelo — mesma ideia do End Turn acima (arma no
  // primeiro clique, confirma no segundo), estado próprio porque é uma
  // decisão independente. Também não sobrevive a uma pergunta nova: se o
  // jogador respondeu outra coisa em vez de confirmar, ele mudou de ideia.
  const [concedeArmed, setConcedeArmed] = useState(false)
  useEffect(() => setConcedeArmed(false), [choice])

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
      setConcedeArmed(false)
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

  // Primeiro clique arma o aviso; segundo clique confirma e sai da partida.
  // Diferente do End Turn, não há um terceiro estado contínuo para desligar —
  // abandonar não é um modo, é uma decisão de mão única.
  const handleConcedeRequest = useCallback(() => {
    if (!concedeArmed) {
      setConcedeArmed(true)
      return
    }
    onVoltarAoMenu()
  }, [concedeArmed, onVoltarAoMenu])

  // O modo de escolher alvo (defeito 7). `null` = ninguém escolhendo nada.
  //
  // Vive aqui, e não em `Hand`/`PlayArea`, porque a fonte é clicada num lugar
  // (a mão) e o alvo em outro (o campo, ou o avatar de um jogador). Um modo
  // por componente não conseguiria atravessar essa distância.
  const [modoAlvo, setModoAlvo] = useState<ModoAlvo | null>(null)
  // Pergunta nova (ou respondida): um modo pendente não pode sobreviver, senão
  // o próximo clique responderia a pergunta errada.
  useEffect(() => setModoAlvo(null), [choice])

  // O modo de combate (defeito 9): ataque OU bloqueio, nunca os dois — os
  // dois só existem durante `DeclareAttackers`/`DeclareBlockers`, que são
  // passos mutuamente exclusivos no motor. Precisa vir ANTES de
  // `handleCardChoice`/`handlePlayerChoice` abaixo (que leem `modoCombate`
  // no próprio corpo E na lista de dependências do `useCallback` — a lista é
  // avaliada na hora, então declarar isto depois seria acessar a variável
  // antes da inicialização a cada render).
  const [modoCombate, setModoCombate] = useState<
    { tipo: 'ataque'; modo: ModoAtaque } | { tipo: 'bloqueio'; modo: ModoBloqueio } | null
  >(null)

  // Abre SOZINHO, ao contrário do modo de alvo (que só abre com um clique).
  // O Forge faz o mesmo: `InputAttack.showMessage` já chama
  // `setCurrentDefender(defenders.getFirst())` antes de qualquer clique — o
  // jogador não "entra" no modo de combate, ele já começa nele.
  //
  // A chave para saber QUANDO abrir é `view.step`, não o texto da pergunta: o
  // motor sinaliza "elegível para isto" via `CardView.isLegalTarget`, que só
  // vem preenchido para `Request::DeclareAttackers`/`DeclareBlockers`
  // (`viewgen.rs::pending_highlights` — ver o comentário grande no topo de
  // `input/modoCombate.ts`). `[choice]` como dependência (não `[choice, view]`)
  // é deliberado: `view` já está atualizado no instante em que `choice` muda
  // (o `stepChange` chega num `events` ANTES do `choice` ser revelado — ver
  // `matchStore.ts::revelarEscolha`), e incluir `view` recriaria o modo do
  // zero a cada evento (tapar um terreno, por exemplo) enquanto o jogador
  // ainda está montando o ataque, apagando os cliques já dados.
  useEffect(() => {
    if (choice === null || view === null) {
      setModoCombate(null)
      return
    }
    if (view.step === 'DeclareAttackers') {
      const jogadores: JogadorNaPartida[] = view.players.map((p) => ({ id: p.id, hasLost: p.hasLost }))
      const planeswalkers: PermanenteControlado[] = view.cards
        .filter((c) => c.zone === 'Battlefield' && isPlaneswalker(c))
        .map((c) => ({ id: c.id, controller: c.controller }))
      const defensores = defensoresLegais(LOCAL_SEAT, jogadores, planeswalkers)
      const criaturasElegiveis = view.cards.filter((c) => c.isLegalTarget).map((c) => c.id)
      setModoCombate({ tipo: 'ataque', modo: abrirAtaque(LOCAL_SEAT, criaturasElegiveis, defensores) })
      return
    }
    if (view.step === 'DeclareBlockers') {
      const planeswalkers: PermanenteControlado[] = view.cards
        .filter((c) => c.zone === 'Battlefield' && isPlaneswalker(c))
        .map((c) => ({ id: c.id, controller: c.controller }))
      // Não dá para usar `.filter().map()` aqui sem um `as`: depois de um
      // `.filter(c => c.attacking !== null)`, o `.map()` seguinte é outra
      // função e TypeScript não carrega o estreitamento de um callback para o
      // outro. Um `for` só, com o `if` e o uso na MESMA função, estreita
      // `c.attacking` de `Defender | null` para `Defender` sem cast nenhum.
      const atacantesInfo: AtacanteEmCombate[] = []
      for (const c of view.cards) {
        if (c.isLegalTarget && c.attacking !== null) atacantesInfo.push({ id: c.id, atacando: c.attacking })
      }
      const bloqueadoresElegiveis = view.cards
        .filter((c) => c.isLegalTarget && c.attacking === null)
        .map((c) => c.id)
      const relevantes = atacantesRelevantes(LOCAL_SEAT, atacantesInfo, planeswalkers)
      setModoCombate({ tipo: 'bloqueio', modo: abrirBloqueio(LOCAL_SEAT, relevantes, bloqueadoresElegiveis) })
      return
    }
    setModoCombate(null)
  }, [choice])

  /** Manda ao servidor o que foi montado até agora — o "OK" do modo de combate. */
  const handleConfirmarCombate = useCallback(() => {
    if (modoCombate === null) return
    if (modoCombate.tipo === 'ataque') declareAttack(paresAtaque(modoCombate.modo))
    else declareBlock(paresBloqueio(modoCombate.modo))
  }, [modoCombate, declareAttack, declareBlock])

  /** Aplica o que a máquina de alvo mandou fazer. Um lugar só. */
  const aplicarEfeito = useCallback(
    (efeito: Efeito) => {
      if (efeito.tipo === 'responde') {
        setModoAlvo(null)
        handleAnswer(efeito.index)
        return
      }
      setModoAlvo(efeito.tipo === 'segue' ? efeito.modo : null)
    },
    [handleAnswer],
  )

  const handleCardChoice = useCallback(
    (card: CardView, options: ChoiceOption[]) => {
      // Modo de combate (defeito 9): precisa vir ANTES de tudo, pela mesma
      // razão do modo de alvo logo abaixo — clicar numa criatura durante o
      // combate não pode abrir o menuzinho de desempate dela por engano. O
      // `options` recebido aqui é o de `choiceLinks` (um marcador, não a
      // pergunta de verdade — ver o comentário do `choiceLinks` mais abaixo),
      // então a máquina de combate nunca lê `options`, só `card.id`.
      if (modoCombate !== null) {
        if (modoCombate.tipo === 'ataque') {
          setModoCombate({ tipo: 'ataque', modo: clicarAtaque(modoCombate.modo, { tipo: 'carta', id: card.id }) })
        } else {
          setModoCombate({ tipo: 'bloqueio', modo: clicarBloqueio(modoCombate.modo, { tipo: 'carta', id: card.id }) })
        }
        return
      }
      // Já estamos escolhendo alvo: este clique é NO ALVO, não numa fonte
      // nova. Precisa vir antes de tudo, senão clicar numa criatura do campo
      // que também é jogável abriria o modo dela e perderia o alvo.
      if (modoAlvo !== null) {
        aplicarEfeito(escolher(modoAlvo, { tipo: 'carta', id: card.id }))
        return
      }
      if (options.length === 1) {
        handleAnswer(options[0].index)
        return
      }
      // Mais de uma opção com esta carta como FONTE: é escolha de alvo, e é o
      // caminho normal de uma mágica com alvo. `opcoesComoFonte` filtra as
      // opções em que ela é alvo de outra coisa — sem isso, clicar numa
      // criatura mirada por uma Bolt abriria o modo da Bolt.
      const comoFonte = opcoesComoFonte(card.id, options)
      if (comoFonte.length > 0) {
        const efeito = abrir(card.id, comoFonte)
        // O modo só serve quando há alvo para acender. Sem alvo (dois caminhos
        // de conjurar a mesma carta, por exemplo) quem resolve é o menuzinho
        // de desempate, que continua existindo exatamente para isso.
        if (efeito.tipo === 'segue' && alvosCandidatos(efeito.modo).length > 0) {
          setModoAlvo(efeito.modo)
          return
        }
        if (efeito.tipo === 'responde') {
          handleAnswer(efeito.index)
          return
        }
      }
      // Mesma carta tocando mais de uma opção sem alvo que as distinga: o
      // cliente NUNCA escolhe sozinho — só abre/fecha o menuzinho.
      setPickerCardId((current) => (current === card.id ? null : card.id))
    },
    [handleAnswer, modoAlvo, aplicarEfeito, modoCombate],
  )

  /** Clique no avatar de um jogador — só faz sentido escolhendo alvo OU,
   *  durante o ataque, escolhendo o defensor (bloqueio nunca mira jogador). */
  const handlePlayerChoice = useCallback(
    (seat: PlayerId) => {
      if (modoCombate !== null && modoCombate.tipo === 'ataque') {
        setModoCombate({ tipo: 'ataque', modo: clicarAtaque(modoCombate.modo, { tipo: 'jogador', id: seat }) })
        return
      }
      if (modoAlvo === null) return
      aplicarEfeito(escolher(modoAlvo, { tipo: 'jogador', id: seat }))
    },
    [modoAlvo, aplicarEfeito, modoCombate],
  )

  // Esc cancela o modo. É o que o Forge faz (`InputSelectTargets.java:152-156`)
  // e o que qualquer um espera: entrar num modo sem saída visível é pior que
  // não ter o modo.
  useEffect(() => {
    if (modoAlvo === null) return
    const aoTeclar = (e: KeyboardEvent) => {
      if (e.key === 'Escape') setModoAlvo(null)
    }
    window.addEventListener('keydown', aoTeclar)
    return () => window.removeEventListener('keydown', aoTeclar)
  }, [modoAlvo])

  /**
   * O que a mesa acende AGORA.
   *
   * Fora do modo de alvo é o mapa da pergunta: tudo que dá para jogar.
   * Dentro do modo é só o que dá para MIRAR — o resto apaga, e a mesa passa a
   * responder à pergunta "onde isto vai?" em vez de "o que eu jogo?".
   *
   * Derivar o mesmo mapa que `Hand`/`PlayArea` já consomem, em vez de dar a
   * eles uma prop nova de realce, é o que fez esta mudança não tocar nenhum
   * dos três componentes de carta: o realce que já existe é reaproveitado e o
   * clique já cai em `handleCardChoice`, que redireciona para a máquina.
   */
  const choiceLinks = useMemo(() => {
    // Combate (defeito 9): mesmo truque do modo de alvo abaixo — o conteúdo
    // do `ChoiceOption` não é lido (o clique vai para `clicarAtaque`/
    // `clicarBloqueio`, nunca para uma opção de verdade), só o `length > 0`
    // importa para `CardPanel`/`CardFace` tratarem a carta como jogável. O
    // `label` vira o `title` de hover (`CardPanel.tsx::pickTitle`), por isso
    // vale a pena ser específico por carta em vez de um texto fixo.
    if (modoCombate !== null) {
      const acesos = new Map<ObjectId, ChoiceOption[]>()
      const candidatos: ObjectId[] =
        modoCombate.tipo === 'ataque'
          ? [...modoCombate.modo.criaturasElegiveis, ...modoCombate.modo.defensores.map(defenderObject).filter((id): id is ObjectId => id !== null)]
          : [...modoCombate.modo.atacantes, ...modoCombate.modo.bloqueadoresElegiveis]
      for (const id of candidatos) {
        const acao =
          modoCombate.tipo === 'ataque'
            ? acaoDeCliqueAtaque(modoCombate.modo, { tipo: 'carta', id })
            : acaoDeCliqueBloqueio(modoCombate.modo, { tipo: 'carta', id })
        if (acao.tipo === 'nenhuma') continue
        const rotulo =
          acao.tipo === 'escolheDefensor'
            ? 'Escolher como defensor'
            : acao.tipo === 'desfaz'
              ? 'Desfazer'
              : modoCombate.tipo === 'ataque'
                ? 'Atacar'
                : 'Bloquear'
        acesos.set(id, [{ index: -1, label: rotulo, objects: [] }])
      }
      return acesos
    }
    if (modoAlvo === null) return linksDaPergunta
    const acesos = new Map<ObjectId, ChoiceOption[]>()
    for (const alvo of alvosCandidatos(modoAlvo)) {
      if (alvo.tipo !== 'carta') continue
      // O valor não é lido durante o modo (o clique vai para a máquina, não
      // para a opção), mas precisa ser não-vazio: é `length > 0` que faz a
      // carta acender e virar clicável.
      acesos.set(alvo.id, [...modoAlvo.opcoes])
    }
    return acesos
  }, [modoCombate, modoAlvo, linksDaPergunta])

  // Janela de diagnostico, so em desenvolvimento.
  //
  // Medir esta tela de fora e caro: os scripts do olho leem classe de CSS e
  // texto do DOM para adivinhar o que o cliente recebeu, e adivinham errado —
  // um clique que "nao funcionou" pode ser opcao ausente, modo de alvo aberto
  // engolindo o clique, ou pergunta que ainda nao chegou, e os tres tem o
  // mesmo sintoma no DOM. Expor o estado real corta o palpite.
  //
  // `import.meta.env.DEV` some no build de producao, entao isto nao vaza para
  // quem joga.
  useEffect(() => {
    if (!import.meta.env.DEV) return
    ;(window as unknown as Record<string, unknown>).__mtgpro = {
      choice,
      modoAlvo,
      modoCombate,
      rejected,
      opcoes: choice?.options ?? [],
      view,
    }
  }, [choice, modoAlvo, modoCombate, rejected, view])

  /**
   * O nome da carta cujo alvo esta sendo escolhido — o texto que o prompt
   * mostra. Sai do `match`, e nao do `modoAlvo`, porque o modo guarda so o
   * `ObjectId`: quem sabe traduzir id em nome (com as camadas aplicadas) e a
   * lista de cartas da partida.
   */
  const nomeDaFonteEmAlvo = useMemo(() => {
    if (modoAlvo === null || view === null) return null
    return view.cards.find((c) => c.id === modoAlvo.fonte)?.name ?? 'esta carta'
  }, [modoAlvo, view])

  /** Assentos acesos como alvo — o `choiceLinks` do avatar. */
  const assentosAcesos = useMemo(() => {
    // Ataque: o avatar acende como candidato a DEFENSOR (bloqueio nunca mira
    // jogador — `acaoDeCliqueBloqueio` já devolve `nenhuma` para `tipo:
    // 'jogador'`, então nem entra aqui).
    if (modoCombate !== null && modoCombate.tipo === 'ataque') {
      const jogadores: PlayerId[] = []
      for (const defensor of modoCombate.modo.defensores) {
        const id = defenderPlayer(defensor)
        if (id !== null) jogadores.push(id)
      }
      return new Set(jogadores)
    }
    if (modoAlvo === null) return new Set<PlayerId>()
    return new Set(
      alvosCandidatos(modoAlvo)
        .filter((a) => a.tipo === 'jogador')
        .map((a) => a.id),
    )
  }, [modoCombate, modoAlvo])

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
    const comEndTurn = skipMode
      ? { ...base, endTurn: 'Pulando até o turno do oponente — clique para parar' }
      : endTurnArmed
        ? { ...base, endTurn: 'Clique de novo para confirmar' }
        : base
    return concedeArmed ? { ...comEndTurn, concede: 'Clique de novo para abandonar a partida' } : comEndTurn
  }, [passOption, skipMode, endTurnArmed, concedeArmed])
  // Realce ligado/desligado (mesma cor de aba ativa do skin) para o botão
  // mostrar que a confirmação está armada ou que o modo está rodando —
  // requisito 4 da tarefa, sem precisar de estado novo em `DockPanel`.
  const dockToggled = useMemo<Partial<Record<DockButtonId, boolean>>>(
    () => ({ endTurn: endTurnArmed || skipMode, concede: concedeArmed }),
    [endTurnArmed, skipMode, concedeArmed],
  )

  const handleDockAction = useCallback(
    (id: DockButtonId) => {
      switch (id) {
        case 'endTurn':
          handleEndTurnRequest()
          return
        case 'concede':
          handleConcedeRequest()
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
          // autoYieldsAndTriggers, offerDraw: `dockDisabled` já desenha
          // estes desligados — este clique não deveria nem chegar aqui.
          // Sobra só como rede de segurança.
          return
      }
    },
    [handleEndTurnRequest, handleConcedeRequest],
  )

  /**
   * Passos com parada armada (defeito 11).
   *
   * UM conjunto só, mostrado em TODAS as trilhas da mesa — não um por
   * assento. Isto reverte uma decisão anterior deste arquivo (o comentário
   * antigo dizia que "duas trilhas não podem compartilhar um conjunto só"),
   * e a razão da reversão é o que o motor de fato construiu: `HumanAgent.
   * paradas_armadas` (`human.rs`) é um `HashSet<Step>` só, por CONEXÃO — não
   * por assento visto na tela. Parar em "Upkeep" para quando o passo é
   * Upkeep, seja de quem for a vez; não existe "Upkeep só quando é a MINHA
   * vez" no protocolo hoje (isso exigiria uma segunda dimensão — de quem é o
   * turno — que `ArmStopFrame` não carrega). Modelar como um conjunto por
   * assento-exibido seria a tela prometendo uma distinção que o servidor não
   * faz, e a trilha do oponente mostraria um estado que nunca é o real.
   */
  const [armedSteps, setArmedSteps] = useState<ReadonlySet<Step>>(() => new Set())
  const toggleStop = useCallback(
    (step: Step) => {
      const ligar = !armedSteps.has(step)
      setArmedSteps((atual) => {
        const proximo = new Set(atual)
        if (ligar) proximo.add(step)
        else proximo.delete(step)
        return proximo
      })
      // `seat` é sempre `LOCAL_SEAT`: é o único assento humano da mesa, e é
      // o único que o servidor aceita (`routes.rs::parada_pertence_ao_assento`
      // recusa qualquer outro com `ServerFrame::Error`, que ENCERRA a conexão
      // — ver o comentário de `MatchStore.armStop`).
      armStop(LOCAL_SEAT, step, ligar)
    },
    [armedSteps, armStop],
  )

  // Quantas permanentes de cada oponente ainda não foram olhadas. Vive num ref
  // porque é memória entre renders, não estado que provoca render: mudar o
  // contador não pode, sozinho, redesenhar a mesa.
  const unseen = useRef(new UnseenTracker())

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

  /** A zona aberta no modal (defeito 10), ou `null` fechado. */
  const [zonaAberta, setZonaAberta] = useState<{
    titulo: string
    cartas: readonly CardView[]
    aviso?: string
  } | null>(null)

  /**
   * Decide o que uma zona MOSTRA, e para QUEM (pedido explícito da tarefa).
   *
   * - **biblioteca**: oculta para TODO MUNDO, inclusive o dono (CR 401.1 — a
   *   ordem é segredo até do próprio jogador). Nem é questão de esconder o
   *   conteúdo: o motor não manda os ids (`GameView` não tem campo
   *   `libraries`), só a contagem — não há o que desenhar mesmo se quisesse.
   * - **mão alheia**: oculta — só o dono vê o que carrega. O motor já redige
   *   `CardView.name`/`oracleText` para `null` quando a mão não é do
   *   observador, então abrir mostraria só cartas de verso para baixo; a
   *   decisão é nem oferecer isso como se fosse informação nova.
   * - **cemitério, exílio, comando**: públicos — qualquer jogador vê a
   *   qualquer hora, de qualquer assento (CR 400.2, 406.2, 903.6).
   * - **flashback, extra, sideboard**: o motor não modela essas zonas hoje
   *   (`PlayerDetailsPanel.tsx:177-184`, contagem sempre 0) — abrir avisa
   *   isso em vez de um clique morto e silencioso, que é exatamente o
   *   defeito 10 de novo, só que num terceiro lugar.
   */
  const abrirZona = useCallback(
    (seat: PlayerId, zone: FieldZoneKey): void => {
      if (match === null || view === null) return
      const assento = match.seats.find((s) => s.id === seat)
      if (assento === undefined) return

      if (zone === 'library') {
        setZonaAberta({
          titulo: `Biblioteca de ${assento.name}`,
          cartas: [],
          aviso: 'Oculta por regra — ninguém vê a própria biblioteca (CR 401.1), nem o motor manda o conteúdo dela.',
        })
        return
      }
      if (zone === 'hand') {
        if (seat === LOCAL_SEAT) {
          setZonaAberta({ titulo: 'Sua mão', cartas: assento.hand })
          return
        }
        setZonaAberta({
          titulo: `Mão de ${assento.name}`,
          cartas: [],
          aviso: 'Mão oculta — só o dono vê o que carrega.',
        })
        return
      }
      if (zone === 'graveyard') {
        setZonaAberta({ titulo: `Cemitério de ${assento.name}`, cartas: resolve(view.graveyards[seat], match.byId) })
        return
      }
      if (zone === 'exile') {
        setZonaAberta({ titulo: `Exílio de ${assento.name}`, cartas: resolve(view.exiles[seat], match.byId) })
        return
      }
      if (zone === 'command') {
        setZonaAberta({
          titulo: `Zona de comando de ${assento.name}`,
          cartas: resolve(view.command[seat], match.byId),
        })
        return
      }
      // flashback | extra | sideboard
      setZonaAberta({
        titulo: `${zone === 'flashback' ? 'Flashback' : zone === 'extra' ? 'Extra' : 'Sideboard'} de ${assento.name}`,
        cartas: [],
        aviso: 'Esta zona ainda não existe no motor — o contador é sempre 0 porque não há o que contar.',
      })
    },
    [match, view],
  )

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

  // O que o `PromptPanel` mostra do modo de combate — `null` fora dele.
  const emCombate: EmCombate | null =
    modoCombate === null ? null : { tipo: modoCombate.tipo, contagem: modoCombate.modo.plano.length }

  // A recusa vale só ENQUANTO a pergunta é a mesma — `seq` diferente é uma
  // pergunta nova, e a recusa da anterior deixou de significar algo (ver o
  // comentário de `MatchStore.rejected`).
  const rejeitadoAtual = rejected !== null && choice !== null && rejected.seq === choice.seq ? rejected.message : null

  // Setas do combate em construção (defeito 9), na forma que `TargetArrows`
  // espera — `undefined` fora do modo, para `TargetArrowsGate` não forçar a
  // exibição por conta de um combate que não existe.
  const combatDraft: CombatDraft | undefined =
    modoCombate === null
      ? undefined
      : modoCombate.tipo === 'ataque'
        ? { attackers: modoCombate.modo.plano, blockers: [] }
        : { attackers: [], blockers: modoCombate.modo.plano }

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
          armedStops={armedSteps}
          onToggleStop={toggleStop}
          onOpenZone={(zone) => abrirZona(seat, zone)}
          alvoAceso={assentosAcesos.has(seat)}
          onEscolherJogador={() => handlePlayerChoice(seat)}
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
                onFocus={onFocus}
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
            alvoDe={nomeDaFonteEmAlvo}
            onCancelarAlvo={() => setModoAlvo(null)}
            onRequestEndTurn={handleEndTurnRequest}
            emCombate={emCombate}
            onConfirmarCombate={handleConfirmarCombate}
            rejeitado={rejeitadoAtual}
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
            // "Concede" e "Offer Draw" nascem ocultos no Forge
            // (`VDock.java:314-315`); aqui é onde mora o único caminho para
            // abandonar o duelo (ver o comentário no topo do arquivo), então
            // precisam estar visíveis sempre — não atrás de um segundo
            // clique para revelar o botão que revela o botão.
            showHiddenButtons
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
      <div className="forge-match__content" data-dock-root>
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
        <TargetArrowsGate view={match.view} mode={targetingArcs} combatDraft={combatDraft} />
      </div>

      <CardBrowser open={deckBrowserOpen} onClose={() => setDeckBrowserOpen(false)} />

      {zonaAberta !== null ? (
        <ZoneModal
          title={zonaAberta.titulo}
          cards={zonaAberta.cartas}
          aviso={zonaAberta.aviso}
          onClose={() => setZonaAberta(null)}
        />
      ) : null}
    </div>
  )
}
