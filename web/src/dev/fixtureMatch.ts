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

import type { CardView, ChoiceFrame, GameView, ObjectId, PlayerId } from '../types/protocol'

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

// --- Mesa com anexos -------------------------------------------------------
// Relato jogando no motor do Forge (01/12/2026): "equipei um equipamento numa
// criatura e o equipamento não foi anexado visualmente, e eu não consegui ver
// o quanto ela ficou de poder a mais". Esta mesa tem os três casos que o campo
// precisa desenhar: dois equipamentos na mesma criatura (escada de dois
// degraus e P/T alterado, 1/2 impresso virando 4/3), um equipamento no campo
// do oponente (campo espelhado) e uma aura do oponente numa criatura minha —
// hospedeiro em OUTRO campo, então a aura fica solta no campo de quem a
// controla. Declarada depois das outras mesas para não mudar os ids delas.

const piledriver = card({
  name: 'Goblin Piledriver', controller: LOCAL, manaCost: '{1}{R}', manaValue: 2, colors: R,
  typeLine: 'Creature — Goblin Warrior', power: 4, toughness: 3, basePower: 1, baseToughness: 2,
  keywords: ['Protection from blue'],
  oracleText:
    'Protection from blue\n' +
    'Whenever Goblin Piledriver attacks, it gets +2/+0 until end of turn for each other attacking Goblin.',
  setCode: 'ONS', rarity: 'rare',
})

const bonesplitter = card({
  name: 'Bonesplitter', controller: LOCAL, manaCost: '{1}', manaValue: 1,
  typeLine: 'Artifact — Equipment', oracleText: 'Equipped creature gets +2/+0.\nEquip {1}',
  setCode: 'MRD', rarity: 'common', attachedTo: piledriver.id,
})

const shortSword = card({
  name: 'Short Sword', controller: LOCAL, manaCost: '{1}', manaValue: 1,
  typeLine: 'Artifact — Equipment', oracleText: 'Equipped creature gets +1/+1.\nEquip {1}',
  setCode: 'DOM', rarity: 'common', attachedTo: piledriver.id,
})

const bladeOfTheBloodchief = card({
  name: 'Blade of the Bloodchief', controller: GOSFORD, manaCost: '{1}', manaValue: 1,
  typeLine: 'Artifact — Equipment', setCode: 'ZEN', rarity: 'rare', attachedTo: hexmage.id,
  oracleText:
    'Whenever a creature dies, put a +1/+1 counter on equipped creature. ' +
    'If equipped creature is a Vampire, put two +1/+1 counters on it instead.\nEquip {1}',
})

const paralyze = card({
  name: 'Paralyze', controller: GOSFORD, manaCost: '{B}', manaValue: 1, colors: B,
  typeLine: 'Enchantment — Aura', setCode: '4ED', rarity: 'common', attachedTo: skirkMarauder.id,
  oracleText:
    'Enchant creature\nWhen Paralyze enters, tap enchanted creature.\n' +
    "Enchanted creature doesn't untap during its controller's untap step.",
})

const piledriverEquipado: CardView = { ...piledriver, attachments: [bonesplitter.id, shortSword.id] }
const hexmageEquipado: CardView = { ...hexmage, attachments: [bladeOfTheBloodchief.id] }
const skirkParalisado: CardView = { ...skirkMarauder, attachments: [paralyze.id] }

/** Troca, pelo id, as cartas que esta mesa altera nas listas da mesa de três. */
function comAnexos(lista: readonly CardView[]): CardView[] {
  const trocas = new Map([hexmageEquipado, skirkParalisado].map((c) => [c.id, c]))
  return lista.map((c) => trocas.get(c.id) ?? c)
}

// Um equipamento antes e outro depois do hospedeiro na lista do campo, de
// propósito: o empacotador não pode depender da ordem para achar quem segura
// quem.
const localFieldAnexos = [...comAnexos(localField), bonesplitter, piledriverEquipado, shortSword]
const gosfordFieldAnexos = [...comAnexos(gosfordField), bladeOfTheBloodchief, paralyze]

/** A mesa de três, com anexos nos dois campos visíveis (`?fixture=forgeAnexos`). */
export const FIXTURE_FORGE_ANEXOS: GameView = {
  ...FIXTURE_FORGE_3P,
  cards: [
    ...comAnexos(allCards),
    piledriverEquipado, bonesplitter, shortSword, bladeOfTheBloodchief, paralyze,
  ],
  battlefield: [ids(localFieldAnexos), ids(gosfordFieldAnexos), ids(ivanField)],
}

// --- Mesas de escolha -------------------------------------------------------
// Relatos jogando no motor do Forge (01/12/2026), cada um com a pergunta que o
// provoca injetada como `choice` (`FIXTURE_CHOICES`), para conferir a tela sem
// motor: a ficha de Orc Army sem arte e com o P/T cortado numa carta pequena,
// a seleção de várias sem marca visível, o Reanimate escolhendo no cemitério
// só por lista de texto, e o descarte de limpeza que levou as Boots por um
// clique que parecia conjurar. Declaradas depois das outras mesas para não
// mudar os ids delas.

// 0/0 impressa, 6/6 pelos marcadores, virada e atacando: o selo de P/T tem de
// caber numa carta pequena (`seloDePt.ts`).
const orcArmy = card({
  name: 'Orc Army', controller: LOCAL, isToken: true, colors: B,
  typeLine: 'Token Creature — Orc Army', power: 6, toughness: 6, basePower: 0, baseToughness: 0,
  counters: [['+1/+1', 6]], tapped: true, attacking: { Player: GOSFORD }, setCode: 'LTR',
})

// O campo cheio é o que deixa a carta pequena.
const multidao = [
  ...copies(3, {
    name: 'Goblin Piker', controller: LOCAL, manaCost: '{1}{R}', manaValue: 2, colors: R,
    typeLine: 'Creature — Goblin Warrior', power: 2, toughness: 1, basePower: 2, baseToughness: 1,
    oracleText: 'Goblin Piker can’t block.', setCode: 'M10', rarity: 'common',
  }),
  ...copies(3, {
    name: 'Mogg Fanatic', controller: LOCAL, manaCost: '{R}', manaValue: 1, colors: R,
    typeLine: 'Creature — Goblin', power: 1, toughness: 1, basePower: 1, baseToughness: 1,
    oracleText: 'Sacrifice Mogg Fanatic: It deals 1 damage to any target.', setCode: 'TMP', rarity: 'common',
  }),
  card({
    name: 'Goblin Warchief', controller: LOCAL, manaCost: '{1}{R}{R}', manaValue: 3, colors: R,
    typeLine: 'Creature — Goblin Warrior', power: 2, toughness: 2, basePower: 2, baseToughness: 2,
    oracleText: 'Goblin spells you cast cost {1} less to cast. Goblins you control have haste.',
    setCode: 'SCG', rarity: 'uncommon',
  }),
]

// A oitava carta da mão: a das Boots do relato.
const swiftfootBoots = card({
  name: 'Swiftfoot Boots', controller: LOCAL, zone: 'Hand', manaCost: '{2}', manaValue: 2,
  typeLine: 'Artifact — Equipment', setCode: 'M12', rarity: 'uncommon',
  oracleText: 'Equipped creature has hexproof and haste. Equip {1}',
})

