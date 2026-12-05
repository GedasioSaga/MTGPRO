/**
 * O que o Laboratório guarda neste navegador: as versões de cada baralho, as
 * partidas resumidas de cada versão e a rodada em andamento (para retomar se
 * a tela for fechada e aberta de novo).
 *
 * Chave própria e versionada (`mtgpro.laboratorio.v1`): forma nova, chave
 * nova. Mesmo cuidado de `deckStorage.ts` — o `localStorage` é dividido com
 * os baralhos, que já são grandes —, então nada bruto entra aqui: cada
 * partida é um resumo de ~200 bytes (`resumirPartida`) e o todo tem teto
 * (`LIMITE_DE_CARACTERES`). Passou do teto, as partidas das versões mais
 * antigas viram só totais (vitórias e jogos), que a tabela de versões ainda
 * mostra.
 *
 * Funções puras sobre `DadosDoLab`, imutáveis: quem chama grava o resultado.
 * Ler e gravar nunca lançam.
 */
import type { Armazenamento, ResultadoDeGravacao } from '../editor/deckStorage.ts'
import type { OponenteDaMesa, PartidaResumida } from './estatisticas.ts'
import type { RodadaApi } from './labTipos.ts'
import type { GrupoDeOponentes, MesaSorteada } from './sorteio.ts'
import type { Mudanca } from './versaoDoBaralho.ts'
import { resumirPartida } from './estatisticas.ts'
import { GRUPOS_DE_OPONENTES, ehGrupoDeOponentes } from './sorteio.ts'
import { diferencaDeListas } from './versaoDoBaralho.ts'

export const CHAVE_DO_LAB = 'mtgpro.laboratorio.v1'
/** Teto do texto gravado (~1,2 MB): os baralhos dividem a mesma cota de ~5 MB. */
export const LIMITE_DE_CARACTERES = 1_200_000
/** Versões guardadas por baralho; a mais antiga sai primeiro. */
export const MAX_VERSOES_POR_BARALHO = 12
/** Partidas detalhadas por versão (10 rodadas); as mais antigas viram totais. */
export const MAX_PARTIDAS_POR_VERSAO = 200

export type EstadoDaRodadaGuardada = 'rodando' | 'pronta' | 'cancelada' | 'erro' | 'perdida'

export interface FalhaGuardada {
  indice: number
  /** Turno global em que parou, quando o servidor disse. */
  turno: number | null
  erro: string
}

export interface RodadaGuardada {
  id: string
  iniciadaEm: string
  terminadaEm: string | null
  estado: EstadoDaRodadaGuardada
  total: number
  falhas: FalhaGuardada[]
  erro: string | null
  /** Contra quem a rodada jogou. Ausente: rodada de antes dos grupos, contra os baralhos do jogador. */
  grupo?: GrupoDeOponentes
}

export interface TotaisPodados {
  jogos: number
  vitorias: number
  somaTurnoVitoria: number
}

export interface VersaoGuardada {
  numero: number
  hash: string
  /** Quando a primeira rodada desta versão começou. */
  criadaEm: string
  /** `atualizadoEm` do baralho quando a versão nasceu: "editada em". */
  editadaEm: string
  /** A lista canônica (`linhasDaVersao`); `null` depois da poda. */
  lista: string[] | null
  /** O que mudou desde a versão anterior; `null` na primeira. */
  mudou: Mudanca | null
  /** Tabela de cartas: os índices de `naMao` e `conjuradas`. */
  cartas: string[]
  partidas: PartidaResumida[]
  rodadas: RodadaGuardada[]
  /** Totais das partidas podadas, de todos os grupos juntos. */
  podadas: TotaisPodados | null
  /**
   * Os mesmos totais, por grupo de oponentes. Ausente com `podadas`: poda de
   * antes dos grupos, que só conhecia os baralhos do jogador.
   */
  podadasPorGrupo?: Partial<Record<GrupoDeOponentes, TotaisPodados>>
}

