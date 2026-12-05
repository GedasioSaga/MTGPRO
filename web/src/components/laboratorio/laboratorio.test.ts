import assert from 'node:assert/strict'
import { test } from 'node:test'

import type { Baralho, EntradaDeck } from '../editor/deckModel.ts'
import type { AssentoDoResumo, PartidaDaRodadaApi, ResumoDaPartida, RodadaApi } from './labTipos.ts'
import type { PartidaResumida } from './estatisticas.ts'
import {
  chaveDaCarta,
  estatisticas,
  melhorEPiorMao,
  piorOponente,
  quantil,
  resumirPartida,
  voltaDoTurnoGlobal,
  wilson,
} from './estatisticas.ts'
import {
  LAB_VAZIO,
  descartarRodada,
  encerrarAtiva,
  gravarLab,
  incorporarResposta,
  lerLab,
  podar,
  registrarInicio,
  totaisDaVersao,
  versaoDaLista,
} from './historicoLab.ts'
import type { DadosDoLab, RodadaAtiva } from './historicoLab.ts'
import { cadeiraDoOponente, mulberry32, oponenteNaCadeira, podeSortear, sortearMesas } from './sorteio.ts'
import { ErroDoLab, clienteHttp, normalizarRodada } from './labApi.ts'
import { diferencaDeListas, fraseDaMudanca, hashDaVersao, linhasDaVersao } from './versaoDoBaralho.ts'

// ---------------------------------------------------------------------------
// Fábricas
// ---------------------------------------------------------------------------

function assento(seat: number, extra: Partial<AssentoDoResumo> = {}): AssentoDoResumo {
  return {
    seat,
    name: `Deck ${seat}`,
    won: false,
    lossReason: 'life',
    finalLife: 0,
    mulligans: 0,
    openingHand: [],
    landsInOpeningHand: 3,
    landsByTurn: [1, 2, 3, 4, 5],
    commanderCastTurns: [],
    drawn: {},
    cast: {},
    landsPlayed: {},
    damageDealt: 0,
    ...extra,
  }
}

/** Um resumo de mesa de quatro: o baralho em teste na `posicao`, vencedor `vencedor`. */
function resumo(posicao: number, vencedor: number | null, meu: Partial<AssentoDoResumo> = {}, rounds = 8): ResumoDaPartida {
  const seats = [0, 1, 2, 3].map((s) => {
    const ganhou = s === vencedor
    const base = assento(s, { won: ganhou, lossReason: ganhou || vencedor === null ? null : 'life' })
    return s === posicao ? { ...base, ...meu, seat: s, won: ganhou } : base
  })
  return { winnerSeat: vencedor, turns: rounds * 4, rounds, seats }
}

function partidaApi(indice: number, posicao: number, r: ResumoDaPartida | null, extra: Partial<PartidaDaRodadaApi> = {}): PartidaDaRodadaApi {
  return {
    indice,
    estado: r === null ? 'esperando' : 'pronta',
    oponentes: ['Op A', 'Op B', 'Op C'],
    posicao,
    turno: null,
    duracaoMs: r === null ? null : 240_000,
    erro: null,
    substitutaDe: null,
    resumo: r,
    ...extra,
  }
}

const OPS = [
  { id: 'a', nome: 'Op A' },
  { id: 'b', nome: 'Op B' },
  { id: 'c', nome: 'Op C' },
]

function resumir(indice: number, posicao: number, r: ResumoDaPartida, tabela: string[] = []): { partida: PartidaResumida; tabela: string[] } {
  const saida = resumirPartida({ rodada: 'r1', partida: partidaApi(indice, posicao, r), resumo: r, oponentes: OPS, tabela, terminadaEm: '2026-12-02T12:00:00Z' })
  assert.ok(saida !== null)
  return saida
}

function entrada(nome: string, quantidade = 1, manaValue = 2, typeLine = 'Creature'): EntradaDeck {
  return {
    carta: {
      chave: nome.toLowerCase(),
      oracleId: null,
      nome,
      manaCost: '',
      manaValue,
      colors: [],
      colorIdentity: [],
      typeLine,
      rarity: '',
      setCode: '',
      playable: true,
      unsupportedReason: null,
      imageArtCrop: null,
      imageNormal: null,
      oracleText: '',
      legalities: {},
    },
    quantidade,
    printingId: null,
    imagemEscolhida: null,
  }
}