// Dois cemitérios, oito cartas, cinco criaturas: o Reanimate só mira criatura.
const cemiterioLocal = [
  card({
    name: 'Gravecrawler', controller: LOCAL, zone: 'Graveyard', manaCost: '{B}', manaValue: 1, colors: B,
    typeLine: 'Creature — Zombie', power: 2, toughness: 1, basePower: 2, baseToughness: 1,
    oracleText: 'Gravecrawler can’t block.', setCode: 'DKA', rarity: 'rare',
  }),
  card({
    name: 'Shriekmaw', controller: LOCAL, zone: 'Graveyard', manaCost: '{4}{B}', manaValue: 5, colors: B,
    typeLine: 'Creature — Elemental', power: 3, toughness: 2, basePower: 3, baseToughness: 2,
    keywords: ['Fear'], setCode: 'LRW', rarity: 'uncommon',
  }),
  card({
    name: 'Lightning Bolt', controller: LOCAL, zone: 'Graveyard', manaCost: '{R}', manaValue: 1, colors: R,
    typeLine: 'Instant', oracleText: 'Lightning Bolt deals 3 damage to any target.', setCode: 'M11', rarity: 'common',
  }),
  card({
    name: 'Goblin Bombardment', controller: LOCAL, zone: 'Graveyard', manaCost: '{1}{R}', manaValue: 2, colors: R,
    typeLine: 'Enchantment', oracleText: 'Sacrifice a creature: Goblin Bombardment deals 1 damage to any target.',
    setCode: 'TMP', rarity: 'uncommon',
  }),
]
const cemiterioGosford = [
  graveyard,
  card({
    name: 'Vampire Nighthawk', controller: GOSFORD, zone: 'Graveyard', manaCost: '{1}{B}{B}', manaValue: 3, colors: B,
    typeLine: 'Creature — Vampire Shaman', power: 2, toughness: 3, basePower: 2, baseToughness: 3,
    keywords: ['Flying', 'Deathtouch', 'Lifelink'], setCode: 'ZEN', rarity: 'uncommon',
  }),
  card({
    name: 'Dark Ritual', controller: GOSFORD, zone: 'Graveyard', manaCost: '{B}', manaValue: 1, colors: B,
    typeLine: 'Instant', oracleText: 'Add {B}{B}{B}.', setCode: 'TMP', rarity: 'common',
  }),
  card({
    name: 'Ravenous Chupacabra', controller: GOSFORD, zone: 'Graveyard', manaCost: '{2}{B}{B}', manaValue: 4, colors: B,
    typeLine: 'Creature — Horror', power: 2, toughness: 2, basePower: 2, baseToughness: 2, setCode: 'RIX', rarity: 'uncommon',
  }),
]

// A mágica que pergunta: no Forge ela já saiu da mão quando o alvo é pedido.
const reanimate = card({
  name: 'Reanimate', controller: LOCAL, zone: 'Stack', manaCost: '{B}', manaValue: 1, colors: B,
  typeLine: 'Sorcery', setCode: 'TMP', rarity: 'uncommon',
  oracleText: 'Put target creature card from a graveyard onto the battlefield under your control. You lose life equal to its mana value.',
})

const localFieldEscolhas = [...localField, orcArmy, ...multidao]
const maoEscolhas = [...hand, swiftfootBoots]

/** A mesa de três com campo cheio, a ficha de Orc Army, oito na mão e dois cemitérios. */
export const FIXTURE_FORGE_ESCOLHAS: GameView = {
  ...FIXTURE_FORGE_3P,
  players: FIXTURE_FORGE_3P.players.map((p) =>
    p.id === LOCAL
      ? { ...p, handCount: maoEscolhas.length, graveyardCount: cemiterioLocal.length }
      : p.id === GOSFORD
        ? { ...p, graveyardCount: cemiterioGosford.length }
        : p,
  ),
  cards: [
    ...allCards.filter((c) => c.id !== graveyard.id),
    orcArmy, ...multidao, swiftfootBoots, ...cemiterioLocal, ...cemiterioGosford, reanimate,
  ],
  battlefield: [ids(localFieldEscolhas), ids(gosfordField), ids(ivanField)],
  hands: [ids(maoEscolhas), [], []],
  graveyards: [ids(cemiterioLocal), ids(cemiterioGosford), []],
}

/** A mesma mesa no fim do turno: é quando o descarte de limpeza pergunta. */
export const FIXTURE_FORGE_LIMPEZA: GameView = {
  ...FIXTURE_FORGE_ESCOLHAS,
  step: 'Cleanup',
  stepLabel: 'Cleanup Step',
  phase: 'Ending',
  stack: [],
  prompt: null,
}

// --- Mesa de palavras-chave ------------------------------------------------
// A coluna de ícones da carta no campo (`forge/play/TrilhoDePalavrasChave.tsx`):
// as 17 palavras com ícone, uma criatura com seis ícones (Akroma), uma com
// palavras concedidas por outra carta (o Demônio: ameaçar, vínculo e ímpeto
// vêm de fora, voar é impresso), cartas viradas com e sem selo de P/T, uma
// palavra sem ícone (Annihilator) e a pilha de cem fichas de Krenko, onde só a
// da frente desenha. Mesa de quatro: é a de carta menor. Declarada depois das
// outras mesas para não mudar os ids delas.

const W = 1 << 0

const akroma = card({
  name: 'Akroma, Angel of Wrath', controller: LOCAL, manaCost: '{5}{W}{W}{W}', manaValue: 8, colors: W,
  typeLine: 'Legendary Creature — Angel', power: 7, toughness: 7, basePower: 6, baseToughness: 6,
  counters: [['+1/+1', 1]],
  keywords: ['Flying', 'First Strike', 'Vigilance', 'Trample', 'Haste', 'Protection from black', 'Protection from red'],
  oracleText: 'Flying, first strike, vigilance, trample, haste, protection from black and from red',
  setCode: 'TSB', rarity: 'special',
})

// Virada, atacando e com o P/T mexido: coluna deitada ao lado do selo.
const nighthawk = card({
  name: 'Vampire Nighthawk', controller: LOCAL, manaCost: '{1}{B}{B}', manaValue: 3, colors: B,
  typeLine: 'Creature — Vampire Shaman', power: 3, toughness: 4, basePower: 2, baseToughness: 3,
  counters: [['+1/+1', 1]], tapped: true, attacking: { Player: GOSFORD },
  keywords: ['Flying', 'Deathtouch', 'Lifelink'],
  oracleText: 'Flying\nDeathtouch\nLifelink', setCode: 'ZEN', rarity: 'uncommon',
})

// Voar é impresso; ameaçar, vínculo com a vida e ímpeto chegam de "Demônios
// que você controla têm..." — o motor manda as quatro no mesmo `keywords`.
const demonio = card({
  name: 'Archfiend of Despair', controller: LOCAL, manaCost: '{6}{B}{B}', manaValue: 8, colors: B,
  typeLine: 'Creature — Demon', power: 6, toughness: 6, basePower: 6, baseToughness: 6,
  keywords: ['Flying', 'Menace', 'Lifelink', 'Haste'],
  oracleText: "Flying\nYour opponents can't gain life.\nAt the beginning of each end step, each opponent loses life equal to the life they lost this turn.",
  setCode: 'CMR', rarity: 'mythic',
})

const colosso = card({
  name: 'Darksteel Colossus', controller: LOCAL, manaCost: '{11}', manaValue: 11,
  typeLine: 'Artifact Creature — Golem', power: 11, toughness: 11, basePower: 11, baseToughness: 11,
  tapped: true, keywords: ['Trample', 'Indestructible'],
  oracleText: 'Trample\nIndestructible', setCode: 'DST', rarity: 'rare',
})

const arqueiro = card({
  name: 'Thornweald Archer', controller: LOCAL, manaCost: '{1}{G}', manaValue: 2, colors: G,
  typeLine: 'Creature — Elf Archer', power: 2, toughness: 1, basePower: 2, baseToughness: 1,
  keywords: ['Reach', 'Deathtouch'], oracleText: 'Reach\nDeathtouch', setCode: 'FUT', rarity: 'common',
})

const agente = card({
  name: 'Blighted Agent', controller: LOCAL, manaCost: '{1}{U}', manaValue: 2, colors: U,
  typeLine: 'Creature — Phyrexian Human Rogue', power: 1, toughness: 1, basePower: 1, baseToughness: 1,
  keywords: ['Infect'], oracleText: "Infect\nBlighted Agent can't be blocked.", setCode: 'NPH', rarity: 'common',
})

const iymrith = card({
  name: 'Iymrith, Desert Doom', controller: LOCAL, manaCost: '{3}{U}{U}', manaValue: 5, colors: U,
  typeLine: 'Legendary Creature — Dragon', power: 5, toughness: 5, basePower: 5, baseToughness: 5,
  keywords: ['Flying', 'Ward {4}'], oracleText: 'Flying\nIymrith, Desert Doom has ward {4} as long as it’s untapped.',
  setCode: 'AFR', rarity: 'mythic',
})

