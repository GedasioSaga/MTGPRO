import assert from 'node:assert/strict'
import { test } from 'node:test'

import type { Baralho, CartaCatalogo } from './deckModel.ts'
import { tamanhoDoDeck } from './deckModel.ts'
import type { Armazenamento } from './deckStorage.ts'
import { listarBaralhos } from './deckStorage.ts'
import { lerDeckMedio, lerListaDePrecons, lerPrecon } from './edhrecDados.ts'
import { origemDoBaralho, separarPorOrigem } from './origemDoBaralho.ts'
import {
  idDoMedio,
  idDoPrecon,
  linhasDaLista,
  listaDoMedio,
  listaDoPrecon,
  planejarOponentes,
  slugDoNome,
} from './planoDeOponentes.ts'
import { gravarPlano, resumirPlano } from './planoDoForge.ts'
import type { DependenciasDeResolucao } from './resolverImportacao.ts'

const AGORA = '2026-12-02T12:00:00.000Z'
const DEPOIS = '2026-12-03T12:00:00.000Z'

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
    legalities: { commander: 'legal' },
    ...extra,
  }
}

const CATALOGO: readonly CartaCatalogo[] = [
  carta('Krenko, Mob Boss', { typeLine: 'Legendary Creature — Goblin Warrior', colorIdentity: ['R'] }),
  carta('Tymna the Weaver', { typeLine: 'Legendary Creature — Human Cleric', oracleText: 'Partner' }),
  carta('Thrasios, Triton Hero', { typeLine: 'Legendary Creature — Merfolk Wizard', oracleText: 'Partner' }),
  carta('Mountain', { typeLine: 'Basic Land — Mountain' }),
  carta('Sol Ring', { typeLine: 'Artifact' }),
]

function catalogo(): DependenciasDeResolucao {
  return {
    async buscarPorNomes(nomes) {
      const cartas = CATALOGO.filter((c) => nomes.some((n) => n.toLowerCase() === c.nome.toLowerCase()))
      return { cartas, ausentes: nomes.filter((n) => !cartas.some((c) => c.nome.toLowerCase() === n.toLowerCase())) }
    },
    async buscarImpressao() {
      return null
    },
  }
}

function memoria(): Armazenamento {
  const m = new Map<string, string>()
  return { getItem: (k) => m.get(k) ?? null, setItem: (k, v) => void m.set(k, v) }
}

test('ids estáveis em slug: precon pelo arquivo, médio pelo comandante', () => {
  assert.equal(idDoPrecon('Duskmourn Death Toll.json'), 'precon-duskmourn-death-toll')
  assert.equal(idDoPrecon('commander/Ánimo Feroz.json'), 'precon-animo-feroz')
  assert.equal(idDoMedio('Krenko, Mob Boss'), 'medio-krenko-mob-boss')
  assert.equal(slugDoNome("Be'lakor, the Dark Master"), 'belakor-the-dark-master')
  assert.equal(slugDoNome('Atraxa, Praetors’ Voice'), 'atraxa-praetors-voice')
  assert.equal(slugDoNome('!!!'), 'deck')
})

test('origem pelo prefixo e grupos na ordem da lista', () => {
  assert.equal(origemDoBaralho('precon-x'), 'precon')
  assert.equal(origemDoBaralho('medio-x'), 'medio')
  assert.equal(origemDoBaralho('forge-krenko'), 'seu')
  const grupos = separarPorOrigem(['a', 'precon-1', 'medio-1', 'b', 'precon-2'], (s) => s)
  assert.deepEqual(grupos, { seu: ['a', 'b'], precon: ['precon-1', 'precon-2'], medio: ['medio-1'] })
})

test('linhas: comandante na zona de comando, e a cópia dele que vier nas cartas sai dali', () => {
  const lista = listaDoMedio('Krenko, Mob Boss', lerDeckMedio({
    comandante: 'Krenko, Mob Boss',
    cartas: [{ nome: 'krenko, mob boss', quantidade: 1 }, { nome: 'Mountain', quantidade: 35 }, { nome: 'Sol Ring', quantidade: 1 }],
  }))
  assert.deepEqual(
    linhasDaLista(lista).map((l) => [l.zona, l.nome, l.quantidade]),
    [
      ['comandante', 'Krenko, Mob Boss', 1],
      ['principal', 'Mountain', 35],
      ['principal', 'Sol Ring', 1],
    ],
  )
  assert.equal(lista.id, 'medio-krenko-mob-boss')
  assert.equal(lista.nome, 'Krenko, Mob Boss (médio do EDHREC)')
})

