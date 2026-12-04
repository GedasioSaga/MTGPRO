/**
 * Espelho TypeScript de `crates/mtg-core/src/view.rs`, `event.rs`, `card.rs`.
 *
 * Convenções de serialização que o motor usa e que este arquivo reproduz:
 * - structs anotadas com `rename_all = "camelCase"` (View*, GameView) → camelCase;
 * - `CardDef` NÃO tem `rename_all`, então chega em snake_case (ver `card.rs`);
 * - enum sem payload → string ("Untap"); enum com payload → objeto ({"Player": 0});
 * - `MatchEvent` é tag interna `type`, com o NOME DA VARIANTE em camelCase
 *   (os campos continuam com o nome Rust — todos são de uma palavra só).
 */

export type ObjectId = number
export type PlayerId = number

// ---------------------------------------------------------------------------
// Zonas, passos e fases
// ---------------------------------------------------------------------------

export type ZoneKind =
  | 'Library'
  | 'Hand'
  | 'Battlefield'
  | 'Graveyard'
  | 'Stack'
  | 'Exile'
  | 'Command'

export type Phase =
  | 'Beginning'
  | 'PrecombatMain'
  | 'Combat'
  | 'PostcombatMain'
  | 'Ending'

export type Step =
  | 'Untap'
  | 'Upkeep'
  | 'Draw'
  | 'PrecombatMain'
  | 'BeginCombat'
  | 'DeclareAttackers'
  | 'DeclareBlockers'
  | 'FirstStrikeDamage'
  | 'CombatDamage'
  | 'EndCombat'
  | 'PostcombatMain'
  | 'End'
  | 'Cleanup'

/** Mesma ordem de `Step::SEQUENCE`. */
export const STEP_SEQUENCE: readonly Step[] = [
  'Untap',
  'Upkeep',
  'Draw',
  'PrecombatMain',
  'BeginCombat',
  'DeclareAttackers',
  'DeclareBlockers',
  'FirstStrikeDamage',
  'CombatDamage',
  'EndCombat',
  'PostcombatMain',
  'End',
  'Cleanup',
]

export const STEP_LABEL: Readonly<Record<Step, string>> = {
  Untap: 'Untap',
  Upkeep: 'Upkeep',
  Draw: 'Draw',
  PrecombatMain: 'Main 1',
  BeginCombat: 'Begin Combat',
  DeclareAttackers: 'Declare Attackers',
  DeclareBlockers: 'Declare Blockers',
  FirstStrikeDamage: 'First Strike Damage',
  CombatDamage: 'Combat Damage',
  EndCombat: 'End Combat',
  PostcombatMain: 'Main 2',
  End: 'End Step',
  Cleanup: 'Cleanup',
}

/** Rótulo curto o bastante para caber na trilha de fases. */
export const STEP_SHORT_LABEL: Readonly<Record<Step, string>> = {
  Untap: 'UNTAP',
  Upkeep: 'UPKEEP',
  Draw: 'DRAW',
  PrecombatMain: 'MAIN 1',
  BeginCombat: 'COMBAT',
  DeclareAttackers: 'ATTACK',
  DeclareBlockers: 'BLOCK',
  FirstStrikeDamage: '1ST DMG',
  CombatDamage: 'DAMAGE',
  EndCombat: 'END CMB',
  PostcombatMain: 'MAIN 2',
  End: 'END',
  Cleanup: 'CLEANUP',
}

export const PHASE_OF_STEP: Readonly<Record<Step, Phase>> = {
  Untap: 'Beginning',
  Upkeep: 'Beginning',
  Draw: 'Beginning',
  PrecombatMain: 'PrecombatMain',
  BeginCombat: 'Combat',
  DeclareAttackers: 'Combat',
  DeclareBlockers: 'Combat',
  FirstStrikeDamage: 'Combat',
  CombatDamage: 'Combat',
  EndCombat: 'Combat',
  PostcombatMain: 'PostcombatMain',
  End: 'Ending',
  Cleanup: 'Ending',
}

export const PHASE_LABEL: Readonly<Record<Phase, string>> = {
  Beginning: 'Beginning',
  PrecombatMain: 'Main Phase',
  Combat: 'Combat',
  PostcombatMain: 'Second Main',
  Ending: 'Ending',
}

// ---------------------------------------------------------------------------
// Enums com payload
// ---------------------------------------------------------------------------

/** `Defender` (CR 506.2) — enum externamente marcado. */
export type Defender =
  | { Player: PlayerId }
  | { Planeswalker: ObjectId }
  | { Battle: ObjectId }

export function defenderPlayer(d: Defender): PlayerId | null {
  return 'Player' in d ? d.Player : null
}

export function defenderObject(d: Defender): ObjectId | null {
  if ('Planeswalker' in d) return d.Planeswalker
  if ('Battle' in d) return d.Battle
  return null
}

/** `GameOutcome`. `Ongoing`/`Draw` são unit; `Winner` carrega o jogador. */
export type Outcome = 'Ongoing' | 'Draw' | { Winner: PlayerId }

export function outcomeWinner(o: Outcome): PlayerId | null {
  return typeof o === 'object' ? o.Winner : null
}