const sigarda = card({
  name: 'Sigarda, Host of Herons', controller: LOCAL, manaCost: '{2}{G}{W}{W}', manaValue: 5, colors: G | W,
  typeLine: 'Legendary Creature — Angel', power: 5, toughness: 5, basePower: 5, baseToughness: 5,
  keywords: ['Flying', 'Hexproof'], setCode: 'AVR', rarity: 'mythic',
  oracleText: "Flying, hexproof\nSpells and abilities your opponents control can't cause you to sacrifice permanents.",
})

const encantadora = card({
  name: 'Argothian Enchantress', controller: LOCAL, manaCost: '{1}{G}', manaValue: 2, colors: G,
  typeLine: 'Creature — Human Druid', power: 0, toughness: 1, basePower: 0, baseToughness: 1,
  keywords: ['Shroud'], oracleText: 'Shroud\nWhenever you cast an enchantment spell, draw a card.',
  setCode: 'USG', rarity: 'rare',
})

const muralha = card({
  name: 'Wall of Omens', controller: LOCAL, manaCost: '{1}{W}', manaValue: 2, colors: W,
  typeLine: 'Creature — Wall', power: 0, toughness: 4, basePower: 0, baseToughness: 4,
  keywords: ['Defender'], oracleText: 'Defender\nWhen Wall of Omens enters, draw a card.', setCode: 'ROE', rarity: 'uncommon',
})

const esgrimista = card({
  name: 'Fencing Ace', controller: LOCAL, manaCost: '{1}{W}', manaValue: 2, colors: W,
  typeLine: 'Creature — Human Soldier', power: 1, toughness: 1, basePower: 1, baseToughness: 1,
  keywords: ['Double Strike'], oracleText: 'Double strike', setCode: 'GRN', rarity: 'uncommon',
})

// Palavra sem ícone: nada na coluna, nem genérico.
const esmagador = card({
  name: "Ulamog's Crusher", controller: LOCAL, manaCost: '{8}', manaValue: 8,
  typeLine: 'Creature — Eldrazi', power: 8, toughness: 8, basePower: 8, baseToughness: 8,
  keywords: ['Annihilator 2'], oracleText: 'Annihilator 2\nUlamog’s Crusher attacks each combat if able.',
  setCode: 'ROE', rarity: 'common',
})

const krenko = card({
  name: 'Krenko, Mob Boss', controller: LOCAL, manaCost: '{2}{R}{R}', manaValue: 4, colors: R,
  typeLine: 'Legendary Creature — Goblin Warrior', power: 3, toughness: 3, basePower: 3, baseToughness: 3,
  keywords: ['Haste'], setCode: 'M13', rarity: 'rare',
  oracleText: '{T}: Create X 1/1 red Goblin creature tokens, where X is the number of Goblins you control.',
})

const chefeGoblin = card({
  name: 'Goblin Warchief', controller: LOCAL, manaCost: '{1}{R}{R}', manaValue: 3, colors: R,
  typeLine: 'Creature — Goblin Warrior', power: 2, toughness: 2, basePower: 2, baseToughness: 2,
  keywords: ['Haste'], setCode: 'SCG', rarity: 'uncommon',
  oracleText: 'Goblin spells you cast cost {1} less to cast.\nGoblins you control have haste.',
})

// Cem fichas e mais um pouco: a pilha que o Krenko faz numa partida longa.
const fichasDeKrenko = Array.from({ length: 120 }, () =>
  card({
    name: 'Goblin', controller: LOCAL, colors: R, isToken: true,
    typeLine: 'Token Creature — Goblin', power: 1, toughness: 1, basePower: 1, baseToughness: 1,
    keywords: ['Haste'],
  }),
)

const terrasDePalavras = [
  ...copies(3, {
    name: 'Mountain', controller: LOCAL, typeLine: 'Basic Land — Mountain',
    oracleText: '({T}: Add {R}.)', setCode: 'ONS', rarity: 'common',
  }),
  ...copies(2, {
    name: 'Plains', controller: LOCAL, typeLine: 'Basic Land — Plains',
    oracleText: '({T}: Add {W}.)', setCode: 'ONS', rarity: 'common',
  }),
]

// O oponente visível, espelhado: proteção que não sei traduzir (contra
// Demônios e Dragões) e uma carta virada sem selo.
const serra = card({
  name: 'Serra Angel', controller: GOSFORD, manaCost: '{3}{W}{W}', manaValue: 5, colors: W,
  typeLine: 'Creature — Angel', power: 4, toughness: 4, basePower: 4, baseToughness: 4,
  tapped: true, keywords: ['Flying', 'Vigilance'], oracleText: 'Flying, vigilance', setCode: 'M10', rarity: 'uncommon',
})

const baneslayer = card({
  name: 'Baneslayer Angel', controller: GOSFORD, manaCost: '{3}{W}{W}', manaValue: 5, colors: W,
  typeLine: 'Creature — Angel', power: 5, toughness: 5, basePower: 5, baseToughness: 5,
  keywords: ['Flying', 'First Strike', 'Lifelink', 'Protection from Demons', 'Protection from Dragons'],
  oracleText: 'Flying, first strike, lifelink, protection from Demons and from Dragons',
  setCode: 'M10', rarity: 'mythic',
})

const campoLocalPalavras = [
  akroma, nighthawk, demonio, colosso, arqueiro, agente, iymrith, sigarda, encantadora, muralha,
  esgrimista, esmagador, krenko, chefeGoblin, ...fichasDeKrenko, ...terrasDePalavras,
]
const campoGosfordPalavras = [...swamps, serra, baneslayer, ...zombieTokens]

// Os pântanos e os zumbis de Gosford ficam; o resto dos dois campos antigos sai.
const ficamDePalavras = new Set<ObjectId>(ids(campoGosfordPalavras))
const saemDePalavras = new Set<ObjectId>(
  [...ids(localField), ...ids(gosfordField)].filter((id) => !ficamDePalavras.has(id)),
)

/** A mesa de quatro com os campos visíveis trocados pela mesa de palavras-chave (`?fixture=palavrasChave`). */
export const FIXTURE_FORGE_PALAVRAS: GameView = {
  ...FIXTURE_FORGE_4P,
  cards: [
    ...FIXTURE_FORGE_4P.cards.filter((c) => !saemDePalavras.has(c.id)),
    ...campoLocalPalavras,
    serra,
    baneslayer,
  ],
  battlefield: [
    ids(campoLocalPalavras),
    ids(campoGosfordPalavras),
    ...FIXTURE_FORGE_4P.battlefield.slice(2),
  ],
}

// --- Mesa do Cascading Cataracts -------------------------------------------
// O relato de 02/12/2026, num Commander: o Cataracts tem duas habilidades de
// mana e a segunda ("{5}, {T}: cinco em qualquer combinação") não tinha gesto;
// e os Myr que entraram no turno não viravam para pagar, sem dizer por quê.
// As perguntas abaixo são as do roteiro gravado pela ponte
// (`tools/forge-ponte/.../contrato/roteiro-cataracts-asks.jsonl`), com os ids
// desta mesa. Declarada por último para não mudar os ids das outras.

const cataracts = card({
  name: 'Cascading Cataracts', controller: LOCAL, typeLine: 'Land', keywords: ['Indestructible'],
  oracleText: 'Indestructible\n{T}: Add {C}.\n{5}, {T}: Add five mana in any combination of colors.',
  setCode: 'AKH', rarity: 'rare',
})

function myr(nome: string, mana: string, extra: { summoningSick?: boolean } = {}): CardView {
  return card({
    name: nome, controller: LOCAL, manaCost: '{2}', manaValue: 2, typeLine: 'Artifact Creature — Myr',
    power: 1, toughness: 1, basePower: 1, baseToughness: 1, oracleText: `{T}: Add ${mana}.`,
    setCode: 'MRD', rarity: 'common', ...extra,
  })
}

