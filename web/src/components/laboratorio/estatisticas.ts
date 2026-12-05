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
  /**
   * Índices das cartas que a IA do Forge nunca joga (`aiUnplayable`).
   * Ausente: partida de antes da ponte mandar a lista — não se sabe.
   */
  iaNaoJoga?: number[]
  /**
   * O turno próprio em que cada carta de `naMao` chegou à mão (mesma ordem
   * e mesmo tamanho; 0 é a mão inicial, `TURNO_DESCONHECIDO` quando a ponte
   * não disse). Ausente: partida de antes do `firstSeen` — fica fora da
   * conta do efeito.
   */
  vistaNoTurno?: number[]
}

/** Em `vistaNoTurno`: a carta passou pela mão, mas a ponte não disse quando. */
export const TURNO_DESCONHECIDO = -1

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
  // `firstSeen` só tem carta que passou pela mão: entra em `naMao` também,
  // para as duas listas nunca discordarem.
  const vistas = meu.firstSeen === undefined ? null : turnoVistoPorChave(meu.firstSeen, meu.openingHand)
  const naMao = indicesDe([...meu.openingHand, ...Object.keys(meu.drawn), ...Object.keys(meu.firstSeen ?? {})], tabela, mapa)
  const conjuradas = indicesDe(
    Object.entries(meu.cast).filter(([, vezes]) => vezes > 0).map(([nome]) => nome),
    tabela,
    mapa,
  )
  const iaNaoJoga = meu.aiUnplayable === undefined ? null : indicesDe(meu.aiUnplayable, tabela, mapa)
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
      ...(iaNaoJoga === null ? {} : { iaNaoJoga }),
      ...(vistas === null ? {} : { vistaNoTurno: naMao.map((i) => vistas.get(tabela[i]) ?? TURNO_DESCONHECIDO) }),
    },
  }
}

/**
 * O menor turno em que cada carta (pela chave) chegou à mão. Carta da mão
 * inicial é 0 mesmo que a ponte esqueça de dizer.
 */
