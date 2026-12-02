/**
 * Ponte pura entre o que o app sabe de uma carta e os símbolos oficiais de
 * Andrew Gioia: a Mana font (`mana-font`) e o Keyrune (`keyrune`), importados
 * uma vez em `main.tsx`. Sem JSX: quem desenha é `ManaSymbol`, em
 * `ManaCost.tsx`, e os componentes da carta; aqui só se decide QUAL símbolo
 * oficial representa cada coisa, e devolve `null` quando a fonte não tem um.
 */
import type { KeywordIcon, LoyaltyRun, ManaColor, ManaToken } from './cardVisuals'
import { COLECOES_DO_KEYRUNE } from './colecoesKeyrune.ts'

/** Maior custo genérico com glifo próprio na fonte (`ms-0` .. `ms-20`). */
const MAIOR_GENERICO_COM_GLIFO = 20

/**
 * Números que a fonte escreve dentro do escudo de lealdade com seta
 * (`ms-loyalty-up/down` + `ms-loyalty-N`): 1..20, 25 e X. O 11 de subida fica
 * de fora porque o CSS do pacote escreve "+10" nele (`mana.css`,
 * `.ms-loyalty-up.ms-loyalty-11::after`); o de descida está certo.
 */
const LEALDADE_DE_SUBIDA: ReadonlySet<string> = new Set([
  ...numerosDe1a20().filter((n) => n !== '11'),
  '25',
  'X',
])
const LEALDADE_DE_DESCIDA: ReadonlySet<string> = new Set([...numerosDe1a20(), '25', 'X'])

function numerosDe1a20(): string[] {
  return Array.from({ length: 20 }, (_, i) => String(i + 1))
}

/**
 * A fonte só desenha cada híbrido numa ordem, a impressa nas cartas (WU, não
 * UW). A chave é o par em ordem alfabética, para achar a classe venha o par
 * como vier do motor.
 */
const HIBRIDO_CANONICO: Readonly<Record<string, string>> = {
  UW: 'wu',
  BW: 'wb',
  BU: 'ub',
  RU: 'ur',
  BR: 'br',
  BG: 'bg',
  RW: 'rw',
  GR: 'rg',
  GW: 'gw',
  GU: 'gu',
}

function parCanonico(a: ManaColor, b: ManaColor): string | null {
  const chave = [a, b].sort().join('')
  return HIBRIDO_CANONICO[chave] ?? null
}

function cor(c: ManaColor): string {
  return c.toLowerCase()
}

function classeDoGenerico(texto: string): string | null {
  if (texto === '½') return 'ms-1-2'
  if (texto === '∞') return 'ms-infinity'
  if (!/^\d+$/.test(texto)) return null
  const valor = Number(texto)
  return valor <= MAIOR_GENERICO_COM_GLIFO ? `ms-${valor}` : null
}

/**
 * Classe `ms-*` do símbolo oficial, ou `null` quando a Mana font não tem esse
 * símbolo: quem chama mostra o texto num disco neutro.
 */
export function classeDoSimbolo(token: ManaToken): string | null {
  switch (token.kind) {
    case 'color':
      return `ms-${cor(token.color)}`
    case 'generic':
      return classeDoGenerico(token.text)
    case 'colorless':
      return 'ms-c'
    case 'snow':
      return 'ms-s'
    case 'variable':
      return `ms-${token.letter.toLowerCase()}`
    case 'tap':
      return 'ms-tap'
    case 'untap':
      return 'ms-untap'
    case 'energy':
      return 'ms-e'
    case 'chaos':
      return 'ms-chaos'
    case 'phyrexianGeneric':
      return 'ms-p'
    case 'phyrexian':
      return `ms-${cor(token.color)}p`
    case 'hybrid': {
      const par = parCanonico(token.a, token.b)
      return par ? `ms-${par}` : null
    }
    case 'phyrexianHybrid': {
      const par = parCanonico(token.a, token.b)
      return par ? `ms-${par}p` : null
    }
    case 'monoHybrid':
      // Só existe `{2/W}` impresso, e a fonte só traz esse.
      return token.generic === '2' ? `ms-2${cor(token.color)}` : null
    case 'text':
      return null
  }
}

/**
 * Energia e caos saem soltos no papel, sem o círculo de custo; todo o resto
 * fica dentro do disco (`ms-cost`).
 */
