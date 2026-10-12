/**
 * Ponte pura entre o `ManaToken` do parser e a Mana font de Andrew Gioia
 * (`mana-font`, importada uma vez em `main.tsx`). Sem JSX: quem desenha é
 * `ManaSymbol`, em `ManaCost.tsx`; aqui só se decide QUAL símbolo oficial
 * representa o token, e devolve `null` quando a fonte não tem um.
 */
import type { LoyaltyRun, ManaColor, ManaToken } from './cardVisuals'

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
