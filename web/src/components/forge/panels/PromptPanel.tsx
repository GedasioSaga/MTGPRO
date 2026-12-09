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

import { useEffect, useRef, useState } from 'react'
import type { KeyboardEvent as ReactKeyboardEvent, ReactElement } from 'react'
import { clsx } from 'clsx'
import { Botao } from '../../../design/moderno'
import type { CardView, ChoiceFrame, ChoiceOption, ObjectId } from '../../../types/protocol'
// Uma definição só de "qual das opções é a oferta de empate", compartilhada
// com o botão do dock (`ForgeMatch`) — duas definições divergiriam na
// primeira mudança de rótulo.
import { opcoesDoPainel, opcoesSemCartaClicavel, orfasDuranteOModoDeAlvo } from '../../../state/matchStore'
import type { PanelProps, MatchState } from '../types'
import { TextoComSimbolos } from '../../card/TextoComSimbolos'
import { CardFace } from '../play/CardFace'
import { botoesDaEscolha, contagemDaEscolha, textoDaContagem } from '../input/escolhaMultipla'
import { fracaoDoPrazo, restanteDoPrazo, rotuloDaPilha, rotuloDoAssento, rotuloDoPrazo } from './textoDoPrompt'
import { listaComBusca, resumoDaBusca, textoDoCampo, textoSemResultado } from './buscaDaLista'
import { SELETOR_CAMADA, SELETOR_CONTROLE, acaoDaTecla, atalhosDaLista, criarOrigemDoFoco } from './tecladoDoPrompt'
import { PainelDeDivisao, PainelDeOrdem, PainelDeNumero, PainelDePagamento, PainelDePilhas } from './PerguntaRica'
import type { Ordem } from './perguntasRicas'
import {
  ajustarDivisao,
  cartaDaConfirmacao,
  divisaoInicial,
  ehDivisaoDeMana,
  motivoDaDivisao,
  moverPara,
  moverUmaCasa,
  opcoesDaListaDoPagamento,
  ordemInicial,
  ordemMudou,
  painelDePagamento,
  pedidoDeNumero,
  pilhasDaPergunta,
  respostaDaOrdem,
  respostaDoNumero,
  textoDoPagamento,
  trocarDeGrupo,
  tudoNoAlvo,
} from './perguntasRicas'
import './panels.css'

/** O modo de combate está aberto (defeito 9) — atacantes/bloqueadores sendo
 *  montados par a par na mesa, não escolhidos de um cardápio de texto. */
export interface EmCombate {
  tipo: 'ataque' | 'bloqueio'
  /** Quantos pares já foram montados — feedback de que o clique "pegou". */
  contagem: number
}

/**
 * Pergunta de UMA carta que tira da sua mão (descartar, exilar, pôr no
 * grimório): o clique na carta só marca, e é este botão que responde. `index`
 * `null` = nada marcado ainda (o botão aparece desligado, já com o verbo).
 */
export interface ConfirmarNaMao {
  rotulo: string
  index: number | null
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
  /**
   * O "Concluir" da pergunta de alvo do motor do Forge (alvos opcionais já
   * marcados), ou `null`. Durante o modo de alvo é a ÚNICA coisa que o botão
   * grande faz: antes ele ficava com a primeira opção sem carta, que era
   * "Alvo: você", e o Enter causava dano em você (achado em 12/10/2026).
   */
  okDoAlvo?: ChoiceOption | null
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
  /** Quando `choice` chegou do servidor (`MatchStore.choiceRecebidaEm`). O
   *  relógio conta daqui; `null` (sem a hora) conta da montagem. */
  recebidaEm?: number | null
  /** A opção que passa a prioridade, dentro de `choice.options` — `null`
   *  quando esta pergunta não tem uma (mulligan, cor, ordem de bloqueio).
   *  Calculada em `ForgeMatch` (`findPassOption`, `state/matchStore.ts`)
   *  porque é a MESMA opção que o botão "End Turn" do dock usa — duas
   *  contas divergentes aqui seria o clássico bug de duas fontes de verdade. */
  passOption: ChoiceOption | null
  /** Responde a pergunta. `index` é o `ChoiceOption.index` da opção — não a
   *  posição em `choice.options` (ver `opcaoPeloIndice`). */
  onAnswer: (index: number) => void
  /** Manda a divisão montada no painel (`choice.divide`, motor do Forge). */
  onDivide?: (amounts: readonly number[]) => void
  /** Manda a ordem montada no painel (`choice.order`, motor do Forge). */
  onOrder?: (top: readonly number[], bottom: readonly number[]) => void
  /** Confirma a carta marcada na mão (ver `ConfirmarNaMao`); `null` fora disso. */
  confirmarNaMao?: ConfirmarNaMao | null
}

