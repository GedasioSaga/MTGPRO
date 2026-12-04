/**
 * Das partidas do Laboratório às estatísticas da tela. Lógica pura: nada de
 * React, nada de `window` — roda em `node --test`.
 *
 * Duas etapas, e o corte entre elas é o que mantém o `localStorage` pequeno:
 *
 * 1. `resumirPartida` lê o `summary` da ponte (dezenas de nomes de carta por
 *    assento, quatro assentos) e guarda só o que a tela usa do baralho em
 *    teste, com as cartas como ÍNDICES numa tabela de nomes da versão. Uma
 *    partida resumida cabe em ~200 bytes.
 * 2. `estatisticas` agrega N partidas resumidas. É linear no número de
 *    partidas e no de cartas vistas — 100 partidas custam milésimos de
 *    segundo —, e a tela ainda a memoriza pela identidade da lista.
 *
 * "Turno" na tela é sempre o turno DE CADA JOGADOR (a volta da mesa), não o
 * turno global do Forge, que numa mesa de quatro anda de quatro em quatro.
 */
import type { MotivoDaDerrota, PartidaDaRodadaApi, ResumoDaPartida } from './labTipos.ts'
import { JOGADORES_NA_MESA, oponenteNaCadeira } from './sorteio.ts'

export type Resultado = 'vitoria' | 'derrota' | 'empate'

export interface OponenteDaMesa {
  /** Id do baralho no Editor; `null` quando a mesa veio só com o nome. */
  id: string | null
  nome: string
}

/** O que fica guardado de cada partida terminada. */
export interface PartidaResumida {
  rodada: string
  indice: number
  substitutaDe: number | null
  terminadaEm: string
  duracaoMs: number | null
  posicao: number
  oponentes: OponenteDaMesa[]
  resultado: Resultado
  /** A volta da mesa em que a partida acabou (`rounds`). */
  turnoFinal: number
  /** A volta em que o baralho em teste saiu da mesa; igual a `turnoFinal` se ficou até o fim. */
  turnoDeSaida: number
  motivo: MotivoDaDerrota | null
  /** Índice em `oponentes` de quem venceu, quando foi um oponente. */
  vencedor: number | null
  mulligans: number
  terrenosNaMao: number
  terrenosPorTurno: number[]
  /** A volta em que o comandante foi conjurado pela primeira vez. */
  comandanteNoTurno: number | null
  /** Índices na tabela de cartas da versão: passaram pela mão (mão inicial ou compra). */
  naMao: number[]
  /** Índices na tabela de cartas da versão: conjuradas ao menos uma vez. */
  conjuradas: number[]
}

/**
 * A chave de uma carta no Laboratório: a face da frente, sem caixa.
 *
 * A ponte manda dupla face como "Frente // Verso"; o catálogo pode ter só a
 * frente. Casar pela frente cobre os dois lados sem depender de qual deles
 * acertou o nome inteiro.
 */
export function chaveDaCarta(nome: string): string {
  const corte = nome.indexOf(' // ')
  return (corte >= 0 ? nome.slice(0, corte) : nome).trim().toLowerCase()
}

/**
 * A volta da mesa em que caiu um turno global do Forge. Exata enquanto
 * ninguém saiu da mesa; depois de uma eliminação as voltas ficam mais curtas
 * e a conta adianta um pouco — o comandante quase sempre entra antes disso.
 */
export function voltaDoTurnoGlobal(turnoGlobal: number, jogadores: number = JOGADORES_NA_MESA): number {
  return Math.max(1, Math.ceil(turnoGlobal / Math.max(1, jogadores)))
}

function indicesDe(nomes: Iterable<string>, tabela: string[], mapa: Map<string, number>): number[] {
  const saida = new Set<number>()
  for (const nome of nomes) {
    const chave = chaveDaCarta(nome)
    if (chave.length === 0) continue
    let i = mapa.get(chave)
    if (i === undefined) {
      i = tabela.length
      tabela.push(chave)
      mapa.set(chave, i)
    }
    saida.add(i)
  }
  return [...saida].sort((a, b) => a - b)
}

