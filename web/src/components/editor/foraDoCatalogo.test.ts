import assert from 'node:assert/strict'
import { test } from 'node:test'

import type { FormatInfo } from '../../net/api.ts'
import { assentoDoEditor, avisoForaDoMotor, baralhoComoDeckInfo } from '../hud/deckEmbutido.ts'
import type { Baralho, CartaCatalogo, EntradaDeck } from './deckModel.ts'
import { baralhoVazio, cartaForaDoCatalogo, tamanhoDoDeck } from './deckModel.ts'
import type { Armazenamento } from './deckStorage.ts'
import { listarBaralhos, salvarBaralho } from './deckStorage.ts'
import { analisarTexto } from './deckText.ts'
import { cartasForaDoCatalogo, cartasSemRegras, regrasDoFormato, validarBaralho } from './deckValidation.ts'
import { aplicarImportacao, linhasComCartas, resolverLinhas } from './resolverImportacao.ts'
import type { DependenciasDeResolucao } from './resolverImportacao.ts'

function formato(slug: string, extra: Partial<FormatInfo> = {}): FormatInfo {
  return {
    slug,
    name: slug,
    minDeckSize: 60,
    exactDeckSize: null,
    maxCopies: 4,
    requiresCommander: false,
    minPlayers: 2,
    maxPlayers: 2,
    deckCount: 0,
    ...extra,
  }
}

const COMMANDER = formato('commander', { minDeckSize: 100, exactDeckSize: 100, maxCopies: 1, requiresCommander: true })
const PAUPER = formato('pauper')

function carta(nome: string, extra: Partial<CartaCatalogo> = {}): CartaCatalogo {
  return {
    ...cartaForaDoCatalogo(nome),
    chave: `oid-${nome}`,
    oracleId: `oid-${nome}`,
    typeLine: 'Creature — Goblin',
    rarity: 'common',
    playable: true,
    unsupportedReason: null,
    foraDoCatalogo: undefined,
    legalities: { commander: 'legal', pauper: 'legal' },
    colorIdentity: ['R'],
    ...extra,
  }
}

function entrada(c: CartaCatalogo, quantidade = 1): EntradaDeck {
  return { carta: c, quantidade, printingId: null, imagemEscolhida: null }
}

/** 98 Mountains + 1 carta fora do catálogo + comandante = 100. */
function deckComFora(comandante: CartaCatalogo): Baralho {
  return {
    id: 'd',
    nome: 'Krenko',
    formato: 'commander',
    comandante: entrada(comandante),
    principal: [
      entrada(carta('Mountain', { typeLine: 'Basic Land — Mountain', colorIdentity: [] }), 98),
      entrada(cartaForaDoCatalogo('Kindred Judgment')),
    ],
    reserva: [],
    atualizadoEm: '2026-12-02T00:00:00.000Z',
  }
}

const KRENKO = carta('Krenko, Mob Boss', { typeLine: 'Legendary Creature — Goblin Warrior' })

test('carta fora do catálogo conta nas 100 e não reprova o Commander', () => {
  const deck = deckComFora(KRENKO)
  assert.equal(tamanhoDoDeck(deck), 100)
  assert.deepEqual(validarBaralho(deck, regrasDoFormato(COMMANDER)), [])
  assert.deepEqual(
    cartasForaDoCatalogo(deck).map((e) => e.carta.nome),
    ['Kindred Judgment'],
  )
})

test('comandante fora do catálogo: sem "não é lendária" e sem medir identidade contra vazio', () => {
  const base = deckComFora(cartaForaDoCatalogo("Samut, Hazoret's Champion"))
  // 97 Mountain + 1 carta vermelha + 1 fora do catálogo + comandante = 100.
  const deck: Baralho = {
    ...base,
    principal: [
      { ...base.principal[0], quantidade: 97 },
      entrada(carta('Goblin Bombardment', { colorIdentity: ['R'] })),
      base.principal[1],
    ],
  }
  assert.equal(tamanhoDoDeck(deck), 100)
  assert.deepEqual(validarBaralho(deck, regrasDoFormato(COMMANDER)), [])
  assert.deepEqual(
    cartasForaDoCatalogo(deck).map((e) => e.carta.nome),
    ["Samut, Hazoret's Champion", 'Kindred Judgment'],
  )
})

test('Pauper não reprova a carta fora do catálogo por raridade vazia; cópias ainda contam', () => {
  const fora = cartaForaDoCatalogo('Carta Nova')
  const deck: Baralho = {
    ...baralhoVazio('pauper'),
    principal: [entrada(carta('Mountain', { typeLine: 'Basic Land — Mountain' }), 55), entrada(fora, 5)],
  }
  const violacoes = validarBaralho(deck, regrasDoFormato(PAUPER))
  assert.deepEqual(
    violacoes.map((v) => v.codigo),
    ['copias'],
  )
})

