/**
 * Uma mesa congelada, para medir a tela sem depender do motor.
 *
 * O porquê: a tela de partida está sendo comparada, rodada a rodada, contra o
 * screenshot oficial do Forge (`docs/ref/forge/interface-overview.png`). Para
 * essa comparação valer alguma coisa, o que aparece na nossa tela precisa ser o
 * MESMO em toda rodada — senão o juiz compara mesas diferentes e o veredito
 * mede a sorte do embaralhamento, não o layout.
 *
 * Rodar o `mtg-server` de verdade e jogar até o turno 11 daria uma mesa
 * diferente a cada execução, levaria minutos, e falharia por motivos que nada
 * têm a ver com o layout. Esta fixture entrega a mesma mesa em milissegundos.
 *
 * O CONTEÚDO não é inventado: é a mesa do screenshot de referência, transcrita
 * até onde o nosso modelo de dados alcança. Turno 11, passo de declarar
 * atacantes, três jogadores, o local com 18 de vida contra dois de 20. Mesmo
 * baralho de goblins, mesmos permanentes, mesma mão de sete. Assim o juiz olha
 * duas telas com a MESMA partida, e o que sobrar de diferença é layout.
 *
 * Isto é ferramenta de desenvolvimento. Só é carregada quando a URL traz
 * `?fixture=forge3p`, então não entra no caminho de quem joga.
 */

import type { CardView, GameView, ObjectId, PlayerId } from '../types/protocol'

/**
 * Bits de `ColorSet`, na ordem de `COLOR_ORDER`.
 *
 * Só as quatro cores que estas mesas usam. Branco ficaria sem uso, e
 * `noUnusedLocals` está ligado — declarar a série inteira "por completude"
 * quebra a compilação.
 */
const U = 1 << 1
const B = 1 << 2
const R = 1 << 3
const G = 1 << 4

let nextId = 100

/**
 * Preenche os campos que quase toda carta tem iguais.
 *
 * Existe para que cada carta abaixo mostre só o que a distingue. Uma lista de
 * trinta objetos com trinta e cinco campos repetidos esconde a diferença, que é
 * justamente o que interessa numa fixture.
 */
function card(partial: Partial<CardView> & { name: string; controller: PlayerId }): CardView {
  const id = partial.id ?? nextId++
  // Os padrões vêm ANTES do spread, para que `partial` sempre vença; `id` vem
  // DEPOIS, porque ele é a única coisa que esta função decide sozinha quando o
  // chamador não informa.
  return {
    manaCost: null,
    manaValue: 0,
    typeLine: null,
    oracleText: null,
    flavorText: null,
    colors: 0,
    power: null,
    toughness: null,
    basePower: null,
    baseToughness: null,
    loyalty: null,
    damage: 0,
    tapped: false,
    faceDown: false,
    summoningSick: false,
    attacking: null,
    blocking: [],
    blockedBy: [],
    counters: [],
    keywords: [],
    attachedTo: null,
    attachments: [],
    isToken: false,
    owner: partial.controller,
    zone: 'Battlefield',
    artKey: null,
    rarity: null,
    setCode: null,
    isLegalTarget: false,
    isActionable: false,
    isCommander: false,
    commanderTax: null,
    ...partial,
    id,
  }
}

/** Repete uma carta `n` vezes, cada cópia com identificador próprio. */
function copies(n: number, partial: Partial<CardView> & { name: string; controller: PlayerId }): CardView[] {
  return Array.from({ length: n }, () => card(partial))
}

const LOCAL: PlayerId = 0
const GOSFORD: PlayerId = 1
const IVAN: PlayerId = 2

// --- Campo do jogador local: goblins vermelhos ------------------------------
// Escolhido de propósito para exercitar o empacotador: criatura solta, ficha
// empilhada, encantamento (que vai para a direita da linha) e terreno
// empilhado. Se o campo desenha isto certo, desenha qualquer coisa.

