/**
 * Quanto cabe na coluna de palavras-chave da carta no campo
 * (`TrilhoDePalavrasChave.tsx`, `.forgeKw` em `play.css`), e quais cartas a
 * desenham.
 *
 * A coluna mora na borda DIREITA da carta, entre a faixa do nome e o selo de
 * P/T: junto do P/T, o perfil de combate se lê num lugar só, e o lado esquerdo
 * já é do distintivo de pilha (×N), da marca de escolha e dos marcadores.
 * Virada, ela deita junto: fica em pé dentro da carta deitada, logo antes da
 * faixa do nome (que vira a ponta direita), sem encostar no selo de P/T nem na
 * marca de combate.
 *
 * A capacidade é a MENOR das duas orientações, para o "+N" não mudar quando a
 * carta vira. As frações abaixo são as mesmas de `play.css`; quem mexer numa
 * mexe na outra.
 */

import type { KeywordBadge } from '../../card/palavrasChave'
import type { PlacedCard } from '../types'
import { fonteDoSelo } from './seloDePt.ts'

/** `aspect-ratio: 5 / 7` de `.forgeCardFace`. */
const ALTURA_POR_LARGURA = 7 / 5

/** Lado do ícone: proporcional à carta, com piso de leitura na mesa cheia. */
const ICONE_POR_LARGURA = 0.16
export const ICONE_MINIMO_PX = 12
export const ICONE_MAXIMO_PX = 22

/** `padding` de `.forgeKw`. */
export const RESPIRO_PX = 2
/** Distância mínima até o que a coluna não pode cobrir. */
export const FOLGA_PX = 2

/** Topo da coluna em pé, em fração da ALTURA: logo abaixo da faixa do nome. */
export const TOPO_EM_PE = 0.115
/**
 * Piso do topo em pé: a marca de combate (`.forgeCombatBadge`, 18 px no mínimo,
 * 35% para fora) desce até 0,65 × 18 = 11,7 px. Abaixo de ~75 px de carta ela
 * passaria da faixa do nome; com este piso ela cobre só o respiro da coluna,
 * nunca um ícone.
 */
export const TOPO_EM_PE_MINIMO_PX = 0.65 * 18 - RESPIRO_PX

/** Topo da coluna em pé (px), a mesma conta do `translate` de `.forgeKw`. */
export function topoEmPe(larguraCarta: number): number {
  return Math.max(larguraCarta * ALTURA_POR_LARGURA * TOPO_EM_PE, TOPO_EM_PE_MINIMO_PX)
}

/** Selo de P/T: `bottom: calc(var(--cw) * 0.04)`, `line-height: 1.6`. */
const SELO_BASE_POR_LARGURA = 0.04
const SELO_ALTURA_POR_FONTE = 1.6

export function ladoDoIcone(larguraCarta: number): number {
  return Math.min(ICONE_MAXIMO_PX, Math.max(ICONE_MINIMO_PX, Math.round(larguraCarta * ICONE_POR_LARGURA)))
}

/** Altura livre para a coluna com a carta em pé: do nome até o topo do selo de P/T. */
export function alturaLivreEmPe(larguraCarta: number): number {
  const altura = larguraCarta * ALTURA_POR_LARGURA
  const topoDoSelo =
    altura - larguraCarta * SELO_BASE_POR_LARGURA - SELO_ALTURA_POR_FONTE * fonteDoSelo(larguraCarta)
  return topoDoSelo - FOLGA_PX - topoEmPe(larguraCarta)
}

/** Altura livre com a carta deitada: a largura dela, menos a folga de cima e de baixo. */
export function alturaLivreDeitada(larguraCarta: number): number {
  return larguraCarta - 2 * FOLGA_PX
}

/** Quantos ícones cabem, contando o "+N" como um. Nunca menos de 1. */
export function capacidadeDoTrilho(larguraCarta: number): number {
  const util = Math.min(alturaLivreEmPe(larguraCarta), alturaLivreDeitada(larguraCarta)) - 2 * RESPIRO_PX
  return Math.max(1, Math.floor(util / ladoDoIcone(larguraCarta)))
}

/** Altura da coluna desenhada com `itens` posições (ícones mais o "+N"). */
export function alturaDoTrilho(itens: number, larguraCarta: number): number {
  return itens * ladoDoIcone(larguraCarta) + 2 * RESPIRO_PX
}

export interface TrilhoDividido {
  visiveis: readonly KeywordBadge[]
  /** O que foi para o "+N". Vazio quando tudo cabe. */
  ocultos: readonly KeywordBadge[]
}

/** Cabe tudo: tudo aparece. Não cabe: o "+N" ocupa a última posição. */
export function dividirTrilho(badges: readonly KeywordBadge[], capacidade: number): TrilhoDividido {
  if (badges.length <= capacidade) return { visiveis: badges, ocultos: [] }
  const mostrados = Math.max(0, capacidade - 1)
  return { visiveis: badges.slice(0, mostrados), ocultos: badges.slice(mostrados) }
}

/**
 * Só a carta da FRENTE desenha: numa pilha de fichas iguais as de trás estão
 * cobertas (e são até cem, com Krenko), a escondida pelo teto de profundidade
 * não aparece, e o anexo mostra só a moldura de cima atrás do hospedeiro.
 */
export function desenhaPalavrasChave(placed: Pick<PlacedCard, 'stackIndex' | 'hidden' | 'hospedeiro'>): boolean {
  return placed.stackIndex === 0 && !placed.hidden && placed.hospedeiro === null
}