export interface RodadaAtiva {
  id: string
  deckId: string
  hash: string
  iniciadaEm: string
  mesas: MesaSorteada[]
  /** Nome de cada baralho sorteado, no momento do sorteio. */
  nomes: Record<string, string>
  /** Ausente: rodada de antes dos grupos, contra os baralhos do jogador. */
  grupo?: GrupoDeOponentes
}

export interface DadosDoLab {
  baralhoEmTeste: string | null
  ativa: RodadaAtiva | null
  baralhos: Record<string, VersaoGuardada[]>
  /** O grupo de oponentes escolhido por último; ausente é "seus". */
  grupoDeOponentes?: GrupoDeOponentes
}

export const LAB_VAZIO: DadosDoLab = { baralhoEmTeste: null, ativa: null, baralhos: {} }

/** `localStorage`, ou `null` onde ele não existe ou o acesso lança. */
export function armazenamentoDoNavegador(): Armazenamento | null {
  try {
    return typeof window === 'undefined' ? null : window.localStorage
  } catch {
    return null
  }
}

// ---------------------------------------------------------------------------
// Leitura defensiva
// ---------------------------------------------------------------------------

function ehObjeto(v: unknown): v is Record<string, unknown> {
  return typeof v === 'object' && v !== null && !Array.isArray(v)
}

function ehListaDeNumeros(v: unknown): v is number[] {
  return Array.isArray(v) && v.every((x) => typeof x === 'number' && Number.isFinite(x))
}

function partidaValida(v: unknown): v is PartidaResumida {
  if (!ehObjeto(v)) return false
  return (
    typeof v.rodada === 'string' &&
    typeof v.indice === 'number' &&
    (v.resultado === 'vitoria' || v.resultado === 'derrota' || v.resultado === 'empate') &&
    typeof v.turnoFinal === 'number' &&
    typeof v.turnoDeSaida === 'number' &&
    typeof v.mulligans === 'number' &&
    typeof v.terrenosNaMao === 'number' &&
    Array.isArray(v.oponentes) &&
    ehListaDeNumeros(v.terrenosPorTurno) &&
    ehListaDeNumeros(v.naMao) &&
    ehListaDeNumeros(v.conjuradas)
  )
}

/**
 * A partida guardada, se a forma confere. Os campos que só a ponte nova
 * manda (`iaNaoJoga`, `vistaNoTurno`) são opcionais: ausentes, a partida é
 * de antes deles (não se sabe); tortos, caem fora sem levar a partida junto.
 */
function partidaLida(v: unknown): PartidaResumida | null {
  if (!partidaValida(v)) return null
  const partida: PartidaResumida = { ...v }
  delete partida.iaNaoJoga
  delete partida.vistaNoTurno
  if (ehListaDeNumeros(v.iaNaoJoga)) partida.iaNaoJoga = v.iaNaoJoga
  // Turno por carta só vale casado com `naMao`, posição a posição.
  if (ehListaDeNumeros(v.vistaNoTurno) && v.vistaNoTurno.length === v.naMao.length) partida.vistaNoTurno = v.vistaNoTurno
  return partida
}

function versaoValida(v: unknown): VersaoGuardada | null {
  if (!ehObjeto(v)) return null
  if (typeof v.numero !== 'number' || typeof v.hash !== 'string') return null
  const cartas = Array.isArray(v.cartas) ? v.cartas.filter((c): c is string => typeof c === 'string') : []
  return {
    numero: v.numero,
    hash: v.hash,
    criadaEm: typeof v.criadaEm === 'string' ? v.criadaEm : '',
    editadaEm: typeof v.editadaEm === 'string' ? v.editadaEm : '',
    lista: Array.isArray(v.lista) ? v.lista.filter((l): l is string => typeof l === 'string') : null,
    mudou: ehObjeto(v.mudou) ? (v.mudou as unknown as Mudanca) : null,
    cartas,
    partidas: Array.isArray(v.partidas) ? v.partidas.map(partidaLida).filter((p): p is PartidaResumida => p !== null) : [],
    rodadas: Array.isArray(v.rodadas) ? v.rodadas.filter((r): r is RodadaGuardada => ehObjeto(r) && typeof r.id === 'string') : [],
    podadas: ehObjeto(v.podadas) ? (v.podadas as unknown as TotaisPodados) : null,
    ...podadasPorGrupoValidas(v.podadasPorGrupo),
  }
}

