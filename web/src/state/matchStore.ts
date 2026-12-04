import { create } from 'zustand'
import { MatchSocket } from '../net/matchSocket'
import { MATCH_SOCKET_URL } from '../net/api'
import { registrarFimDePartida } from '../components/profile/historico'
import { esquecerMesa } from '../components/forge/matchState'
import { preCarregarImpressas } from '../components/card/cardImage'
import { criarPartida } from './partida'
import type {
  CardView,
  ChoiceFrame,
  ChoiceOption,
  Defender,
  Engine,
  GameView,
  MatchEvent,
  ObjectId,
  Outcome,
  PlayerId,
  SeatFrame,
  Step,
} from '../types/protocol'

/**
 * `lost` = a conexão caiu depois de a partida começar (primeiro frame do
 * servidor, que no MTGPRO vem antes do `init`). A partida morreu junto
 * (o servidor amarra a mesa ao socket) e não há reconexão: a mesa mostra
 * "conexão perdida" e oferece voltar ao menu (`MatchSocket`, achado R1).
 */
export type ConnectionState = 'idle' | 'connecting' | 'live' | 'done' | 'error' | 'lost'

/**
 * A mesa pedida pela tela de abertura: de dois a quatro assentos e o formato
 * em que eles jogam. Substituiu o par `(deckA, deckB)` — o duelo virou o caso
 * de dois assentos, e não uma forma própria.
 */
export interface TableSetup {
  format: string
  seats: readonly SeatFrame[]
  seed: number
  speed: number
  /**
   * Qual motor joga. Obrigatório aqui, embora opcional no fio: quem monta a
   * mesa decide sempre, e "Jogar de novo" (`FimDePartida.tsx`) reenvia o
   * mesmo motor junto com o resto da mesa.
   */
  engine: Engine
}

export interface MatchStore {
  view: GameView | null
  cards: Record<ObjectId, CardView>
  playerNames: string[]
  seed: number | null
  /**
   * A mesa que originou esta partida, guardada até o fim dela. É o que o
   * histórico grava e o que uma repetição precisaria reenviar — o `done` do
   * motor traz só o desfecho, e desfecho sem mesa não reproduz nada.
   */
  setup: TableSetup | null
  connection: ConnectionState
  /** Verdadeiro quando o replay de demonstração assumiu no lugar do servidor. */
  offline: boolean
  error: string | null
  playing: boolean
  /**
   * A reprodução pode pausar e andar evento a evento. Falso com você na mesa:
   * o servidor ignora `pause` quando há humano (`routes.rs`,
   * `reproducao_pode_pausar`), porque o prazo da sua pergunta corre lá
   * enquanto a tela estaria parada. O dock apaga os dois botões.
   */
  podePausar: boolean
  speed: number
  currentEvent: MatchEvent | null
  eventQueue: MatchEvent[]
  outcome: Outcome
  turnsPlayed: number
  durationMs: number
  /**
   * A pergunta em aberto para o assento humano, ou `null`.
   *
   * So aparece depois que a fila de eventos esvazia: o motor manda o `choice`
   * logo atras dos eventos que o antecedem, e revelar antes faria voce decidir
   * sem ter visto o que aconteceu. Ver `revelarEscolha`.
   */
  choice: ChoiceFrame | null
  /**
   * Quando `choice` CHEGOU do servidor (ms, `Date.now()`), não quando foi
   * revelada. O prazo de `timeoutMs` corre no servidor desde o envio; contar
   * da revelação dava ao jogador um relógio mais folgado que o de verdade —
   * a reserva decidia com a tela ainda mostrando tempo. `null` sem pergunta.
   */
  choiceRecebidaEm: number | null
  /**
   * Um `DeclareAttack`/`DeclareBlock` foi recusado pela validação do motor —
   * a pergunta (`seq`) continua a mesma, só a tentativa falhou. `null` fora
   * dessa situação. Quem lê precisa comparar `rejected.seq` com `choice.seq`:
   * uma pergunta NOVA torna a recusa da pergunta ANTERIOR obsoleta, e não há
   * um evento explícito de "limpar" — a comparação de `seq` já resolve isso
   * sem precisar lembrar de zerar o campo em todo caminho que troca `choice`.
   */
  rejected: { seq: number; message: string } | null
  /**
   * O último `ServerFrame::Notice` — um recado sem pergunta nem erro (hoje só
   * o aviso de mana perdida em silêncio, `human.rs::avisar_mana_perdida_em_silencio`).
   * `id` é um contador local (não vem do servidor) para quem exibe saber que
   * é um recado NOVO mesmo que o texto se repita.
   */
  notice: { message: string; id: number } | null
  /**
   * As cartas reveladas ou olhadas (`NoticeFrame.cards`: Dark Confidant,
   * Telepathy), em fila: cada revelação fica na tela até o jogador fechar
   * (`dispensarRevelacao`). No recado de 6 s só cabiam os nomes, e ele sumia
   * antes de dar para ler a carta. `id` é contador local, como o de `notice`.
   */
  revelacoes: { id: number; message: string; cards: CardView[] }[]
  /**
   * "Nada a fazer, passando": o motor passou a prioridade do jogador sozinho
   * porque ele não tinha jogada, e o passo andou sem pergunta (regra em
   * `avisoDePasse.ts`). Um de cada vez — o novo troca o anterior —, e `id`
   * (contador local) diz que é um aviso NOVO, para o relógio de esconder
   * reiniciar.
   */
  avisoDePasse: { id: number } | null

