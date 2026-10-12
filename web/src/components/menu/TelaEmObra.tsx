import { useEffect, useRef } from 'react'
import type { ReactElement } from 'react'
import { Botao, Brasas, FundoAurora, estiloCascata } from '../../design/moderno'
import { SALA_ENCERRADA } from './menuItems'
import './menu.css'

/**
 * A despedida do navegador, que o `Sair` do menu não consegue cumprir sozinho.
 *
 * Era a sala compartilhada de tudo que ainda não existia; editor, profile e
 * configurações saíram daqui para telas próprias e sobrou este único destino,
 * que continua morando no vocabulário do menu — mesmo fundo vivo, mesma marca,
 * uma frase, um botão de volta.
 */

/** Céu diferente do menu: as duas telas não repetem as mesmas brasas. */
const SEMENTE_BRASAS = 23
const QUANTIDADE_BRASAS = 16
/** Uma tela de aviso pede o fundo mais calmo que o do menu. */
const INTENSIDADE_AURORA = 0.7

export interface TelaEmObraProps {
  onBack: () => void
}

export function TelaEmObra({ onBack }: TelaEmObraProps): ReactElement {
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
    <div className="mod-tela menu-tela menu-tela--sala">
      <FundoAurora intensidade={INTENSIDADE_AURORA} />
      <Brasas semente={SEMENTE_BRASAS} quantidade={QUANTIDADE_BRASAS} />

      <main className="menu-sala">
        <p className="mod-rotulo menu-sobrelinha mod-entrada" style={estiloCascata(0)}>
          MTGPRO
        </p>
        <h1 className="mod-titulo-tela menu-sala__titulo mod-entrada" style={estiloCascata(1)}>
          {room.title}
        </h1>
        <p className="menu-sala__texto mod-entrada" style={estiloCascata(2)}>
          {room.blurb}
        </p>
        {/* A cascata fica no invólucro: a animação de entrada segura o
            `transform` do próprio elemento e mataria o aperto do botão. */}
        <div className="menu-sala__voltar mod-entrada" style={estiloCascata(3)}>
          <Botao ref={backRef} variante="primario" tamanho="grande" onClick={onBack}>
            {room.back}
          </Botao>
        </div>
      </main>

      <footer className="menu-rodape mod-entrada" style={estiloCascata(4)}>
        <span className="menu-rodape__dica">Esc volta ao menu</span>
        <span className="menu-rodape__marca">MTGPRO · motor Rust</span>
      </footer>
    </div>
  )
}
