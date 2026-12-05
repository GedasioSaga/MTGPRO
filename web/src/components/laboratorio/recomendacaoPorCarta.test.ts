import assert from 'node:assert/strict'
import { test } from 'node:test'

import type { EfeitoCedo, EstatisticaDeCarta, PartidaResumida } from './estatisticas.ts'
import {
  MINIMO_POR_LADO,
  TURNO_CEDO,
  TURNO_DESCONHECIDO,
  Z_DO_EFEITO,
  efeitoCedo,
  estatisticas,
  gruposDeCartas,
  newcombe,
  resumirPartida,
  vereditoDaCarta,
} from './estatisticas.ts'
import type { DadosDoLab, VersaoGuardada } from './historicoLab.ts'
import { MAX_PARTIDAS_POR_VERSAO, gravarLab, lerLab, podar } from './historicoLab.ts'
import { normalizarResumo } from './labApi.ts'
import type { AssentoDoResumo, PartidaDaRodadaApi, ResumoDaPartida } from './labTipos.ts'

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

/** Mesa de quatro com o baralho em teste na cadeira 0; venceu ou o 1 venceu. */
function resumo(venceu: boolean, meu: Partial<AssentoDoResumo>): ResumoDaPartida {
  const vencedor = venceu ? 0 : 1
  const seats = [0, 1, 2, 3].map((s) => {
    const base = assento(s, { won: s === vencedor, lossReason: s === vencedor ? null : 'life' })
    return s === 0 ? { ...base, ...meu, seat: 0, won: venceu, lossReason: venceu ? null : 'life' as const } : base
  })
  return { winnerSeat: vencedor, turns: 32, rounds: 8, seats }
}

function partidaApi(indice: number, r: ResumoDaPartida): PartidaDaRodadaApi {
  return { indice, estado: 'pronta', oponentes: ['A', 'B', 'C'], posicao: 0, turno: null, duracaoMs: 240_000, erro: null, substitutaDe: null, resumo: r }
}

const OPS = [
  { id: 'a', nome: 'A' },
  { id: 'b', nome: 'B' },
  { id: 'c', nome: 'C' },
]

/** Resume as partidas em ordem, estendendo a tabela de cartas como a tela faz. */
function resumirTodas(resumos: readonly ResumoDaPartida[]): { partidas: PartidaResumida[]; tabela: string[] } {
  let tabela: string[] = []
  const partidas: PartidaResumida[] = []
  resumos.forEach((r, i) => {
    const saida = resumirPartida({ rodada: 'r1', partida: partidaApi(i, r), resumo: r, oponentes: OPS, tabela, terminadaEm: '2026-12-05T12:00:00Z' })
    assert.ok(saida !== null)
    tabela = saida.tabela
    partidas.push(saida.partida)
  })
  return { partidas, tabela }
}

function carta(c: Partial<EstatisticaDeCarta>): EstatisticaDeCarta {
  return { nome: 'X', manaValue: 2, naMao: 0, usada: 0, taxaDeUso: null, iaNaoJoga: false, efeito: null, veredito: 'sem-sinal', ...c }
}

function efeito(de: number, ate: number): EfeitoCedo {
  return { cedo: 10, vitoriasCedo: 5, outras: 10, vitoriasOutras: 5, pp: (de + ate) / 2, de, ate }
}

const perto = (a: number, b: number, tol = 1e-3): boolean => Math.abs(a - b) < tol

// ---------------------------------------------------------------------------
// Newcombe
// ---------------------------------------------------------------------------

test('newcombe: 56/70 contra 48/80 dá d = 0,2 e faixa de 0,0524 a 0,3339', () => {
  const r = newcombe(56, 70, 48, 80)
  assert.ok(r !== null)
  assert.ok(perto(r.d, 0.2, 1e-9), `d=${r.d}`)
  assert.ok(perto(r.de, 0.0524), `de=${r.de}`)
  assert.ok(perto(r.ate, 0.3339), `ate=${r.ate}`)
})

