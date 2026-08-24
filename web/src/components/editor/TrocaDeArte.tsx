import { useEffect } from 'react'
import type { ReactElement } from 'react'
import { GaleriaDeImpressoes } from '../card/GaleriaDeImpressoes'
import type { EntradaDeck } from './deckModel'

export interface TrocaDeArteProps {
  entrada: EntradaDeck
  onEscolher: (printingId: string | null, imagem: string | null) => void
  onFechar: () => void
}

/**
 * A galeria de impressões da carta, dentro do editor.
 *
 * A escolha é puramente visual: `printing_id` fica na entrada do deck e **não**
 * entra na identidade da carta. Duas artes do mesmo Lightning Bolt continuam
 * sendo uma carta na regra de 4 cópias e no singleton do Commander — é a
 * decisão que `docs/DECK_EDITOR.md` fixa como regra dura desta feature, e o
 * motor nunca vê impressão nenhuma.
 *
 * É a **mesma** galeria do `CardModal`, não uma segunda: índice de coleções,
 * filtro e contagem honesta ("60 de 948") vêm de `GaleriaDeImpressoes`. Duas
 * galerias da mesma carta com capacidades diferentes no mesmo aplicativo é o
 * defeito que esta tela já teve — ela via só as 60 mais recentes, sem índice,
 * porque chamava a busca sem recorte de coleção.
 */
export function TrocaDeArte({ entrada, onEscolher, onFechar }: TrocaDeArteProps): ReactElement {
  useEffect(() => {
    function aoTeclar(evento: KeyboardEvent): void {
      if (evento.key !== 'Escape') return
      evento.preventDefault()
      evento.stopPropagation()
      onFechar()
    }
    window.addEventListener('keydown', aoTeclar, true)
    return () => window.removeEventListener('keydown', aoTeclar, true)
  }, [onFechar])

  return (
    <div
      className="editor-sobreposicao"
      role="dialog"
      aria-modal="true"
      aria-label={`Artes de ${entrada.carta.nome}`}
    >
      <div className="editor-painel">
        <header className="flex items-center gap-3 border-b border-edge-hair px-5 py-3">
          <h2 className="caps text-[13px] tracking-wide-caps text-ink-strong">
            {entrada.carta.nome}
          </h2>
          <button
            type="button"
            onClick={onFechar}
            className="metal-plate caps ml-auto cursor-pointer rounded-md px-4 py-2 text-[11px] text-ink hover:brightness-125"
          >
            Fechar
          </button>
        </header>

        {/* Coluna que cede altura em vez de rolar: quem rola é a grade da
            galeria, senão o índice de coleções sai da tela justo quando é ele
            que está sendo usado para navegar. */}
        <div className="flex min-h-0 flex-1 flex-col gap-3 px-5 py-4">
          <p className="text-[11.5px] text-ink-faint">
            Trocar a arte não troca a carta: as cópias continuam contando como uma só.
          </p>

          <GaleriaDeImpressoes
            oracleId={entrada.carta.oracleId}
            nome={entrada.carta.nome}
            selecionadaId={entrada.printingId}
            variante="painel"
            opcaoPadrao={{
              rotulo: 'arte padrão',
              onEscolher: () => onEscolher(null, null),
            }}
            onEscolher={(impressao) => onEscolher(impressao.printingId, impressao.imageNormal)}
          />
        </div>
      </div>
    </div>
  )
}