const ironMyr = myr('Iron Myr', '{R}')
const goldMyr = myr('Gold Myr', '{W}')
const silverMyr = myr('Silver Myr', '{U}')
// Entrou neste turno: não vira para pagar (CR 302.6).
const leadenMyr = myr('Leaden Myr', '{B}', { summoningSick: true })
const ilhasCataracts = copies(3, {
  name: 'Island', controller: LOCAL, typeLine: 'Basic Land — Island', oracleText: '({T}: Add {U}.)',
  setCode: 'AKH', rarity: 'common',
})
const dreadmaw = card({
  name: 'Colossal Dreadmaw', controller: LOCAL, zone: 'Hand', manaCost: '{4}{G}{G}', manaValue: 6, colors: G,
  typeLine: 'Creature — Dinosaur', power: 6, toughness: 6, basePower: 6, baseToughness: 6,
  keywords: ['Trample'], oracleText: 'Trample', setCode: 'XLN', rarity: 'common',
})
const ilhaNaMao = card({
  name: 'Island', controller: LOCAL, zone: 'Hand', typeLine: 'Basic Land — Island', oracleText: '({T}: Add {U}.)',
  setCode: 'AKH', rarity: 'common',
})

const campoLocalCataracts = [cataracts, ironMyr, goldMyr, silverMyr, leadenMyr, ...ilhasCataracts]
const maoCataracts = [dreadmaw, ilhaNaMao, ...hand.slice(0, 3)]
const saemDoCataracts = new Set<ObjectId>([...ids(localField), ...ids(hand.slice(3))])

/** A mesa de três com o campo local trocado pelo do Cataracts, na fase principal. */
export const FIXTURE_FORGE_CATARACTS: GameView = {
  ...FIXTURE_FORGE_3P,
  turn: 5,
  step: 'PrecombatMain',
  stepLabel: 'Main Phase 1',
  phase: 'PrecombatMain',
  players: FIXTURE_FORGE_3P.players.map((p) => (p.id === LOCAL ? { ...p, handCount: maoCataracts.length } : p)),
  cards: [
    ...FIXTURE_FORGE_3P.cards.filter((c) => !saemDoCataracts.has(c.id)),
    ...campoLocalCataracts,
    dreadmaw,
    ilhaNaMao,
  ],
  battlefield: [ids(campoLocalCataracts), ...FIXTURE_FORGE_3P.battlefield.slice(1)],
  hands: [ids(maoCataracts), [], []],
  stack: [],
  prompt: null,
}

const MOTIVO_ENJOO = 'entrou neste turno (enjoo de invocação) e ainda não pode virar'

/** "Gerar mana com X: <habilidade>" de cada fonte do campo, como a ponte manda na prioridade. */
const gerarManaCataracts: [string, CardView][] = [
  ['Gerar mana com Cascading Cataracts: {T}: Add {C}.', cataracts],
  ['Gerar mana com Cascading Cataracts: {5}, {T}: Add five mana in any combination of colors.', cataracts],
  ['Gerar mana com Iron Myr: {T}: Add {R}.', ironMyr],
  ['Gerar mana com Gold Myr: {T}: Add {W}.', goldMyr],
  ['Gerar mana com Silver Myr: {T}: Add {U}.', silverMyr],
  ...ilhasCataracts.map((ilha): [string, CardView] => ['Gerar mana com Island: {T}: Add {U}.', ilha]),
]

/** As fontes que pagam o Dreadmaw (o Leaden Myr não está: tem enjoo). */
const fontesDoDreadmaw = [cataracts, ironMyr, goldMyr, silverMyr, ...ilhasCataracts]

/** Prazo longo: a barra não pode esgotar no meio de uma conferência. */
const PRAZO_DA_FIXTURE_MS = 30 * 60_000

function pergunta(kind: string, prompt: string, options: ChoiceFrame['options']): ChoiceFrame {
  return { type: 'choice', seq: 1, player: LOCAL, prompt, options, timeoutMs: PRAZO_DA_FIXTURE_MS, kind }
}

const criaturasNoCemiterio = [...cemiterioLocal, ...cemiterioGosford].filter((c) => c.power !== null)

/**
 * Os nomes do pickOne de nomear carta (Pithing Needle → `chooseSingleCardFace`):
 * milhares, em ordem alfabética, sem carta em `objects`. Uns de verdade, com
 * acento e apóstrofo curvo, e o resto combinado para dar o volume.
 */
const NOMES_DE_VERDADE = ['Pithing Needle', 'Sol Ring', 'Lightning Greaves', 'Jötun Grunt', "Lim-Dûl's Vault", 'Urza’s Saga']
const PRIMEIRAS = 'Abyssal Aether Ancient Arcane Ashen Blazing Bloodthirsty Brazen Cinder Crimson Cursed Dread Elder Ember Feral Frost Gilded Grim Hallowed Hollow Iron Jade Keening Lunar Molten Night Obsidian Primal Radiant Rune Savage Shadow Silent Storm Sunlit Thorn Twilight Vengeful Wild Woeful'.split(' ')
const SEGUNDAS = 'Angel Archon Banshee Basilisk Behemoth Chimera Colossus Djinn Dragon Drake Dryad Elemental Gargoyle Giant Golem Gorgon Griffin Harpy Hydra Imp Kraken Leviathan Lich Manticore Minotaur Naga Ogre Phoenix Revenant Satyr Serpent Sphinx Titan Treant Troll Unicorn Vampire Wraith Wurm Wyvern'.split(' ')
const nomesParaNomear = [
  ...NOMES_DE_VERDADE,
  ...PRIMEIRAS.flatMap((a) => SEGUNDAS.flatMap((b) => [`${a} ${b}`, `${a} ${b} of the Wilds`, `${a} ${b} Reborn`])),
].sort((x, y) => x.localeCompare(y))

/** O grimório do `tutorComCartas`: cartas fora do `view`, só no `cards` da pergunta. */
const cartasDoGrimorio: CardView[] = NOMES_DE_VERDADE.map((name, i) =>
  card({ id: 91_000 + i, name, controller: LOCAL, owner: LOCAL, zone: 'Library', typeLine: 'Artifact' }),
)

/** A carta do `confirmarComCarta`: no topo do grimório (vidência), fora do `view`. */
const ofertaNoGrimorio = card({
  id: 92_000, name: "An Offer You Can't Refuse", controller: LOCAL, owner: LOCAL, zone: 'Library',
  manaCost: '{U}', manaValue: 1, colors: U, typeLine: 'Instant', setCode: 'SNC', rarity: 'uncommon',
  oracleText: 'Counter target noncreature spell. Its controller creates two Treasure tokens.',
})

