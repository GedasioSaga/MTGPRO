import assert from 'node:assert/strict'
import { test } from 'node:test'

import type { Baralho, CartaCatalogo, EntradaDeck } from './deckModel.ts'
import type { RegrasDoFormato, Violacao } from './deckValidation.ts'
import {
  cartasDaCurva,
  coresDoTerreno,
  metricaDeCores,
  regrasNoPainel,
  rotuloDaDiferenca,
  simbolosDoCusto,
} from './analiseDoBaralho.ts'

function carta(nome: string, extra: Partial<CartaCatalogo> = {}): CartaCatalogo {
  return {
    chave: `oid-${nome.toLowerCase()}`,
    oracleId: `oid-${nome.toLowerCase()}`,
    nome,
    manaCost: '',
    manaValue: 0,
    colors: [],
    colorIdentity: [],
    typeLine: 'Creature',
    rarity: 'common',
    setCode: '',
    playable: true,
    unsupportedReason: null,
    imageArtCrop: null,
    imageNormal: null,
    oracleText: '',
    legalities: {},
    ...extra,
  }
}

function entrada(c: CartaCatalogo, quantidade = 1): EntradaDeck {
  return { carta: c, quantidade, printingId: null, imagemEscolhida: null }
}

function baralho(partes: Partial<Baralho>): Baralho {
  return {
    id: 'b1',
    nome: 'Demônios',
    formato: 'commander',
    principal: [],
    reserva: [],
    comandante: null,
    atualizadoEm: '2026-12-04T00:00:00.000Z',
    ...partes,
  }
}

const COMMANDER: RegrasDoFormato = {
  slug: 'commander',
  nome: 'Commander',
  minimo: 100,
  exato: 100,
  maxCopias: 1,
  exigeComandante: true,
  checaLegalidade: true,
  identidadeDeCor: true,
  somenteComuns: false,
}

const CASUAL: RegrasDoFormato = {
  slug: 'casual',
  nome: 'Casual',
  minimo: 40,
  exato: null,
  maxCopias: null,
  exigeComandante: false,
  checaLegalidade: false,
  identidadeDeCor: false,
  somenteComuns: false,
}

// ---------------------------------------------------------------------------
// Símbolos nos custos
// ---------------------------------------------------------------------------

test('simbolos do custo contam cada simbolo colorido, generico nao conta', () => {
  assert.deepEqual(simbolosDoCusto('{2}{B}{B}{R}'), { W: 0, U: 0, B: 2, R: 1, G: 0 })
  assert.deepEqual(simbolosDoCusto(''), { W: 0, U: 0, B: 0, R: 0, G: 0 })
  assert.deepEqual(simbolosDoCusto('{X}{C}{S}'), { W: 0, U: 0, B: 0, R: 0, G: 0 })
})

test('simbolos do custo: hibrido conta para as duas cores, phyrexiano e {2/B} para a sua', () => {
  assert.deepEqual(simbolosDoCusto('{B/R}{B/R}'), { W: 0, U: 0, B: 2, R: 2, G: 0 })
  assert.deepEqual(simbolosDoCusto('{B/P}{2/G}'), { W: 0, U: 0, B: 1, R: 0, G: 1 })
})

test('simbolos do custo: carta de duas faces conta so a face da frente', () => {
  assert.deepEqual(simbolosDoCusto('{1}{B} // {3}{R}{R}'), { W: 0, U: 0, B: 1, R: 0, G: 0 })
})

// ---------------------------------------------------------------------------
// Que cor o terreno gera
// ---------------------------------------------------------------------------

const UBR = ['U', 'B', 'R'] as const

test('terreno basico gera a cor do tipo, mesmo sem texto', () => {
  assert.deepEqual([...coresDoTerreno(carta('Swamp', { typeLine: 'Basic Land — Swamp' }), UBR)], ['B'])
})

test('terreno com "Add" gera as cores citadas, so as da identidade', () => {
  const sulfurous = carta('Sulfurous Springs', {
    typeLine: 'Land',
    oracleText: '{T}: Add {C}.\n{T}: Add {B} or {R}. Sulfurous Springs deals 1 damage to you.',
  })
  assert.deepEqual([...coresDoTerreno(sulfurous, UBR)].sort(), ['B', 'R'])
  const savana = carta('Savannah', { typeLine: 'Land — Forest Plains', oracleText: '({T}: Add {G} or {W}.)' })
  assert.deepEqual([...coresDoTerreno(savana, UBR)], [])
})

