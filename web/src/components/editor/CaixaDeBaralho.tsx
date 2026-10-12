import { useId } from 'react'
import type { ReactElement } from 'react'
import { Pilula } from '../../design/moderno'
import { ManaSymbol } from '../card/ManaCost'
import { parseManaCost } from '../card/cardVisuals'
import { arteDaCapa, entradaDeCapa } from './capaDoBaralho'
import type { Baralho } from './deckModel'
import { identidadeDoBaralho, tamanhoDoDeck } from './deckModel'
import { IconeEstrela } from './icones'
import './caixaDeBaralho.css'

const NOME_DA_COR: Readonly<Record<string, string>> = {
  W: 'branco',
  U: 'azul',
  B: 'preto',
  R: 'vermelho',
  G: 'verde',
}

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
 * Um baralho salvo, desenhado como a caixa de deck de verdade: corpo de metal
 * escuro, tampa por cima com o nome gravado e uma janela recortada mostrando a
 * arte da capa. A identidade de cor sobe pela lateral em símbolos oficiais de
 * mana — é a primeira pergunta de quem procura um deck ("qual é o azul?").
 *
 * Tudo é CSS sobre a arte do Scryfall: nada de imagem de caixa no repositório.
 *
 * Os controles são irmãos, não filhos, do botão de abrir: ele cobre a caixa
 * inteira por baixo deles (o "link esticado"), e assim Enter na estrela nunca
 * abre o baralho por engano — o defeito do tile antigo, que era um `div`
 * clicável com botões dentro.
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
  const arte = arteDaCapa(capa)
  const identidade = identidadeDoBaralho(baralho)
  const simbolos = parseManaCost(identidade.length === 0 ? '{C}' : identidade.map((c) => `{${c}}`).join(''))
  const rotuloDasCores =
    identidade.length === 0 ? 'incolor' : identidade.map((c) => NOME_DA_COR[c] ?? c).join(', ')
  const favorito = baralho.favorito === true
  const tamanho = tamanhoDoDeck(baralho)

  return (
    <article className="caixa" aria-labelledby={nomeId} data-aberto={aberto ? '' : undefined}>
      <div className="caixa__caixa">
        <div className="caixa__tampa">
          <h3 id={nomeId} className="caixa__nome">
            {baralho.nome}
          </h3>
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
        </div>

        <div className="caixa__corpo">
          <div
            className="caixa__janela"
            style={arte !== null ? { backgroundImage: `url(${arte})` } : undefined}
            title={capa === null ? undefined : `Capa: ${capa.carta.nome}`}
          >
            {arte === null ? (
              <span className="caixa__inicial" aria-hidden="true">
                {baralho.nome.slice(0, 1).toUpperCase()}
              </span>
            ) : null}
            {aberto ? (
              <Pilula tom="ciano" className="caixa__selo">
                aberto
              </Pilula>
            ) : null}
          </div>

          <span className="caixa__cores" role="img" aria-label={`Identidade de cor: ${rotuloDasCores}`}>
            {simbolos.map((token, i) => (
              <ManaSymbol key={`${token.kind}-${i}`} token={token} />
            ))}
          </span>

          <p className="caixa__meta">
            {baralho.formato} · {tamanho} {tamanho === 1 ? 'carta' : 'cartas'}
          </p>
        </div>

        {/* Por baixo da estrela, por cima do resto: a caixa inteira abre. */}
        <button
          type="button"
          onClick={onAbrir}
          className="caixa__abrir"
          aria-label={`Abrir ${baralho.nome} no editor${aberto ? ' (já aberto)' : ''}`}
        />
      </div>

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
    </article>
  )
}