/** A pergunta que cada fixture abre (`?fixture=<nome>`), quando abre alguma. */
export const FIXTURE_CHOICES: Readonly<Record<string, ChoiceFrame>> = {
  // pickMany com duas já escolhidas: a ponte devolve as marcadas como "Desmarcar X".
  escolhaVarias: pergunta('pickMany', 'Escolha até 3 criaturas que você controla', [
    { index: 0, label: `Desmarcar ${goblinSledder.name}`, objects: [goblinSledder.id] },
    { index: 1, label: `Desmarcar ${skirkMarauder.name}`, objects: [skirkMarauder.id] },
    { index: 2, label: goblinTaskmaster.name ?? '', objects: [goblinTaskmaster.id] },
    { index: 3, label: orcArmy.name ?? '', objects: [orcArmy.id] },
    { index: 4, label: 'Concluir (2 selecionados)', objects: [] },
    { index: 5, label: 'Cancelar', objects: [] },
  ]),
  // Alvo do Reanimate (`Entradas.alvos`): a fonte primeiro em `objects`.
  escolhaReanimate: pergunta('targets', 'Escolha a carta de criatura alvo num cemitério para Reanimate', [
    ...criaturasNoCemiterio.map((c, i) => ({ index: i, label: `Alvo: ${c.name}`, objects: [reanimate.id, c.id] })),
    { index: criaturasNoCemiterio.length, label: 'Cancelar', objects: [] },
  ]),
  // Descarte de limpeza (`Entradas.selecao`, max 1): uma opção por carta, sem botão.
  escolhaDescarte: pergunta(
    'pickOne',
    'Descarte 1 carta(s) para ficar com no máximo 7 na mão',
    maoEscolhas.map((c, i) => ({ index: i, label: c.name ?? '', objects: [c.id] })),
  ),
  // pickMany com a faixa no frame (1 a 2) e nada marcado: sem número no texto,
  // e a ponte ainda não oferece "Concluir" (abaixo do mínimo).
  escolhaFaixa: {
    ...pergunta('pickMany', 'Escolha criaturas para exilar', [
      { index: 0, label: goblinSledder.name ?? '', objects: [goblinSledder.id] },
      { index: 1, label: skirkMarauder.name ?? '', objects: [skirkMarauder.id] },
      { index: 2, label: goblinTaskmaster.name ?? '', objects: [goblinTaskmaster.id] },
      { index: 3, label: 'Escolher automaticamente', objects: [] },
    ]),
    min: 1,
    max: 2,
  },
  // Prioridade: o Cataracts com as DUAS "Gerar mana", cada Myr e Island com a sua.
  prioridadeCataracts: pergunta('priority', 'Sua vez de agir', [
    { index: 0, label: 'Passar', objects: [] },
    { index: 1, label: 'Conjurar Colossal Dreadmaw', objects: [dreadmaw.id] },
    { index: 2, label: 'Jogar Island', objects: [ilhaNaMao.id] },
    ...gerarManaCataracts.map(([label, c], i) => ({ index: 3 + i, label, objects: [c.id] })),
  ]),
  // Pagar o Dreadmaw à mão: o Leaden Myr com enjoo vem em `unavailable`, sem opção.
  pagamentoCataracts: {
    ...pergunta(
      'payMana',
      `Pagar {4}{G}{G} para Colossal Dreadmaw (não paga: Leaden Myr ${MOTIVO_ENJOO})`,
      [
        ...fontesDoDreadmaw.map((c, i) => ({ index: i, label: `Pagar com ${c.name ?? ''}`, objects: [c.id] })),
        { index: fontesDoDreadmaw.length, label: 'Cancelar', objects: [] },
      ],
    ),
    mana: {
      remaining: '{4}{G}{G}',
      auto: null,
      cancel: fontesDoDreadmaw.length,
      sources: fontesDoDreadmaw.map((_, i) => i),
      pool: [],
      life: null,
      unavailable: [{ label: 'Leaden Myr', objects: [leadenMyr.id], reason: MOTIVO_ENJOO }],
    },
  },
  // Nomear carta: o pickOne de milhares de nomes que pede o campo de busca.
  nomearCarta: pergunta(
    'pickOne',
    'Escolha um nome de carta para Pithing Needle',
    nomesParaNomear.map((label, index) => ({ index, label, objects: [] })),
  ),
  // Tutor opcional (`GuiPonte.escolherUm` na biblioteca): cada carta com um id
  // que a mesa não conhece (a biblioteca é oculta) e o "Nenhum" no fim, sem carta.
  tutorOpcional: pergunta('pickOne', 'Procure uma carta de criatura no seu grimório', [
    ...nomesParaNomear.slice(0, 40).map((label, index) => ({ index, label, objects: [90_000 + index] })),
    { index: 40, label: 'Nenhum', objects: [] },
  ]),
  // O mesmo tutor com a ponte que manda as cartas fora do `view` em `cards`
  // (EF-CARTAS-FORA-DA-MESA): a janela do grimório abre com as cartas.
  tutorComCartas: {
    ...pergunta('pickOne', 'Procure uma carta no seu grimório', [
      ...cartasDoGrimorio.map((c, index) => ({ index, label: c.name ?? '', objects: [c.id] })),
      { index: cartasDoGrimorio.length, label: 'Nenhum', objects: [] },
    ]),
    cards: cartasDoGrimorio,
  },
  // X de faixa larga (`PerguntasRicas.numero`): os botões são os primeiros
  // valores e a faixa real vai em min/max; a mesa mostra o campo.
  numeroX: {
    ...pergunta('number', 'Escolha o valor de X', Array.from({ length: 21 }, (_, index) => ({ index, label: String(index), objects: [] }))),
    min: 0,
    max: 999,
  },
  // Fact or Fiction (`PerguntasRicas.pilhas`): duas opções, cada uma com as
  // cartas da pilha em `objects`, e as cartas do grimório em `cards`.
  pilhasFactOrFiction: {
    ...pergunta('piles', 'Escolha uma pilha', [
      { index: 0, label: 'Pilha 1 (3 cartas)', objects: cartasDoGrimorio.slice(0, 3).map((c) => c.id) },
      { index: 1, label: 'Pilha 2 (2 cartas)', objects: cartasDoGrimorio.slice(3, 5).map((c) => c.id) },
    ]),
    cards: cartasDoGrimorio.slice(0, 5),
  },
  // Vidência (`confirm` da ponte): sim/não sobre UMA carta, que vem em `cards`
  // por estar no grimório; o painel mostra a imagem dela sob o texto.
  confirmarComCarta: {
    ...pergunta('confirm', "Colocar An Offer You Can't Refuse no topo do grimório ou no cemitério?", [
      { index: 0, label: 'Grimório', objects: [] },
      { index: 1, label: 'Cemitério', objects: [] },
    ]),
    cards: [ofertaNoGrimorio],
  },
  // Clicar no Cataracts durante o pagamento: a ponte pergunta a habilidade, sem carta em `objects`.
  habilidadeCataracts: pergunta('pickOne', 'Qual habilidade de Cascading Cataracts?', [
    { index: 0, label: '{T}: Add {C}.', objects: [] },
    { index: 1, label: '{5}, {T}: Add five mana in any combination of colors.', objects: [] },
    { index: 2, label: 'Nenhum', objects: [] },
  ]),
  // "{5}, {T}: cinco em qualquer combinação": dividir 5 mana entre as cores.
  // A sugestão da ponte é tudo em Branco; o painel abre vazio.
  divisaoManaCataracts: {
    ...pergunta('divide', 'Divida 5 mana de Cascading Cataracts entre as cores', [
      { index: 0, label: 'Divisão padrão', objects: [] },
    ]),
    divide: {
      total: 5,
      min: 0,
      unit: 'mana',
      source: cataracts.id,
      targets: ['{W} Branco', '{U} Azul', '{B} Preto', '{R} Vermelho', '{G} Verde'].map((label, i) => ({
        label,
        objects: [],
        players: [],
        max: 5,
        suggested: i === 0 ? 5 : 0,
      })),
    },
  },
  // Declarar atacantes na mesa de três (`FIXTURE_FORGE_ATAQUE`): o motor manda
  // planos inteiros, e as aptas são a união dos `objects`. Abre o modo de
  // ataque; o ataque se monta clicando retrato e criatura, como no jogo.
  ataqueMontado: pergunta('attack', 'Declarar atacantes', [
    {
      index: 0,
      label: 'Atacar com todas',
      objects: [goblinSledder.id, skirkMarauder.id, goblinTaskmaster.id, ...goblinTokens.map((c) => c.id)],
    },
    { index: 1, label: 'Passar', objects: [] },
  ]),
}

// --- Mesa com zona de comando ------------------------------------------------
// A ponte manda a zona de comando do Forge inteira, e lá ficam também as
// cartas de efeito: Monarca, Iniciativa (com a masmorra Undercity), Bênção da
// Cidade, emblemas e efeitos internos como "Keyword Effects" — todas sem tipo
// (`typeLine` ""). Esta mesa tem um de cada, mais comandantes com e sem
// imposto, para conferir os selos e a contagem (`zonaDeComando.ts`).
// Declarada depois das outras mesas para não mudar os ids delas.