function podadasPorGrupoValidas(v: unknown): Pick<VersaoGuardada, 'podadasPorGrupo'> {
  if (!ehObjeto(v)) return {}
  const saida: Partial<Record<GrupoDeOponentes, TotaisPodados>> = {}
  for (const [grupo, t] of Object.entries(v)) {
    if (ehGrupoDeOponentes(grupo) && ehObjeto(t) && typeof t.jogos === 'number' && typeof t.vitorias === 'number' && typeof t.somaTurnoVitoria === 'number') {
      saida[grupo] = { jogos: t.jogos, vitorias: t.vitorias, somaTurnoVitoria: t.somaTurnoVitoria }
    }
  }
  return { podadasPorGrupo: saida }
}

/** Lê o que está guardado. Conteúdo ilegível volta como Laboratório vazio. */
export function lerLab(armazenamento: Armazenamento | null = armazenamentoDoNavegador()): DadosDoLab {
  if (armazenamento === null) return LAB_VAZIO
  let cru: unknown
  try {
    const texto = armazenamento.getItem(CHAVE_DO_LAB)
    if (texto === null) return LAB_VAZIO
    cru = JSON.parse(texto)
  } catch {
    return LAB_VAZIO
  }
  if (!ehObjeto(cru)) return LAB_VAZIO
  const baralhos: Record<string, VersaoGuardada[]> = {}
  if (ehObjeto(cru.baralhos)) {
    for (const [id, versoes] of Object.entries(cru.baralhos)) {
      if (!Array.isArray(versoes)) continue
      const validas = versoes.map(versaoValida).filter((v): v is VersaoGuardada => v !== null)
      if (validas.length > 0) baralhos[id] = validas
    }
  }
  const ativa = ehObjeto(cru.ativa) && typeof cru.ativa.id === 'string' && typeof cru.ativa.deckId === 'string' && Array.isArray(cru.ativa.mesas)
    ? (cru.ativa as unknown as RodadaAtiva)
    : null
  return {
    baralhoEmTeste: typeof cru.baralhoEmTeste === 'string' ? cru.baralhoEmTeste : null,
    ativa,
    baralhos,
    ...(ehGrupoDeOponentes(cru.grupoDeOponentes) ? { grupoDeOponentes: cru.grupoDeOponentes } : {}),
  }
}

/** Grava, podando antes o que passar do teto. Nunca lança. */
export function gravarLab(
  dados: DadosDoLab,
  armazenamento: Armazenamento | null = armazenamentoDoNavegador(),
  limite: number = LIMITE_DE_CARACTERES,
): ResultadoDeGravacao {
  if (armazenamento === null) return { ok: false, erro: 'Este navegador não deixa guardar dados.' }
  try {
    armazenamento.setItem(CHAVE_DO_LAB, JSON.stringify(podar(dados, limite)))
    return { ok: true, erro: null }
  } catch {
    return { ok: false, erro: 'Não coube no armazenamento do navegador. As partidas desta rodada não foram guardadas.' }
  }
}

// ---------------------------------------------------------------------------
// Poda
// ---------------------------------------------------------------------------

function totaisDe(partidas: readonly PartidaResumida[], antes: TotaisPodados | null): TotaisPodados {
  const t: TotaisPodados = antes === null ? { jogos: 0, vitorias: 0, somaTurnoVitoria: 0 } : { ...antes }
  for (const p of partidas) {
    t.jogos += 1
    if (p.resultado === 'vitoria') {
      t.vitorias += 1
      t.somaTurnoVitoria += p.turnoFinal
    }
  }
  return t
}

