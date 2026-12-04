import { useEffect, useRef } from 'react'
import type { ReactElement } from 'react'

/** Largura da espiada; a altura sai da proporção da carta (488 x 680). */
const LARGURA = 252
const ALTURA = Math.round((LARGURA * 680) / 488)
/** Distância entre a espiada e o que está sob o mouse, e da borda da janela. */
const FOLGA = 14
const MARGEM = 8
/** A primeira espera: passar o mouse por cima a caminho de outro lugar não acende nada. */
const ESPERA_MS = 220
/** Depois de uma espiada, a seguinte que chega dentro disto abre na hora, sem animar. */
const EM_SEQUENCIA_MS = 350

export interface EspiadaDaCartaProps {
  /** Desligada quando a aba Carta já mostra a carta, ou com uma janela aberta. */
  ligada: boolean
}

/**
 * A carta inteira ao lado do que está sob o mouse: catálogo, baralho e
 * EDHREC. Quem quer ser espiado marca o elemento com `data-espiar="<url da
 * imagem>"`; a espiada lê o DOM e não muda estado do React, então passar o
 * mouse por cem cartas não re-renderiza nada.
 *
 * Existe porque a coluna da direita deixou de mostrar a carta sempre (abas
 * Análise / EDHREC / Carta, 04/12/2026): sem ela, quem está na Análise
 * perdia a carta sob o mouse. Tooltip comum piscaria a cada linha; por isso
 * a primeira espera 220 ms e as seguintes, em sequência, abrem na hora e sem
 * animação — o padrão de tooltip que não cansa.
 *
 * Só mouse: no toque o "hover" é o próprio toque, e a carta abriria por cima
 * do dedo. Pelo teclado, o foco visível mostra na hora.
 */
export function EspiadaDaCarta({ ligada }: EspiadaDaCartaProps): ReactElement {
  const raizRef = useRef<HTMLDivElement | null>(null)

  useEffect(() => {
    const raiz = raizRef.current
    const imagem = raiz?.querySelector('img') ?? null
    if (!ligada || raiz === null || imagem === null) return

    let timer = 0
    let aberta = false
    let fechouEm = 0
    let alvo: Element | null = null
    // Carta recém-clicada: não espia de novo até o mouse sair dela.
    let suprimida: Element | null = null

    const esconder = (): void => {
      window.clearTimeout(timer)
      if (aberta) fechouEm = performance.now()
      aberta = false
      alvo = null
      raiz.removeAttribute('data-aberta')
    }

    const mostrar = (origem: Element, instantanea: boolean): void => {
      const src = origem.getAttribute('data-espiar')
      if (src === null || src === '' || !origem.isConnected) return
      if (imagem.getAttribute('src') !== src) imagem.setAttribute('src', src)
      // Enquanto a imagem nova não chega, o navegador continua pintando a
      // anterior: a espiada mostraria OUTRA carta (visto no print de 04/12).
      raiz.toggleAttribute('data-carregando', !imagem.complete)
      const caixa = origem.getBoundingClientRect()
      let x = caixa.right + FOLGA
      let lado = 'left'
      if (x + LARGURA > window.innerWidth - MARGEM) {
        x = caixa.left - FOLGA - LARGURA
        lado = 'right'
      }
      x = Math.max(MARGEM, x)
      const y = Math.max(MARGEM, Math.min(caixa.top + caixa.height / 2 - ALTURA / 2, window.innerHeight - ALTURA - MARGEM))
      // Posição seca (não anima): só a entrada anima, por `transform` e opacidade.
      raiz.style.left = `${Math.round(x)}px`
      raiz.style.top = `${Math.round(y)}px`
      // A espiada cresce do lado de onde veio, não do centro.
      raiz.style.transformOrigin = `${lado} center`
      raiz.toggleAttribute('data-instantanea', instantanea)
      raiz.setAttribute('data-aberta', '')
      aberta = true
    }

    const aoPassar = (evento: PointerEvent): void => {
      if (evento.pointerType !== 'mouse' || !(evento.target instanceof Element)) return
      const el = evento.target.closest('[data-espiar]')
      if (el === null || el === alvo || el === suprimida) return
      alvo = el
      window.clearTimeout(timer)
      const emSequencia = aberta || performance.now() - fechouEm < EM_SEQUENCIA_MS
      if (emSequencia) mostrar(el, true)
      else timer = window.setTimeout(() => mostrar(el, false), ESPERA_MS)
    }

    const aoSair = (evento: PointerEvent): void => {
      if (!(evento.target instanceof Element)) return
      const de = evento.target.closest('[data-espiar]')
      if (de === null) return
      const para = evento.relatedTarget instanceof Element ? evento.relatedTarget.closest('[data-espiar]') : null
      if (para === de) return
      if (para !== suprimida) suprimida = null
      if (para === null) esconder()
    }

    // O clique abre outra coisa (detalhe, troca de arte) ou adiciona: a
    // espiada sai do caminho e não volta enquanto o mouse estiver na carta.
    const aoApertar = (evento: PointerEvent): void => {
      if (!(evento.target instanceof Element)) return
      suprimida = evento.target.closest('[data-espiar]')
      esconder()
    }

    const aoFocar = (evento: FocusEvent): void => {
      if (!(evento.target instanceof Element) || !evento.target.matches(':focus-visible')) return
      const el = evento.target.closest('[data-espiar]')
      if (el === null) return
      alvo = el
      mostrar(el, true)
    }

    const aoCarregar = (): void => raiz.removeAttribute('data-carregando')
    // Imagem que não existe: melhor nenhuma espiada que a moldura vazia.
    const aoFalhar = (): void => esconder()

    imagem.addEventListener('load', aoCarregar)
    imagem.addEventListener('error', aoFalhar)
    document.addEventListener('pointerover', aoPassar)
    document.addEventListener('pointerout', aoSair)
    document.addEventListener('pointerdown', aoApertar, true)
    document.addEventListener('focusin', aoFocar)
    document.addEventListener('focusout', esconder)
    // Rolar tira a carta de baixo do lugar: a espiada ficaria apontando o nada.
    document.addEventListener('scroll', esconder, true)
    document.addEventListener('dragstart', esconder, true)
    return () => {
      imagem.removeEventListener('load', aoCarregar)
      imagem.removeEventListener('error', aoFalhar)
      document.removeEventListener('pointerover', aoPassar)
      document.removeEventListener('pointerout', aoSair)
      document.removeEventListener('pointerdown', aoApertar, true)
      document.removeEventListener('focusin', aoFocar)
      document.removeEventListener('focusout', esconder)
      document.removeEventListener('scroll', esconder, true)
      document.removeEventListener('dragstart', esconder, true)
      esconder()
    }
  }, [ligada])

  return (
    <div ref={raizRef} className="editor-espiada" aria-hidden="true">
      <img alt="" decoding="async" />
    </div>
  )
}
