/**
 * O painel de prompt — o mais importante da tela (`VPrompt.java:125-142`).
 *
 * A situação corrente no topo, o corpo com a instrução e o estado do turno,
 * e exatamente dois botões — "OK" e "Cancel"/"End Turn"
 * (`VPrompt.java:137-139`). `Escape` aciona o botão da direita
 * (`VPrompt.java:74-85`). Na pele moderna (11/10/2026) a situação virou um
 * passo em caixa alta pequena e a instrução, a linha ciano que se lê primeiro.
 *
 * É AQUI que a decisão do jogador mora agora — o painel flutuante que
 * cobria a mão saiu (`components/match/ChoicePanel.tsx`, apagado). Com uma
 * `ChoiceFrame` em aberto:
 *
 *  - opções que tocam uma carta (mão ou campo, via `ChoiceOption.objects`)
 *    NÃO aparecem aqui — são a própria carta acendendo (`play/CardPanel.tsx`,
 *    `hand/Hand.tsx`) e o clique nela É a resposta;
 *  - a opção que passa a prioridade vira o botão da direita, com o rótulo
 *    "End Turn"/"Cancel" que `ForgeMatch` já decide (VPrompt.java:80);
 *  - uma decisão binária pura sem opção de passar (mulligan: "Ficar"/"Novo
 *    sete") cai direto nos dois botões, cada um com o texto que o servidor
 *    mandou para aquela opção — não faz sentido rotular isso "OK"/"Cancel"
 *    genéricos quando o servidor já disse o nome certo;
 *  - o que sobra (mais de duas opções sem carta e sem "passar" — escolher
 *    cor, ordenar bloqueadores) vira lista rolável ACIMA dos botões, nunca
 *    um painel cobrindo a mesa.
 */

import { useEffect, useState } from 'react'
import type { ReactElement } from 'react'
import { clsx } from 'clsx'
import { Botao } from '../../../design/moderno'
import type { ChoiceFrame, ChoiceOption, ObjectId } from '../../../types/protocol'
// Uma definição só de "qual das opções é a oferta de empate", compartilhada
// com o botão do dock (`ForgeMatch`) — duas definições divergiriam na
// primeira mudança de rótulo.
import { opcoesDoPainel, opcoesSemCartaClicavel } from '../../../state/matchStore'
import type { PanelProps, MatchState } from '../types'
import { TextoComSimbolos } from '../../card/TextoComSimbolos'
import { fracaoDoPrazo, rotuloDaPilha, rotuloDoAssento, rotuloDoPrazo } from './textoDoPrompt'
import './panels.css'

/** O modo de combate está aberto (defeito 9) — atacantes/bloqueadores sendo
 *  montados par a par na mesa, não escolhidos de um cardápio de texto. */
export interface EmCombate {
  tipo: 'ataque' | 'bloqueio'
  /** Quantos pares já foram montados — feedback de que o clique "pegou". */
  contagem: number
}