test('plano: deck pronto com carta fora do catálogo entra pelo nome e conta no tamanho', async () => {
  const precon = lerPrecon({
    nome: 'Goblin Gang',
    comandantes: ['Krenko, Mob Boss'],
    cartas: [{ nome: 'Mountain', quantidade: 97 }, { nome: 'Sol Ring', quantidade: 1 }, { nome: 'Carta Que Ninguém Conhece', quantidade: 1 }],
  })
  const plano = await planejarOponentes([listaDoPrecon('Goblin Gang.json', precon)], [], catalogo(), AGORA)
  const [deck] = plano.decks
  assert.equal(deck.id, 'precon-goblin-gang')
  assert.equal(deck.situacao, 'novo')
  assert.equal(deck.tamanho, 100)
  assert.deepEqual(deck.foraDoCatalogo, ['Carta Que Ninguém Conhece'])
  assert.equal(deck.gravar?.formato, 'commander')
  assert.equal(deck.gravar?.comandante?.carta.nome, 'Krenko, Mob Boss')
  assert.equal(deck.gravar?.importacao?.origem, 'precon')
  assert.equal(deck.gravar?.importacao?.arquivo, 'Goblin Gang.json')
})

test('plano: segundo comandante (parceiro) vai para o deck principal, com aviso', async () => {
  const precon = lerPrecon({ nome: 'Dupla', comandantes: ['Tymna the Weaver', 'Thrasios, Triton Hero'], cartas: [{ nome: 'Mountain', quantidade: 98 }] })
  const plano = await planejarOponentes([listaDoPrecon('dupla.json', precon)], [], catalogo(), AGORA)
  const [deck] = plano.decks
  assert.equal(deck.gravar?.comandante?.carta.nome, 'Tymna the Weaver')
  assert.ok(deck.gravar?.principal.some((e) => e.carta.nome === 'Thrasios, Triton Hero'))
  assert.equal(deck.avisos.length, 1)
  assert.match(deck.avisos[0], /segundo comandante/)
})

test('reimportar: igual não grava; editado pelo jogador não é sobrescrito', async () => {
  const medio = lerDeckMedio({ comandante: 'Krenko, Mob Boss', cartas: [{ nome: 'Mountain', quantidade: 99 }] })
  const lista = listaDoMedio('Krenko, Mob Boss', medio)
  const armazenamento = memoria()
  const primeiro = await planejarOponentes([lista], [], catalogo(), AGORA)
  assert.deepEqual(gravarPlano(primeiro, armazenamento), { gravados: 1, falha: null })

  const segundo = await planejarOponentes([lista], listarBaralhos(armazenamento), catalogo(), DEPOIS)
  assert.equal(segundo.decks[0].situacao, 'igual')
  assert.equal(segundo.decks[0].gravar, null)

  // O jogador renomeia o deck médio; o EDHREC muda a lista.
  const salvo = listarBaralhos(armazenamento)[0]
  const editado: Baralho = { ...salvo, nome: 'Meu Krenko médio' }
  const novaLista = listaDoMedio('Krenko, Mob Boss', lerDeckMedio({ comandante: 'Krenko, Mob Boss', cartas: [{ nome: 'Mountain', quantidade: 98 }, { nome: 'Sol Ring', quantidade: 1 }] }))
  const terceiro = await planejarOponentes([novaLista], [editado], catalogo(), DEPOIS)
  assert.equal(terceiro.decks[0].situacao, 'editado')
  assert.equal(terceiro.decks[0].gravar, null)
  assert.equal(resumirPlano(terceiro).editados.length, 1)
})

test('o carimbo de precon e de edhrec sobrevive à releitura do localStorage', async () => {
  const armazenamento = memoria()
  const medio = listaDoMedio('Krenko, Mob Boss', lerDeckMedio({ comandante: 'Krenko, Mob Boss', cartas: [{ nome: 'Sol Ring', quantidade: 1 }] }))
  gravarPlano(await planejarOponentes([medio], [], catalogo(), AGORA), armazenamento)
  const [lido] = listarBaralhos(armazenamento)
  assert.equal(lido.importacao?.origem, 'edhrec')
  assert.equal(lido.importacao?.arquivo, 'krenko-mob-boss')
  assert.equal(tamanhoDoDeck(lido), 2)
})

test('leitura com campos ausentes: lista vazia vira erro com frase; campo faltando vira vazio', () => {
  assert.throws(() => lerDeckMedio({ comandante: 'X' }), /não devolveu carta nenhuma/)
  assert.throws(() => lerPrecon({ nome: 'Y' }), /sem carta nenhuma/)
  assert.deepEqual(lerListaDePrecons({}), { decks: [], atualizadoEm: '', daCache: false })
  assert.deepEqual(lerListaDePrecons({ decks: [{ arquivo: 'a.json' }, { nome: 'sem arquivo' }] }).decks, [
    { arquivo: 'a.json', nome: 'a.json', colecao: '', data: '' },
  ])
  // Precon sem comandante: tudo no principal, e o plano não quebra.
  const sem = listaDoPrecon('s.json', lerPrecon({ cartas: [{ nome: 'Sol Ring', quantidade: 1 }, { nome: 'X', quantidade: 0 }] }))
  assert.equal(sem.nome, 's.json')
  assert.deepEqual(linhasDaLista(sem).map((l) => l.zona), ['principal'])
})
