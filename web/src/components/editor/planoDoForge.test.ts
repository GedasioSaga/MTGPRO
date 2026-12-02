import assert from 'node:assert/strict'
import { test } from 'node:test'

import type { Baralho, CartaCatalogo } from './deckModel.ts'
import { tamanhoDoDeck } from './deckModel.ts'
import type { Armazenamento } from './deckStorage.ts'
import { listarBaralhos, salvarBaralho } from './deckStorage.ts'
import {
  assinaturaDoBaralho,
  fraseDoResumo,
  gravarPlano,
  idDoDeckDoForge,
  planejarImportacaoDoForge,
  resumirPlano,
} from './planoDoForge.ts'
import type { PlanoDoForge } from './planoDoForge.ts'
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
  carta('Mountain', { typeLine: 'Basic Land — Mountain' }),
  carta('Desperate Ritual'),
  carta('Delver of Secrets // Insectile Aberration'),
  carta('Goblin Bombardment'),
]

/** Lookup sem caixa pelo nome inteiro ou pela face da frente (`A // B`), como o servidor. */
function catalogo(registro: string[] = []): DependenciasDeResolucao {
  const igual = (a: string, b: string): boolean =>
    a.toLowerCase() === b.toLowerCase() || b.toLowerCase().startsWith(`${a.toLowerCase()} // `)
  return {
    async buscarPorNomes(nomes) {
      registro.push(`lookup:${nomes.length}`)
      return {
        cartas: CATALOGO.filter((c) => nomes.some((n) => igual(n, c.nome))),
        ausentes: nomes.filter((n) => !CATALOGO.some((c) => igual(n, c.nome))),
      }
    },
    async buscarImpressao() {
      registro.push('impressao')
      return null
    },
  }
}

/** Um .dck no formato que o Forge grava: foil `+`, coleção, `[Commander]` depois do `[Main]`. */
const KRENKO = [
  '[metadata]',
  'Name=Krenko, Mob Boss',
  '[Main]',
  '1 Desperate Ritual+|MMA|[110]',
  '1 Delver of Secrets|ISD|[51]',
  '1 Kindred Judgment|MH3|[25]',
  '96 Mountain|UST|[214]',
  '[Commander]',
  '1 Krenko, Mob Boss|DDT|[52]',
].join('\n')

function resposta(decks: { arquivo: string; grupo?: string; texto: string }[], extra: Record<string, unknown> = {}): unknown {
  return {
    pasta: 'C:\\Forge\\decks',
    decks: decks.map((d) => ({ grupo: 'commander', ...d })),
    ...extra,
  }
}

function memoria(): Armazenamento & { dados: Map<string, string> } {
  const dados = new Map<string, string>()
  return {
    dados,
    getItem: (chave) => dados.get(chave) ?? null,
    setItem: (chave, valor) => {
      dados.set(chave, valor)
    },
  }
}

async function planejar(corpo: unknown, atuais: readonly Baralho[], agora = AGORA): Promise<PlanoDoForge> {
  return planejarImportacaoDoForge(corpo, atuais, catalogo(), agora)
}

test('id do Forge casa com o da página improvisada', () => {
  assert.equal(idDoDeckDoForge('Krenko, Mob Boss.dck'), 'forge-krenko-mob-boss')
  assert.equal(idDoDeckDoForge("Be'lakor.dck"), 'forge-be-lakor')
  assert.equal(idDoDeckDoForge("Captain N'ghathrod.dck"), 'forge-captain-n-ghathrod')
  assert.equal(idDoDeckDoForge('Dr. Eggman.dck'), 'forge-dr-eggman')
  assert.equal(idDoDeckDoForge('Jötun.DCK'), 'forge-jotun')
  assert.equal(idDoDeckDoForge('???.dck'), 'forge-deck')
})