/** Os totais por grupo depois de `saem` virarem totais. */
function podadasPorGrupoCom(v: VersaoGuardada, saem: readonly PartidaResumida[]): Partial<Record<GrupoDeOponentes, TotaisPodados>> {
  // Poda de antes dos grupos: tudo era contra os baralhos do jogador.
  const saida: Partial<Record<GrupoDeOponentes, TotaisPodados>> = v.podadasPorGrupo !== undefined
    ? { ...v.podadasPorGrupo }
    : v.podadas === null ? {} : { seus: v.podadas }
  const grupoDe = grupoDaPartidaEm(v)
  for (const grupo of GRUPOS_DE_OPONENTES) {
    const doGrupo = saem.filter((p) => grupoDe(p) === grupo)
    if (doGrupo.length > 0) saida[grupo] = totaisDe(doGrupo, saida[grupo] ?? null)
  }
  return saida
}

/** Partidas detalhadas viram totais: a versão continua na tabela, sem gráficos. */
function resumirVersao(v: VersaoGuardada): VersaoGuardada {
  return {
    ...v,
    lista: null,
    cartas: [],
    partidas: [],
    podadas: totaisDe(v.partidas, v.podadas),
    podadasPorGrupo: podadasPorGrupoCom(v, v.partidas),
  }
}

/**
 * Cabe no teto: primeiro corta versões demais e partidas demais por versão;
 * depois, se ainda passa, troca as partidas das versões mais antigas (de
 * todos os baralhos) por totais, uma de cada vez. A versão mais nova de cada
 * baralho é a última a perder detalhe.
 */
export function podar(dados: DadosDoLab, limite: number = LIMITE_DE_CARACTERES): DadosDoLab {
  const baralhos: Record<string, VersaoGuardada[]> = {}
  for (const [id, versoes] of Object.entries(dados.baralhos)) {
    baralhos[id] = versoes.slice(-MAX_VERSOES_POR_BARALHO).map((v) => {
      if (v.partidas.length <= MAX_PARTIDAS_POR_VERSAO) return v
      const corte = v.partidas.length - MAX_PARTIDAS_POR_VERSAO
      const saem = v.partidas.slice(0, corte)
      return {
        ...v,
        partidas: v.partidas.slice(corte),
        podadas: totaisDe(saem, v.podadas),
        podadasPorGrupo: podadasPorGrupoCom(v, saem),
      }
    })
  }
  let atual: DadosDoLab = { ...dados, baralhos }
  if (JSON.stringify(atual).length <= limite) return atual

  // Candidatas: toda versão com detalhe, da mais antiga para a mais nova; a
  // última de cada baralho vai para o fim da fila.
  const fila = Object.entries(atual.baralhos)
    .flatMap(([id, versoes]) => versoes.map((v, i) => ({ id, i, criadaEm: v.criadaEm, ultima: i === versoes.length - 1 })))
    .sort((a, b) => Number(a.ultima) - Number(b.ultima) || a.criadaEm.localeCompare(b.criadaEm))
  for (const alvo of fila) {
    const versoes = atual.baralhos[alvo.id].slice()
    if (versoes[alvo.i].partidas.length === 0 && versoes[alvo.i].lista === null) continue
    versoes[alvo.i] = resumirVersao(versoes[alvo.i])
    atual = { ...atual, baralhos: { ...atual.baralhos, [alvo.id]: versoes } }
    if (JSON.stringify(atual).length <= limite) return atual
  }
  return atual
}

// ---------------------------------------------------------------------------
// Versões
// ---------------------------------------------------------------------------

export function versoesDe(dados: DadosDoLab, deckId: string): VersaoGuardada[] {
  return dados.baralhos[deckId] ?? []
}

