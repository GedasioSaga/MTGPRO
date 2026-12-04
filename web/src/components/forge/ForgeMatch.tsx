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
import type { CardView, ChoiceFrame, ChoiceOption, Defender, GameView, ObjectId, PlayerId, Step } from '../../types/protocol'
import { STEP_LABEL, STEP_SEQUENCE, defenderObject, defenderPlayer, isPlaneswalker } from '../../types/protocol'
import {
  atacantesElegiveis,
  findOfferDrawOption,
  findPassOption,
  opcaoPeloIndice,
  participantesDoBloqueio,
  passeAutomatico,
  useMatchStore,
} from '../../state/matchStore'
import type { CombatDraft } from '../board/TargetArrows'
import { TargetArrows } from '../board/TargetArrows'
import { CardBrowser } from '../hud/CardBrowser'
import { StatsPanel } from '../hud/StatsPanel'
import { MENSAGEM_CONEXAO_PERDIDA } from '../../state/partida'
import { AutoSize } from './AutoSize'
import { ConexaoPerdida } from './ConexaoPerdida'
import { assentoLocalDaMesa } from './assentoLocal'
import { concessaoDeixaAMesaSeguindo, oponentesQueSeguem } from './concessao'
import { SaidaDaPartida } from './SaidaDaPartida'
import { MatchBooting } from './MatchBooting'
import { Dock } from './dock/Dock'
import type { DockHandle, MarcaDeAba } from './dock/Dock'
import { Field } from './field/Field'
import { Hand } from './hand/Hand'
import { MenuDeInformacaoDaMesa } from './play/MenuDeInformacao'
import { PlayArea } from './play/PlayArea'
import { nomeNaMesa } from '../card/donoDaCarta'
import { ZoneModal } from './field/ZoneModal'
import type { FieldZoneKey } from './field/PlayerDetailsPanel'
import { useFocusStore, zerarFoco } from './focusStore'
import { conteudoDaZona, zonasComAcao } from './field/conteudoDaZona'
import {
  gruposDaPergunta,
  marcasDaPergunta,
  opcoesDoRodape,
  perguntaTiraDaMao,
  rotuloDaAcaoNaMao,
} from './input/escolhaMultipla'
import { useEscDaMesa } from './input/useEscDaMesa'
import { cliqueNaCarta } from './input/acoesDaCarta'
import { motivosIndisponiveis } from './panels/perguntasRicas'
import {
  alvosCandidatos,
  botoesDaPerguntaDeAlvo,
  cartasAcesas,
  escolher,
  modoAlvoDaPergunta,
} from './input/modoAlvo'
import type { Efeito, ModoAlvo } from './input/modoAlvo'
import {
  abrirAtaque,
  abrirBloqueio,
  acaoDeCliqueAtaque,
  acaoDeCliqueBloqueio,
  atacantesRelevantes,
  clicarAtaque,
  clicarAtaqueEmPilha,
  clicarBloqueio,
  defensoresEscolhidos,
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
import type { ConfirmarNaMao, DockButtonId, EmCombate, TargetingArcsState } from './panels'
import { DivisaoDeDanoPanel } from './panels/DivisaoDeDanoPanel'
import { docTitle, fieldDoc, seatOfDoc } from './layout'
import type { DocId } from './layout'
import { armazemDoNavegador, chaveDaMesa, layoutInicialDaMesa, layoutPadraoDaMesa } from './layoutSalvo'
import { buildMatchState, seatOrderFrom, UnseenTracker } from './matchState'
import { PLAY_AREA } from './skin'
import type { MatchState } from './types'
import { Botao } from '../../design/moderno'
import './forge.css'

/**
 * `offerDraw` despacha EXATAMENTE como o End Turn: `Action::OfferDraw`
 * (`crates/mtg-core/src/action.rs`) é uma opção normal dentro de
 * `choice.options` durante `Priority` — só para o assento humano e só com
 * mais de um jogador vivo (`engine::cast::enumerate_priority`, defeito 8) —,
 * e a negociação inteira roda sozinha, dentro da mesma chamada síncrona: o
 * motor pergunta a cada bot via `Agent::accepts_draw`
 * (`Game::resolver_oferta_de_empate`, `engine/mod.rs`) antes de responder.
 * Não precisou de mensagem de protocolo nova nem de mexer em `sim.rs` — achar
 * a opção pelo rótulo e responder o índice dela, igual a `findPassOption`.
 * Ver `findOfferDrawOption` (`state/matchStore.ts`) e
 * `handleOfferDrawRequest` abaixo.
 *
 * Os outros seis que este comentário listava antes (`autoPass`,
 * `yieldSettings`, `macroRecord`, `macroPlay`, `alphaStrike`,
 * `autoYieldsAndTriggers`) SAÍRAM daqui — todos rodam inteiramente no
 * cliente (resposta automática a `ChoiceFrame`, montagem do plano de ataque,
 * `ArmStop` que já existe no protocolo) e não precisam de mensagem nova
 * nenhuma. Ver os efeitos de automação e `handleDockAction` abaixo.
 *
 * `concede` TAMBÉM manda mensagem nova: `ConcedeFrame` (`ClientMessage::
 * Concede`, `protocol.rs`), o mesmo padrão de `ArmStop` — pedido que não
 * responde a nenhum `seq` de `ChoiceFrame` em aberto, encaminhado direto ao
 * `HumanAgent` do servidor (`Resposta::Conceder`, `human.rs`) para resolver
 * `Action::Concede` assim que o motor perguntar algo a este assento de novo.
 * Até este defeito ser corrigido, abandonar só fechava o socket e voltava ao
 * menu (`onVoltarAoMenu`) sem nunca despachar `Action::Concede` — do lado do
 * motor, desistir e a conexão cair eram o mesmo evento. Ver
 * `handleConcedeRequest` abaixo.
 */
const DOCK_DISABLED_STATIC: Partial<Record<DockButtonId, boolean>> = {}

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
  const todas = mode === 'on' || (mode === 'mouseover' && focused !== null)
  if (todas) {
    return <TargetArrows view={view} combatDraft={combatDraft} />
  }
  // Combate em andamento mostra as setas dele mesmo com a preferência
  // desligada, pela mesma razão do rascunho: sem seta, nada na mesa diz quem
  // ataca quem nem quem bloqueia quem (relato jogando, 11/10/2026).
  const haCombate =
    combatDraft !== undefined || view.cards.some((c) => c.attacking !== null || c.blocking.length > 0)
  if (haCombate) {
    return <TargetArrows view={view} combatDraft={combatDraft} somenteCombate />
  }
  return null
}

/**
 * Item 2 (Yield Settings): a tela que lista os 12 passos e liga/desliga cada
 * um em `armedSteps` — o mesmo `ArmStop` que a trilha de fases (`Field`) já
 * manda por clique num chip. Não existe arquivo próprio para isto: a lista de
 * "ARQUIVOS SEUS" desta tarefa não inclui um componente de modal novo, então
 * mora aqui, do mesmo jeito que `TargetArrowsGate` acima já mora local a este
 * arquivo em vez de em `focusStore.ts`.
 *
 * O visual mora em `forge.css` (`.forge-yield*`), na pele moderna; o botão
 * de fechar é o `Botao` da base.
 */
function YieldSettingsModal({
  armedSteps,
  onToggle,
  onClose,
}: {
  armedSteps: ReadonlySet<Step>
  onToggle: (step: Step) => void
  onClose: () => void
}): ReactElement {
  // Modal fecha no Esc. `aria-modal` também é o que faz o teclado do prompt
  // (`panels/tecladoDoPrompt.ts`) deixar o Esc e o Enter para cá.
  useEffect(() => {
    function aoTeclar(event: KeyboardEvent): void {
      if (event.key === 'Escape') onClose()
    }
    window.addEventListener('keydown', aoTeclar)
    return () => window.removeEventListener('keydown', aoTeclar)
  }, [onClose])

  return (
    <div role="presentation" className="forge-yield" onClick={onClose}>
      <div
        role="dialog"
        aria-modal="true"
        aria-label="Yield Settings"
        className="forge-yield__painel"
        onClick={(e) => e.stopPropagation()}
      >
        <h3 className="forge-yield__titulo">Yield Settings</h3>
        <p className="forge-yield__apoio">Pare nestes passos mesmo quando não houver nada para decidir.</p>
        <ul className="forge-yield__lista">
          {STEP_SEQUENCE.map((step) => (
            <li key={step}>
              <label className="forge-yield__item">
                <input type="checkbox" checked={armedSteps.has(step)} onChange={() => onToggle(step)} />
                {STEP_LABEL[step]}
              </label>
            </li>
          ))}
        </ul>
        <Botao variante="primario" tamanho="compacto" onClick={onClose}>
          Fechar
        </Botao>
      </div>
    </div>
  )
}

