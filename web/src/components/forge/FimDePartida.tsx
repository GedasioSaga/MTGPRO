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
 *
 * Usa a base moderna (`design/moderno`): botões, tipografia e a entrada em
 * cascata. Não é a hora da batalha — é o fim dela, uma vez por partida — então
 * pode ter a cascata de 50 ms entre as linhas que a mesa não tem.
 */
import { clsx } from 'clsx'
import { useCallback, useEffect, useId, useRef, useState } from 'react'
import type { ReactElement } from 'react'
import { Botao, estiloCascata } from '../../design/moderno'
import { useMatchStore } from '../../state/matchStore'
import { outcomeWinner } from '../../types/protocol'
import type { PlayerId } from '../../types/protocol'
import { ImagemDoRetrato } from '../avatar/Retrato'
import { chaveDoAssento } from '../avatar/retratos'
import { useComandanteDoAssento, useRetratoDoJogador } from '../avatar/useRetratoDoJogador'
import { portraitFor } from './field/avatarIdentity'
import { comandanteVistoDe } from './matchState'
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
      <button type="button" className="fimPartida__pilula mod-pressionavel mod-foco" onClick={() => setVendoMesa(false)}>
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

  // A ordem da cascata segue a leitura: rótulo, resultado, frase, números,
  // ações, rodapé. `estiloCascata` põe o `--i`; a classe `mod-entrada` (base)
  // faz o resto e, com movimento reduzido, vira só um fade curto.
  const numerosAntes = 4

  return (
    <div className="fimPartida mod-tela">
      <section className={`fimPartida__painel fimPartida__painel--${r.tom}`} role="dialog" aria-modal="true" aria-labelledby={tituloId}>
        <p className="fimPartida__sobre mod-rotulo mod-entrada" style={estiloCascata(0)}>
          Fim de partida · {r.rotuloFormato}
        </p>
        <h2 id={tituloId} className="fimPartida__titulo mod-entrada" style={estiloCascata(1)}>
          {r.titulo}
        </h2>
        <p className="fimPartida__frase mod-entrada" style={estiloCascata(2)}>
          {r.frase}
        </p>

        {/* Quem jogou, com o retrato de cada um: o vencedor em dourado. Lê
            `view.players`, não `playerNames` — na partida ao vivo do motor
            MTGPRO a lista de nomes chega vazia. */}
        {(jogadores ?? []).length > 0 ? (
          <ul className="fimPartida__jogadores mod-entrada" style={estiloCascata(3)} aria-label="Jogadores">
            {(jogadores ?? []).map((jogador) => (
              <JogadorDoFim
                key={jogador.id}
                id={jogador.id}
                nome={jogador.name || playerNames[jogador.id] || `Jogador ${jogador.id + 1}`}
                humano={setup?.seats[jogador.id]?.human === true}
                venceu={outcomeWinner(outcome) === jogador.id}
              />
            ))}
          </ul>
        ) : null}

        <dl className="fimPartida__numeros">
          {r.numeros.map((n, i) => (
            <div key={n.rotulo} className="fimPartida__numero mod-entrada" style={estiloCascata(numerosAntes + i)}>
              <dt>{n.rotulo}</dt>
              <dd className="mod-numero">{n.valor}</dd>
            </div>
          ))}
        </dl>

        <div className="fimPartida__acoes mod-entrada" style={estiloCascata(numerosAntes + r.numeros.length)}>
          <Botao
            ref={jogarRef}
            variante="primario"
            className="fimPartida__jogar"
            onClick={jogarDeNovo}
            disabled={setup === null}
          >
            Jogar de novo
          </Botao>
          <div className="fimPartida__linha">
            <Botao onClick={trocarBaralho}>Trocar baralho</Botao>
            <Botao onClick={onVoltarAoMenu}>Menu</Botao>
          </div>
        </div>

        <div className="fimPartida__rodape mod-entrada" style={estiloCascata(numerosAntes + r.numeros.length + 1)}>
          <Botao variante="fantasma" tamanho="compacto" className="fimPartida__verMesa" onClick={() => setVendoMesa(true)}>
            Ver a mesa
          </Botao>
          <span className="fimPartida__atalhos">Enter joga de novo · Esc vai ao menu</span>
        </div>
      </section>
    </div>
  )
}

function indiceOuNulo(indice: number): number | null {
  return indice < 0 ? null : indice
}

interface JogadorDoFimProps {
  id: PlayerId
  nome: string
  humano: boolean
  venceu: boolean
}

/**
 * Retrato (o mesmo da mesa: salvo, arte do comandante ou as iniciais), quem é
 * — "Você" ou "Jogador N", o mesmo nome do lobby e da frase acima — e o
 * baralho embaixo. Numa mesa de 4 com o mesmo baralho os nomes de baralho
 * cortados ficariam iguais ("Conclave of E…"); o nome da cadeira nunca fica.
 */
function JogadorDoFim({ id, nome, humano, venceu }: JogadorDoFimProps): ReactElement {
  const chave = chaveDoAssento(id, humano)
  // A memória da mesa (`matchState.ts`) só é zerada no `teardown`, depois desta tela.
  const comandante = useComandanteDoAssento(id, comandanteVistoDe(id))
  const retrato = useRetratoDoJogador(chave, comandante)
  const iniciais = portraitFor(nome)
  return (
    <li className={clsx('fimPartida__jogador', venceu && 'fimPartida__jogador--venceu')}>
      <span
        className="fimPartida__retrato"
        style={{ background: iniciais.gradient, color: iniciais.onColor }}
        aria-hidden="true"
      >
        <span className="fimPartida__iniciais">{iniciais.initials}</span>
        <ImagemDoRetrato retrato={retrato} />
      </span>
      <span className="fimPartida__quem">{humano ? 'Você' : `Jogador ${id + 1}`}</span>
      <span className="fimPartida__nome" title={nome}>
        {nome}
      </span>
      {venceu ? <span className="fimPartida__marca">venceu</span> : null}
    </li>
  )
}
