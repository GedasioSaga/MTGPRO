import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { test } from 'node:test'

import { counterBadges, counterKind, keywordBadges } from './cardVisuals.ts'
import type { KeywordIcon } from './cardVisuals.ts'
import { COLECOES_DO_KEYRUNE, VERSAO_DO_KEYRUNE } from './colecoesKeyrune.ts'
import {
  classeDaColecao,
  classeDaPalavraChave,
  classeDaRaridade,
  classeDoMarcador,
  classeDoTipo,
  rotuloDaColecao,
} from './simbolos.ts'

// As duas fontes vêm do npm, então a lista de classes que EXISTEM é a do CSS
// instalado. Classe inventada não quebra o build: desenha um glifo vazio (Mana)
// ou o genérico (Keyrune) na tela. Este teste é o que pega.
const CSS_DA_MANA = readFileSync(
  new URL('../../../node_modules/mana-font/css/mana.css', import.meta.url),
  'utf8',
)
const CSS_DO_KEYRUNE = readFileSync(
  new URL('../../../node_modules/keyrune/css/keyrune.css', import.meta.url),
  'utf8',
)
const PACOTE_DO_KEYRUNE = JSON.parse(
  readFileSync(new URL('../../../node_modules/keyrune/package.json', import.meta.url), 'utf8'),
) as { version: string }

/** Nome de classe só tem `[a-z0-9-]`, então entra no regex sem escapar. */
function existeNo(css: string, classe: string): boolean {
  return new RegExp(`\\.${classe}(?![\\w-])`).test(css)
}

function marcador(rawKind: string, count = 1) {
  const [badge] = counterBadges({ counters: [[rawKind, count]] })
  assert.ok(badge, rawKind)
  return badge
}

test('cada palavra-chave com badge tem o glifo oficial na Mana font', () => {
  const icones: KeywordIcon[] = [
    'flying',
    'haste',
    'vigilance',
    'trample',
    'deathtouch',
    'lifelink',
    'firstStrike',
    'doubleStrike',
    'menace',
    'defender',
  ]
  for (const icone of icones) {
    const classe = classeDaPalavraChave(icone)
    assert.match(classe, /^ms-ability-/, icone)
    assert.ok(existeNo(CSS_DA_MANA, classe), `${classe} não existe em mana.css`)
  }
  // Do jeito que o motor manda a palavra-chave até a classe.
  const [golpe] = keywordBadges(['First Strike'])
  assert.equal(classeDaPalavraChave(golpe.icon), 'ms-ability-first-strike')
})

test('marcador com ícone oficial: toda classe existe no CSS instalado', () => {
  const tipos = [
    'plusoneplusone', 'minusoneminusone', 'loyalty', 'charge', 'stun', 'shield', 'time',
    'lore', 'doom', 'fungus', 'ki', 'verse', 'flood', 'arrow', 'brick', 'devotion', 'echo',
    'flame', 'gold', 'mining', 'muster', 'pin', 'slime', 'vortex',
  ]
  for (const tipo of tipos) {
    const classe = classeDoMarcador(tipo)
    assert.ok(classe !== null, tipo)
    assert.ok(existeNo(CSS_DA_MANA, classe), `${classe} não existe em mana.css`)
  }
})

test('veneno e marcador sem glifo continuam em sigla', () => {
  assert.equal(classeDoMarcador('poison'), null)
  assert.equal(classeDoMarcador('oil'), null)
  // Chave que é nome de propriedade de objeto não pode achar nada.
  assert.equal(classeDoMarcador('constructor'), null)
  assert.equal(marcador('Poison').label, 'PSN')
})

// Os nomes do Forge são os de `CounterEnumType.getName()` no forge-game
// 2.0.16: `+1/+1`, `-1/-1` e o nome do enum capitalizado nos outros.
test('os nomes do Forge e do motor próprio chegam à mesma chave', () => {
  assert.equal(counterKind('+1/+1'), 'plusoneplusone')
  assert.equal(counterKind('PlusOnePlusOne'), 'plusoneplusone')
  assert.equal(counterKind('-1/-1'), 'minusoneminusone')
  assert.equal(counterKind('MinusOneMinusOne'), 'minusoneminusone')
  assert.equal(counterKind('Loyalty'), 'loyalty')
  assert.equal(counterKind('Shield'), 'shield')
  assert.equal(counterKind('Time'), 'time')
})

test('+1/+1 e -1/-1 do Forge não viram o mesmo marcador genérico', () => {
  const mais = marcador('+1/+1', 2)
  const menos = marcador('-1/-1', 1)
  assert.deepEqual(
    { kind: mais.kind, label: mais.label, tone: mais.tone, count: mais.count },
    { kind: 'plusoneplusone', label: '+1/+1', tone: 'plus', count: 2 },
  )
  assert.equal(menos.tone, 'minus')
  assert.equal(classeDoMarcador(mais.kind), 'ms-counter-plus')
  assert.equal(classeDoMarcador(menos.kind), 'ms-counter-minus')
  assert.equal(classeDoMarcador(marcador('Loyalty', 4).kind), 'ms-counter-loyalty')
})