export function isGameOver(o: Outcome): boolean {
  return o !== 'Ongoing'
}

export type LossReason =
  | 'ZeroLife'
  | 'DrewFromEmptyLibrary'
  | 'PoisonCounters'
  | 'Effect'
  | 'Concede'

// ---------------------------------------------------------------------------
// Cores e mana
// ---------------------------------------------------------------------------

export type Color = 'White' | 'Blue' | 'Black' | 'Red' | 'Green'

/** Ordem WUBRG de `Color::ALL`; o índice é o bit em `ColorSet`. */
export const COLOR_ORDER: readonly Color[] = [
  'White',
  'Blue',
  'Black',
  'Red',
  'Green',
]

/** `ColorSet` é `#[serde(transparent)]` sobre `u8`: chega como bitmask. */
export type ColorSet = number

export function colorsOf(mask: ColorSet): Color[] {
  return COLOR_ORDER.filter((_, i) => (mask & (1 << i)) !== 0)
}

export type ManaSymbol =
  | 'Colorless'
  | 'Snow'
  | 'X'
  | { Generic: number }
  | { Colored: Color }
  | { Hybrid: [Color, Color] }
  | { MonoHybrid: Color }
  | { Phyrexian: Color }
  /** {G/W/P} — híbrido phyrexiano (CR 107.4f): qualquer das duas cores ou 2
   *  vidas. Ordem impressa (`mtg-core/src/mana.rs`, `HybridPhyrexian`). */
  | { HybridPhyrexian: [Color, Color] }

/** `ManaCost` é transparente sobre `Vec<ManaSymbol>`. */
export type ManaCost = ManaSymbol[]

export interface ManaPool {
  /** WUBRG, mesma ordem de `COLOR_ORDER`. */
  colored: [number, number, number, number, number]
  colorless: number
}

export function manaPoolTotal(pool: ManaPool): number {
  return pool.colored.reduce((a, b) => a + b, 0) + pool.colorless
}

// ---------------------------------------------------------------------------
// Tipos de carta
// ---------------------------------------------------------------------------

export type CardType =
  | 'Artifact'
  | 'Battle'
  | 'Creature'
  | 'Enchantment'
  | 'Instant'
  | 'Land'
  | 'Planeswalker'
  | 'Sorcery'
  | 'Kindred'

export type Supertype = 'Basic' | 'Legendary' | 'Snow' | 'World'

export interface TypeLine {
  supertypes: Supertype[]
  types: CardType[]
  subtypes: string[]
}

export type Rarity = 'Common' | 'Uncommon' | 'Rare' | 'Mythic' | 'Special'

// ---------------------------------------------------------------------------
// Projeção para a UI
// ---------------------------------------------------------------------------

export interface CardView {
  id: ObjectId
  /** `null` quando a carta está oculta para o observador. */
  name: string | null
  manaCost: string | null
  manaValue: number
  typeLine: string | null
  oracleText: string | null
  flavorText: string | null
  colors: ColorSet
  power: number | null
  toughness: number | null
  basePower: number | null
  baseToughness: number | null
  loyalty: number | null
  damage: number
  tapped: boolean
  faceDown: boolean
  summoningSick: boolean
  attacking: Defender | null
  blocking: ObjectId[]
  blockedBy: ObjectId[]
  counters: [string, number][]
  keywords: string[]
  attachedTo: ObjectId | null
  attachments: ObjectId[]
  isToken: boolean
  controller: PlayerId
  owner: PlayerId
  zone: ZoneKind
  artKey: string | null
  rarity: string | null
  setCode: string | null
  isLegalTarget: boolean
  isActionable: boolean
  /** CR 903.3 — verdadeiro em qualquer zona quando é o comandante do dono. */
  isCommander: boolean
  /** CR 903.8 — {2} a mais por lançamento anterior. `null` fora de Commander. */
  commanderTax: number | null
  /**
   * CR 702.26 — permanente em fase: segue em `battlefield`, mas conta como
   * inexistente até voltar. Opcional: servidor antigo não manda.
   */
  phasedOut?: boolean
  /**
   * Jogador a que esta aura (maldição) está presa; `attachedTo` só cobre
   * hospedeiro carta. Opcional: servidor antigo não manda.
   */
  enchantedPlayer?: PlayerId | null
  /**
   * A outra face de carta de duas faces (transformável, modal, meld), se o
   * observador vê a carta. Opcional: servidor antigo não manda.
   */
  otherFace?: FaceView | null
  /** CR 712 — transformável com o verso para cima (modal não conta). Opcional. */
  transformed?: boolean
  /**
   * Face real de carta virada para baixo que o observador pode olhar (o dono
   * do morph). Opcional: servidor antigo não manda.
   */
  realFace?: FaceView | null
  /** Carta que exilou esta (Oblivion Ring, Hostage Taker), enquanto segue no exílio. Opcional. */
  exiledWith?: ObjectId | null
  /** Tipo escolhido ao entrar (Vanquisher's Banner, Herald's Horn). Opcional. */
  chosenType?: string | null
  /** Cores escolhidas ao entrar, em inglês minúsculo como o Forge ("green"). Opcional. */
  chosenColors?: string[]
  /** Nomes de carta escolhidos (Pithing Needle). Opcional. */
  namedCards?: string[]
  /** Jogador escolhido ao entrar (Stuffy Doll). Opcional. */
  chosenPlayer?: PlayerId | null
}