  start: (setup: TableSetup) => void
  /**
   * Divisão de uma quantia (`choice.divide`, motor do Forge): uma quantia por
   * alvo, na ordem de `choice.divide.targets`. Como `declareAttack`, não fecha
   * a pergunta — o servidor pode recusar (`rejected`) com o motivo.
   */
  divide: (amounts: readonly number[]) => void
  /**
   * Uma ordem montada na mesa (`choice.order`): índices de
   * `choice.order.items`, cada grupo de cima para baixo. Mesma regra de `divide`.
   */
  order: (top: readonly number[], bottom: readonly number[]) => void
  /**
   * Responde a pergunta em aberto. `index` é o `ChoiceOption.index` da opção
   * escolhida — a posição da AÇÃO na lista do motor, que NÃO é a posição em
   * `choice.options`: o servidor dobra opções de rótulo igual
   * (`human.rs::dobrar_opcoes`) e a lista que chega tem buracos. Para achar a
   * opção por este número, `opcaoPeloIndice`.
   *
   * Se a resposta não sair (socket caído), a pergunta FICA e a conexão vira
   * `lost` — antes ela sumia da tela como se tivesse sido respondida.
   */
  answerChoice: (index: number) => void
  /**
   * Ataque montado par a par pelo cliente (defeito 9), fora do cardápio
   * enumerado de `choice.options`. Ao contrário de `answerChoice`, a
   * aceitação NÃO é garantida — o servidor pode responder `rejected` (mesmo
   * `seq`, pergunta continua aberta) em vez de avançar. Por isso este método
   * NÃO fecha `choice` nem liga `playing` otimisticamente: quem fecha a
   * pergunta é sempre um frame do servidor (`events`/`choice` novo).
   */
  declareAttack: (assignments: readonly (readonly [ObjectId, Defender])[]) => void
  /** Bloqueio montado par a par — mesma regra de confiança zero de `declareAttack`. */
  declareBlock: (assignments: readonly (readonly [ObjectId, ObjectId])[]) => void
  /**
   * Arma ou desarma uma parada persistente num passo (defeito 11). `seat` é
   * sempre o assento humano — o servidor recusa qualquer outro com
   * `ServerFrame::Error`, que ENCERRA a conexão (`handleStatus`/`case
   * 'error'` abaixo fecha o socket), então quem chama precisa mandar o
   * assento certo. Não responde pergunta nenhuma: é pedido de estado.
   */
  armStop: (seat: PlayerId, step: Step, armed: boolean) => void
  /**
   * Desiste da partida (defeito "concede-nao-concede",
   * `docs/partidas/interface.md`, achado 3). `seat` é sempre o assento
   * humano, mesma regra de `armStop` — o servidor recusa qualquer outro.
   * Não fecha `choice` nem espera resposta: like `armStop`, é encaminhado
   * ao assento humano (`Resposta::Conceder`, `human.rs`) para valer assim
   * que o motor perguntar algo a este jogador de novo, com ou sem pergunta
   * na tela agora.
   */
  concede: (seat: PlayerId) => void
  /**
   * A divisão do dano de combate montada no painel (`DivisaoDeDanoPanel`),
   * para a pergunta `divideCombatDamage` em aberto. Mesma regra de
   * `declareAttack`: pode voltar `rejected` (pergunta continua aberta), então
   * não fecha `choice` — quem fecha é o próximo frame do servidor.
   */
  assignCombatDamage: (assignments: readonly (readonly [ObjectId, number])[], toDefender: number) => void
  /** Dispensa o recado atual. Quem mostra chama isto ao fechar (clique ou
   *  temporizador) — o servidor não espera resposta nenhuma para `Notice`. */
  dismissNotice: () => void
  /** Fecha a revelação mais antiga da fila; a próxima, se houver, aparece. */
  dispensarRevelacao: () => void
  /** Esconde o "Nada a fazer, passando" (quem mostra chama no fim do relógio). */
  dispensarAvisoDePasse: () => void
  pause: () => void
  resume: () => void
  setSpeed: (speed: number) => void
  step: () => void
  teardown: () => void
}