function baralho(principal: readonly EntradaDeck[], comandante: string | null = 'Krenko, Mob Boss'): Baralho {
  return {
    id: 'k',
    nome: 'Krenko',
    formato: 'commander',
    principal,
    reserva: [],
    comandante: comandante === null ? null : entrada(comandante),
    atualizadoEm: '2026-11-28T10:00:00Z',
  }
}

// ---------------------------------------------------------------------------
// Sorteio
// ---------------------------------------------------------------------------

test('sorteio: mesma semente, mesmas mesas; três oponentes distintos e cadeira de 0 a 3', () => {
  const ids = ['a', 'b', 'c', 'd', 'e']
  const um = sortearMesas(42, ids)
  const dois = sortearMesas(42, ids)
  assert.deepEqual(um, dois)
  assert.equal(um.length, 20)
  for (const mesa of um) {
    assert.equal(mesa.oponentes.length, 3)
    assert.equal(new Set(mesa.oponentes).size, 3)
    assert.ok(mesa.oponentes.every((id) => ids.includes(id)))
    assert.ok(mesa.posicao >= 0 && mesa.posicao <= 3)
    assert.ok(Number.isInteger(mesa.semente) && mesa.semente >= 0 && mesa.semente < 2 ** 32)
  }
  assert.notDeepEqual(sortearMesas(43, ids), um)
})

test('sorteio: com 20 mesas a cadeira varia e todo oponente aparece', () => {
  const mesas = sortearMesas(7, ['a', 'b', 'c', 'd', 'e', 'f'])
  assert.ok(new Set(mesas.map((m) => m.posicao)).size >= 3)
  assert.equal(new Set(mesas.flatMap((m) => m.oponentes)).size, 6)
})

test('sorteio: menos de três oponentes distintos não sorteia', () => {
  assert.equal(podeSortear(['a', 'b']), false)
  assert.equal(podeSortear(['a', 'b', 'b']), false)
  assert.equal(podeSortear(['a', 'b', 'c']), true)
  assert.throws(() => sortearMesas(1, ['a', 'a', 'b']), RangeError)
  // Exatamente três: toda mesa tem os três.
  for (const mesa of sortearMesas(3, ['a', 'b', 'c'])) assert.deepEqual([...mesa.oponentes].sort(), ['a', 'b', 'c'])
})

test('sorteio: cadeira de cada oponente é o inverso de quem senta na cadeira', () => {
  for (let posicao = 0; posicao < 4; posicao++) {
    assert.equal(oponenteNaCadeira(posicao, posicao), -1)
    for (let i = 0; i < 3; i++) assert.equal(oponenteNaCadeira(cadeiraDoOponente(i, posicao), posicao), i)
  }
  const r = mulberry32(1)
  const v = r()
  assert.ok(v >= 0 && v < 1)
})

// ---------------------------------------------------------------------------
// Versão do baralho
// ---------------------------------------------------------------------------

test('versão: ordem das cartas, arte e reserva não mudam o hash; quantidade e comandante mudam', () => {
  const a = baralho([entrada('Sol Ring'), entrada('Mountain', 30, 0, 'Basic Land — Mountain')])
  const b = baralho([entrada('Mountain', 30, 0, 'Basic Land — Mountain'), { ...entrada('Sol Ring'), imagemEscolhida: 'x.jpg' }])
  assert.equal(hashDaVersao(a), hashDaVersao(b))
  assert.equal(hashDaVersao({ ...a, reserva: [entrada('Shock')], nome: 'Outro' }), hashDaVersao(a))
  assert.notEqual(hashDaVersao(baralho([entrada('Sol Ring'), entrada('Mountain', 29)])), hashDaVersao(a))
  assert.notEqual(hashDaVersao(baralho(a.principal, 'Kiki-Jiki, Mirror Breaker')), hashDaVersao(a))
})

test('versão: diferença por nome diz o que entrou, saiu e mudou de quantidade', () => {
  const antes = linhasDaVersao(baralho([entrada('Goblin Piledriver'), entrada('Sol Ring'), entrada('Mountain', 30)]))
  const depois = linhasDaVersao(baralho([entrada('Splinter Twin'), entrada('Twinflame'), entrada('Sol Ring'), entrada('Mountain', 29)]))
  const m = diferencaDeListas(antes, depois)
  assert.deepEqual(m.entraram, ['Splinter Twin', 'Twinflame'])
  assert.deepEqual(m.sairam, ['Goblin Piledriver'])
  assert.deepEqual(m.quantidades, ['Mountain'])
  assert.equal(m.comandante, null)
  assert.equal(fraseDaMudanca(m), 'Entraram Splinter Twin e Twinflame; saiu Goblin Piledriver.')
  assert.equal(fraseDaMudanca(diferencaDeListas(antes, antes)), '')
})

