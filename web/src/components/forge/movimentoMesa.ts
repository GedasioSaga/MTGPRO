/**
 * O movimento da mesa, num lugar só (redesign de 11/10/2026).
 *
 * Regra do usuário para a partida: "só animações simples e extremamente
 * fluidas — na hora do jogo o que importa é a velocidade e o ritmo". Daí as
 * três decisões deste arquivo:
 *
 * 1. Só `transform` e `opacity`, e o `transform` sempre como STRING inteira.
 *    O motion acelera a string no compositor; as props soltas (`x`, `y`,
 *    `scale`, `rotate`) ele anima pela thread principal — a mesma que está
 *    ocupada quando a mesa reempacota depois de um evento do motor.
 * 2. Uma curva só: a saída forte da base (`--mod-ease-out`), sem quique.
 * 3. Teto de ~180 ms.
 *
 * As strings têm SEMPRE a mesma forma (mesmas funções, mesma ordem), senão o
 * motion não consegue interpolar uma na outra.
 */

/** `--mod-ease-out` (`moderno.css`), em forma de array para o motion. */
export const EASE_MESA = [0.23, 1, 0.32, 1] as const

/** Teto de animação da mesa, em segundos. */
export const DURACAO_MESA_S = 0.18

/** Vaga de carta no campo: posição absoluta do empacotador e escala. */
export function transformDaVaga(x: number, y: number, escala: number): string {
  return `translate(${x}px, ${y}px) scale(${escala})`
}

/** Vaga de carta na mão: posição absoluta do empacotador e giro (graus). */
export function transformDaMao(x: number, y: number, giroGraus: number): string {
  return `translate(${x}px, ${y}px) rotate(${giroGraus}deg)`
}
