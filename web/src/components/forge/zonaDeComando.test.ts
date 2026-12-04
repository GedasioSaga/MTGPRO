import assert from 'node:assert/strict'
import { test } from 'node:test'

import type { CardView, GameView, PlayerView } from '../../types/protocol.ts'
import { buildMatchState, comandanteVistoDe, esquecerMesa } from './matchState.ts'
import {
  classificarNoComando,
  descricaoDoSelo,
  lerZonaDeComando,
  mesmosSelos,
  nomeDoEmblema,
  rotuloDoSelo,
  textoDoImposto,
} from './zonaDeComando.ts'

/** Uma carta completa; cada caso só diz o que a distingue. */
function carta(parcial: Partial<CardView> & { id: number }): CardView {
  return {
    name: `Carta ${parcial.id}`,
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
    controller: 0,
    owner: 0,
    zone: 'Command',
    artKey: null,
    rarity: null,
    setCode: null,
    isLegalTarget: false,
    isActionable: false,
    isCommander: false,
    commanderTax: null,
    ...parcial,
  }
}

// O que a ponte manda na zona de comando do Forge (`Tradutor.java::carta`):
// o comandante é carta de verdade; Monarca, Iniciativa, Bênção da Cidade,
// emblemas e os efeitos internos são `Card` de `GamePieceType.EFFECT`
// (`Player.java::createMonarchEffect` etc.), sem tipo — `typeLine` chega "".
const krenko = carta({
  id: 1, name: 'Krenko, Mob Boss', typeLine: 'Legendary Creature — Goblin Warrior',
  isCommander: true, commanderTax: 4, artKey: 'Krenko, Mob Boss',
})
const monarca = carta({ id: 2, name: 'The Monarch', typeLine: '' })
const palavrasChave = carta({ id: 3, name: 'Keyword Effects', typeLine: '' })

function jogador(id: number): PlayerView {
  return {
    id, name: `Jogador ${id + 1}`, life: 40, poison: 0,
    manaPool: { colored: [0, 0, 0, 0, 0], colorless: 0 },
    handCount: 0, libraryCount: 90, graveyardCount: 0, exileCount: 0,
    landsPlayedThisTurn: 0, maxLandsPerTurn: 1,
    hasLost: false, isActive: id === 0, hasPriority: id === 0, commanderDamage: [],
  }
}

/** Duelo: o assento 0 com comandante, Monarca e um efeito interno; o 1 sem zona de comando nenhuma. */
function mesa(cartas: readonly CardView[], comando: number[][]): GameView {
  return {
    turn: 5, step: 'PrecombatMain', stepLabel: 'Main 1', phase: 'PrecombatMain', activePlayer: 0, priorityPlayer: 0,
    outcome: 'Ongoing', players: [jogador(0), jogador(1)], cards: cartas.map((c) => ({ ...c })),
    battlefield: [[], []], hands: [[], []], graveyards: [[], []], exiles: [[], []],
    command: comando, stack: [], prompt: null, logTail: [],
  }
}

test('a contagem da zona de comando conta so carta de verdade, nao os efeitos do motor', () => {
  esquecerMesa()
  const estado = buildMatchState(mesa([krenko, monarca, palavrasChave], [[1, 2, 3], []]), {}, 0)
  assert.equal(estado.seats[0]?.commandCount, 1)
  assert.equal(estado.seats[1]?.commandCount, 0)
})

test('o assento expoe o comandante que esta na zona de comando, com o imposto', () => {
  esquecerMesa()
  const estado = buildMatchState(mesa([krenko, monarca, palavrasChave], [[1, 2, 3], []]), {}, 0)
  const nomes = estado.seats[0]?.comandantesNoComando.map((c) => `${c.name} +${c.commanderTax}`)
  assert.deepEqual(nomes, ['Krenko, Mob Boss +4'])
  assert.deepEqual(estado.seats[0]?.selosDeComando, [{ tipo: 'monarca' }])
})

test('jogador sem zona de comando no view (motor sem Commander) nao quebra e fica vazio', () => {
  esquecerMesa()
  // `command` com menos posições que jogadores: o assento 1 não tem entrada.
  const estado = buildMatchState(mesa([], [[]]), {}, 0)
  const outro = estado.seats[1]
  assert.equal(outro?.commandCount, 0)
  assert.deepEqual(outro?.comandantesNoComando, [])
  assert.deepEqual(outro?.selosDeComando, [])
})