test('deck novo: 100 cartas com a fora do catálogo dentro, comandante, frente resolvida', async () => {
  const plano = await planejar(resposta([{ arquivo: 'Krenko, Mob Boss.dck', texto: KRENKO }]), [])
  assert.equal(plano.decks.length, 1)
  const [deck] = plano.decks
  assert.equal(deck.situacao, 'novo')
  assert.equal(deck.id, 'forge-krenko-mob-boss')
  assert.equal(deck.nome, 'Krenko, Mob Boss')
  assert.deepEqual(deck.foraDoCatalogo, ['Kindred Judgment'])
  assert.equal(deck.tamanho, 100)
  assert.ok(deck.gravar !== null)
  const baralho = deck.gravar
  assert.equal(baralho.formato, 'commander')
  assert.equal(baralho.comandante?.carta.nome, 'Krenko, Mob Boss')
  assert.equal(tamanhoDoDeck(baralho), 100)
  const nomes = baralho.principal.map((e) => e.carta.nome)
  // Só a frente no .dck, nome inteiro no baralho; "+" de foil tirado.
  assert.ok(nomes.includes('Delver of Secrets // Insectile Aberration'))
  assert.ok(nomes.includes('Desperate Ritual'))
  const fora = baralho.principal.find((e) => e.carta.nome === 'Kindred Judgment')
  assert.equal(fora?.carta.foraDoCatalogo, true)
  assert.equal(baralho.importacao?.origem, 'forge')
  assert.equal(baralho.importacao?.assinatura, assinaturaDoBaralho(baralho))
})

test('a importação em lote não pede arte: nenhuma consulta de impressão', async () => {
  const registro: string[] = []
  await planejarImportacaoDoForge(resposta([{ arquivo: 'K.dck', texto: KRENKO }]), [], catalogo(registro), AGORA)
  assert.equal(registro.includes('impressao'), false)
})

test('reimportar sem mexer e sem mudança no Forge: igual, nada a gravar', async () => {
  const corpo = resposta([{ arquivo: 'Krenko, Mob Boss.dck', texto: KRENKO }])
  const primeira = await planejar(corpo, [])
  const gravado = primeira.decks[0].gravar
  assert.ok(gravado !== null)
  const segunda = await planejar(corpo, [gravado], DEPOIS)
  assert.equal(segunda.decks[0].situacao, 'igual')
  assert.equal(segunda.decks[0].gravar, null)
})

test('Forge mudou e o jogador não mexeu: atualizado', async () => {
  const primeira = await planejar(resposta([{ arquivo: 'Krenko, Mob Boss.dck', texto: KRENKO }]), [])
  const gravado = primeira.decks[0].gravar
  assert.ok(gravado !== null)
  const novoTexto = KRENKO.replace('96 Mountain', '95 Mountain').replace('[Commander]', '1 Goblin Bombardment\n[Commander]')
  const segunda = await planejar(resposta([{ arquivo: 'Krenko, Mob Boss.dck', texto: novoTexto }]), [gravado], DEPOIS)
  const [deck] = segunda.decks
  assert.equal(deck.situacao, 'atualizado')
  assert.ok(deck.gravar?.principal.some((e) => e.carta.nome === 'Goblin Bombardment'))
  assert.equal(deck.gravar?.importacao?.importadoEm, DEPOIS)
})

test('o catálogo aprendeu a carta: o deck intocado é atualizado e ela ganha os dados', async () => {
  const corpo = resposta([{ arquivo: 'Krenko, Mob Boss.dck', texto: KRENKO }])
  const primeira = await planejar(corpo, [])
  const gravado = primeira.decks[0].gravar
  assert.ok(gravado !== null)
  const comCarta: DependenciasDeResolucao = {
    ...catalogo(),
    async buscarPorNomes(nomes) {
      const todas = [...CATALOGO, carta('Kindred Judgment')]
      return {
        cartas: todas.filter((c) =>
          nomes.some(
            (n) =>
              n.toLowerCase() === c.nome.toLowerCase() || c.nome.toLowerCase().startsWith(`${n.toLowerCase()} // `),
          ),
        ),
        ausentes: [],
      }
    },
  }
  const segunda = await planejarImportacaoDoForge(corpo, [gravado], comCarta, DEPOIS)
  assert.equal(segunda.decks[0].situacao, 'atualizado')
  assert.deepEqual(segunda.decks[0].foraDoCatalogo, [])
})

