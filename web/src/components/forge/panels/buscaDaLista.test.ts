import assert from 'node:assert/strict'
import { test } from 'node:test'

import { LIMITE_DE_RESULTADOS, listaComBusca, resumoDaBusca, textoDoCampo, textoSemResultado } from './buscaDaLista.ts'
import type { ChoiceOption } from '../../../types/protocol.ts'

function opcoes(rotulos: readonly string[]): ChoiceOption[] {
  return rotulos.map((label, index) => ({ index, label, objects: [] }))
}

/** "Carta 0001" .. "Carta 5000": a pergunta de nomear carta do Pithing Needle. */
function nomes(n: number): string[] {
  return Array.from({ length: n }, (_, i) => `Carta ${String(i + 1).padStart(4, '0')}`)
}

const rotulos = (lista: readonly ChoiceOption[]): string[] => lista.map((o) => o.label)

// --- Tamanho ---------------------------------------------------------------

test('5000 opcoes nao viram 5000 botoes: no maximo 50, com o resumo dizendo quantas existem', () => {
  const lista = listaComBusca(opcoes(nomes(5000)), '')
  assert.equal(lista.comBusca, true)
  assert.equal(lista.mostradas.length, LIMITE_DE_RESULTADOS)
  assert.equal(lista.total, 5000)
  // Sem termo, a ordem é a do servidor: as 50 primeiras.
  assert.equal(lista.mostradas[0]?.label, 'Carta 0001')
  assert.equal(lista.mostradas[49]?.label, 'Carta 0050')
  assert.equal(resumoDaBusca(lista, ''), 'Mostrando 50 de 5.000')
})

test('lista de ate 20 fica como esta: sem campo, todas as opcoes, na ordem do servidor', () => {
  const vinte = opcoes(nomes(20))
  const lista = listaComBusca(vinte, 'qualquer coisa')
  assert.equal(lista.comBusca, false)
  assert.deepEqual(lista.mostradas, vinte)
  assert.equal(resumoDaBusca(lista, 'qualquer coisa'), null)
})

test('21 opcoes ja ganham o campo, e cabem inteiras sem resumo', () => {
  const lista = listaComBusca(opcoes(nomes(21)), '')
  assert.equal(lista.comBusca, true)
  assert.equal(lista.mostradas.length, 21)
  assert.equal(resumoDaBusca(lista, ''), null)
})

// --- Filtro ----------------------------------------------------------------

const TIPOS = opcoes([
  'Advisor', 'Aetherborn', 'Ally', 'Angel', 'Antelope', 'Ape', 'Archer', 'Archon', 'Artificer', 'Assassin',
  'Assembly-Worker', 'Atog', 'Aurochs', 'Avatar', 'Badger', 'Barbarian', 'Basilisk', 'Bat', 'Bear', 'Beast',
  'Elf', 'Elemental', 'Elephant', 'Dark Elf', 'Selfless Spirit', 'Shelfwalker', 'Jötun Grunt', "Lim-Dûl's Vault",
  'Urza’s Saga',
])

test('filtra sem acento e sem maiusculas', () => {
  assert.deepEqual(rotulos(listaComBusca(TIPOS, 'JOTUN').resultados), ['Jötun Grunt'])
  assert.deepEqual(rotulos(listaComBusca(TIPOS, 'lim-dul').resultados), ["Lim-Dûl's Vault"])
  // O apóstrofo curvo do nome casa com o reto que o teclado digita.
  assert.deepEqual(rotulos(listaComBusca(TIPOS, "urza's").resultados), ['Urza’s Saga'])
})

test('ordem: o nome exato, depois quem comeca com o termo, depois a palavra, depois o resto', () => {
  // "elf" exato; "Elemental"/"Elephant" não contêm "elf"; "Dark Elf" tem a
  // palavra; "Selfless" e "Shelfwalker" contêm no meio.
  assert.deepEqual(rotulos(listaComBusca(TIPOS, 'elf').resultados), ['Elf', 'Dark Elf', 'Selfless Spirit', 'Shelfwalker'])
  assert.deepEqual(rotulos(listaComBusca(TIPOS, 'ar').resultados).slice(0, 3), ['Archer', 'Archon', 'Artificer'])
})

test('varias palavras: todas precisam aparecer, em qualquer ordem', () => {
  const cartas = opcoes([...nomes(30), 'Pithing Needle', 'Needle Drop', 'Pithing Spyder'])
  assert.deepEqual(rotulos(listaComBusca(cartas, 'needle pith').resultados), ['Pithing Needle'])
  assert.deepEqual(rotulos(listaComBusca(cartas, '  pithing   needle ').resultados), ['Pithing Needle'])
})

test('termo so de espacos e o mesmo que nenhum termo', () => {
  const lista = listaComBusca(TIPOS, '   ')
  assert.equal(lista.casaram, TIPOS.length)
  assert.deepEqual(lista.resultados, TIPOS)
})

