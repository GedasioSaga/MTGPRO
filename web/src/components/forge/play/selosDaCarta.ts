/**
 * Os selos que a carta em jogo desenha por cima da impressa (`CardFace.tsx`):
 * os marcadores, o P/T quando ele não é o impresso, e a escolha feita ao entrar.
 *
 * Pedido de 04/12/2026: com o Metallic Mimic (tipo Myr) no campo, nada na
 * carta pequena da mesa dizia que os Myr que entraram depois ficaram +1/+1. O
 * motor já mandava tudo no mesmo quadro (Iron Myr 2/2 sobre base 1/1, com um
 * marcador; Mimic com `chosenType: 'Myr'`): faltava a mesa mostrar. Aqui só o
 * QUÊ de cada selo; o ONDE e o tamanho são de `play.css`.
 */

import type { CardView } from '../../../types/protocol.ts'
import { direcaoDoPt, ptDisplay } from '../../card/cardVisuals.ts'
import type { CounterBadge } from '../../card/cardVisuals.ts'
import { escolhasAoEntrar } from '../infoDaCarta.ts'
import type { NomesDaMesa } from '../estadoNaMesa.ts'
import type { PlacedCard } from '../types'
import { impressoCabeNoSelo } from './seloDePt.ts'

type Direcao = 'up' | 'down'

/**
 * Para que lado o P/T foi, olhando o par: `subiu` e `caiu` pintam o contorno
 * do selo de verde ou vermelho, `misto` (um número sobe e o outro desce, um
 * +2/-1) fica neutro, e cada número diz o seu lado pela cor.
 */
export type RealceDoPt = 'subiu' | 'caiu' | 'misto'

export interface SeloDoPt {
  poder: number
  /** O número depois da barra: a resistência, ou o que sobra dela com dano marcado. */
  resistencia: number
  tomPoder: Direcao | null
  /** `hurt` vence a direção: com dano, o número é o que sobra, e sobra pouco. */
  tomResistencia: Direcao | 'hurt' | null
  /** O impresso ("1/1"), só quando ele cabe no selo desta carta (`seloDePt.ts`). */
  impresso: string | null
  realce: RealceDoPt | null
}

function realceDoPar(poder: Direcao | null, resistencia: Direcao | null): RealceDoPt | null {
  if (poder !== null && resistencia !== null && poder !== resistencia) return 'misto'
  const lado = poder ?? resistencia
  if (lado === null) return null
  return lado === 'up' ? 'subiu' : 'caiu'
}

/**
 * O selo de P/T, ou `null` quando ele não aparece. A imagem já mostra o P/T
 * impresso, e repetir o que ela já diz é ruído: o selo só vem quando o atual
 * difere do impresso, ou há dano marcado (que a imagem nunca mostra).
 *
 * Terceiro caso, só no campo: base desconhecida (`basePower`/`baseToughness`
 * nulos). Aí não dá para saber se a imagem está certa (terreno animado não tem
 * P/T impresso nenhum), então o selo mostra o atual, sem destaque.
 */
export function seloDoPt(card: CardView, larguraNaMesa?: number): SeloDoPt | null {
  const pt = ptDisplay(card)
  if (pt === null) return null
  const baseDesconhecida = card.basePower === null || card.baseToughness === null
  const aparece =
    pt.powerChanged || pt.toughnessChanged || pt.damage > 0 || (baseDesconhecida && card.zone === 'Battlefield')
  if (!aparece) return null
  const ferida = pt.damage > 0
  const resistencia = ferida ? Math.max(0, pt.remaining) : pt.toughness
  const tomPoder = direcaoDoPt(card.power, card.basePower)
  const ladoDaResistencia = direcaoDoPt(card.toughness, card.baseToughness)
  return {
    poder: pt.power,
    resistencia,
    tomPoder,
    tomResistencia: ferida ? 'hurt' : ladoDaResistencia,
    impresso: impressoCabeNoSelo(`${pt.power}/${resistencia}`, pt.printed, larguraNaMesa) ? pt.printed : null,
    realce: realceDoPar(tomPoder, ladoDaResistencia),
  }
}

/** Como o leitor de tela fala os marcadores que têm sigla no selo (`COUNTER_LABELS`). */
const MARCADOR_FALADO: Readonly<Record<string, string>> = {
  loyalty: 'de lealdade',
  charge: 'de carga',
  poison: 'de veneno',
  stun: 'de atordoamento',
  shield: 'de escudo',
}

/**
 * Os marcadores por extenso, para o rótulo acessível da carta: o selo
 * desenhado é mudo (`aria-hidden`), então a informação dele tem de estar no
 * rótulo. `null` sem marcador nenhum.
 */
export function descricaoDosMarcadores(badges: readonly CounterBadge[]): string | null {
  if (badges.length === 0) return null
  return badges
    .map((b) => `${b.count} ${b.count === 1 ? 'marcador' : 'marcadores'} ${MARCADOR_FALADO[b.kind] ?? b.label}`)
    .join(', ')
}

export interface SeloDaEscolha {
  /** O que vai na carta: só os valores ("Myr", "Elf · vermelho"). */
  texto: string
  /** Por extenso, para a dica e o rótulo acessível ("Tipo escolhido: Myr"). */
  descricao: string
}

/** A escolha feita ao entrar, num selo, ou `null` quando a carta não tem nenhuma. */
export function seloDaEscolha(card: CardView, nomes: NomesDaMesa): SeloDaEscolha | null {
  const escolhas = escolhasAoEntrar(card, nomes)
  if (escolhas.length === 0) return null
  return {
    texto: escolhas.map((e) => e.valor).join(' · '),
    descricao: escolhas.map((e) => `${e.rotulo}: ${e.valor}`).join('; '),
  }
}

/**
 * Só a carta da FRENTE da pilha desenha os selos. As de trás aparecem pela
 * faixa da esquerda (`STACK_SPACING_X`), e o selo de marcadores delas, no canto
 * de baixo à esquerda, sairia em lascas uma ao lado da outra. A pilha não
 * esconde diferença nenhuma: ela só junta cartas com os mesmos marcadores, o
 * mesmo P/T e a mesma escolha (`empacotarCampo.ts`).
 */
export function desenhaSelos(placed: Pick<PlacedCard, 'stackIndex' | 'hidden'>): boolean {
  return placed.stackIndex === 0 && !placed.hidden
}