const krenkoNoComando = card({
  name: 'Krenko, Mob Boss', controller: LOCAL, zone: 'Command', isCommander: true, commanderTax: 4,
  manaCost: '{2}{R}{R}', manaValue: 4, colors: R, typeLine: 'Legendary Creature — Goblin Warrior',
  power: 3, toughness: 3, basePower: 3, baseToughness: 3, setCode: 'M13', rarity: 'rare',
  oracleText: '{T}: Create X 1/1 red Goblin creature tokens, where X is the number of Goblins you control.',
})
const ghaltaNoComando = card({
  name: 'Ghalta, Primal Hunger', controller: GOSFORD, zone: 'Command', isCommander: true, commanderTax: 2,
  manaCost: '{10}{G}{G}', manaValue: 12, colors: G, typeLine: 'Legendary Creature — Elder Dinosaur',
  power: 12, toughness: 12, basePower: 12, baseToughness: 12, keywords: ['Trample'], setCode: 'RIX', rarity: 'rare',
})
const atraxaNoComando = card({
  name: "Atraxa, Praetors' Voice", controller: IVAN, zone: 'Command', isCommander: true, commanderTax: 0,
  manaCost: '{G}{W}{U}{B}', manaValue: 4, colors: G | U | B, typeLine: 'Legendary Creature — Phyrexian Angel Horror',
  power: 4, toughness: 4, basePower: 4, baseToughness: 4, setCode: 'C16', rarity: 'mythic',
})
/** Carta de efeito como a ponte manda: sem tipo, na zona de comando. */
function efeitoNoComando(name: string, controller: PlayerId): CardView {
  return card({ name, controller, zone: 'Command', typeLine: '' })
}
const comandoLocal = [krenkoNoComando, efeitoNoComando('The Monarch', LOCAL), efeitoNoComando('Keyword Effects', LOCAL)]
const comandoGosford = [
  ghaltaNoComando,
  efeitoNoComando('The Initiative', GOSFORD),
  card({ name: 'Undercity', controller: GOSFORD, zone: 'Command', typeLine: 'Dungeon — Undercity', isToken: true }),
  efeitoNoComando("City's Blessing", GOSFORD),
]
const comandoIvan = [
  atraxaNoComando,
  efeitoNoComando('Emblem — Ajani, Adversary of Tyrants', IVAN),
  efeitoNoComando('Emblem — Ajani, Adversary of Tyrants', IVAN),
  efeitoNoComando('Emblem — Elspeth, Knight-Errant', IVAN),
  efeitoNoComando("Teferi's Protection's Effect", IVAN),
]

/** A mesa de quatro com a zona de comando povoada (`?fixture=forgeComando`). */
export const FIXTURE_FORGE_COMANDO: GameView = {
  ...FIXTURE_FORGE_4P,
  players: FIXTURE_FORGE_4P.players.map((p) =>
    p.id === LOCAL ? { ...p, commanderDamage: [[ghaltaNoComando.id, 16]] } : p,
  ),
  cards: [...FIXTURE_FORGE_4P.cards, ...comandoLocal, ...comandoGosford, ...comandoIvan],
  command: [ids(comandoLocal), ids(comandoGosford), ids(comandoIvan), []],
}

/** As jogadas da mão local (as cartas com `isActionable`), como a ponte rotula. */
const jogadasDaMao = hand
  .filter((c) => c.isActionable)
  .map((c) => ({ label: `${c.typeLine?.includes('Land') === true ? 'Jogar' : 'Conjurar'} ${c.name ?? ''}`, objects: [c.id] }))
const conjurarKrenko = { label: `Conjurar ${krenkoNoComando.name ?? ''}`, objects: [krenkoNoComando.id] }

function prioridadeComando(doKrenko: readonly { label: string; objects: number[] }[]): ChoiceFrame {
  const opcoes = [{ label: 'Passar', objects: [] }, ...doKrenko, ...jogadasDaMao]
  return pergunta('priority', 'Sua vez de agir', opcoes.map((opcao, index) => ({ index, ...opcao })))
}

/**
 * Prioridade com o comandante conjurável e jogada na mão: a aura que respira
 * nas cartas da mão e, abrindo a zona de comando, no Krenko, que é o próprio
 * gatilho, sem o botão "Conjurar X" embaixo (`?fixture=prioridadeComando`).
 * Com duas formas de conjurar, o clique no Krenko abre o menu de desempate
 * por cima da janela (`?fixture=prioridadeComandoDuas`). Fora de
 * `FIXTURE_CHOICES` porque o Krenko é declarado depois dela.
 */
const CHOICES_DO_COMANDO: Readonly<Record<string, ChoiceFrame>> = {
  prioridadeComando: prioridadeComando([conjurarKrenko]),
  prioridadeComandoDuas: prioridadeComando([
    conjurarKrenko,
    { label: `${conjurarKrenko.label}: sem pagar o custo de mana`, objects: [krenkoNoComando.id] },
  ]),
}

// --- Mesa com fase e maldição -------------------------------------------------
// Teferi's Protection pôs em fase um permanente de Ivan (segue na lista do
// campo, só marcado), e você amaldiçoou Ivan com Curse of Opulence: a carta
// fica no seu campo com o selo "Em Ivan", e o canto de Ivan ganha a pílula.

const elfoEmFase = card({
  name: 'Llanowar Elves', controller: IVAN, manaCost: '{G}', manaValue: 1, colors: G,
  typeLine: 'Creature — Elf Druid', power: 1, toughness: 1, basePower: 1, baseToughness: 1,
  setCode: 'M19', rarity: 'common', phasedOut: true,
})
const opulencia = card({
  name: 'Curse of Opulence', controller: LOCAL, manaCost: '{R}', manaValue: 1, colors: R,
  typeLine: 'Enchantment — Aura Curse', setCode: 'C17', rarity: 'uncommon', enchantedPlayer: IVAN,
  oracleText: 'Enchant player\nWhenever enchanted player is attacked, create a Gold token.',
})

/** A mesa de quatro com um permanente em fase e uma maldição (`?fixture=forgeFaseMaldicao`). */
export const FIXTURE_FORGE_FASE_MALDICAO: GameView = {
  ...FIXTURE_FORGE_4P,
  cards: [...FIXTURE_FORGE_4P.cards, elfoEmFase, opulencia],
  battlefield: FIXTURE_FORGE_4P.battlefield.map((campo, assento) =>
    assento === LOCAL ? [...campo, opulencia.id] : assento === IVAN ? [...campo, elfoEmFase.id] : campo,
  ),
}

// --- Mesa com duas faces --------------------------------------------------------
// Seu Delver já transformou (selo "Transformada", a frente no detalhe), seu
// morph aparece pela face real com o selo "Virada", e a Emeria's Call na mão
// mostra o lado terreno no detalhe.

const delverVirado = card({
  name: 'Insectile Aberration', controller: LOCAL, manaCost: '', colors: U,
  typeLine: 'Creature — Human Insect', power: 3, toughness: 2, basePower: 3, baseToughness: 2,
  keywords: ['Flying'], oracleText: 'Flying', setCode: 'ISD', rarity: 'common', transformed: true,
  otherFace: {
    name: 'Delver of Secrets', manaCost: '{U}', typeLine: 'Creature — Human Wizard', colors: U,
    power: 1, toughness: 1, loyalty: null, artKey: 'Delver of Secrets',
    oracleText: 'At the beginning of your upkeep, look at the top card of your library. You may reveal that card. If an instant or sorcery card is revealed this way, transform Delver of Secrets.',
  },
})
const morphDoDono = card({
  name: '', controller: LOCAL, manaCost: '', typeLine: 'Creature', power: 2, toughness: 2,
  faceDown: true, artKey: null, setCode: null,
  realFace: {
    name: 'Den Protector', manaCost: '{1}{G}', typeLine: 'Creature — Human Warrior', colors: G,
    power: 2, toughness: 1, loyalty: null, artKey: 'Den Protector',
    oracleText: 'Creatures with power less than Den Protector\'s power can\'t block it.\nMegamorph {1}{G}',
  },
})
const emeriasCall = card({
  name: 'Emeria\'s Call', controller: LOCAL, manaCost: '{4}{W}{W}{W}', manaValue: 7, colors: W,
  typeLine: 'Sorcery', zone: 'Hand', setCode: 'ZNR', rarity: 'mythic',
  oracleText: 'Create two 4/4 white Angel Warrior creature tokens with flying. Non-Angel creatures you control gain indestructible until your next turn.',
  otherFace: {
    name: 'Emeria, Shattered Skyclave', manaCost: '', typeLine: 'Land', colors: 0,
    power: null, toughness: null, loyalty: null, artKey: 'Emeria, Shattered Skyclave',
    oracleText: 'As Emeria, Shattered Skyclave enters the battlefield, you may pay 3 life. If you don\'t, it enters the battlefield tapped.\n{T}: Add {W}.',
  },
})