function turnoVistoPorChave(firstSeen: Record<string, number>, maoInicial: readonly string[]): Map<string, number> {
  const vistas = new Map<string, number>()
  for (const [nome, turno] of Object.entries(firstSeen)) {
    const chave = chaveDaCarta(nome)
    if (chave.length === 0 || turno < 0) continue
    const antes = vistas.get(chave)
    if (antes === undefined || turno < antes) vistas.set(chave, turno)
  }
  for (const nome of maoInicial) {
    const chave = chaveDaCarta(nome)
    if (chave.length > 0) vistas.set(chave, 0)
  }
  return vistas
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

/** A diferença entre duas taxas e a faixa de 95% dela, em proporção (0,2 = 20 pontos). */
export interface DiferencaComFaixa {
  d: number
  de: number
  ate: number
}

/**
 * A diferença `k1/n1 - k2/n2` com o intervalo de 95% de Newcombe (o híbrido
 * de Wilson, método 10): junta as duas faixas de Wilson em vez de supor
 * normalidade, então não estoura com taxa perto de 0 ou de 1 nem com
 * amostra pequena. `null` quando um dos lados não tem partida.
 */
export function newcombe(k1: number, n1: number, k2: number, n2: number, z: number = Z_95): DiferencaComFaixa | null {
  if (n1 <= 0 || n2 <= 0) return null
  const p1 = k1 / n1
  const p2 = k2 / n2
  const [l1, u1] = wilson(k1, n1, z)
  const [l2, u2] = wilson(k2, n2, z)
  const d = p1 - p2
  return {
    d,
    de: d - Math.sqrt((p1 - l1) ** 2 + (u2 - p2) ** 2),
    ate: d + Math.sqrt((u1 - p1) ** 2 + (p2 - l2) ** 2),
  }
}

/** Meia largura aproximada da faixa com `n` partidas, na taxa `p` (a frase "com 80 partidas…"). */
export function meiaFaixaCom(n: number, p: number): number {
  const pp = Math.min(0.95, Math.max(0.05, p))
  return Z_95 * Math.sqrt((pp * (1 - pp)) / Math.max(1, n))
}

/** A chance de vencer de cada jogador numa mesa de quatro: o "acaso". */
export const BASE_DA_MESA = 1 / JOGADORES_NA_MESA

/**
 * "Cedo" é ter a carta na mão até este turno próprio (0 é a mão inicial).
 * Comparar partidas pela carta ter chegado CEDO, e não por ter sido
 * conjurada, tira o viés da partida longa: quem vence joga mais turnos e
 * conjura mais, então "vitória ao conjurar" faz quase toda carta parecer boa.
 */
export const TURNO_CEDO = 5
/** Vezes na mão para uma carta pouco usada virar "presa na mão". */
export const VEZES_NA_MAO_PARA_PRESA = 4
/** Uso (conjurada / vezes na mão) até aqui conta como "presa na mão". */
export const USO_MAXIMO_DA_PRESA = 0.25
/**
 * z da faixa do efeito por carta: 3 (~99,7%), e não o 1,96 dos 95%. O
 * Laboratório julga ~80 cartas de um baralho de uma vez; com 95%, umas 4
 * delas sairiam "ajuda" ou "pesa" por puro acaso em toda rodada. Com 3,
 * ~0,2 por baralho: o painel acerta mais e pede mais partidas para falar.
 */
export const Z_DO_EFEITO = 3
/** Partidas mínimas em cada lado (com a carta cedo e sem) para o efeito virar veredito. */
export const MINIMO_POR_LADO = 5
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

/**
 * O que o Laboratório diz de uma carta, do mais certo para o menos certo:
 * a IA não a joga (fato do script), ela fica presa na mão (contagem), ela
 * pesa contra ou ajuda (a faixa provável inteira de um lado do zero), ou
 * ainda não há sinal.
 */
export type Veredito = 'ia-nao-joga' | 'presa' | 'pesa' | 'ajuda' | 'sem-sinal'

export const VEREDITOS: readonly Veredito[] = ['ia-nao-joga', 'presa', 'pesa', 'ajuda', 'sem-sinal']

/** O efeito de ter a carta na mão cedo, em pontos percentuais. */
export interface EfeitoCedo {
  /** Partidas com a carta na mão até o `TURNO_CEDO`, e vitórias nelas. */
  cedo: number
  vitoriasCedo: number
  /** As outras partidas que sabem o turno de cada carta, e vitórias nelas. */
  outras: number
  vitoriasOutras: number
  /** Vitória com a carta cedo menos vitória nas outras, e a faixa provável. */
  pp: number
  de: number
  ate: number
}

export interface EstatisticaDeCarta {
  nome: string
  manaValue: number
  /** Partidas em que a carta passou pela mão (mão inicial ou compra). */
  naMao: number
  /**
   * Dessas, em quantas ela foi conjurada. A carta tutorada e conjurada sem
   * ter sido comprada não conta: o uso nunca passa de 100%.
   */
  usada: number
  /** `usada / naMao`; `null` se nunca passou pela mão. */
  taxaDeUso: number | null
  /** A IA do Forge nunca joga esta carta (em alguma partida da versão, a ponte disse). */
  iaNaoJoga: boolean
  /** `null` quando falta partida de um dos lados. */
  efeito: EfeitoCedo | null
  veredito: Veredito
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
  /** Partidas que sabem em que turno cada carta chegou à mão: as do efeito. */
  partidasComTurno: number
  /** Partidas que sabem quais cartas a IA não joga. */
  partidasComIa: number
  /**
   * Meia largura típica (mediana) da faixa do efeito, em pontos: quanto uma
   * carta precisa mudar a vitória para sair do "sem sinal". `null` sem efeito.
   */
  meiaFaixaTipica: number | null
}

/** O veredito, na ordem de certeza: o primeiro que vale ganha. */
export function vereditoDaCarta(c: Pick<EstatisticaDeCarta, 'iaNaoJoga' | 'naMao' | 'usada' | 'efeito'>): Veredito {
  if (c.iaNaoJoga) return 'ia-nao-joga'
  if (c.naMao >= VEZES_NA_MAO_PARA_PRESA && c.usada / c.naMao <= USO_MAXIMO_DA_PRESA) return 'presa'
  const e = c.efeito
  const amostra = e !== null && e.cedo >= MINIMO_POR_LADO && e.outras >= MINIMO_POR_LADO
  if (amostra && e.ate < 0) return 'pesa'
  if (amostra && e.de > 0) return 'ajuda'
  return 'sem-sinal'
}

/** O efeito em pontos, com a faixa de `Z_DO_EFEITO`, ou `null` sem partida de um dos lados. */
export function efeitoCedo(vitoriasCedo: number, cedo: number, vitoriasOutras: number, outras: number): EfeitoCedo | null {
  const dif = newcombe(vitoriasCedo, cedo, vitoriasOutras, outras, Z_DO_EFEITO)
  if (dif === null) return null
  return { cedo, vitoriasCedo, outras, vitoriasOutras, pp: dif.d * 100, de: dif.de * 100, ate: dif.ate * 100 }
}

export type GruposDeCartas = Record<Veredito, EstatisticaDeCarta[]>

/**
 * As cartas por veredito, para o painel de recomendação. Dentro de cada
 * grupo, a mais forte primeiro: presa com menos uso, o efeito maior.
 */
export function gruposDeCartas(cartas: readonly EstatisticaDeCarta[]): GruposDeCartas {
  const grupos: GruposDeCartas = { 'ia-nao-joga': [], presa: [], pesa: [], ajuda: [], 'sem-sinal': [] }
  for (const c of cartas) grupos[c.veredito].push(c)
  const porNome = (a: EstatisticaDeCarta, b: EstatisticaDeCarta): number => a.nome.localeCompare(b.nome, 'pt')
  const pp = (c: EstatisticaDeCarta): number => c.efeito?.pp ?? 0
  grupos['ia-nao-joga'].sort(porNome)
  grupos.presa.sort((a, b) => (a.taxaDeUso ?? 0) - (b.taxaDeUso ?? 0) || b.naMao - a.naMao || porNome(a, b))
  grupos.pesa.sort((a, b) => pp(a) - pp(b) || porNome(a, b))
  grupos.ajuda.sort((a, b) => pp(b) - pp(a) || porNome(a, b))
  grupos['sem-sinal'].sort(porNome)
  return grupos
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
  const porCarta = new ContagemPorCarta(tabela.length)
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

    porCarta.somar(p, venceu)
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
    cartas.push(porCarta.daCarta(carta, indiceDaChave.get(chave)))
  }
  const meias = cartas
    .flatMap((c) => (c.efeito === null ? [] : [(c.efeito.ate - c.efeito.de) / 2]))
    .sort((a, b) => a - b)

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
    partidasComTurno: porCarta.comTurno,
    partidasComIa: porCarta.comIa,
    meiaFaixaTipica: meias.length > 0 ? quantil(meias, 0.5) : null,
  }
}

