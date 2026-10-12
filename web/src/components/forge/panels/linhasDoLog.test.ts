import assert from 'node:assert/strict'
import { test } from 'node:test'
import type { CardView } from '../../../types/protocol.ts'
import {
  acumularCauda,
  cartasCitadas,
  HISTORICO_VAZIO,
  inicioDaJanela,
  lerLinha,
  linhasNovas,
  nomesCitados,
  novoIndice,
  registrarCartas,
  siglaDoPasso,
} from './linhasDoLog.ts'
import type { HistoricoDoLog, IndiceDeNomes, LinhaLida } from './linhasDoLog.ts'

function carta(id: number, name: string | null, overrides: Partial<CardView> = {}): CardView {
  return {
    id,
    name,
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
    zone: 'Battlefield',
    artKey: name,
    rarity: null,
    setCode: null,
    isLegalTarget: false,
    isActionable: false,
    isCommander: false,
    commanderTax: null,
    ...overrides,
  }
}

function indiceCom(...nomes: string[]): IndiceDeNomes {
  const indice = novoIndice()
  registrarCartas(indice, nomes.map((nome, i) => carta(i + 1, nome)))
  return indice
}

const JOGADORES = ['Goblin Onslaught', 'Azorius Control']

test('lerLinha separa turno, passo e texto do formato do motor MTGPRO', () => {
  assert.deepEqual(lerLinha('T30 Main 1: joga Plains'), {
    tipo: 'acao',
    turno: 30,
    passo: 'Main 1',
    texto: 'joga Plains',
  })
  // Dois-pontos DENTRO do texto não confundem o prefixo.
  assert.deepEqual(lerLinha('T10 Main 1: Tranquil Cove dispara: When Tranquil Cove enters'), {
    tipo: 'acao',
    turno: 10,
    passo: 'Main 1',
    texto: 'Tranquil Cove dispara: When Tranquil Cove enters',
  })
})

test('lerLinha reconhece o marco de turno dos dois motores', () => {
  assert.deepEqual(lerLinha('T29 Untap: turno 29 — Goblin Onslaught'), {
    tipo: 'turno',
    turno: 29,
    jogador: 'Goblin Onslaught',
  })
  assert.deepEqual(lerLinha('Turn 11 (Player)'), { tipo: 'turno', turno: 11, jogador: 'Player' })
  // Linha do Forge sem prefixo continua sendo ação, com o texto inteiro.
  assert.deepEqual(lerLinha('Player played Mountain (12)'), {
    tipo: 'acao',
    turno: null,
    passo: null,
    texto: 'Player played Mountain (12)',
  })
})

test('siglaDoPasso usa as siglas da trilha de fases', () => {
  assert.equal(siglaDoPasso('Main 1'), 'M1')
  assert.equal(siglaDoPasso('Declare Attackers'), 'DA')
  assert.equal(siglaDoPasso('End Step'), 'ET')
  assert.equal(siglaDoPasso('Untap'), 'UT')
})

test('nomesCitados acha uma e duas cartas, sem repetir', () => {
  const indice = indiceCom('Mountain', 'Mogg Fanatic', 'Ember Hauler', 'Tranquil Cove')
  assert.deepEqual(nomesCitados('joga Mountain', indice, JOGADORES), ['Mountain'])
  assert.deepEqual(nomesCitados('conjura Mogg Fanatic e Ember Hauler', indice, JOGADORES), [
    'Mogg Fanatic',
    'Ember Hauler',
  ])
  assert.deepEqual(
    nomesCitados('Tranquil Cove dispara: When Tranquil Cove enters the battlefield', indice, JOGADORES),
    ['Tranquil Cove'],
  )
})

test('nomesCitados prefere o nome mais longo e respeita fronteira de palavra', () => {
  const indice = indiceCom('Goblin', 'Raging Goblin', 'Goblin Guide', 'Opt')
  assert.deepEqual(nomesCitados('Raging Goblin ataca', indice, []), ['Raging Goblin'])
  assert.deepEqual(nomesCitados('Goblin Guide ataca', indice, []), ['Goblin Guide'])
  // "Opt" dentro de "Options" não é a carta.
  assert.deepEqual(nomesCitados('Options abertas', indice, []), [])
})

test('nome de jogador nunca vira carta, mesmo quando uma carta tem o mesmo começo', () => {
  const indice = indiceCom('Goblin', 'Raging Goblin')
  assert.deepEqual(
    nomesCitados('Raging Goblin causa 1 de dano a Goblin Onslaught (vida: 13)', indice, JOGADORES),
    ['Raging Goblin'],
  )
})

test('nome com vírgula e apóstrofo casa inteiro', () => {
  const indice = indiceCom("Krenko's Command", 'Eluge, the Shoreless Sea')
  assert.deepEqual(nomesCitados("lança Krenko's Command", indice, []), ["Krenko's Command"])
  assert.deepEqual(nomesCitados('Eluge, the Shoreless Sea foi destruída.', indice, []), [
    'Eluge, the Shoreless Sea',
  ])
})

