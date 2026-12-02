/**
 * Palavra-chave da carta (o `keywords` que a ponte manda) para o ícone dela.
 *
 * Uma regra só, para os dois lugares que desenham ícone de palavra-chave: a
 * coluna da carta no campo do Forge (`forge/play/TrilhoDePalavrasChave.tsx`) e
 * os badges da carta montada (`KeywordBadges.tsx`).
 *
 * O formato de entrada é o `KeywordView.title()` do Forge
 * (`Tradutor.palavrasChave`, `tools/forge-ponte`), lido no bytecode do
 * forge-game 2.0.16: o nome de exibição do enum (`"Flying"`, `"First Strike"`)
 * e, nas palavras com parâmetro, o parâmetro colado depois dele:
 * `"Ward {2}"`, `"Ward—Pay 3 life."`, `"Protection from red"`,
 * `"Hexproof from blue"`, `"Trample Over Planeswalkers"`. Também aceita a forma
 * de script (`"Ward:{2}"`, `"Ward:2"`) e variações de caixa e de separador
 * (`"first strike"`, `"FirstStrike"`, `"first_strike"`).
 *
 * Palavra que não está na lista não vira ícone nenhum: um ícone genérico por
 * termo raro polui a mesa em vez de informar, e o texto de regras continua no
 * painel de detalhe.
 *
 * FUNÇÃO PURA, sem React e sem DOM: o teste roda em `node --test`.
 */

export type KeywordIcon =
  | 'flying'
  | 'menace'
  | 'trample'
  | 'deathtouch'
  | 'doubleStrike'
  | 'firstStrike'
  | 'infect'
  | 'lifelink'
  | 'indestructible'
  | 'hexproof'
  | 'shroud'
  | 'ward'
  | 'protection'
  | 'reach'
  | 'vigilance'
  | 'haste'
  | 'defender'

export interface KeywordBadge {
  icon: KeywordIcon
  /** Nome curto: o termo oficial em português, ou o inglês quando não há tradução certa. */
  label: string
  /**
   * Texto da dica: o nome mais o parâmetro ("Ward {2}", "Proteção contra
   * vermelho"). Duas instâncias do mesmo ícone (proteção contra preto E contra
   * vermelho) viram um ícone só, uma linha por instância.
   */
  titulo: string
}

interface Definicao {
  icon: KeywordIcon
  /** Em minúsculas; a forma sem espaço cobre `"FirstStrike"` e `"first_strike"`. */
  nomes: readonly string[]
  label: string
}

/**
 * A ORDEM desta lista é a ordem na carta: o mesmo ícone cai sempre na mesma
 * altura da coluna, e quando falta espaço o que some no "+N" é o fim da lista.
 * Primeiro o que decide o combate (evasão, dano), depois o que protege a
 * carta, por último o que quase não muda a decisão de atacar ou bloquear.
 *
 * Os nomes em português são os termos oficiais das cartas impressas em
 * português. Ward ficou em inglês: não tenho certeza do termo oficial.
 */
const DEFINICOES: readonly Definicao[] = [
  { icon: 'flying', nomes: ['flying'], label: 'Voar' },
  { icon: 'menace', nomes: ['menace'], label: 'Ameaçar' },
  { icon: 'trample', nomes: ['trample'], label: 'Atropelar' },
  { icon: 'deathtouch', nomes: ['deathtouch'], label: 'Toque mortífero' },
  { icon: 'doubleStrike', nomes: ['double strike', 'doublestrike'], label: 'Golpe duplo' },
  { icon: 'firstStrike', nomes: ['first strike', 'firststrike'], label: 'Iniciativa' },
  { icon: 'infect', nomes: ['infect'], label: 'Infectar' },
  { icon: 'lifelink', nomes: ['lifelink'], label: 'Vínculo com a vida' },
  { icon: 'indestructible', nomes: ['indestructible'], label: 'Indestrutível' },
  { icon: 'hexproof', nomes: ['hexproof'], label: 'Resistência a magia' },
  { icon: 'shroud', nomes: ['shroud'], label: 'Manto' },
  { icon: 'ward', nomes: ['ward'], label: 'Ward' },
  { icon: 'protection', nomes: ['protection'], label: 'Proteção' },
  { icon: 'reach', nomes: ['reach'], label: 'Alcance' },
  { icon: 'vigilance', nomes: ['vigilance'], label: 'Vigilância' },
  { icon: 'haste', nomes: ['haste'], label: 'Ímpeto' },
  { icon: 'defender', nomes: ['defender'], label: 'Defensor' },
]

/** Todos os ícones, na ordem da carta. */
export const ICONES_DE_PALAVRA_CHAVE: readonly KeywordIcon[] = DEFINICOES.map((d) => d.icon)

const ORDEM = new Map<KeywordIcon, number>(DEFINICOES.map((d, i) => [d.icon, i]))

