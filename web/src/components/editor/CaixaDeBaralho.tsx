import { useId } from 'react'
import type { ReactElement } from 'react'
import { Pilula } from '../../design/moderno'
import { CaixaDeDeck } from '../ui/CaixaDeDeck'
import { arteDaCapa, entradaDeCapa } from './capaDoBaralho'
import type { Baralho } from './deckModel'
import { identidadeDoBaralho, tamanhoDoDeck } from './deckModel'
import { IconeEstrela } from './icones'

export interface CaixaDeBaralhoProps {
  baralho: Baralho
  /** É o baralho aberto no editor agora. */
  aberto: boolean
  /** O primeiro clique em Apagar arma; o segundo apaga. */
  armadoParaApagar: boolean
  onAbrir: () => void
  onJogar: () => void
  onFavoritar: () => void
  onApagar: () => void
  onDesarmar: () => void
}

/**
 * Um baralho salvo na grade "Meus baralhos": a caixa de deck comum
 * (`ui/CaixaDeDeck.tsx`) com o que só o Editor faz com ela — a caixa inteira
 * abre o baralho, a estrela favorita, e embaixo Jogar e Apagar.
 */
export function CaixaDeBaralho({
  baralho,
  aberto,
  armadoParaApagar,
  onAbrir,
  onJogar,
  onFavoritar,
  onApagar,
  onDesarmar,
}: CaixaDeBaralhoProps): ReactElement {
  const nomeId = useId()
  const capa = entradaDeCapa(baralho)
  const favorito = baralho.favorito === true
  const tamanho = tamanhoDoDeck(baralho)

  return (
    <CaixaDeDeck
      nome={baralho.nome}
      nomeId={nomeId}
      arte={arteDaCapa(capa)}
      dicaDaArte={capa === null ? undefined : `Capa: ${capa.carta.nome}`}
      cores={identidadeDoBaralho(baralho)}
      realce={aberto}
      naTampa={
        <button
          type="button"
          aria-pressed={favorito}
          aria-label={favorito ? `Tirar ${baralho.nome} dos favoritos` : `Favoritar ${baralho.nome}`}
          title={favorito ? 'Favorito — vem primeiro na lista' : 'Favoritar'}
          onClick={onFavoritar}
          className="caixa__estrela mod-pressionavel"
        >
          <IconeEstrela cheia={favorito} />
        </button>
      }
      selos={
        aberto ? (
          <Pilula tom="ciano" className="caixa__selo">
            aberto
          </Pilula>
        ) : null
      }
      meta={`${baralho.formato} · ${tamanho} ${tamanho === 1 ? 'carta' : 'cartas'}`}
      acao={
        <button
          type="button"
          onClick={onAbrir}
          className="caixa__acao"
          aria-label={`Abrir ${baralho.nome} no editor${aberto ? ' (já aberto)' : ''}`}
        />
      }
      rodape={
        <div className="caixa__acoes">
          <button
            type="button"
            onClick={onJogar}
            className="caixa__jogar mod-pressionavel"
            aria-label={`Jogar com ${baralho.nome}`}
          >
            <svg viewBox="0 0 16 16" aria-hidden="true" focusable="false">
              <path d="M5 3.5v9l7.5-4.5z" fill="currentColor" />
            </svg>
            Jogar
          </button>
          <button
            type="button"
            onClick={onApagar}
            onBlur={onDesarmar}
            aria-label={armadoParaApagar ? `Confirmar exclusão de ${baralho.nome}` : `Apagar ${baralho.nome}`}
            data-armado={armadoParaApagar ? '' : undefined}
            className="caixa__apagar mod-pressionavel"
          >
            {armadoParaApagar ? 'Confirmar' : 'Apagar'}
          </button>
        </div>
      }
    />
  )
}