test('newcombe: trocar os lados inverte o sinal e as pontas; lado sem partida é null', () => {
  const ida = newcombe(56, 70, 48, 80)
  const volta = newcombe(48, 80, 56, 70)
  assert.ok(ida !== null && volta !== null)
  assert.ok(perto(volta.d, -ida.d, 1e-9))
  assert.ok(perto(volta.de, -ida.ate, 1e-9))
  assert.ok(perto(volta.ate, -ida.de, 1e-9))
  assert.equal(newcombe(3, 0, 5, 10), null)
  assert.equal(newcombe(3, 10, 0, 0), null)
  // Taxas nos extremos não estouram a faixa: diferença fica dentro de -1 a 1.
  const extremo = newcombe(10, 10, 0, 10)
  assert.ok(extremo !== null && extremo.de > 0 && extremo.ate <= 1)
  // efeitoCedo é a mesma diferença, em pontos, com a faixa mais rígida (z = 3):
  // os 95% (5,24 a 33,39) passam a -2,67 a 39,67 e já não excluem o zero.
  const e = efeitoCedo(56, 70, 48, 80)
  assert.ok(e !== null && perto(e.pp, 20, 1e-9) && perto(e.de, -2.67, 0.05) && perto(e.ate, 39.67, 0.05))
})

test('veredito do efeito exige faixa de z = 3 e ao menos 5 partidas em cada lado', () => {
  assert.equal(Z_DO_EFEITO, 3)
  // 4 de 4 com a carta cedo contra 2 de 10: diferença enorme, mas só 4 partidas de um lado.
  const pouca = efeitoCedo(4, 4, 2, 10)
  assert.equal(vereditoDaCarta({ iaNaoJoga: false, naMao: 4, usada: 4, efeito: pouca }), 'sem-sinal')
  // 12 de 12 contra 10 de 60: amostra e faixa bastam.
  const forte = efeitoCedo(12, 12, 10, 60)
  assert.ok(forte !== null && forte.cedo >= MINIMO_POR_LADO && forte.de > 0)
  assert.equal(vereditoDaCarta({ iaNaoJoga: false, naMao: 12, usada: 12, efeito: forte }), 'ajuda')
})

// ---------------------------------------------------------------------------
// Veredito
// ---------------------------------------------------------------------------

test('veredito: na ordem de certeza — IA não joga, presa, pesa, ajuda, sem sinal', () => {
  // A IA não joga ganha de tudo, até de uma carta que estaria presa e pesando.
  assert.equal(vereditoDaCarta(carta({ iaNaoJoga: true, naMao: 9, usada: 0, efeito: efeito(-30, -5) })), 'ia-nao-joga')
  // Presa: vista 4 vezes ou mais e conjurada em 25% ou menos. Ganha do efeito.
  assert.equal(vereditoDaCarta(carta({ naMao: 4, usada: 1, efeito: efeito(5, 30) })), 'presa')
  assert.equal(vereditoDaCarta(carta({ naMao: 8, usada: 2 })), 'presa')
  // Uso acima de 25%, ou menos de 4 vezes na mão: não é presa.
  assert.equal(vereditoDaCarta(carta({ naMao: 4, usada: 2 })), 'sem-sinal')
  assert.equal(vereditoDaCarta(carta({ naMao: 3, usada: 0 })), 'sem-sinal')
  // Pesa: a faixa inteira abaixo de zero. Ajuda: a faixa inteira acima.
  assert.equal(vereditoDaCarta(carta({ naMao: 6, usada: 5, efeito: efeito(-40, -2) })), 'pesa')
  assert.equal(vereditoDaCarta(carta({ naMao: 6, usada: 5, efeito: efeito(3, 41) })), 'ajuda')
  // A faixa cruza o zero (ou encosta nele), ou não há efeito: sem sinal.
  assert.equal(vereditoDaCarta(carta({ naMao: 6, usada: 5, efeito: efeito(-20, 40) })), 'sem-sinal')
  assert.equal(vereditoDaCarta(carta({ naMao: 6, usada: 5, efeito: efeito(0, 30) })), 'sem-sinal')
  assert.equal(vereditoDaCarta(carta({ naMao: 6, usada: 5, efeito: null })), 'sem-sinal')
})