test('no MTGPRO ela segue impedindo (sem regras); no Forge o nome chega no assento', () => {
  const deck = deckComFora(cartaForaDoCatalogo('Tomik, Izzet Sparkmage'))
  assert.deepEqual(
    cartasSemRegras(deck).map((e) => e.carta.nome),
    ['Tomik, Izzet Sparkmage', 'Kindred Judgment'],
  )
  assert.match(avisoForaDoMotor(deck, 'mtgpro') ?? '', /Kindred Judgment/)
  assert.equal(avisoForaDoMotor(deck, 'forge'), null)

  const assento = assentoDoEditor(deck, 'bot', true, '')
  assert.equal(assento.commander, 'Tomik, Izzet Sparkmage')
  assert.ok(assento.deckList?.some((c) => c.name === 'Kindred Judgment' && c.count === 1))

  // O lobby trata o baralho como legal em Commander (o Forge decide o resto).
  const info = baralhoComoDeckInfo(deck, [COMMANDER])
  assert.equal(info.legality?.commander.legal, true)
  assert.equal(info.cardCount, 100)
})

test('importação por texto: a não achada entra pelo nome, na ordem do texto', async () => {
  const catalogo: DependenciasDeResolucao = {
    async buscarPorNomes(nomes) {
      const conhecidas = [KRENKO, carta('Mountain')]
      return {
        cartas: conhecidas.filter((c) => nomes.includes(c.nome)),
        ausentes: nomes.filter((n) => !conhecidas.some((c) => c.nome === n)),
      }
    },
    async buscarPorTexto() {
      return []
    },
    async buscarImpressao() {
      return null
    },
  }
  const analisado = analisarTexto('Commander\n1 Krenko, Mob Boss\n\nDeck\n98 Mountain\n1 Kindred Judgment+')
  const resultado = await resolverLinhas(analisado.linhas, catalogo)
  assert.deepEqual(
    resultado.naoAchadas.map((l) => l.nome),
    ['Kindred Judgment'],
  )
  const todas = linhasComCartas(analisado.linhas, resultado)
  assert.deepEqual(
    todas.map((r) => [r.carta.nome, r.carta.foraDoCatalogo === true]),
    [
      ['Krenko, Mob Boss', false],
      ['Mountain', false],
      ['Kindred Judgment', true],
    ],
  )
  const { baralho, adicionadas } = aplicarImportacao(baralhoVazio('commander'), todas, {
    exigeComandante: true,
    formatoComComandante: null,
  })
  assert.equal(adicionadas, 100)
  assert.equal(tamanhoDoDeck(baralho), 100)
})

test('o armazenamento guarda a marca e o carimbo; baralho antigo sai sem os campos novos', () => {
  const dados = new Map<string, string>()
  const armazenamento: Armazenamento = {
    getItem: (k) => dados.get(k) ?? null,
    setItem: (k, v) => {
      dados.set(k, v)
    },
  }
  const deck: Baralho = {
    ...deckComFora(KRENKO),
    importacao: { origem: 'forge', arquivo: 'Krenko.dck', assinatura: 'abc', importadoEm: '2026-12-02T00:00:00.000Z' },
  }
  salvarBaralho(deck, armazenamento)
  salvarBaralho({ ...deckComFora(KRENKO), id: 'antigo', principal: [entrada(KRENKO)] }, armazenamento)
  const lidos = listarBaralhos(armazenamento)
  const lido = lidos.find((b) => b.id === 'd')
  assert.equal(lido?.principal[1].carta.foraDoCatalogo, true)
  assert.equal(lido?.principal[1].carta.chave, cartaForaDoCatalogo('Kindred Judgment').chave)
  assert.deepEqual(lido?.importacao, deck.importacao)
  const antigo = lidos.find((b) => b.id === 'antigo')
  assert.equal(antigo !== undefined && 'importacao' in antigo, false)
  assert.equal(antigo !== undefined && 'foraDoCatalogo' in antigo.principal[0].carta, false)
})

test('carimbo estragado no armazenamento vira ausente, sem derrubar o baralho', () => {
  const armazenamento: Armazenamento = {
    getItem: () => JSON.stringify({ x: { nome: 'X', formato: 'casual', principal: [], reserva: [], comandante: null, importacao: { origem: 'forge', arquivo: 3 } } }),
    setItem: () => undefined,
  }
  const [lido] = listarBaralhos(armazenamento)
  assert.equal(lido.nome, 'X')
  assert.equal(lido.importacao, undefined)
})
