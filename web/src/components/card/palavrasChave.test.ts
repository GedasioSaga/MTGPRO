import assert from 'node:assert/strict'
import { test } from 'node:test'

import { ICONES_DE_PALAVRA_CHAVE, keywordBadges, lerPalavraChave } from './palavrasChave.ts'
import type { KeywordIcon } from './palavrasChave.ts'

function icones(keywords: readonly string[]): KeywordIcon[] {
  return keywordBadges(keywords).map((b) => b.icon)
}

test('as 17 palavras do Commander, no formato que a ponte manda (KeywordView.title)', () => {
  const casos: ReadonlyArray<[string, KeywordIcon, string]> = [
    ['Flying', 'flying', 'Voar'],
    ['Deathtouch', 'deathtouch', 'Toque mortífero'],
    ['Indestructible', 'indestructible', 'Indestrutível'],
    ['Menace', 'menace', 'Ameaçar'],
    ['Lifelink', 'lifelink', 'Vínculo com a vida'],
    ['Haste', 'haste', 'Ímpeto'],
    ['Trample', 'trample', 'Atropelar'],
    ['Vigilance', 'vigilance', 'Vigilância'],
    ['First Strike', 'firstStrike', 'Iniciativa'],
    ['Double Strike', 'doubleStrike', 'Golpe duplo'],
    ['Hexproof', 'hexproof', 'Resistência a magia'],
    ['Ward', 'ward', 'Ward'],
    ['Reach', 'reach', 'Alcance'],
    ['Defender', 'defender', 'Defensor'],
    ['Shroud', 'shroud', 'Manto'],
    ['Protection', 'protection', 'Proteção'],
    ['Infect', 'infect', 'Infectar'],
  ]
  for (const [bruta, icone, label] of casos) {
    const badge = lerPalavraChave(bruta)
    assert.ok(badge !== null, bruta)
    assert.equal(badge.icon, icone, bruta)
    assert.equal(badge.label, label, bruta)
    assert.equal(badge.titulo, label, bruta)
  }
  assert.equal(new Set(casos.map(([, icone]) => icone)).size, ICONES_DE_PALAVRA_CHAVE.length)
})

test('caixa e separador não importam', () => {
  for (const bruta of ['FLYING', 'flying', ' Flying ']) assert.equal(lerPalavraChave(bruta)?.icon, 'flying', bruta)
  for (const bruta of ['first strike', 'First strike', 'FirstStrike', 'first_strike', 'FIRST  STRIKE']) {
    assert.equal(lerPalavraChave(bruta)?.icon, 'firstStrike', bruta)
  }
  assert.equal(lerPalavraChave('doublestrike')?.icon, 'doubleStrike')
})

test('Ward: o custo vai para a dica, em qualquer das formas', () => {
  assert.equal(lerPalavraChave('Ward {2}')?.titulo, 'Ward {2}')
  assert.equal(lerPalavraChave('Ward:{2}')?.titulo, 'Ward {2}')
  assert.equal(lerPalavraChave('ward:2')?.titulo, 'Ward {2}')
  assert.equal(lerPalavraChave('Ward {1}{U}')?.titulo, 'Ward {1}{U}')
  // Custo que não é mana: o título do Forge cola um travessão ("Ward—Pay 3 life.").
  assert.equal(lerPalavraChave('Ward—Pay 3 life.')?.titulo, 'Ward — Pay 3 life.')
  assert.equal(lerPalavraChave('Ward')?.titulo, 'Ward')
  assert.equal(lerPalavraChave('Ward {4}')?.icon, 'ward')
})

test('Proteção: a cor traduzida; o que não sei traduzir sai citado', () => {
  const vermelho = lerPalavraChave('Protection from red')
  assert.equal(vermelho?.icon, 'protection')
  assert.equal(vermelho?.titulo, 'Proteção contra vermelho')
  assert.equal(lerPalavraChave('Protection from Black')?.titulo, 'Proteção contra preto')
  assert.equal(lerPalavraChave('Protection from everything')?.titulo, 'Proteção contra tudo')
  assert.equal(lerPalavraChave('Protection from Demons')?.titulo, 'Proteção (Protection from Demons)')
})

test('duas proteções viram um ícone só, uma linha por instância na dica', () => {
  const badges = keywordBadges(['Protection from black', 'Protection from red', 'Protection from red'])
  assert.equal(badges.length, 1)
  assert.equal(badges[0].icon, 'protection')
  assert.equal(badges[0].titulo, 'Proteção contra preto\nProteção contra vermelho')
})

test('variante com parâmetro cai no ícone da palavra-base', () => {
  assert.equal(lerPalavraChave('Hexproof from blue')?.icon, 'hexproof')
  assert.equal(lerPalavraChave('Hexproof from blue')?.titulo, 'Resistência a magia (Hexproof from blue)')
  assert.equal(lerPalavraChave('Trample Over Planeswalkers')?.icon, 'trample')
})

test('palavra desconhecida não ganha ícone nenhum', () => {
  for (const bruta of ['Annihilator 2', 'Prowess', 'Flash', 'Toxic 2', 'Islandwalk', '', '   ', 'Flyingfoo', 'Reachable', 'Wardens']) {
    assert.equal(lerPalavraChave(bruta), null, JSON.stringify(bruta))
  }
  assert.deepEqual(icones(['Annihilator 2', 'Cascade']), [])
})

test('ordem da carta é a da lista, não a de chegada; repetida vira uma só', () => {
  assert.deepEqual(icones(['Haste', 'Flying', 'Deathtouch', 'Flying']), ['flying', 'deathtouch', 'haste'])
})

test('palavra concedida por outra carta conta igual à impressa (Demônio com menace, lifelink e haste)', () => {
  assert.deepEqual(icones(['Flying', 'Menace', 'Lifelink', 'Haste']), ['flying', 'menace', 'lifelink', 'haste'])
})

test('Akroma: sete palavras, seis ícones (as duas proteções se juntam)', () => {
  const akroma = ['Flying', 'First Strike', 'Vigilance', 'Trample', 'Haste', 'Protection from black', 'Protection from red']
  assert.deepEqual(icones(akroma), ['flying', 'trample', 'firstStrike', 'protection', 'vigilance', 'haste'])
})

test('lembrado por referência: o mesmo array devolve o mesmo resultado, sem recalcular', () => {
  const keywords = ['Flying', 'Lifelink']
  const primeiro = keywordBadges(keywords)
  assert.equal(keywordBadges(keywords), primeiro)
  const copia = [...keywords]
  assert.notEqual(keywordBadges(copia), primeiro)
  assert.deepEqual(keywordBadges(copia), primeiro)
  assert.equal(keywordBadges([]).length, 0)
  assert.equal(keywordBadges([]), keywordBadges([]))
})