/**
 * As contas por carta, em vetores pela tabela de cartas da versão. Índice
 * fora da tabela (guardado torto) é ignorado.
 */
class ContagemPorCarta {
  readonly naMao: Uint32Array
  /** Na mão E conjurada na mesma partida. */
  readonly usada: Uint32Array
  readonly iaNaoJoga: Uint8Array
  /** Na mão até o `TURNO_CEDO`, e vitórias. */
  readonly cedo: Uint32Array
  readonly vitoriasCedo: Uint32Array
  /** Na mão num turno que a ponte não disse: fora dos dois lados do efeito. */
  readonly semTurno: Uint32Array
  readonly vitoriasSemTurno: Uint32Array
  comTurno = 0
  vitoriasComTurno = 0
  comIa = 0

  constructor(tamanho: number) {
    this.naMao = new Uint32Array(tamanho)
    this.usada = new Uint32Array(tamanho)
    this.iaNaoJoga = new Uint8Array(tamanho)
    this.cedo = new Uint32Array(tamanho)
    this.vitoriasCedo = new Uint32Array(tamanho)
    this.semTurno = new Uint32Array(tamanho)
    this.vitoriasSemTurno = new Uint32Array(tamanho)
  }

  somar(p: PartidaResumida, venceu: boolean): void {
    const tamanho = this.naMao.length
    const conjuradas = new Set(p.conjuradas)
    for (const i of p.naMao) {
      if (i >= tamanho) continue
      this.naMao[i] += 1
      if (conjuradas.has(i)) this.usada[i] += 1
    }
    if (p.iaNaoJoga !== undefined) {
      this.comIa += 1
      for (const i of p.iaNaoJoga) if (i < tamanho) this.iaNaoJoga[i] = 1
    }
    const turnos = p.vistaNoTurno
    if (turnos === undefined || turnos.length !== p.naMao.length) return
    this.comTurno += 1
    if (venceu) this.vitoriasComTurno += 1
    p.naMao.forEach((i, k) => {
      if (i >= tamanho) return
      const turno = turnos[k]
      if (turno < 0) {
        this.semTurno[i] += 1
        if (venceu) this.vitoriasSemTurno[i] += 1
      } else if (turno <= TURNO_CEDO) {
        this.cedo[i] += 1
        if (venceu) this.vitoriasCedo[i] += 1
      }
    })
  }

  /** A linha da carta; `i` ausente é carta que nenhuma partida viu. */
  daCarta(carta: CartaDoDeck, i: number | undefined): EstatisticaDeCarta {
    const naMao = i === undefined ? 0 : this.naMao[i]
    const usada = i === undefined ? 0 : this.usada[i]
    const cedo = i === undefined ? 0 : this.cedo[i]
    const vitoriasCedo = i === undefined ? 0 : this.vitoriasCedo[i]
    const fora = i === undefined ? 0 : this.semTurno[i]
    const vitoriasFora = i === undefined ? 0 : this.vitoriasSemTurno[i]
    const base = {
      nome: carta.nome,
      manaValue: carta.manaValue,
      naMao,
      usada,
      taxaDeUso: naMao > 0 ? usada / naMao : null,
      iaNaoJoga: i !== undefined && this.iaNaoJoga[i] === 1,
      efeito: efeitoCedo(
        vitoriasCedo,
        cedo,
        this.vitoriasComTurno - vitoriasCedo - vitoriasFora,
        this.comTurno - cedo - fora,
      ),
    }
    return { ...base, veredito: vereditoDaCarta(base) }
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