test('jogador mexeu e o Forge mudou: editado, não sobrescreve; Forge igual: fica quieto', async () => {
  const primeira = await planejar(resposta([{ arquivo: 'Krenko, Mob Boss.dck', texto: KRENKO }]), [])
  const gravado = primeira.decks[0].gravar
  assert.ok(gravado !== null)
  const mexido: Baralho = { ...gravado, nome: 'Meu Krenko' }

  const forgeNovo = KRENKO.replace('96 Mountain', '95 Mountain')
  const editado = await planejar(resposta([{ arquivo: 'Krenko, Mob Boss.dck', texto: forgeNovo }]), [mexido], DEPOIS)
  assert.equal(editado.decks[0].situacao, 'editado')
  assert.equal(editado.decks[0].gravar, null)
  assert.match(fraseDoResumo(resumirPlano(editado)), /1 mantido/)
  assert.equal(resumirPlano(editado).editados.length, 1)

  const forgeIgual = await planejar(resposta([{ arquivo: 'Krenko, Mob Boss.dck', texto: KRENKO }]), [mexido], DEPOIS)
  assert.equal(forgeIgual.decks[0].situacao, 'igual')
  assert.equal(forgeIgual.decks[0].gravar, null)
})

test('deck da página improvisada (sem carimbo, faltando cartas): atualizado e ganha carimbo', async () => {
  const corpo = resposta([{ arquivo: 'Krenko, Mob Boss.dck', texto: KRENKO }])
  const atual = (await planejar(corpo, [])).decks[0].gravar
  assert.ok(atual !== null)
  // A página descartava a carta fora do catálogo e não gravava carimbo.
  const antigo: Baralho = {
    ...atual,
    importacao: undefined,
    principal: atual.principal.filter((e) => e.carta.foraDoCatalogo !== true),
  }
  const plano = await planejar(corpo, [antigo], DEPOIS)
  assert.equal(plano.decks[0].situacao, 'atualizado')
  assert.equal(plano.decks[0].gravar?.importacao?.origem, 'forge')
  assert.equal(plano.decks[0].tamanho, 100)
})

test('deck sem carimbo com carta que o Forge não tem: é do jogador, não sobrescreve', async () => {
  const corpo = resposta([{ arquivo: 'Krenko, Mob Boss.dck', texto: KRENKO }])
  const atual = (await planejar(corpo, [])).decks[0].gravar
  assert.ok(atual !== null)
  const antigo: Baralho = { ...atual, importacao: undefined, principal: [...atual.principal, { carta: carta('Goblin Bombardment'), quantidade: 1, printingId: null, imagemEscolhida: null }] }
  const plano = await planejar(corpo, [antigo], DEPOIS)
  assert.equal(plano.decks[0].situacao, 'editado')
  assert.equal(plano.decks[0].gravar, null)
})

test('nunca toca baralho do usuário e grava só o plano; favorito preservado', async () => {
  const armazenamento = memoria()
  const meu: Baralho = {
    id: 'uuid-do-usuario',
    nome: 'Meu deck',
    formato: 'modern',
    principal: [{ carta: carta('Mountain'), quantidade: 60, printingId: null, imagemEscolhida: null }],
    reserva: [],
    comandante: null,
    atualizadoEm: AGORA,
  }
  salvarBaralho(meu, armazenamento)
  const primeira = await planejar(resposta([{ arquivo: 'Krenko, Mob Boss.dck', texto: KRENKO }]), listarBaralhos(armazenamento))
  assert.deepEqual(gravarPlano(primeira, armazenamento), { gravados: 1, falha: null })
  // Favoritar não é editar: a próxima importação continua vendo o deck intocado.
  const cru = JSON.parse(armazenamento.dados.get('mtgpro.baralhos.v1') ?? '{}') as Record<string, { favorito?: boolean }> // teste: o JSON acabou de ser gravado por salvarBaralho
  cru['forge-krenko-mob-boss'].favorito = true
  armazenamento.setItem('mtgpro.baralhos.v1', JSON.stringify(cru))

  const forgeNovo = KRENKO.replace('96 Mountain', '95 Mountain')
  const segunda = await planejar(resposta([{ arquivo: 'Krenko, Mob Boss.dck', texto: forgeNovo }]), listarBaralhos(armazenamento), DEPOIS)
  assert.equal(segunda.decks[0].situacao, 'atualizado')
  gravarPlano(segunda, armazenamento)

  const depois = listarBaralhos(armazenamento)
  assert.equal(depois.length, 2)
  assert.deepEqual(depois.find((b) => b.id === 'uuid-do-usuario'), listarBaralhos(memoriaCom(meu)).at(0))
  const forge = depois.find((b) => b.id === 'forge-krenko-mob-boss')
  assert.equal(forge?.favorito, true)
  assert.equal(forge?.importacao?.importadoEm, DEPOIS)
  // A leitura do armazenamento devolve o mesmo que foi carimbado.
  assert.equal(forge === undefined ? '' : assinaturaDoBaralho(forge), forge?.importacao?.assinatura)
})