export function versaoComHash(dados: DadosDoLab, deckId: string, hash: string): VersaoGuardada | null {
  return versoesDe(dados, deckId).find((v) => v.hash === hash) ?? null
}

export interface VersaoProposta {
  numero: number
  /** `true` quando ainda não houve rodada com esta lista. */
  nova: boolean
  mudou: Mudanca | null
  guardada: VersaoGuardada | null
}

/** Que versão a lista atual é: uma já guardada, ou a próxima. */
export function versaoDaLista(dados: DadosDoLab, deckId: string, hash: string, linhas: readonly string[]): VersaoProposta {
  const versoes = versoesDe(dados, deckId)
  const guardada = versoes.find((v) => v.hash === hash) ?? null
  if (guardada !== null) return { numero: guardada.numero, nova: false, mudou: guardada.mudou, guardada }
  const ultima = versoes[versoes.length - 1]
  return {
    numero: (ultima?.numero ?? 0) + 1,
    nova: true,
    mudou: ultima?.lista ? diferencaDeListas(ultima.lista, linhas) : null,
    guardada: null,
  }
}

export interface InicioDeRodada {
  ativa: RodadaAtiva
  linhas: readonly string[]
  editadaEm: string
  total: number
}

/** A rodada começou: cria a versão se for a primeira desta lista e marca a rodada ativa. */
export function registrarInicio(dados: DadosDoLab, inicio: InicioDeRodada): DadosDoLab {
  const { ativa } = inicio
  const versoes = versoesDe(dados, ativa.deckId).slice()
  let i = versoes.findIndex((v) => v.hash === ativa.hash)
  if (i < 0) {
    const proposta = versaoDaLista(dados, ativa.deckId, ativa.hash, inicio.linhas)
    versoes.push({
      numero: proposta.numero,
      hash: ativa.hash,
      criadaEm: ativa.iniciadaEm,
      editadaEm: inicio.editadaEm,
      lista: [...inicio.linhas],
      mudou: proposta.mudou,
      cartas: [],
      partidas: [],
      rodadas: [],
      podadas: null,
    })
    i = versoes.length - 1
  }
  const rodada: RodadaGuardada = {
    id: ativa.id,
    iniciadaEm: ativa.iniciadaEm,
    terminadaEm: null,
    estado: 'rodando',
    total: inicio.total,
    falhas: [],
    erro: null,
    ...(ativa.grupo !== undefined ? { grupo: ativa.grupo } : {}),
  }
  versoes[i] = { ...versoes[i], rodadas: [...versoes[i].rodadas.filter((r) => r.id !== ativa.id), rodada] }
  return { ...dados, ativa, baralhoEmTeste: ativa.deckId, baralhos: { ...dados.baralhos, [ativa.deckId]: versoes } }
}

/** Os oponentes da partida `indice` (ou da que ela refaz), com id quando a mesa é conhecida. */
export function oponentesDaPartida(
  ativa: RodadaAtiva,
  indice: number,
  substitutaDe: number | null,
  nomesDoServidor: readonly string[],
): OponenteDaMesa[] {
  const mesa = ativa.mesas[substitutaDe ?? indice]
  if (mesa !== undefined && mesa.oponentes.length === nomesDoServidor.length) {
    return mesa.oponentes.map((id, i) => ({ id, nome: ativa.nomes[id] ?? nomesDoServidor[i] }))
  }
  return nomesDoServidor.map((nome) => ({ id: null, nome }))
}

export interface Incorporacao {
  dados: DadosDoLab
  /** Partidas que terminaram desde a última resposta (para o anúncio). */
  novas: PartidaResumida[]
  /** Partidas que falharam desde a última resposta. */
  falhasNovas: FalhaGuardada[]
  /** A rodada acabou nesta resposta (pronta, cancelada ou erro). */
  encerrou: boolean
}

const ESTADOS_FINAIS: ReadonlySet<string> = new Set(['pronta', 'cancelada', 'erro'])

