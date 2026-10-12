import assert from 'node:assert/strict'
import { test } from 'node:test'

import type { CartaCatalogo } from './deckModel.ts'
import { baralhoVazio } from './deckModel.ts'
import { analisarTexto } from './deckText.ts'
import { aplicarImportacao, consultasPara, resolverLinhas } from './resolverImportacao.ts'
import type { DependenciasDeResolucao } from './resolverImportacao.ts'

function carta(nome: string): CartaCatalogo {
  return {
    chave: nome.toLowerCase(),
    oracleId: null,
    nome,
    manaCost: '',
    manaValue: 0,
    colors: [],
    colorIdentity: [],
    typeLine: '',
    rarity: 'common',
    setCode: '',
    playable: true,
    unsupportedReason: null,
    imageArtCrop: null,
    imageNormal: null,
    oracleText: '',
    legalities: {},
  }
}

/** O catálogo guarda `A // B`, como o banco real (conferido em `/api/cards/lookup`). */
const CATALOGO: readonly CartaCatalogo[] = [
  carta('Urabrask // The Great Work'),
  carta('Urabrask the Hidden'),
  carta('Birgi, God of Storytelling // Harnfel, Horn of Bounty'),
  carta('Merchant of the Vale // Haggle'),
  carta('Shatterskull Smashing // Shatterskull, the Hammer Pass'),
  carta('Valakut Awakening // Valakut Stoneforge'),
  carta('Lightning Bolt'),
  carta("Lim-Dûl's Vault"),
]

/** Imita o servidor: lookup exato sem caixa (`COLLATE NOCASE`) e busca por substring (`LIKE`). */
function servidorFalso(registro: string[] = []): DependenciasDeResolucao {
  return {
    async buscarPorNomes(nomes) {
      registro.push(`lookup:${nomes.join('|')}`)
      const cartas = CATALOGO.filter((c) => nomes.some((n) => n.toLowerCase() === c.nome.toLowerCase()))
      const ausentes = nomes.filter((n) => !CATALOGO.some((c) => c.nome.toLowerCase() === n.toLowerCase()))
      return { cartas, ausentes }
    },
    async buscarPorTexto(texto) {
      registro.push(`busca:${texto}`)
      return CATALOGO.filter((c) => c.nome.toLowerCase().includes(texto.toLowerCase())).map((c) => c.nome)
    },
    async buscarImpressao(c, colecao, coletor) {
      registro.push(`impressao:${c.nome}|${colecao}|${coletor ?? ''}`)
      return colecao === 'MOM' && coletor === '169' ? { printingId: 'mom-169', imagem: 'https://x/normal/a.jpg' } : null
    },
  }
}

test('as cinco cartas do print, escritas com UMA barra, são achadas', async () => {
  const texto = [
    '1 Urabrask / The Great Work (MOM) 169',
    '1 Birgi, God of Storytelling / Harnfel, Horn of Bounty',
    '1 Merchant of the Vale / Haggle',
    '1 Shatterskull Smashing / Shatterskull, the Hammer Pass',
    '1 Valakut Awakening / Valakut Stoneforge',
  ].join('\n')
  const { resolvidas, naoAchadas } = await resolverLinhas(analisarTexto(texto).linhas, servidorFalso())
  assert.deepEqual(naoAchadas, [])
  assert.equal(resolvidas.length, 5)
  assert.deepEqual(resolvidas[0].impressao, { printingId: 'mom-169', imagem: 'https://x/normal/a.jpg' })
})

test('só a face da frente (como o Arena exporta) acha a carta de duas faces', async () => {
  const registro: string[] = []
  const linhas = analisarTexto('1 Urabrask\n1 Shatterskull Smashing\n1 valakut awakening').linhas
  const { resolvidas, naoAchadas } = await resolverLinhas(linhas, servidorFalso(registro))
  assert.deepEqual(naoAchadas, [])
  assert.deepEqual(resolvidas.map((r) => r.carta.nome), [
    'Urabrask // The Great Work',
    'Shatterskull Smashing // Shatterskull, the Hammer Pass',
    'Valakut Awakening // Valakut Stoneforge',
  ])
  // `Urabrask the Hidden` também casa por substring e NÃO pode ser escolhida.
  assert.ok(registro.some((r) => r === 'busca:Urabrask'))
})

test('sem acento e em outra caixa ainda acha', async () => {
  const linhas = analisarTexto("1 LIM-DUL'S VAULT\n4 lightning bolt").linhas
  const { resolvidas, naoAchadas } = await resolverLinhas(linhas, servidorFalso())
  assert.deepEqual(naoAchadas, [])
  assert.deepEqual(resolvidas.map((r) => r.carta.nome), ["Lim-Dûl's Vault", 'Lightning Bolt'])
})

test('o que não existe volta na lista de não achadas, com a linha', async () => {
  const linhas = analisarTexto('4 Lightning Bolt\n2 Carta Que Nao Existe').linhas
  const { naoAchadas } = await resolverLinhas(linhas, servidorFalso())
  assert.deepEqual(naoAchadas.map((l) => [l.numero, l.nome, l.quantidade]), [[2, 'Carta Que Nao Existe', 2]])
})

test('aplicar: comandante troca o formato, parceiro vai ao principal com aviso, arte é escolhida', async () => {
  const texto = 'Commander\n1 Urabrask / The Great Work (MOM) 169\n1 Birgi, God of Storytelling / Harnfel, Horn of Bounty\n\nDeck\n4 Lightning Bolt'
  const { resolvidas } = await resolverLinhas(analisarTexto(texto).linhas, servidorFalso())
  const inicial = baralhoVazio('modern')
  const feito = aplicarImportacao(inicial, resolvidas, { exigeComandante: false, formatoComComandante: 'commander' })
  assert.equal(feito.baralho.formato, 'commander')
  assert.equal(feito.baralho.comandante?.carta.nome, 'Urabrask // The Great Work')
  assert.equal(feito.baralho.comandante?.printingId, 'mom-169')
  assert.deepEqual(feito.baralho.principal.map((e) => e.carta.nome), [
    'Birgi, God of Storytelling // Harnfel, Horn of Bounty',
    'Lightning Bolt',
  ])
  assert.equal(feito.adicionadas, 6)
  assert.equal(feito.artes, 1)
  assert.equal(feito.avisos.length, 2)
  assert.match(feito.avisos[1], /parceiro/)
})

test('busca larga cai na maior palavra simples quando a frente inteira não casa', () => {
  assert.deepEqual(consultasPara("Lim-Dul's Vault"), ["Lim-Dul's Vault", 'Vault'])
  assert.deepEqual(consultasPara('Urabrask // The Great Work'), ['Urabrask'])
})