export interface PromptPanelProps extends PanelProps {
  /**
   * O botão "End Turn" está armado, esperando confirmação.
   *
   * Pular o turno inteiro é irreversível dentro daquele turno, então ele pede
   * confirmação — no MESMO botão, como `nav/VoltarAoMenu.tsx` já faz para
   * abandonar o duelo. É o vocabulário de confirmação que a aplicação tem.
   */
  endTurnArmed?: boolean
  /** O modo de pular está ligado: a tela está respondendo "passar" sozinha. */
  skipMode?: boolean
  /**
   * Nome da carta cujo alvo está sendo escolhido agora, ou `null`.
   *
   * Sem isto o modo de alvo é INVISÍVEL: a mesa muda de realce, cliques fora
   * do alvo passam a ser ignorados, e nada na tela diz que existe um modo nem
   * como sair dele. Medido ao vivo em 27/08 — um clique num terreno durante o
   * modo simplesmente não fez nada, e não havia como saber por quê. O Forge
   * escreve a instrução no prompt (`VPrompt.java` via `CPrompt.setMessage`) e
   * troca o rótulo do botão da direita para cancelar.
   */
  alvoDe?: string | null
  /** Sai do modo de alvo sem escolher nada. */
  onCancelarAlvo?: () => void
  /** Pede o fim do turno. Quem arma, confirma e liga o modo é `ForgeMatch` —
   *  uma fonte de verdade para este botão e para o do dock. */
  onRequestEndTurn?: () => void
  /**
   * O modo de combate está aberto (defeito 9) — `null` fora dele.
   *
   * Mesmo tratamento de `alvoDe`: sem isto o jogador clica nas próprias
   * criaturas, a mesa acende, e nada na tela diz que existe um botão de
   * confirmar nem o que ele faz. `contagem === 0` é estado válido — "declarar
   * ZERO atacantes" é uma decisão legítima (CR 508.1d), não um erro.
   */
  emCombate?: EmCombate | null
  /** Manda o `DeclareAttack`/`DeclareBlockFrame` com o que foi montado até agora. */
  onConfirmarCombate?: () => void
  /**
   * Mensagem do último `ServerFrame::Rejected` PARA ESTA pergunta (`ForgeMatch`
   * já filtra por `seq`; ver o comentário em `MatchStore.rejected`). `null`
   * fora dessa situação. Existe porque a recusa silenciosa é o pior resultado
   * possível — o motor sempre mandou o motivo, faltava só mostrá-lo.
   */
  rejeitado?: string | null
  /** Rótulo da barra cinza (VPrompt.java:130). Ver nota acima. */
  title?: string
  /** Rótulo do botão da direita quando ele é a opção de PASSAR a prioridade
   *  (VPrompt.java:80) — "End Turn" quando é sua prioridade, "Cancel" fora
   *  disso. Decidir QUANDO trocar é do chamador (`ForgeMatch`); uma decisão
   *  binária pura (mulligan) ignora este texto e usa o rótulo que o próprio
   *  servidor mandou para a opção, que é mais específico. */
  cancelLabel?: string
  /** A pergunta em aberto, ou `null` sem decisão pendente — os botões ficam
   *  desabilitados: sem `ChoiceFrame` não há `index` nenhum para responder. */
  choice: ChoiceFrame | null
  /** A opção que passa a prioridade, dentro de `choice.options` — `null`
   *  quando esta pergunta não tem uma (mulligan, cor, ordem de bloqueio).
   *  Calculada em `ForgeMatch` (`findPassOption`, `state/matchStore.ts`)
   *  porque é a MESMA opção que o botão "End Turn" do dock usa — duas
   *  contas divergentes aqui seria o clássico bug de duas fontes de verdade. */
  passOption: ChoiceOption | null
  /** Responde a pergunta. `index` é posição em `choice.options`. */
  onAnswer: (index: number) => void
}

function isTyping(target: EventTarget | null): boolean {
  return (
    target instanceof HTMLElement &&
    (target.tagName === 'INPUT' || target.tagName === 'TEXTAREA' || target.isContentEditable)
  )
}

