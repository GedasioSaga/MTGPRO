/**
 * Como a rodada aparece na tela: as vagas da fileira de partidas, os textos de
 * tempo e de número. Puro, sem React.
 */
import type { OponenteDaMesa, PartidaResumida, Resultado } from './estatisticas.ts'
import type { RodadaAtiva, RodadaGuardada } from './historicoLab.ts'
import type { MotivoDaDerrota, RodadaApi } from './labTipos.ts'
import { voltaDoTurnoGlobal } from './estatisticas.ts'
import { oponentesDaPartida } from './historicoLab.ts'
import { PARTIDAS_POR_RODADA, PARTIDAS_SIMULTANEAS } from './sorteio.ts'

/**
 * v venceu, d perdeu, e empatou, j jogando agora, q na fila, f falhou,
 * x não jogada (rodada cancelada ou perdida antes de chegar nela).
 */
export type EstadoDaVaga = 'v' | 'd' | 'e' | 'j' | 'q' | 'f' | 'x'

export interface Vaga {
  indice: number
  numero: number
  estado: EstadoDaVaga
  substitutaDe: number | null
  /** A volta da mesa: em que acabou, em que está, ou em que falhou. */
  turno: number | null
  duracaoMs: number | null
  oponentes: OponenteDaMesa[]
  erro: string | null
  partida: PartidaResumida | null
}

const LETRA: Record<Resultado, EstadoDaVaga> = { vitoria: 'v', derrota: 'd', empate: 'e' }

function vagaDaPartida(p: PartidaResumida): Vaga {
  return {
    indice: p.indice,
    numero: p.indice + 1,
    estado: LETRA[p.resultado],
    substitutaDe: p.substitutaDe,
    turno: p.resultado === 'derrota' ? p.turnoDeSaida : p.turnoFinal,
    duracaoMs: p.duracaoMs,
    oponentes: p.oponentes,
    erro: null,
    partida: p,
  }
}

export interface FontesDaRodada {
  rodada: RodadaGuardada
  /** Partidas guardadas da versão (de todas as rodadas; filtradas aqui). */
  partidas: readonly PartidaResumida[]
  /** A última resposta do servidor, quando esta é a rodada em andamento. */
  resposta: RodadaApi | null
  ativa: RodadaAtiva | null
}

/** As vagas da fileira: uma por partida da rodada, as substitutas no fim. */
export function vagasDaRodada({ rodada, partidas, resposta, ativa }: FontesDaRodada): Vaga[] {
  const feitas = new Map<number, PartidaResumida>()
  for (const p of partidas) if (p.rodada === rodada.id) feitas.set(p.indice, p)
  const falhas = new Map(rodada.falhas.map((f) => [f.indice, f]))
  const mesaConhecida = ativa !== null && ativa.id === rodada.id ? ativa : null

  if (resposta !== null && resposta.id === rodada.id) {
    return resposta.partidas
      .slice()
      .sort((a, b) => a.indice - b.indice)
      .map((p): Vaga => {
        const feita = feitas.get(p.indice)
        if (p.estado === 'pronta' && feita !== undefined) return vagaDaPartida(feita)
        const oponentes = mesaConhecida === null
          ? p.oponentes.map((nome) => ({ id: null, nome }))
          : oponentesDaPartida(mesaConhecida, p.indice, p.substitutaDe, p.oponentes)
        const estado: EstadoDaVaga = p.estado === 'rodando' ? 'j' : p.estado === 'falhou' ? 'f' : 'q'
        return {
          indice: p.indice,
          numero: p.indice + 1,
          estado,
          substitutaDe: p.substitutaDe,
          turno: p.turno === null ? null : voltaDoTurnoGlobal(p.turno),
          duracaoMs: p.duracaoMs,
          oponentes,
          erro: p.estado === 'falhou' ? p.erro ?? falhas.get(p.indice)?.erro ?? null : null,
          partida: null,
        }
      })
  }

  let ultimo = rodada.total - 1
  for (const i of feitas.keys()) ultimo = Math.max(ultimo, i)
  for (const i of falhas.keys()) ultimo = Math.max(ultimo, i)
  const vagas: Vaga[] = []
  for (let i = 0; i <= ultimo; i++) {
    const feita = feitas.get(i)
    if (feita !== undefined) {
      vagas.push(vagaDaPartida(feita))
      continue
    }
    const falha = falhas.get(i)
    const mesa = mesaConhecida?.mesas[i]
    vagas.push({
      indice: i,
      numero: i + 1,
      estado: falha !== undefined ? 'f' : rodada.estado === 'rodando' ? 'q' : 'x',
      substitutaDe: null,
      turno: falha === undefined || falha.turno === null ? null : voltaDoTurnoGlobal(falha.turno),
      duracaoMs: null,
      oponentes: mesa === undefined || mesaConhecida === null
        ? []
        : mesa.oponentes.map((id) => ({ id, nome: mesaConhecida.nomes[id] ?? id })),
      erro: falha?.erro ?? null,
      partida: null,
    })
  }
  return vagas
}

