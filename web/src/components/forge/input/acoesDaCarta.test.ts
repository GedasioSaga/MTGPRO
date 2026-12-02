import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { test } from 'node:test'
import type { ChoiceFrame, ChoiceOption } from '../../../types/protocol.ts'
import { cliqueNaCarta, itemDoMenu } from './acoesDaCarta.ts'

function opcao(index: number, label: string, objects: number[] = [], players?: number[]): ChoiceOption {
  return players === undefined ? { index, label, objects } : { index, label, objects, players }
}

const CATARACTS = 7
const GERAR_INCOLOR = opcao(3, 'Gerar mana com Cascading Cataracts: {T}: Add {C}.', [CATARACTS])
const GERAR_CINCO = opcao(
  4,
  'Gerar mana com Cascading Cataracts: {5}, {T}: Add five mana in any combination of colors.',
  [CATARACTS],
)

test('Cataracts com as duas "Gerar mana": o clique abre o menu, nunca a primeira', () => {
  assert.deepEqual(cliqueNaCarta(CATARACTS, [GERAR_INCOLOR, GERAR_CINCO]), { tipo: 'menu' })
})

test('a prioridade gravada pela ponte: Cataracts abre o menu, Myr e Island respondem direto', () => {
  const url = new URL('../../../../../tools/forge-ponte/src/test/resources/contrato/roteiro-cataracts-asks.jsonl', import.meta.url)
  const linha = readFileSync(url, 'utf8').split('\n').find((l) => l.includes('"seq":3,'))
  assert.ok(linha !== undefined)
  // `as`: JSON.parse devolve `any`; a linha é um `ask` de prioridade da ponte,
  // conferido pelo `ContratoCataractsTest.java` — se a forma mudar, os asserts caem.
  const ask = JSON.parse(linha) as ChoiceFrame
  const daCarta = (id: number): ChoiceOption[] => ask.options.filter((o) => o.objects.includes(id))
  assert.deepEqual(cliqueNaCarta(95, daCarta(95)), { tipo: 'menu' })
  assert.deepEqual(
    daCarta(95).map((o) => itemDoMenu(o, 'Cascading Cataracts').detalhe),
    ['{T}: Add {C}.', '{5}, {T}: Add five mana in any combination of colors.'],
  )
  assert.deepEqual(cliqueNaCarta(96, daCarta(96)), { tipo: 'responde', index: 5 })
  assert.deepEqual(cliqueNaCarta(83, daCarta(83)), { tipo: 'responde', index: 2 })
})

test('uma ação só: responde direto, como sempre', () => {
  assert.deepEqual(cliqueNaCarta(CATARACTS, [GERAR_INCOLOR]), { tipo: 'responde', index: 3 })
  assert.deepEqual(cliqueNaCarta(9, [opcao(1, 'Jogar Forest', [9])]), { tipo: 'responde', index: 1 })
})

test('sem opção nenhuma: nada', () => {
  assert.deepEqual(cliqueNaCarta(CATARACTS, []), { tipo: 'nada' })
})

test('duas sem alvo e uma com alvo: menu (antes o segundo clique escolhia a primeira sem alvo)', () => {
  const comAlvo = opcao(5, 'Ativar Cascading Cataracts: destrói alvo', [CATARACTS, 20])
  assert.deepEqual(cliqueNaCarta(CATARACTS, [GERAR_INCOLOR, comAlvo, GERAR_CINCO]), { tipo: 'menu' })
})

test('uma sem alvo e as outras com alvo: o modo de alvo continua (Ezuri)', () => {
  const ezuri = 30
  const regenera = [opcao(0, 'Regenerar Elfo A', [ezuri, 31]), opcao(1, 'Regenerar Elfo B', [ezuri, 32])]
  const overrun = opcao(2, 'Overrun', [ezuri])
  const r = cliqueNaCarta(ezuri, [...regenera, overrun])
  assert.equal(r.tipo, 'alvo')
  if (r.tipo === 'alvo') assert.equal(r.modo.fonte, ezuri)
})

test('mágica com alvos: modo de alvo; alvo só de jogador também conta', () => {
  const bolt = 40
  const r = cliqueNaCarta(bolt, [opcao(0, 'Bolt em 50', [bolt, 50]), opcao(1, 'Bolt no jogador 2', [bolt], [1])])
  assert.equal(r.tipo, 'alvo')
})

test('carta que só é ALVO de outras opções: menu, sem abrir o modo da outra carta', () => {
  const criatura = 50
  const r = cliqueNaCarta(criatura, [opcao(0, 'Bolt em 50', [40, criatura]), opcao(1, 'Shock em 50', [41, criatura])])
  assert.deepEqual(r, { tipo: 'menu' })
})

test('fonte com uma ação própria e mirada por outra: responde a própria', () => {
  const r = cliqueNaCarta(CATARACTS, [GERAR_INCOLOR, opcao(8, 'Stone Rain em Cataracts', [60, CATARACTS])])
  assert.deepEqual(r, { tipo: 'responde', index: 3 })
})

test('item do menu: tira o verbo e o nome, fica a habilidade', () => {
  assert.deepEqual(itemDoMenu(GERAR_CINCO, 'Cascading Cataracts'), {
    opcao: GERAR_CINCO,
    acao: 'Gerar mana',
    detalhe: '{5}, {T}: Add five mana in any combination of colors.',
  })
  const jogar = opcao(0, 'Jogar Forest', [9])
  assert.deepEqual(itemDoMenu(jogar, 'Forest'), { opcao: jogar, acao: 'Jogar', detalhe: null })
  const variante = opcao(1, 'Conjurar Fire // Ice: Fire', [9])
  assert.equal(itemDoMenu(variante, 'Fire // Ice').detalhe, 'Fire')
  const ativar = opcao(2, 'Ativar Krenko, Mob Boss: {T}: Create X 1/1 red Goblin creature tokens', [9])
  assert.equal(itemDoMenu(ativar, 'Krenko, Mob Boss').acao, 'Ativar')
})

test('item do menu: dois-pontos no NOME não corta a carta ao meio', () => {
  const o = opcao(0, 'Ativar Circle of Protection: Red: {1}: The next time a red source would deal damage...', [9])
  const item = itemDoMenu(o, 'Circle of Protection: Red')
  assert.equal(item.acao, 'Ativar')
  assert.equal(item.detalhe, '{1}: The next time a red source would deal damage...')
})

test('item do menu: rótulo fora do padrão, ou sem nome, volta inteiro', () => {
  const alvo = opcao(0, 'Lightning Bolt → Goblin Guide', [40, 50])
  assert.deepEqual(itemDoMenu(alvo, 'Goblin Guide'), { opcao: alvo, acao: 'Lightning Bolt → Goblin Guide', detalhe: null })
  assert.equal(itemDoMenu(GERAR_INCOLOR, null).acao, GERAR_INCOLOR.label)
  // O motor MTGPRO: "Ativar Forest (mana)" não tem dois-pontos depois do nome.
  const mtgpro = opcao(1, 'Ativar Forest (mana)', [9])
  assert.equal(itemDoMenu(mtgpro, 'Forest').acao, 'Ativar Forest (mana)')
  // Nome que é prefixo de outro ("Forest" e "Forestwalker"): não corta.
  const outro = opcao(2, 'Jogar Forestwalker', [9])
  assert.equal(itemDoMenu(outro, 'Forest').acao, 'Jogar Forestwalker')
})