test('grupos: cada carta no grupo do veredito, a mais forte primeiro', () => {
  const g = gruposDeCartas([
    carta({ nome: 'Windfall', veredito: 'ia-nao-joga' }),
    carta({ nome: 'Beast Within', veredito: 'ia-nao-joga' }),
    carta({ nome: 'Presa leve', naMao: 4, usada: 1, taxaDeUso: 0.25, veredito: 'presa' }),
    carta({ nome: 'Presa forte', naMao: 9, usada: 0, taxaDeUso: 0, veredito: 'presa' }),
    carta({ nome: 'Pesa pouco', efeito: efeito(-20, -1), veredito: 'pesa' }),
    carta({ nome: 'Pesa muito', efeito: efeito(-50, -10), veredito: 'pesa' }),
    carta({ nome: 'Ajuda pouco', efeito: efeito(1, 21), veredito: 'ajuda' }),
    carta({ nome: 'Ajuda muito', efeito: efeito(10, 50), veredito: 'ajuda' }),
    carta({ nome: 'Neutra' }),
  ])
  assert.deepEqual(g['ia-nao-joga'].map((c) => c.nome), ['Beast Within', 'Windfall'])
  assert.deepEqual(g.presa.map((c) => c.nome), ['Presa forte', 'Presa leve'])
  assert.deepEqual(g.pesa.map((c) => c.nome), ['Pesa muito', 'Pesa pouco'])
  assert.deepEqual(g.ajuda.map((c) => c.nome), ['Ajuda muito', 'Ajuda pouco'])
  assert.deepEqual(g['sem-sinal'].map((c) => c.nome), ['Neutra'])
})

// ---------------------------------------------------------------------------
// Do resumo à estatística
// ---------------------------------------------------------------------------

test('resumo antigo, sem aiUnplayable nem firstSeen: campos ficam ausentes e nada é marcado', () => {
  const cru = resumo(true, { openingHand: ['Sol Ring'], cast: { 'Sol Ring': 1 } })
  const lido = normalizarResumo(JSON.parse(JSON.stringify(cru)))
  assert.ok(lido !== null)
  assert.equal('aiUnplayable' in lido.seats[0], false)
  assert.equal('firstSeen' in lido.seats[0], false)
  const { partidas, tabela } = resumirTodas([lido])
  assert.equal('iaNaoJoga' in partidas[0], false)
  assert.equal('vistaNoTurno' in partidas[0], false)
  const s = estatisticas(partidas, tabela, [{ nome: 'Sol Ring', manaValue: 1 }])
  assert.equal(s.partidasComTurno, 0)
  assert.equal(s.partidasComIa, 0)
  assert.equal(s.cartas[0].efeito, null)
  assert.equal(s.cartas[0].iaNaoJoga, false)
})

test('normalizar: firstSeen só com inteiros >= 0; aiUnplayable só com textos; forma torta cai fora', () => {
  const lido = normalizarResumo({
    winnerSeat: 0,
    turns: 8,
    rounds: 2,
    seats: [
      { seat: 0, aiUnplayable: ['Windfall', 3, null], firstSeen: { 'Sol Ring': 0, Opt: 2.7, Ruim: -1, Texto: '3' } },
      { seat: 1, aiUnplayable: 'Windfall', firstSeen: [1, 2] },
    ],
  })
  assert.ok(lido !== null)
  assert.deepEqual(lido.seats[0].aiUnplayable, ['Windfall'])
  assert.deepEqual(lido.seats[0].firstSeen, { 'Sol Ring': 0, Opt: 2 })
  assert.equal(lido.seats[1].aiUnplayable, undefined)
  assert.equal(lido.seats[1].firstSeen, undefined)
})

test('resumo novo: turno visto casado com naMao; mão inicial é 0 e compra sem turno fica desconhecida', () => {
  const r = resumo(true, {
    openingHand: ['Sol Ring', 'Fire // Ice'],
    drawn: { Opt: 1, 'Goblin Matron': 1 },
    cast: { 'Sol Ring': 1 },
    // A ponte esqueceu Fire // Ice (mão inicial) e Goblin Matron (comprada).
    firstSeen: { 'Sol Ring': 0, Opt: 3, 'Lightning Bolt': 7 },
    aiUnplayable: ['Windfall'],
  })
  const { partidas, tabela } = resumirTodas([r])
  const p = partidas[0]
  const turnoDe = (nome: string): number | undefined => p.vistaNoTurno?.[p.naMao.indexOf(tabela.indexOf(nome))]
  assert.equal(p.vistaNoTurno?.length, p.naMao.length)
  assert.equal(turnoDe('sol ring'), 0)
  assert.equal(turnoDe('fire'), 0)
  assert.equal(turnoDe('opt'), 3)
  // Carta só no firstSeen também passou pela mão.
  assert.equal(turnoDe('lightning bolt'), 7)
  assert.equal(turnoDe('goblin matron'), TURNO_DESCONHECIDO)
  assert.deepEqual(p.iaNaoJoga, [tabela.indexOf('windfall')])
})