// ---------------------------------------------------------------------------
// Resumo de uma partida
// ---------------------------------------------------------------------------

test('resumo: vitória do assento em teste e cartas da mão e conjuradas viram índices sem repetir', () => {
  const r = resumo(2, 2, {
    openingHand: ['Sol Ring', 'Mountain', 'Delver of Secrets // Insectile Aberration'],
    drawn: { 'Sol Ring': 1, 'Goblin Matron': 2 },
    cast: { 'Sol Ring': 1, 'Goblin Matron': 1, 'Kiki-Jiki, Mirror Breaker': 0 },
    commanderCastTurns: [13, 30],
    landsInOpeningHand: 2,
    mulligans: 1,
  }, 9)
  const { partida, tabela } = resumir(4, 2, r)
  assert.equal(partida.resultado, 'vitoria')
  assert.equal(partida.turnoFinal, 9)
  assert.equal(partida.motivo, null)
  assert.equal(partida.vencedor, null)
  assert.equal(partida.mulligans, 1)
  assert.equal(partida.terrenosNaMao, 2)
  // Turno global 13 numa mesa de quatro é a 4ª volta.
  assert.equal(partida.comandanteNoTurno, 4)
  assert.deepEqual(tabela, ['sol ring', 'mountain', 'delver of secrets', 'goblin matron'])
  assert.deepEqual(partida.naMao, [0, 1, 2, 3])
  // Kiki-Jiki com 0 conjurações não conta.
  assert.deepEqual(partida.conjuradas, [0, 3])
})

test('resumo: derrota aponta o oponente que venceu pela cadeira e a volta em que saiu da mesa', () => {
  // Teste na cadeira 1; a cadeira 3 é o terceiro oponente (índice 2).
  const r = resumo(1, 3, { lossReason: 'commanderDamage', landsByTurn: [1, 2, 3, 3, 4, 5] }, 11)
  const { partida } = resumir(0, 1, r)
  assert.equal(partida.resultado, 'derrota')
  assert.equal(partida.vencedor, 2)
  assert.equal(partida.motivo, 'commanderDamage')
  assert.equal(partida.turnoFinal, 11)
  assert.equal(partida.turnoDeSaida, 6)
})

test('resumo: lossRound da ponte manda na volta de saída; quem morreu antes de fechar o próprio turno não sai uma volta antes', () => {
  // Morreu na volta 7 antes do próprio turno: só 6 entradas em landsByTurn.
  const r = resumo(1, 3, { lossReason: 'life', landsByTurn: [1, 2, 3, 3, 4, 5], lossRound: 7 }, 11)
  assert.equal(resumir(0, 1, r).partida.turnoDeSaida, 7)
  // Nunca passa da última volta da mesa, nem fica abaixo de 1.
  const alem = resumo(1, 3, { lossReason: 'life', lossRound: 20 }, 11)
  assert.equal(resumir(0, 1, alem).partida.turnoDeSaida, 11)
  const zero = resumo(1, 3, { lossReason: 'life', lossRound: 0 }, 11)
  assert.equal(resumir(0, 1, zero).partida.turnoDeSaida, 1)
})

test('resumo: winnerSeat null é empate, sem motivo nem vencedor; sem o assento em teste é descartado', () => {
  const { partida } = resumir(0, 0, resumo(0, null))
  assert.equal(partida.resultado, 'empate')
  assert.equal(partida.vencedor, null)
  assert.equal(partida.motivo, null)
  const semMim: ResumoDaPartida = { winnerSeat: 1, turns: 20, rounds: 5, seats: [assento(1), assento(2)] }
  assert.equal(resumirPartida({ rodada: 'r', partida: partidaApi(0, 0, semMim), resumo: semMim, oponentes: OPS, tabela: [], terminadaEm: '' }), null)
  assert.equal(voltaDoTurnoGlobal(1), 1)
  assert.equal(voltaDoTurnoGlobal(8), 2)
  assert.equal(chaveDaCarta('Fire // Ice'), 'fire')
})

// ---------------------------------------------------------------------------
// Estatísticas
// ---------------------------------------------------------------------------

