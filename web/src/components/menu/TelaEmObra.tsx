import { useEffect, useRef } from 'react'
import { useReducedMotion } from 'motion/react'
import type { ReactElement } from 'react'
import { MenuBackdrop } from './MenuBackdrop'
import { SALA_ENCERRADA } from './menuItems'
import './menu.css'

/**
 * A despedida do navegador, que o `Sair` do menu não consegue cumprir sozinho.
 *
 * Era a sala compartilhada de tudo que ainda não existia; editor, profile e
 * configurações saíram daqui para telas próprias e sobrou este único destino,
 * que continua morando no vocabulário do menu — mesmo fundo, mesma marca, uma
 * frase, um botão de volta.
 */

export interface TelaEmObraProps {
  onBack: () => void
}

export function TelaEmObra({ onBack }: TelaEmObraProps): ReactElement {
  const reduced = useReducedMotion() === true
  const backRef = useRef<HTMLButtonElement | null>(null)
  const room = SALA_ENCERRADA

  // Sala sem foco é sala sem saída para quem usa teclado.
  useEffect(() => {
    backRef.current?.focus()
  }, [])

  useEffect(() => {
    function onKeyDown(event: globalThis.KeyboardEvent): void {
      if (event.key !== 'Escape') return
      event.preventDefault()
      onBack()
    }
    window.addEventListener('keydown', onKeyDown)
    return () => window.removeEventListener('keydown', onKeyDown)
  }, [onBack])

  return (
    <div className="menu-screen" data-entered="true" data-reduced={reduced}>
      <MenuBackdrop reduced={reduced} />

      {/* Mesma chapa e moldura do menu principal — ver menu.css. */}
      <span className="menu-plaque" aria-hidden="true" />
      <div className="menu-art-frame" aria-hidden="true">
        <span className="menu-art-frame__corner menu-art-frame__corner--tl" />
        <span className="menu-art-frame__corner menu-art-frame__corner--tr" />
        <span className="menu-art-frame__corner menu-art-frame__corner--bl" />
        <span className="menu-art-frame__credit glass">
          Nicol Bolas, Dragon-God · Raymond Swanland
        </span>
      </div>

      <div className="menu-column">
        <p className="menu-kicker">MTGPRO</p>
        <h1 className="menu-wordmark menu-wordmark--sala">{room.title}</h1>
        <span className="menu-ornament" aria-hidden="true">
          <span className="menu-ornament__rule rule-soft" />
          <span className="menu-ornament__gem" />
          <span className="menu-ornament__rule rule-soft" />
        </span>
        <p className="menu-sala__body">{room.blurb}</p>

        <button ref={backRef} type="button" className="menu-back" onClick={onBack}>
          <span className="menu-back__rail" aria-hidden="true" />
          {room.back}
        </button>
      </div>

      <footer className="menu-foot metal-plate">
        <span className="menu-foot__hint">Esc volta ao menu</span>
        <span className="menu-foot__mark">MTGPRO · motor Rust</span>
      </footer>
    </div>
  )
}