/**
 * Uma partida de Commander de quatro do Forge antes de haver medição nesta
 * máquina. Numa rodada real (02/12/2026) as partidas levaram de 5 a 9 min,
 * média ~6; a conta antiga, de 4,5 min, prometia meia hora e dava 40 min.
 */
export const DURACAO_TIPICA_MS = 6 * 60_000
/** A rodada inteira sem medição: 7 levas de 3 partidas de ~6 min, arredondado. */
export const MINUTOS_DA_RODADA_SEM_MEDICAO = 40
const MINUTO_MS = 60_000

export interface AndamentoDaRodada {
  agoraMs: number
  /** Quando a rodada começou (ISO). */
  iniciadaEm: string
  /** A média guardada no histórico (`mediaDeDuracaoMs`); `null` sem medição. */
  mediaGuardadaMs: number | null
  simultaneas?: number
}

/** A duração que vale agora: as partidas desta rodada, senão o histórico, senão a típica. */
export function mediaDaRodadaMs(vagas: readonly Vaga[], mediaGuardadaMs: number | null): number {
  const medidas = vagas
    .map((v) => (v.partida === null ? null : v.duracaoMs))
    .filter((ms): ms is number => ms !== null && ms > 0)
  if (medidas.length > 0) return medidas.reduce((t, ms) => t + ms, 0) / medidas.length
  return mediaGuardadaMs !== null && mediaGuardadaMs > 0 ? mediaGuardadaMs : DURACAO_TIPICA_MS
}

/** As cadeiras da mesa recebem as partidas da fila, cada uma na que vagar primeiro. */
function encaixarNaFila(cadeiras: number[], naFila: number, mediaMs: number): number {
  for (let i = 0; i < naFila; i++) {
    let menor = 0
    for (let c = 1; c < cadeiras.length; c++) if (cadeiras[c] < cadeiras[menor]) menor = c
    cadeiras[menor] += mediaMs
  }
  return cadeiras.length === 0 ? 0 : Math.max(...cadeiras)
}

/**
 * Milissegundos que faltam, pelo andamento real: cada partida em jogo leva a
 * média menos o que já jogou, e as da fila entram nas cadeiras que vagarem,
 * `simultaneas` por vez. Muda a cada consulta, não só quando uma partida
 * termina (era o defeito do "Faltam uns 32 min" parado).
 *
 * O servidor não diz quando cada partida em jogo começou (a duração só chega
 * no fim), então isso se deduz: a rodada abre `simultaneas` cadeiras no
 * início, cada partida que termina abre outra, e as em jogo são as que
 * pegaram as cadeiras mais recentes.
 */
export function msQueFaltam(vagas: readonly Vaga[], andamento: AndamentoDaRodada): number {
  const simultaneas = Math.max(1, andamento.simultaneas ?? PARTIDAS_SIMULTANEAS)
  const media = mediaDaRodadaMs(vagas, andamento.mediaGuardadaMs)
  const inicio = new Date(andamento.iniciadaEm).getTime()
  const comeco = Number.isNaN(inicio) ? andamento.agoraMs : inicio
  const fins = vagas
    .map((v) => (v.partida === null ? Number.NaN : new Date(v.partida.terminadaEm).getTime()))
    .filter((ms) => !Number.isNaN(ms))
  const aberturas = [...Array.from({ length: simultaneas }, () => comeco), ...fins].sort((a, b) => a - b)

  const jogando = vagas.filter((v) => v.estado === 'j').length
  const cadeiras = Array.from({ length: jogando }, (_, k) => {
    const abertura = aberturas[Math.min(aberturas.length - 1, fins.length + k)]
    return Math.max(0, media - Math.max(0, andamento.agoraMs - abertura))
  })
  while (cadeiras.length < simultaneas) cadeiras.push(0)

  const naFila = partidasNaFila(vagas)
  if (jogando + naFila === 0) return 0
  return encaixarNaFila(cadeiras, naFila, media)
}

/** Na fila, mais as que falharam e ainda não ganharam substituta (o servidor vai refazê-las). */
function partidasNaFila(vagas: readonly Vaga[]): number {
  const falhasSemSubstituta = vagas.filter((v) => v.estado === 'f' && !vagas.some((o) => o.substitutaDe === v.indice)).length
  return vagas.filter((v) => v.estado === 'q').length + falhasSemSubstituta
}

/** "Faltam uns N min": 0 só quando não falta partida nenhuma. */
export function minutosQueFaltam(vagas: readonly Vaga[], andamento: AndamentoDaRodada): number {
  const faltam = vagas.filter((v) => v.estado === 'j').length + partidasNaFila(vagas)
  if (faltam === 0) return 0
  return Math.max(1, Math.round(msQueFaltam(vagas, andamento) / MINUTO_MS))
}