/**
 * `ServerFrame::Notice` na tela — hoje só o aviso de mana perdida em
 * silêncio (defeito "virei 3 land e do nada acabou o meu turno",
 * `human.rs::avisar_mana_perdida_em_silencio`). Some sozinho (o `useEffect`
 * de `notice` em `ForgeMatch`) ou no clique — as duas saídas chamam
 * `dismissNotice`, então não há diferença de estado entre elas.
 */
function NoticeBanner({ message, onDismiss }: { message: string; onDismiss: () => void }): ReactElement {
  // A região viva é o invólucro, e o clique é de um `<button>` dentro dele:
  // conteúdo de botão vira só o NOME do botão para o leitor de tela, então um
  // `role="status"` no próprio botão não seria anunciado. Posição fixa à
  // viewport (`.forge-aviso`, `forge.css`): não depende de como o ancestral
  // está posicionado.
  return (
    <div role="status" className="forge-aviso">
      <button type="button" className="forge-aviso__botao" onClick={onDismiss} title="Clique para dispensar">
        {message}
      </button>
    </div>
  )
}

/** Quanto o "Nada a fazer, passando" fica na tela, contando a saída. */
const AVISO_DE_PASSE_MS = 2200
/** A saída (só opacidade, `.forge-aviso--saindo`): cabe a transição de 150 ms do `.forge-aviso`. */
const SAIDA_DO_AVISO_MS = 200

/**
 * "Nada a fazer, passando" (decisão do usuário em 12/10/2026): o motor passou a
 * prioridade sozinho porque você não tinha jogada, e o passo andou sem
 * pergunta (`state/avisoDePasse.ts`). Sem isto o turno pulava em silêncio e
 * parecia defeito. Não é botão e não recebe clique (`pointer-events: none` no
 * CSS): é recado de passagem, e não pode ficar no caminho de uma jogada.
 */
function AvisoDePasse({ saindo }: { saindo: boolean }): ReactElement {
  return (
    <div role="status" className={`forge-aviso forge-aviso--passe${saindo ? ' forge-aviso--saindo' : ''}`}>
      Nada a fazer, passando
    </div>
  )
}

