import assert from 'node:assert/strict'
import { test } from 'node:test'

import type { DeckInfo, FormatInfo } from '../../net/api.ts'
import type { Armazenamento } from '../editor/modoDoCatalogo.ts'
import {
  CHAVE_DA_MESA,
  decksDoLobby,
  gravarTextoDaMesa,
  lerTextoDaMesa,
  restaurarMesa,
  textoDaMesa,
} from './mesaDoLobby.ts'
import type { ContextoDaMesa, MesaDoLobby } from './mesaDoLobby.ts'

// ---------------------------------------------------------------------------
// Fixtures
// ---------------------------------------------------------------------------

type Faixa = Pick<FormatInfo, 'slug' | 'minPlayers' | 'maxPlayers'>

const FORMATOS: readonly Faixa[] = [
  { slug: 'casual', minPlayers: 2, maxPlayers: 2 },
  { slug: 'commander', minPlayers: 2, maxPlayers: 4 },
  { slug: 'modern', minPlayers: 2, maxPlayers: 2 },
]

/** Baralho do Editor legal só no formato dado (como `baralhoComoDeckInfo` o monta). */
function doEditor(id: string, formato: string, commander: string | null = null): DeckInfo {
  const legality: Record<string, { legal: boolean; violations: readonly string[] }> = {}
  for (const { slug } of FORMATOS) {
    legality[slug] = slug === formato ? { legal: true, violations: [] } : { legal: false, violations: ['fora'] }
  }
  return { id: `editor:${id}`, name: id, origin: 'editor', commander, legality }
}

const ATRAXA = doEditor('atraxa', 'commander', "Atraxa, Praetors' Voice")
const MEREN = doEditor('meren', 'commander', 'Meren of Clan Nel Toth')
const KRENKO = doEditor('krenko', 'commander', 'Krenko, Mob Boss')
const BURN = doEditor('burn', 'modern')

const MEUS: readonly DeckInfo[] = [ATRAXA, MEREN, KRENKO, BURN]

function contexto(overrides: Partial<ContextoDaMesa> = {}): ContextoDaMesa {
  return {
    configuracoes: { motor: 'forge', velocidade: 1 },
    decks: MEUS,
    formatos: FORMATOS,
    pedido: null,
    ...overrides,
  }
}

/** Armazenamento em memória, com o mesmo contrato de `Storage`. */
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

/** O que o navegador faz em janela anônima com cota zero ou dados bloqueados. */
const QUEBRADO: Armazenamento = {
  getItem: () => {
    throw new Error('SecurityError')
  },
  setItem: () => {
    throw new Error('QuotaExceededError')
  },
}

// ---------------------------------------------------------------------------
// Primeira vez
// ---------------------------------------------------------------------------

test('primeira vez: Commander de 4, motor e velocidade das Configurações, você no assento 1', () => {
  const mesa = restaurarMesa(null, contexto())
  assert.equal(mesa.formato, 'commander')
  assert.equal(mesa.jogadores, 4)
  assert.equal(mesa.motor, 'forge')
  assert.equal(mesa.velocidade, 1)
  assert.deepEqual(
    mesa.assentos.map((a) => a.human),
    [true, false, false, false],
  )
  assert.ok(mesa.assentos.every((a) => a.bot === 'heuristic' && a.commander === ''))
})

test('primeira vez: cada assento pega um baralho válido diferente, enquanto houver', () => {
  const mesa = restaurarMesa(null, contexto())
  // Três de Commander para quatro assentos: o quarto repete o último.
  assert.deepEqual(
    mesa.assentos.map((a) => a.deck),
    [ATRAXA.id, MEREN.id, KRENKO.id, KRENKO.id],
  )
})

test('primeira vez sem nenhum baralho no formato: assentos vazios, sem erro', () => {
  const mesa = restaurarMesa(null, contexto({ decks: [BURN] }))
  assert.equal(mesa.formato, 'commander')
  assert.ok(mesa.assentos.every((a) => a.deck === ''))
})

// ---------------------------------------------------------------------------
// Salvar e restaurar
// ---------------------------------------------------------------------------