test('uso: carta tutorada (conjurada sem passar pela mão) não conta e o uso nunca passa de 100%', () => {
  const { partidas, tabela } = resumirTodas([
    // Recrutador buscado por tutor e conjurado: não passou pela mão.
    resumo(true, { openingHand: ['Sol Ring'], cast: { 'Sol Ring': 1, 'Imperial Recruiter': 1 }, firstSeen: { 'Sol Ring': 0 } }),
    resumo(false, { openingHand: [], cast: { 'Imperial Recruiter': 2 }, firstSeen: {} }),
    // Aqui ele foi comprado e conjurado.
    resumo(false, { drawn: { 'Imperial Recruiter': 1 }, cast: { 'Imperial Recruiter': 1 }, firstSeen: { 'Imperial Recruiter': 2 } }),
  ])
  const s = estatisticas(partidas, tabela, [
    { nome: 'Imperial Recruiter', manaValue: 3 },
    { nome: 'Sol Ring', manaValue: 1 },
  ])
  const recrutador = s.cartas[0]
  assert.equal(recrutador.naMao, 1)
  assert.equal(recrutador.usada, 1)
  assert.equal(recrutador.taxaDeUso, 1)
  for (const c of s.cartas) assert.ok(c.taxaDeUso === null || c.taxaDeUso <= 1, `${c.nome}: ${c.taxaDeUso}`)
})

test('efeito: mão até o turno 5 contra as outras partidas com turno; antigas e turno desconhecido ficam fora', () => {
  const resumos: ResumoDaPartida[] = []
  for (let i = 0; i < 40; i++) {
    const cedo = i < 20
    // Cedo: 15 de 20 vitórias. Nas outras: 5 de 20.
    const venceu = cedo ? i < 15 : i < 25
    resumos.push(resumo(venceu, {
      openingHand: cedo && i % 2 === 0 ? ['Goblin Matron'] : [],
      drawn: cedo && i % 2 === 1 ? { 'Goblin Matron': 1 } : i >= 30 ? { 'Goblin Matron': 1 } : {},
      // Cedo: mão inicial (0) ou comprada no turno 5. Nas outras, quando vem, chega no turno 6: não é cedo.
      firstSeen: cedo ? { 'Goblin Matron': i % 2 === 0 ? 0 : TURNO_CEDO } : i >= 30 ? { 'Goblin Matron': TURNO_CEDO + 1 } : {},
      // Conjurada sempre que pode: sem isso ela seria "presa na mão", que vem antes de "ajuda".
      cast: { 'Goblin Matron': 1 },
    }))
  }
  // Duas partidas de ponte antiga (sem firstSeen) e uma com a carta na mão sem turno: nenhuma entra no efeito.
  resumos.push(resumo(true, { openingHand: ['Goblin Matron'] }))
  resumos.push(resumo(true, { drawn: { 'Goblin Matron': 1 } }))
  resumos.push(resumo(true, { drawn: { 'Goblin Matron': 1 }, firstSeen: {} }))
  const { partidas, tabela } = resumirTodas(resumos)
  const s = estatisticas(partidas, tabela, [{ nome: 'Goblin Matron', manaValue: 3 }])
  assert.equal(s.n, 43)
  assert.equal(s.partidasComTurno, 41)
  const matron = s.cartas[0]
  assert.ok(matron.efeito !== null)
  assert.equal(matron.efeito.cedo, 20)
  assert.equal(matron.efeito.vitoriasCedo, 15)
  // 41 com turno, menos 20 cedo, menos 1 com turno desconhecido.
  assert.equal(matron.efeito.outras, 20)
  assert.equal(matron.efeito.vitoriasOutras, 5)
  assert.ok(perto(matron.efeito.pp, 50, 1e-9))
  assert.ok(matron.efeito.de > 0, `de=${matron.efeito.de}`)
  assert.equal(matron.veredito, 'ajuda')
  assert.ok(s.meiaFaixaTipica !== null && perto(s.meiaFaixaTipica, (matron.efeito.ate - matron.efeito.de) / 2, 1e-9))
})