/** Reexportado: o dock (`DockPanel.tsx#speedCycle`) importa daqui. */
export { MAX_SPEED } from './partida'

/**
 * A store da partida no app: a lógica de `partida.ts` ligada ao transporte de
 * verdade, ao histórico e ao cache da mesa. Separado para a lógica poder ser
 * testada no `node --test` sem nenhum dos três.
 */
export const useMatchStore = create<MatchStore>(
  criarPartida({
    abrirConexao: (ouvintes) => new MatchSocket({ url: MATCH_SOCKET_URL, ...ouvintes }),
    registrarFim: (fim) => {
      registrarFimDePartida(fim)
    },
    esquecerMesa,
    agora: () => Date.now(),
    aoReceberQuadro: preCarregarImpressas,
  }),
)

// ---------------------------------------------------------------------------
// Ligação entre a pergunta e a mão
// ---------------------------------------------------------------------------

/**
 * Cruza `choice.options` com os ids da mão de quem decide.
 *
 * Uma opção de `PlayLand`/`CastSpell` chega com `objects: [idDaCartaNaMao]` —
 * um objeto só (`human.rs::objetos_de`). É essa forma que distingue "ação da
 * carta" de ação de campo (`ActivateAbility` aponta pra um permanente já em
 * jogo, `Attack`/`Block` apontam pra criaturas): não é rótulo que se lê, é
 * `objects.length === 1` mais aquele objeto estar na mão.
 *
 * Uma carta pode aparecer em MAIS de uma opção — dois alvos legais para o
 * mesmo feitiço, por exemplo. Por isso o valor é a lista inteira, não um
 * índice: quem desempata é quem clica, não um palpite desta função. Opção com
 * dois ou mais objetos (descarte em bloco, por exemplo) fica de fora do mapa
 * de propósito — ligar um clique a UM objeto quando a ação mexe em vários
 * seria a tela inventando qual dos dois foi o clicado.
 */
export function linkChoiceToHand(
  choice: ChoiceFrame | null,
  handIds: readonly ObjectId[],
): Map<ObjectId, ChoiceOption[]> {
  const links = new Map<ObjectId, ChoiceOption[]>()
  if (choice === null || handIds.length === 0) return links
  const inHand = new Set(handIds)
  for (const option of choice.options) {
    if (option.objects.length !== 1) continue
    const [object] = option.objects
    if (!inHand.has(object)) continue
    const existing = links.get(object)
    if (existing !== undefined) existing.push(option)
    else links.set(object, [option])
  }
  return links
}


/**
 * O cardapio do painel de prompt vive em cardapioDoPrompt.ts: e logica pura,
 * sem socket, e precisava sair daqui para poder ser testada — este modulo
 * importa o WebSocket, e o carregador de teste do Node nao resolve isso.
 * Reexportado para nao mexer em quem ja importava daqui.
 */
export {
  findPassOption,
  findOfferDrawOption,
  opcaoPeloIndice,
  findConcedeOption,
  opcoesDoPainel,
  temJogadaReal,
  autoPassDeveSegurar,
  passeAutomatico,
  atacantesElegiveis,
  opcoesSemCartaClicavel,
  orfasDuranteOModoDeAlvo,
  participantesDoBloqueio,
} from './cardapioDoPrompt'
