import assert from 'node:assert/strict'
import { test } from 'node:test'

import type { Baralho, CartaCatalogo, EntradaDeck } from './deckModel.ts'
import { cartaForaDoCatalogo } from './deckModel.ts'
import {
  analisarTexto,
  dobrarNome,
  ehLinkDoMoxfield,
  exportarDck,
  frenteDoNome,
  nomeDeArquivoDoBaralho,
  nomeDoDck,
  nomeNoForge,
  normalizarNomeDeCarta,
  separarImpressao,
} from './deckText.ts'
import { resolverLinhas } from './resolverImportacao.ts'
import type { DependenciasDeResolucao } from './resolverImportacao.ts'

/** As cinco cartas do print do usuário, como o Moxfield as escreve (UMA barra). */
const DUAS_FACES_DO_MOXFIELD = [
  'Urabrask / The Great Work',
  'Birgi, God of Storytelling / Harnfel, Horn of Bounty',
  'Merchant of the Vale / Haggle',
  'Shatterskull Smashing / Shatterskull, the Hammer Pass',
  'Valakut Awakening / Valakut Stoneforge',
]

test('Copy for Moxfield: uma barra vira duas, coleção e número ficam guardados', () => {
  const { linhas, erros } = analisarTexto('1 Urabrask / The Great Work (MOM) 169')
  assert.deepEqual(erros, [])
  assert.equal(linhas.length, 1)
  assert.equal(linhas[0].nome, 'Urabrask // The Great Work')
  assert.equal(linhas[0].quantidade, 1)
  assert.equal(linhas[0].colecao, 'MOM')
  assert.equal(linhas[0].coletor, '169')
  assert.equal(linhas[0].zona, 'principal')
})

test('as cinco cartas de duas faces do print saem no formato do catálogo', () => {
  const texto = DUAS_FACES_DO_MOXFIELD.map((n) => `1 ${n}`).join('\n')
  const nomes = analisarTexto(texto).linhas.map((l) => l.nome)
  assert.deepEqual(nomes, [
    'Urabrask // The Great Work',
    'Birgi, God of Storytelling // Harnfel, Horn of Bounty',
    'Merchant of the Vale // Haggle',
    'Shatterskull Smashing // Shatterskull, the Hammer Pass',
    'Valakut Awakening // Valakut Stoneforge',
  ])
})

test('Copy for Arena: Commander, Companion, Deck e Sideboard com (SET) 123', () => {
  const texto = [
    'Commander',
    '1 Birgi, God of Storytelling (KHM) 123',
    '',
    'Companion',
    '1 Lurrus of the Dream-Den (IKO) 226',
    '',
    'Deck',
    '1 Lightning Bolt (M10) 146',
    '1 Shatterskull Smashing (ZNR) 161',
    '',
    'Sideboard',
    '2 Duress (M19) 94',
  ].join('\n')
  const { linhas, erros } = analisarTexto(texto)
  assert.deepEqual(erros, [])
  assert.deepEqual(
    linhas.map((l) => [l.zona, l.nome, l.colecao, l.coletor]),
    [
      ['comandante', 'Birgi, God of Storytelling', 'KHM', '123'],
      ['reserva', 'Lurrus of the Dream-Den', 'IKO', '226'],
      ['principal', 'Lightning Bolt', 'M10', '146'],
      ['principal', 'Shatterskull Smashing', 'ZNR', '161'],
      ['reserva', 'Duress', 'M19', '94'],
    ],
  )
})

test('Arena: o bloco About com "Name" não vira carta', () => {
  const { linhas, erros } = analisarTexto('About\nName Meu Deck\n\nDeck\n4 Lightning Bolt')
  assert.deepEqual(erros, [])
  assert.deepEqual(linhas.map((l) => l.nome), ['Lightning Bolt'])
})

test('Copy for MTGO: a linha em branco separa o sideboard', () => {
  const texto = '4 Lightning Bolt\n20 Mountain\n36 Goblin Guide\n\n2 Duress\n1 Pyroblast'
  const { linhas } = analisarTexto(texto)
  assert.deepEqual(
    linhas.map((l) => [l.zona, l.nome]),
    [
      ['principal', 'Lightning Bolt'],
      ['principal', 'Mountain'],
      ['principal', 'Goblin Guide'],
      ['reserva', 'Duress'],
      ['reserva', 'Pyroblast'],
    ],
  )
})