test('efeito: carta que chega cedo nas derrotas pesa contra; IA não joga vale se aparece em qualquer partida', () => {
  const resumos: ResumoDaPartida[] = []
  for (let i = 0; i < 30; i++) {
    const venceu = i % 3 === 0
    resumos.push(resumo(venceu, {
      openingHand: venceu ? [] : ['Pinnacle Monk'],
      cast: venceu ? {} : { 'Pinnacle Monk': 1 },
      firstSeen: venceu ? {} : { 'Pinnacle Monk': 0 },
      // Só a primeira partida traz a lista: basta para marcar.
      ...(i === 0 ? { aiUnplayable: ['Windfall'] } : {}),
    }))
  }
  resumos.push(resumo(false, { openingHand: ['Windfall'] }))
  const { partidas, tabela } = resumirTodas(resumos)
  const s = estatisticas(partidas, tabela, [
    { nome: 'Pinnacle Monk', manaValue: 5 },
    { nome: 'Windfall', manaValue: 3 },
  ])
  const [monge, windfall] = s.cartas
  assert.ok(monge.efeito !== null && monge.efeito.ate < 0)
  assert.equal(monge.veredito, 'pesa')
  assert.equal(windfall.iaNaoJoga, true)
  assert.equal(windfall.veredito, 'ia-nao-joga')
  assert.equal(s.partidasComIa, 1)
})

// ---------------------------------------------------------------------------
// Histórico
// ---------------------------------------------------------------------------

function memoria(): { getItem: (k: string) => string | null; setItem: (k: string, v: string) => void } {
  const mapa = new Map<string, string>()
  return { getItem: (k) => mapa.get(k) ?? null, setItem: (k, v) => void mapa.set(k, v) }
}

function versaoCom(partidas: PartidaResumida[], cartas: string[]): VersaoGuardada {
  return { numero: 1, hash: 'h', criadaEm: '', editadaEm: '', lista: [], mudou: null, cartas, partidas, rodadas: [], podadas: null }
}

test('histórico: partida antiga lê sem os campos novos; campo novo torto cai fora sem levar a partida', () => {
  const { partidas, tabela } = resumirTodas([
    resumo(true, { openingHand: ['Sol Ring'], firstSeen: { 'Sol Ring': 0 }, aiUnplayable: ['Windfall'] }),
    resumo(false, { openingHand: ['Sol Ring'] }),
  ])
  const [nova, antiga] = partidas
  const torta = { ...nova, indice: 7, iaNaoJoga: 'Windfall', vistaNoTurno: [0, 1, 2] } as unknown as PartidaResumida
  const dados: DadosDoLab = { baralhoEmTeste: 'd', ativa: null, baralhos: { d: [versaoCom([nova, antiga, torta], tabela)] } }
  const arm = memoria()
  assert.equal(gravarLab(dados, arm).ok, true)
  const lidas = lerLab(arm).baralhos.d[0].partidas
  assert.equal(lidas.length, 3)
  assert.deepEqual(lidas[0].vistaNoTurno, nova.vistaNoTurno)
  assert.deepEqual(lidas[0].iaNaoJoga, nova.iaNaoJoga)
  assert.equal('vistaNoTurno' in lidas[1], false)
  assert.equal('iaNaoJoga' in lidas[1], false)
  assert.equal('vistaNoTurno' in lidas[2], false)
  assert.equal('iaNaoJoga' in lidas[2], false)
})

test('histórico: a poda de 200 partidas por versão mantém os campos novos nas que ficam', () => {
  const resumos = Array.from({ length: MAX_PARTIDAS_POR_VERSAO + 10 }, (_, i) =>
    resumo(i % 4 === 0, { openingHand: ['Sol Ring'], firstSeen: { 'Sol Ring': 0 }, aiUnplayable: ['Windfall'] }))
  const { partidas, tabela } = resumirTodas(resumos)
  const podado = podar({ baralhoEmTeste: 'd', ativa: null, baralhos: { d: [versaoCom(partidas, tabela)] } })
  const ficaram = podado.baralhos.d[0].partidas
  assert.equal(ficaram.length, MAX_PARTIDAS_POR_VERSAO)
  assert.ok(ficaram.every((p) => p.vistaNoTurno !== undefined && p.iaNaoJoga !== undefined))
  assert.equal(podado.baralhos.d[0].podadas?.jogos, 10)
})
