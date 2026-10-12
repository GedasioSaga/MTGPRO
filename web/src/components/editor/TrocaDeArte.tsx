import { useEffect } from 'react'
import type { ReactElement } from 'react'
import { GaleriaDeImpressoes } from '../card/GaleriaDeImpressoes'
import { CabecalhoDoModal, ModalVidro } from './ModalVidro'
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
    <ModalVidro rotulo={`Artes de ${entrada.carta.nome}`}>
      <CabecalhoDoModal
        titulo={
          <div className="editor-modal__titulos">
            <h2 className="editor-modal__titulo">{entrada.carta.nome}</h2>
            <p className="editor-modal__apoio">
              Trocar a arte não troca a carta: as cópias continuam contando como uma só.
            </p>
          </div>
        }
        onFechar={onFechar}
      />

      {/* Coluna que cede altura em vez de rolar: quem rola é a grade da
          galeria, senão o índice de coleções sai da tela justo quando é ele
          que está sendo usado para navegar. */}
      <div className="editor-modal__corpo">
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
    </ModalVidro>
  )
}
