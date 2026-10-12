/**
 * Tela de fim de partida, por cima da mesa esmaecida.
 *
 * Aparece quando a store chega em `connection: 'done'` — o que só acontece
 * depois que a fila de eventos terminou de tocar (`matchStore.ts::
 * finalizeIfDone`), então o último golpe já foi visto quando ela entra.
 * O texto vem de `resumoDoFim.ts`; aqui moram só os botões e o teclado.
 *
 * "Ver a mesa" esconde o painel para olhar como o jogo terminou, e uma pílula
 * no rodapé traz o painel de volta.
 */
import { useCallback, useEffect, useId, useRef, useState } from 'react'
import type { ReactElement } from 'react'
import { useMatchStore } from '../../state/matchStore'
import { resumoDoFim } from './resumoDoFim'
import './fimDePartida.css'

/** Mesmo teto de `hud/MatchSetup.tsx`: a semente viaja como u32 com folga. */
const MAX_SEED = 0x7fffffff

export interface FimDePartidaProps {
  onVoltarAoMenu: () => void
}

export function FimDePartida({ onVoltarAoMenu }: FimDePartidaProps): ReactElement | null {
  const connection = useMatchStore((s) => s.connection)
  const outcome = useMatchStore((s) => s.outcome)
  const playerNames = useMatchStore((s) => s.playerNames)
  const jogadores = useMatchStore((s) => s.view?.players)
  const setup = useMatchStore((s) => s.setup)
  const turnos = useMatchStore((s) => s.turnsPlayed)
  const duracaoMs = useMatchStore((s) => s.durationMs)
  const start = useMatchStore((s) => s.start)
  const teardown = useMatchStore((s) => s.teardown)

  const [vendoMesa, setVendoMesa] = useState(false)
  const jogarRef = useRef<HTMLButtonElement | null>(null)
  const tituloId = useId()
  const encerrada = connection === 'done'

  // Partida nova sempre começa com o painel à vista na próxima vez.
  useEffect(() => {
    if (!encerrada) setVendoMesa(false)
  }, [encerrada])

  // Mesmos baralhos, embaralhamento novo: só a semente muda.
  const jogarDeNovo = useCallback(() => {
    if (setup === null) return
    start({ ...setup, seed: Math.floor(Math.random() * MAX_SEED) })
  }, [setup, start])

  useEffect(() => {
    if (!encerrada || vendoMesa) return
    jogarRef.current?.focus()
    function onKeyDown(event: KeyboardEvent): void {
      if (event.key === 'Escape') {
        event.preventDefault()
        onVoltarAoMenu()
        return
      }
      // Com o foco num botão, o Enter já é o clique dele — tratar aqui também
      // dispararia duas ações.
      if (event.key === 'Enter' && !(event.target instanceof HTMLButtonElement)) {
        event.preventDefault()
        jogarDeNovo()
      }
    }
    window.addEventListener('keydown', onKeyDown)
    return () => window.removeEventListener('keydown', onKeyDown)
  }, [encerrada, vendoMesa, jogarDeNovo, onVoltarAoMenu])

  if (!encerrada) return null

  if (vendoMesa) {
    return (
      <button type="button" className="fimPartida__pilula" onClick={() => setVendoMesa(false)}>
        Partida encerrada · <strong>Mostrar resultado</strong>
      </button>
    )
  }

  // `teardown` volta a store para `idle`, e o lobby (`MatchSetup`, que nunca
  // desmontou) reaparece com a mesa que estava montada.
  const trocarBaralho = (): void => teardown()

  const r = resumoDoFim({
    outcome,
    nomes: playerNames,
    jogadores: jogadores ?? [],
    assentoHumano: setup === null ? null : indiceOuNulo(setup.seats.findIndex((s) => s.human === true)),
    formato: setup?.format ?? '',
    turnos,
    duracaoMs,
  })

  return (
    <div className="fimPartida">
      <section className={`fimPartida__painel fimPartida__painel--${r.tom}`} role="dialog" aria-modal="true" aria-labelledby={tituloId}>
        <p className="fimPartida__sobre">Fim de partida · {r.rotuloFormato}</p>
        <h2 id={tituloId} className="fimPartida__titulo">
          {r.titulo}
        </h2>
        <p className="fimPartida__frase">{r.frase}</p>

        <dl className="fimPartida__numeros">
          {r.numeros.map((n) => (
            <div key={n.rotulo} className="fimPartida__numero">
              <dt>{n.rotulo}</dt>
              <dd>{n.valor}</dd>
            </div>
          ))}
        </dl>

        <div className="fimPartida__acoes">
          <button
            ref={jogarRef}
            type="button"
            className="fimPartida__botao fimPartida__botao--primario"
            onClick={jogarDeNovo}
            disabled={setup === null}
          >
            Jogar de novo
          </button>
          <div className="fimPartida__linha">
            <button type="button" className="fimPartida__botao" onClick={trocarBaralho}>
              Trocar baralho
            </button>
            <button type="button" className="fimPartida__botao" onClick={onVoltarAoMenu}>
              Menu
            </button>
          </div>
        </div>

        <div className="fimPartida__rodape">
          <button type="button" className="fimPartida__link" onClick={() => setVendoMesa(true)}>
            Ver a mesa
          </button>
          <span className="fimPartida__atalhos">Enter joga de novo · Esc vai ao menu</span>
        </div>
      </section>
    </div>
  )
}

function indiceOuNulo(indice: number): number | null {
  return indice < 0 ? null : indice
}