test('salvar e restaurar devolve a mesma mesa', () => {
  const mesa: MesaDoLobby = {
    formato: 'commander',
    jogadores: 3,
    motor: 'mtgpro',
    velocidade: 2,
    assentos: [
      { deck: MEREN.id, bot: 'greedy', commander: '', human: false },
      { deck: ATRAXA.id, bot: 'random', commander: 'Krenko, Mob Boss', human: true },
      { deck: KRENKO.id, bot: 'heuristic', commander: '', human: false },
      { deck: MEREN.id, bot: 'heuristic', commander: '', human: false },
    ],
  }
  const texto = textoDaMesa(mesa, { motor: 'forge', velocidade: 1 })
  assert.deepEqual(restaurarMesa(texto, contexto()), mesa)
})

test('gravar e ler passam pelo armazenamento na chave versionada', () => {
  const loja = memoria()
  const texto = textoDaMesa(restaurarMesa(null, contexto()), { motor: 'forge', velocidade: 1 })
  gravarTextoDaMesa(loja, texto)
  assert.equal(loja.dados.get(CHAVE_DA_MESA), texto)
  assert.equal(lerTextoDaMesa(loja), texto)
})

test('sem armazenamento, ou com ele quebrado, nada lança e a leitura é primeira vez', () => {
  assert.equal(lerTextoDaMesa(null), null)
  assert.equal(lerTextoDaMesa(QUEBRADO), null)
  assert.doesNotThrow(() => gravarTextoDaMesa(QUEBRADO, '{}'))
  assert.doesNotThrow(() => gravarTextoDaMesa(null, '{}'))
})

test('Configurações trocadas depois da última mesa vencem o motor e a velocidade guardados', () => {
  const guardada = restaurarMesa(null, contexto())
  const texto = textoDaMesa({ ...guardada, motor: 'mtgpro', velocidade: 2 }, { motor: 'forge', velocidade: 1 })
  // Nada mudou nas Configurações: vale a mesa guardada.
  const igual = restaurarMesa(texto, contexto())
  assert.equal(igual.motor, 'mtgpro')
  assert.equal(igual.velocidade, 2)
  // Velocidade trocada lá depois: ela vence; o motor guardado continua.
  const trocada = restaurarMesa(texto, contexto({ configuracoes: { motor: 'forge', velocidade: 4 } }))
  assert.equal(trocada.motor, 'mtgpro')
  assert.equal(trocada.velocidade, 4)
})

// ---------------------------------------------------------------------------
// Baralho que sumiu ou não serve
// ---------------------------------------------------------------------------

test('deck apagado cai no primeiro válido do formato, sem comandante herdado', () => {
  const mesa = restaurarMesa(null, contexto())
  const texto = textoDaMesa(
    {
      ...mesa,
      assentos: mesa.assentos.map((a, i) =>
        i === 2 ? { ...a, deck: 'editor:apagado', commander: 'Krenko, Mob Boss' } : a,
      ),
    },
    { motor: 'forge', velocidade: 1 },
  )
  const restaurada = restaurarMesa(texto, contexto())
  assert.equal(restaurada.assentos[2].deck, ATRAXA.id)
  assert.equal(restaurada.assentos[2].commander, '')
  // Os outros assentos não mudam.
  assert.equal(restaurada.assentos[1].deck, MEREN.id)
})

test('deck de exemplo guardado some quando os exemplos estão ocultos', () => {
  const exemplo: DeckInfo = { id: 'conclave-of-emmara', name: 'Conclave of Emmara', commander: 'Emmara' }
  const comExemplo = restaurarMesa(null, contexto({ decks: decksDoLobby([exemplo], MEUS, true) }))
  assert.equal(comExemplo.assentos[0].deck, 'conclave-of-emmara')
  const texto = textoDaMesa(comExemplo, { motor: 'forge', velocidade: 1 })
  const oculto = restaurarMesa(texto, contexto({ decks: decksDoLobby([exemplo], MEUS, false) }))
  assert.equal(oculto.assentos[0].deck, ATRAXA.id)
})

test('deck que não serve no formato guardado cai no primeiro válido', () => {
  const mesa = restaurarMesa(null, contexto())
  const texto = textoDaMesa(
    { ...mesa, assentos: mesa.assentos.map((a, i) => (i === 1 ? { ...a, deck: BURN.id } : a)) },
    { motor: 'forge', velocidade: 1 },
  )
  assert.equal(restaurarMesa(texto, contexto()).assentos[1].deck, ATRAXA.id)
})

