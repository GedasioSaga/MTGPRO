/**
 * "Trocar baralho": um `<dialog>` nativo com a grade das caixas de deck, cada
 * uma um rádio. O `<dialog>` modal já prende o foco e fecha no `Escape`; aqui
 * fica o resto do padrão de rádio — só o escolhido entra no Tab e as setas
 * andam entre as caixas — e o clique fora, que também fecha.
 */
import { useEffect, useRef } from 'react'
import type { KeyboardEvent, ReactElement } from 'react'
import { Botao } from '../../design/moderno'
import { CaixaDeDeck } from '../ui/CaixaDeDeck'
import { arteDaCapa, entradaDeCapa } from '../editor/capaDoBaralho'
import type { Baralho } from '../editor/deckModel'
import { identidadeDoBaralho } from '../editor/deckModel'
import { plural } from './rodadaNaTela'

export interface TrocaDeBaralhoProps {
  aberto: boolean
  baralhos: readonly Baralho[]
  emTeste: string | null
  /** Rodadas guardadas por baralho (todas as versões). */
  rodadasDe: (id: string) => number
  onEscolher: (id: string) => void
  onFechar: () => void
}

const SETAS = ['ArrowRight', 'ArrowLeft', 'ArrowDown', 'ArrowUp']

export function TrocaDeBaralho({ aberto, baralhos, emTeste, rodadasDe, onEscolher, onFechar }: TrocaDeBaralhoProps): ReactElement {
  const ref = useRef<HTMLDialogElement>(null)

  useEffect(() => {
    const dlg = ref.current
    if (dlg === null) return
    if (aberto && !dlg.open) {
      dlg.showModal()
      dlg.querySelector<HTMLElement>('[aria-checked="true"]')?.focus()
    } else if (!aberto && dlg.open) {
      dlg.close()
    }
  }, [aberto])

  const aoTeclar = (e: KeyboardEvent<HTMLDivElement>): void => {
    if (!SETAS.includes(e.key)) return
    const itens = Array.from(e.currentTarget.querySelectorAll<HTMLElement>('[role="radio"]'))
    const i = itens.indexOf(document.activeElement as HTMLElement)
    if (i < 0) return
    e.preventDefault()
    const passo = e.key === 'ArrowRight' || e.key === 'ArrowDown' ? 1 : -1
    itens[(i + passo + itens.length) % itens.length].focus()
  }

  return (
    <dialog
      ref={ref}
      className="lab-dialogo"
      aria-labelledby="lab-dlg-titulo"
      onClose={onFechar}
      onClick={(e) => {
        if (e.target === e.currentTarget) onFechar()
      }}
    >
      <div className="lab-dialogo__corpo">
        <div>
          <h2 className="lab-cabeca__titulo" id="lab-dlg-titulo">Trocar baralho</h2>
          <p className="lab-nota">Cada baralho guarda as próprias rodadas, separadas por versão.</p>
        </div>
        <div className="lab-dialogo__grade" role="radiogroup" aria-labelledby="lab-dlg-titulo" onKeyDown={aoTeclar}>
          {aberto
            ? baralhos.map((b) => {
                const escolhido = b.id === emTeste
                const n = rodadasDe(b.id)
                const rodadas = n === 0 ? 'nenhuma rodada' : `${n} ${plural(n, 'rodada', 'rodadas')}`
                const capa = entradaDeCapa(b)
                return (
                  <CaixaDeDeck
                    key={b.id}
                    elemento="div"
                    nomeComoTitulo={false}
                    nome={b.nome}
                    arte={arteDaCapa(capa)}
                    dicaDaArte={capa === null ? undefined : `Capa: ${capa.carta.nome}`}
                    cores={identidadeDoBaralho(b)}
                    realce={escolhido}
                    selo="em teste"
                    meta={
                      <>
                        <span className="caixa__linha caixa__linha--forte">{b.comandante?.carta.nome ?? ''}</span>
                        <span className="caixa__linha">{rodadas}</span>
                      </>
                    }
                    acao={
                      <button
                        type="button"
                        className="caixa__acao"
                        role="radio"
                        aria-checked={escolhido}
                        tabIndex={escolhido ? 0 : -1}
                        aria-label={`${b.nome}, ${rodadas}`}
                        onClick={() => onEscolher(b.id)}
                      />
                    }
                  />
                )
              })
            : null}
        </div>
        <div className="lab-dialogo__rodape">
          <Botao tamanho="compacto" onClick={onFechar}>
            Cancelar
          </Botao>
        </div>
      </div>
    </dialog>
  )
}