export function ForgeMatch({ onVoltarAoMenu }: ForgeMatchProps): ReactElement | null {
  const view = useMatchStore((s) => s.view)
  const cards = useMatchStore((s) => s.cards)
  // A tela de embarque (`MatchBooting`) lê estes quatro enquanto não há mesa;
  // com a mesa, só a queda da conexão (`ConexaoPerdida`) os muda — uma vez
  // por partida, então não custam re-render no meio do jogo.
  const connection = useMatchStore((s) => s.connection)
  const offline = useMatchStore((s) => s.offline)
  const error = useMatchStore((s) => s.error)
  // Sem `setup` não há mesa pedida, e o embarque cai no texto genérico.
  const motor = useMatchStore((s) => (s.setup === null ? null : s.setup.engine))
  // O assento que este cliente controla: o que o lobby marcou como seu, não o
  // primeiro. O servidor aceita `armStop`/`concede` só dele e derruba a
  // conexão com qualquer outro. Na demo é o 0 (`assentoLocal.ts`).
  const localSeat = useMatchStore((s) => assentoLocalDaMesa(s.setup, s.offline))
  const choice = useMatchStore((s) => s.choice)
  const choiceRecebidaEm = useMatchStore((s) => s.choiceRecebidaEm)
  const answerChoice = useMatchStore((s) => s.answerChoice)
  const rejected = useMatchStore((s) => s.rejected)
  const declareAttack = useMatchStore((s) => s.declareAttack)
  const declareBlock = useMatchStore((s) => s.declareBlock)
  // Fase 3 da ponte do Forge: dividir e reordenar (o pagamento à mão é por índice).
  const divide = useMatchStore((s) => s.divide)
  const order = useMatchStore((s) => s.order)
  const armStop = useMatchStore((s) => s.armStop)
  const concede = useMatchStore((s) => s.concede)
  const assignCombatDamage = useMatchStore((s) => s.assignCombatDamage)
  const notice = useMatchStore((s) => s.notice)
  const dismissNotice = useMatchStore((s) => s.dismissNotice)
  const revelacao = useMatchStore((s) => s.revelacoes[0] ?? null)
  const dispensarRevelacao = useMatchStore((s) => s.dispensarRevelacao)
  const avisoDePasse = useMatchStore((s) => s.avisoDePasse)
  const dispensarAvisoDePasse = useMatchStore((s) => s.dispensarAvisoDePasse)

  // Identidade estável (ver `focusStore.ts`) — passar isto como `onFocus`
  // para baixo não muda de referência entre renders, e ler `setFocus` (sem
  // ler `focused`) não inscreve este componente para re-renderizar a cada
  // hover.
  const onFocus = useFocusStore((s) => s.setFocus)

  // A opção que passa a prioridade — mesma conta que o botão "End Turn" do
  // dock usa (handleDockAction abaixo). Uma só fonte de verdade.
  const passOption = useMemo(() => findPassOption(choice), [choice])
  // A opção que propõe empate — mesma conta para o botão "Offer Draw" do
  // dock. `null` quando a pergunta corrente não é uma janela de prioridade do
  // assento humano, e é isso que mantém o botão desligado (ver `dockDisabled`
  // abaixo).
  const offerDrawOption = useMemo(() => findOfferDrawOption(choice), [choice])
  const linksDaPergunta = useMemo(() => linkChoiceToObjects(choice), [choice])

  // Carta com o menuzinho de desempate aberto — no máximo uma na mesa, por
  // isso mora aqui e não em cada `Hand`/`PlayArea` (evitaria duas abertas ao
  // mesmo tempo sem um dono central coordenando).
  const [pickerCardId, setPickerCardId] = useState<ObjectId | null>(null)
  // Pergunta nova (ou respondida): o menu de uma pergunta anterior não pode
  // sobreviver para a próxima, senão reabriria sozinho sem clique nenhum.
  useEffect(() => setPickerCardId(null), [choice])
  // Esc ou clique fora do menu. Identidade estável: vai até cada carta, que é memo.
  const fecharPicker = useCallback(() => setPickerCardId(null), [])

  // Pergunta que tira carta da SUA mão (descartar, exilar da mão, pôr no
  // grimório: `perguntaTiraDaMao`). Relato de 01/12/2026: clicou nas Boots
  // achando que conjurava, e descartou — a ponte fecha a pergunta de UMA carta
  // no primeiro clique. Pedindo uma, o clique aqui só MARCA; quem responde é o
  // botão do Prompt ("Descartar Swiftfoot Boots"). Pedindo várias, cada
  // clique já é reversível na ponte ("Desmarcar X") e segue direto.
  const maoLocal = view?.hands[localSeat]
  const perguntaDaMao = useMemo(() => perguntaTiraDaMao(choice, maoLocal ?? []), [choice, maoLocal])
  const [marcadaNaMao, setMarcadaNaMao] = useState<ObjectId | null>(null)
  useEffect(() => setMarcadaNaMao(null), [choice])

  // A carta em foco mora num store fora do React (`focusStore.ts`), que não
  // desmonta com a mesa: sem isto a partida seguinte abria mostrando a carta
  // em foco da anterior. A mesa remonta por partida (`MatchScreen`).
  useEffect(() => zerarFoco, [])

  // `ServerFrame::Notice` (defeito "virei 3 land e do nada acabou o meu
  // turno"): some sozinho depois de um tempo — é um recado, não uma
  // pergunta, e não deveria exigir clique nenhum para desaparecer. `id`
  // entra na dependência (não só a existência de `notice`) para dois avisos
  // seguidos com o MESMO texto reiniciarem o relógio — sem isso o segundo
  // sumiria junto com o primeiro, antes do seu próprio tempo.
  useEffect(() => {
    if (notice === null) return
    const t = window.setTimeout(() => dismissNotice(), 6000)
    return () => window.clearTimeout(t)
  }, [notice, dismissNotice])

  // "Nada a fazer, passando" some sozinho: esmaece no fim e sai da store. O
  // objeto (com `id`) na dependência, pela mesma razão do `notice` acima: um
  // aviso novo reinicia o relógio (e desfaz a saída já começada) em vez de
  // empilhar outro — é sempre o mesmo elemento na tela.
  const [avisoSaindo, setAvisoSaindo] = useState(false)
  useEffect(() => {
    if (avisoDePasse === null) return
    setAvisoSaindo(false)
    const sair = window.setTimeout(() => setAvisoSaindo(true), AVISO_DE_PASSE_MS - SAIDA_DO_AVISO_MS)
    const fim = window.setTimeout(() => {
      setAvisoSaindo(false)
      dispensarAvisoDePasse()
    }, AVISO_DE_PASSE_MS)
    return () => {
      window.clearTimeout(sair)
      window.clearTimeout(fim)
    }
  }, [avisoDePasse, dispensarAvisoDePasse])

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

  /**
   * Passos com parada armada (defeito 11) — precisa vir ANTES do efeito de
   * `skipMode` logo abaixo, que passa a consultar este conjunto.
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
      // `seat` é sempre `localSeat`: é o único assento humano da mesa, e é
      // o único que o servidor aceita (`routes.rs::assento_pertence_ao_humano`
      // recusa qualquer outro com `ServerFrame::Error`, que ENCERRA a conexão
      // — ver o comentário de `MatchStore.armStop`).
      armStop(localSeat, step, ligar)
    },
    [armedSteps, armStop, localSeat],
  )

  // ---------------------------------------------------------------------
  // Botões do dock que rodam inteiramente no cliente (pedido do dono do
  // projeto: os SETE botões mortos do dock, implementados de verdade, na
  // ordem "o que muda mais a vida de quem joga contra bot primeiro").
  // ---------------------------------------------------------------------

  /**
   * 1) Auto-Pass — o irmão CONTÍNUO de `skipMode` acima: `skipMode` existe
   * para "pular até o turno do oponente" e se desliga sozinho quando o turno
   * vira; Auto-Pass é para ficar ligado o jogo INTEIRO, respondendo "Passar"
   * toda vez que isso for uma opção — até o jogador desligar de novo.
   */
  const [autoPass, setAutoPass] = useState(false)

  /**
   * 2) Yield Settings — só abre/fecha o modal que lista os 12 passos e
   * chama `toggleStop` (acima) por checkbox. O motor já tem `ArmStop`; isto
   * é a tela que faltava para configurar em lote em vez de passo a passo na
   * trilha de fases.
   */
  const [yieldSettingsOpen, setYieldSettingsOpen] = useState(false)

  /**
   * 3) Auto Yields & Triggers.
   *
   * "Auto yield", no MTGO e no Forge, quer dizer passar prioridade sozinho
   * QUANDO NÃO HÁ NADA A DECIDIR — nunca recusar uma decisão do jogador. Até
   * 29/08/2026 este toggle respondia "Não" a TODO `ConfirmOptional` do motor
   * ("Sim"/"Não" — `human.rs::rotular` para `Action::Confirm`, sempre estas
   * duas strings exatas) sempre que não havia opção de passar — e
   * `ConfirmOptional` é justamente a pergunta "você PODE fazer algo, não é
   * obrigado" de um gatilho opcional (`resolve.rs`/`stack.rs`/
   * `replacement.rs`), nunca uma janela comum de prioridade. Recusar isso
   * sozinho, sempre, decidia pelo jogador algo que só ele pode decidir — um
   * baralho cuja mecânica inteira é um "you may" (Nath of the Gilt-Leaf)
   * virava um baralho que não faz nada, em silêncio (achado do debugador,
   * commit `31a612c`, `docs/partidas/interface.md` item 35).
   *
   * Corrigido: `autoYields`, no efeito combinado abaixo, só passa prioridade
   * quando `findPassOption` encontra a opção — o mesmo cardápio que
   * `autoPass` já consulta. Um `ConfirmOptional` nunca tem opção de passar
   * (não é uma janela de prioridade, é a pergunta em si), então continua
   * parando o jogo e mostrando "Sim"/"Não" ao jogador, ligado ou não.
   */
  const [autoYields, setAutoYields] = useState(false)

  /**
   * 6/7) Macro Record / Macro Play — escopo HONESTO (pedido explícito da
   * tarefa): grava só a sequência de ÍNDICES de `answerChoice` que o
   * JOGADOR deu manualmente (não o que a automação acima respondeu sozinha —
   * ver a condição em `handleAnswer`), e reproduz enquanto o RÓTULO da opção
   * com o mesmo `index` bater com o gravado, parando na primeira divergência.
   * Nunca adivinha uma correspondência aproximada. `index` é o da opção
   * (`ChoiceOption.index`), não a posição na lista — ver `opcaoPeloIndice`.
   */
  const [macroRecording, setMacroRecording] = useState(false)
  const [macroSteps, setMacroSteps] = useState<readonly { label: string; index: number }[]>([])
  const [macroPlaying, setMacroPlaying] = useState(false)
  const [macroCursor, setMacroCursor] = useState(0)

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
  // Você concedeu numa mesa que segue sem você: quantos ficaram (`null` = não
  // concedeu). Mostra `SaidaDaPartida` até a partida acabar.
  const [restantesAoSair, setRestantesAoSair] = useState<number | null>(null)

  // O motor da máquina: enquanto `skipMode` estiver ligado, toda pergunta que
  // chegar é respondida sozinha com a opção de passar. Sem opção de passar
  // (decisão obrigatória no meio do caminho, ex.: ordenar bloqueadores), o
  // modo desliga e devolve o controle — em vez de travar o jogo.
  useEffect(() => {
    if (!skipMode || choice === null) return
    // Parada armada (Yield Settings, item 2) VENCE o End Turn também: sem
    // isto, armar "Upkeep" e clicar End Turn atravessaria o Upkeep do mesmo
    // jeito, e a parada pareceria não ter efeito nenhum bem no caso em que o
    // jogador mais espera vê-la funcionar — pulando o turno. Desliga o modo
    // (não só "pausa"): é a mesma reação de "sem opção de passar" logo
    // abaixo, devolver o controle em vez de travar.
    if (view !== null && armedSteps.has(view.step)) {
      setSkipMode(false)
      return
    }
    const pass = findPassOption(choice)
    if (pass === null) {
      setSkipMode(false)
      return
    }
    answerChoice(pass.index)
  }, [skipMode, choice, view, armedSteps, answerChoice])

  // O turno virou: chegamos no turno do oponente, que era o objetivo — o
  // modo desliga sozinho.
  useEffect(() => {
    if (!skipMode || skipStartTurnRef.current === null) return
    if (view !== null && view.turn !== skipStartTurnRef.current) setSkipMode(false)
  }, [skipMode, view])

  /**
   * O motor dos itens 1 e 3 (Auto-Pass, Auto Yields & Triggers) e da
   * reprodução do item 7 (Macro Play) — um efeito SÓ, para nunca dois
   * responderem a MESMA pergunta na mesma passagem (duas chamadas de
   * `answerChoice` para o mesmo `seq` seriam uma corrida: a segunda chegaria
   * ao servidor depois que a primeira já fechou a pergunta, e ele a
   * descartaria como resposta de pergunta velha — silenciosamente errado, não
   * um erro visível). A ordem de prioridade dentro do efeito é a ordem que
   * importa quando mais de um modo está ligado ao mesmo tempo: parada armada
   * e `skipMode` (tratados nos efeitos acima) vencem tudo; Macro Play vence
   * Auto-Pass/Auto Yields (é uma decisão gravada, mais específica que uma
   * regra geral). Auto-Pass e Auto Yields fazem a MESMA coisa — passar
   * quando `findPassOption` acha a opção, sob a mesma guarda de
   * `autoPassDeveSegurar` — e por isso viraram uma decisão só,
   * `passeAutomatico`: quando a guarda segura, nenhum dos dois responde.
   */
  useEffect(() => {
    if (choice === null) return
    if (skipMode) return // dono da vez é o efeito de End Turn acima
    if (view !== null && armedSteps.has(view.step)) return // idem: parada armada vence

    if (macroPlaying) {
      const passo = macroSteps[macroCursor]
      if (passo === undefined) {
        setMacroPlaying(false) // gravação acabou — devolve o controle
        return
      }
      // Pelo `index` da opção, não pela posição: a lista vem dobrada
      // (`opcaoPeloIndice`).
      const opcao = opcaoPeloIndice(choice, passo.index)
      if (opcao === null || opcao.label !== passo.label) {
        setMacroPlaying(false) // primeira divergência: para, nunca adivinha
        return
      }
      setMacroCursor((c) => c + 1)
      answerChoice(passo.index)
      return
    }

    // Segura na janela em que passar sozinho custa jogada — o seu turno, numa
    // fase principal, com algo real a fazer — qualquer que seja o modo ligado.
    // Nenhum dos dois se desliga (isso continua sendo o contrato dos botões);
    // só não responde por você aqui.
    const zonaDaCarta = (id: ObjectId): string | undefined =>
      view?.cards.find((c) => c.id === id)?.zone
    const pass = passeAutomatico(choice, { autoPass, autoYields }, view, localSeat, zonaDaCarta)
    if (pass !== null) answerChoice(pass.index)
  }, [choice, view, armedSteps, skipMode, macroPlaying, macroCursor, macroSteps, autoPass, autoYields, answerChoice, localSeat])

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
      // Macro Record (item 6): só grava aqui, o único chokepoint por onde
      // passa toda resposta MANUAL do jogador a um `ChoiceFrame`. O efeito de
      // automação acima chama `answerChoice` direto, sem passar por
      // `handleAnswer` — de propósito: o que a máquina responde sozinha não é
      // decisão do jogador, e gravar isso enfiaria "ruído automático" numa
      // macro que deveria ser só as escolhas que ELE fez.
      if (macroRecording) {
        const opcao = opcaoPeloIndice(choice, index)
        if (opcao !== null) {
          setMacroSteps((atual) => [...atual, { label: opcao.label, index }])
        }
      }
      answerChoice(index)
    },
    [answerChoice, macroRecording, choice],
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
  //
  // Até este defeito ser corrigido (docs/partidas/interface.md, achado 3), o
  // segundo clique só chamava `onVoltarAoMenu()` — fechava o socket e voltava
  // ao menu sem passar pelo protocolo do motor. `Action::Concede` nunca era
  // despachada: do lado do servidor, "eu desisti" e "minha conexão caiu"
  // eram o MESMO evento (a reserva de `HumanAgent` assume o assento), e os
  // outros jogadores da mesa nunca recebiam as consequências de CR 104.3a
  // que uma concessão de verdade traria (CR 800.4a — permanentes saem do
  // jogo).
  //
  // Agora o clique manda `ConcedeFrame` (`ClientMessage::Concede`, novo em
  // `protocol.rs`) ANTES de sair — `concede(localSeat)` chama
  // `MatchSocket.send`, que empilha a mensagem no socket ainda aberto.
  // `onVoltarAoMenu()` continua vindo em seguida: quem desistiu não precisa
  // ficar olhando a mesa, e a consequência da desistência (o motor tirando
  // este assento da partida, os outros três continuando) acontece do lado
  // do servidor, para os assentos que ficam — não depende deste cliente
  // continuar conectado.
  //
  // Mesa de 3-4 com dois ou mais oponentes vivos (12/10/2026): conceder NÃO sai
  // mais da mesa. Sair fechava o socket, o servidor matava a JVM do Forge e os
  // bots nunca terminavam. Agora o motor tira só você (CR 104.3a/800.4a) e a
  // tela pergunta: assistir até o fim ou voltar ao menu (`SaidaDaPartida`). No
  // duelo, conceder continua encerrando com a vitória do outro e indo ao menu.
  const handleConcedeRequest = useCallback(() => {
    if (!concedeArmed) {
      setConcedeArmed(true)
      return
    }
    concede(localSeat)
    if (view !== null && concessaoDeixaAMesaSeguindo(view.players, localSeat)) {
      setConcedeArmed(false)
      setRestantesAoSair(oponentesQueSeguem(view.players, localSeat))
      return
    }
    onVoltarAoMenu()
  }, [concedeArmed, concede, onVoltarAoMenu, view, localSeat])

  // Sem arme/confirmação: `Action::OfferDraw` só existe no cardápio quando o
  // motor já a colocou lá (`offerDrawOption`), e recusar a oferta continua
  // sendo a resposta padrão de cada bot (`Agent::accepts_draw`, `false` por
  // padrão) — um clique perdido custa, no pior caso, um "não" imediato, não
  // uma decisão irreversível como abandonar a partida. Passa por
  // `handleAnswer` (não por `answerChoice` direto) para herdar o mesmo
  // desarme de `skipMode`/`endTurnArmed`/`concedeArmed` e a gravação de macro
  // que qualquer outra resposta manual do jogador já tem.
  const handleOfferDrawRequest = useCallback(() => {
    if (offerDrawOption === null) return
    handleAnswer(offerDrawOption.index)
  }, [offerDrawOption, handleAnswer])

  // O modo de escolher alvo (defeito 7). `null` = ninguém escolhendo nada.
  //
  // Vive aqui, e não em `Hand`/`PlayArea`, porque a fonte é clicada num lugar
  // (a mão) e o alvo em outro (o campo, ou o avatar de um jogador). Um modo
  // por componente não conseguiria atravessar essa distância.
  const [modoAlvo, setModoAlvo] = useState<ModoAlvo | null>(null)
  // O último nome visto de cada carta. No motor do Forge a mágica sai da mão
  // ao ser conjurada e só entra na pilha depois de alvo e custo: no meio disso
  // ela não está no `view`, e o modo de alvo dizia "Escolha o alvo de esta
  // carta" (12/10/2026). Ref, não estado: só serve de reserva para o nome.
  const nomesVistos = useRef(new Map<ObjectId, string>())
  useEffect(() => {
    for (const c of view?.cards ?? []) if (c.name) nomesVistos.current.set(c.id, c.name)
  }, [view])
  // Pergunta nova (ou respondida): um modo pendente não pode sobreviver, senão
  // o próximo clique responderia a pergunta errada. A pergunta de ALVO do
  // motor do Forge já chega com o modo aberto (`modoAlvoDaPergunta`): lá o
  // clique na mágica foi a pergunta anterior, e pedir outro seria o mesmo
  // gesto duas vezes — sem o modo, "Alvo: você" virava o botão grande.
  useEffect(() => setModoAlvo(modoAlvoDaPergunta(choice)), [choice])
  // "Concluir"/"Cancelar" da pergunta de alvo do Forge: os botões do prompt
  // durante o modo. Fora dela, os dois são `null` e nada muda.
  const botoesDoAlvo = useMemo(() => botoesDaPerguntaDeAlvo(choice), [choice])
  /** Sai do modo de alvo — e, na pergunta de alvo do Forge, desiste da mágica. */
  const cancelarAlvo = useCallback(() => {
    setModoAlvo(null)
    if (botoesDoAlvo.cancelar !== null) handleAnswer(botoesDoAlvo.cancelar.index)
  }, [botoesDoAlvo, handleAnswer])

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
    // O PASSO NÃO BASTA — a PERGUNTA é que manda.
    //
    // Estar no passo `DeclareAttackers` não quer dizer que o motor esteja
    // pedindo atacantes. Dentro do mesmo passo o jogador também recebe
    // janelas de PRIORIDADE comuns (para conjurar um instantâneo, tapar uma
    // fonte), e sem nenhuma criatura apta o motor nem chega a pedir
    // atacantes — `eligible_attackers` volta vazio e a requisição não
    // acontece.
    //
    // Ligando o modo pelo passo, o cliente abria o combate em cima de uma
    // pergunta comum e respondia com `declareAttack`. O servidor descartava
    // isso em silêncio até 28/08/2026; assim que passou a responder, o
    // relato virou "Recusado: esta pergunta não é de combate" com o campo
    // vazio de criaturas. A recusa estava certa — quem estava errado era o
    // cliente.
    //
    // O rótulo do `prompt` é o que existe HOJE no fio para distinguir
    // (`human.rs::perguntar`, braços `DeclareAttackers`/`DeclareBlockers`).
    // É acoplamento por string, e está anotado como tal: o certo é o
    // `ChoiceFrame` carregar o TIPO da requisição num campo próprio, e aí
    // estas duas comparações somem.
    const pedeAtacantes = choice.prompt === 'Declarar atacantes'
    const pedeBloqueadores = choice.prompt === 'Declarar bloqueadores'

    if (view.step === 'DeclareAttackers' && pedeAtacantes) {
      const jogadores: JogadorNaPartida[] = view.players.map((p) => ({ id: p.id, hasLost: p.hasLost }))
      const planeswalkers: PermanenteControlado[] = view.cards
        .filter((c) => c.zone === 'Battlefield' && isPlaneswalker(c))
        .map((c) => ({ id: c.id, controller: c.controller }))
      const defensores = defensoresLegais(localSeat, jogadores, planeswalkers)
      // A LISTA VEM DA PERGUNTA, não de um filtro nosso.
      //
      // Era `view.cards.filter(c => c.isLegalTarget)` — sem dono, sem zona.
      // `isLegalTarget` é o realce genérico de "algo aceso nesta pergunta", e
      // numa janela de ataque isso inclui carta do OPONENTE e carta que nem é
      // criatura. Qualquer id desses entrando no plano faz
      // `combat::validate_attack_assignment` devolver `BadObject`, e o motor
      // recusa a atribuição INTEIRA — uma escolha errada derruba as certas
      // junto, que é o pior formato possível para o jogador entender.
      //
      // As opções que o motor manda numa janela de ataque são PLANOS INTEIROS,
      // não uma opção por criatura: cada `ChoiceOption` traz em `objects` o
      // conjunto de atacantes daquele plano, e o motor enumera vários
      // subconjuntos ("ataca com as 6", "ataca só com o Archdruid", "ataca com
      // Warrior + Archdruid", ...).
      //
      // Por isso a lista de elegíveis é a UNIÃO dos objetos de todos os planos,
      // não os planos de tamanho 1. O filtro anterior era `objects.length === 1`,
      // apoiado na premissa (escrita aqui) de que o atacante vinha em
      // `objects[0]` de uma opção por criatura — premissa falsa.
      //
      // Medido JOGANDO em 30/08/2026, turno 15 de um Commander: seis criaturas
      // prontas no campo, o motor oferecendo sete planos, e a tela deixando
      // clicar em UMA — a única que por acaso aparecia sozinha num plano. O
      // mesmo filtro alimenta `handleAlphaStrike`, então "atacar com tudo"
      // atacava com uma criatura só.
      const criaturasElegiveis = atacantesElegiveis(choice, passOption)
      setModoCombate({ tipo: 'ataque', modo: abrirAtaque(localSeat, criaturasElegiveis, defensores) })
      return
    }
    if (view.step === 'DeclareBlockers' && pedeBloqueadores) {
      const planeswalkers: PermanenteControlado[] = view.cards
        .filter((c) => c.zone === 'Battlefield' && isPlaneswalker(c))
        .map((c) => ({ id: c.id, controller: c.controller }))
      // Não dá para usar `.filter().map()` aqui sem um `as`: depois de um
      // `.filter(c => c.attacking !== null)`, o `.map()` seguinte é outra
      // função e TypeScript não carrega o estreitamento de um callback para o
      // outro. Um `for` só, com o `if` e o uso na MESMA função, estreita
      // `c.attacking` de `Defender | null` para `Defender` sem cast nenhum.
      // `isLegalTarget` só vem do motor MTGPRO; o cardápio de bloqueio vale
      // nos dois (`participantesDoBloqueio`) — sem ele, no Forge nada acendia.
      const doCardapio = participantesDoBloqueio(choice, passOption)
      const atacantesInfo: AtacanteEmCombate[] = []
      for (const c of view.cards) {
        if (c.attacking !== null && (c.isLegalTarget || doCardapio.atacantes.includes(c.id))) {
          atacantesInfo.push({ id: c.id, atacando: c.attacking })
        }
      }
      const bloqueadoresElegiveis = view.cards
        .filter((c) => c.attacking === null && (c.isLegalTarget || doCardapio.bloqueadores.includes(c.id)))
        .map((c) => c.id)
      const relevantes = atacantesRelevantes(localSeat, atacantesInfo, planeswalkers)
      setModoCombate({ tipo: 'bloqueio', modo: abrirBloqueio(localSeat, relevantes, bloqueadoresElegiveis) })
      return
    }
    setModoCombate(null)
  }, [choice, localSeat])

  /** Manda ao servidor o que foi montado até agora — o "OK" do modo de combate. */
  const handleConfirmarCombate = useCallback(() => {
    if (modoCombate === null) return
    if (modoCombate.tipo === 'ataque') declareAttack(paresAtaque(modoCombate.modo))
    else declareBlock(paresBloqueio(modoCombate.modo))
  }, [modoCombate, declareAttack, declareBlock])

  /**
   * 4) Alpha Strike — só PREENCHE o plano de ataque com toda criatura apta
   * atacando o defensor corrente ("isto é um atalho que preenche a lista
   * inteira", pedido explícito da tarefa); não manda nada sozinho. Quem
   * confirma continua sendo o "OK" de sempre (`handleConfirmarCombate`, o
   * botão do `PromptPanel`) — Alpha Strike é um atalho de PREENCHER, não de
   * DESPACHAR, então uma escolha errada de defensor ainda dá para corrigir
   * antes de confirmar, igual a qualquer outro plano montado à mão.
   *
   * Sobrescreve o plano inteiro (não soma às atribuições que já existiam):
   * "declarar TODAS as criaturas aptas" não é "declarar as que faltavam" —
   * uma criatura que o jogador já tinha mandado para OUTRO defensor também é
   * reatribuída ao corrente, porque isto é "atacar com tudo", não "completar
   * o que já estava montado".
   */
  const handleAlphaStrike = useCallback(() => {
    if (modoCombate === null || modoCombate.tipo !== 'ataque') return
    const defensor = modoCombate.modo.defensorCorrente
    if (defensor === null) return // nenhum defensor na mesa — nada para atacar
    const plano: [ObjectId, Defender][] = modoCombate.modo.criaturasElegiveis.map((id) => [id, defensor])
    setModoCombate({ tipo: 'ataque', modo: { ...modoCombate.modo, plano } })
  }, [modoCombate])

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
    (card: CardView, options: ChoiceOption[], pilha?: readonly ObjectId[]) => {
      // Modo de combate (defeito 9): precisa vir ANTES de tudo, pela mesma
      // razão do modo de alvo logo abaixo — clicar numa criatura durante o
      // combate não pode abrir o menuzinho de desempate dela por engano. O
      // `options` recebido aqui é o de `choiceLinks` (um marcador, não a
      // pergunta de verdade — ver o comentário do `choiceLinks` mais abaixo),
      // então a máquina de combate nunca lê `options`, só `card.id`.
      if (modoCombate !== null) {
        if (modoCombate.tipo === 'ataque') {
          // Shift+clique numa pilha de iguais: o clique vale para a pilha toda.
          const modo =
            pilha !== undefined
              ? clicarAtaqueEmPilha(modoCombate.modo, card.id, pilha)
              : clicarAtaque(modoCombate.modo, { tipo: 'carta', id: card.id })
          setModoCombate({ tipo: 'ataque', modo })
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
      // Tira da mão, uma carta só: marca (outra carta troca, a mesma desmarca).
      if (perguntaDaMao !== null && perguntaDaMao.umaSo && perguntaDaMao.opcoes.has(card.id)) {
        setMarcadaNaMao((atual) => (atual === card.id ? null : card.id))
        return
      }
      // Uma ação: responde. Ação com alvo: modo de alvo. Mais de uma ação que
      // o clique não distingue (as duas "Gerar mana" do Cascading Cataracts):
      // o cliente NUNCA escolhe sozinho — só abre/fecha o menu da carta.
      // A regra inteira, com os casos, está em `input/acoesDaCarta.ts`.
      const clique = cliqueNaCarta(card.id, options)
      if (clique.tipo === 'responde') {
        handleAnswer(clique.index)
        return
      }
      if (clique.tipo === 'alvo') {
        setModoAlvo(clique.modo)
        return
      }
      if (clique.tipo === 'nada') return
      setPickerCardId((current) => (current === card.id ? null : card.id))
    },
    [handleAnswer, modoAlvo, aplicarEfeito, modoCombate, perguntaDaMao],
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
  // Embaixo de uma janela de zona aberta: o primeiro Esc fecha a janela, só o
  // segundo chega aqui (`pilhaDoEsc.ts`).
  useEscDaMesa('pergunta', cancelarAlvo, modoAlvo !== null)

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
    // Os alvos E a própria fonte quando ela tem habilidade sem alvo — o
    // clique nela é o gesto que escolhe essa habilidade (`escolher`).
    return cartasAcesas(modoAlvo)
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
    return (
      view.cards.find((c) => c.id === modoAlvo.fonte)?.name ?? nomesVistos.current.get(modoAlvo.fonte) ?? 'esta carta'
    )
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

  /**
   * No ataque, o defensor corrente e quem já recebe atacante saem do verde de
   * "dá para atacar" para o laranja da seta (relato de 04/12/2026: os dois
   * retratos no mesmo verde, o escolhido indistinguível). Retrato e
   * planeswalker/batalha separados, cada um para quem os desenha.
   */
  const escolhidosNoAtaque = useMemo(
    () => defensoresEscolhidos(modoCombate !== null && modoCombate.tipo === 'ataque' ? modoCombate.modo : null),
    [modoCombate],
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
  //
  // `alphaStrike` (item 4) só faz sentido dentro do próprio combate de
  // ataque — fora dele não há plano nenhum para preencher.
  // `macroRecord`/`macroPlay` (itens 6-7) são mutuamente exclusivos entre si
  // (gravar E reproduzir ao mesmo tempo não tem leitura — qual delas manda?)
  // e `macroPlay` também depende de ter algo gravado.
  const dockDisabled = useMemo<Partial<Record<DockButtonId, boolean>>>(
    () => ({
      ...DOCK_DISABLED_STATIC,
      endTurn: !skipMode && passOption === null,
      // Requisito 8 da tarefa: habilitado SÓ quando a opção existe na
      // pergunta corrente. Sem arme/confirmação (ver `handleOfferDrawRequest`
      // acima), então não há um segundo estado a checar aqui como em `endTurn`.
      offerDraw: offerDrawOption === null,
      // Estar em Declare Attackers NÃO basta: sem defensor corrente,
      // `handleAlphaStrike` retorna sem fazer nada, e um botão que aceita o
      // clique e não faz nada é pior que um botão desligado — é a UI mentindo.
      // Acontece de verdade quando todo oponente e todo planeswalker já saíram
      // da mesa como alvo legal.
      alphaStrike:
        modoCombate === null ||
        modoCombate.tipo !== 'ataque' ||
        modoCombate.modo.defensorCorrente === null ||
        modoCombate.modo.criaturasElegiveis.length === 0,
      macroRecord: macroPlaying,
      macroPlay: macroRecording || macroSteps.length === 0,
    }),
    [passOption, offerDrawOption, skipMode, modoCombate, macroPlaying, macroRecording, macroSteps],
  )
  const dockDisabledReason = useMemo<Partial<Record<DockButtonId, string>>>(() => {
    // `alphaStrike` só ganha um motivo quando está de fato desabilitado — o
    // botão HABILITADO não deveria carregar um texto de "por que não
    // funciona" no tooltip. `macroRecord`/`macroPlay` são diferentes: os
    // dois mostram uma descrição do que vão FAZER mesmo habilitados (o
    // `dockTooltip` de `DockPanel` já trata isto como sufixo informativo, não
    // como alerta — `${label} — ${reason}` para qualquer botão, ligado ou
    // não).
    const base: Partial<Record<DockButtonId, string>> = {
      ...(passOption === null ? { endTurn: 'Nenhuma prioridade para passar agora' } : {}),
      ...(offerDrawOption === null
        ? { offerDraw: 'Só disponível na sua janela de prioridade' }
        : {}),
      ...(modoCombate === null || modoCombate.tipo !== 'ataque'
        ? { alphaStrike: 'Só durante Declare Attackers' }
        : modoCombate.modo.defensorCorrente === null
          ? { alphaStrike: 'Nenhum defensor legal na mesa' }
          : modoCombate.modo.criaturasElegiveis.length === 0
            ? { alphaStrike: 'Nenhuma criatura apta a atacar' }
            : {}),
      macroRecord: macroPlaying
        ? 'Reproduzindo uma macro — pare antes de gravar'
        : 'Grava a sequência de escolhas manuais',
      macroPlay: macroRecording
        ? 'Gravando — pare para poder reproduzir'
        : macroSteps.length === 0
          ? 'Nada gravado ainda'
          : `Reproduz ${macroSteps.length} escolha(s) gravada(s)`,
    }
    const comEndTurn = skipMode
      ? { ...base, endTurn: 'Pulando até o turno do oponente — clique para parar' }
      : endTurnArmed
        ? { ...base, endTurn: 'Clique de novo para confirmar' }
        : base
    return concedeArmed ? { ...comEndTurn, concede: 'Clique de novo para abandonar a partida' } : comEndTurn
  }, [
    passOption,
    offerDrawOption,
    skipMode,
    endTurnArmed,
    concedeArmed,
    modoCombate,
    macroPlaying,
    macroRecording,
    macroSteps,
  ])
  // Realce ligado/desligado (mesma cor de aba ativa do skin) para o botão
  // mostrar que a confirmação está armada ou que o modo está rodando —
  // requisito 4 da tarefa, sem precisar de estado novo em `DockPanel`.
  const dockToggled = useMemo<Partial<Record<DockButtonId, boolean>>>(
    () => ({
      endTurn: endTurnArmed || skipMode,
      concede: concedeArmed,
      autoPass,
      yieldSettings: yieldSettingsOpen,
      autoYieldsAndTriggers: autoYields,
      macroRecord: macroRecording,
      macroPlay: macroPlaying,
    }),
    [endTurnArmed, skipMode, concedeArmed, autoPass, yieldSettingsOpen, autoYields, macroRecording, macroPlaying],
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
        case 'offerDraw':
          handleOfferDrawRequest()
          return
        case 'targetingArcs':
          setTargetingArcs((current) =>
            current === 'off' ? 'mouseover' : current === 'mouseover' ? 'on' : 'off',
          )
          return
        case 'viewDeckList':
          setDeckBrowserOpen(true)
          return
        // 1) Auto-Pass — só alterna o estado; a resposta em si sai do efeito
        // combinado declarado logo acima de `handleAnswer`.
        case 'autoPass':
          setAutoPass((atual) => !atual)
          return
        // 2) Yield Settings — abre o modal; os checkboxes lá dentro chamam
        // `toggleStop`, o mesmo `ArmStop` que a trilha de fases já usa.
        case 'yieldSettings':
          setYieldSettingsOpen(true)
          return
        // 3) Auto Yields & Triggers — mesma mecânica do Auto-Pass, ver o
        // efeito combinado.
        case 'autoYieldsAndTriggers':
          setAutoYields((atual) => !atual)
          return
        // 4) Alpha Strike — preenche o plano; não despacha (ver o comentário
        // de `handleAlphaStrike`).
        case 'alphaStrike':
          handleAlphaStrike()
          return
        // 6) Macro Record — liga limpando a gravação anterior; desliga
        // preservando o que foi gravado, pronto para o Macro Play.
        case 'macroRecord':
          setMacroRecording((atual) => {
            const ligando = !atual
            if (ligando) setMacroSteps([])
            return ligando
          })
          return
        // 7) Macro Play — liga do início da gravação; um segundo clique
        // interrompe a reprodução no meio (o mesmo que a primeira
        // divergência faria sozinha).
        case 'macroPlay':
          setMacroPlaying((atual) => {
            const ligando = !atual
            if (ligando) setMacroCursor(0)
            return ligando
          })
          return
        // `playPause`/`stepEvent`/`speedCycle` leem e escrevem `matchStore`
        // direto (ver o comentário no topo de `DockPanel.tsx`) — não passam
        // por `onAction`, então nunca chegam aqui.
        default:
          return
      }
    },
    [handleEndTurnRequest, handleConcedeRequest, handleOfferDrawRequest, handleAlphaStrike],
  )

  // `armedSteps`/`toggleStop` moraram aqui antes; subiram para perto de
  // `skipStartTurnRef` porque o efeito de `skipMode` passou a depender deles
  // (ver o comentário lá) e um hook não pode ler estado declarado depois dele
  // no mesmo componente.

  // Quantas permanentes de cada oponente ainda não foram olhadas. Vive num ref
  // porque é memória entre renders, não estado que provoca render: mudar o
  // contador não pode, sozinho, redesenhar a mesa.
  const unseen = useRef(new UnseenTracker())

  // A ordem em que os assentos aparecem: o local primeiro, e os oponentes em
  // ordem de TURNO a partir dele. Não é ordem de identificador — com um humano
  // no assento 2 as duas divergem, e é a de turno que faz a aba vizinha à sua
  // ser a de quem joga em seguida.
  const ordemDeAssentosDaView = useMemo(
    () => seatOrderFrom(view?.players.map((p) => p.id) ?? [0, 1], localSeat),
    [view, localSeat],
  )
  // `view` muda a cada evento do motor; a ordem dos assentos, quase nunca. A
  // chave em texto é o que segura o layout parado entre um evento e outro.
  const chaveDaOrdem = ordemDeAssentosDaView.join(',')
  // eslint-disable-next-line react-hooks/exhaustive-deps
  const ordemDeAssentos = useMemo(() => ordemDeAssentosDaView, [chaveDaOrdem])

  // O layout é por TAMANHO DE MESA (`layoutSalvo.ts`): o de duelo não serve
  // para quatro, e restaurar um no lugar do outro era o defeito de 12/10/2026
  // ("joguei com quatro e a mesa mostrou um adversário só"). O inicial é lido
  // uma vez por mesa; o `key` do `Dock` abaixo o remonta se a mesa mudar.
  const layoutPadrao = useMemo(() => layoutPadraoDaMesa(ordemDeAssentos), [ordemDeAssentos])
  const layoutInicial = useMemo(
    () => layoutInicialDaMesa(armazemDoNavegador(), ordemDeAssentos),
    [ordemDeAssentos],
  )
  const dockRef = useRef<DockHandle>(null)

  // De quem é a vez, numa aba escondida: o turno de um oponente traz o campo
  // dele à frente UMA vez, quando o turno começa — é onde o jogo vai
  // acontecer. Depois disso a aba é do jogador: trocar para olhar outro
  // oponente no meio do turno não é desfeito por nada.
  const vezDe = view?.activePlayer ?? null
  useEffect(() => {
    if (vezDe === null || vezDe === localSeat) return
    dockRef.current?.mostrar(fieldDoc(vezDe))
  }, [vezDe, localSeat])

  // NÃO depende de `focused` — é exatamente essa dependência que fazia
  // `match` trocar de identidade a cada hover e re-renderizar dock, campos,
  // mão e os nove painéis. Quem precisa da carta em foco (`CardDetailPanel`,
  // `CardPicturePanel`) lê `useFocusStore` diretamente; ver `focusStore.ts`.
  const match: MatchState | null = useMemo(() => {
    if (view === null) return null
    return buildMatchState(view, cards, localSeat)
  }, [view, cards, localSeat])

  /**
   * A zona aberta no modal (defeito 10), ou `null` fechado.
   *
   * Guarda só QUAL zona; o conteúdo sai da mesa a cada render
   * (`conteudoDaZona`, que também decide o que é oculto e para quem). Antes o
   * clique copiava as cartas, e o cemitério aberto não via a carta que caía
   * nele (revisão R2).
   */
  const [zonaAberta, setZonaAberta] = useState<{ seat: PlayerId; zone: FieldZoneKey } | null>(null)
  const abrirZona = useCallback((seat: PlayerId, zone: FieldZoneKey): void => setZonaAberta({ seat, zone }), [])
  const fecharZona = useCallback(() => setZonaAberta(null), [])
  const conteudoAberto = useMemo(
    () => (zonaAberta === null || match === null ? null : conteudoDaZona(match, zonaAberta.seat, zonaAberta.zone)),
    [zonaAberta, match],
  )

  // Já escolhidas na pergunta em aberto, para o selo na carta (campo, mão e
  // janela de zona): o que a ponte devolve como "Desmarcar X"/"Remover alvo:
  // X", mais as criaturas do rascunho de ataque ou bloqueio.
  const marcas = useMemo(() => {
    const m = marcasDaPergunta(choice)
    if (modoCombate !== null) {
      for (const [id] of modoCombate.modo.plano) if (!m.has(id)) m.set(id, 0)
    }
    if (marcadaNaMao !== null) m.set(marcadaNaMao, 0)
    return m
  }, [choice, modoCombate, marcadaNaMao])
  // Pagamento com fonte que não paga agora (o Leaden Myr com enjoo): a carta
  // no campo aparece apagada, com o motivo (`PedidoDeMana.unavailable`).
  const indisponiveis = useMemo(() => motivosIndisponiveis(choice), [choice])

  // Pergunta de escolher carta que está numa zona sem lugar na mesa
  // (cemitério, exílio, comando, grimório): a janela da zona abre sozinha.
  // "Fechar" vale para esta pergunta (mesmo tipo e texto); a lista no Prompt
  // continua de reserva e para o teclado. Fecha sozinha quando a pergunta
  // muda para outra que não aponta zona nenhuma.
  const gruposDaJanela = useMemo(
    () => (match === null ? [] : gruposDaPergunta(choice, match)),
    [choice, match],
  )
  const chaveDaJanela = choice === null ? null : `${choice.kind ?? ''}|${choice.prompt}`
  const [janelaFechadaPara, setJanelaFechadaPara] = useState<string | null>(null)
  const mostrarJanelaDaPergunta =
    gruposDaJanela.length > 0 && zonaAberta === null && chaveDaJanela !== janelaFechadaPara

  const title = useCallback(
    (id: DocId): string => {
      if (match === null) return id
      return docTitle(id, {
        playerName: (s) => match.seats.find((x) => x.id === s)?.name ?? `Assento ${s}`,
        localSeat: match.localSeat,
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

  /**
   * Assentos com algo clicável AGORA — mira, defensor, atacante a bloquear.
   * Só nos modos de alvo e de combate: fora deles o "aceso" é "dá para jogar",
   * e isso mora na sua mão e no seu campo, nunca numa aba de oponente.
   */
  const assentosComAlvo = useMemo(() => {
    const assentos = new Set<PlayerId>(assentosAcesos)
    if ((modoAlvo === null && modoCombate === null) || match === null) return assentos
    for (const id of choiceLinks.keys()) {
      const carta = match.byId[id]
      if (carta !== undefined && carta.zone === 'Battlefield') assentos.add(carta.controller)
    }
    return assentos
  }, [assentosAcesos, choiceLinks, modoAlvo, modoCombate, match])

  /**
   * Os sinais das abas de campo. Em duelo, só o de alvo: os dois campos
   * estão sempre à vista e a aba fica como sempre foi. Com três ou quatro,
   * "Vez" e prioridade também — um oponente pode estar numa aba de trás.
   */
  const marcaDaAba = useCallback(
    (id: DocId): MarcaDeAba | null => {
      if (match === null || !id.startsWith('FIELD_')) return null
      const seat = seatOfDoc(id)
      const assento = seat === null ? undefined : match.seats.find((s) => s.id === seat)
      if (seat === null || assento === undefined) return null
      const alvo = assentosComAlvo.has(seat)
      if (match.seats.length <= 2) return alvo ? { alvo } : null
      return { vez: assento.isActive, prioridade: assento.hasPriority, alvo }
    },
    [match, assentosComAlvo],
  )

  /** De quem é cada comandante, nos selos de dano de comandante do campo. */
  const nomeDoAssento = useCallback((id: PlayerId): string => nomeNaMesa(match?.seats ?? [], id), [match])

  // Nome de cada assento, para o selo de dono da carta que outro controla
  // (`PlayArea` -> `CardFace`). O nome cru, não "você": o selo mostra as
  // iniciais, e elas têm de ser as do retrato do dono. `match` muda a cada
  // evento do motor; os nomes, nunca — a chave em texto segura o `Map`, e o
  // `PlayArea` (memo raso) não redesenha a mesa por causa dele.
  const nomesDosAssentosDaView = useMemo(
    () => new Map<PlayerId, string>((match?.seats ?? []).map((s): [PlayerId, string] => [s.id, s.name])),
    [match],
  )
  const chaveDosNomes = [...nomesDosAssentosDaView].map(([id, nome]) => `${id}:${nome}`).join('\n')
  // eslint-disable-next-line react-hooks/exhaustive-deps
  const nomesDosAssentos = useMemo(() => nomesDosAssentosDaView, [chaveDosNomes])

  // Sem partida ainda. NÃO devolve `null`: devolver `null` aqui era a "tela
  // preta sem loading" — `MatchSetup` só se desenha em `connection ===
  // 'idle'`, então entre mandar começar e o primeiro `init` chegar do motor
  // não sobrava ninguém para ocupar a área, e o usuário encarava um retângulo
  // preto liso. Agora quem ocupa é `MatchBooting`, dentro do MESMO casco da
  // mesa, para o fundo e a moldura não piscarem na troca.
  if (match === null) {
    return (
      <div className="forge-match mod-tela">
        <div className="forge-match__content">
          {connection === 'idle' ? null : (
            <MatchBooting
              connection={connection}
              motor={motor}
              offline={offline}
              error={error}
              onVoltarAoMenu={onVoltarAoMenu}
            />
          )}
        </div>
      </div>
    )
  }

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

  // O botão que confirma a carta marcada na mão (pergunta de UMA carta que
  // tira da mão). Sem marca, ele aparece desligado e com o verbo: o jogador vê
  // o que o clique vai fazer antes de fazer.
  const marcadaValida = marcadaNaMao === null ? undefined : perguntaDaMao?.opcoes.get(marcadaNaMao)
  const confirmarNaMao: ConfirmarNaMao | null =
    perguntaDaMao === null || !perguntaDaMao.umaSo
      ? null
      : marcadaValida === undefined || marcadaNaMao === null
        ? { rotulo: rotuloDaAcaoNaMao(perguntaDaMao, '…').replace(' …', ''), index: null }
        : {
            rotulo: rotuloDaAcaoNaMao(perguntaDaMao, match.byId[marcadaNaMao]?.name ?? 'carta'),
            index: marcadaValida.index,
          }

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
                onFecharPicker={fecharPicker}
                marcas={marcas}
                tiraDaMao={assento.isLocal ? perguntaDaMao : null}
                marcadaNaMao={marcadaNaMao}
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
          zonasAcesas={zonasComAcao(match.view, seat, linksDaPergunta)}
          alvoAceso={assentosAcesos.has(seat)}
          defensorEscolhido={escolhidosNoAtaque.jogadores.get(seat)}
          onEscolherJogador={() => handlePlayerChoice(seat)}
          nomeDoAssento={nomeDoAssento}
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
                onFecharPicker={fecharPicker}
                marcas={marcas}
                indisponiveis={indisponiveis}
                nomesDosAssentos={nomesDosAssentos}
                defensoresEscolhidos={escolhidosNoAtaque.cartas}
              />
            )}
          </AutoSize>
        </Field>
      )
    }

    switch (id) {
      case 'REPORT_MESSAGE':
        // Dividir o dano de combate (motor do Forge): o painel de divisão
        // ocupa a célula do prompt enquanto a pergunta está aberta.
        if (choice !== null && choice.combatDamage !== undefined) {
          return (
            <DivisaoDeDanoPanel
              {...painel}
              choice={{ ...choice, combatDamage: choice.combatDamage }}
              recebidaEm={choiceRecebidaEm}
              title={`Turno ${match.view.turn} — ${match.view.stepLabel}`}
              rejeitado={rejeitadoAtual}
              onConfirmar={assignCombatDamage}
            />
          )
        }
        return (
          <PromptPanel
            {...painel}
            title={`Turno ${match.view.turn} — ${match.view.stepLabel}`}
            // `VPrompt.java:80`: o rótulo do botão da direita vira "End Turn"
            // quando a ação pendente é passar o turno.
            cancelLabel={match.view.priorityPlayer === match.localSeat ? 'End Turn' : 'Cancel'}
            choice={choice}
            recebidaEm={choiceRecebidaEm}
            passOption={passOption}
            onAnswer={handleAnswer}
            endTurnArmed={endTurnArmed}
            skipMode={skipMode}
            alvoDe={nomeDaFonteEmAlvo}
            onCancelarAlvo={cancelarAlvo}
            okDoAlvo={botoesDoAlvo.confirmar}
            onRequestEndTurn={handleEndTurnRequest}
            emCombate={emCombate}
            onConfirmarCombate={handleConfirmarCombate}
            rejeitado={rejeitadoAtual}
            onDivide={divide}
            onOrder={order}
            confirmarNaMao={confirmarNaMao}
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
    <div className="forge-match mod-tela">
      <div className="forge-match__content" data-dock-root>
        <Dock
          key={chaveDaOrdem}
          ref={dockRef}
          layout={layoutPadrao}
          inicial={layoutInicial}
          chaveSalva={chaveDaMesa(ordemDeAssentos.length)}
          render={render}
          title={title}
          marcaDaAba={marcaDaAba}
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

      {/* Botão direito na carta: a informação dela no lugar do menu do
          navegador. Assina o store do menu sozinho, como o gate das setas. */}
      <MenuDeInformacaoDaMesa assentos={match.seats} />

      <CardBrowser open={deckBrowserOpen} onClose={() => setDeckBrowserOpen(false)} />

      {conteudoAberto !== null ? (
        <ZoneModal
          title={conteudoAberto.titulo}
          cards={conteudoAberto.cartas}
          aviso={conteudoAberto.aviso}
          acoes={modoAlvo === null && modoCombate === null ? linksDaPergunta : undefined}
          onAcao={(index) => {
            fecharZona()
            handleAnswer(index)
          }}
          onClose={fecharZona}
        />
      ) : mostrarJanelaDaPergunta && choice !== null ? (
        <ZoneModal
          title={choice.prompt}
          cards={[]}
          grupos={gruposDaJanela}
          marcas={marcas}
          acoes={linksDaPergunta}
          rodape={opcoesDoRodape(choice)}
          onAcao={handleAnswer}
          onClose={() => setJanelaFechadaPara(chaveDaJanela)}
        />
      ) : revelacao !== null ? (
        // Revelar e olhar (Dark Confidant, Telepathy): as cartas ficam até o
        // jogador fechar. O texto da ponte é "<o que houve>: <nomes>", e os
        // nomes já estão nas cartas — o título leva só o que houve.
        <ZoneModal
          title={revelacao.message.split(': ')[0] || 'Cartas reveladas'}
          cards={revelacao.cards}
          onClose={dispensarRevelacao}
        />
      ) : null}

      {yieldSettingsOpen ? (
        <YieldSettingsModal
          armedSteps={armedSteps}
          onToggle={toggleStop}
          onClose={() => setYieldSettingsOpen(false)}
        />
      ) : null}

      {notice !== null ? <NoticeBanner message={notice.message} onDismiss={dismissNotice} /> : null}
      {/* Um recado por vez: o do motor (mana perdida) já explica o mesmo passe e
          ganha. Com End Turn ou Auto-Pass ligado, passar foi pedido por você. */}
      {avisoDePasse !== null && notice === null && !skipMode && !autoPass ? (
        <AvisoDePasse saindo={avisoSaindo} />
      ) : null}

      {connection === 'lost' ? (
        <ConexaoPerdida mensagem={error ?? MENSAGEM_CONEXAO_PERDIDA} onVoltarAoMenu={onVoltarAoMenu} />
      ) : null}

      {restantesAoSair !== null && connection !== 'done' && connection !== 'lost' ? (
        <SaidaDaPartida restantes={restantesAoSair} onVoltarAoMenu={onVoltarAoMenu} />
      ) : null}
    </div>
  )
}
