/**
 * Como o histórico vira texto de tela.
 *
 * Os dois mapas abaixo repetem de propósito o vocabulário de `MatchSetup`: o
 * registro guarda o SLUG (`casual`, `heuristic`), que é o que o servidor
 * entende e o que sobrevive a uma tradução mudar. Guardar o rótulo traduzido
 * congelaria a tela de ontem dentro do dado de hoje.
 */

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

const DATA = new Intl.DateTimeFormat('pt-BR', { dateStyle: 'short', timeStyle: 'short' })

export function formatarQuando(epochMs: number): string {
  return DATA.format(new Date(epochMs))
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