/** Minutos de uma rodada inteira com esta média; acima de 15, de 5 em 5 ("uns 40 min"). */
export function minutosDaRodada(
  mediaGuardadaMs: number | null,
  partidas: number = PARTIDAS_POR_RODADA,
  simultaneas: number = PARTIDAS_SIMULTANEAS,
): number {
  if (mediaGuardadaMs === null || mediaGuardadaMs <= 0) return MINUTOS_DA_RODADA_SEM_MEDICAO
  const cadeiras = Array.from({ length: Math.max(1, simultaneas) }, () => 0)
  const minutos = encaixarNaFila(cadeiras, partidas, mediaGuardadaMs) / MINUTO_MS
  return minutos < 15 ? Math.max(1, Math.round(minutos)) : Math.round(minutos / 5) * 5
}

/** O "Leva …" do botão de rodar: a estimativa e de onde ela vem. */
export function textoDoTempoDaRodada(mediaGuardadaMs: number | null): string {
  const total = minutosDaRodada(mediaGuardadaMs)
  if (mediaGuardadaMs === null || mediaGuardadaMs <= 0) {
    return `uns ${total} min: ${PARTIDAS_SIMULTANEAS} partidas por vez, de 5 a 9 min cada`
  }
  const cada = Math.max(1, Math.round(mediaGuardadaMs / MINUTO_MS))
  return `uns ${total} min: ${PARTIDAS_SIMULTANEAS} partidas por vez, uns ${cada} min cada nesta máquina`
}

// ---------------------------------------------------------------------------
// Textos
// ---------------------------------------------------------------------------

export const pct = (x: number): string => `${Math.round(x * 100)}%`

const FORMATO_DECIMAL = new Intl.NumberFormat('pt-BR', { minimumFractionDigits: 1, maximumFractionDigits: 1 })
export const dec1 = (x: number): string => FORMATO_DECIMAL.format(x)

/** "45 s", "4 min", "10 min 05 s". */
export function duracaoTexto(ms: number): string {
  const s = Math.max(0, Math.round(ms / 1000))
  if (s < 60) return `${s} s`
  const m = Math.floor(s / 60)
  const r = s % 60
  return r > 0 ? `${m} min ${String(r).padStart(2, '0')} s` : `${m} min`
}

const DIA_MS = 86_400_000

function meiaNoite(d: Date): number {
  return new Date(d.getFullYear(), d.getMonth(), d.getDate()).getTime()
}

/** "Hoje, 21:14", "Ontem, 09:02", "28/11, 18:40". */
export function quandoTexto(iso: string, agora: Date = new Date()): string {
  const d = new Date(iso)
  if (Number.isNaN(d.getTime())) return ''
  const hora = `${String(d.getHours()).padStart(2, '0')}:${String(d.getMinutes()).padStart(2, '0')}`
  const dias = Math.round((meiaNoite(agora) - meiaNoite(d)) / DIA_MS)
  if (dias === 0) return `Hoje, ${hora}`
  if (dias === 1) return `Ontem, ${hora}`
  return `${dataCurta(iso)}, ${hora}`
}

/** "28/11". */
export function dataCurta(iso: string): string {
  const d = new Date(iso)
  if (Number.isNaN(d.getTime())) return ''
  return `${String(d.getDate()).padStart(2, '0')}/${String(d.getMonth() + 1).padStart(2, '0')}`
}

/** Como saiu da mesa, para a lista de motivos. */
export const ROTULO_DO_MOTIVO: Record<MotivoDaDerrota, string> = {
  life: 'Vida a zero',
  commanderDamage: 'Dano de comandante',
  poison: 'Veneno',
  emptyLibrary: 'Grimório vazio',
  conceded: 'Concedeu',
  other: 'Outro motivo',
}

/** Como saiu da mesa, no meio da frase. */
export function motivoNaFrase(motivo: MotivoDaDerrota, quemVenceu: string | null): string {
  if (motivo === 'commanderDamage' && quemVenceu !== null) return `dano de comandante de ${quemVenceu}`
  return ROTULO_DO_MOTIVO[motivo].toLowerCase()
}

export function plural(n: number, um: string, varios: string): string {
  return n === 1 ? um : varios
}

/** O rótulo do botão da vaga para leitor de tela. */
export function rotuloDaVaga(v: Vaga): string {
  const refaz = v.substitutaDe !== null ? `, refaz a ${v.substitutaDe + 1}` : ''
  const turno = v.turno === null ? '' : ` no turno ${v.turno}`
  switch (v.estado) {
    case 'v':
      return `Partida ${v.numero}${refaz}: venceu${turno}`
    case 'd':
      return `Partida ${v.numero}${refaz}: perdeu${turno}`
    case 'e':
      return `Partida ${v.numero}${refaz}: empatou${turno}`
    case 'f':
      return `Partida ${v.numero}${refaz}: falhou${turno}`
    case 'j':
      return `Partida ${v.numero}${refaz}: jogando agora`
    case 'q':
      return `Partida ${v.numero}${refaz}: na fila`
    case 'x':
      return `Partida ${v.numero}: não jogada`
  }
}