/** Uma face que não está para cima (`mtg_core::view::FaceView`). */
export interface FaceView {
  name: string | null
  manaCost: string | null
  typeLine: string | null
  oracleText: string | null
  colors: ColorSet
  power: number | null
  toughness: number | null
  loyalty: number | null
  artKey: string | null
}

export interface PlayerView {
  id: PlayerId
  name: string
  life: number
  poison: number
  /**
   * Todos os marcadores do jogador por nome (veneno, energia, experiência,
   * rad, ticket); `poison` segue à parte. Opcional: servidor antigo não manda.
   */
  counters?: [string, number][]
  manaPool: ManaPool
  handCount: number
  libraryCount: number
  graveyardCount: number
  exileCount: number
  landsPlayedThisTurn: number
  maxLandsPerTurn: number
  hasLost: boolean
  isActive: boolean
  hasPriority: boolean
  /** CR 903.10 — dano de combate já recebido de cada comandante, por objeto-fonte. */
  commanderDamage: [ObjectId, number][]
}

export interface StackItemView {
  id: ObjectId
  name: string
  text: string
  controller: PlayerId
  targets: ObjectId[]
  targetPlayers: PlayerId[]
  isAbility: boolean
  sourceCard: ObjectId
  artKey: string | null
}

export interface GameView {
  turn: number
  step: Step
  stepLabel: string
  phase: Phase
  activePlayer: PlayerId
  priorityPlayer: PlayerId | null
  outcome: Outcome
  players: PlayerView[]
  cards: CardView[]
  /** Indexado por `PlayerId`. */
  battlefield: ObjectId[][]
  hands: ObjectId[][]
  graveyards: ObjectId[][]
  exiles: ObjectId[][]
  /** CR 903.6 — zona de comando, por jogador. Zona pública. */
  command: ObjectId[][]
  stack: StackItemView[]
  prompt: string | null
  logTail: string[]
}

// ---------------------------------------------------------------------------
// Eventos de animação
// ---------------------------------------------------------------------------

export type MatchEvent =
  | { type: 'turnStart'; turn: number; player: PlayerId }
  | { type: 'stepChange'; step: Step; label: string }
  | {
      type: 'cardMoved'
      card: ObjectId
      from: ZoneKind
      to: ZoneKind
      owner: PlayerId
      reveal: boolean
    }
  | { type: 'cardDrawn'; card: ObjectId; player: PlayerId }
  | { type: 'spellCast'; card: ObjectId; player: PlayerId; targets: ObjectId[] }
  | { type: 'spellResolved'; card: ObjectId }
  | { type: 'spellCountered'; card: ObjectId }
  | { type: 'abilityTriggered'; source: ObjectId; text: string }
  | { type: 'tapped'; card: ObjectId }
  | { type: 'untapped'; card: ObjectId }
  | { type: 'attackersDeclared'; attackers: [ObjectId, Defender][] }
  | { type: 'blockersDeclared'; blocks: [ObjectId, ObjectId[]][] }
  | {
      type: 'damageDealt'
      source: ObjectId
      target: ObjectId
      amount: number
      lethal: boolean
    }
  | {
      type: 'damageToPlayer'
      source: ObjectId
      player: PlayerId
      amount: number
    }
  | { type: 'lifeChanged'; player: PlayerId; delta: number; total: number }
  | { type: 'countersChanged'; card: ObjectId; kind: string; delta: number }
  | { type: 'tokenCreated'; card: ObjectId; controller: PlayerId }
  | { type: 'died'; card: ObjectId }
  | { type: 'destroyed'; card: ObjectId }
  | { type: 'exiled'; card: ObjectId }
  | { type: 'playerLost'; player: PlayerId; reason: string }
  | { type: 'gameOver'; outcome: Outcome }
  | { type: 'log'; text: string }

export type MatchEventType = MatchEvent['type']

/**
 * Porte de `MatchEvent::suggested_duration_ms`. O motor não serializa o método,
 * então o ritmo precisa viver aqui — e precisa bater com o Rust, senão a UI
 * dessincroniza do log do servidor.
 *
 * Não batia até 11/10/2026: o Rust tinha sido acelerado e esta tabela ficou com
 * os tempos antigos, 2,5x mais lentos. Medido jogando: 4,4 s de animação entre
 * o fim do turno do oponente e a sua vez.
 */
export function suggestedDurationMs(event: MatchEvent): number {
  switch (event.type) {
    case 'turnStart':
      return 260
    case 'stepChange':
      return 90
    case 'spellCast':
      return 260
    case 'spellResolved':
      return 180
    case 'spellCountered':
      return 240
    case 'abilityTriggered':
      return 220
    case 'cardMoved':
    case 'cardDrawn':
      return 150
    case 'attackersDeclared':
      return 280
    case 'blockersDeclared':
      return 260
    case 'damageDealt':
    case 'damageToPlayer':
      return 200
    case 'lifeChanged':
      return 160
    case 'died':
    case 'destroyed':
      return 220
    case 'gameOver':
      return 900
    default:
      return 100
  }
}