test('estatística: zero partidas não quebra e devolve tudo vazio', () => {
  const s = estatisticas([], [], [{ nome: 'Sol Ring', manaValue: 1 }])
  assert.equal(s.n, 0)
  assert.equal(s.taxa, 0)
  assert.deepEqual(s.faixa, [0, 1])
  assert.equal(s.leitura, 'indefinida')
  assert.equal(s.turnoMedioVitoria, null)
  assert.equal(s.turnoMedioDerrota, null)
  assert.deepEqual(s.curva, [])
  assert.equal(s.comandanteTurnoMedio, null)
  assert.equal(s.cartas.length, 1)
  assert.equal(s.cartas[0].taxaDeUso, null)
  assert.equal(s.cartas[0].efeito, null)
  assert.equal(s.cartas[0].veredito, 'sem-sinal')
  assert.equal(s.partidasComTurno, 0)
  assert.equal(s.meiaFaixaTipica, null)
  assert.deepEqual(s.motivos.map((m) => m.motivo).sort(), ['commanderDamage', 'life', 'poison'])
  assert.equal(piorOponente(s.oponentes), null)
  assert.equal(melhorEPiorMao(s.maos), null)
})

test('estatística: Wilson de 7 em 20 bate com a conta de referência', () => {
  const [lo, hi] = wilson(7, 20)
  assert.ok(Math.abs(lo - 0.1812) < 0.001, `lo=${lo}`)
  assert.ok(Math.abs(hi - 0.5671) < 0.001, `hi=${hi}`)
  const [lo0, hi0] = wilson(0, 20)
  assert.equal(lo0, 0)
  assert.ok(hi0 > 0.15 && hi0 < 0.17)
  assert.equal(quantil([1, 2, 3, 4], 0.25), 1.75)
  assert.equal(quantil([5], 0.75), 5)
})

/** 20 partidas: 7 vitórias, 12 derrotas, 1 empate, com cartas e mesas conhecidas. */
function rodadaSintetica(): { partidas: PartidaResumida[]; tabela: string[] } {
  let tabela: string[] = []
  const partidas: PartidaResumida[] = []
  for (let i = 0; i < 20; i++) {
    const posicao = i % 4
    const venceu = i < 7
    const empate = i === 19
    const vencedor = empate ? null : venceu ? posicao : (posicao + 1) % 4
    const r = resumo(posicao, vencedor, {
      openingHand: i % 2 === 0 ? ['Sol Ring', 'Pinnacle Monk'] : ['Pinnacle Monk'],
      drawn: { 'Goblin Matron': 1 },
      // Sol Ring é conjurado em toda partida par; Matron só nas vitórias; Monk nunca.
      cast: { ...(i % 2 === 0 ? { 'Sol Ring': 1 } : {}), ...(venceu ? { 'Goblin Matron': 1 } : {}) },
      landsInOpeningHand: venceu ? 2 : 3,
      mulligans: i === 3 ? 2 : i === 5 ? 1 : 0,
      lossReason: venceu || empate ? null : i === 10 ? 'commanderDamage' : 'life',
      landsByTurn: Array.from({ length: venceu ? 8 : 6 }, (_, t) => Math.min(t + 1, 5)),
      commanderCastTurns: i < 10 ? [9] : [],
    }, venceu ? 8 : 10)
    const saida = resumir(i, posicao, r, tabela)
    tabela = saida.tabela
    partidas.push(saida.partida)
  }
  return { partidas, tabela }
}

