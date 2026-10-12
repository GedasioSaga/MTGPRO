import assert from 'node:assert/strict'
import { test } from 'node:test'

import {
  analisarTexto,
  dobrarNome,
  ehLinkDoMoxfield,
  frenteDoNome,
  normalizarNomeDeCarta,
  separarImpressao,
} from './deckText.ts'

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