/**
 * Junta uma resposta do servidor ao que está guardado: partidas prontas que
 * ainda não estavam (sem repetir), falhas novas e, se a rodada acabou, o
 * fechamento dela. Resposta de outra rodada que não a ativa não muda nada.
 */
export function incorporarResposta(dados: DadosDoLab, resposta: RodadaApi, agora: string): Incorporacao {
  const ativa = dados.ativa
  const nada: Incorporacao = { dados, novas: [], falhasNovas: [], encerrou: false }
  if (ativa === null || ativa.id !== resposta.id) return nada
  const versoes = versoesDe(dados, ativa.deckId).slice()
  const i = versoes.findIndex((v) => v.hash === ativa.hash)
  if (i < 0) return nada

  let versao = versoes[i]
  const ja = new Set(versao.partidas.filter((p) => p.rodada === ativa.id).map((p) => p.indice))
  let tabela = versao.cartas
  const novas: PartidaResumida[] = []
  for (const partida of resposta.partidas) {
    if (partida.estado !== 'pronta' || partida.resumo === null || ja.has(partida.indice)) continue
    const resumida = resumirPartida({
      rodada: ativa.id,
      partida,
      resumo: partida.resumo,
      oponentes: oponentesDaPartida(ativa, partida.indice, partida.substitutaDe, partida.oponentes),
      tabela,
      terminadaEm: agora,
    })
    if (resumida === null) continue
    tabela = resumida.tabela
    novas.push(resumida.partida)
    ja.add(partida.indice)
  }

  const rodadaAntes = versao.rodadas.find((r) => r.id === ativa.id)
  const falhasAntes = new Set((rodadaAntes?.falhas ?? []).map((f) => f.indice))
  const falhasNovas: FalhaGuardada[] = resposta.partidas
    .filter((p) => p.estado === 'falhou' && !falhasAntes.has(p.indice))
    .map((p) => ({ indice: p.indice, turno: p.turno, erro: p.erro ?? 'o servidor não disse o motivo' }))

  const encerrou = ESTADOS_FINAIS.has(resposta.estado)
  const rodadas = versao.rodadas.map((r) =>
    r.id !== ativa.id
      ? r
      : {
          ...r,
          falhas: [...r.falhas, ...falhasNovas],
          ...(encerrou
            ? { estado: resposta.estado as EstadoDaRodadaGuardada, terminadaEm: agora, erro: resposta.erro ?? null }
            : {}),
        },
  )

  if (novas.length === 0 && falhasNovas.length === 0 && !encerrou) return nada
  versao = { ...versao, cartas: tabela, partidas: [...versao.partidas, ...novas], rodadas }
  versoes[i] = versao
  return {
    dados: { ...dados, ativa: encerrou ? null : ativa, baralhos: { ...dados.baralhos, [ativa.deckId]: versoes } },
    novas,
    falhasNovas,
    encerrou,
  }
}

/**
 * A rodada ativa acabou sem resposta final do servidor (ele esqueceu a rodada
 * ou ela nem chegou a começar). As partidas já guardadas ficam.
 */
export function encerrarAtiva(
  dados: DadosDoLab,
  estado: EstadoDaRodadaGuardada,
  erro: string | null,
  agora: string,
): DadosDoLab {
  const ativa = dados.ativa
  if (ativa === null) return dados
  const versoes = versoesDe(dados, ativa.deckId).map((v) =>
    v.hash !== ativa.hash
      ? v
      : { ...v, rodadas: v.rodadas.map((r) => (r.id === ativa.id ? { ...r, estado, erro, terminadaEm: agora } : r)) },
  )
  return { ...dados, ativa: null, baralhos: { ...dados.baralhos, [ativa.deckId]: versoes } }
}