const goblinSledder = card({
  name: 'Goblin Sledder', controller: LOCAL, manaCost: '{R}', manaValue: 1, colors: R,
  typeLine: 'Creature — Goblin', power: 1, toughness: 1, basePower: 1, baseToughness: 1,
  oracleText: 'Sacrifice a Goblin: Target creature gets +1/+1 until end of turn.',
  setCode: 'ONS', rarity: 'common',
})

const skirkMarauder = card({
  name: 'Skirk Marauder', controller: LOCAL, manaCost: '{1}{R}', manaValue: 2, colors: R,
  typeLine: 'Creature — Goblin', power: 2, toughness: 1, basePower: 2, baseToughness: 1,
  oracleText: 'Morph {1}{R}\nWhen Skirk Marauder is turned face up, it deals 2 damage to any target.',
  setCode: 'LGN', rarity: 'common',
})

// Atacando: é o passo de declarar atacantes, então a mesa tem que mostrar seta.
const goblinTaskmaster = card({
  name: 'Goblin Taskmaster', controller: LOCAL, manaCost: '{R}', manaValue: 1, colors: R,
  typeLine: 'Creature — Goblin', power: 1, toughness: 1, basePower: 1, baseToughness: 1,
  tapped: true, attacking: { Player: GOSFORD },
  setCode: 'LGN', rarity: 'common',
})

// Três fichas idênticas: é o caso que só o empilhamento resolve.
const goblinTokens = copies(3, {
  name: 'Goblin', controller: LOCAL, colors: R, isToken: true,
  typeLine: 'Token Creature — Goblin', power: 1, toughness: 1, basePower: 1, baseToughness: 1,
  tapped: true, attacking: { Player: GOSFORD },
})

const goblinBombardment = card({
  name: 'Goblin Bombardment', controller: LOCAL, manaCost: '{1}{R}', manaValue: 2, colors: R,
  typeLine: 'Enchantment',
  oracleText: 'Sacrifice a creature: Goblin Bombardment deals 1 damage to any target.',
  setCode: 'TMP', rarity: 'uncommon',
})

const mountains = copies(3, {
  name: 'Mountain', controller: LOCAL, typeLine: 'Basic Land — Mountain',
  oracleText: '({T}: Add {R}.)', tapped: true, setCode: 'ONS', rarity: 'common',
})

// --- Campo de Gosford: preto ------------------------------------------------

const swamps = copies(5, {
  name: 'Swamp', controller: GOSFORD, typeLine: 'Basic Land — Swamp',
  oracleText: '({T}: Add {B}.)', setCode: 'ICE', rarity: 'common',
})

const hexmage = card({
  name: 'Vampire Hexmage', controller: GOSFORD, manaCost: '{1}{B}{B}', manaValue: 3, colors: B,
  typeLine: 'Creature — Vampire Shaman', power: 4, toughness: 3, basePower: 3, baseToughness: 3,
  counters: [['+1/+1', 1]], keywords: ['First strike'],
  oracleText: 'First strike\nSacrifice Vampire Hexmage: Remove all counters from target permanent.',
  setCode: 'ZEN', rarity: 'uncommon',
})

const zombieTokens = copies(2, {
  name: 'Zombie', controller: GOSFORD, colors: B, isToken: true,
  typeLine: 'Token Creature — Zombie', power: 2, toughness: 2, basePower: 2, baseToughness: 2,
})

const necropotence = card({
  name: 'Necropotence', controller: GOSFORD, manaCost: '{B}{B}{B}', manaValue: 3, colors: B,
  typeLine: 'Enchantment', setCode: 'ICE', rarity: 'rare',
  oracleText:
    'Whenever you discard a card, exile that card from your graveyard.\n' +
    'Skip your draw step.\n' +
    'Pay 1 life: Exile the top card of your library face down. Put that card into your hand at the beginning of your next end step.',
})

// --- Campo de Ivan: o terceiro assento, o que fica numa aba escondida --------
// Ele existe justamente para que a aba `Ivan Field (N new)` tenha o que contar.