/**
 * Uma pergunta rica (dividir, reordenar, pagar à mão) toma conta dos dois
 * botões e da lista: o botão grande (e o Enter) confirma a montagem do painel,
 * o da direita volta ao padrão ou cancela. Ver `PerguntaRica.tsx`.
 */
interface ModoRico {
  ok: string
  okDesligado: boolean
  /** Por que o OK está desligado ("falta distribuir 2"), para a dica do botão. */
  okMotivo?: string
  aoOk: () => void
  direita: string
  direitaDesligada: boolean
  aoDireita: () => void
  /** As opções com número de atalho (1..9); vazio quando o painel não tem lista de opções. */
  lista: ChoiceOption[]
  /** O Esc responde esta opção (cancelar o pagamento), ou nada. */
  esc: number | null
}

function isTyping(target: EventTarget | null): boolean {
  return (
    target instanceof HTMLElement &&
    (target.tagName === 'INPUT' || target.tagName === 'TEXTAREA' || target.isContentEditable)
  )
}

function estaEmControle(target: EventTarget | null): boolean {
  return target instanceof Element && target.closest(SELETOR_CONTROLE) !== null
}

export function PromptPanel({
  match,
  title,
  cancelLabel = 'Cancel',
  choice,
  recebidaEm = null,
  passOption,
  onAnswer,
  endTurnArmed = false,
  skipMode = false,
  alvoDe = null,
  onCancelarAlvo,
  okDoAlvo = null,
  onRequestEndTurn,
  emCombate = null,
  onConfirmarCombate,
  rejeitado = null,
  onDivide,
  onOrder,
  onFocus,
  confirmarNaMao = null,
}: PromptPanelProps): ReactElement {
  // Perguntas ricas do motor do Forge (Fase 3). O que o jogador monta vale só
  // para a pergunta em que foi montado (`seq`): pergunta nova começa do padrão.
  const [divisaoMontada, setDivisaoMontada] = useState<{ seq: number; q: number[] } | null>(null)
  const [ordemMontada, setOrdemMontada] = useState<{ seq: number; o: Ordem } | null>(null)
  // Mandada e sem resposta ainda: o botão não manda duas vezes. Uma recusa
  // (`rejeitado`) devolve o botão — a pergunta continua aberta.
  const [enviadaSeq, setEnviadaSeq] = useState<number | null>(null)
  // O que foi digitado no campo da lista longa (`buscaDaLista.ts`). Vale só
  // para a pergunta em que foi digitado: um termo que sobrasse da anterior
  // faria o Enter da próxima escolher sem o jogador ter lido.
  const [busca, setBusca] = useState<{ seq: number; termo: string } | null>(null)
  const listaRef = useRef<HTMLDivElement>(null)
  const pedidoDivisao = choice?.divide ?? null
  const pedidoOrdem = choice?.order ?? null
  const quantias =
    choice === null || pedidoDivisao === null
      ? null
      : divisaoMontada?.seq === choice.seq
        ? divisaoMontada.q
        : divisaoInicial(pedidoDivisao)
  const ordem =
    choice === null || pedidoOrdem === null
      ? null
      : ordemMontada?.seq === choice.seq
        ? ordemMontada.o
        : ordemInicial(pedidoOrdem)
  const pagamento = choice !== null && choice.mana !== undefined ? painelDePagamento(choice, choice.mana) : null
  const aguardando = choice !== null && enviadaSeq === choice.seq && rejeitado === null
  const cartaDaMesa = (id: ObjectId): CardView | null => match.view?.cards.find((c) => c.id === id) ?? null
  // Pilhas do Fact or Fiction: a marcada vale só na pergunta em que foi marcada.
  const [pilhaMarcada, setPilhaMarcada] = useState<{ seq: number; index: number } | null>(null)
  const pilhas = pilhasDaPergunta(choice, cartaDaMesa)
  // Sim/não sobre uma carta ("Colocar X no topo do grimório ou no cemitério?"):
  // a imagem dela embaixo do texto, que o nome sozinho não diz o que a carta faz.
  const cartaConfirmada = cartaDaConfirmacao(choice, cartaDaMesa)
  const indiceDaMarcada = choice !== null && pilhaMarcada?.seq === choice.seq ? pilhaMarcada.index : null
  // X de faixa larga: o texto do campo vale só na pergunta em que foi digitado.
  const [numeroDigitado, setNumeroDigitado] = useState<{ seq: number; texto: string } | null>(null)
  const pedidoNumero = pedidoDeNumero(choice)
  const textoDoNumero = choice !== null && numeroDigitado?.seq === choice.seq ? numeroDigitado.texto : ''
  const respostaNumero = choice !== null && pedidoNumero !== null ? respostaDoNumero(choice, textoDoNumero) : null
  const rico: ModoRico | null = (() => {
    if (choice === null) return null
    if (pedidoNumero !== null && respostaNumero !== null) {
      const { indice, motivo } = respostaNumero
      return {
        ok: indice === null ? 'Confirmar' : `Confirmar ${pedidoNumero.min + indice}`,
        okDesligado: indice === null,
        okMotivo: motivo ?? undefined,
        aoOk: () => {
          if (indice !== null) onAnswer(indice)
        },
        direita: `Mínimo (${pedidoNumero.min})`,
        direitaDesligada: false,
        aoDireita: () => onAnswer(0),
        lista: [],
        esc: null,
      }
    }
    if (pilhas !== null) {
      const marcada = pilhas.find((p) => p.opcao.index === indiceDaMarcada) ?? null
      return {
        ok: marcada === null ? 'Escolha uma pilha' : `Escolher ${marcada.titulo}`,
        okDesligado: marcada === null,
        okMotivo: marcada === null ? 'Clique numa das pilhas' : undefined,
        aoOk: () => {
          if (marcada !== null) onAnswer(marcada.opcao.index)
        },
        direita: 'Desmarcar',
        direitaDesligada: marcada === null,
        aoDireita: () => setPilhaMarcada(null),
        lista: pilhas.map((p) => p.opcao),
        esc: null,
      }
    }
    if (pedidoDivisao !== null && quantias !== null) {
      const padrao = divisaoInicial(pedidoDivisao)
      const motivo = motivoDaDivisao(pedidoDivisao, quantias)
      const deMana = ehDivisaoDeMana(pedidoDivisao)
      return {
        ok: aguardando ? 'Enviando…' : deMana ? 'Confirmar cores' : 'Confirmar divisão',
        okDesligado: aguardando || motivo !== null,
        okMotivo: motivo === null ? undefined : motivo.charAt(0).toUpperCase() + motivo.slice(1),
        aoOk: () => {
          setEnviadaSeq(choice.seq)
          onDivide?.(quantias)
        },
        // Volta as quantias à divisão inicial; quem confirma é o OK. Na de
        // mana a inicial é vazia (`divisaoInicial`), então o botão limpa.
        direita: deMana ? 'Limpar' : 'Distribuição padrão',
        direitaDesligada: quantias.every((q, i) => q === padrao[i]),
        aoDireita: () => setDivisaoMontada(null),
        lista: [],
        esc: null,
      }
    }
    if (pedidoOrdem !== null && ordem !== null) {
      const { top, bottom } = respostaDaOrdem(ordem)
      return {
        ok: aguardando ? 'Enviando…' : 'Confirmar ordem',
        okDesligado: aguardando,
        aoOk: () => {
          setEnviadaSeq(choice.seq)
          onOrder?.(top, bottom)
        },
        direita: 'Ordem original',
        direitaDesligada: !ordemMudou(pedidoOrdem, ordem),
        aoDireita: () => setOrdemMontada(null),
        lista: [],
        esc: null,
      }
    }
    if (pagamento !== null) {
      const { auto, cancelar } = pagamento
      return {
        ok: auto?.label ?? 'Pague pelas fontes',
        okDesligado: auto === null,
        aoOk: () => {
          if (auto !== null) onAnswer(auto.index)
        },
        direita: cancelar?.label ?? 'Cancelar',
        direitaDesligada: cancelar === null,
        aoDireita: () => {
          if (cancelar !== null) onAnswer(cancelar.index)
        },
        lista: opcoesDaListaDoPagamento(pagamento),
        esc: cancelar?.index ?? null,
      }
    }
    return null
  })()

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
  // 30/08/2026, mesa de 4). Elas voltam como botão. Também voltam, já em
  // `panelOptions`, os modos de uma mesma carta (`opcoesDoPainel`).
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
  // No modo de alvo, alvo de jogador já é o retrato aceso — não vira botão de novo.
  const todasAsOrfas: ChoiceOption[] = opcoesSemCartaClicavel(choice, passOption, zonaDaCarta)
  const orfas: ChoiceOption[] = alvoDe !== null ? orfasDuranteOModoDeAlvo(todasAsOrfas) : todasAsOrfas

  // Escolher várias (pickMany com a faixa do frame, ou com "Concluir"): o
  // botão grande é o "Concluir" e só acende com o mínimo alcançado — antes ele
  // era a primeira opção sem carta, que podia ser um item da lista ou
  // "Escolher automaticamente". "Cancelar" vai ao da direita; o resto, à
  // lista. Só fora dos modos que já mandam nos botões (pergunta rica, alvo,
  // combate, carta que sai da mão).
  const escolha =
    rico === null && alvoDe === null && emCombate === null && confirmarNaMao === null
      ? botoesDaEscolha(choice, panelOptions)
      : null

  // Binário puro: exatamente duas opções, nenhuma delas "passar" — cabem
  // inteiras nos dois botões principais (ex.: mulligan "Ficar"/"Mulligar").
  const isBinary = escolha === null && passOption === null && panelOptions.length === 2
  // OK É O BOTÃO DE SEGUIR EM FRENTE.
  //
  // Antes ele era a primeira opção que NÃO fosse passar, e quando a única
  // coisa a fazer era passar ele aparecia DESABILITADO — justamente no momento
  // em que ele mais serve. O jogador acabava usando "End Turn" para avançar de
  // fase, que é outra coisa: End Turn pula o turno inteiro.
  //
  // O botão da direita só é uma segunda opção quando a decisão é binária pura
  // (Ficar/Mulligan). Fora disso ele é "End Turn", que NÃO responde a pergunta:
  // ele liga o modo de pular, via `onRequestEndTurn`.
  const cancelOption = escolha !== null ? escolha.cancelar : isBinary ? panelOptions[1] : null
  const mostraEndTurn = cancelOption === null && !isBinary && passOption !== null
  // "Muitas opções" (escolher cor, ordenar bloqueadores): sobra pra lista
  // rolável ACIMA dos botões — nunca um painel cobrindo a mesa.
  const listaComum =
    escolha !== null
      ? [...escolha.lista, ...orfas]
      : !isBinary && panelOptions.length > 1
        ? [...panelOptions, ...orfas]
        : orfas
  // Lista longa (nomear carta, tipo de criatura, busca no grimório): campo de
  // busca e no máximo 50 botões, em vez de milhares (`buscaDaLista.ts`).
  const termo = choice !== null && busca !== null && busca.seq === choice.seq ? busca.termo : ''
  // Agora: havendo uma decisão de verdade em aberto (mulligan, escolher modo),
  // OK é a primeira/afirmativa dela. Não havendo, OK é PASSAR — avança a fase.
  const okDeSempre = panelOptions[0] ?? passOption
  // Filtrando a lista longa de uma pergunta sem "passar", OK é o primeiro
  // resultado: com o termo digitado, o botão grande dizendo a primeira opção da
  // lista INTEIRA ("Abandon Hope") confirmaria uma carta que nem está na tela.
  // Com o campo vazio ele continua como sempre foi. O de sempre que mora fora
  // da lista ("Nenhum" do tutor opcional) vai para as saídas fixas dela.
  const buscaTrocaOOk = escolha === null && passOption === null
  const listaLonga = listaComBusca(listaComum, termo, buscaTrocaOOk ? okDeSempre : null)
  const comBusca = rico === null && listaLonga.comBusca
  const filtrando = comBusca && termo.trim() !== ''
  // O primeiro resultado: o que o Enter no campo escolhe, no topo da lista.
  const primeiroResultado = filtrando ? (listaLonga.resultados[0] ?? null) : null
  // Pergunta rica: a lista é a do painel dela (no pagamento, as fontes), ou nenhuma.
  const listOptions = rico !== null ? rico.lista : listaLonga.mostradas
  const okDaBusca = filtrando && buscaTrocaOOk
  const okOption = okDaBusca ? primeiroResultado : okDeSempre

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
  // Uma carta que sai da mão: o botão grande é o que confirma a marcada, em
  // vermelho, com o verbo e o nome ("Descartar Swiftfoot Boots").
  const naMao = rico === null && !emCombateAtivo && !escolhendoAlvo ? confirmarNaMao : null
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
  const okLabel = rico !== null
    ? rico.ok
    : emCombateAtivo
    ? emCombate.tipo === 'ataque'
      ? emCombate.contagem === 0
        ? 'Não atacar'
        : `Confirmar ataque (${emCombate.contagem})`
      : emCombate.contagem === 0
        ? 'Não bloquear'
        : `Confirmar bloqueio (${emCombate.contagem})`
    : escolhendoAlvo
      ? (okDoAlvo?.label ?? 'OK')
      : naMao !== null
        ? naMao.rotulo
        : escolha !== null
          ? escolha.rotulo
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
  const cancelLabelResolved = rico !== null
    ? rico.direita
    : emCombateAtivo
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
  // Escolhendo alvo, só o "Concluir" do Forge (`okDoAlvo`) é OK: a resposta é
  // o clique no alvo, e a primeira opção da lista seria um alvo não escolhido.
  const okDisabled =
    rico !== null
      ? rico.okDesligado
      : emCombateAtivo
        ? false
        : escolhendoAlvo
          ? okDoAlvo === null
          : naMao !== null
            ? naMao.index === null
            : escolha !== null
              ? escolha.ok === null
              : okOption === null
  // Combate: nenhum botão de saída — a pergunta só fecha respondida (ou pelo
  // cardápio de texto que continua na lista abaixo, ou por "Confirmar").
  const cancelDisabled =
    rico !== null
      ? rico.direitaDesligada
      : emCombateAtivo
        ? true
        : !escolhendoAlvo && cancelOption === null && !mostraEndTurn

  function handleOk(): void {
    if (rico !== null) {
      if (!rico.okDesligado) rico.aoOk()
      return
    }
    if (emCombateAtivo) {
      onConfirmarCombate?.()
      return
    }
    // Durante o modo de alvo, OK não responde nada: a resposta é o clique no
    // alvo. Deixá-lo ativo lançaria a mágica na primeira opção da lista, que é
    // um alvo que o jogador não escolheu. A exceção é o "Concluir" da pergunta
    // de alvo do Forge, que fecha a escolha com os alvos já marcados.
    if (escolhendoAlvo) {
      if (okDoAlvo !== null) onAnswer(okDoAlvo.index)
      return
    }
    if (naMao !== null) {
      if (naMao.index !== null) onAnswer(naMao.index)
      return
    }
    if (escolha !== null) {
      if (escolha.ok !== null) onAnswer(escolha.ok.index)
      return
    }
    if (okOption !== null) onAnswer(okOption.index)
  }

  function handleCancel(): void {
    if (rico !== null) {
      if (!rico.direitaDesligada) rico.aoDireita()
      return
    }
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

  // Relógio próprio, ancorado no instante em que a pergunta CHEGOU do
  // servidor (`recebidaEm`), não no em que apareceu aqui — ela espera a fila
  // de eventos drenar, e o prazo do servidor já corria (`restanteDoPrazo`).
  // Contar em cima de `timeoutMs` direto daria um relógio que reinicia a cada
  // render. Passado o prazo o servidor aplica a jogada neutra
  // (`crates/mtg-server/src/human.rs`); o jogador precisa ver isso chegando.
  const [remainingMs, setRemainingMs] = useState(0)
  // Pergunta nova: a barra salta para o valor dela sem deslizar do valor da
  // pergunta anterior. Só depois do primeiro tique ela anda. Antes isto era
  // "a barra está cheia", que deixou de valer quando o relógio passou a contar
  // da chegada — revelada tarde, a pergunta já nasce com a barra abaixo do topo.
  const [saltoInicial, setSaltoInicial] = useState(true)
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
    const chegada = recebidaEm ?? Date.now()
    const restaAgora = restanteDoPrazo(chegada, choice.timeoutMs, Date.now())
    setRemainingMs(restaAgora)
    setSaltoInicial(true)
    setExpirou(restaAgora === 0)
    if (restaAgora === 0) return
    const id = window.setInterval(() => {
      const resta = restanteDoPrazo(chegada, choice.timeoutMs, Date.now())
      setRemainingMs(resta)
      setSaltoInicial(false)
      if (resta === 0) {
        setExpirou(true)
        window.clearInterval(id)
      }
    }, 250)
    return () => window.clearInterval(id)
  }, [choice, recebidaEm])

  // Teclado: 1..9 escolhe a opção da LISTA com aquele número, Enter é o OK
  // ("seguir em frente": avança a fase quando não há mais nada a fazer) e Esc
  // é o botão da direita SÓ numa decisão binária (Ficar/Novo sete) — como End
  // Turn ele não faz nada de propósito: pular o turno por tecla, sem querer, é
  // o tipo de acidente que não tem desfazer. Quando cada tecla vale está em
  // `tecladoDoPrompt.ts`, com os achados que mudaram as regras.
  const atalhos = atalhosDaLista(listOptions)
  const origemDoFoco = useRef(criarOrigemDoFoco())
  // O ouvinte é registrado uma vez e lê sempre o render mais recente por aqui
  // — senão teria de ser religado a cada render, porque `handleOk` é novo a
  // cada um.
  const aoTeclarRef = useRef<(event: KeyboardEvent) => void>(() => {})
  useEffect(() => {
    aoTeclarRef.current = (event) => {
      const acao = acaoDaTecla(
        {
          tecla: event.key,
          repetida: event.repeat,
          compondo: event.isComposing,
          modificador: event.ctrlKey || event.altKey || event.metaKey,
          tratado: event.defaultPrevented,
          digitando: isTyping(event.target),
          controleComFocoDeTeclado: estaEmControle(event.target) && origemDoFoco.current.focoPorTeclado(),
          camadaAberta: document.querySelector(SELETOR_CAMADA) !== null,
        },
        {
          emCombate: emCombateAtivo,
          escolhendoAlvo,
          prazoEsgotado: expirou,
          okDisponivel: !okDisabled,
          indiceDoEsc: rico !== null ? rico.esc : cancelOption === null ? null : cancelOption.index,
          atalhos,
        },
      )
      if (acao === null) return
      // A tecla é da mesa. O chip de fase ou a carta que ficou com o foco do
      // clique não agem também: sem isto, Enter alternava o chip de novo E
      // dava OK.
      event.preventDefault()
      event.stopPropagation()
      if (acao.tipo === 'ok') handleOk()
      else onAnswer(acao.index)
    }
  })
  useEffect(() => {
    const origem = origemDoFoco.current
    const aoTeclar = (event: KeyboardEvent): void => {
      origem.teclou()
      aoTeclarRef.current(event)
    }
    const aoApontar = (): void => origem.apontou()
    const aoFocar = (): void => origem.focou()
    // Em CAPTURA, antes de qualquer outro ouvinte: a decisão precisa ver a
    // mesa como estava quando a tecla desceu. Na fase de bolha, um modal que
    // fechasse com o mesmo Esc já teria saído do DOM (o React aplica a
    // mudança entre um ouvinte e outro), e o Esc responderia o mulligan.
    window.addEventListener('keydown', aoTeclar, true)
    window.addEventListener('pointerdown', aoApontar, true)
    window.addEventListener('focusin', aoFocar, true)
    return () => {
      window.removeEventListener('keydown', aoTeclar, true)
      window.removeEventListener('pointerdown', aoApontar, true)
      window.removeEventListener('focusin', aoFocar, true)
    }
  }, [])

  // O teclado do campo da lista longa. O ouvinte da mesa acima ignora tecla
  // em campo de texto (`digitando`), então o Enter e as setas daqui são só daqui.
  function aoTeclarNaBusca(event: ReactKeyboardEvent<HTMLInputElement>): void {
    if (event.key === 'ArrowDown') {
      // Desce para a lista: dali Tab e Enter seguem como em qualquer botão.
      const primeiroBotao = listaRef.current === null ? null : listaRef.current.querySelector('button')
      if (primeiroBotao !== null) {
        event.preventDefault()
        primeiroBotao.focus()
      }
      return
    }
    if (event.key !== 'Enter' || event.repeat || event.nativeEvent.isComposing || expirou) return
    event.preventDefault()
    // Sem termo, Enter é o OK de sempre (o mesmo do ouvinte da mesa); com
    // termo, é o primeiro resultado — numa de várias, marca e segue digitando.
    if (!filtrando) {
      if (!okDisabled) handleOk()
      return
    }
    if (primeiroResultado !== null) onAnswer(primeiroResultado.index)
  }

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
  // Pergunta nova: a barra SALTA para o valor dela, sem deslizar do valor da
  // pergunta anterior. Só depois do primeiro tique ela anda (linear, 250 ms
  // por tique, que é o intervalo do relógio — a barra nunca para).
  const barraSalta = choice !== null && saltoInicial
  // Alvo ou combate ocupam a linha principal; a pergunta do motor desce um
  // degrau na hierarquia. Sem eles, a pergunta É a instrução.
  const temAcao = alvoDe !== null || emCombate !== null
  const classeDaPergunta = temAcao ? 'forgePrompt__pergunta' : 'forgePrompt__instrucao'
  const contagem = contagemDaEscolha(choice)
  // Lista longa: o que ficou de fora vai no FIM da lista, onde o olho procura
  // "e o resto?". Como linha fixa sob o campo, ela empurrava a pergunta para
  // fora de uma célula de ~200 px (medido no `?fixture=nomearCarta`).
  const semResultado = filtrando && listaLonga.casaram === 0
  const notaDaLista = semResultado
    ? textoSemResultado(termo)
    : comBusca && listaLonga.casaram > listaLonga.resultados.length
      ? resumoDaBusca(listaLonga, termo)
      : null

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
            {/* No pagamento, sem o "(não paga: ...)" que a ponte cola no texto:
                o painel já lista cada fonte indisponível com o motivo. */}
            <TextoComSimbolos
              texto={choice.mana !== undefined ? textoDoPagamento(choice.prompt, choice.mana) : choice.prompt}
              lembretes={false}
            />
          </p>
        ) : view.prompt !== null ? (
          <p className={classeDaPergunta}>
            <TextoComSimbolos texto={view.prompt} lembretes={false} />
          </p>
        ) : null}
        {/* A carta da pergunta de sim/não, inteira e pequena: o nome no texto
            não diz o que ela faz. Passar o mouse (ou clicar, ou Enter no
            teclado) leva a carta para o painel da imagem, onde dá para ler.
            Rola junto com o corpo: o prazo e os botões ficam sempre à vista. */}
        {cartaConfirmada !== null && !expirou ? (
          <button
            type="button"
            className="forgePrompt__carta"
            aria-label={`Ver ${cartaConfirmada.name ?? 'a carta'} no painel da carta`}
            onMouseEnter={() => onFocus(cartaConfirmada)}
            onClick={() => onFocus(cartaConfirmada)}
          >
            <CardFace card={cartaConfirmada} size="small" fill detailOnHover={false} />
          </button>
        ) : null}
        {/* Seleção de várias (alvos, escolher da lista, descartar): quantas já
            foram, de quantas quando o texto diz. O que está escolhido aparece
            marcado na própria carta (`CardFace`, selo ciano). */}
        {contagem !== null ? (
          <p className="forgePrompt__contagem" aria-live="polite">
            {textoDaContagem(contagem)}
          </p>
        ) : null}
        {/* Uma carta sai da mão: diz que o clique só marca, e onde confirmar. */}
        {naMao !== null ? (
          <p className="forgePrompt__mao" aria-live="polite">
            {naMao.index === null
              ? 'Clique na carta da mão que vai sair. O clique só marca.'
              : 'Marcada. Confirme no botão vermelho, ou clique em outra carta para trocar.'}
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
                  className={clsx('forgePrompt__barraFill', barraSalta && 'forgePrompt__barraFill--instantaneo')}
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

      {/* Pergunta rica (motor do Forge, Fase 3): o painel dela no lugar da lista. */}
      {rico !== null && choice !== null && !expirou ? (
        <div className="forgePrompt__rico">
          {pedidoDivisao !== null && quantias !== null ? (
            <PainelDeDivisao
              pedido={pedidoDivisao}
              quantias={quantias}
              cartaDe={cartaDaMesa}
              onAjustar={(alvo, delta) =>
                setDivisaoMontada({ seq: choice.seq, q: ajustarDivisao(pedidoDivisao, quantias, alvo, delta) })
              }
              onTudo={(alvo) => setDivisaoMontada({ seq: choice.seq, q: tudoNoAlvo(pedidoDivisao, quantias, alvo) })}
              onFocus={onFocus}
            />
          ) : pedidoOrdem !== null && ordem !== null ? (
            <PainelDeOrdem
              pedido={pedidoOrdem}
              ordem={ordem}
              onMover={(de, delta) =>
                setOrdemMontada({ seq: choice.seq, o: moverUmaCasa(ordem, de, delta, pedidoOrdem.mode === 'topBottom') })
              }
              onSoltar={(de, para) =>
                setOrdemMontada({ seq: choice.seq, o: moverPara(ordem, de, para, pedidoOrdem.mode === 'topBottom') })
              }
              onTrocarGrupo={(de) => setOrdemMontada({ seq: choice.seq, o: trocarDeGrupo(ordem, de) })}
              onFocus={onFocus}
            />
          ) : pedidoNumero !== null && respostaNumero !== null ? (
            <PainelDeNumero
              key={choice.seq}
              pedido={pedidoNumero}
              texto={textoDoNumero}
              motivo={respostaNumero.motivo}
              onTexto={(texto) => setNumeroDigitado({ seq: choice.seq, texto })}
              onConfirmar={() => {
                if (respostaNumero.indice !== null) onAnswer(respostaNumero.indice)
              }}
            />
          ) : pilhas !== null ? (
            <PainelDePilhas
              pilhas={pilhas}
              marcada={indiceDaMarcada}
              onMarcar={(o) => setPilhaMarcada({ seq: choice.seq, index: o.index })}
              onFocus={onFocus}
            />
          ) : pagamento !== null ? (
            <PainelDePagamento
              pagamento={pagamento}
              atalhoDe={(index) => {
                const i = atalhos.indexOf(index)
                return i < 0 ? null : i + 1
              }}
              onPagar={(o) => onAnswer(o.index)}
              cartaDe={cartaDaMesa}
              onFocus={onFocus}
            />
          ) : null}
        </div>
      ) : null}

      {/* Lista longa: o campo vem antes dela, fora da rolagem. A chave é a
          pergunta: pergunta nova monta um campo novo, que pega o foco. */}
      {comBusca && choice !== null ? (
        <CampoDaBusca
          key={choice.seq}
          termo={termo}
          total={listaLonga.total}
          anuncio={resumoDaBusca(listaLonga, termo) ?? (semResultado ? textoSemResultado(termo) : '')}
          desligado={expirou}
          onMudar={(novo) => {
            setBusca({ seq: choice.seq, termo: novo })
            // Resultado novo começa do topo, não de onde a lista anterior parou.
            if (listaRef.current !== null) listaRef.current.scrollTop = 0
          }}
          onTeclar={aoTeclarNaBusca}
        />
      ) : null}

      {rico === null && (listOptions.length > 0 || notaDaLista !== null) ? (
        <div
          ref={listaRef}
          className={clsx('forgePrompt__optionList', comBusca && 'forgePrompt__optionList--busca')}
          role="menu"
        >
          {listOptions.map((option, i) => (
            <button
              key={option.index}
              type="button"
              role="menuitem"
              className="forgePrompt__optionBtn"
              onClick={() => onAnswer(option.index)}
            >
              {/* A posição NESTA lista, que é a tecla que a escolhe (1..9).
                  Era a posição em `choice.options`, e a tecla seguia ela: o
                  `3` podia responder "Conceder", que nem aparece aqui. Da
                  décima em diante não há tecla, então não há número. */}
              <span className="forgePrompt__optionNum">{i < atalhos.length ? i + 1 : ''}</span>
              <TextoComSimbolos texto={option.label} lembretes={false} />
            </button>
          ))}
          {/* Fora da árvore de acessibilidade: quem usa leitor de tela ouve o
              mesmo pela região viva do campo, e o menu só tem itens. */}
          {notaDaLista !== null ? (
            <p className="forgePrompt__optionNota" aria-hidden="true">
              {notaDaLista}
            </p>
          ) : null}
        </div>
      ) : null}

      <div className="forgePrompt__actions">
        <PromptButton
          label={expirou ? "Tempo esgotado" : okLabel}
          tone={naMao !== null ? 'perigo' : 'primary'}
          motivo={
            naMao !== null && naMao.index === null
              ? 'Clique numa carta da mão para marcar'
              : okDaBusca && okOption === null
                ? textoSemResultado(termo)
                : (escolha?.motivo ?? rico?.okMotivo ?? undefined)
          }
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

/**
 * O campo da lista longa (`buscaDaLista.ts`). Pega o foco ao montar, uma vez
 * por pergunta (o `key` é o `seq`), menos quando o jogador já digita em outro
 * campo ou há uma camada aberta por cima da mesa: aí o foco é de quem está lá.
 * Filtrar não anima: é ação de teclado, repetida a cada letra.
 */
function CampoDaBusca({
  termo,
  total,
  anuncio,
  desligado,
  onMudar,
  onTeclar,
}: {
  termo: string
  /** Quantas opções a lista tem, para o texto do campo vazio. */
  total: number
  /** Para o leitor de tela: "Mostrando 50 de 4.873", "3 encontradas",
   *  "Nenhuma opção com…", ou vazio. Na tela, isso está no fim da lista. */
  anuncio: string
  desligado: boolean
  onMudar: (termo: string) => void
  onTeclar: (event: ReactKeyboardEvent<HTMLInputElement>) => void
}): ReactElement {
  const campoRef = useRef<HTMLInputElement>(null)
  useEffect(() => {
    const campo = campoRef.current
    if (campo === null) return
    if (isTyping(document.activeElement) || document.querySelector(SELETOR_CAMADA) !== null) return
    campo.focus({ preventScroll: true })
  }, [])
  return (
    <div className="forgePrompt__busca">
      <input
        ref={campoRef}
        type="search"
        value={termo}
        onChange={(event) => onMudar(event.target.value)}
        onKeyDown={onTeclar}
        disabled={desligado}
        placeholder={textoDoCampo(total)}
        aria-label="Filtrar as opções da pergunta"
        autoComplete="off"
        spellCheck={false}
        className="mod-campo forgePrompt__buscaCampo"
      />
      {/* Sempre montado, mesmo vazio: região viva que só aparece junto com o
          texto nem sempre é lida pelo leitor de tela. */}
      <p className="sr-only" aria-live="polite">
        {anuncio}
      </p>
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
  motivo,
}: {
  label: string
  tone: 'primary' | 'secondary' | 'perigo'
  onClick: () => void
  disabled?: boolean
  /** Por que está desligado, quando não é "nada pendente". */
  motivo?: string
}): ReactElement {
  return (
    <Botao
      variante={tone === 'primary' ? 'primario' : tone === 'perigo' ? 'perigo' : 'secundario'}
      tamanho="compacto"
      className="forgePrompt__btn"
      onClick={onClick}
      disabled={disabled}
      title={disabled ? (motivo ?? 'Nenhuma decisão pendente') : undefined}
    >
      {/* O rótulo pode ser o de uma opção do servidor ("Pagar {2}{R}"). */}
      <TextoComSimbolos texto={label} lembretes={false} />
    </Botao>
  )
}
