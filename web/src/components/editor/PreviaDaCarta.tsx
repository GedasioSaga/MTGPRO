import type { ReactElement } from 'react'
import type { CardSummary } from '../../net/api'
import { ManaCost } from '../card/ManaCost'
import type { CartaCatalogo } from './deckModel'

/**
 * O mínimo que a prévia precisa saber.
 *
 * Existe porque as duas listas do editor guardam formas diferentes da mesma
 * carta — a busca tem `CardSummary` (nomes em inglês, direto do fio) e o
 * baralho tem `CartaCatalogo` (nomes em português, com quantidade e arte
 * escolhida). Fazer a prévia depender de uma delas obrigaria a outra a
 * converter para um formato que ela não usa.
 */
export interface CartaDaPrevia {
  nome: string
  manaCost: string
  typeLine: string
  oracleText: string
  imageNormal: string | null
  playable: boolean
  unsupportedReason: string | null
}

export function deResumo(c: CardSummary): CartaDaPrevia {
  return {
    nome: c.name,
    manaCost: c.manaCost,
    typeLine: c.typeLine,
    oracleText: c.oracleText,
    imageNormal: c.imageNormal,
    playable: c.playable,
    unsupportedReason: c.unsupportedReason,
  }
}

export function deCatalogo(c: CartaCatalogo): CartaDaPrevia {
  return {
    nome: c.nome,
    manaCost: c.manaCost,
    typeLine: c.typeLine,
    oracleText: c.oracleText,
    imageNormal: c.imageNormal,
    playable: c.playable,
    unsupportedReason: c.unsupportedReason,
  }
}

export interface PreviaDaCartaProps {
  /** Carta sob o cursor ou sob o foco. `null` deixa o slot em repouso. */
  carta: CartaDaPrevia | null
}

/**
 * A carta sob o cursor, grande e legível, na coluna da direita.
 *
 * # Por que aqui e não num tooltip
 *
 * Numa lista de 30 linhas o flutuante pisca a cada linha atravessada e tapa
 * justamente as vizinhas que o jogador está comparando — que é a única razão de
 * ele estar passando o mouse por elas. Slot fixo não pisca, não tapa nada, e o
 * olho aprende o lugar uma vez. É a divisão que o MTGO usa.
 *
 * # Por que não custa requisição
 *
 * `imageNormal` e `oracleText` já vêm em `CardSummary`, na mesma resposta que
 * desenhou a lista. Passar o mouse não fala com o servidor — o que importa numa
 * lista que o jogador varre a dezenas de linhas por minuto.
 *
 * O slot **reserva a altura mesmo vazio**: sem isso, a coluna inteira saltaria a
 * cada vez que o ponteiro entra e sai da lista, e o painel de análise embaixo
 * viraria alvo móvel.
 */
export function PreviaDaCarta({ carta }: PreviaDaCartaProps): ReactElement {
  return (
    <section className="editor-previa" aria-label="Prévia da carta" aria-live="polite">
      {carta === null ? (
        <p className="editor-previa-repouso">
          Passe o mouse por uma carta para ver o texto dela. Clique para abrir em detalhe.
        </p>
      ) : (
        <>
          {carta.imageNormal !== null ? (
            <img
              src={carta.imageNormal}
              alt={`Carta ${carta.nome}`}
              loading="lazy"
              className="editor-previa-carta"
            />
          ) : (
            // Carta curada em Lua não tem impressão no Scryfall, então não há
            // imagem — e é justamente ela que mais precisa do texto à mostra.
            <div className="editor-previa-sem-arte">
              <div className="flex items-baseline gap-2">
                <span className="text-[13px] font-semibold text-ink-strong">{carta.nome}</span>
                <ManaCost cost={carta.manaCost} size="13px" className="shrink-0" />
              </div>
              <p className="text-[11px] text-ink-faint">{carta.typeLine}</p>
            </div>
          )}

          {carta.oracleText.trim().length > 0 ? (
            <p className="editor-previa-texto">{carta.oracleText}</p>
          ) : null}

          {carta.playable ? null : (
            <p className="editor-previa-aviso">
              Sem regras compiladas
              {carta.unsupportedReason === null ? '' : `: ${carta.unsupportedReason}`}
            </p>
          )}
        </>
      )}
    </section>
  )
}
