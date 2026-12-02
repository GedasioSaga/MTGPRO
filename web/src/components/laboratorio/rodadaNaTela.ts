/**
 * Como a rodada aparece na tela: as vagas da fileira de partidas, os textos de
 * tempo e de número. Puro, sem React.
 */
import type { OponenteDaMesa, PartidaResumida, Resultado } from './estatisticas.ts'
import type { RodadaAtiva, RodadaGuardada } from './historicoLab.ts'
import type { MotivoDaDerrota, RodadaApi } from './labTipos.ts'
import { voltaDoTurnoGlobal } from './estatisticas.ts'
import { oponentesDaPartida } from './historicoLab.ts'
import { PARTIDAS_SIMULTANEAS } from './sorteio.ts'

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

/** Uma partida de Commander de quatro do Forge: de 4 a 5 min (medido na ponte, 02/12/2026). */
export const DURACAO_TIPICA_MS = 4.5 * 60_000

/** Minutos que faltam, pela duração média das que já terminaram. */
export function minutosQueFaltam(vagas: readonly Vaga[], simultaneas: number = PARTIDAS_SIMULTANEAS): number {
  const feitas = vagas.filter((v) => v.partida !== null && v.duracaoMs !== null)
  const mediaMs = feitas.length > 0 ? feitas.reduce((t, v) => t + (v.duracaoMs ?? 0), 0) / feitas.length : DURACAO_TIPICA_MS
  const falhasSemSubstituta = vagas.filter((v) => v.estado === 'f' && !vagas.some((o) => o.substitutaDe === v.indice)).length
  const restantes = vagas.filter((v) => v.estado === 'q' || v.estado === 'j').length + falhasSemSubstituta
  if (restantes === 0) return 0
  return Math.max(1, Math.round((Math.ceil(restantes / Math.max(1, simultaneas)) * mediaMs) / 60_000))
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