/** A mesa de quatro com transformada, morph do dono e MDFC na mão (`?fixture=forgeDuasFaces`). */
export const FIXTURE_FORGE_DUAS_FACES: GameView = {
  ...FIXTURE_FORGE_4P,
  cards: [...FIXTURE_FORGE_4P.cards, delverVirado, morphDoDono, emeriasCall],
  battlefield: FIXTURE_FORGE_4P.battlefield.map((campo, assento) =>
    assento === LOCAL ? [...campo, delverVirado.id, morphDoDono.id] : campo,
  ),
  hands: FIXTURE_FORGE_4P.hands.map((mao, assento) => (assento === LOCAL ? [...mao, emeriasCall.id] : mao)),
}

// --- Mesa com marcadores do jogador, exílio vinculado e escolhas ----------------
// Você tem energia e experiência, Gosford tem rad; seu Oblivion Ring prendeu o
// Sol Ring de Ivan (o detalhe diz quem exilou quem), e o Vanquisher's Banner e
// a Pithing Needle dizem o que foi escolhido ao entrar.

const anelDoExilio = card({
  name: 'Oblivion Ring', controller: LOCAL, manaCost: '{2}{W}', manaValue: 3, colors: W,
  typeLine: 'Enchantment', setCode: 'C13', rarity: 'common',
  oracleText:
    'When Oblivion Ring enters the battlefield, exile another target nonland permanent.\n' +
    "When Oblivion Ring leaves the battlefield, return the exiled card to the battlefield under its owner's control.",
})
const solRingExilado = card({
  name: 'Sol Ring', controller: IVAN, manaCost: '{1}', manaValue: 1, typeLine: 'Artifact',
  zone: 'Exile', setCode: 'C21', rarity: 'uncommon', exiledWith: anelDoExilio.id,
  oracleText: '{T}: Add {C}{C}.',
})
const estandarte = card({
  name: "Vanquisher's Banner", controller: LOCAL, manaCost: '{5}', manaValue: 5, typeLine: 'Artifact',
  setCode: 'XLN', rarity: 'rare', chosenType: 'Elf',
  oracleText:
    "As Vanquisher's Banner enters the battlefield, choose a creature type.\n" +
    'Creatures you control of the chosen type get +1/+1.',
})
const agulha = card({
  name: 'Pithing Needle', controller: GOSFORD, manaCost: '{1}', manaValue: 1, typeLine: 'Artifact',
  setCode: 'M10', rarity: 'rare', namedCards: ['Sol Ring'],
  oracleText:
    'As Pithing Needle enters the battlefield, choose a card name.\n' +
    "Activated abilities of sources with the chosen name can't be activated unless they're mana abilities.",
})

/** A mesa de quatro com marcadores, exílio vinculado e escolhas (`?fixture=forgeInfo`). */
export const FIXTURE_FORGE_INFO: GameView = {
  ...FIXTURE_FORGE_4P,
  players: FIXTURE_FORGE_4P.players.map((p) =>
    p.id === LOCAL
      ? { ...p, counters: [['Energy', 3], ['Experience', 4]] }
      : p.id === GOSFORD
        ? { ...p, counters: [['Rad', 2]] }
        : p,
  ),
  cards: [...FIXTURE_FORGE_4P.cards, anelDoExilio, solRingExilado, estandarte, agulha],
  battlefield: FIXTURE_FORGE_4P.battlefield.map((campo, assento) =>
    assento === LOCAL
      ? [...campo, anelDoExilio.id, estandarte.id]
      : assento === GOSFORD
        ? [...campo, agulha.id]
        : campo,
  ),
  exiles: FIXTURE_FORGE_4P.exiles.map((zona, assento) => (assento === IVAN ? [...zona, solRingExilado.id] : zona)),
}

// --- Mesa com verso impresso e carta sem impressa, viradas ------------------------
// Pedido P7-VERSO (04/12/2026): o terreno Burnwillow Clearing, verso da modal
// Stump Stomp, aparecia como carta montada, virada num padrão próprio. Ele tem
// imagem impressa (o verso, no CDN do Scryfall). A Tok-Tok é a face girada de
// uma carta flip: a imagem impressa é uma só, a da Akki Lavarunner, então ela
// fica sempre na carta montada. As duas viradas, ao lado das Mountains viradas
// da mesa, têm de girar no mesmo padrão das impressas. Declarada por último
// para não mudar os ids das outras mesas.

const burnwillowVirado = card({
  name: 'Burnwillow Clearing', controller: LOCAL, typeLine: 'Land', tapped: true,
  oracleText: 'This land enters tapped.\n{T}: Add {R} or {G}.', setCode: 'MH3', rarity: 'uncommon',
  otherFace: {
    name: 'Stump Stomp', manaCost: '{1}{R/G}', typeLine: 'Sorcery', colors: R | G,
    power: null, toughness: null, loyalty: null, artKey: 'Stump Stomp',
    oracleText: "Target creature you control deals damage equal to its power to target creature or planeswalker you don't control.",
  },
})
const tokTokVirado = card({
  name: 'Tok-Tok, Volcano Born', controller: LOCAL, manaCost: '{3}{R}', manaValue: 4, colors: R,
  typeLine: 'Legendary Creature — Goblin Shaman', power: 2, toughness: 2, basePower: 2, baseToughness: 2,
  keywords: ['Protection from red'], tapped: true, setCode: 'CHK', rarity: 'rare',
  oracleText:
    'Protection from red\n' +
    'If a red source would deal damage to a player, it deals that much damage plus 1 to that player instead.',
})

/** A mesa de quatro com o verso de uma modal e uma flip, viradas (`?fixture=forgeVerso`). */
export const FIXTURE_FORGE_VERSO: GameView = {
  ...FIXTURE_FORGE_4P,
  cards: [...FIXTURE_FORGE_4P.cards, burnwillowVirado, tokTokVirado],
  battlefield: FIXTURE_FORGE_4P.battlefield.map((campo, assento) =>
    assento === LOCAL ? [...campo, burnwillowVirado.id, tokTokVirado.id] : campo,
  ),
}

// --- Mesa de quatro, cada um com o seu comandante ------------------------------
// Sem retrato salvo, o retrato de cada assento é a arte do comandante (pedido
// de 04/12/2026). A Dalia ganha o dela aqui; os outros três são os da mesa com
// zona de comando. Declarada por último para não mudar os ids das outras.

const edgarNoComando = card({
  name: 'Edgar Markov', controller: DALIA, zone: 'Command', isCommander: true, commanderTax: 0,
  manaCost: '{3}{R}{W}{B}', manaValue: 6, colors: W | B | R, typeLine: 'Legendary Creature — Vampire Knight',
  power: 4, toughness: 4, basePower: 4, baseToughness: 4, keywords: ['First strike', 'Haste'], setCode: 'C17',
  rarity: 'mythic',
})

/** A mesa de quatro com um comandante por assento, sem nenhum retrato escolhido (`?fixture=forgeRetratos`). */
export const FIXTURE_FORGE_RETRATOS: GameView = {
  ...FIXTURE_FORGE_4P,
  cards: [...FIXTURE_FORGE_4P.cards, krenkoNoComando, ghaltaNoComando, atraxaNoComando, edgarNoComando],
  command: [[krenkoNoComando.id], [ghaltaNoComando.id], [atraxaNoComando.id], [edgarNoComando.id]],
}

// --- Ataque por montar ---------------------------------------------------------
// A mesa de três no passo de declarar atacantes ANTES de qualquer atacante
// declarado: as criaturas do jogador em pé, e Gosford com um planeswalker, para
// o defensor que não é retrato também aparecer (`?fixture=ataqueMontado`).
// Declarada por último para não mudar os ids das outras.