/** Eventos que, repetidos em sequência, são UM movimento: desvirar tudo no começo do turno, virar os terrenos para pagar. */
const MOVIMENTO_EM_BLOCO: ReadonlySet<MatchEventType> = new Set(['tapped', 'untapped'])

/**
 * Quanto a tela espera depois de mostrar `evento`, sabendo qual vem a seguir.
 *
 * Zero em dois casos, ambos tempo morto medido: etapa em que nada aconteceu
 * (a troca de etapa é seguida direto de outra troca, ou do turno novo) — um
 * turno passa por 16 etapas —, e o meio de um movimento em bloco, que pagava
 * uma pausa por permanente desvirado.
 */
export function pausaAposEventoMs(evento: MatchEvent, proximo: MatchEvent | undefined): number {
  if (proximo !== undefined) {
    const etapaVazia = evento.type === 'stepChange' && (proximo.type === 'stepChange' || proximo.type === 'turnStart')
    if (etapaVazia) return 0
    if (MOVIMENTO_EM_BLOCO.has(evento.type) && proximo.type === evento.type) return 0
  }
  return suggestedDurationMs(evento)
}

// ---------------------------------------------------------------------------
// Catálogo (`GET /api/cards`)
// ---------------------------------------------------------------------------

/**
 * `CardDef` chega em snake_case (a struct em `card.rs` não tem `rename_all`).
 * `abilities`/`spell_effect`/`spell_targets` são a IR do motor; a UI não a
 * interpreta, então ficam como `unknown` em vez de um espelho que apodrece.
 */
export interface CardDefWire {
  id: number
  name: string
  mana_cost?: ManaCost
  manaCost?: ManaCost
  type_line?: TypeLine
  typeLine?: TypeLine
  color_override?: ColorSet | null
  colorOverride?: ColorSet | null
  power?: number | null
  toughness?: number | null
  loyalty?: number | null
  abilities?: unknown[]
  spell_effect?: unknown
  spell_targets?: unknown[]
  oracle_text?: string
  oracleText?: string
  flavor_text?: string | null
  flavorText?: string | null
  rarity?: Rarity
  set_code?: string
  setCode?: string
  collector_number?: string
  collectorNumber?: string
  artist?: string | null
  art_key?: string | null
  artKey?: string | null
}

/** Forma normalizada que a UI consome, sempre camelCase e sem opcionais. */
export interface CardDef {
  id: number
  name: string
  manaCost: ManaCost
  typeLine: TypeLine
  colorOverride: ColorSet | null
  power: number | null
  toughness: number | null
  loyalty: number | null
  oracleText: string
  flavorText: string | null
  rarity: Rarity
  setCode: string
  collectorNumber: string
  artist: string | null
  artKey: string | null
}

// ---------------------------------------------------------------------------
// Protocolo de rede (`/ws/match`)
// ---------------------------------------------------------------------------

export interface InitFrame {
  type: 'init'
  view: GameView
  players: string[]
  seed: number
}

export interface EventsFrame {
  type: 'events'
  events: MatchEvent[]
  view: GameView
}

export interface DoneFrame {
  type: 'done'
  outcome: Outcome
  turns: number
  durationMs: number
}

/**
 * O servidor recusou o pedido — formato desconhecido, mesa fora da faixa de
 * jogadores ou deck ilegal no formato. Uma mensagem por linha.
 */
export interface ErrorFrame {
  type: 'error'
  message: string
}

/**
 * Uma opção legal, já rotulada pelo servidor.
 *
 * O rótulo vem pronto de propósito (`human.rs`): só o motor consegue resolver
 * `ObjectId` para nome de carta COM as camadas aplicadas — uma criatura
 * copiada ou encantada se chama outra coisa. O cliente desenha texto; ele não
 * interpreta regra.
 */
export interface ChoiceOption {
  index: number
  label: string
  /** Objetos que a opção toca, para destacar as cartas no campo. */
  objects: number[]
  /**
   * Assentos que a opção toca como ALVO.
   *
   * Separado de `objects` porque jogador não tem `ObjectId`: o motor guarda
   * alvo de jogador em `TargetChoice::Player`, e a tela ancora nele por
   * `data-player-id` (`Field.tsx`), não por `data-card-id`. Sem isto,
   * "Lightning Bolt no jogador 2" chega com `objects` contendo só a própria
   * Bolt e nenhum alvo para acender — o defeito 7.
   *
   * Opcional porque o servidor manda com `serde(default)`: um frame gravado
   * antes deste campo existir continua desserializando.
   */
  players?: number[]
}

/**
 * O motor parou e está esperando você.
 *
 * A thread da simulação fica BLOQUEADA até chegar a resposta ou estourar
 * `timeoutMs`, quando um bot decide no seu lugar. Responder é `sendChoice`.
 */