test('comandante que não é mais opção do seletor volta ao da lista', () => {
  const mesa = restaurarMesa(null, contexto())
  const texto = textoDaMesa(
    { ...mesa, assentos: mesa.assentos.map((a, i) => (i === 0 ? { ...a, commander: 'Emmara' } : a)) },
    { motor: 'forge', velocidade: 1 },
  )
  assert.equal(restaurarMesa(texto, contexto()).assentos[0].commander, '')
})

// ---------------------------------------------------------------------------
// Texto corrompido
// ---------------------------------------------------------------------------

test('JSON corrompido, ou que não é objeto, vale como primeira vez', () => {
  const padrao = restaurarMesa(null, contexto())
  for (const bruto of ['{oops', '', 'null', '42', '"mesa"', '[1,2]']) {
    assert.deepEqual(restaurarMesa(bruto, contexto()), padrao, bruto)
  }
})

test('campo inválido cai no padrão dele, sem derrubar o resto', () => {
  const bruto = JSON.stringify({
    formato: 'vintage',
    jogadores: 'quatro',
    motor: 'xmage',
    velocidade: 3,
    assentos: [{ deck: MEREN.id, bot: 'genial', human: 'sim' }, null, 7],
  })
  const mesa = restaurarMesa(bruto, contexto())
  assert.equal(mesa.formato, 'commander')
  assert.equal(mesa.jogadores, 4)
  assert.equal(mesa.motor, 'forge')
  assert.equal(mesa.velocidade, 1)
  assert.equal(mesa.assentos.length, 4)
  assert.equal(mesa.assentos[0].deck, MEREN.id)
  assert.equal(mesa.assentos[0].bot, 'heuristic')
  assert.equal(mesa.assentos[0].human, false)
})

test('dois assentos humanos guardados: vale só o primeiro', () => {
  const mesa = restaurarMesa(null, contexto())
  const texto = textoDaMesa(
    { ...mesa, assentos: mesa.assentos.map((a) => ({ ...a, human: true })) },
    { motor: 'forge', velocidade: 1 },
  )
  assert.deepEqual(
    restaurarMesa(texto, contexto()).assentos.map((a) => a.human),
    [true, false, false, false],
  )
})

// ---------------------------------------------------------------------------
// Formato com menos jogadores
// ---------------------------------------------------------------------------

test('formato com menos jogadores corta a mesa para a faixa dele', () => {
  const texto = JSON.stringify({ formato: 'casual', jogadores: 4 })
  assert.equal(restaurarMesa(texto, contexto()).jogadores, 2)
})

test('"Jogar" do Editor abre no formato dele, com o baralho no seu assento, e corta os jogadores', () => {
  const mesa = restaurarMesa(null, contexto())
  const texto = textoDaMesa(
    { ...mesa, assentos: mesa.assentos.map((a, i) => ({ ...a, human: i === 1 })) },
    { motor: 'forge', velocidade: 1 },
  )
  const aberta = restaurarMesa(texto, contexto({ pedido: { formato: 'modern', idDeLobby: BURN.id } }))
  assert.equal(aberta.formato, 'modern')
  assert.equal(aberta.jogadores, 2)
  assert.equal(aberta.assentos[1].deck, BURN.id)
  assert.equal(aberta.assentos[1].human, true)
})

test('os assentos fora da mesa continuam guardados para quando ela crescer', () => {
  const mesa = restaurarMesa(null, contexto())
  const texto = textoDaMesa(
    { ...mesa, jogadores: 2, assentos: mesa.assentos.map((a, i) => (i === 3 ? { ...a, bot: 'greedy' } : a)) },
    { motor: 'forge', velocidade: 1 },
  )
  const restaurada = restaurarMesa(texto, contexto())
  assert.equal(restaurada.jogadores, 2)
  assert.equal(restaurada.assentos[3].bot, 'greedy')
})

// ---------------------------------------------------------------------------
// Decks de exemplo
// ---------------------------------------------------------------------------

test('decksDoLobby: exemplos só com a preferência ligada; os do Editor sempre', () => {
  const exemplo: DeckInfo = { id: 'storm-of-adeliz', name: 'Storm of Adeliz' }
  assert.deepEqual(decksDoLobby([exemplo], MEUS, false), MEUS)
  assert.deepEqual(decksDoLobby([exemplo], MEUS, true), [exemplo, ...MEUS])
  assert.deepEqual(decksDoLobby([exemplo], [], false), [])
})