export function PromptPanel({
  match,
  title,
  cancelLabel = 'Cancel',
  choice,
  passOption,
  onAnswer,
  endTurnArmed = false,
  skipMode = false,
  alvoDe = null,
  onCancelarAlvo,
  onRequestEndTurn,
  emCombate = null,
  onConfirmarCombate,
  rejeitado = null,
}: PromptPanelProps): ReactElement {
  // Opções que NÃO são a de passar e NÃO tocam nenhuma carta (objects vazio)
  // — essas duas categorias já têm representação própria (o botão da
  // direita e o realce na carta) e repeti-las aqui seria o mesmo menu
  // aparecendo duas vezes.
  //
  // TERCEIRA categoria com representação própria: propor empate, que mora no
  // botão do dock. Ela precisa sair daqui por um motivo que só apareceu
  // jogando, em 28/08/2026: `okOption` é `panelOptions[0] ?? passOption`, e
  // "Propor empate" é a única opção sem carta que existe em TODA janela de
  // prioridade. Bastou ela entrar na lista para o botão OK deixar de ser
  // "OK" e virar "Propor empate" — o jogador ficou sem o botão de seguir em
  // frente e relatou "não estou conseguindo passar de turno".
  //
  // Não é o mesmo defeito da enumeração no motor, que foi corrigido em
  // `cast.rs` (a ordem) e em `human.rs` (a contagem). Aquilo fazia o motor
  // PERGUNTAR demais; isto faz a tela ESCOLHER errado o que perguntar. Duas
  // camadas, dois consertos, e o segundo só apareceu depois do primeiro.
  // QUARTA categoria com representação própria: conceder, que mora no botão
  // "Concede" do dock e tem canal próprio (`ClientMessage::Concede`). Achado
  // JOGANDO em 30/08/2026, no turno 1 de um Commander: com um terreno em jogo
  // as opções eram passar, ativar o terreno, propor empate e conceder — as
  // três primeiras saíam pelo filtro e sobrava `[Conceder]`, então
  // `okOption` virou "Conceder". O botão grande do prompt, o que o Enter
  // aciona, DESISTIA da partida.
  //
  // É o mesmo defeito da oferta de empate, um ator depois: ela foi filtrada
  // em 28/08 e a concessão passou batido porque vinha atrás dela na
  // enumeração — só assume o posto nas janelas em que o empate não é
  // oferecido.
  // As opções que tocam carta saem do painel porque o realce mora na própria
  // carta — menos quando a carta não está clicável em lugar nenhum. É o caso
  // da zona de comando: sem isto, "Conjurar <comandante>" não tinha gesto
  // nenhum na tela, e o comandante ficava injogável (medido jogando em
  // 30/08/2026, mesa de 4). Elas voltam como botão.
  const zonaDaCarta = (id: ObjectId): string | undefined => match.view?.cards.find((c) => c.id === id)?.zone
  const panelOptions: ChoiceOption[] = opcoesDoPainel(choice, passOption)
  /**
   * Opções órfãs: tocam carta que não está clicável em zona nenhuma (zona de
   * comando, cemitério, exílio).
   *
   * Elas entram na LISTA, nunca em `okOption`. Deixá-las virar o botão grande
   * repetiria exatamente o defeito de "Propor empate" e "Conceder": o jogador
   * aperta Enter esperando seguir em frente e faz outra coisa — aqui, lançaria
   * o comandante sem querer. O botão de avançar tem que continuar avançando.
   */
  const orfas: ChoiceOption[] = opcoesSemCartaClicavel(choice, passOption, zonaDaCarta)

  // Binário puro: exatamente duas opções, nenhuma delas "passar" — cabem
  // inteiras nos dois botões principais (ex.: mulligan "Ficar"/"Mulligar").
  const isBinary = passOption === null && panelOptions.length === 2
  // OK É O BOTÃO DE SEGUIR EM FRENTE.
  //
  // Antes ele era a primeira opção que NÃO fosse passar, e quando a única
  // coisa a fazer era passar ele aparecia DESABILITADO — justamente no momento
  // em que ele mais serve. O jogador acabava usando "End Turn" para avançar de
  // fase, que é outra coisa: End Turn pula o turno inteiro.
  //
  // Agora: havendo uma decisão de verdade em aberto (mulligan, escolher modo),
  // OK é a primeira/afirmativa dela. Não havendo, OK é PASSAR — avança a fase.
  const okOption = panelOptions[0] ?? passOption
  // O botão da direita só é uma segunda opção quando a decisão é binária pura
  // (Ficar/Mulligan). Fora disso ele é "End Turn", que NÃO responde a pergunta:
  // ele liga o modo de pular, via `onRequestEndTurn`.
  const cancelOption = isBinary ? panelOptions[1] : null
  const mostraEndTurn = !isBinary && passOption !== null
  // "Muitas opções" (escolher cor, ordenar bloqueadores): sobra pra lista
  // rolável ACIMA dos botões — nunca um painel cobrindo a mesa.
  const listOptions = !isBinary && panelOptions.length > 1 ? [...panelOptions, ...orfas] : orfas

  // Quando OK é só "passar", ele se chama OK — não "Passar".
  //
  // O rótulo vem do servidor e para toda decisão de verdade ele é melhor que um
  // "OK" genérico ("Ficar com a mão", "Não atacar"). Mas quando a única coisa a
  // fazer é seguir em frente, o nome do botão de seguir em frente é OK: é assim
  // no Forge, e é assim que o jogador se refere a ele.
  const okEhPassar = okOption !== null && okOption.index === passOption?.index
  // Precisam vir ANTES de `okLabel`: `emCombateAtivo` é lido por ele logo
  // abaixo, e `const` não se lê antes da própria declaração (TDZ) — o
  // `tsc -b` (modo build, `npm run build`) pega isto; `tsc --noEmit` sozinho
  // não, porque não checa ordem de inicialização de módulo/bloco do mesmo
  // jeito (ver a nota grande em `tsconfig.app.json` sobre os dois escopos
  // divergirem).
  const escolhendoAlvo = alvoDe !== null
  const emCombateAtivo = emCombate !== null
  // COM ZERO ESCOLHIDOS O BOTÃO MUDA DE NOME, e isso não é capricho.
  //
  // "Confirmar ataque (0)" é a interface pedindo para confirmar uma coisa que
  // não existe. O jogador lê "confirmar ataque", não quer atacar, e conclui
  // que não há saída — foi exatamente o relato de 28/08/2026: *"ficou
  // perguntando para eu confirmar o ataque mas não tem como confirmar ataque,
  // eu não quero atacar"*. O botão funcionava (CR 508.1d, declarar zero é
  // resposta legítima, e `human.rs::esperar_combate_aceita_declarar_zero_atacantes`
  // prova que o servidor aceita); o que estava quebrado era o NOME dele.
  //
  // Com zero, o nome do botão é a ação que ele executa: não atacar.
  const okLabel = emCombateAtivo
    ? emCombate.tipo === 'ataque'
      ? emCombate.contagem === 0
        ? 'Não atacar'
        : `Confirmar ataque (${emCombate.contagem})`
      : emCombate.contagem === 0
        ? 'Não bloquear'
        : `Confirmar bloqueio (${emCombate.contagem})`
    : okEhPassar
      ? 'OK'
      : (okOption?.label ?? 'OK')
  // A opção de passar usa o rótulo Forge (End Turn/Cancel) que `ForgeMatch`
  // decide; qualquer outra decisão binária usa o texto que o servidor mandou
  // para ELA, que é mais específico que um "Cancel" genérico.
  // Escolhendo alvo, o botão da direita é SAÍDA, e vem antes de tudo: enquanto
  // o modo está aberto, "End Turn" seria a pior coisa que o botão poderia
  // fazer — o jogador que clicou na mágica por engano quer voltar, não pular o
  // turno. Mesma decisão do Forge, que troca o rótulo por Cancel durante um
  // `InputSelectTargets`.
  // Em combate o botão da direita não é botão: é o lugar onde a tela diz o que
  // fazer. "Declarando ataque…" descrevia o ESTADO e deixava o jogador sem
  // saber qual é o gesto; desabilitado do lado de um "Confirmar", ele ainda
  // parecia um botão quebrado — o padrão que este projeto passou a caçar.
  // Agora ele diz a AÇÃO que falta.
  const cancelLabelResolved = emCombateAtivo
    ? emCombate.tipo === 'ataque'
      ? 'Clique nas criaturas para atacar'
      : 'Clique nas criaturas para bloquear'
    : escolhendoAlvo
      ? 'Cancelar alvo'
      : cancelOption !== null
        ? cancelOption.label
        : skipMode
          ? 'Pulando… (clique para parar)'
          : endTurnArmed
            ? 'Tem certeza? · clique de novo'
            : cancelLabel

  // Combate: OK sempre disponível — "declarar zero" é resposta legítima
  // (CR 508.1d), não um estado incompleto como o alvo sem escolha ainda.
  const okDisabled = emCombateAtivo ? false : okOption === null || escolhendoAlvo
  // Combate: nenhum botão de saída — a pergunta só fecha respondida (ou pelo
  // cardápio de texto que continua na lista abaixo, ou por "Confirmar").
  const cancelDisabled = emCombateAtivo ? true : !escolhendoAlvo && cancelOption === null && !mostraEndTurn

  function handleOk(): void {
    if (emCombateAtivo) {
      onConfirmarCombate?.()
      return
    }
    // Durante o modo de alvo, OK não responde nada: a resposta é o clique no
    // alvo. Deixá-lo ativo lançaria a mágica na primeira opção da lista, que é
    // um alvo que o jogador não escolheu.
    if (escolhendoAlvo) return
    if (okOption !== null) onAnswer(okOption.index)
  }

  function handleCancel(): void {
    // Combate: o botão da direita fica desabilitado (`cancelDisabled` acima),
    // então isto nunca deveria disparar — sobra só como rede de segurança.
    if (emCombateAtivo) return
    // Escolhendo alvo: sair do modo é a única coisa que este botão faz, e
    // precisa ganhar de todo o resto — inclusive de uma decisão binária que
    // por acaso esteja aberta.
    if (escolhendoAlvo) {
      onCancelarAlvo?.()
      return
    }
    // Decisão binária: o botão da direita é a segunda opção, e responde.
    if (cancelOption !== null) {
      onAnswer(cancelOption.index)
      return
    }
    // Fora disso ele é "End Turn": não responde nada aqui, só pede o modo.
    // Quem arma a confirmação e liga o modo é `ForgeMatch`.
    onRequestEndTurn?.()
  }

  // Atalho de teclado: 1..9 escolhe a opção correspondente na posição em que
  // ela está em `choice.options` — a MESMA posição que o número ao lado de
  // cada botão da lista mostra (herdado do antigo `ChoicePanel`, que já
  // fazia isto para não obrigar o mouse numa pergunta que se repete a
  // partida inteira). Enter confirma o botão OK — que agora é "seguir em
  // frente", então Enter avança a fase quando não há mais nada a fazer.
  //
  // Escape aciona o botão da direita SÓ quando ele é uma segunda opção de
  // verdade (decisão binária, como Ficar/Mulligan). Quando ele é "End Turn",
  // Escape não faz nada de propósito: pular o turno inteiro por tecla, sem
  // querer, é o tipo de acidente que não tem desfazer.
  useEffect(() => {
    function handleKeyDown(event: KeyboardEvent): void {
      if (isTyping(event.target)) return

      if (event.key === 'Escape') {
        // Combate: sem rota de saída por Escape — não há "cancelar" para onde
        // voltar (a pergunta só fecha respondida; ver `cancelDisabled` acima).
        if (emCombateAtivo) return
        if (cancelOption !== null) onAnswer(cancelOption.index)
        return
      }
      if (event.key === 'Enter') {
        // Passa por `handleOk`, não por `onAnswer(okOption.index)` direto:
        // em modo de combate é ELE quem sabe confirmar o plano montado, e
        // fora dele o comportamento é idêntico ao que já era.
        handleOk()
        return
      }
      if (choice === null) return
      const n = Number.parseInt(event.key, 10)
      if (Number.isNaN(n) || n < 1 || n > choice.options.length) return
      event.preventDefault()
      onAnswer(choice.options[n - 1].index)
    }
    window.addEventListener('keydown', handleKeyDown)
    return () => window.removeEventListener('keydown', handleKeyDown)
  }, [choice, okOption, cancelOption, onAnswer, emCombateAtivo, onConfirmarCombate, escolhendoAlvo])

  // Relógio próprio, ancorado no instante em que a pergunta chegou — contar
  // em cima de `timeoutMs` direto daria um relógio que reinicia a cada
  // render. Passado o prazo um bot decide (`crates/mtg-server/src/human.rs`);
  // o jogador precisa ver isso chegando.
  const [remainingMs, setRemainingMs] = useState(0)
  /**
   * O prazo desta pergunta acabou.
   *
   * Estado PRÓPRIO, e não `remainingMs === 0`, por um detalhe que importa:
   * `remainingMs` nasce em 0 e só é preenchido pelo efeito abaixo, então o
   * derivado marcaria "expirado" no primeiro quadro de toda pergunta nova.
   *
   * Serve para parar de oferecer botão que não vale mais. Passado o prazo, a
   * reserva já decidiu no servidor e a pergunta fechou lá; clicar aqui manda
   * uma resposta com `seq` velho, que o motor descarta. Até 28/08/2026 esse
   * descarte era mudo dos dois lados — o servidor agora avisa
   * (`human.rs::avisar_resposta_atrasada`) e a tela agora nem deixa clicar.
   * Foi essa combinação que produziu "cliquei em Confirmar ataque e não
   * aconteceu nada".
   */
  const [expirou, setExpirou] = useState(false)
  useEffect(() => {
    if (choice === null) return
    const fim = Date.now() + choice.timeoutMs
    setRemainingMs(choice.timeoutMs)
    setExpirou(false)
    const id = window.setInterval(() => {
      const resta = Math.max(0, fim - Date.now())
      setRemainingMs(resta)
      if (resta === 0) {
        setExpirou(true)
        window.clearInterval(id)
      }
    }, 250)
    return () => window.clearInterval(id)
  }, [choice])

  const view = match.view
  // "você" no lugar do nome do próprio baralho: é a pergunta que o jogador
  // faz ao olhar o prompt ("é comigo?"), e o desenho aprovado responde assim.
  const priorityName =
    view.priorityPlayer !== null
      ? rotuloDoAssento(view.priorityPlayer, match.localSeat, seatName(match, view.priorityPlayer))
      : '—'
  const activeName = rotuloDoAssento(view.activePlayer, match.localSeat, seatName(match, view.activePlayer))
  const stackLabel = rotuloDaPilha(view.stack.length)
  const apertado = remainingMs > 0 && remainingMs < 15_000
  const fracao = choice === null ? 0 : fracaoDoPrazo(remainingMs, choice.timeoutMs)
  // Pergunta nova: a barra ENCHE de uma vez, sem deslizar do valor da
  // pergunta anterior. Só depois do primeiro tique ela anda (linear, 250 ms
  // por tique, que é o intervalo do relógio — a barra nunca para).
  const barraCheia = choice !== null && remainingMs >= choice.timeoutMs
  // Alvo ou combate ocupam a linha principal; a pergunta do motor desce um
  // degrau na hierarquia. Sem eles, a pergunta É a instrução.
  const temAcao = alvoDe !== null || emCombate !== null
  const classeDaPergunta = temAcao ? 'forgePrompt__pergunta' : 'forgePrompt__instrucao'

  return (
    <div className="forgePanel forgePrompt">
      {/* O PASSO: rótulo pequeno em caixa alta, fora da rolagem. */}
      <p className="forgePrompt__passo">{title ?? view.stepLabel}</p>

      <div className="forgePrompt__body">
        {/* Escolhendo alvo: esta linha é a única coisa na tela que diz que
            existe um modo, o que ele espera e como sair. Sem ela o jogador
            clica numa carta, a mesa muda de realce, e cliques fora do alvo
            somem sem explicação. */}
        {alvoDe !== null ? (
          <p className="forgePrompt__instrucao">
            Escolha o alvo de <strong>{alvoDe}</strong> — Esc cancela
          </p>
        ) : null}
        {/* Combate (defeito 9): mesma razão da linha de alvo acima — sem isto
            a mesa muda de realce e nada explica o que clicar nem onde está o
            botão que confirma. */}
        {emCombate !== null ? (
          <p className="forgePrompt__instrucao">
            {emCombate.tipo === 'ataque'
              ? 'Clique no oponente (ou planeswalker) para escolher o defensor, depois nas suas criaturas — clique de novo desfaz. Shift+clique numa pilha ataca com todas.'
              : 'Clique no atacante, depois nos seus bloqueadores — clique de novo desfaz.'}
          </p>
        ) : null}
        {/* Recusa do motor (defeito 9): antes deste campo o `RejectedFrame`
            chegava e sumia — `isServerFrame` (protocol.ts) nem reconhecia o
            tipo. Clicar OK e nada acontecer, sem dizer por quê, é o pior
            resultado possível. `role="alert"`: quem usa leitor de tela
            também precisa ouvir o motivo. */}
        {rejeitado !== null ? (
          <p className="forgePrompt__recusa" role="alert">
            Recusado: {rejeitado}
          </p>
        ) : null}
        {/* Símbolo no lugar de "{2}{R}", mas sem itálico: aqui parêntese é
            anotação do servidor ("(mana: verde)", "(123)"), não lembrete. */}
        {choice !== null ? (
          <p className={classeDaPergunta}>
            <TextoComSimbolos texto={choice.prompt} lembretes={false} />
          </p>
        ) : view.prompt !== null ? (
          <p className={classeDaPergunta}>
            <TextoComSimbolos texto={view.prompt} lembretes={false} />
          </p>
        ) : null}
        {/* Nome em negrito e colorido — MESMAS cores do campo (dourado = de
            quem é a vez, o contorno do painel; ciano = quem tem a prioridade,
            o ponto no retrato), para que o jogador aprenda o código de cor
            uma vez e o reconheça nos dois lugares. Vez e prioridade continuam
            separadas porque são perguntas diferentes (defeito 6): a vez muda
            uma vez por turno, a prioridade troca a cada ação. Turno e fase
            não se repetem aqui: estão no passo, logo acima. */}
        <p className="forgePrompt__estado">
          <span>
            Prioridade <strong className="forgePrompt__prioridade">{priorityName}</strong>
          </span>
          <span>
            Vez <strong className="forgePrompt__vez">{activeName}</strong>
          </span>
          <span>
            Pilha <strong>{stackLabel}</strong>
          </span>
        </p>
      </div>

      {/* O relógio fica FORA do corpo rolável, e isso não é detalhe de estilo.
          Dentro dele, com a mesa cheia, a linha do prazo caía abaixo da dobra e
          aparecia cortada ao meio na borda de rolagem — um prazo que só se lê
          rolando não serve como prazo. Aqui ele é `flex: none`, encostado nos
          botões, e some junto com a pergunta. A frase do bot fica no `title`
          com folga de tempo e aparece escrita nos últimos 15 s. */}
      {choice !== null ? (
        expirou ? (
          <p className="forgePrompt__aviso">Tempo esgotado — um bot decidiu por você e a partida seguiu</p>
        ) : (
          <>
            <div
              className={clsx('forgePrompt__prazo', apertado && 'forgePrompt__prazo--apertado')}
              title="Sem resposta, um bot decide por você"
            >
              <div className="forgePrompt__barra" aria-hidden="true">
                <span
                  className={clsx('forgePrompt__barraFill', barraCheia && 'forgePrompt__barraFill--instantaneo')}
                  style={{ transform: `scaleX(${fracao})` }}
                />
              </div>
              <p className="forgePrompt__timer">{rotuloDoPrazo(remainingMs)}</p>
            </div>
            {apertado ? (
              <p className="forgePrompt__aviso forgePrompt__aviso--apertado">Sem resposta, um bot decide por você</p>
            ) : null}
          </>
        )
      ) : null}

      {listOptions.length > 0 ? (
        <div className="forgePrompt__optionList" role="menu">
          {listOptions.map((option) => (
            <button
              key={option.index}
              type="button"
              role="menuitem"
              className="forgePrompt__optionBtn"
              onClick={() => onAnswer(option.index)}
            >
              {/* A posição em `choice.options`, não nesta lista filtrada — é
                  essa posição que o atalho de teclado 1..9 usa, e o dígito
                  tem que continuar batendo com ela mesmo com "passar" e as
                  cartas da mão/campo fora daqui. */}
              <span className="forgePrompt__optionNum">
                {choice !== null ? choice.options.indexOf(option) + 1 : ''}
              </span>
              <TextoComSimbolos texto={option.label} lembretes={false} />
            </button>
          ))}
        </div>
      ) : null}

      <div className="forgePrompt__actions">
        <PromptButton
          label={expirou ? "Tempo esgotado" : okLabel}
          tone="primary"
          onClick={handleOk}
          /* `expirou` desliga os dois botoes: passado o prazo a reserva ja
             decidiu no servidor e esta pergunta fechou la. Deixar clicavel
             era prometer uma acao que o motor descarta. */
          disabled={okDisabled || expirou}
        />
        <PromptButton
          label={cancelLabelResolved}
          tone="secondary"
          onClick={handleCancel}
          disabled={cancelDisabled || expirou}
        />
      </div>
    </div>
  )
}

function seatName(match: MatchState, id: number): string {
  return match.seats.find((seat) => seat.id === id)?.name ?? `Player ${id + 1}`
}

/**
 * Os dois botões do prompt são o `Botao` da base: OK em ciano (o primário da
 * mesa, um só) e o da direita em vidro. A pressão é o `scale(0.97)` do CSS da
 * base — antes era um `whileTap` do motion, que rodava pela thread principal
 * no clique mais repetido da partida.
 */
function PromptButton({
  label,
  tone,
  onClick,
  disabled = false,
}: {
  label: string
  tone: 'primary' | 'secondary'
  onClick: () => void
  disabled?: boolean
}): ReactElement {
  return (
    <Botao
      variante={tone === 'primary' ? 'primario' : 'secundario'}
      tamanho="compacto"
      className="forgePrompt__btn"
      onClick={onClick}
      disabled={disabled}
      title={disabled ? 'Nenhuma decisão pendente' : undefined}
    >
      {/* O rótulo pode ser o de uma opção do servidor ("Pagar {2}{R}"). */}
      <TextoComSimbolos texto={label} lembretes={false} />
    </Botao>
  )
}