export interface EntradaDoResumo {
  rodada: string
  partida: PartidaDaRodadaApi
  resumo: ResumoDaPartida
  /** Os oponentes da mesa, na ordem das cadeiras livres. */
  oponentes: OponenteDaMesa[]
  /** A tabela de cartas da versão até aqui. Não é alterada. */
  tabela: readonly string[]
  terminadaEm: string
}

/**
 * Uma partida pronta, resumida para guardar. Devolve a tabela de cartas
 * estendida com os nomes novos, ou `null` quando o resumo não tem o assento
 * do baralho em teste (resumo estragado: melhor descartar do que contar errado).
 */
export function resumirPartida(e: EntradaDoResumo): { partida: PartidaResumida; tabela: string[] } | null {
  const { partida, resumo } = e
  const meu = resumo.seats.find((s) => s.seat === partida.posicao)
  if (meu === undefined) return null
  const jogadores = Math.max(resumo.seats.length, 1)

  let resultado: Resultado
  if (resumo.winnerSeat === null) resultado = 'empate'
  else resultado = resumo.winnerSeat === partida.posicao ? 'vitoria' : 'derrota'

  let vencedor: number | null = null
  if (resultado === 'derrota' && resumo.winnerSeat !== null) {
    const indice = oponenteNaCadeira(resumo.winnerSeat, partida.posicao)
    vencedor = indice >= 0 && indice < e.oponentes.length ? indice : null
  }

  const turnoFinal = Math.max(1, resumo.rounds)
  // landsByTurn conta só turnos próprios fechados: quem morre na volta k antes
  // de fechar o próprio turno tem k-1 entradas. Fica só para resumo de ponte
  // antiga, que não manda lossRound.
  const turnoDeSaida = resultado === 'derrota' && meu.lossReason !== null
    ? Math.min(turnoFinal, Math.max(1, meu.lossRound ?? meu.landsByTurn.length))
    : turnoFinal

  const tabela = e.tabela.slice()
  const mapa = new Map<string, number>(tabela.map((chave, i) => [chave, i]))
  const naMao = indicesDe([...meu.openingHand, ...Object.keys(meu.drawn)], tabela, mapa)
  const conjuradas = indicesDe(
    Object.entries(meu.cast).filter(([, vezes]) => vezes > 0).map(([nome]) => nome),
    tabela,
    mapa,
  )
  const primeiro = meu.commanderCastTurns.length > 0 ? Math.min(...meu.commanderCastTurns) : null

  return {
    tabela,
    partida: {
      rodada: e.rodada,
      indice: partida.indice,
      substitutaDe: partida.substitutaDe,
      terminadaEm: e.terminadaEm,
      duracaoMs: partida.duracaoMs,
      posicao: partida.posicao,
      oponentes: e.oponentes,
      resultado,
      turnoFinal,
      turnoDeSaida,
      motivo: resultado === 'derrota' ? meu.lossReason ?? 'other' : null,
      vencedor,
      mulligans: Math.max(0, meu.mulligans),
      terrenosNaMao: Math.max(0, meu.landsInOpeningHand),
      terrenosPorTurno: meu.landsByTurn.slice(),
      comandanteNoTurno: primeiro === null ? null : voltaDoTurnoGlobal(primeiro, jogadores),
      naMao,
      conjuradas,
    },
  }
}

// ---------------------------------------------------------------------------
// Contas
// ---------------------------------------------------------------------------

/** Média; 0 para lista vazia (quem chama decide se mostra). */
export function media(valores: readonly number[]): number {
  if (valores.length === 0) return 0
  let soma = 0
  for (const v of valores) soma += v
  return soma / valores.length
}

/** Quantil com interpolação linear sobre uma lista JÁ ordenada. */
export function quantil(ordenados: readonly number[], q: number): number {
  if (ordenados.length === 0) return 0
  const pos = (ordenados.length - 1) * q
  const base = Math.floor(pos)
  const resto = pos - base
  const proximo = ordenados[base + 1]
  return proximo === undefined ? ordenados[base] : ordenados[base] + resto * (proximo - ordenados[base])
}