export interface ChoiceFrame {
  type: 'choice'
  /** Número da pergunta. Tem que voltar igual, senão o servidor descarta —
   *  é o que impede uma resposta atrasada virar resposta da pergunta
   *  seguinte. */
  seq: number
  /** Assento de quem decide. */
  player: number
  prompt: string
  options: ChoiceOption[]
  timeoutMs: number
  /**
   * O tipo da pergunta (`priority`, `targets`, `attack`...), quando o motor
   * diz — hoje só o do Forge (`protocol.rs::ServerFrame::Choice::kind`). Lá a
   * escolha de alvo é uma pergunta própria, depois de conjurar, e `targets`
   * abre o modo de alvo sozinho (`modoAlvoDaPergunta`). No motor MTGPRO o alvo
   * vem dentro da opção de conjurar e o campo não vem.
   */
  kind?: string
  /**
   * Só na pergunta de dividir o dano de combate (`kind`
   * `divideCombatDamage`, motor do Forge): o que o painel de divisão precisa
   * (`DivisaoDeDanoPanel.tsx`). A resposta é `AssignCombatDamageFrame`; a
   * opção 0 continua sendo a distribuição padrão.
   */
  combatDamage?: DivisaoDeDanoDeCombate
  /** Dividir uma quantia entre alvos (`kind: 'divide'`, motor do Forge). Resposta: `DivideFrame`. */
  divide?: PedidoDeDivisao
  /** Reordenar (`kind: 'order'`, motor do Forge). Resposta: `OrderFrame`. */
  order?: PedidoDeOrdem
  /** Pagar mana com o modo manual (`kind: 'payMana'`, motor do Forge). Resposta: índice, como sempre. */
  mana?: PedidoDeMana
  /**
   * Só na pergunta de escolher várias (`kind: 'pickMany'`, motor do Forge):
   * quantos itens a resposta pode ter no mínimo e no máximo, para a mesa
   * mostrar "Escolhidas X de N" (`escolhaMultipla.ts`). Cada um é opcional
   * — ausente quando a ponte não sabe a faixa —, e 0 é valor válido.
   *
   * Na pergunta de número (`kind: 'number'`) é a faixa real do X: as opções
   * são só os primeiros valores, e o índice da resposta vale `min + índice`
   * também além delas (`pedidoDeNumero` em `perguntasRicas.ts`).
   */
  min?: number
  max?: number
  /**
   * As cartas que as opções tocam e o `view` não tem (grimório do tutor, mão
   * do oponente mostrada, as olhadas de uma revelação adiada), inteiras.
   * Valem mais que a do `view` para o mesmo id (lá a mão alheia vem
   * redigida). Só o motor do Forge manda; ausente nas perguntas de sempre.
   */
  cards?: CardView[]
}

/** Um bloqueador da divisão de dano: id do `view`, nome e o letal que falta nele. */
export interface BloqueadorNaDivisao {
  id: ObjectId
  name: string | null
  lethal: number
}

/**
 * A divisão do dano de combate de uma criatura entre os bloqueadores — e o
 * defensor, com atropelar (`protocol.rs::DivisaoDeDanoDeCombate`). Os
 * bloqueadores vêm na ordem de atribuição, com o letal de cada um (1 com
 * toque mortal). `anyOrder`: em qualquer ordem; sem ele, letal em ordem.
 * `lethalBeforeDefender`: o defensor só recebe com todo bloqueador letal.
 */
export interface DivisaoDeDanoDeCombate {
  attacker: ObjectId
  attackerName: string | null
  damage: number
  blockers: BloqueadorNaDivisao[]
  defender: Defender | null
  trample: boolean
  deathtouch: boolean
  anyOrder: boolean
  lethalBeforeDefender: boolean
  defaultAssignment: [ObjectId, number][]
  defaultToDefender: number
}

// ---------------------------------------------------------------------------
// Perguntas com forma própria (motor do Forge, Fase 3 da ponte)
// `crates/mtg-server/src/protocol.rs`, `DetalheDaPergunta`
// ---------------------------------------------------------------------------

/**
 * Dividir uma quantia entre alvos já escolhidos: dano dividido (Arc
 * Lightning), escudos de prevenção, marcadores, mana em qualquer combinação
 * de cores. A soma é exatamente `total`; cada alvo fica entre `min` e o seu
 * `max`. Quem confere é o motor — divisão inválida volta `RejectedFrame`.
 */
export interface PedidoDeDivisao {
  total: number
  min: number
  /** "dano", "marcadores", "prevenção", "mana". */
  unit: string
  source: ObjectId | null
  targets: AlvoDaDivisao[]
}

export interface AlvoDaDivisao {
  label: string
  objects: ObjectId[]
  players: number[]
  max: number
  /** A quantia da divisão padrão (o prazo e o botão "Padrão"). */
  suggested: number
}

/**
 * Reordenar. `sequence`: uma lista só (Ponder, Brainstorm, gatilhos
 * simultâneos), a posição 1 é o que `firstLabel` diz. `topBottom`: cada item
 * vai ao topo ou ao outro grupo (`bottomLabel`: fundo do grimório na
 * vidência, cemitério na vigilância).
 */