const lilianaDoGosford = card({
  name: 'Liliana Vess', controller: GOSFORD, manaCost: '{3}{B}{B}', manaValue: 5, colors: B,
  typeLine: 'Legendary Planeswalker — Liliana', loyalty: 5, setCode: 'M10', rarity: 'mythic',
  oracleText:
    '+1: Target player discards a card.\n' +
    '−2: Search your library for a card, then shuffle and put that card on top.\n' +
    '−8: Put all creature cards from all graveyards onto the battlefield under your control.',
})

/** A mesa de três com o ataque ainda por montar (`?fixture=ataqueMontado`). */
export const FIXTURE_FORGE_ATAQUE: GameView = {
  ...FIXTURE_FORGE_3P,
  // Ninguém atacando ainda: o ataque é o jogador que monta.
  cards: [
    ...FIXTURE_FORGE_3P.cards.map((c) => (c.attacking === null ? c : { ...c, tapped: false, attacking: null })),
    lilianaDoGosford,
  ],
  battlefield: FIXTURE_FORGE_3P.battlefield.map((campo, assento) =>
    assento === GOSFORD ? [...campo, lilianaDoGosford.id] : campo,
  ),
  stack: [],
  prompt: 'Declarar atacantes',
  logTail: ['Turn 11 (Player)', 'Player played Mountain (12)'],
}

// --- Metallic Mimic e os Myr --------------------------------------------------
// Pedido P8-WEB (04/12/2026): com o Mimic (tipo Myr) em campo, nada na carta
// dizia que os Myr ficaram +1/+1. Os valores são os do quadro da partida real
// (`tools/forge-ponte/roteiros/metallic-mimic.jsonl`): o Iron Myr entrou depois
// do Mimic e chega 2/2 sobre base 1/1 com um marcador; o Gold Myr já estava e
// fica 1/1 sem marcador. Em volta, os casos que o selo tem de aguentar: um Myr
// virado, uma pilha de fichas com marcador e uma criatura com -1/-1. Declarada
// por último para não mudar os ids das outras mesas.

const MIMIC_ORACLE =
  'As Metallic Mimic enters, choose a creature type.\n' +
  'Metallic Mimic is the chosen type in addition to its other types.\n' +
  'Each other creature you control of the chosen type enters with an additional +1/+1 counter on it.'

const metallicMimic = card({
  name: 'Metallic Mimic', controller: LOCAL, manaCost: '{2}', manaValue: 2, typeLine: 'Artifact Creature — Shapeshifter',
  power: 2, toughness: 1, basePower: 2, baseToughness: 1, oracleText: MIMIC_ORACLE,
  setCode: 'AER', rarity: 'rare', chosenType: 'Myr',
})
const ironMyrComMarcador = card({
  name: 'Iron Myr', controller: LOCAL, manaCost: '{2}', manaValue: 2, typeLine: 'Artifact Creature — Myr',
  power: 2, toughness: 2, basePower: 1, baseToughness: 1, counters: [['+1/+1', 1]],
  oracleText: '{T}: Add {R}.', setCode: 'MRD', rarity: 'common',
})
const goldMyrSemMarcador = card({
  name: 'Gold Myr', controller: LOCAL, manaCost: '{2}', manaValue: 2, typeLine: 'Artifact Creature — Myr',
  power: 1, toughness: 1, basePower: 1, baseToughness: 1, oracleText: '{T}: Add {W}.', setCode: 'MRD', rarity: 'common',
})
const silverMyrVirado = card({
  name: 'Silver Myr', controller: LOCAL, manaCost: '{2}', manaValue: 2, typeLine: 'Artifact Creature — Myr',
  power: 2, toughness: 2, basePower: 1, baseToughness: 1, counters: [['+1/+1', 1]], tapped: true,
  oracleText: '{T}: Add {U}.', setCode: 'MRD', rarity: 'common',
})
const fichasDeMyr = copies(3, {
  name: 'Myr', controller: LOCAL, isToken: true, typeLine: 'Token Artifact Creature — Myr',
  power: 2, toughness: 2, basePower: 1, baseToughness: 1, counters: [['+1/+1', 1]],
})
// Entrou antes do Mimic e levou um -1/-1 de uma fonte com murchar: 2/2 sobre 3/3.
const palladiumMyrMurcho = card({
  name: 'Palladium Myr', controller: LOCAL, manaCost: '{3}', manaValue: 3, typeLine: 'Artifact Creature — Myr',
  power: 2, toughness: 2, basePower: 3, baseToughness: 3, counters: [['-1/-1', 1]],
  oracleText: '{T}: Add {C}{C}.', setCode: 'SOM', rarity: 'uncommon',
})

const novasDoMimic = [
  metallicMimic, ironMyrComMarcador, goldMyrSemMarcador, silverMyrVirado, ...fichasDeMyr, palladiumMyrMurcho,
]
// Os goblins saem; as Mountains viradas ficam, ao lado do Myr virado.
const campoLocalMimic = [...novasDoMimic, ...mountains]
const saemDoMimic = new Set<ObjectId>(ids(localField.filter((c) => !mountains.includes(c))))

/** A mesa de três com o Mimic e os Myr no campo local, na fase principal (`?fixture=forgeMimic`). */
export const FIXTURE_FORGE_MIMIC: GameView = {
  ...FIXTURE_FORGE_3P,
  turn: 6,
  step: 'PrecombatMain',
  stepLabel: 'Main Phase 1',
  phase: 'PrecombatMain',
  cards: [...FIXTURE_FORGE_3P.cards.filter((c) => !saemDoMimic.has(c.id)), ...novasDoMimic],
  battlefield: [ids(campoLocalMimic), ...FIXTURE_FORGE_3P.battlefield.slice(1)],
  stack: [],
  prompt: null,
}

/** O nome da fixture que a URL pode pedir. */
export const FIXTURES: Readonly<Record<string, GameView>> = {
  forge3p: FIXTURE_FORGE_3P,
  ataqueMontado: FIXTURE_FORGE_ATAQUE,
  forge4p: FIXTURE_FORGE_4P,
  forgeAnexos: FIXTURE_FORGE_ANEXOS,
  forgeComando: FIXTURE_FORGE_COMANDO,
  prioridadeComando: FIXTURE_FORGE_COMANDO,
  prioridadeComandoDuas: FIXTURE_FORGE_COMANDO,
  forgeFaseMaldicao: FIXTURE_FORGE_FASE_MALDICAO,
  forgeDuasFaces: FIXTURE_FORGE_DUAS_FACES,
  forgeInfo: FIXTURE_FORGE_INFO,
  forgeVerso: FIXTURE_FORGE_VERSO,
  forgeRetratos: FIXTURE_FORGE_RETRATOS,
  forgeMimic: FIXTURE_FORGE_MIMIC,
  escolhaOrc: FIXTURE_FORGE_ESCOLHAS,
  escolhaVarias: FIXTURE_FORGE_ESCOLHAS,
  escolhaReanimate: FIXTURE_FORGE_ESCOLHAS,
  escolhaDescarte: FIXTURE_FORGE_LIMPEZA,
  escolhaFaixa: FIXTURE_FORGE_ESCOLHAS,
  nomearCarta: FIXTURE_FORGE_3P,
  tutorOpcional: FIXTURE_FORGE_3P,
  tutorComCartas: FIXTURE_FORGE_3P,
  pilhasFactOrFiction: FIXTURE_FORGE_3P,
  confirmarComCarta: FIXTURE_FORGE_3P,
  numeroX: FIXTURE_FORGE_3P,
  palavrasChave: FIXTURE_FORGE_PALAVRAS,
  prioridadeCataracts: FIXTURE_FORGE_CATARACTS,
  pagamentoCataracts: FIXTURE_FORGE_CATARACTS,
  habilidadeCataracts: FIXTURE_FORGE_CATARACTS,
  divisaoManaCataracts: FIXTURE_FORGE_CATARACTS,
}

/** A pergunta que a fixture da URL abre, ou `null`. */
export function choiceFromLocation(search: string): ChoiceFrame | null {
  const name = new URLSearchParams(search).get('fixture')
  if (name === null) return null
  return FIXTURE_CHOICES[name] ?? CHOICES_DO_COMANDO[name] ?? null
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