/** A rodada que nunca começou (o POST falhou depois do registro) sai do histórico. */
export function descartarRodada(dados: DadosDoLab, deckId: string, rodadaId: string): DadosDoLab {
  const versoes = versoesDe(dados, deckId)
    .map((v) => ({ ...v, rodadas: v.rodadas.filter((r) => r.id !== rodadaId) }))
    .filter((v) => v.rodadas.length > 0 || v.partidas.length > 0 || v.podadas !== null)
  const baralhos = { ...dados.baralhos }
  if (versoes.length > 0) baralhos[deckId] = versoes
  else delete baralhos[deckId]
  return { ...dados, ativa: dados.ativa?.id === rodadaId ? null : dados.ativa, baralhos }
}

/**
 * Totais da versão para a tabela de versões: partidas detalhadas mais as
 * podadas. Com `grupo`, só a série daquele grupo de oponentes — rodadas de
 * grupos diferentes não somam.
 */
export function totaisDaVersao(v: VersaoGuardada, grupo?: GrupoDeOponentes): TotaisPodados {
  if (grupo === undefined) return totaisDe(v.partidas, v.podadas)
  const podadas = v.podadasPorGrupo !== undefined
    ? v.podadasPorGrupo[grupo] ?? null
    : grupo === 'seus' ? v.podadas : null
  return totaisDe(partidasDoGrupo(v, grupo), podadas)
}

// ---------------------------------------------------------------------------
// Grupos de oponentes
// ---------------------------------------------------------------------------

/** O grupo da rodada; ausente ou estragado é "seus", o único que existia antes. */
export function grupoDaRodada(r: Pick<RodadaGuardada, 'grupo'>): GrupoDeOponentes {
  return ehGrupoDeOponentes(r.grupo) ? r.grupo : 'seus'
}

/** O grupo de cada partida da versão, pela rodada em que ela jogou. */
function grupoDaPartidaEm(v: VersaoGuardada): (p: PartidaResumida) => GrupoDeOponentes {
  const porRodada = new Map(v.rodadas.map((r) => [r.id, grupoDaRodada(r)]))
  return (p) => porRodada.get(p.rodada) ?? 'seus'
}

/** As partidas da versão jogadas contra o grupo. Sem partida de outro grupo, devolve a mesma lista. */
export function partidasDoGrupo(v: VersaoGuardada, grupo: GrupoDeOponentes): PartidaResumida[] {
  const grupoDe = grupoDaPartidaEm(v)
  const doGrupo = v.partidas.filter((p) => grupoDe(p) === grupo)
  return doGrupo.length === v.partidas.length ? v.partidas : doGrupo
}

export function rodadasDoGrupo(v: VersaoGuardada, grupo: GrupoDeOponentes): RodadaGuardada[] {
  return v.rodadas.filter((r) => grupoDaRodada(r) === grupo)
}

/** Quantas partidas recentes entram na média de duração. */
export const PARTIDAS_NA_MEDIA_DE_DURACAO = 60

/**
 * A duração média das partidas guardadas, de todos os baralhos: o que importa
 * é a velocidade desta máquina com o Forge, não o deck. Só as mais recentes
 * contam, para um computador novo (ou um Forge mais rápido) aparecer logo.
 * `null` sem partida medida.
 */
export function mediaDeDuracaoMs(dados: DadosDoLab, ultimas: number = PARTIDAS_NA_MEDIA_DE_DURACAO): number | null {
  const medidas = Object.values(dados.baralhos)
    .flatMap((versoes) => versoes.flatMap((v) => v.partidas))
    // `terminadaEm` não é conferido na leitura (`partidaValida`): o guardado
    // por uma versão antiga pode não ter, e aí só vai para o fim da fila.
    .map((p) => ({ ms: p.duracaoMs, quando: typeof p.terminadaEm === 'string' ? p.terminadaEm : '' }))
    .filter((m): m is { ms: number; quando: string } => typeof m.ms === 'number' && m.ms > 0)
    .sort((a, b) => b.quando.localeCompare(a.quando))
    .slice(0, ultimas)
  if (medidas.length === 0) return null
  return medidas.reduce((t, m) => t + m.ms, 0) / medidas.length
}