test('estatística: taxa, turnos, motivos, mãos, mulligans e comandante de uma rodada sintética', () => {
  const { partidas, tabela } = rodadaSintetica()
  const s = estatisticas(partidas, tabela, [
    { nome: 'Sol Ring', manaValue: 1 },
    { nome: 'Goblin Matron', manaValue: 3 },
    { nome: 'Pinnacle Monk', manaValue: 5 },
    { nome: 'Nunca Vista', manaValue: 4 },
  ])
  assert.equal(s.n, 20)
  assert.equal(s.vitorias, 7)
  assert.equal(s.derrotas, 12)
  assert.equal(s.empates, 1)
  assert.equal(s.taxa, 0.35)
  assert.equal(s.leitura, 'indefinida')
  assert.equal(s.turnoMedioVitoria, 8)
  // Derrota: saiu na 6ª volta (landsByTurn com 6 entradas).
  assert.equal(s.turnoMedioDerrota, 6)
  assert.equal(s.motivos[0].motivo, 'life')
  assert.equal(s.motivos[0].n, 11)
  assert.equal(s.motivos.find((m) => m.motivo === 'commanderDamage')?.n, 1)
  assert.equal(s.motivos.find((m) => m.motivo === 'poison')?.n, 0)
  // Mãos de 2 terrenos são as 7 vitórias; de 3, as outras 13.
  assert.deepEqual(s.maos[2], { terrenos: 2, n: 7, vitorias: 7 })
  assert.deepEqual(s.maos[3], { terrenos: 3, n: 13, vitorias: 0 })
  assert.deepEqual(melhorEPiorMao(s.maos)?.melhor.terrenos, 2)
  assert.deepEqual(s.mulligans, [18, 1, 1, 0])
  assert.equal(s.mulliganMedio, 3 / 20)
  assert.equal(s.comandanteVezes, 10)
  assert.equal(s.comandanteTurnoMedio, 3)
  // Curva: 20 partidas até a volta 6; só 7 chegam à 7ª e à 8ª (>= 5, continua).
  assert.equal(s.curva.length, 8)
  assert.equal(s.curva[0].media, 1)
  assert.equal(s.curva[6].n, 7)
  // Cada oponente: 3 mesas por partida, 60 assentos no total.
  assert.equal(s.oponentes.reduce((t, o) => t + o.mesas, 0), 60)
  assert.equal(s.oponentes.reduce((t, o) => t + o.venceu, 0), 12)
})

test('estatística: por carta, uso na mão e presa na mão; resumo sem firstSeen não mede efeito', () => {
  const { partidas, tabela } = rodadaSintetica()
  const s = estatisticas(partidas, tabela, [
    { nome: 'Sol Ring', manaValue: 1 },
    { nome: 'Goblin Matron', manaValue: 3 },
    { nome: 'Pinnacle Monk', manaValue: 5 },
    { nome: 'Nunca Vista', manaValue: 4 },
  ])
  const porNome = new Map(s.cartas.map((c) => [c.nome, c]))
  const sol = porNome.get('Sol Ring')
  assert.ok(sol)
  assert.equal(sol.naMao, 10)
  assert.equal(sol.usada, 10)
  assert.equal(sol.taxaDeUso, 1)
  // A rodada sintética é de ponte antiga: sem firstSeen não há efeito, sem aiUnplayable nada é marcado.
  assert.equal(sol.efeito, null)
  assert.equal(sol.iaNaoJoga, false)
  assert.equal(sol.veredito, 'sem-sinal')
  assert.equal(s.partidasComTurno, 0)
  assert.equal(s.partidasComIa, 0)

  const matron = porNome.get('Goblin Matron')
  assert.ok(matron)
  assert.equal(matron.naMao, 20)
  assert.equal(matron.usada, 7)
  assert.equal(matron.taxaDeUso, 0.35)
  assert.equal(matron.veredito, 'sem-sinal')

  const monk = porNome.get('Pinnacle Monk')
  assert.ok(monk)
  assert.equal(monk.naMao, 20)
  assert.equal(monk.usada, 0)
  assert.equal(monk.taxaDeUso, 0)
  assert.equal(monk.veredito, 'presa')

  const nunca = porNome.get('Nunca Vista')
  assert.ok(nunca)
  assert.equal(nunca.naMao, 0)
  assert.equal(nunca.taxaDeUso, null)
  assert.equal(nunca.veredito, 'sem-sinal')
})

test('estatística: todas as partidas perdidas e todas empatadas', () => {
  let tabela: string[] = []
  const perdidas: PartidaResumida[] = []
  for (let i = 0; i < 5; i++) {
    const saida = resumir(i, 0, resumo(0, 1), tabela)
    tabela = saida.tabela
    perdidas.push(saida.partida)
  }
  const s = estatisticas(perdidas, tabela, [])
  assert.equal(s.vitorias, 0)
  assert.equal(s.turnoMedioVitoria, null)
  assert.equal(s.leitura, 'indefinida')
  assert.equal(piorOponente(s.oponentes)?.venceu, 5)
  // Curva com 5 partidas exige 3 por turno: as 5 chegam ao turno 5.
  assert.equal(s.minimoDaCurva, 3)
  assert.equal(s.curva.length, 5)

  const empatadas = [0, 1, 2].map((i) => resumir(i, 0, resumo(0, null)).partida)
  const e = estatisticas(empatadas, [], [])
  assert.equal(e.empates, 3)
  assert.equal(e.derrotas, 0)
  assert.equal(e.turnoMedioDerrota, null)
})

