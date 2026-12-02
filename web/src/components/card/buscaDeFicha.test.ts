import assert from 'node:assert/strict'
import { test } from 'node:test'
import {
  CHAVE_DO_CACHE_DE_FICHA,
  artCropDaResposta,
  criarBuscaDeFicha,
  nomeBaseDaFicha,
  nomeDeFicha,
  urlDeBuscaDaFicha,
  type Armazenamento,
  type RespostaDaBusca,
} from './buscaDeFicha.ts'

const ARTE = 'https://cards.scryfall.io/art_crop/front/2/f/2f8b43e8-dd89-452e-b572-8559e19fdea2.jpg?1783916049'

function resposta(status: number, corpo: unknown = {}): RespostaDaBusca {
  return { ok: status >= 200 && status < 300, status, json: async () => corpo }
}

function armazenamentoFalso(inicial: Record<string, string> = {}): Armazenamento & { dados: Record<string, string> } {
  const dados = { ...inicial }
  return {
    dados,
    getItem: (chave) => dados[chave] ?? null,
    setItem: (chave, valor) => {
      dados[chave] = valor
    },
  }
}

// Relato jogando no Forge: "Orc Army Token aparece meio bugada e sem foto".
test('nome do Forge: tira o sufixo Token e monta a busca exata de ficha', () => {
  assert.equal(nomeBaseDaFicha('Orc Army Token'), 'Orc Army')
  assert.equal(nomeBaseDaFicha('  goblin token '), 'goblin')
  assert.equal(nomeBaseDaFicha('Tokenmaster'), 'Tokenmaster', 'só o sufixo separado por espaço')
  assert.equal(nomeDeFicha('Orc Army Token'), true)
  assert.equal(nomeDeFicha('Grizzly Bears'), false)

  const url = new URL(urlDeBuscaDaFicha('Orc Army'))
  assert.equal(url.origin + url.pathname, 'https://api.scryfall.com/cards/search')
  assert.equal(url.searchParams.get('q'), '!"Orc Army" t:token')
  // Aspa no nome fecharia a frase da busca.
  assert.equal(new URL(urlDeBuscaDaFicha('Ab"c')).searchParams.get('q'), '!"Abc" t:token')
})

test('art_crop vem do primeiro resultado, ou da primeira face', () => {
  assert.equal(artCropDaResposta({ data: [{ image_uris: { art_crop: ARTE } }] }), ARTE)
  assert.equal(artCropDaResposta({ data: [{ card_faces: [{ image_uris: { art_crop: ARTE } }] }] }), ARTE)
  assert.equal(artCropDaResposta({ data: [] }), null)
  assert.equal(artCropDaResposta(null), null)
})

test('resolve uma vez: segundo pedido usa o cache, e o achado vai para o disco', async () => {
  const pedidas: string[] = []
  const disco = armazenamentoFalso()
  const busca = criarBuscaDeFicha({
    buscar: async (url) => {
      pedidas.push(url)
      return resposta(200, { data: [{ image_uris: { art_crop: ARTE } }] })
    },
    armazenamento: disco,
    dormir: async () => {},
  })

  assert.equal(busca.emCache('Orc Army'), undefined)
  const [a, b] = await Promise.all([busca.resolver('Orc Army'), busca.resolver('orc army')])
  assert.equal(a, ARTE)
  assert.equal(b, ARTE)
  assert.equal(pedidas.length, 1, 'pedidos simultâneos dividem a mesma requisição')
  assert.equal(await busca.resolver('Orc Army'), ARTE)
  assert.equal(pedidas.length, 1, 'terceiro pedido nem chega à rede')
  assert.deepEqual(JSON.parse(disco.dados[CHAVE_DO_CACHE_DE_FICHA]), { 'orc army': ARTE })

  // Sessão nova lendo o mesmo disco: nem pergunta.
  const outra = criarBuscaDeFicha({ buscar: async () => assert.fail('não devia buscar'), armazenamento: disco })
  assert.equal(outra.emCache('Orc Army'), ARTE)
})

test('404 vira sem arte; erro de rede também, sem gravar no disco', async () => {
  const disco = armazenamentoFalso()
  const busca = criarBuscaDeFicha({
    buscar: async (url) => {
      if (url.includes('Nada')) return resposta(404)
      throw new Error('rede caiu')
    },
    armazenamento: disco,
    dormir: async () => {},
  })
  assert.equal(await busca.resolver('Nada'), null)
  assert.equal(await busca.resolver('Clue'), null)
  assert.equal(busca.emCache('Nada'), null)
  assert.equal(disco.dados[CHAVE_DO_CACHE_DE_FICHA], undefined)
})

test('fila espaça as requisições pelo intervalo do Scryfall', async () => {
  let relogio = 0
  const esperas: number[] = []
  const instantes: number[] = []
  const busca = criarBuscaDeFicha({
    buscar: async () => {
      instantes.push(relogio)
      return resposta(404)
    },
    intervaloMs: 100,
    agora: () => relogio,
    dormir: async (ms) => {
      esperas.push(ms)
      relogio += ms
    },
  })
  await Promise.all([busca.resolver('A'), busca.resolver('B'), busca.resolver('C')])
  assert.deepEqual(instantes, [0, 100, 200])
  assert.deepEqual(esperas, [100, 100])
})