test('quadro identico reaproveita o assento: os selos nao viram objeto novo a cada quadro', () => {
  esquecerMesa()
  const primeiro = buildMatchState(mesa([krenko, monarca, palavrasChave], [[1, 2, 3], []]), {}, 0)
  const segundo = buildMatchState(mesa([krenko, monarca, palavrasChave], [[1, 2, 3], []]), {}, 0)
  assert.equal(segundo.seats[0], primeiro.seats[0])
})

// --- Classificação pura -----------------------------------------------------

const iniciativa = carta({ id: 4, name: 'The Initiative', typeLine: '' })
const undercity = carta({ id: 5, name: 'Undercity', typeLine: 'Dungeon — Undercity', isToken: true })
const bencao = carta({ id: 6, name: "City's Blessing", typeLine: '' })
const ajani = carta({ id: 7, name: 'Emblem — Ajani, Adversary of Tyrants', typeLine: '' })
const ajani2 = carta({ id: 8, name: 'Emblem — Ajani, Adversary of Tyrants', typeLine: '' })
const elspeth = carta({ id: 9, name: 'Emblem - Elspeth, Knight-Errant', typeLine: null })
const efeitoDeMagica = carta({ id: 10, name: "Teferi's Protection's Effect", typeLine: null })
const oculta = carta({ id: 11, name: null, typeLine: null })
const naoComandante = carta({ id: 12, name: 'Lurking Roper', typeLine: 'Creature — Horror' })

test('cada objeto da zona de comando cai na especie certa', () => {
  assert.equal(classificarNoComando(krenko), 'comandante')
  assert.equal(classificarNoComando(monarca), 'monarca')
  assert.equal(classificarNoComando(iniciativa), 'iniciativa')
  assert.equal(classificarNoComando(undercity), 'masmorra')
  assert.equal(classificarNoComando(bencao), 'bencao')
  assert.equal(classificarNoComando(ajani), 'emblema')
  assert.equal(classificarNoComando(elspeth), 'emblema')
  assert.equal(classificarNoComando(palavrasChave), 'efeito')
  assert.equal(classificarNoComando(efeitoDeMagica), 'efeito')
  // Oculta: sem nome não há como saber, e conta como carta.
  assert.equal(classificarNoComando(oculta), 'carta')
  assert.equal(classificarNoComando(naoComandante), 'carta')
})

test('emblema perde o prefixo; sem nome depois dele, fica nulo', () => {
  assert.equal(nomeDoEmblema('Emblem — Ajani, Adversary of Tyrants'), 'Ajani, Adversary of Tyrants')
  assert.equal(nomeDoEmblema('Emblem - Elspeth, Knight-Errant'), 'Elspeth, Knight-Errant')
  assert.equal(nomeDoEmblema('Emblem'), null)
})

test('a zona lida separa comandantes, conta so carta e junta emblemas iguais', () => {
  const lida = lerZonaDeComando([
    ajani, krenko, palavrasChave, bencao, undercity, iniciativa, monarca, ajani2, elspeth, efeitoDeMagica, naoComandante,
  ])
  assert.deepEqual(lida.comandantes.map((c) => c.id), [1])
  assert.equal(lida.cartas, 2)
  assert.deepEqual(lida.selos, [
    { tipo: 'monarca' },
    { tipo: 'iniciativa' },
    { tipo: 'masmorra', nome: 'Undercity' },
    { tipo: 'bencao' },
    { tipo: 'emblema', nome: 'Ajani, Adversary of Tyrants', quantos: 2 },
    { tipo: 'emblema', nome: 'Elspeth, Knight-Errant', quantos: 1 },
  ])
})

test('zona vazia, ou so de efeitos, nao conta nada e nao tem selo', () => {
  assert.deepEqual(lerZonaDeComando([]), { comandantes: [], selos: [], cartas: 0 })
  assert.deepEqual(lerZonaDeComando([palavrasChave, efeitoDeMagica]), { comandantes: [], selos: [], cartas: 0 })
})