test('estatística: 100 partidas agregam em bem menos de 200 ms', () => {
  const { partidas, tabela } = rodadaSintetica()
  const cem = Array.from({ length: 5 }, () => partidas).flat()
  const cartas = Array.from({ length: 90 }, (_, i) => ({ nome: `Carta ${i}`, manaValue: i % 7 }))
  const inicio = performance.now()
  for (let k = 0; k < 10; k++) estatisticas(cem, tabela, cartas)
  const porChamada = (performance.now() - inicio) / 10
  assert.ok(porChamada < 20, `${porChamada.toFixed(2)} ms por agregação`)
})

// ---------------------------------------------------------------------------
// Histórico guardado
// ---------------------------------------------------------------------------

class Memoria {
  dados = new Map<string, string>()
  getItem(chave: string): string | null {
    return this.dados.get(chave) ?? null
  }
  setItem(chave: string, valor: string): void {
    this.dados.set(chave, valor)
  }
}

function ativa(id: string, hash = 'h1'): RodadaAtiva {
  return {
    id,
    deckId: 'k',
    hash,
    iniciadaEm: '2026-12-02T12:00:00Z',
    mesas: sortearMesas(1, ['a', 'b', 'c']),
    nomes: { a: 'Op A', b: 'Op B', c: 'Op C' },
  }
}

function respostaCom(id: string, prontas: number, extra: Partial<RodadaApi> = {}): RodadaApi {
  const mesas = sortearMesas(1, ['a', 'b', 'c'])
  return {
    id,
    estado: 'rodando',
    total: 20,
    partidas: mesas.map((m, i) =>
      partidaApi(i, m.posicao, i < prontas ? resumo(m.posicao, i % 3 === 0 ? m.posicao : (m.posicao + 1) % 4) : null),
    ),
    ...extra,
  }
}

const LINHAS = ['C|Krenko, Mob Boss', '1|Sol Ring']

test('histórico: lixo no armazenamento vira Laboratório vazio; gravar e ler devolve o mesmo', () => {
  const m = new Memoria()
  m.setItem('mtgpro.laboratorio.v1', '{não é json')
  assert.deepEqual(lerLab(m), LAB_VAZIO)
  m.setItem('mtgpro.laboratorio.v1', '[1,2]')
  assert.deepEqual(lerLab(m), LAB_VAZIO)
  assert.deepEqual(lerLab(null), LAB_VAZIO)

  const dados = registrarInicio(LAB_VAZIO, { ativa: ativa('r1'), linhas: LINHAS, editadaEm: '2026-11-28', total: 20 })
  assert.equal(gravarLab(dados, m).ok, true)
  assert.deepEqual(lerLab(m), dados)
  assert.equal(gravarLab(dados, null).ok, false)
})

test('histórico: partidas entram uma vez só, falha entra uma vez, e a rodada fecha', () => {
  let dados: DadosDoLab = registrarInicio(LAB_VAZIO, { ativa: ativa('r1'), linhas: LINHAS, editadaEm: '2026-11-28', total: 20 })
  const um = incorporarResposta(dados, respostaCom('r1', 5), 't1')
  assert.equal(um.novas.length, 5)
  dados = um.dados
  // A mesma resposta de novo não duplica.
  const repetida = incorporarResposta(dados, respostaCom('r1', 5), 't2')
  assert.equal(repetida.novas.length, 0)
  assert.equal(repetida.dados, dados)

  const comFalha = respostaCom('r1', 8)
  comFalha.partidas[8] = { ...comFalha.partidas[8], estado: 'falhou', turno: 44, erro: 'prazo de 3 min' }
  const dois = incorporarResposta(dados, comFalha, 't3')
  assert.equal(dois.novas.length, 3)
  assert.deepEqual(dois.falhasNovas, [{ indice: 8, turno: 44, erro: 'prazo de 3 min' }])
  dados = dois.dados
  assert.equal(incorporarResposta(dados, comFalha, 't4').falhasNovas.length, 0)

  // Os oponentes vêm do sorteio guardado, com id.
  const versao = dados.baralhos.k[0]
  assert.equal(versao.partidas.length, 8)
  assert.deepEqual(versao.partidas[0].oponentes.map((o) => o.id), ativa('r1').mesas[0].oponentes)

  const fim = incorporarResposta(dados, respostaCom('r1', 20, { estado: 'pronta' }), 't5')
  assert.equal(fim.encerrou, true)
  assert.equal(fim.dados.ativa, null)
  assert.equal(fim.dados.baralhos.k[0].rodadas[0].estado, 'pronta')
  assert.equal(fim.dados.baralhos.k[0].partidas.length, 20)
  // Resposta de outra rodada não muda nada.
  assert.equal(incorporarResposta(dados, respostaCom('outra', 20), 't6').dados, dados)
})