export interface PedidoDeOrdem {
  mode: 'sequence' | 'topBottom'
  items: ItemDaOrdem[]
  firstLabel: string
  topLabel: string | null
  bottomLabel: string | null
  /** A ordem dentro do outro grupo conta (vidência sim; cemitério não). */
  bottomOrdered: boolean
}

export interface ItemDaOrdem {
  label: string
  objects: ObjectId[]
  /** A carta inteira: ela pode estar no grimório, fora do `view`. */
  card: CardView | null
}

/**
 * O pagamento de mana com o modo manual. Os números são ÍNDICES de
 * `ChoiceFrame.options` — a mesa responde por índice, como em qualquer outra
 * pergunta, e não lê rótulo para saber qual opção é qual.
 */
export interface PedidoDeMana {
  /** O que falta pagar, em símbolos ("{1}{R}"). */
  remaining: string
  auto: number | null
  cancel: number | null
  /** Uma por fonte que ainda paga; a carta está em `objects` da opção. */
  sources: number[]
  /** Mana já flutuando, uma por cor. */
  pool: number[]
  /** Pagar 2 de vida por um símbolo phyrexiano. */
  life: number | null
  /**
   * Fontes de mana que NÃO pagam agora, e por quê (hoje: criatura com enjoo
   * de invocação). Não têm opção no cardápio: servem só para a mesa dizer o
   * motivo em vez de a carta ficar calada. Só vem quando há alguma.
   */
  unavailable?: FonteIndisponivel[]
}

/** Uma fonte de mana que não paga agora (`protocol.rs::FonteIndisponivel`). */
export interface FonteIndisponivel {
  /** O nome da carta. */
  label: string
  /** A carta, em ids do `view`, como nas opções. */
  objects: ObjectId[]
  /** O motivo, já em português ("entrou neste turno (enjoo de invocação)..."). */
  reason: string
}

/**
 * Um `ClientFrame` de ataque/bloqueio montado por fora (`declareAttack`/
 * `declareBlock`) foi recusado pela validação do motor. A pergunta `seq`
 * continua ABERTA — isto não é `ErrorFrame` (que a reprodução trata como fim
 * de conexão) e não fecha o painel de decisão; o jogador pode montar de novo
 * e mandar outra vez.
 */
export interface RejectedFrame {
  type: 'rejected'
  seq: number
  message: string
}

/**
 * Aviso best-effort, sem pergunta nem erro (`protocol.rs::ServerFrame::Notice`).
 *
 * Hoje o único emissor é `human.rs::avisar_mana_perdida_em_silencio`: a
 * prioridade do seu assento passou SOZINHA (nenhuma escolha possível) com
 * mana ainda no pool, que CR 500.4 esvazia ao fim do passo sem avisar
 * ninguém — o defeito relatado como "virei 3 land e do nada acabou o meu
 * turno". Não fecha nem abre pergunta nenhuma.
 */
export interface NoticeFrame {
  type: 'notice'
  player: number
  message: string
  /** As cartas reveladas ou olhadas (Dark Confidant, Telepathy), inteiras;
   *  ausente no aviso de sempre. Só o motor do Forge manda. */
  cards?: CardView[]
}

export type ServerFrame =
  | InitFrame
  | EventsFrame
  | DoneFrame
  | ErrorFrame
  | ChoiceFrame
  | RejectedFrame
  | NoticeFrame

/**
 * Um assento pedido no frame `start`.
 *
 * `deck` e `deckList` são MUTUAMENTE EXCLUSIVOS — exatamente um dos dois por
 * assento (`crates/mtg-server/src/protocol.rs::SeatRequest`). `deck` é o id de
 * `GET /api/decks`, o baralho pré-montado do catálogo. `deckList` é o baralho
 * que o Editor de Deck montou neste navegador: carta e quantidade embutidas
 * na própria mensagem, porque ele nunca foi salvo no servidor (ver
 * `components/hud/deckEmbutido.ts`).
 */
export interface SeatFrame {
  deck?: string
  /**
   * CR 100.2/903 validado pelo servidor como se fosse um deck do catálogo —
   * não inclui o comandante, que só entra por `commander` (ver
   * `EmbeddedCard` em `protocol.rs`).
   */
  deckList?: { name: string; count: number }[]
  /**
   * O nome que o jogador deu ao baralho no Editor — só com `deckList`. Sem ele
   * a mesa e o fim de partida chamavam o assento de "Baralho personalizado"
   * (`routes.rs::nome_do_baralho_embutido`).
   */
  deckName?: string
  bot: string
  /**
   * CR 903.3 — só em Commander. Com `deck`, ausente usa o comandante que a
   * própria lista do catálogo declara; com `deckList` é a ÚNICA fonte, porque
   * não há lista prévia nenhuma para declarar um padrão.
   */
  commander?: string
  /** Quem senta aqui é o usuário. Só um assento por partida — o servidor
   *  recusa o segundo, porque a conexão é uma só e não haveria como saber de
   *  quem é a resposta que chega. */
  human?: boolean
}

/**
 * O motor de regras que roda a partida (`crates/mtg-server/src/protocol.rs::Engine`).
 *
 * `mtgpro` é o motor deste repositório; `forge` é o motor do Forge, rodando
 * numa JVM pela ponte de `tools/forge-ponte`. O servidor recusa o `start`
 * inteiro com valor desconhecido — não há um terceiro valor "qualquer".
 */
