/**
 * Você concedeu numa mesa de 3-4 e a partida continua entre os bots
 * (CR 104.3a/800.4a: quem concede sai, os outros seguem). Antes a tela saía
 * da mesa junto com o "Conceder", o socket fechava e a JVM do Forge morria
 * com a partida no meio. Agora a escolha é do jogador:
 *
 *  - "Assistir até o fim": a mesa fica, a partida anda sozinha até o
 *    `done`, e a tela de fim (`FimDePartida`) aparece como sempre;
 *  - "Voltar ao menu": aí sim fecha tudo — o socket fecha e o servidor mata a
 *    JVM (`forge/mesa.rs`, cliente que sai).
 *
 * Assistindo, uma pílula no rodapé diz o estado e mantém a saída à mão. Some
 * sozinha quando a partida acaba (a tela de fim assume).
 *
 * Movimento: a entrada do painel é a mesma da tela de fim (opacidade e um
 * passo curto, `@starting-style`), uma vez por partida.
 */
import { useEffect, useId, useRef, useState } from 'react'
import type { ReactElement } from 'react'
import { Botao } from '../../design/moderno'
import './saidaDaPartida.css'

export interface SaidaDaPartidaProps {
  /** Quantos jogadores seguem na mesa (os bots ainda vivos). */
  restantes: number
  onVoltarAoMenu: () => void
}

export function SaidaDaPartida({ restantes, onVoltarAoMenu }: SaidaDaPartidaProps): ReactElement {
  const [assistindo, setAssistindo] = useState(false)
  const assistirRef = useRef<HTMLButtonElement | null>(null)
  const tituloId = useId()

  useEffect(() => {
    if (assistindo) return
    assistirRef.current?.focus()
  }, [assistindo])

  if (assistindo) {
    return (
      <div className="saidaPartida__pilula" role="status">
        <span>
          Você saiu · <strong>assistindo até o fim</strong>
        </span>
        <Botao variante="fantasma" tamanho="compacto" onClick={onVoltarAoMenu}>
          Voltar ao menu
        </Botao>
      </div>
    )
  }

  return (
    <div className="saidaPartida mod-tela">
      <section className="saidaPartida__painel" role="dialog" aria-modal="true" aria-labelledby={tituloId}>
        <p className="saidaPartida__sobre mod-rotulo">Commander · você concedeu</p>
        <h2 id={tituloId} className="saidaPartida__titulo">
          Você saiu da partida
        </h2>
        <p className="saidaPartida__frase">
          Suas cartas deixam o jogo e os {restantes} jogadores que sobraram seguem até alguém vencer.
        </p>
        <div className="saidaPartida__acoes">
          <Botao ref={assistirRef} variante="primario" onClick={() => setAssistindo(true)}>
            Assistir até o fim
          </Botao>
          <Botao onClick={onVoltarAoMenu}>Voltar ao menu</Botao>
        </div>
      </section>
    </div>
  )
}