export function simboloSemDisco(token: ManaToken): boolean {
  return token.kind === 'energy' || token.kind === 'chaos'
}

/**
 * O que se escreve no disco neutro quando `classeDoSimbolo` devolve `null`:
 * o genérico grande ("100"), o `{3/W}` que não existe impresso, o texto solto.
 */
export function textoDoSimbolo(token: ManaToken): string {
  switch (token.kind) {
    case 'generic':
    case 'text':
      return token.text
    case 'monoHybrid':
      return `${token.generic}/${token.color}`
    case 'hybrid':
      return `${token.a}/${token.b}`
    case 'phyrexianHybrid':
      return `${token.a}/${token.b}/P`
    default:
      return rotuloDoSimbolo(token)
  }
}

/**
 * Classes do escudo de lealdade (`"ms-loyalty-up ms-loyalty-1"`, sem o `ms`
 * base), ou `null` quando a fonte não escreve aquele número: quem chama mostra
 * o texto como veio ("+30").
 */
export function classeDaLealdade(run: LoyaltyRun): string | null {
  const numero = run.amount.toLowerCase()
  switch (run.sign) {
    case 'zero':
      return run.amount === '0' ? 'ms-loyalty-zero ms-loyalty-0' : null
    case 'up':
      return LEALDADE_DE_SUBIDA.has(run.amount) ? `ms-loyalty-up ms-loyalty-${numero}` : null
    case 'down':
      return LEALDADE_DE_DESCIDA.has(run.amount) ? `ms-loyalty-down ms-loyalty-${numero}` : null
  }
}

/** "lealdade +1", "lealdade −2", "lealdade 0": o que o leitor de tela diz. */
export function rotuloDaLealdade(run: LoyaltyRun): string {
  const sinal = run.sign === 'up' ? '+' : run.sign === 'down' ? '−' : ''
  return `lealdade ${sinal}${run.amount}`
}

/** O que o leitor de tela diz no lugar do desenho. */
export function rotuloDoSimbolo(token: ManaToken): string {
  switch (token.kind) {
    case 'generic':
      return `${token.text} de mana genérico`
    case 'variable':
      return `${token.letter} de mana`
    case 'color':
      return `mana ${token.color}`
    case 'hybrid':
      return `mana híbrido ${token.a} ou ${token.b}`
    case 'monoHybrid':
      return `mana ${token.generic} genérico ou ${token.color}`
    case 'phyrexian':
      return `mana phyrexiano ${token.color}`
    case 'phyrexianHybrid':
      return `mana phyrexiano híbrido ${token.a} ou ${token.b}`
    case 'phyrexianGeneric':
      return 'mana phyrexiano'
    case 'colorless':
      return 'mana incolor'
    case 'snow':
      return 'mana da neve'
    case 'tap':
      return 'vire'
    case 'untap':
      return 'desvire'
    case 'energy':
      return 'energia'
    case 'chaos':
      return 'caos'
    case 'text':
      return token.text
  }
}

// ---------------------------------------------------------------------------
// Palavras-chave, marcadores e tipos (Mana font)
// ---------------------------------------------------------------------------

/** Cada badge de palavra-chave da carta e o glifo oficial dele. */
const CLASSE_DA_PALAVRA_CHAVE: Readonly<Record<KeywordIcon, string>> = {
  flying: 'ms-ability-flying',
  haste: 'ms-ability-haste',
  vigilance: 'ms-ability-vigilance',
  trample: 'ms-ability-trample',
  deathtouch: 'ms-ability-deathtouch',
  lifelink: 'ms-ability-lifelink',
  firstStrike: 'ms-ability-first-strike',
  doubleStrike: 'ms-ability-double-strike',
  menace: 'ms-ability-menace',
  defender: 'ms-ability-defender',
  infect: 'ms-ability-infect',
  indestructible: 'ms-ability-indestructible',
  hexproof: 'ms-ability-hexproof',
  shroud: 'ms-ability-shroud',
  ward: 'ms-ability-ward',
  protection: 'ms-ability-protection',
  reach: 'ms-ability-reach',
}

export function classeDaPalavraChave(icone: KeywordIcon): string {
  return CLASSE_DA_PALAVRA_CHAVE[icone]
}

/**
 * Marcador (pela chave canônica de `counterBadges`) e o ícone oficial dele.
 * Veneno fica de fora: a fonte não tem esse ícone, e ele continua em texto.
 */
