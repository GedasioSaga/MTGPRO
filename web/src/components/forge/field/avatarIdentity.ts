/**
 * Retrato procedural do assento.
 *
 * O Forge desktop lê um PNG de perfil fixo por jogador. Aqui não existe arte
 * de avatar — e por regra do projeto, arte não entra no repo (ver
 * `docs/ref/forge`, que só guarda screenshot de referência, nunca asset de
 * jogo) — então o retrato é gerado a partir do NOME do assento: mesmo nome,
 * mesmo retrato sempre, porque o hash é determinístico e a paleta vem das
 * cinco cores de mana já calibradas em `design/tokens.ts`, a mesma
 * identidade de cor que o resto da mesa usa. Sem isso o avatar seria um
 * buraco cinza, que a especificação pede para evitar.
 */

import { mana } from '../../../design/tokens'
import type { ManaKey } from '../../../design/tokens'
import { initialsOf } from '../../board/boardVisuals'

/** As sete chaves de `mana` (WUBRGC + M) — o universo de cor já existente do jogo. */
const PALETTE_KEYS: readonly ManaKey[] = ['W', 'U', 'B', 'R', 'G', 'C', 'M']

/**
 * Hash djb2. Determinístico entre execuções e navegadores — ao contrário de
 * `Object.hashCode` (que não existe em JS) ou de qualquer coisa que dependa
 * de ordem de iteração de `Set`/`Map`.
 */
function hashString(value: string): number {
  let hash = 5381
  for (let i = 0; i < value.length; i++) {
    hash = (hash * 33) ^ value.charCodeAt(i)
  }
  return hash >>> 0
}

export interface PortraitIdentity {
  initials: string
  /** Gradiente estável, pronto para a propriedade CSS `background`. */
  gradient: string
  /** Cor de texto legível sobre o gradiente (herdada do swatch de mana mais escuro dos dois). */
  onColor: string
}

/** Nome vazio ainda precisa de retrato — assento sem nome carregado ainda. */
const FALLBACK_NAME = '?'

/** Gera identidade visual estável a partir do nome do assento. */
export function portraitFor(name: string): PortraitIdentity {
  const key = name.trim().length > 0 ? name : FALLBACK_NAME
  const hash = hashString(key)

  const indexA = hash % PALETTE_KEYS.length
  // Desloca pelo menos 1 posição a partir de A, nunca dá a mesma cor duas vezes.
  const offset = 1 + (Math.floor(hash / PALETTE_KEYS.length) % (PALETTE_KEYS.length - 1))
  const indexB = (indexA + offset) % PALETTE_KEYS.length
  const angle = hash % 360

  const swatchA = mana[PALETTE_KEYS[indexA]]
  const swatchB = mana[PALETTE_KEYS[indexB]]

  return {
    initials: initialsOf(name),
    gradient: `linear-gradient(${angle}deg, ${swatchA.deep} 0%, ${swatchB.core} 55%, ${swatchB.bright} 100%)`,
    onColor: swatchB.on,
  }
}
