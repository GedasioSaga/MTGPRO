import { useReducedMotion } from 'motion/react'
import { usePreferenciasStore } from '../../state/preferenciasStore'

/**
 * `true` quando o sistema pede menos movimento OU quando o usuário escolheu
 * "Movimento: Reduzido" nas configurações. A preferência só SOMA redução —
 * nunca devolve movimento a quem o pediu ao sistema.
 */
export function useMovimentoReduzido(): boolean {
  const sistema = useReducedMotion() === true
  const preferencia = usePreferenciasStore((s) => s.movimento === 'reduzido')
  return sistema || preferencia
}
