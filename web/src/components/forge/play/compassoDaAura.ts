/**
 * Um compasso só para a aura de carta jogável (`.forgePlayable::after`, em
 * `play.css` e `hand/hand.css`).
 *
 * Pedido de 04/12/2026 (protótipo "aura que respira"): todas as cartas acesas
 * respiram juntas, para a mão não piscar. Animação CSS conta da hora em que a
 * classe entrou, e cada carta acende numa hora (comprou, a mana chegou, a
 * janela da zona de comando abriu depois da mão): sem isto cada uma respirava
 * no seu tempo.
 *
 * O acerto: quando uma aura começa (`animationstart`), ela passa a contar do
 * zero da linha do tempo do documento (`startTime = 0`). Toda aura fica na
 * mesma fase, e continua sendo animação CSS, fora da thread principal. O
 * custo é um quadro: o primeiro sai na fase de partida e o segundo já na
 * comum, no instante em que a aura aparece.
 */

/** A keyframe da aura nas duas folhas. */
export const NOME_DA_AURA = 'forgeAuraRespira'

/** O pedaço de `Animation` que o acerto lê e escreve (`CSSAnimation` tem o nome). */
export interface AnimacaoDaMesa {
  readonly animationName?: string
  startTime: CSSNumberish | null
}

/** Põe as auras da lista na fase comum; as outras animações ficam como estão. */
export function alinharAoCompasso(animacoes: Iterable<AnimacaoDaMesa>): void {
  for (const animacao of animacoes) {
    if (animacao.animationName === NOME_DA_AURA) animacao.startTime = 0
  }
}

let ligado = false

/** Liga o acerto uma vez: um ouvinte só, no documento, para a mesa inteira. */
export function ligarCompassoDaAura(): void {
  if (ligado || typeof document === 'undefined') return
  ligado = true
  document.addEventListener(
    'animationstart',
    (evento) => {
      if (evento.animationName !== NOME_DA_AURA || !(evento.target instanceof Element)) return
      // `subtree`: a aura é do pseudo-elemento `::after`, que `getAnimations()`
      // sem opção não devolve.
      alinharAoCompasso(evento.target.getAnimations({ subtree: true }))
    },
    true,
  )
}
