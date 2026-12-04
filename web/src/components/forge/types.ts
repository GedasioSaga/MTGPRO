/**
 * O contrato entre as peças da tela de partida.
 *
 * Existe porque as peças foram construídas em paralelo, e sem um contrato
 * escrito antes cada uma teria inventado o próprio formato de "carta
 * posicionada" ou de "assento". Aqui cada tipo é declarado uma vez; quem
 * constrói uma peça lê este arquivo e não precisa ler as outras peças.
 *
 * Regra que vale para tudo abaixo: geometria em PIXEL já resolvido, nunca em
 * fração. O dock resolve fração para pixel uma vez, no topo, e daí para baixo
 * todo mundo recebe número absoluto. Fração que vaza para dentro do campo é
 * como o Forge original acumula erro de arredondamento entre células vizinhas
 * (o `Math.round` de `SResizingUtil.java:153-158` existe por isso).
 */

import type { ReactNode } from 'react'
import type { CardView, GameView, ObjectId, PlayerId } from '../../types/protocol'
import type { DocId } from './layout'

/** Retângulo em pixels, canto superior esquerdo mais tamanho. */
export interface Rect {
  x: number
  y: number
  w: number
  h: number
}

/**
 * Uma carta já posicionada pelo empacotador do campo.
 *
 * `PlayArea` devolve isto; quem desenha só aplica. A separação existe para que
 * o algoritmo de empacotamento — que é a parte difícil e a parte testável —
 * seja função pura de (cartas, área) para (posições), sem React no meio.
 */
export interface PlacedCard {
  card: CardView
  rect: Rect
  /** Profundidade dentro da pilha; 0 é a carta da frente. */
  stackIndex: number
  /** Quantas cartas a pilha tem no total, incluindo as escondidas. */
  stackSize: number
  /** Ids de toda a pilha, a da frente primeiro — o Shift+clique de ataque age sobre todos. */
  stackIds: readonly ObjectId[]
  /**
   * Escondida atrás da última carta visível porque a pilha passou de
   * `maxStackDepth` (`PlayArea.java:549-558`). Continua na lista para que a
   * contagem exibida no distintivo esteja certa.
   */
  hidden: boolean
  /**
   * Ordem de pintura dentro do campo (o `z-index` da vaga): maior fica na
   * frente. Sempre >= 1. Numa pilha comum é `stackSize - stackIndex`; num
   * hospedeiro com anexos, o hospedeiro fica acima de todos eles e o anexo
   * mais próximo dele acima do seguinte (a escada).
   */
  camada: number
  /**
   * Hospedeiro a que esta carta está presa no desenho (equipamento, aura,
   * fortificação com `attachedTo` apontando para uma carta DESTE campo).
   * `null` para carta com vaga própria — inclusive anexo cujo hospedeiro não
   * está neste campo (de outro jogador, ou fora do campo de batalha): esse
   * cai de volta para carta solta, nunca some.
   */
  hospedeiro: CardView | null
}

/** O que o empacotador precisa saber para resolver o campo. */
export interface PlayAreaInput {
  cards: CardView[]
  /** Área útil, já descontada a barra de abas e as alças de redimensionamento. */
  width: number
  height: number
  /**
   * Campo espelhado — o do oponente, no topo da tela.
   *
   * Muda a ORDEM das faixas: espelhado desenha terreno, ficha e criatura de
   * cima para baixo; não espelhado desenha criatura, ficha e terreno
   * (`PlayArea.java:592-604`). O efeito é que as criaturas dos dois lados ficam
   * de frente uma para a outra, no meio da tela, que é onde o combate acontece.
   */
  mirror: boolean
  /** `FPref.UI_MAX_STACK_DEPTH`, já limitado a [1,10]. */
  maxStackDepth: number
  /** Agrupamento de permanentes idênticos: o `FPref.UI_GROUP_PERMANENTS`. */
  grouping: CardGrouping
  /**
   * O canto que nenhuma carta pode ocupar: colado à direita, em cima (ou
   * embaixo, espelhado). É onde `Field.tsx` mostra o comandante, os selos e o
   * dano de comandante, e o comandante é botão: carta debaixo dele não recebia
   * o clique. Ausente ou `null` = sem canto.
   */
  canto?: CantoReservado | null
}