export type Engine = 'mtgpro' | 'forge'

/** Os valores aceitos de `Engine`, na ordem em que as telas os oferecem. */
export const ENGINES: readonly Engine[] = ['mtgpro', 'forge']

/**
 * O frame `start`.
 *
 * Duas formas, e o servidor aceita as duas: `seats[]` + `format` para a mesa
 * de dois a quatro, `deckA`/`deckB` para o duelo antigo. Os campos são todos
 * opcionais aqui porque um frame válido nunca tem os dois conjuntos.
 */
export interface StartFrame {
  type: 'start'
  seed: number
  speed: number
  format?: string
  seats?: SeatFrame[]
  deckA?: string
  deckB?: string
  /** Omitido = `mtgpro` no servidor, que é o que todo cliente antigo espera. */
  engine?: Engine
}

/**
 * Ataque montado par a par (defeito 9): um `[objeto, defensor]` por clique,
 * sem passar pelo cardápio enumerado de `ChoiceFrame` — a combinação que o
 * jogador quer pode simplesmente não estar nele. `assignments` são
 * IDENTIFICADORES crus, nunca uma ação remontada: o servidor é quem monta
 * `Action::Attack` a partir disto, e só depois de validar CADA par contra a
 * regra (tudo ou nada — um par ilegal reprova o conjunto inteiro). Inválido
 * ou fora de hora, o servidor responde `RejectedFrame` com o mesmo `seq`, e a
 * pergunta continua aberta para tentar de novo.
 */
export interface DeclareAttackFrame {
  type: 'declareAttack'
  seq: number
  assignments: [ObjectId, Defender][]
}

/** Bloqueio montado par a par: `[bloqueador, atacante]` por clique. Mesma
 *  regra de confiança zero e mesmo caminho de recusa que `DeclareAttackFrame`. */
export interface DeclareBlockFrame {
  type: 'declareBlock'
  seq: number
  assignments: [ObjectId, ObjectId][]
}

/**
 * Arma ou desarma uma parada persistente num passo, para o assento de quem
 * manda (defeito 11). Ao contrário de `{ type: 'choice' }`, NÃO responde
 * pergunta nenhuma — é pedido de ESTADO que vale enquanto durar a conexão
 * (ou até um novo `armStop` desarmar), mesmo que nada tenha mudado no jogo.
 * `seat` que não é o assento humano da mesa é recusado pelo servidor
 * (`routes.rs`, `parada_pertence_ao_assento`) — entrada de cliente é hostil.
 */
export interface ArmStopFrame {
  type: 'armStop'
  seat: number
  step: Step
  armed: boolean
}

/**
 * Desiste da partida (defeito "concede-nao-concede",
 * `docs/partidas/interface.md`, achado 3). `seat` é sempre o assento humano —
 * o servidor recusa qualquer outro (`routes.rs`, mesma checagem de
 * `ArmStopFrame`). Ao contrário de `ArmStopFrame`, não é um pedido de ESTADO
 * que persiste: é uma decisão de mão única, encaminhada como
 * `Resposta::Conceder` (`human.rs`) para o assento resolver `Action::Concede`
 * (CR 104.3a) assim que o motor perguntar algo a este jogador de novo — não
 * responde a nenhum `seq` de `ChoiceFrame` em aberto, porque a vontade de
 * desistir não depende de existir uma pergunta na tela.
 */
export interface ConcedeFrame {
  type: 'concede'
  seat: number
}

/**
 * A divisão do dano de combate montada no painel (`ClientMessage::
 * AssignCombatDamage`): `[bloqueador, dano]` e o que vai ao defensor. Mesma
 * regra de `DeclareAttackFrame`: o servidor só repassa, a ponte confere e
 * recusa com `RejectedFrame` (pergunta ainda aberta).
 */
export interface AssignCombatDamageFrame {
  type: 'assignCombatDamage'
  seq: number
  assignments: [ObjectId, number][]
  toDefender: number
}

/**
 * Resposta a um `ChoiceFrame` com `divide`: uma quantia por alvo, na ordem de
 * `divide.targets`. Inválida, o servidor responde `RejectedFrame` com o
 * motivo e a pergunta continua aberta.
 */
export interface DivideFrame {
  type: 'divide'
  seq: number
  amounts: number[]
}

/**
 * Resposta a um `ChoiceFrame` com `order`: índices de `order.items`, cada
 * grupo de cima para baixo. Em `sequence` tudo vai em `top`.
 */
export interface OrderFrame {
  type: 'order'
  seq: number
  top: number[]
  bottom: number[]
}

export type ClientFrame =
  | DivideFrame
  | OrderFrame
  | StartFrame
  | { type: 'pause' }
  | { type: 'resume' }
  | { type: 'step' }
  /** Resposta a um `ChoiceFrame`. `index` é o `ChoiceOption.index` da opção
   *  escolhida — a posição da ação na lista legal do motor, NÃO a posição em
   *  `options` (o servidor dobra rótulos iguais e a lista tem buracos; ver
   *  `opcaoPeloIndice`). Nunca uma ação remontada aqui: o cliente não decide
   *  o que é legal; se decidisse, as regras teriam duas fontes de verdade. */
  | { type: 'choice'; seq: number; index: number }
  | DeclareAttackFrame
  | DeclareBlockFrame
  | ArmStopFrame
  | ConcedeFrame
  | AssignCombatDamageFrame

