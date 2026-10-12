/**
 * Como o histórico vira texto de tela.
 *
 * Os dois mapas abaixo repetem de propósito o vocabulário de `MatchSetup`: o
 * registro guarda o SLUG (`casual`, `heuristic`), que é o que o servidor
 * entende e o que sobrevive a uma tradução mudar. Guardar o rótulo traduzido
 * congelaria a tela de ontem dentro do dado de hoje.
 */
import type { PartidaRegistrada } from './historico'
import { assentoDoJogador } from './resumo.ts'

/** Espelha o `FORMAT_LABEL` da tela de abertura: `casual` é o duelo. */
const FORMATO: Readonly<Record<string, string>> = {
  casual: 'Duelo',
  commander: 'Commander',
  standard: 'Standard',
  modern: 'Modern',
  pauper: 'Pauper',
}

const BOT: Readonly<Record<string, string>> = {
  random: 'Aleatório',
  heuristic: 'Heurístico',
  greedy: 'Ganancioso',
}

export function rotuloDeFormato(slug: string): string {
  return FORMATO[slug] ?? capitalizar(slug)
}

export function rotuloDeBot(slug: string): string {
  return BOT[slug] ?? capitalizar(slug)
}

function capitalizar(slug: string): string {
  if (slug.length === 0) return '—'
  return slug.charAt(0).toUpperCase() + slug.slice(1)
}

const HORA = new Intl.DateTimeFormat('pt-BR', { hour: '2-digit', minute: '2-digit' })
const DIA_E_MES = new Intl.DateTimeFormat('pt-BR', { day: '2-digit', month: '2-digit' })
const DATA_CURTA = new Intl.DateTimeFormat('pt-BR', { dateStyle: 'short' })

/**
 * Quando a partida terminou, do jeito que se fala: "hoje, 22:35", "ontem,
 * 23:10"; antes disso o dia ("03/10, 21:58"), e o ano só quando não é este.
 * Dia de calendário local, não janela de 24 h — 00:10 de hoje e 23:50 de
 * ontem estão a vinte minutos e em dias diferentes.
 */
export function formatarQuando(epochMs: number, agoraMs: number = Date.now()): string {
  const quando = new Date(epochMs)
  const agora = new Date(agoraMs)
  const hora = HORA.format(quando)
  if (mesmoDia(quando, agora)) return `hoje, ${hora}`
  const ontem = new Date(agora.getFullYear(), agora.getMonth(), agora.getDate() - 1)
  if (mesmoDia(quando, ontem)) return `ontem, ${hora}`
  const dia = quando.getFullYear() === agora.getFullYear() ? DIA_E_MES : DATA_CURTA
  return `${dia.format(quando)}, ${hora}`
}

function mesmoDia(a: Date, b: Date): boolean {
  return (
    a.getFullYear() === b.getFullYear() &&
    a.getMonth() === b.getMonth() &&
    a.getDate() === b.getDate()
  )
}

export type TomDoSelo = 'vitoria' | 'derrota' | 'neutro'

export interface SeloDaPartida {
  texto: string
  tom: TomDoSelo
}

/**
 * O selo da linha de partida. Vitória e Derrota são do PONTO DE VISTA DO
 * USUÁRIO, então só existem quando ele sentou num assento. Duelo só de bots
 * (ou registro anterior ao campo `humano`) diz apenas que houve vencedor — e o
 * chip dourado mostra qual.
 */
export function seloDaPartida(partida: PartidaRegistrada): SeloDaPartida {
  if (partida.encerramento === 'empate') return { texto: 'Empate', tom: 'neutro' }
  if (partida.encerramento === 'inconcluso') return { texto: 'Sem decisão', tom: 'neutro' }
  const meu = assentoDoJogador(partida)
  if (meu === null) return { texto: 'Decidida', tom: 'neutro' }
  return partida.vencedor === meu
    ? { texto: 'Vitória', tom: 'vitoria' }
    : { texto: 'Derrota', tom: 'derrota' }
}

/**
 * Duração no formato do relógio de mesa: `m:ss` acima de um minuto, segundos
 * abaixo dele.
 *
 * O que está sendo medido é o `duration_ms` do frame `done`, e ele cronometra o
 * jogo TRANSMITIDO: o motor bloqueia no canal enquanto `routes.rs` espaça os
 * frames pela velocidade escolhida. Não é tempo de CPU — é o tempo que a
 * partida levou para passar do início ao fim.
 */
export function formatarDuracao(ms: number): string {
  const segundos = Math.round(ms / 1000)
  if (segundos < 1) return '<1 s'
  if (segundos < 60) return `${segundos} s`
  const minutos = Math.floor(segundos / 60)
  return `${minutos}:${String(segundos % 60).padStart(2, '0')}`
}

/** Concordância de número. "1 vitórias" denuncia texto montado por máquina. */
export function pluralizar(quantidade: number, singular: string, plural: string): string {
  return `${quantidade} ${quantidade === 1 ? singular : plural}`
}

export function formatarMedia(valor: number): string {
  return valor.toFixed(1).replace('.', ',')
}

/** `null` vira travessão: aproveitamento sem jogo decidido não é 0%. */
export function formatarAproveitamento(fracao: number | null): string {
  if (fracao === null) return '—'
  return `${Math.round(fracao * 100)}%`
}
