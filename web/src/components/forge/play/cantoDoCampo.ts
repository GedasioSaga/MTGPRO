/**
 * O canto do campo que as cartas deixam livre (`PlayAreaInput.canto`).
 *
 * `Field.tsx` mostra ali o comandante, os selos de estado e o dano de
 * comandante, e o comandante é botão: carta que o empacotador punha debaixo
 * dele não recebia o clique (abria a zona de comando em vez de atacar ou
 * mirar). O `Field` mede o canto e o `PlayArea` empacota em volta dele.
 *
 * Contexto porque o `PlayArea` chega ao `Field` como `children` de
 * `ForgeMatch`, que não sabe o tamanho do canto.
 */
import { createContext, useEffect, useState } from 'react'
import type { RefObject } from 'react'
import type { CantoReservado } from '../types'

export const CantoDoCampo = createContext<CantoReservado | null>(null)

/** Respiro entre o canto e a carta mais próxima, além do `GUTTER` do empacotador. */
const FOLGA_DO_CANTO = 4

/**
 * Quanto o canto ocupa a partir da borda direita da mesa que o posiciona e da
 * borda de cima (de baixo, espelhado). `null` com o canto vazio: mesa sem
 * comandante, sem selo e sem dano de comandante.
 *
 * Mede por `offset*`, que ignora `transform`: o selo que acaba de chegar entra
 * em escala (`@starting-style`) e a reserva não acompanha a animação.
 */
export function useCantoReservado(ref: RefObject<HTMLElement | null>, espelhado: boolean): CantoReservado | null {
  const [canto, setCanto] = useState<CantoReservado | null>(null)
  useEffect(() => {
    const no = ref.current
    const mesa = no === null ? null : no.offsetParent
    if (no === null || !(mesa instanceof HTMLElement)) return
    const medir = (): void => {
      const vazio = no.offsetWidth === 0 || no.offsetHeight === 0
      const largura = mesa.clientWidth - no.offsetLeft + FOLGA_DO_CANTO
      const altura = (espelhado ? mesa.clientHeight - no.offsetTop : no.offsetTop + no.offsetHeight) + FOLGA_DO_CANTO
      // O mesmo objeto enquanto nada muda: o `PlayArea` só reempacota quando o canto muda.
      setCanto((atual) => {
        if (vazio) return null
        return atual !== null && atual.largura === largura && atual.altura === altura ? atual : { largura, altura }
      })
    }
    const observador = new ResizeObserver(medir)
    observador.observe(no)
    observador.observe(mesa)
    return () => observador.disconnect()
  }, [ref, espelhado])
  return canto
}