/** Tamanho do canto reservado, em pixel, medido a partir da borda da área. */
export interface CantoReservado {
  largura: number
  altura: number
}

/**
 * Os quatro modos de `FPref.UI_GROUP_PERMANENTS`.
 *
 * Terreno e ficha empilham sempre; o que este ajuste controla é se criatura e
 * as demais permanentes também empilham (`PlayArea.java:144-158,366-379`).
 */
export type CardGrouping = 'none' | 'stack' | 'group_creatures' | 'group_all'

export interface PlayAreaResult {
  placed: PlacedCard[]
  /** A largura que a busca binária escolheu; a altura sai da proporção. */
  cardWidth: number
  /** Altura total ocupada. Maior que `height` quando o campo precisa rolar. */
  contentHeight: number
}

/**
 * Um assento da mesa, já resolvido a partir do `GameView`.
 *
 * O `GameView` guarda tudo em listas indexadas por `PlayerId`
 * (`battlefield: ObjectId[][]`, `hands`, `graveyards`...). Resolver isso uma
 * vez, no topo, evita que cada painel refaça a mesma indexação — e evita o bug
 * de um painel indexar por posição na lista e outro por `id`, que são a mesma
 * coisa até alguém perder o jogo e sair da mesa.
 */
export interface Seat {
  id: PlayerId
  name: string
  life: number
  poison: number
  isActive: boolean
  hasPriority: boolean
  hasLost: boolean
  /** Assento do jogador que este cliente controla. */
  isLocal: boolean
  handCount: number
  libraryCount: number
  graveyardCount: number
  exileCount: number
  /**
   * Cartas DE VERDADE na zona de comando — comandante e afins. As cartas de
   * efeito que o Forge guarda ali (Monarca, Iniciativa, emblemas, "Keyword
   * Effects"...) não contam: viram `selosDeComando` ou ficam de fora.
   */
  commandCount: number
  /** Os comandantes que estão na zona de comando agora; o imposto vem em `commanderTax`. */
  comandantesNoComando: CardView[]
  /**
   * Nome do comandante deste jogador, o primeiro que a mesa viu. Fica mesmo
   * depois que ele sai da zona de comando; `null` sem comandante (Duelo).
   * É a arte do retrato de quem não escolheu um (`avatar/useRetratoDoJogador.ts`).
   */
  comandante: string | null
  /** Monarca, Iniciativa, masmorra, Bênção da Cidade e emblemas deste jogador (`zonaDeComando.ts`). */
  selosDeComando: readonly SeloDeComando[]
  /** WUBRG mais incolor, na ordem de `COLOR_ORDER`. */
  manaPool: readonly [number, number, number, number, number, number]
  battlefield: CardView[]
  hand: CardView[]
  /**
   * Auras presas a ESTE jogador (maldições), de qualquer campo da mesa. A carta
   * segue no campo de quem lançou; o canto do assento mostra a pílula (`estadoNaMesa.ts`).
   */
  maldicoes: CardView[]
  /**
   * CR 903.10a — dano de combate que ESTE jogador já recebeu de cada
   * comandante, só os que passaram de zero, do maior para o menor. Vem do
   * `PlayerView.commanderDamage` dos dois motores.
   */
  commanderDamage: readonly DanoDeComandante[]
  /**
   * Marcadores do jogador com valor, menos o veneno (que já tem a gota na barra
   * de vida): energia, experiência, rad, ingresso (`infoDaCarta.ts`).
   */
  marcadores: readonly MarcadorDoJogador[]
}

/** Um marcador do jogador: o nome do Forge, o rótulo da mesa e quantos. */
export interface MarcadorDoJogador {
  chave: string
  rotulo: string
  valor: number
}

/**
 * Um estado do jogador que o motor guarda como carta de efeito na zona de
 * comando (`Seat.selosDeComando`). A mesa desenha selo, não carta: ninguém
 * precisa ver a "carta" do Monarca, precisa ver QUEM é o Monarca.
 */