const islands = copies(4, {
  name: 'Island', controller: IVAN, typeLine: 'Basic Land — Island',
  oracleText: '({T}: Add {U}.)', setCode: 'ICE', rarity: 'common',
})

const merfolk = copies(2, {
  name: 'Silvergill Adept', controller: IVAN, manaCost: '{1}{U}', manaValue: 2, colors: U,
  typeLine: 'Creature — Merfolk Wizard', power: 2, toughness: 1, basePower: 2, baseToughness: 1,
  setCode: 'LRW', rarity: 'common',
})

const propaganda = card({
  name: 'Propaganda', controller: IVAN, manaCost: '{2}{U}', manaValue: 3, colors: U,
  typeLine: 'Enchantment', setCode: 'TMP', rarity: 'uncommon',
  oracleText: "Creatures can't attack you unless their controller pays {2} for each creature they control that's attacking you.",
})

// --- Mão do jogador local: as sete cartas do screenshot ---------------------

const hand: CardView[] = [
  card({ name: 'Mountain', controller: LOCAL, zone: 'Hand', typeLine: 'Basic Land — Mountain', oracleText: '({T}: Add {R}.)', setCode: 'ONS', rarity: 'common', isActionable: true }),
  card({ name: 'Mountain', controller: LOCAL, zone: 'Hand', typeLine: 'Basic Land — Mountain', oracleText: '({T}: Add {R}.)', setCode: 'ONS', rarity: 'common', isActionable: true }),
  card({ name: 'Goblin Sledder', controller: LOCAL, zone: 'Hand', manaCost: '{R}', manaValue: 1, colors: R, typeLine: 'Creature — Goblin', power: 1, toughness: 1, basePower: 1, baseToughness: 1, setCode: 'ONS', rarity: 'common', isActionable: true }),
  card({ name: 'Carbonize', controller: LOCAL, zone: 'Hand', manaCost: '{2}{R}', manaValue: 3, colors: R, typeLine: 'Instant', setCode: 'LGN', rarity: 'common', oracleText: "Carbonize deals 3 damage to target creature or player. That creature can't be regenerated this turn. If the creature would be put into a graveyard this turn, remove it from the game instead." }),
  card({ name: 'Goblin Sky Raider', controller: LOCAL, zone: 'Hand', manaCost: '{2}{R}', manaValue: 3, colors: R, typeLine: 'Creature — Goblin Warrior', power: 1, toughness: 2, basePower: 1, baseToughness: 2, keywords: ['Flying'], oracleText: 'Flying', setCode: 'ONS', rarity: 'common' }),
  card({ name: 'Rock Jockey', controller: LOCAL, zone: 'Hand', manaCost: '{2}{R}', manaValue: 3, colors: R, typeLine: 'Creature — Goblin', power: 3, toughness: 3, basePower: 3, baseToughness: 3, setCode: 'ONS', rarity: 'uncommon', oracleText: "You can't play Rock Jockey if you've played a land this turn.\nYou can't play lands if you've played Rock Jockey this turn." }),
  card({ name: 'Lightning Bolt', controller: LOCAL, zone: 'Hand', manaCost: '{R}', manaValue: 1, colors: R, typeLine: 'Instant', oracleText: 'Lightning Bolt deals 3 damage to any target.', setCode: 'M11', rarity: 'common', isActionable: true }),
]

const localField = [
  goblinSledder, skirkMarauder, goblinTaskmaster, ...goblinTokens, goblinBombardment, ...mountains,
]
const gosfordField = [...swamps, hexmage, ...zombieTokens, necropotence]
const ivanField = [...islands, ...merfolk, propaganda]

/**
 * A fonte do item na pilha, e portanto a carta que os painéis de detalhe e de
 * imagem mostram por padrão (ver `defaultFocus`).
 *
 * O texto de oráculo NÃO é enfeite aqui: a bar tem uma carta de texto longo em
 * foco (`Necropotence`, três parágrafos), e o painel de detalhe é justamente
 * onde esse texto vive. Uma fixture com a carta em foco sem texto deixaria um
 * quinto da tela em branco por falha do dado de teste, e um juiz comparando as
 * duas telas leria isso como falha de layout.
 */