const CLASSE_DO_MARCADOR: ReadonlyMap<string, string> = new Map([
  ['plusoneplusone', 'ms-counter-plus'],
  ['minusoneminusone', 'ms-counter-minus'],
  ['loyalty', 'ms-counter-loyalty'],
  ['charge', 'ms-counter-charge'],
  ['stun', 'ms-counter-stun'],
  ['shield', 'ms-counter-shield'],
  ['time', 'ms-counter-time'],
  ['lore', 'ms-counter-lore'],
  ['doom', 'ms-counter-doom'],
  ['fungus', 'ms-counter-fungus'],
  ['ki', 'ms-counter-ki'],
  ['verse', 'ms-counter-verse'],
  ['flood', 'ms-counter-flood'],
  ['arrow', 'ms-counter-arrow'],
  ['brick', 'ms-counter-brick'],
  ['devotion', 'ms-counter-devotion'],
  ['echo', 'ms-counter-echo'],
  ['flame', 'ms-counter-flame'],
  ['gold', 'ms-counter-gold'],
  ['mining', 'ms-counter-mining'],
  ['muster', 'ms-counter-muster'],
  ['pin', 'ms-counter-pin'],
  ['slime', 'ms-counter-slime'],
  ['vortex', 'ms-counter-vortex'],
])

/** Classe `ms-counter-*`, ou `null`: quem chama mostra a sigla em texto. */
export function classeDoMarcador(tipo: string): string | null {
  return CLASSE_DO_MARCADOR.get(tipo) ?? null
}

/** Os tipos de carta que o filtro do editor oferece e o glifo de cada um. */
const TIPOS_COM_GLIFO: ReadonlySet<string> = new Set([
  'creature',
  'instant',
  'sorcery',
  'artifact',
  'enchantment',
  'planeswalker',
  'land',
  'battle',
])

/** `"creature"` → `"ms-creature"`; tipo sem glifo → `null`. */
export function classeDoTipo(tipo: string): string | null {
  const chave = tipo.toLowerCase()
  return TIPOS_COM_GLIFO.has(chave) ? `ms-${chave}` : null
}

// ---------------------------------------------------------------------------
// Coleção e raridade (Keyrune)
// ---------------------------------------------------------------------------

/**
 * `"LTR"` → `"ss-ltr"`, ou `null` quando o Keyrune não desenha a coleção:
 * quem chama mantém a sigla em texto. A lista sai do CSS instalado
 * (`colecoesKeyrune.ts`), porque classe inventada não falha: desenha o glifo
 * genérico da fonte, um símbolo errado com cara de certo.
 */
export function classeDaColecao(setCode: string | null | undefined): string | null {
  if (setCode === null || setCode === undefined) return null
  const codigo = setCode.trim().toLowerCase()
  return COLECOES_DO_KEYRUNE.has(codigo) ? `ss-${codigo}` : null
}

/**
 * Raridade do Scryfall (`"mythic"`) ou do motor (`"Mythic"`) e a cor do
 * símbolo. `special` e `bonus` são as folhas especiais: o roxo do Keyrune.
 */
const RARIDADES: ReadonlyMap<string, { classe: string; nome: string }> = new Map([
  ['common', { classe: 'ss-common', nome: 'comum' }],
  ['uncommon', { classe: 'ss-uncommon', nome: 'incomum' }],
  ['rare', { classe: 'ss-rare', nome: 'rara' }],
  ['mythic', { classe: 'ss-mythic', nome: 'mítica' }],
  ['special', { classe: 'ss-timeshifted', nome: 'especial' }],
  ['bonus', { classe: 'ss-timeshifted', nome: 'bônus' }],
])

/** `ss-common`..`ss-mythic`, ou `null` sem raridade conhecida (herda a cor do texto). */
export function classeDaRaridade(raridade: string | null | undefined): string | null {
  if (raridade === null || raridade === undefined) return null
  return RARIDADES.get(raridade.trim().toLowerCase())?.classe ?? null
}

/** "coleção LTR, mítica": o que o leitor de tela diz no lugar do símbolo. */
export function rotuloDaColecao(setCode: string, raridade?: string | null): string {
  const nome = raridade ? RARIDADES.get(raridade.trim().toLowerCase())?.nome : undefined
  const codigo = setCode.trim().toUpperCase()
  return nome === undefined ? `coleção ${codigo}` : `coleção ${codigo}, ${nome}`
}