export type SeloDeComando =
  | { tipo: 'monarca' }
  | { tipo: 'iniciativa' }
  | { tipo: 'bencao' }
  /** A masmorra em que o jogador está (`Undercity` vem com a Iniciativa). */
  | { tipo: 'masmorra'; nome: string }
  /** Emblemas de mesmo nome viram um selo só, com a quantidade. `nome` sem o "Emblem — ". */
  | { tipo: 'emblema'; nome: string | null; quantos: number }

/** Dano de combate recebido de um comandante (`Seat.commanderDamage`). */
export interface DanoDeComandante {
  /** O objeto do comandante que causou. */
  fonte: ObjectId
  /** Nome da carta; `null` se a mesa nunca o viu (a ponte não deixou ver). */
  nome: string | null
  /** O assento dono do comandante, quando a carta está no `view`. */
  dono: PlayerId | null
  dano: number
}

/**
 * O estado que a tela inteira lê. Montado uma vez por render do topo.
 *
 * NÃO carrega a carta em foco — essa mora em `focusStore.ts`, fora daqui, de
 * propósito. Ela morou aqui até esta troca ficar de identidade a cada hover
 * (`ForgeMatch.tsx` guardava `focused` em `useState` e recompunha `match` com
 * `buildMatchState`), e `match` é prop de TODOS os painéis, do dock, dos
 * campos e da mão: um `MatchState` que muda de identidade a cada hover
 * re-renderiza a tela inteira para atualizar só dois painéis. Ver
 * `focusStore.ts` para o porquê e para quem lê `focused` hoje.
 */
export interface MatchState {
  view: GameView
  seats: Seat[]
  byId: Record<ObjectId, CardView>
  /** Assento local; 0 enquanto o servidor não disser outra coisa. */
  localSeat: PlayerId
}

/** Toda peça de painel recebe isto e nada mais. */
export interface PanelProps {
  match: MatchState
  /**
   * Muda a carta em foco. Hover em qualquer carta da tela chama isto.
   *
   * Vem de `focusStore.ts` (`setFocus`), não de `useState` — tem identidade
   * ESTÁVEL entre renders, o que é o que permite `Hand`/`StackPanel`/
   * `LogPanel` reaproveitar a mesma função sem invalidar memoização.
   */
  onFocus: (card: CardView | null) => void
}

/** O que o dock precisa para desenhar o conteúdo de uma aba. */
export interface DockRenderer {
  (id: DocId, area: { w: number; h: number }): ReactNode
}

/**
 * As doze fases da trilha vertical, na ordem de
 * `toolbox/special/PhaseIndicator.java:22-33`.
 *
 * Os rótulos são de duas letras porque a faixa tem 5% da largura do campo
 * (`VField.java:169`) e não cabe mais que isso. Não são abreviações inventadas:
 * são as do Forge, e quem joga Forge as lê sem pensar.
 *
 * Começa no Upkeep, como no Forge: no Untap ninguém recebe prioridade. Até
 * 11/10/2026 a trilha começava no Untap e ficava deslocada uma casa — o Draw
 * não tinha degrau e nada acendia nele.
 */
export const PHASE_TRACK = [
  { key: 'Upkeep', label: 'UP' },
  { key: 'Draw', label: 'DR' },
  { key: 'PrecombatMain', label: 'M1' },
  { key: 'BeginCombat', label: 'BC' },
  { key: 'DeclareAttackers', label: 'DA' },
  { key: 'DeclareBlockers', label: 'DB' },
  { key: 'FirstStrikeDamage', label: 'FS' },
  { key: 'CombatDamage', label: 'CD' },
  { key: 'EndCombat', label: 'EC' },
  { key: 'PostcombatMain', label: 'M2' },
  { key: 'End', label: 'ET' },
  { key: 'Cleanup', label: 'CL' },
] as const

/**
 * O estado visual de um degrau da trilha.
 *
 * Quatro estados, não dois, e é isso que dá a leitura instantânea de turno no
 * Forge: o preenchimento diz se a fase é a de AGORA, e a tinta diz se o
 * jogador armou uma parada nela. Os quatro visuais estão em `field.css`
 * (`.forge-phase-chip--*`); as cores medidas do original, em `SKIN.PHASE_*`.
 */
export type PhaseChipState =
  | 'active-enabled'
  | 'active-disabled'
  | 'inactive-enabled'
  | 'inactive-disabled'
