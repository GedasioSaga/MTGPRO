/**
 * O menuzinho de desempate: a mesma carta tocando mais de uma opção sem alvo
 * que as distinga (dois caminhos de conjurar, duas habilidades). O cliente
 * nunca escolhe sozinho — abre a lista e o jogador decide.
 *
 * Desenhado na JANELA (portal no `body`), em posição calculada por
 * `posicaoDoMenu`, nunca dentro da carta:
 *
 * - no campo, dentro da vaga ele ficava preso no z-index da carta e a carta de
 *   baixo era pintada por cima (achado jogando, 11/10/2026);
 * - na mão, ele abria acima da carta e era cortado pelo `overflow: auto` da
 *   célula do dock — uma carta com duas opções ficava injogável (revisão R2,
 *   `hand/hand.css:86`).
 *
 * Um componente só para os dois lugares: a conta de posição, o reposicionar na
 * rolagem e o fechar no Esc eram iguais e já tinham começado a divergir.
 */

import { useEffect, useLayoutEffect, useRef, useState } from 'react'
import type { ReactElement, RefObject } from 'react'
import { createPortal } from 'react-dom'
import type { ChoiceOption } from '../../../types/protocol'
import { posicaoDoMenu } from './posicaoDoMenu'
import './play.css'

export interface MenuDeDesempateProps {
  /** A carta na tela: o menu abre colado nela. */
  ancora: RefObject<HTMLElement | null>
  /** Nome da carta, para o rótulo acessível do menu. */
  nome: string
  opcoes: readonly ChoiceOption[]
  onEscolher: (opcao: ChoiceOption) => void
  /** Esc ou clique fora. Clique na própria carta não fecha aqui: ela já alterna o menu. */
  onFechar: () => void
}

export function MenuDeDesempate({ ancora, nome, opcoes, onEscolher, onFechar }: MenuDeDesempateProps): ReactElement {
  const menuRef = useRef<HTMLDivElement | null>(null)
  const [pos, setPos] = useState<{ left: number; top: number } | null>(null)

  useLayoutEffect(() => {
    function posicionar(): void {
      const carta = ancora.current
      const menu = menuRef.current
      if (carta === null || menu === null) return
      setPos(
        posicaoDoMenu(
          carta.getBoundingClientRect(),
          { w: menu.offsetWidth, h: menu.offsetHeight },
          { w: window.innerWidth, h: window.innerHeight },
        ),
      )
    }
    posicionar()
    window.addEventListener('resize', posicionar)
    // `true`: campo e mão rolam por dentro, e rolagem de elemento não sobe
    // até a janela sem a fase de captura.
    window.addEventListener('scroll', posicionar, true)
    return () => {
      window.removeEventListener('resize', posicionar)
      window.removeEventListener('scroll', posicionar, true)
    }
  }, [ancora])

  // Foco no primeiro item: quem abriu pelo teclado (Enter na carta) escolhe
  // com Tab/Enter sem atravessar a mesa inteira até o fim do `body`. Só
  // depois da primeira medida: antes dela o menu está `visibility: hidden`, e
  // `focus()` num elemento escondido não faz nada (medido: o foco ficava na
  // carta).
  const medido = pos !== null
  useEffect(() => {
    if (!medido) return
    menuRef.current?.querySelector<HTMLElement>('[role="menuitem"]')?.focus({ preventScroll: true })
  }, [medido])

  useEffect(() => {
    function aoTeclar(event: KeyboardEvent): void {
      if (event.key === 'Escape') onFechar()
    }
    function aoApontar(event: PointerEvent): void {
      const alvo = event.target
      if (!(alvo instanceof Node)) return
      if (menuRef.current?.contains(alvo) === true || ancora.current?.contains(alvo) === true) return
      onFechar()
    }
    window.addEventListener('keydown', aoTeclar)
    window.addEventListener('pointerdown', aoApontar)
    return () => {
      window.removeEventListener('keydown', aoTeclar)
      window.removeEventListener('pointerdown', aoApontar)
    }
  }, [ancora, onFechar])

  return createPortal(
    <div
      ref={menuRef}
      className="forgePlayPicker"
      role="menu"
      aria-label={`Escolher ação para ${nome}`}
      // Camada por cima da mesa: com o menu aberto, Esc e Enter são dele, não
      // do prompt (`panels/tecladoDoPrompt.ts`).
      data-camada-aberta=""
      // Escondido até a primeira medida: o menu precisa existir para ter
      // tamanho, e a conta de posição precisa do tamanho.
      style={{ left: pos?.left ?? 0, top: pos?.top ?? 0, visibility: pos === null ? 'hidden' : undefined }}
    >
      {opcoes.map((opcao) => (
        <button
          key={opcao.index}
          type="button"
          role="menuitem"
          className="forgePlayPicker__item"
          onClick={() => onEscolher(opcao)}
        >
          {opcao.label}
        </button>
      ))}
    </div>,
    document.body,
  )
}
