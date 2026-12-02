/**
 * A versão de um baralho no Laboratório: o conteúdo que vai para a mesa.
 *
 * Só conta o que o motor vê — carta e quantidade do deck principal, e o
 * comandante. Trocar arte, acabamento, capa ou nome não abre versão nova; a
 * reserva também não, porque ela nunca vai no assento (`paraCartasEmbutidas`).
 */
import type { Baralho } from '../editor/deckModel.ts'

/** Prefixo da linha do comandante na lista da versão. */
const PREFIXO_COMANDANTE = 'C|'

/**
 * A lista canônica: uma linha `quantidade|nome` por carta, em ordem de nome,
 * e o comandante numa linha própria. Duas listas iguais dão o mesmo texto
 * qualquer que seja a ordem em que o Editor guardou as cartas.
 */
export function linhasDaVersao(baralho: Baralho): string[] {
  const contagem = new Map<string, number>()
  for (const entrada of baralho.principal) {
    contagem.set(entrada.carta.nome, (contagem.get(entrada.carta.nome) ?? 0) + entrada.quantidade)
  }
  const linhas = [...contagem.entries()]
    .sort(([a], [b]) => (a < b ? -1 : a > b ? 1 : 0))
    .map(([nome, quantidade]) => `${quantidade}|${nome}`)
  if (baralho.comandante !== null) linhas.unshift(`${PREFIXO_COMANDANTE}${baralho.comandante.carta.nome}`)
  return linhas
}

/** FNV-1a de 32 bits em hexadecimal. Rápido e bastante para distinguir listas. */
export function fnv1a(texto: string): string {
  let h = 0x811c9dc5
  for (let i = 0; i < texto.length; i++) {
    h ^= texto.charCodeAt(i)
    h = Math.imul(h, 0x01000193)
  }
  return (h >>> 0).toString(16).padStart(8, '0')
}

/** O hash da versão: muda quando, e só quando, a lista que joga muda. */
export function hashDaVersao(baralho: Baralho): string {
  const linhas = linhasDaVersao(baralho)
  return `${fnv1a(linhas.join('\n'))}-${linhas.length}`
}

export interface Mudanca {
  entraram: string[]
  sairam: string[]
  /** Cartas que ficaram, com outra quantidade (terreno básico, quase sempre). */
  quantidades: string[]
  /** Nome do comandante novo, quando ele trocou. */
  comandante: string | null
}

function separar(linhas: readonly string[]): { comandante: string | null; cartas: Map<string, number> } {
  let comandante: string | null = null
  const cartas = new Map<string, number>()
  for (const linha of linhas) {
    if (linha.startsWith(PREFIXO_COMANDANTE)) {
      comandante = linha.slice(PREFIXO_COMANDANTE.length)
      continue
    }
    const corte = linha.indexOf('|')
    if (corte <= 0) continue
    cartas.set(linha.slice(corte + 1), Number(linha.slice(0, corte)))
  }
  return { comandante, cartas }
}

/** O que mudou de uma lista para a outra, por nome de carta. */
export function diferencaDeListas(antes: readonly string[], depois: readonly string[]): Mudanca {
  const a = separar(antes)
  const d = separar(depois)
  const entraram: string[] = []
  const quantidades: string[] = []
  for (const [nome, quantidade] of d.cartas) {
    const anterior = a.cartas.get(nome)
    if (anterior === undefined) entraram.push(nome)
    else if (anterior !== quantidade) quantidades.push(nome)
  }
  const sairam = [...a.cartas.keys()].filter((nome) => !d.cartas.has(nome))
  return {
    entraram,
    sairam,
    quantidades,
    comandante: d.comandante !== a.comandante ? d.comandante : null,
  }
}

/** "A", "A e B", "A, B e C". */
export function listaNatural(nomes: readonly string[]): string {
  if (nomes.length <= 1) return nomes.join('')
  return `${nomes.slice(0, -1).join(', ')} e ${nomes[nomes.length - 1]}`
}

/** Quantos nomes a frase cita antes de virar "e mais N". */
const NOMES_NA_FRASE = 3

function citar(nomes: readonly string[]): string {
  if (nomes.length <= NOMES_NA_FRASE) return listaNatural(nomes)
  return `${nomes.slice(0, NOMES_NA_FRASE).join(', ')} e mais ${nomes.length - NOMES_NA_FRASE}`
}

/** A frase curta do trilho: "Entraram A e B; saíram C." */
export function fraseDaMudanca(m: Mudanca): string {
  const partes: string[] = []
  if (m.comandante !== null) partes.push(`Comandante agora é ${m.comandante}`)
  if (m.entraram.length > 0) partes.push(`${m.entraram.length === 1 ? 'Entrou' : 'Entraram'} ${citar(m.entraram)}`)
  if (m.sairam.length > 0) partes.push(`${m.sairam.length === 1 ? 'saiu' : 'saíram'} ${citar(m.sairam)}`)
  if (partes.length === 0 && m.quantidades.length > 0) partes.push(`Mudou a quantidade de ${citar(m.quantidades)}`)
  if (partes.length === 0) return ''
  const frase = partes.join('; ')
  return `${frase.charAt(0).toUpperCase()}${frase.slice(1)}.`
}

/** As linhas "+ …" e "− …" da tabela de versões. */
export function linhasDaMudanca(m: Mudanca): string[] {
  const linhas: string[] = []
  if (m.comandante !== null) linhas.push(`Comandante: ${m.comandante}`)
  if (m.entraram.length > 0) linhas.push(`+ ${citar(m.entraram)}`)
  if (m.sairam.length > 0) linhas.push(`− ${citar(m.sairam)}`)
  if (linhas.length === 0 && m.quantidades.length > 0) linhas.push(`Quantidade de ${citar(m.quantidades)}`)
  return linhas
}