/** Guarda de runtime: JSON de rede não é confiável só porque tem tipo. */
export function isServerFrame(value: unknown): value is ServerFrame {
  if (typeof value !== 'object' || value === null) return false
  const tag = (value as { type?: unknown }).type
  if (tag === 'error') return typeof (value as { message?: unknown }).message === 'string'
  if (tag === 'choice') {
    // Checa o que a tela vai INDEXAR. Um `choice` sem `options` derrubaria o
    // painel no `.map`, e o frame vem da rede — tipo não é garantia.
    const f = value as { options?: unknown; seq?: unknown; cards?: unknown }
    return Array.isArray(f.options) && typeof f.seq === 'number' && (f.cards === undefined || Array.isArray(f.cards))
  }
  if (tag === 'rejected') {
    // Faltava este braço: `rejected` caía no `return` genérico abaixo, que
    // NÃO o reconhece, e `parseFrame` (matchSocket.ts) descartava o frame
    // inteiro em silêncio. É a causa raiz do "recusa silenciosa" que o
    // defeito 9 pede para corrigir — o servidor sempre mandou o motivo
    // (`protocol.rs::ServerFrame::Rejected`), o cliente que jogava fora.
    const f = value as { seq?: unknown; message?: unknown } // guarda de runtime — narrowed abaixo antes de confiar
    return typeof f.seq === 'number' && typeof f.message === 'string'
  }
  if (tag === 'notice') {
    // Mesmo cuidado do braço `rejected` acima: sem este braço o frame cai no
    // `return` genérico de baixo (que não reconhece `notice`) e
    // `matchSocket.ts::parseFrame` descarta o aviso em silêncio — a mesma
    // classe de bug que o comentário do braço `rejected` documenta, só que
    // desta vez o preço é o jogador nunca saber por que o turno andou sozinho.
    const f = value as { player?: unknown; message?: unknown; cards?: unknown }
    return (
      typeof f.player === 'number' &&
      typeof f.message === 'string' &&
      (f.cards === undefined || Array.isArray(f.cards))
    )
  }
  // Os três frames do contrato passavam só pela etiqueta (achado R1): um
  // `init` sem `view` ou um `events` sem `events` derrubava a mesa no primeiro
  // `for...of`. Mesmo critério do `choice`: confere o que a tela vai indexar.
  if (!ehObjeto(value)) return false
  if (tag === 'init') {
    return (
      ehGameView(value.view) &&
      Array.isArray(value.players) &&
      value.players.every((nome) => typeof nome === 'string') &&
      typeof value.seed === 'number'
    )
  }
  if (tag === 'events') {
    return (
      Array.isArray(value.events) &&
      value.events.every((evento) => ehObjeto(evento) && typeof evento.type === 'string') &&
      ehGameView(value.view)
    )
  }
  if (tag === 'done') {
    return ehOutcome(value.outcome) && typeof value.turns === 'number' && typeof value.durationMs === 'number'
  }
  return false
}

/** Objeto não nulo cujos campos dá para ler — como `unknown`, sem confiar. */
function ehObjeto(value: unknown): value is Record<string, unknown> {
  return typeof value === 'object' && value !== null
}

function ehOutcome(value: unknown): boolean {
  if (value === 'Ongoing' || value === 'Draw') return true
  return ehObjeto(value) && typeof value.Winner === 'number'
}

/** As listas de `GameView` que a mesa percorre ou indexa sem conferir. */
const LISTAS_DA_VIEW = [
  'players',
  'cards',
  'battlefield',
  'hands',
  'graveyards',
  'exiles',
  'command',
  'stack',
  'logTail',
] as const satisfies readonly (keyof GameView)[]

/**
 * A view tem o esqueleto que a mesa usa. Raso de propósito: o servidor
 * serializa `GameView` inteira sempre (`mtg-core/src/view.rs`, sem campo
 * opcional), então o que se pega aqui é frame truncado ou de outra versão —
 * não carta por carta, que custaria a cada `events` em partida longa.
 */
function ehGameView(value: unknown): boolean {
  if (!ehObjeto(value)) return false
  return typeof value.turn === 'number' && ehOutcome(value.outcome) && LISTAS_DA_VIEW.every((chave) => Array.isArray(value[chave]))
}

// ---------------------------------------------------------------------------
// Ajudas de leitura de `CardView`
// ---------------------------------------------------------------------------

export function isCreature(card: CardView): boolean {
  return (card.typeLine ?? '').toLowerCase().includes('creature')
}

export function isLand(card: CardView): boolean {
  return (card.typeLine ?? '').toLowerCase().includes('land')
}

export function isPlaneswalker(card: CardView): boolean {
  return (card.typeLine ?? '').toLowerCase().includes('planeswalker')
}