test('marcador desconhecido mantém a sigla e a chave normalizada', () => {
  const ovo = marcador('Egg', 3)
  assert.equal(ovo.kind, 'egg')
  assert.equal(ovo.label, 'EGG')
  assert.equal(ovo.tone, 'neutral')
  assert.equal(classeDoMarcador(ovo.kind), null)
})

test('marcador zerado some', () => {
  assert.deepEqual(counterBadges({ counters: [['+1/+1', 0]] }), [])
})

test('tipos do filtro do editor têm glifo; os outros não', () => {
  for (const tipo of ['creature', 'instant', 'sorcery', 'artifact', 'enchantment', 'planeswalker', 'land', 'battle']) {
    const classe = classeDoTipo(tipo)
    assert.equal(classe, `ms-${tipo}`)
    assert.ok(existeNo(CSS_DA_MANA, `${classe}`), `${classe} não existe em mana.css`)
  }
  assert.equal(classeDoTipo('Creature'), 'ms-creature')
  assert.equal(classeDoTipo('kindred'), null)
})

test('coroa de comandante e flashback existem na fonte', () => {
  for (const classe of ['ms-commander', 'ms-flashback', 'ms-loyalty-start']) {
    assert.ok(existeNo(CSS_DA_MANA, classe), `${classe} não existe em mana.css`)
  }
})

test('coleção conhecida vira a classe do Keyrune, em qualquer caixa', () => {
  assert.equal(classeDaColecao('LTR'), 'ss-ltr')
  assert.equal(classeDaColecao('ltr'), 'ss-ltr')
  assert.equal(classeDaColecao(' msc '), 'ss-msc')
  for (const codigo of ['ltr', 'ltc', 'msc', 'hoc', 'lea', 'xdnd']) {
    const classe = classeDaColecao(codigo)
    assert.ok(classe !== null && existeNo(CSS_DO_KEYRUNE, classe), codigo)
  }
})

test('coleção desconhecida ou ausente cai no texto', () => {
  assert.equal(classeDaColecao('zzz'), null)
  assert.equal(classeDaColecao(''), null)
  assert.equal(classeDaColecao(null), null)
  assert.equal(classeDaColecao(undefined), null)
  // Modificador do pacote não é coleção.
  assert.equal(classeDaColecao('grad'), null)
  assert.equal(classeDaColecao('mythic'), null)
})

test('a lista gerada é a do CSS instalado', () => {
  assert.equal(VERSAO_DO_KEYRUNE, PACOTE_DO_KEYRUNE.version, 'rode scripts/gerar-colecoes-keyrune.mjs')
  const noCss = new Set([...CSS_DO_KEYRUNE.matchAll(/\.ss-([a-z0-9]+):before\b/g)].map((m) => m[1]))
  assert.equal(COLECOES_DO_KEYRUNE.size, noCss.size, 'rode scripts/gerar-colecoes-keyrune.mjs')
  for (const codigo of COLECOES_DO_KEYRUNE) assert.ok(noCss.has(codigo), codigo)
})

test('raridade do Scryfall e do motor pinta o símbolo', () => {
  assert.equal(classeDaRaridade('mythic'), 'ss-mythic')
  assert.equal(classeDaRaridade('Mythic'), 'ss-mythic')
  assert.equal(classeDaRaridade('Common'), 'ss-common')
  assert.equal(classeDaRaridade('uncommon'), 'ss-uncommon')
  assert.equal(classeDaRaridade('rare'), 'ss-rare')
  assert.equal(classeDaRaridade('special'), 'ss-timeshifted')
  assert.equal(classeDaRaridade('bonus'), 'ss-timeshifted')
  assert.equal(classeDaRaridade(null), null)
  assert.equal(classeDaRaridade('token'), null)
  for (const classe of ['ss-common', 'ss-uncommon', 'ss-rare', 'ss-mythic', 'ss-timeshifted', 'ss-grad']) {
    assert.ok(existeNo(CSS_DO_KEYRUNE, classe), `${classe} não existe em keyrune.css`)
  }
})

test('rótulo da coleção para leitor de tela', () => {
  assert.equal(rotuloDaColecao('ltr', 'mythic'), 'coleção LTR, mítica')
  assert.equal(rotuloDaColecao('LTR', 'Common'), 'coleção LTR, comum')
  assert.equal(rotuloDaColecao('ltr'), 'coleção LTR')
  assert.equal(rotuloDaColecao('ltr', 'token'), 'coleção LTR')
})