test('cartasCitadas usa o id do texto quando o Forge o escreve', () => {
  const montanha = carta(12, 'Mountain')
  const fichas = [carta(198, 'Goblin Token'), carta(199, 'Goblin Token'), carta(200, 'Goblin Token')]
  const porId = Object.fromEntries([montanha, ...fichas].map((c) => [c.id, c]))
  const indice = novoIndice()

  const jogou = 'Player played Mountain (12)'
  assert.deepEqual(cartasCitadas(lerLinha(jogou), jogou, indice, porId, []).map((c) => c.id), [12])

  // Três fichas de mesmo nome viram UMA miniatura.
  const atacou = 'Player assigned Goblin Token (200), Goblin Token (199) and Goblin Token (198) to attack Gosford.'
  assert.deepEqual(cartasCitadas(lerLinha(atacou), atacou, indice, porId, []).map((c) => c.id), [200])
})

test('cartasCitadas não cita carta em marco de turno', () => {
  const indice = indiceCom('Goblin Onslaught')
  const linha = 'T9 Untap: turno 9 — Goblin Onslaught'
  assert.deepEqual(cartasCitadas(lerLinha(linha), linha, indice, {}, []), [])
})

test('registrarCartas ignora carta oculta e não troca cópia com arte por cópia sem', () => {
  const indice = novoIndice()
  registrarCartas(indice, [carta(1, null), carta(2, 'Island', { faceDown: true })])
  assert.equal(indice.cartaPorNome.size, 0)

  registrarCartas(indice, [carta(3, 'Island')])
  registrarCartas(indice, [carta(4, 'Island', { artKey: null })])
  assert.equal(indice.cartaPorNome.get('Island')?.id, 3)
})

// ---------------------------------------------------------------------------
// Acúmulo
// ---------------------------------------------------------------------------

const semCartas = (): CardView[] => []

function acumular(h: HistoricoDoLog, cauda: string[], teto = 500): HistoricoDoLog {
  return acumularCauda(h, cauda, semCartas, teto)
}

test('linhasNovas conta só o que passou da sobreposição', () => {
  const h = acumular(HISTORICO_VAZIO, ['a', 'b', 'c'])
  assert.equal(linhasNovas(h.entradas, ['b', 'c', 'd', 'e']), 2)
  assert.equal(linhasNovas(h.entradas, ['a', 'b', 'c']), 0)
  // Sem sobreposição: o servidor pulou mais que a janela.
  assert.equal(linhasNovas(h.entradas, ['x', 'y']), 2)
})

test('acumularCauda numera em posição absoluta e mantém o objeto sem novidade', () => {
  const h1 = acumular(HISTORICO_VAZIO, ['a', 'b', 'c'])
  const h2 = acumular(h1, ['b', 'c', 'd'])
  assert.deepEqual(h2.entradas.map((e) => [e.seq, e.bruta]), [
    [0, 'a'],
    [1, 'b'],
    [2, 'c'],
    [3, 'd'],
  ])
  // A linha antiga é o MESMO objeto: a linha já desenhada não re-renderiza.
  assert.equal(h2.entradas[0], h1.entradas[0])
  assert.equal(acumular(h2, ['c', 'd']), h2)
})

test('acumularCauda corta pelo teto sem renumerar', () => {
  let h = HISTORICO_VAZIO
  for (let i = 0; i < 10; i += 1) h = acumular(h, [`linha ${i}`], 4)
  assert.deepEqual(h.entradas.map((e) => e.seq), [6, 7, 8, 9])
  assert.equal(h.proximoSeq, 10)
})

test('a sigla do passo só aparece quando o passo muda', () => {
  const h = acumular(HISTORICO_VAZIO, [
    'T3 Untap: turno 3 — Goblin Onslaught',
    'T3 Main 1: joga Mountain',
    'T3 Main 1: Mountain produz mana',
    'T3 Declare Attackers: Raging Goblin ataca Azorius Control',
  ])
  assert.deepEqual(h.entradas.map((e) => e.mostraPasso), [false, true, false, true])
})

test('inicioDaJanela recua até o marco de turno mais próximo', () => {
  const linhas = [
    'T1 Untap: turno 1 — A',
    'T1 Main 1: joga Mountain',
    'T2 Untap: turno 2 — B',
    'T2 Main 1: joga Island',
    'T2 Main 1: Island produz mana',
    'T2 Main 1: lança Opt',
  ]
  const h = acumular(HISTORICO_VAZIO, linhas)
  // Janela de 2 começaria em "Island produz mana"; recua ao marco do turno 2.
  assert.equal(inicioDaJanela(h.entradas, 2), 2)
  // Janela maior que o histórico começa do zero.
  assert.equal(inicioDaJanela(h.entradas, 50), 0)
  // Sem marco por perto, fica onde a conta mandou.
  const semMarco = acumular(HISTORICO_VAZIO, Array.from({ length: 100 }, (_, i) => `T1 Main 1: linha ${i}`))
  assert.equal(inicioDaJanela(semMarco.entradas, 10), 90)
})

test('acumularCauda resolve as cartas da linha uma vez, quando ela chega', () => {
  const vistas: string[] = []
  const citadas = (lida: LinhaLida, bruta: string): CardView[] => {
    vistas.push(bruta)
    return lida.tipo === 'acao' ? [carta(1, 'Mountain')] : []
  }
  const h1 = acumularCauda(HISTORICO_VAZIO, ['T1 Main 1: joga Mountain'], citadas, 500)
  acumularCauda(h1, ['T1 Main 1: joga Mountain', 'T1 Main 1: Mountain produz mana'], citadas, 500)
  assert.deepEqual(vistas, ['T1 Main 1: joga Mountain', 'T1 Main 1: Mountain produz mana'])
  assert.equal(h1.entradas[0].cartas[0].name, 'Mountain')
})