test('terreno com tipo de basico gera a cor do tipo (Blood Crypt)', () => {
  const cripta = carta('Blood Crypt', { typeLine: 'Land — Swamp Mountain', oracleText: '({T}: Add {B} or {R}.)\nAs Blood Crypt enters…' })
  assert.deepEqual([...coresDoTerreno(cripta, UBR)].sort(), ['B', 'R'])
})

test('terreno de "qualquer cor" gera todas as cores da identidade', () => {
  const torre = carta('Command Tower', {
    typeLine: 'Land',
    oracleText: "{T}: Add one mana of any color in your commander's color identity.",
  })
  assert.deepEqual([...coresDoTerreno(torre, UBR)].sort(), ['B', 'R', 'U'])
})

test('terreno que busca outro gera as cores dos tipos buscados (fetch)', () => {
  const mire = carta('Bloodstained Mire', {
    typeLine: 'Land',
    oracleText: '{T}, Pay 1 life, Sacrifice Bloodstained Mire: Search your library for a Swamp or Mountain card, put it onto the battlefield, then shuffle.',
  })
  assert.deepEqual([...coresDoTerreno(mire, UBR)].sort(), ['B', 'R'])
})

test('terreno que so gera incolor nao gera cor', () => {
  const pedreira = carta('Rogue\'s Passage', { typeLine: 'Land', oracleText: '{T}: Add {C}.' })
  assert.deepEqual([...coresDoTerreno(pedreira, UBR)], [])
})

// ---------------------------------------------------------------------------
// Métrica de cores do baralho
// ---------------------------------------------------------------------------

const belakor = carta("Be'lakor, the Dark Master", {
  typeLine: 'Legendary Creature — Demon Noble',
  manaCost: '{2}{U}{B}{R}',
  colorIdentity: ['U', 'B', 'R'],
})

test('metrica de cores: identidade do comandante, simbolos e terrenos por cor', () => {
  const b = baralho({
    comandante: entrada(belakor),
    principal: [
      entrada(carta('Griselbrand', { manaCost: '{4}{B}{B}{B}{B}', colorIdentity: ['B'] })),
      entrada(carta('Terminate', { typeLine: 'Instant', manaCost: '{B}{R}', colorIdentity: ['B', 'R'] })),
      entrada(carta('Swamp', { typeLine: 'Basic Land — Swamp' }), 16),
      entrada(carta('Mountain', { typeLine: 'Basic Land — Mountain' }), 10),
      entrada(carta('Command Tower', { typeLine: 'Land', oracleText: "{T}: Add one mana of any color in your commander's color identity." })),
    ],
    reserva: [entrada(carta('Counterspell', { typeLine: 'Instant', manaCost: '{U}{U}' }))],
  })
  const m = metricaDeCores(b)
  assert.deepEqual(m.cores, ['U', 'B', 'R'])
  assert.equal(m.daIdentidadeDoComandante, true)
  // O comandante entra nos símbolos; a reserva não.
  assert.deepEqual(m.simbolos, { W: 0, U: 1, B: 6, R: 2, G: 0 })
  assert.equal(m.totalDeSimbolos, 9)
  assert.deepEqual(m.fontes, { W: 0, U: 1, B: 17, R: 11, G: 0 })
  assert.equal(m.terrenos, 27)
  assert.equal(m.terrenosSemDados, 0)
  assert.deepEqual(m.semUso, [])
})

test('metrica de cores: cor da identidade sem simbolo e sem terreno vira "sem uso"', () => {
  // Vermelho só na identidade (pelo texto), nunca no custo.
  const comandante = carta('Comandante Preto', {
    typeLine: 'Legendary Creature — Demon',
    manaCost: '{3}{B}',
    colorIdentity: ['B', 'R'],
  })
  const b = baralho({
    comandante: entrada(comandante),
    principal: [entrada(carta('Swamp', { typeLine: 'Basic Land — Swamp' }), 5)],
  })
  const m = metricaDeCores(b)
  assert.deepEqual(m.semUso, ['R'])
})

test('metrica de cores: sem comandante, a identidade e a do baralho', () => {
  const b = baralho({
    formato: 'modern',
    principal: [entrada(carta('Lightning Bolt', { typeLine: 'Instant', manaCost: '{R}', colorIdentity: ['R'] }), 4)],
  })
  const m = metricaDeCores(b)
  assert.deepEqual(m.cores, ['R'])
  assert.equal(m.daIdentidadeDoComandante, false)
  assert.deepEqual(m.simbolos.R, 4)
})

test('metrica de cores: terreno sem texto e sem tipo basico conta como sem dados', () => {
  const b = baralho({
    comandante: entrada(belakor),
    principal: [
      entrada(carta('Bloodstained Mire', { typeLine: 'Land' })),
      entrada(carta('Swamp', { typeLine: 'Basic Land — Swamp' }), 3),
    ],
  })
  const m = metricaDeCores(b)
  assert.equal(m.terrenos, 4)
  assert.equal(m.terrenosSemDados, 1)
  assert.equal(m.fontes.B, 3)
})