test('MTGO de Commander: a carta sozinha que fecha 100 é o comandante', () => {
  const texto = '60 Mountain\n39 Lightning Bolt\n\n1 Urabrask / The Great Work'
  const { linhas } = analisarTexto(texto)
  assert.equal(linhas.at(-1)?.zona, 'comandante')
  assert.equal(linhas.at(-1)?.nome, 'Urabrask // The Great Work')
})

test('Copy Plain Text: só "1 Nome", tudo no principal', () => {
  const texto = '1 Merchant of the Vale / Haggle\n1 Valakut Awakening / Valakut Stoneforge\n3 Island'
  const { linhas, erros } = analisarTexto(texto)
  assert.deepEqual(erros, [])
  assert.ok(linhas.every((l) => l.zona === 'principal' && l.colecao === null))
  assert.deepEqual(linhas.map((l) => l.quantidade), [1, 1, 3])
})

test('lista com linhas em branco por gosto não manda carta para a reserva', () => {
  const texto = '20 Mountain\n\n20 Lightning Bolt\n\n20 Goblin Guide'
  assert.ok(analisarTexto(texto).linhas.every((l) => l.zona === 'principal'))
})

test('.dek do MTGO (Download for MTGO): Quantity, Sideboard e Name', () => {
  const xml = [
    '<?xml version="1.0" encoding="utf-8"?>',
    '<Deck xmlns:xsd="http://www.w3.org/2001/XMLSchema">',
    '  <NetDeckID>0</NetDeckID>',
    '  <Cards CatID="12345" Quantity="4" Sideboard="false" Name="Lightning Bolt" />',
    '  <Cards CatID="67890" Quantity="1" Sideboard="false" Name="Urabrask / The Great Work" />',
    '  <Cards CatID="11111" Quantity="2" Sideboard="true" Name="Kozilek&apos;s Return" />',
    '</Deck>',
  ].join('\n')
  const { linhas, erros } = analisarTexto(xml)
  assert.deepEqual(erros, [])
  assert.deepEqual(
    linhas.map((l) => [l.zona, l.quantidade, l.nome]),
    [
      ['principal', 4, 'Lightning Bolt'],
      ['principal', 1, 'Urabrask // The Great Work'],
      ['reserva', 2, "Kozilek's Return"],
    ],
  )
})

test('.dck do Forge: cabeçalho entre colchetes, metadado e nome cortado na barra vertical', () => {
  const texto = '[metadata]\nName=Burn\n[Main]\n4 Lightning Bolt|M10|1\n20 Mountain\n[Sideboard]\n2 Duress|M19\n[Commander]\n1 Birgi, God of Storytelling|KHM'
  const { linhas, erros } = analisarTexto(texto)
  assert.deepEqual(erros, [])
  assert.deepEqual(
    linhas.map((l) => [l.zona, l.nome, l.colecao]),
    [
      ['principal', 'Lightning Bolt', 'M10'],
      ['principal', 'Mountain', null],
      ['reserva', 'Duress', 'M19'],
      ['comandante', 'Birgi, God of Storytelling', 'KHM'],
    ],
  )
})

test('Maybeboard fica de fora e é contado', () => {
  const { linhas, ignoradas } = analisarTexto('Deck\n4 Lightning Bolt\n\nMaybeboard\n1 Fireblast\n1 Price of Progress')
  assert.deepEqual(linhas.map((l) => l.nome), ['Lightning Bolt'])
  assert.equal(ignoradas, 2)
})

test('anotações do Moxfield e foil saem do nome', () => {
  assert.deepEqual(separarImpressao('Sol Ring (C21) 263 *F* #Ramp #!Commander'), {
    nome: 'Sol Ring',
    colecao: 'C21',
    coletor: '263',
  })
  assert.deepEqual(separarImpressao('Lightning Bolt (PLST) M10-146'), {
    nome: 'Lightning Bolt',
    colecao: 'PLST',
    coletor: 'M10-146',
  })
})

test('linha ruim vira erro com número, e quantidade absurda é recusada', () => {
  const { erros } = analisarTexto('4 Lightning Bolt\n500 Mountain')
  assert.equal(erros.length, 1)
  assert.equal(erros[0].numero, 2)
})