function memoriaCom(baralho: Baralho): Armazenamento {
  const a = memoria()
  salvarBaralho(baralho, a)
  return a
}

test('mesmo arquivo em duas pastas vira dois ids; entrada malformada vai para ignorados', async () => {
  const plano = await planejar(
    resposta(
      [
        { arquivo: 'Krenko.dck', grupo: 'commander', texto: KRENKO },
        { arquivo: 'Krenko.dck', grupo: 'constructed', texto: '[Main]\n60 Mountain' },
        { arquivo: 'Vazio.dck', texto: '[metadata]\nName=Vazio' },
      ],
      { aviso: 'pasta lida pela metade', ignorados: [{ arquivo: 'X.dck', motivo: 'ilegível' }] },
    ),
    [],
  )
  assert.deepEqual(
    plano.decks.map((d) => [d.id, d.gravar?.formato]),
    [
      ['forge-krenko', 'commander'],
      ['forge-constructed-krenko', 'casual'],
    ],
  )
  assert.equal(plano.aviso, 'pasta lida pela metade')
  assert.deepEqual(
    plano.ignorados.map((i) => i.arquivo),
    ['X.dck', 'Vazio.dck'],
  )
})

test('resposta hostil: topo errado lança; itens estragados não barram os bons', async () => {
  await assert.rejects(planejar(null, []), /não é um objeto/)
  await assert.rejects(planejar({ pasta: 'x' }, []), /"decks"/)
  const plano = await planejar(
    { decks: [42, { arquivo: '' }, { arquivo: 'Sem texto.dck' }, { arquivo: 'K.dck', texto: KRENKO }] },
    [],
  )
  assert.equal(plano.decks.length, 1)
  assert.equal(plano.pasta, '')
  assert.equal(plano.aviso, null)
  assert.equal(plano.ignorados.length, 3)
})

test('resposta com todo campo opcional ausente e lista vazia: plano vazio, frase honesta', async () => {
  const plano = await planejar({ decks: [] }, [])
  assert.deepEqual(plano, { pasta: '', decks: [], aviso: null, ignorados: [] })
  assert.equal(fraseDoResumo(resumirPlano(plano)), 'Nenhum deck do Forge para importar.')
})

test('a gravação para na primeira falha e diz quantos entraram', async () => {
  const plano = await planejar(
    resposta([
      { arquivo: 'A.dck', texto: KRENKO },
      { arquivo: 'B.dck', texto: KRENKO },
    ]),
    [],
  )
  let escritas = 0
  const cheio: Armazenamento = {
    getItem: () => null,
    setItem: () => {
      escritas += 1
      if (escritas > 1) throw new Error('QuotaExceededError')
    },
  }
  assert.deepEqual(gravarPlano(plano, cheio), { gravados: 1, falha: 'não deu para gravar no navegador: QuotaExceededError' })
})

test('fraseDoResumo conta novos, atualizados e mantidos', async () => {
  const plano = await planejar(resposta([{ arquivo: 'A.dck', texto: KRENKO }, { arquivo: 'B.dck', texto: KRENKO }]), [])
  assert.equal(fraseDoResumo(resumirPlano(plano)), '2 novos · 0 atualizados · 0 mantidos')
  assert.equal(resumirPlano(plano).comCartasFora.length, 2)
})