// ---------------------------------------------------------------------------
// Regras do formato no painel
// ---------------------------------------------------------------------------

test('regras no painel: Commander em dia mostra cada regra conferida, todas ok', () => {
  const regras = regrasNoPainel([], COMMANDER, 100)
  assert.deepEqual(
    regras.map((r) => [r.id, r.tom]),
    [
      ['tamanho', 'ok'],
      ['comandante', 'ok'],
      ['legalidade', 'ok'],
      ['identidade', 'ok'],
      ['copias', 'ok'],
    ],
  )
  assert.equal(regras.find((r) => r.id === 'copias')?.titulo, 'Uma cópia de cada')
})

test('regras no painel: faltar carta e aviso, sobrar e erro', () => {
  const falta: Violacao = { codigo: 'tamanho', chave: null, mensagem: 'deck tem 96 cartas, Commander exige exatamente 100' }
  const [tamanho] = regrasNoPainel([falta], COMMANDER, 96)
  assert.equal(tamanho?.tom, 'aviso')
  assert.equal(tamanho?.titulo, 'Faltam 4 cartas')
  assert.deepEqual(tamanho?.detalhes, [falta.mensagem])

  const sobra: Violacao = { codigo: 'tamanho', chave: null, mensagem: 'deck tem 101 cartas, Commander exige exatamente 100' }
  const [demais] = regrasNoPainel([sobra], COMMANDER, 101)
  assert.equal(demais?.tom, 'erro')
  assert.equal(demais?.titulo, 'Sobra 1 carta')
})

test('rotulo da diferenca: verbo e substantivo concordam com o numero', () => {
  assert.equal(rotuloDaDiferenca(99, 100), 'Falta 1 carta')
  assert.equal(rotuloDaDiferenca(96, 100), 'Faltam 4 cartas')
  assert.equal(rotuloDaDiferenca(101, 100), 'Sobra 1 carta')
  assert.equal(rotuloDaDiferenca(103, 100), 'Sobram 3 cartas')
})

test('regras no painel: violacoes viram erro com as mensagens da validacao', () => {
  const violacoes: Violacao[] = [
    { codigo: 'identidade', chave: 'a', mensagem: 'Counterspell está fora da identidade BR' },
    { codigo: 'identidade', chave: 'b', mensagem: 'Brainstorm está fora da identidade BR' },
    { codigo: 'legalidade', chave: 'c', mensagem: 'Mana Crypt é banida em Commander' },
  ]
  const regras = regrasNoPainel(violacoes, COMMANDER, 100)
  const identidade = regras.find((r) => r.id === 'identidade')
  assert.equal(identidade?.tom, 'erro')
  assert.equal(identidade?.titulo, '2 fora da identidade de cor')
  assert.deepEqual(identidade?.detalhes, [violacoes[0]?.mensagem, violacoes[1]?.mensagem])
  const legalidade = regras.find((r) => r.id === 'legalidade')
  assert.equal(legalidade?.tom, 'erro')
  assert.equal(legalidade?.titulo, '1 carta proibida em Commander')
})

test('regras no painel: formato sem limite nem legalidade so confere o tamanho', () => {
  assert.deepEqual(
    regrasNoPainel([], CASUAL, 40).map((r) => r.id),
    ['tamanho'],
  )
})

// ---------------------------------------------------------------------------
// Cartas de cada coluna da curva
// ---------------------------------------------------------------------------

test('cartas da curva: nomes por coluna, como a curva conta (terreno fora, 7+ junto)', () => {
  const colunas = cartasDaCurva([
    entrada(carta('Sol Ring', { typeLine: 'Artifact', manaValue: 1 })),
    entrada(carta('Terminate', { typeLine: 'Instant', manaValue: 2 })),
    entrada(carta('Bedevil', { typeLine: 'Instant', manaValue: 3 })),
    entrada(carta('Griselbrand', { manaValue: 8 })),
    entrada(carta('Archfiend', { manaValue: 7 })),
    entrada(carta('Swamp', { typeLine: 'Basic Land — Swamp' }), 16),
  ])
  assert.equal(colunas.length, 8)
  assert.deepEqual(colunas[1], ['Sol Ring'])
  assert.deepEqual(colunas[2], ['Terminate'])
  assert.deepEqual(colunas[7], ['Archfiend', 'Griselbrand'])
  assert.deepEqual(colunas[0], [])
})