test('nome: normalizar barras, dobrar caixa e acento, achar a frente', () => {
  assert.equal(normalizarNomeDeCarta('Fire/Ice'), 'Fire // Ice')
  assert.equal(normalizarNomeDeCarta('Fire  //  Ice'), 'Fire // Ice')
  assert.equal(dobrarNome("Lim-Dûl's Vault"), dobrarNome("lim-dul's vault"))
  assert.equal(dobrarNome('JÖTUN GRUNT'), 'jotun grunt')
  assert.equal(frenteDoNome('Urabrask / The Great Work'), 'Urabrask')
  assert.equal(frenteDoNome('Lightning Bolt'), 'Lightning Bolt')
})

test('link do Moxfield é reconhecido para o diálogo explicar o caminho do texto', () => {
  assert.equal(ehLinkDoMoxfield('https://www.moxfield.com/decks/oEWXWHM5eEGMmopExLWRCA'), true)
  assert.equal(ehLinkDoMoxfield('4 Lightning Bolt'), false)
})

// ---------------------------------------------------------------------------
// .dck do Forge: o "+" de foil, seções desconhecidas e a exportação
// ---------------------------------------------------------------------------

test('o "+" de foil do Forge sai do nome (Samut do Krenko, Desperate Ritual)', () => {
  const { linhas, erros } = analisarTexto(
    ['[Main]', "1 Samut, Hazoret's Champion+|OTJ|[219]", '1 Desperate Ritual+|MMA|[110]', '1 Arcane Signet|C21|[234]'].join(
      '\n',
    ),
  )
  assert.deepEqual(erros, [])
  assert.deepEqual(
    linhas.map((l) => [l.nome, l.colecao]),
    [
      ["Samut, Hazoret's Champion", 'OTJ'],
      ['Desperate Ritual', 'MMA'],
      ['Arcane Signet', 'C21'],
    ],
  )
  // Sem coleção também: o `+` ainda é marca, não nome.
  assert.equal(separarImpressao('Lightning Bolt+').nome, 'Lightning Bolt')
})

test('[Attractions] do .dck é seção fora do baralho, não carta nem comandante', () => {
  const texto = [
    '[metadata]',
    'Name=Mr. House, President and CEO',
    '[Main]',
    '99 Mountain',
    '[Commander]',
    '1 Mr. House, President and CEO|PIP|[421]',
    '[Attractions]',
    '1 Drop Tower|UNF|[209f]',
    '1 Ferris Wheel|UNF|[210]',
  ].join('\n')
  const { linhas, ignoradas } = analisarTexto(texto)
  assert.deepEqual(
    linhas.filter((l) => l.zona === 'comandante').map((l) => l.nome),
    ['Mr. House, President and CEO'],
  )
  assert.equal(linhas.some((l) => l.nome.includes('Attractions') || l.nome === 'Drop Tower'), false)
  assert.equal(ignoradas, 2)
})

test('nomeDoDck lê o Name= do [metadata]; sem ele, null', () => {
  assert.equal(nomeDoDck('[metadata]\r\nName=Krenko, Mob Boss\r\n[Main]\r\n1 Mountain'), 'Krenko, Mob Boss')
  assert.equal(nomeDoDck('[Main]\n1 Mountain'), null)
  assert.equal(nomeDoDck('[metadata]\nName=   \n[Main]'), null)
})

function cartaDe(nome: string, oracleText = ''): CartaCatalogo {
  return {
    ...cartaForaDoCatalogo(nome),
    chave: nome.toLowerCase(),
    playable: true,
    unsupportedReason: null,
    oracleText,
    foraDoCatalogo: undefined,
  }
}

function entrada(nome: string, quantidade = 1, oracleText = ''): EntradaDeck {
  return { carta: cartaDe(nome, oracleText), quantidade, printingId: null, imagemEscolhida: null }
}

