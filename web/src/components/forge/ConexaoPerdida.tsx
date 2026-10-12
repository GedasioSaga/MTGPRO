/**
 * A conexão com o motor caiu no meio da partida (`connection: 'lost'`).
 *
 * Antes não havia esta tela: o socket reconectava sozinho, reenviava o
 * `start`, e o servidor abria uma partida NOVA que se misturava com a
 * anterior na mesa (achado R1). Agora a queda depois de a partida começar é
 * final — o servidor encerra a mesa sem o socket — e a única saída honesta é
 * dizer isso e oferecer o menu.
 *
 * Mesma família visual do fim de partida (`fimDePartida.css`): painel sobre a
 * mesa esmaecida, entrada em transform/opacity abaixo de 300 ms. É raro, então
 * anima; não é comemoração, então sem número nem segundo botão. Tom de
 * derrota no título: a partida acabou, e não por escolha de quem jogava.
 */
import { useEffect, useId, useRef } from 'react'
import type { ReactElement } from 'react'
import { Botao, estiloCascata } from '../../design/moderno'
import './fimDePartida.css'

export interface ConexaoPerdidaProps {
  mensagem: string
  onVoltarAoMenu: () => void
}

export function ConexaoPerdida({ mensagem, onVoltarAoMenu }: ConexaoPerdidaProps): ReactElement {
  const tituloId = useId()
  const fraseId = useId()
  const voltarRef = useRef<HTMLButtonElement | null>(null)

  // O foco vai para a única ação; Enter nela já é o clique. `aria-modal`
  // também desliga os atalhos do prompt por baixo (`tecladoDoPrompt.ts`,
  // `SELETOR_CAMADA`), que senão responderiam uma pergunta morta.
  useEffect(() => {
    voltarRef.current?.focus()
    function onKeyDown(event: KeyboardEvent): void {
      if (event.key !== 'Escape') return
      event.preventDefault()
      onVoltarAoMenu()
    }
    window.addEventListener('keydown', onKeyDown)
    return () => window.removeEventListener('keydown', onKeyDown)
  }, [onVoltarAoMenu])

  return (
    <div className="fimPartida mod-tela">
      <section
        className="fimPartida__painel fimPartida__painel--derrota"
        role="alertdialog"
        aria-modal="true"
        aria-labelledby={tituloId}
        aria-describedby={fraseId}
      >
        <p className="fimPartida__sobre mod-rotulo mod-entrada" style={estiloCascata(0)}>
          Partida interrompida
        </p>
        <h2 id={tituloId} className="fimPartida__titulo mod-entrada" style={estiloCascata(1)}>
          Conexão perdida
        </h2>
        <p id={fraseId} className="fimPartida__frase mod-entrada" style={estiloCascata(2)}>
          {mensagem}
        </p>
        <div className="fimPartida__acoes mod-entrada" style={estiloCascata(3)}>
          <Botao ref={voltarRef} variante="primario" onClick={onVoltarAoMenu}>
            Voltar ao menu
          </Botao>
        </div>
      </section>
    </div>
  )
}