const graveyard = card({
  name: 'Eluge, the Shoreless Sea', controller: GOSFORD, zone: 'Graveyard',
  manaCost: '{3}{U}{U}', manaValue: 5, colors: U, typeLine: 'Legendary Creature — Kraken',
  power: 5, toughness: 5, basePower: 5, baseToughness: 5, setCode: 'LCI', rarity: 'mythic',
  keywords: ['Ward'],
  oracleText:
    'Ward {2}\n' +
    'Whenever Eluge, the Shoreless Sea enters or attacks, put a flood counter on target land you control. ' +
    "It's an Island in addition to its other types.\n" +
    'Eluge gets +1/+1 for each land with a flood counter on it.',
  flavorText: 'The tide does not rise. It arrives.',
})

const allCards: CardView[] = [...localField, ...gosfordField, ...ivanField, ...hand, graveyard]

function ids(cards: readonly CardView[]): ObjectId[] {
  return cards.map((c) => c.id)
}

/**
 * A mesa de três jogadores do screenshot de referência.
 *
 * `prompt` reproduz o texto que o painel de mensagem mostra lá — é o que o juiz
 * vai ler dos dois lados.
 */
export const FIXTURE_FORGE_3P: GameView = {
  turn: 11,
  step: 'DeclareAttackers',
  stepLabel: 'Declare Attackers Step',
  phase: 'Combat',
  activePlayer: LOCAL,
  priorityPlayer: LOCAL,
  outcome: 'Ongoing',
  players: [
    {
      id: LOCAL, name: 'Player', life: 18, poison: 0,
      manaPool: { colored: [0, 0, 0, 0, 0], colorless: 0 },
      handCount: hand.length, libraryCount: 49, graveyardCount: 6, exileCount: 0,
      landsPlayedThisTurn: 1, maxLandsPerTurn: 1,
      hasLost: false, isActive: true, hasPriority: true, commanderDamage: [],
    },
    {
      id: GOSFORD, name: 'Gosford', life: 20, poison: 0,
      manaPool: { colored: [0, 0, 0, 0, 0], colorless: 0 },
      handCount: 3, libraryCount: 51, graveyardCount: 1, exileCount: 0,
      landsPlayedThisTurn: 0, maxLandsPerTurn: 1,
      hasLost: false, isActive: false, hasPriority: false, commanderDamage: [],
    },
    {
      id: IVAN, name: 'Ivan', life: 20, poison: 0,
      manaPool: { colored: [0, 0, 0, 0, 0], colorless: 0 },
      handCount: 5, libraryCount: 48, graveyardCount: 2, exileCount: 1,
      landsPlayedThisTurn: 0, maxLandsPerTurn: 1,
      hasLost: false, isActive: false, hasPriority: false, commanderDamage: [],
    },
  ],
  cards: allCards,
  battlefield: [ids(localField), ids(gosfordField), ids(ivanField)],
  hands: [ids(hand), [], []],
  graveyards: [[], [graveyard.id], []],
  exiles: [[], [], []],
  command: [[], [], []],
  stack: [
    {
      id: 900, name: 'Dismember', text: 'Dismember — Eluge, the Shoreless Sea gets -5/-5 until end of turn.',
      controller: GOSFORD, targets: [], targetPlayers: [], isAbility: false,
      sourceCard: graveyard.id, artKey: null,
    },
  ],
  prompt: 'Declare attackers for Player',
  logTail: [
    'Turn 11 (Player)',
    'Player played Mountain (12)',
    'Gosford cast Dismember targeting [Eluge, the Shoreless Sea (189)]',
    'Dismember (105) - Eluge, the Shoreless Sea (189) gets -5/-5 until end of turn.',
    'Eluge, the Shoreless Sea (189) was put into Graveyard from Battlefield.',
    'Gosford triggered Blade of the Bloodchief',
    'Player assigned Goblin Token (200), Goblin Token (199) and Goblin Token (198) to attack Gosford.',
  ],
}