/** Texto de regras de duas faces como o catálogo guarda (copiado de `/api/cards/lookup`). */
const ORACULO = {
  delver:
    'Delver of Secrets {U}\nCreature — Human Wizard\nAt the beginning of your upkeep, look at the top card of your library.\n//\nInsectile Aberration\nCreature — Human Insect\nFlying',
  fireIce:
    'Fire {1}{R}\nInstant\nFire deals 2 damage divided as you choose among one or two targets.\n//\nIce {1}{U}\nInstant\nTap target permanent.\nDraw a card.',
  agadeem:
    "Agadeem's Awakening {X}{B}{B}{B}\nSorcery\nReturn from your graveyard to the battlefield any number of target creature cards.\n//\nAgadeem, the Undercrypt\nLand\n{T}: Add {B}.",
  bonecrusher:
    'Bonecrusher Giant {2}{R}\nCreature — Giant\nWhenever this creature becomes the target of a spell, this creature deals 2 damage.\n//\nStomp {1}{R}\nInstant — Adventure\nDamage can’t be prevented this turn.',
  annex:
    'Unholy Annex {2}{B}\nEnchantment — Room\nAt the beginning of your end step, draw a card.\n//\nRitual Chamber {3}{B}{B}\nEnchantment — Room\nWhen you unlock this door, create a 6/6 black Demon.',
  commit:
    'Commit {3}{U}\nInstant\nPut target spell or nonland permanent into its owner’s library second from the top.\n//\nMemory {4}{U}{U}\nSorcery\nAftermath',
} as const

const COMMANDER: Baralho = {
  id: 'b1',
  nome: 'Krenko, Mob Boss',
  formato: 'commander',
  comandante: entrada('Krenko, Mob Boss'),
  principal: [
    entrada('Mountain', 30),
    entrada('Delver of Secrets // Insectile Aberration', 1, ORACULO.delver),
    entrada('Fire // Ice', 1, ORACULO.fireIce),
    entrada("Agadeem's Awakening // Agadeem, the Undercrypt", 1, ORACULO.agadeem),
    entrada('Goblin Bombardment'),
  ],
  reserva: [entrada('Red Elemental Blast', 2)],
  atualizadoEm: '2026-12-02T00:00:00.000Z',
}

/** Imita o servidor: lookup exato sem caixa e busca larga por substring do nome. */
function catalogoFalso(cartas: readonly CartaCatalogo[]): DependenciasDeResolucao {
  const igual = (a: string, b: string): boolean => a.toLowerCase() === b.toLowerCase()
  return {
    async buscarPorNomes(nomes) {
      return {
        cartas: cartas.filter((c) => nomes.some((n) => igual(n, c.nome))),
        ausentes: nomes.filter((n) => !cartas.some((c) => igual(n, c.nome))),
      }
    },
    async buscarPorTexto(texto) {
      return cartas.filter((c) => c.nome.toLowerCase().includes(texto.toLowerCase())).map((c) => c.nome)
    },
    async buscarImpressao() {
      return null
    },
  }
}

test('nomeNoForge espelha a ponte: dupla face, modal, aventura e flip pela frente; dividida e Room inteiras', () => {
  const nome = (n: string, oraculo = ''): string => nomeNoForge(cartaDe(n, oraculo))
  assert.equal(nome('Delver of Secrets // Insectile Aberration', ORACULO.delver), 'Delver of Secrets')
  assert.equal(nome("Agadeem's Awakening // Agadeem, the Undercrypt", ORACULO.agadeem), "Agadeem's Awakening")
  assert.equal(nome('Bonecrusher Giant // Stomp', ORACULO.bonecrusher), 'Bonecrusher Giant')
  assert.equal(nome('Fire // Ice', ORACULO.fireIce), 'Fire // Ice')
  assert.equal(nome('Unholy Annex // Ritual Chamber', ORACULO.annex), 'Unholy Annex // Ritual Chamber')
  assert.equal(nome('Commit // Memory', ORACULO.commit), 'Commit // Memory')
  // Sem texto de regras (salvo antes do campo, ou fora do catálogo) vale a frente.
  assert.equal(nome('Kazandu Mammoth // Kazandu Valley'), 'Kazandu Mammoth')
  assert.equal(nome('Goblin Bombardment'), 'Goblin Bombardment')
})