test('histórico: "rodar mais 20" na mesma versão soma; lista nova abre a versão 2 com a diferença', () => {
  let dados = registrarInicio(LAB_VAZIO, { ativa: ativa('r1'), linhas: LINHAS, editadaEm: 'e1', total: 20 })
  dados = incorporarResposta(dados, respostaCom('r1', 20, { estado: 'pronta' }), 't').dados
  dados = registrarInicio(dados, { ativa: ativa('r2'), linhas: LINHAS, editadaEm: 'e1', total: 20 })
  dados = incorporarResposta(dados, respostaCom('r2', 20, { estado: 'pronta' }), 't').dados
  assert.equal(dados.baralhos.k.length, 1)
  assert.equal(dados.baralhos.k[0].partidas.length, 40)
  assert.equal(dados.baralhos.k[0].rodadas.length, 2)
  assert.equal(totaisDaVersao(dados.baralhos.k[0]).jogos, 40)

  const novas = ['C|Krenko, Mob Boss', '1|Sol Ring', '1|Splinter Twin']
  const proposta = versaoDaLista(dados, 'k', 'h2', novas)
  assert.equal(proposta.numero, 2)
  assert.equal(proposta.nova, true)
  assert.deepEqual(proposta.mudou?.entraram, ['Splinter Twin'])
  dados = registrarInicio(dados, { ativa: ativa('r3', 'h2'), linhas: novas, editadaEm: 'e2', total: 20 })
  assert.equal(dados.baralhos.k.length, 2)
  assert.equal(dados.baralhos.k[1].numero, 2)
  assert.equal(versaoDaLista(dados, 'k', 'h1', LINHAS).numero, 1)
})

test('histórico: rodada perdida fica com as partidas; rodada que nem começou sai', () => {
  let dados = registrarInicio(LAB_VAZIO, { ativa: ativa('r1'), linhas: LINHAS, editadaEm: 'e', total: 20 })
  dados = incorporarResposta(dados, respostaCom('r1', 6), 't').dados
  const perdida = encerrarAtiva(dados, 'perdida', 'servidor reiniciou', 't2')
  assert.equal(perdida.ativa, null)
  assert.equal(perdida.baralhos.k[0].partidas.length, 6)
  assert.equal(perdida.baralhos.k[0].rodadas[0].estado, 'perdida')

  const so = registrarInicio(LAB_VAZIO, { ativa: ativa('r9'), linhas: LINHAS, editadaEm: 'e', total: 20 })
  const sem = descartarRodada(so, 'k', 'r9')
  assert.equal(sem.ativa, null)
  assert.equal(sem.baralhos.k, undefined)
})

test('histórico: passou do teto, as versões antigas viram totais e a mais nova fica', () => {
  let dados = registrarInicio(LAB_VAZIO, { ativa: ativa('r1', 'h1'), linhas: LINHAS, editadaEm: 'e', total: 20 })
  dados = incorporarResposta(dados, respostaCom('r1', 20, { estado: 'pronta' }), '2026-12-01').dados
  dados = registrarInicio(dados, { ativa: { ...ativa('r2', 'h2'), iniciadaEm: '2026-12-02' }, linhas: ['1|Outra'], editadaEm: 'e', total: 20 })
  dados = incorporarResposta(dados, respostaCom('r2', 20, { estado: 'pronta' }), '2026-12-02').dados
  const tamanho = JSON.stringify(dados).length
  const podado = podar(dados, Math.floor(tamanho * 0.7))
  assert.ok(JSON.stringify(podado).length < tamanho)
  const [v1, v2] = podado.baralhos.k
  assert.equal(v1.partidas.length, 0)
  assert.equal(v1.podadas?.jogos, 20)
  assert.equal(totaisDaVersao(v1).jogos, 20)
  assert.equal(v2.partidas.length, 20)
})

// ---------------------------------------------------------------------------
// Cliente HTTP (fetch falso)
// ---------------------------------------------------------------------------

