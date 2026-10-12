/**
 * O que a tela de fim de partida diz: título, frase e os três números.
 *
 * Lógica pura, separada de `FimDePartida.tsx` para ter teste. A tela existe
 * desde 11/10/2026 — até então o jogo acabava e a mesa só desligava os botões,
 * sem dizer quem venceu nem oferecer o próximo passo. O desenho aprovado está
 * no Figma ("MTGPRO — Fim de partida").
 */
import type { Outcome, PlayerId, PlayerView } from '../../types/protocol'

export type TomDoFim = 'vitoria' | 'derrota' | 'empate' | 'neutro'

export interface NumeroDoFim {
  valor: string
  rotulo: string
}

export interface ResumoDoFim {
  rotuloFormato: string
  titulo: string
  tom: TomDoFim
  frase: string
  numeros: NumeroDoFim[]
}

export interface DadosDoFim {
  outcome: Outcome
  nomes: readonly string[]
  jogadores: readonly Pick<PlayerView, 'id' | 'life'>[]
  /** Assento do usuário; `null` numa mesa só de bots, que ele só assiste. */
  assentoHumano: PlayerId | null
  formato: string
  turnos: number
  duracaoMs: number
}

/** `m:ss`, ou `h:mm:ss` a partir de uma hora. */
export function formatarDuracao(ms: number): string {
  const total = Math.max(0, Math.floor(ms / 1000))
  const horas = Math.floor(total / 3600)
  const minutos = Math.floor((total % 3600) / 60)
  const segundos = String(total % 60).padStart(2, '0')
  return horas > 0 ? `${horas}:${String(minutos).padStart(2, '0')}:${segundos}` : `${minutos}:${segundos}`
}

export function resumoDoFim(d: DadosDoFim): ResumoDoFim {
  const nome = (id: PlayerId): string => d.nomes[id] ?? `Jogador ${id + 1}`
  const vencedor = typeof d.outcome === 'object' ? d.outcome.Winner : null
  const rotuloFormato = d.formato === 'commander' ? 'Commander' : d.nomes.length > 2 ? `Mesa de ${d.nomes.length}` : 'Duelo'

  let titulo = 'Fim de partida'
  let tom: TomDoFim = 'neutro'
  if (d.outcome === 'Draw') {
    titulo = 'Empate'
    tom = 'empate'
  } else if (vencedor !== null && d.assentoHumano !== null) {
    titulo = vencedor === d.assentoHumano ? 'Vitória' : 'Derrota'
    tom = vencedor === d.assentoHumano ? 'vitoria' : 'derrota'
  }

  let frase = 'A partida terminou sem vencedor.'
  if (d.outcome === 'Draw') {
    frase = 'Ninguém venceu: a partida terminou empatada.'
  } else if (vencedor !== null) {
    const outros = d.nomes.map((_, id) => id).filter((id) => id !== vencedor)
    frase = outros.length === 1 ? `${nome(vencedor)} venceu ${nome(outros[0])}.` : `${nome(vencedor)} venceu a mesa.`
  }

  const numeros: NumeroDoFim[] = [
    { valor: String(d.turnos), rotulo: d.turnos === 1 ? 'turno' : 'turnos' },
    { valor: formatarDuracao(d.duracaoMs), rotulo: 'duração' },
  ]
  const eu = d.assentoHumano === null ? undefined : d.jogadores.find((p) => p.id === d.assentoHumano)
  if (eu !== undefined) numeros.push({ valor: String(eu.life), rotulo: 'sua vida' })

  return { rotuloFormato, titulo, tom, frase, numeros }
}