test('exportarDck sai com o nome do Forge; analisarTexto + resolver devolvem o A // B completo', async () => {
  const dck = exportarDck(COMMANDER)
  assert.match(dck, /^\[metadata\]\nName=Krenko, Mob Boss\n\[Main\]\n/)
  assert.equal(nomeDoDck(dck), 'Krenko, Mob Boss')
  // Como nos .dck reais do Forge: dupla face só pela frente, dividida inteira.
  assert.match(dck, /^1 Delver of Secrets$/m)
  assert.match(dck, /^1 Agadeem's Awakening$/m)
  assert.match(dck, /^1 Fire \/\/ Ice$/m)
  assert.equal(/Insectile|Undercrypt/.test(dck), false)

  const { linhas, erros, ignoradas } = analisarTexto(dck)
  assert.deepEqual(erros, [])
  assert.equal(ignoradas, 0)
  const catalogo = [
    ...COMMANDER.principal,
    ...COMMANDER.reserva,
    ...(COMMANDER.comandante === null ? [] : [COMMANDER.comandante]),
  ].map((e) => e.carta)
  const { resolvidas, naoAchadas } = await resolverLinhas(linhas, catalogoFalso(catalogo), { impressoes: false })
  assert.deepEqual(naoAchadas, [])
  const porZona = (zona: string): [string, number][] =>
    resolvidas
      .filter((r) => r.linha.zona === zona)
      .map((r): [string, number] => [r.carta.nome, r.linha.quantidade])
      .sort((a, b) => a[0].localeCompare(b[0], 'en'))
  assert.deepEqual(porZona('comandante'), [['Krenko, Mob Boss', 1]])
  assert.deepEqual(porZona('principal'), [
    ["Agadeem's Awakening // Agadeem, the Undercrypt", 1],
    ['Delver of Secrets // Insectile Aberration', 1],
    ['Fire // Ice', 1],
    ['Goblin Bombardment', 1],
    ['Mountain', 30],
  ])
  assert.deepEqual(porZona('reserva'), [['Red Elemental Blast', 2]])
})

test('exportarDck: comandante de dupla face vai ao [Commander] pela frente', () => {
  const esika = entrada(
    'Esika, God of the Tree // The Prismatic Bridge',
    1,
    'Esika, God of the Tree {1}{G}{G}\nLegendary Creature — God\nVigilance\n//\nThe Prismatic Bridge {W}{U}{B}{R}{G}\nLegendary Enchantment\nAt the beginning of your upkeep, reveal cards.',
  )
  assert.match(exportarDck({ ...COMMANDER, comandante: esika }), /\[Commander\]\n1 Esika, God of the Tree\n$/)
})

test('exportarDck é determinístico e não abre linha com nome de baralho de duas linhas', () => {
  const embaralhado: Baralho = { ...COMMANDER, nome: 'Linha 1\nLinha 2', principal: [...COMMANDER.principal].reverse() }
  const a = exportarDck(embaralhado)
  assert.equal(a, exportarDck({ ...embaralhado, principal: COMMANDER.principal }))
  assert.equal(nomeDoDck(a), 'Linha 1 Linha 2')
  assert.equal(analisarTexto(a).erros.length, 0)
})

test('exportarDck de baralho vazio, sem comandante nem reserva — caso do campo opcional ausente', () => {
  const vazio: Baralho = { id: 'v', nome: '', formato: 'modern', principal: [], reserva: [], comandante: null, atualizadoEm: '' }
  const dck = exportarDck(vazio)
  assert.equal(dck, '[metadata]\nName=baralho\n[Main]\n')
  assert.deepEqual(analisarTexto(dck).linhas, [])
})

test('exportarDck leva a carta fora do catálogo pelo nome, e ela volta igual', () => {
  const comFora: Baralho = { ...COMMANDER, principal: [...COMMANDER.principal, { ...entrada('x'), carta: cartaForaDoCatalogo('Kindred Judgment') }] }
  const nomes = analisarTexto(exportarDck(comFora)).linhas.map((l) => l.nome)
  assert.ok(nomes.includes('Kindred Judgment'))
})

test('nome de arquivo do baralho: sem caractere proibido, sem reservado, nunca vazio', () => {
  assert.equal(nomeDeArquivoDoBaralho('Krenko, Mob Boss', 'dck'), 'Krenko, Mob Boss.dck')
  assert.equal(nomeDeArquivoDoBaralho('A/B: "c"?*<>|', 'txt'), 'A B c.txt')
  assert.equal(nomeDeArquivoDoBaralho('  ...  ', 'txt'), 'baralho.txt')
  assert.equal(nomeDeArquivoDoBaralho('CON', 'dck'), 'CON_.dck')
  assert.equal(nomeDeArquivoDoBaralho('fim com ponto.', 'dck'), 'fim com ponto.dck')
  assert.equal(nomeDeArquivoDoBaralho('x'.repeat(300), 'txt').length, 80 + '.txt'.length)
})