function fetchFalso(respostas: Record<string, () => Response>, chamadas: string[] = []): typeof fetch {
  return async (entrada, init) => {
    const chave = `${init?.method ?? 'GET'} ${String(entrada)}`
    chamadas.push(chave)
    const r = respostas[chave]
    if (r === undefined) throw new TypeError('Failed to fetch')
    return r()
  }
}

const json = (corpo: unknown, status = 200): Response =>
  new Response(JSON.stringify(corpo), { status, headers: { 'content-type': 'application/json' } })

test('cliente: cria com POST, lê a rodada, 404 vira null e DELETE 404 não é erro', async () => {
  const chamadas: string[] = []
  const cliente = clienteHttp('http://srv', fetchFalso({
    'POST http://srv/api/lab/rodadas': () => json({ id: 'r1' }, 202),
    'GET http://srv/api/lab/rodadas/r1': () => json({ id: 'r1', estado: 'rodando', total: 20, partidas: [partidaApi(0, 1, null, { estado: 'rodando', turno: 9 })] }),
    'GET http://srv/api/lab/rodadas/sumiu': () => json({ erro: 'nao achei' }, 404),
    'DELETE http://srv/api/lab/rodadas/sumiu': () => new Response(null, { status: 404 }),
  }, chamadas))
  const id = await cliente.criar({ deck: {} as never, mesas: [], paralelas: 3 })
  assert.equal(id, 'r1')
  const r = await cliente.consultar('r1')
  assert.equal(r?.estado, 'rodando')
  assert.equal(r?.partidas[0].turno, 9)
  assert.equal(await cliente.consultar('sumiu'), null)
  await cliente.cancelar('sumiu')
  assert.deepEqual(chamadas, [
    'POST http://srv/api/lab/rodadas',
    'GET http://srv/api/lab/rodadas/r1',
    'GET http://srv/api/lab/rodadas/sumiu',
    'DELETE http://srv/api/lab/rodadas/sumiu',
  ])
})

test('cliente: rede fora, recusa e resposta torta viram ErroDoLab com frase da tela', async () => {
  const semRede = clienteHttp('http://srv', fetchFalso({}))
  await assert.rejects(semRede.criar({ deck: {} as never, mesas: [], paralelas: 3 }), (e: unknown) => e instanceof ErroDoLab && /servidor do MTGPRO/.test(e.message))
  const recusa = clienteHttp('http://srv', fetchFalso({ 'POST http://srv/api/lab/rodadas': () => new Response('mesas: precisa de 20', { status: 400 }) }))
  await assert.rejects(recusa.criar({ deck: {} as never, mesas: [], paralelas: 3 }), (e: unknown) => e instanceof ErroDoLab && e.status === 400 && /precisa de 20/.test(e.message))
  const torta = clienteHttp('http://srv', fetchFalso({ 'GET http://srv/api/lab/rodadas/x': () => json({ id: 'x', estado: 'talvez', partidas: [] }) }))
  await assert.rejects(torta.consultar('x'), (e: unknown) => e instanceof ErroDoLab && /formato/.test(e.message))
})

test('normalizarRodada: partida com campo faltando cai no neutro, resumo torto vira null', () => {
  const r = normalizarRodada({
    id: 'r', estado: 'pronta', total: 20,
    partidas: [{ indice: 3, estado: 'pronta', oponentes: ['A', 'B', 'C'], posicao: 2, resumo: { winnerSeat: 'dois' } }],
  })
  assert.ok(r !== null)
  assert.equal(r.partidas[0].indice, 3)
  assert.equal(r.partidas[0].resumo, null)
  assert.equal(r.partidas[0].erro, null)
  assert.equal(normalizarRodada(null), null)
  assert.equal(normalizarRodada({ id: 'r', estado: 'pronta' }), null)
})

test('normalizarRodada: lossRound vem quando é número; ausente (ponte antiga) ou torto vira null', () => {
  const seat = (extra: Record<string, unknown>) => ({ seat: 0, name: 'A', won: false, lossReason: 'life', ...extra })
  const r = normalizarRodada({
    id: 'r', estado: 'pronta', total: 20,
    partidas: [{
      indice: 0, estado: 'pronta', oponentes: ['A', 'B', 'C'], posicao: 0,
      resumo: { winnerSeat: 1, turns: 20, rounds: 5, seats: [seat({ lossRound: 4 }), seat({ seat: 1 }), seat({ seat: 2, lossRound: 'x' })] },
    }],
  })
  const seats = r?.partidas[0].resumo?.seats ?? []
  assert.deepEqual(seats.map((s) => s.lossRound), [4, null, null])
})