/** z de 95% bicaudal. */
const Z_95 = 1.96

/** Intervalo de Wilson de 95% para `k` vitórias em `n` partidas; `[0, 1]` sem partidas. */
export function wilson(k: number, n: number, z: number = Z_95): [number, number] {
  if (n <= 0) return [0, 1]
  const p = k / n
  const z2 = z * z
  const den = 1 + z2 / n
  const centro = (p + z2 / (2 * n)) / den
  const meia = (z * Math.sqrt((p * (1 - p)) / n + z2 / (4 * n * n))) / den
  return [Math.max(0, centro - meia), Math.min(1, centro + meia)]
}

/** Meia largura aproximada da faixa com `n` partidas, na taxa `p` (a frase "com 80 partidas…"). */
export function meiaFaixaCom(n: number, p: number): number {
  const pp = Math.min(0.95, Math.max(0.05, p))
  return Z_95 * Math.sqrt((pp * (1 - pp)) / Math.max(1, n))
}

/** A chance de vencer de cada jogador numa mesa de quatro: o "acaso". */
export const BASE_DA_MESA = 1 / JOGADORES_NA_MESA

/** Abaixo disto, um lado da comparação de uma carta é palpite. */
export const AMOSTRA_MINIMA = 5
/** Vezes na mão, sem nenhuma conjuração, para a carta virar "nunca conjurada". */
export const VEZES_NA_MAO_PARA_NUNCA = 2
/** Terrenos na mão inicial: de 0 a 7. */
export const MAX_TERRENOS_NA_MAO = 7

export type Leitura = 'acima' | 'abaixo' | 'indefinida'

export interface PontoDeTurno {
  turno: number
  resultado: Resultado
  /** O número da partida na rodada (1-based), para a dica. */
  numero: number
  duracaoMs: number | null
}

export interface MotivoContado {
  motivo: MotivoDaDerrota
  n: number
}

export interface OponenteContado {
  chave: string
  nome: string
  id: string | null
  mesas: number
  venceu: number
}

export interface MaoContada {
  terrenos: number
  n: number
  vitorias: number
}

export interface PontoDaCurva {
  turno: number
  n: number
  media: number
  q1: number
  q3: number
}

export interface CartaDoDeck {
  nome: string
  manaValue: number
}

export interface EstatisticaDeCarta {
  nome: string
  manaValue: number
  naMao: number
  conjurada: number
  vitoriasConjurada: number
  semConjurar: number
  vitoriasSem: number
  taxaConjurada: number | null
  taxaSem: number | null
  /** Pontos percentuais: vitória ao conjurar menos vitória sem conjurar. */
  diferenca: number | null
  amostraPequena: boolean
  nuncaConjurada: boolean
}

export interface Estatisticas {
  n: number
  vitorias: number
  derrotas: number
  empates: number
  taxa: number
  faixa: [number, number]
  leitura: Leitura
  turnoMedioVitoria: number | null
  turnoMedioDerrota: number | null
  pontosDeTurno: PontoDeTurno[]
  motivos: MotivoContado[]
  oponentes: OponenteContado[]
  maos: MaoContada[]
  /** Sem mulligan, um, dois, três ou mais. */
  mulligans: [number, number, number, number]
  mulliganMedio: number
  curva: PontoDaCurva[]
  /** Partidas mínimas num turno para a curva continuar. */
  minimoDaCurva: number
  comandanteVezes: number
  comandanteTurnoMedio: number | null
  cartas: EstatisticaDeCarta[]
}

/** Motivos que aparecem mesmo zerados: os três jeitos comuns de sair de uma mesa de Commander. */
const MOTIVOS_SEMPRE: readonly MotivoDaDerrota[] = ['life', 'commanderDamage', 'poison']

function chaveDoOponente(o: OponenteDaMesa): string {
  return o.id ?? `nome:${o.nome}`
}