/** "Protection from red": as qualidades que sei dizer em português. */
const QUALIDADE_EM_PORTUGUES: Readonly<Record<string, string>> = {
  white: 'branco',
  blue: 'azul',
  black: 'preto',
  red: 'vermelho',
  green: 'verde',
  everything: 'tudo',
}

interface Casamento {
  definicao: Definicao
  /** O texto que sobrou depois do nome, sem espaço nas pontas ("{2}", "from red"). */
  resto: string
  /** A entrada já normalizada, para citar quando o parâmetro não tem tradução. */
  original: string
}

function casar(bruto: string): Casamento | null {
  const original = bruto.replace(/_+/g, ' ').replace(/\s+/g, ' ').trim()
  if (original === '') return null
  for (const definicao of DEFINICOES) {
    for (const nome of definicao.nomes) {
      if (original.length < nome.length) continue
      if (original.slice(0, nome.length).toLowerCase() !== nome) continue
      const resto = original.slice(nome.length)
      // "Flyingfoo" não é Flying: o nome tem de acabar numa fronteira.
      if (/^[a-z]/i.test(resto)) continue
      return { definicao, resto: resto.trim(), original }
    }
  }
  return null
}

/** Custo do Ward: "{2}" como veio, "2" vira "{2}", o resto ("Pay 3 life.") fica em texto. */
function tituloDoWard(resto: string): string {
  const custo = resto.replace(/^[:\s]+/, '').replace(/^[—–-]\s*/, '').trim()
  if (custo === '') return 'Ward'
  if (/^\d+$/.test(custo)) return `Ward {${custo}}`
  return custo.startsWith('{') ? `Ward ${custo}` : `Ward — ${custo}`
}

function tituloDaProtecao(resto: string, original: string): string {
  const qualidade = /^from\s+(.+)$/i.exec(resto)?.[1]?.trim().toLowerCase()
  const traduzida = qualidade === undefined ? undefined : QUALIDADE_EM_PORTUGUES[qualidade]
  if (traduzida !== undefined) return `Proteção contra ${traduzida}`
  return `Proteção (${original})`
}

function titulo({ definicao, resto, original }: Casamento): string {
  if (definicao.icon === 'ward') return tituloDoWard(resto)
  if (resto === '') return definicao.label
  if (definicao.icon === 'protection') return tituloDaProtecao(resto, original)
  // Parâmetro sem tradução certa ("Hexproof from blue", "Trample Over
  // Planeswalkers"): o nome em português e o texto do motor entre parênteses.
  return `${definicao.label} (${original})`
}

/** Uma palavra-chave solta, ou `null` quando ela não tem ícone. */
export function lerPalavraChave(bruta: string): KeywordBadge | null {
  const casamento = casar(bruta)
  if (casamento === null) return null
  return { icon: casamento.definicao.icon, label: casamento.definicao.label, titulo: titulo(casamento) }
}

function calcularBadges(keywords: readonly string[]): readonly KeywordBadge[] {
  const porIcone = new Map<KeywordIcon, { label: string; titulos: string[] }>()
  for (const bruta of keywords) {
    const badge = lerPalavraChave(bruta)
    if (badge === null) continue
    const atual = porIcone.get(badge.icon)
    if (atual === undefined) porIcone.set(badge.icon, { label: badge.label, titulos: [badge.titulo] })
    else if (!atual.titulos.includes(badge.titulo)) atual.titulos.push(badge.titulo)
  }
  if (porIcone.size === 0) return SEM_BADGES
  return [...porIcone]
    .sort(([a], [b]) => (ORDEM.get(a) ?? 0) - (ORDEM.get(b) ?? 0))
    .map(([icon, { label, titulos }]) => ({ icon, label, titulo: titulos.join('\n') }))
}

const SEM_BADGES: readonly KeywordBadge[] = []

/**
 * Lembrado por REFERÊNCIA do array: `matchState.ts::stableCard` devolve a mesma
 * carta (e o mesmo `keywords`) de quadro em quadro enquanto ela não muda, e
 * uma pilha de fichas iguais do motor costuma repetir o array. O mapeamento
 * roda uma vez por array, não uma vez por render. `WeakMap`: a entrada some
 * junto com a carta. Supõe o array imutável, como todo `CardView` da store.
 */
const LEMBRADOS = new WeakMap<readonly string[], readonly KeywordBadge[]>()

/**
 * Os ícones de uma carta, na ordem da carta, um por palavra-chave conhecida
 * (as repetidas viram um só). Desconhecidas ficam de fora.
 */
export function keywordBadges(keywords: readonly string[]): readonly KeywordBadge[] {
  if (keywords.length === 0) return SEM_BADGES
  const lembrado = LEMBRADOS.get(keywords)
  if (lembrado !== undefined) return lembrado
  const badges = calcularBadges(keywords)
  LEMBRADOS.set(keywords, badges)
  return badges
}
