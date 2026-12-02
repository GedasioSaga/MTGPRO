/**
 * Liga a pilha do Esc (`pilhaDoEsc.ts`) ao teclado: um ouvinte só, na janela
 * do navegador, em captura.
 *
 * Em captura e registrado no primeiro uso, ele roda antes do ouvinte de bolha
 * de qualquer componente e vê a mesa como estava quando a tecla desceu. Quando
 * trata, marca o evento (`preventDefault`) e para a propagação: o Prompt lê
 * `defaultPrevented` como "já tratado" (`tecladoDoPrompt.ts`) e não responde
 * a pergunta com o mesmo Esc que fechou a janela.
 */

import { useEffect, useRef } from 'react'
import { SELETOR_CAMADA } from '../panels/tecladoDoPrompt'
import { criarPilhaDoEsc } from './pilhaDoEsc'
import type { NivelDoEsc } from './pilhaDoEsc'

const PILHA = criarPilhaDoEsc()
/** Marca as camadas que são nossas, para não contarem como "de fora". */
export const ATRIBUTO_DA_JANELA = 'data-esc-da-mesa'

let ouvindo = false

function aoTeclar(event: KeyboardEvent): void {
  if (event.key !== 'Escape' || event.repeat || event.isComposing || event.defaultPrevented) return
  const camadaDeFora = [...document.querySelectorAll(SELETOR_CAMADA)].some(
    (el) => !el.hasAttribute(ATRIBUTO_DA_JANELA),
  )
  if (!PILHA.tratar(camadaDeFora)) return
  event.preventDefault()
  event.stopPropagation()
}

/** Fecha com Esc enquanto `ativo`. `fechar` pode mudar a cada render. */
export function useEscDaMesa(nivel: NivelDoEsc, fechar: () => void, ativo = true): void {
  const fecharRef = useRef(fechar)
  useEffect(() => {
    fecharRef.current = fechar
  })
  useEffect(() => {
    if (!ativo) return
    if (!ouvindo) {
      window.addEventListener('keydown', aoTeclar, true)
      ouvindo = true
    }
    return PILHA.empilhar(nivel, () => fecharRef.current())
  }, [nivel, ativo])
}