test('selos iguais por conteudo sao os mesmos; quantidade ou nome diferente nao', () => {
  assert.ok(mesmosSelos([{ tipo: 'monarca' }], [{ tipo: 'monarca' }]))
  assert.ok(!mesmosSelos([{ tipo: 'monarca' }], [{ tipo: 'iniciativa' }]))
  assert.ok(!mesmosSelos([{ tipo: 'emblema', nome: 'A', quantos: 1 }], [{ tipo: 'emblema', nome: 'A', quantos: 2 }]))
  assert.ok(!mesmosSelos([{ tipo: 'masmorra', nome: 'Undercity' }], [{ tipo: 'masmorra', nome: 'Tomb of Annihilation' }]))
  assert.ok(!mesmosSelos([{ tipo: 'monarca' }], []))
})

test('imposto aparece so quando ja custa mais', () => {
  assert.equal(textoDoImposto(4), '+4')
  assert.equal(textoDoImposto(0), null)
  assert.equal(textoDoImposto(null), null)
})

test('rotulo curto na pilula, frase inteira no title', () => {
  assert.equal(rotuloDoSelo({ tipo: 'monarca' }), 'Monarca')
  assert.equal(rotuloDoSelo({ tipo: 'bencao' }), 'Bênção da Cidade')
  assert.equal(rotuloDoSelo({ tipo: 'masmorra', nome: 'Undercity' }), 'Undercity')
  assert.equal(rotuloDoSelo({ tipo: 'emblema', nome: 'Ajani, Adversary of Tyrants', quantos: 2 }), 'Ajani ×2')
  assert.equal(rotuloDoSelo({ tipo: 'emblema', nome: null, quantos: 1 }), 'Emblema')
  assert.match(descricaoDoSelo({ tipo: 'monarca' }, 'Gosford'), /^Gosford é o Monarca/)
  assert.equal(
    descricaoDoSelo({ tipo: 'emblema', nome: 'Ajani, Adversary of Tyrants', quantos: 2 }, 'Ivan'),
    'Ivan: Emblema de Ajani, Adversary of Tyrants (2)',
  )
})

// O retrato do jogador sem retrato salvo é a arte do comandante (pedido de
// 04/12/2026). O nome precisa sobreviver ao comandante sair da zona de comando.

test('o assento guarda o nome do comandante, mesmo depois que ele sai da zona de comando', () => {
  esquecerMesa()
  const noComando = buildMatchState(mesa([krenko, monarca], [[1, 2], []]), {}, 0)
  assert.equal(noComando.seats[0]?.comandante, 'Krenko, Mob Boss')
  assert.equal(noComando.seats[1]?.comandante, null)
  assert.equal(comandanteVistoDe(0), 'Krenko, Mob Boss')

  // Voltou para a mão: a ponte esconde o nome (oponente olhando) e a zona de
  // comando fica só com o Monarca.
  const escondido: CardView = { ...krenko, name: null, zone: 'Hand', artKey: null }
  const naMao = buildMatchState(mesa([escondido, monarca], [[2], []]), {}, 0)
  assert.deepEqual(naMao.seats[0]?.comandantesNoComando, [])
  assert.equal(naMao.seats[0]?.comandante, 'Krenko, Mob Boss')
})

test('comandante visto no campo tambem conta; a mesa nova esquece', () => {
  esquecerMesa()
  const ghalta = carta({ id: 7, name: 'Ghalta, Primal Hunger', owner: 1, controller: 1, zone: 'Battlefield', isCommander: true })
  const estado = buildMatchState(mesa([ghalta], [[], []]), {}, 0)
  assert.equal(estado.seats[1]?.comandante, 'Ghalta, Primal Hunger')
  esquecerMesa()
  assert.equal(comandanteVistoDe(1), null)
})

test('sem comandante na mesa (Duelo), o assento nao tem comandante', () => {
  esquecerMesa()
  const naoComandante = carta({ id: 8, name: 'Goblin Guide', zone: 'Battlefield' })
  const estado = buildMatchState(mesa([naoComandante], [[], []]), {}, 0)
  assert.equal(estado.seats[0]?.comandante, null)
  assert.equal(comandanteVistoDe(0), null)
})