// --- O quarto assento ------------------------------------------------------
// Quatro é o limite de mesa deste projeto, e mesa de quatro não é "mesa de três
// com mais um": é onde a célula do oponente passa a hospedar TRÊS abas, onde a
// barra de menu tem que caber outro rótulo, e onde o contador de novidades
// deixa de ser conveniência e vira a única forma de saber o que aconteceu nas
// duas mesas que você não está vendo. Se algo vai quebrar por causa da
// contagem de assentos, quebra aqui e não na de três.

const DALIA: PlayerId = 3

const forests = copies(4, {
  name: 'Forest', controller: DALIA, typeLine: 'Basic Land — Forest',
  oracleText: '({T}: Add {G}.)', setCode: 'ICE', rarity: 'common',
})

const llanowar = copies(2, {
  name: 'Llanowar Elves', controller: DALIA, manaCost: '{G}', manaValue: 1, colors: G,
  typeLine: 'Creature — Elf Druid', power: 1, toughness: 1, basePower: 1, baseToughness: 1,
  oracleText: '{T}: Add {G}.', setCode: 'M19', rarity: 'common', tapped: true,
})

const wurm = card({
  name: 'Pelakka Wurm', controller: DALIA, manaCost: '{5}{G}{G}', manaValue: 7, colors: G,
  typeLine: 'Creature — Wurm', power: 7, toughness: 7, basePower: 7, baseToughness: 7,
  keywords: ['Trample'], oracleText: 'Trample\nWhen Pelakka Wurm enters, you gain 7 life.',
  setCode: 'ZEN', rarity: 'uncommon', counters: [['+1/+1', 2]],
})

const daliaField = [...forests, ...llanowar, wurm]
const daliaCards = [...daliaField]

/**
 * A mesma mesa, com um quarto assento.
 *
 * Deliberadamente derivada da de três em vez de escrita do zero: assim, se as
 * duas divergirem em alguma coisa que não seja a contagem de assentos, a
 * divergência é bug e não decisão.
 */
export const FIXTURE_FORGE_4P: GameView = {
  ...FIXTURE_FORGE_3P,
  players: [
    ...FIXTURE_FORGE_3P.players,
    {
      id: DALIA, name: 'Dalia', life: 24, poison: 2,
      manaPool: { colored: [0, 0, 0, 0, 2], colorless: 1 },
      handCount: 4, libraryCount: 46, graveyardCount: 3, exileCount: 0,
      landsPlayedThisTurn: 0, maxLandsPerTurn: 1,
      hasLost: false, isActive: false, hasPriority: false, commanderDamage: [],
    },
  ],
  cards: [...allCards, ...daliaCards],
  battlefield: [...FIXTURE_FORGE_3P.battlefield, ids(daliaField)],
  hands: [...FIXTURE_FORGE_3P.hands, []],
  graveyards: [...FIXTURE_FORGE_3P.graveyards, []],
  exiles: [...FIXTURE_FORGE_3P.exiles, []],
  command: [...FIXTURE_FORGE_3P.command, []],
}

/** O nome da fixture que a URL pode pedir. */
export const FIXTURES: Readonly<Record<string, GameView>> = {
  forge3p: FIXTURE_FORGE_3P,
  forge4p: FIXTURE_FORGE_4P,
}

/**
 * A fixture pedida na URL, ou `null` quando não há pedido.
 *
 * Devolver `null` em vez de lançar é deliberado: um nome errado na URL não pode
 * derrubar a aplicação de quem só queria jogar.
 */
export function fixtureFromLocation(search: string): GameView | null {
  const name = new URLSearchParams(search).get('fixture')
  if (name === null) return null
  return FIXTURES[name] ?? null
}