/** Leitura da faixa contra o acaso de uma mesa de quatro. */
export function lerFaixa([lo, hi]: [number, number], n: number): Leitura {
  if (n === 0) return 'indefinida'
  if (lo > BASE_DA_MESA) return 'acima'
  if (hi < BASE_DA_MESA) return 'abaixo'
  return 'indefinida'
}

/**
 * As estatísticas de um conjunto de partidas da MESMA versão do baralho.
 *
 * `tabela` é a tabela de cartas da versão (os índices de `naMao` e
 * `conjuradas`); `cartasDoDeck` são as mágicas da lista atual, sem terrenos
 * e sem o comandante, que é quem decide quais linhas a tabela de cartas tem.
 */
export function estatisticas(
  partidas: readonly PartidaResumida[],
  tabela: readonly string[],
  cartasDoDeck: readonly CartaDoDeck[],
): Estatisticas {
  const n = partidas.length
  let vitorias = 0
  let derrotas = 0
  const turnosVitoria: number[] = []
  const turnosDerrota: number[] = []
  const pontosDeTurno: PontoDeTurno[] = []
  const motivos = new Map<MotivoDaDerrota, number>(MOTIVOS_SEMPRE.map((m) => [m, 0]))
  const oponentes = new Map<string, OponenteContado>()
  const maos: MaoContada[] = Array.from({ length: MAX_TERRENOS_NA_MAO + 1 }, (_, terrenos) => ({ terrenos, n: 0, vitorias: 0 }))
  const mulligans: [number, number, number, number] = [0, 0, 0, 0]
  let somaMulligans = 0
  const comandante: number[] = []
  const naMao = new Uint32Array(tabela.length)
  const conjurada = new Uint32Array(tabela.length)
  const vitoriasConjurada = new Uint32Array(tabela.length)
  let maiorTurno = 0

  for (const p of partidas) {
    const venceu = p.resultado === 'vitoria'
    if (venceu) {
      vitorias += 1
      turnosVitoria.push(p.turnoFinal)
    } else if (p.resultado === 'derrota') {
      derrotas += 1
      turnosDerrota.push(p.turnoDeSaida)
      const motivo = p.motivo ?? 'other'
      motivos.set(motivo, (motivos.get(motivo) ?? 0) + 1)
    }
    pontosDeTurno.push({
      turno: venceu ? p.turnoFinal : p.turnoDeSaida,
      resultado: p.resultado,
      numero: p.indice + 1,
      duracaoMs: p.duracaoMs,
    })

    p.oponentes.forEach((o, i) => {
      const chave = chaveDoOponente(o)
      const atual = oponentes.get(chave) ?? { chave, nome: o.nome, id: o.id, mesas: 0, venceu: 0 }
      atual.mesas += 1
      if (p.vencedor === i) atual.venceu += 1
      oponentes.set(chave, atual)
    })

    const mao = maos[Math.min(MAX_TERRENOS_NA_MAO, Math.max(0, p.terrenosNaMao))]
    mao.n += 1
    if (venceu) mao.vitorias += 1
    mulligans[Math.min(3, p.mulligans)] += 1
    somaMulligans += p.mulligans

    if (p.comandanteNoTurno !== null) comandante.push(p.comandanteNoTurno)
    maiorTurno = Math.max(maiorTurno, p.terrenosPorTurno.length)

    for (const i of p.naMao) if (i < naMao.length) naMao[i] += 1
    for (const i of p.conjuradas) {
      if (i >= conjurada.length) continue
      conjurada[i] += 1
      if (venceu) vitoriasConjurada[i] += 1
    }
  }

  // A curva de terrenos: a cada turno, só as partidas que chegaram nele.
  const minimoDaCurva = n >= 10 ? 5 : 3
  const curva: PontoDaCurva[] = []
  for (let t = 1; t <= maiorTurno; t++) {
    const valores: number[] = []
    for (const p of partidas) if (p.terrenosPorTurno.length >= t) valores.push(p.terrenosPorTurno[t - 1])
    if (valores.length < minimoDaCurva) break
    valores.sort((a, b) => a - b)
    curva.push({ turno: t, n: valores.length, media: media(valores), q1: quantil(valores, 0.25), q3: quantil(valores, 0.75) })
  }

  const indiceDaChave = new Map<string, number>(tabela.map((chave, i) => [chave, i]))
  const vistas = new Set<string>()
  const cartas: EstatisticaDeCarta[] = []
  for (const carta of cartasDoDeck) {
    const chave = chaveDaCarta(carta.nome)
    if (vistas.has(chave)) continue
    vistas.add(chave)
    const i = indiceDaChave.get(chave)
    const mao = i === undefined ? 0 : naMao[i]
    const conj = i === undefined ? 0 : conjurada[i]
    const vConj = i === undefined ? 0 : vitoriasConjurada[i]
    const sem = n - conj
    const vSem = vitorias - vConj
    const taxaConjurada = conj > 0 ? vConj / conj : null
    const taxaSem = sem > 0 ? vSem / sem : null
    cartas.push({
      nome: carta.nome,
      manaValue: carta.manaValue,
      naMao: mao,
      conjurada: conj,
      vitoriasConjurada: vConj,
      semConjurar: sem,
      vitoriasSem: vSem,
      taxaConjurada,
      taxaSem,
      diferenca: taxaConjurada !== null && taxaSem !== null ? (taxaConjurada - taxaSem) * 100 : null,
      amostraPequena: conj < AMOSTRA_MINIMA || sem < AMOSTRA_MINIMA,
      nuncaConjurada: mao >= VEZES_NA_MAO_PARA_NUNCA && conj === 0,
    })
  }

  const listaDeMotivos: MotivoContado[] = [...motivos.entries()]
    .filter(([motivo, quantas]) => quantas > 0 || MOTIVOS_SEMPRE.includes(motivo))
    .map(([motivo, quantas]) => ({ motivo, n: quantas }))
    .sort((a, b) => b.n - a.n)

  const listaDeOponentes = [...oponentes.values()].sort(
    (a, b) => b.venceu / b.mesas - a.venceu / a.mesas || b.mesas - a.mesas || a.nome.localeCompare(b.nome, 'pt'),
  )

  const faixa = wilson(vitorias, n)
  return {
    n,
    vitorias,
    derrotas,
    empates: n - vitorias - derrotas,
    taxa: n > 0 ? vitorias / n : 0,
    faixa,
    leitura: lerFaixa(faixa, n),
    turnoMedioVitoria: turnosVitoria.length > 0 ? media(turnosVitoria) : null,
    turnoMedioDerrota: turnosDerrota.length > 0 ? media(turnosDerrota) : null,
    pontosDeTurno,
    motivos: listaDeMotivos,
    oponentes: listaDeOponentes,
    maos,
    mulligans,
    mulliganMedio: n > 0 ? somaMulligans / n : 0,
    curva,
    minimoDaCurva,
    comandanteVezes: comandante.length,
    comandanteTurnoMedio: comandante.length > 0 ? media(comandante) : null,
    cartas,
  }
}

/** O oponente que mais vence quando está na mesa, com amostra mínima de 3 mesas quando há. */
export function piorOponente(lista: readonly OponenteContado[]): OponenteContado | null {
  return lista.find((o) => o.mesas >= 3 && o.venceu > 0) ?? lista[0] ?? null
}

/** A comparação das mãos por número de terrenos, com pelo menos 3 mãos por grupo. */
export function melhorEPiorMao(maos: readonly MaoContada[]): { melhor: MaoContada; pior: MaoContada } | null {
  const comAmostra = maos.filter((m) => m.n >= 3)
  if (comAmostra.length < 2) return null
  const ordenadas = comAmostra.slice().sort((a, b) => b.vitorias / b.n - a.vitorias / a.n)
  return { melhor: ordenadas[0], pior: ordenadas[ordenadas.length - 1] }
}