test('com termo, o resumo conta as achadas; acima de 50 ele pede mais letras', () => {
  const tudo = opcoes(nomes(5000))
  // "000" começa a palavra em 0001..0009 e está no meio de 1000..5000: as
  // que começam vêm primeiro.
  const poucas = listaComBusca(tudo, '000')
  assert.equal(poucas.casaram, 14)
  assert.deepEqual(rotulos(poucas.resultados).slice(8, 10), ['Carta 0009', 'Carta 1000'])
  assert.equal(resumoDaBusca(poucas, '000'), '14 encontradas')
  const uma = listaComBusca(tudo, 'carta 0001')
  assert.equal(resumoDaBusca(uma, 'carta 0001'), '1 encontrada')
  const goblins = opcoes([...nomes(30), ...Array.from({ length: 60 }, (_, i) => `Goblin ${i + 1}`)])
  const muitas = listaComBusca(goblins, 'goblin')
  assert.equal(muitas.casaram, 60)
  assert.equal(muitas.mostradas.length, LIMITE_DE_RESULTADOS)
  assert.equal(resumoDaBusca(muitas, 'goblin'), 'Mostrando 50 de 60 encontradas')
})

// --- Saídas e o caso vazio ---------------------------------------------------

test('"Nenhum" fica sempre no fim: fora da busca, da contagem e do limite', () => {
  const comNenhum = opcoes([...nomes(300), 'Nenhum'])
  const semTermo = listaComBusca(comNenhum, '')
  assert.equal(semTermo.total, 300)
  assert.equal(semTermo.mostradas.length, LIMITE_DE_RESULTADOS + 1)
  assert.equal(semTermo.mostradas.at(-1)?.label, 'Nenhum')
  assert.deepEqual(rotulos(semTermo.fixas), ['Nenhum'])
  // Ele não é resultado: o Enter (o primeiro resultado) nunca responde "Nenhum".
  const nada = listaComBusca(comNenhum, 'xyz')
  assert.deepEqual(nada.resultados, [])
  assert.deepEqual(rotulos(nada.mostradas), ['Nenhum'])
  assert.equal(nada.casaram, 0)
})

// Tutor opcional (`GuiPonte.escolherUm` na biblioteca): as cartas chegam como
// órfãs e o "Nenhum", sem carta, fica fora da lista, morando no OK. Filtrando,
// o OK vira o primeiro resultado, e sem isto não sobrava gesto para recusar.
test('tutor opcional: com termo, o "Nenhum" que mora no OK vira saida fixa no fim', () => {
  const cartas = opcoes(nomes(40))
  const nenhum: ChoiceOption = { index: 40, label: 'Nenhum', objects: [] }
  const comTermo = listaComBusca(cartas, '0001', nenhum)
  assert.deepEqual(rotulos(comTermo.resultados), ['Carta 0001'])
  assert.deepEqual(rotulos(comTermo.mostradas), ['Carta 0001', 'Nenhum'])
  // Termo que não casa nada: o OK desliga, e a saída continua na lista.
  const nada = listaComBusca(cartas, 'xyz', nenhum)
  assert.deepEqual(nada.resultados, [])
  assert.deepEqual(rotulos(nada.mostradas), ['Nenhum'])
  assert.equal(nada.casaram, 0)
  assert.equal(nada.total, 40)
  // Campo vazio: o OK ainda é ele, e a lista não o repete.
  assert.deepEqual(listaComBusca(cartas, '', nenhum).fixas, [])
  assert.deepEqual(listaComBusca(cartas, '   ', nenhum).fixas, [])
})

test('o OK de sempre que ja esta na lista nao se repete entre as saidas', () => {
  // Nomear carta: o OK de campo vazio é a primeira carta, que a busca acha.
  const cartas = opcoes([...nomes(40), 'Nenhum'])
  const lista = listaComBusca(cartas, 'carta', cartas[0] ?? null)
  assert.deepEqual(rotulos(lista.fixas), ['Nenhum'])
  // Lista curta não tem busca: nada muda.
  const curta = listaComBusca(opcoes(nomes(5)), 'carta', { index: 9, label: 'Nenhum', objects: [] })
  assert.deepEqual(rotulos(curta.mostradas), nomes(5))
})

test('nada casa: o texto diz o termo, e o resumo fica de fora (a lista e quem diz)', () => {
  const lista = listaComBusca(opcoes(nomes(100)), 'zzz')
  assert.equal(resumoDaBusca(lista, 'zzz'), null)
  assert.equal(textoSemResultado(' zzz '), 'Nenhuma opção com “zzz”')
})

test('o campo vazio diz com quantas opcoes ele trabalha', () => {
  assert.equal(textoDoCampo(4873), 'Filtrar 4.873 opções…')
})

test('o indice do servidor vai junto: o resultado responde a opcao certa', () => {
  const cartas = opcoes([...nomes(40), 'Pithing Needle'])
  const [needle] = listaComBusca(cartas, 'needle').resultados
  assert.equal(needle?.index, 40)
})
