import { useEffect, useState } from 'react'
import type { ReactElement } from 'react'
import { CartaVitrine } from '../../design/moderno'
import type { Printing } from '../../net/api'
import { AmostraDeFoil, CamadaFoil } from '../card/CamadaFoil'
import { GaleriaDeImpressoes } from '../card/GaleriaDeImpressoes'
import { SeletorDeAcabamento } from '../card/SeletorDeAcabamento'
import {
  acabamentoAoTrocarDeImpressao,
  opcaoDoAcabamento,
  opcoesDeAcabamento,
} from '../card/acabamento'
import type { Acabamento } from '../card/acabamento'
import { CabecalhoDoModal, ModalVidro } from './ModalVidro'
import type { EntradaDeck } from './deckModel'

/** Largura da carta escolhida, em px: abaixo do nativo de 488, nunca ampliada. */
const LARGURA_DA_CARTA = 232

export interface TrocaDeArteProps {
  entrada: EntradaDeck
  /** Nova impressão, já com o acabamento que ela leva (ou `null` = arte padrão). */
  onEscolher: (printingId: string | null, imagem: string | null, acabamento: Acabamento | null) => void
  /** Só o acabamento mudou; a impressão continua a mesma. */
  onEscolherAcabamento: (acabamento: Acabamento | null) => void
  onFechar: () => void
}

/**
 * A galeria de impressões da carta e o acabamento, dentro do editor.
 *
 * A escolha é puramente visual: `printing_id` e acabamento ficam na entrada do
 * deck e **não** entram na identidade da carta. Duas artes do mesmo Lightning
 * Bolt continuam sendo uma carta na regra de 4 cópias e no singleton do
 * Commander — é a decisão que `docs/DECK_EDITOR.md` fixa como regra dura desta
 * feature, e o motor nunca vê impressão nem acabamento.
 *
 * É a **mesma** galeria do `CardModal`, não uma segunda: índice de coleções,
 * filtro e contagem honesta ("60 de 948") vêm de `GaleriaDeImpressoes`.
 *
 * Escolher a impressão grava na hora e NÃO fecha: o acabamento depende da
 * impressão (o galaxy foil existe numa, não na outra), então ele só pode ser
 * escolhido depois. A coluna da esquerda mostra a carta como vai ficar no
 * baralho e na mesa, com o brilho seguindo o ponteiro. Fecha no "Fechar" ou
 * no Esc; nada se perde, porque cada clique já gravou.
 */
export function TrocaDeArte({ entrada, onEscolher, onEscolherAcabamento, onFechar }: TrocaDeArteProps): ReactElement {
  // Estado local porque a `entrada` recebida é a da abertura: depois do
  // primeiro clique ela envelhece, e a galeria destacaria a arte antiga.
  const [printingId, setPrintingId] = useState(entrada.printingId)
  const [imagem, setImagem] = useState(entrada.imagemEscolhida)
  const [acabamento, setAcabamento] = useState<Acabamento | null>(entrada.acabamento ?? null)
  /** O objeto da impressão em destaque na galeria — é ele que sabe os acabamentos. */
  const [destaque, setDestaque] = useState<Printing | null>(null)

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

  function escolherImpressao(impressao: Printing): void {
    const novo = acabamentoAoTrocarDeImpressao(
      acabamento,
      opcoesDeAcabamento(impressao.finishes, impressao.promoTypes),
    )
    setPrintingId(impressao.printingId)
    setImagem(impressao.imageNormal)
    setAcabamento(novo)
    onEscolher(impressao.printingId, impressao.imageNormal, novo)
  }

  function voltarAoPadrao(): void {
    setPrintingId(null)
    setImagem(null)
    setAcabamento(null)
    onEscolher(null, null, null)
  }

  function escolherAcabamento(proximo: Acabamento | null): void {
    setAcabamento(proximo)
    onEscolherAcabamento(proximo)
  }

  const imagemDaCarta = imagem ?? entrada.carta.imageNormal
  const impressao = destaque !== null && destaque.printingId === printingId ? destaque : null

  return (
    <ModalVidro rotulo={`Arte e acabamento de ${entrada.carta.nome}`} largura="larga">
      <CabecalhoDoModal
        titulo={
          <div className="editor-modal__titulos">
            <h2 className="editor-modal__titulo">{entrada.carta.nome}</h2>
            <p className="editor-modal__apoio">
              Arte e acabamento são só aparência: as cópias continuam contando como uma carta só.
            </p>
          </div>
        }
        onFechar={onFechar}
      />

      <div className="editor-modal__corpo troca-arte">
        <section className="troca-arte__escolhida" aria-label="Como a carta fica no baralho">
          <div className="troca-arte__carta">
            {imagemDaCarta !== null ? (
              <CartaVitrine
                // Trocar de impressão é outra carta: a mola recomeça do centro.
                key={imagemDaCarta}
                src={imagemDaCarta}
                alt={entrada.carta.nome}
                largura={LARGURA_DA_CARTA}
                carregamento="eager"
                grausMax={7}
                className={acabamento !== null ? 'foil-gatilho' : undefined}
                renderCamada={(luz) => (
                  <CamadaFoil acabamento={acabamento} contexto="ponteiro" transformDaLuz={luz} />
                )}
              />
            ) : (
              <div className="troca-arte__sem-arte">{entrada.carta.nome}</div>
            )}
          </div>

          <div className="troca-arte__acabamento">
            <h3 className="mod-rotulo troca-arte__rotulo">Acabamento</h3>
            <PainelDeAcabamento
              printingId={printingId}
              impressao={impressao}
              acabamento={acabamento}
              onEscolher={escolherAcabamento}
            />
          </div>
        </section>

        {/* Coluna que cede altura em vez de rolar: quem rola é a grade da
            galeria, senão o índice de coleções sai da tela justo quando é ele
            que está sendo usado para navegar. */}
        <GaleriaDeImpressoes
          oracleId={entrada.carta.oracleId}
          nome={entrada.carta.nome}
          selecionadaId={printingId}
          variante="painel"
          opcaoPadrao={{ rotulo: 'arte padrão', onEscolher: voltarAoPadrao }}
          onEscolher={escolherImpressao}
          onDestaque={setDestaque}
        />
      </div>
    </ModalVidro>
  )
}

interface PainelDeAcabamentoProps {
  printingId: string | null
  /** O objeto da impressão escolhida, quando a galeria o tem carregado. */
  impressao: Printing | null
  acabamento: Acabamento | null
  onEscolher: (acabamento: Acabamento | null) => void
}

/**
 * Os acabamentos da impressão escolhida, ou o motivo de não haver o que
 * escolher. Cada estado diz o que fazer em seguida — nenhum chip aparece sem
 * a impressão ter aquele acabamento de verdade.
 */
function PainelDeAcabamento({ printingId, impressao, acabamento, onEscolher }: PainelDeAcabamentoProps): ReactElement {
  if (printingId === null) {
    return (
      <p className="acabamentos-nota">
        A arte padrão não diz de que impressão é, então não dá para saber em que acabamentos ela
        saiu. Escolha uma impressão ao lado para ver os dela.
      </p>
    )
  }

  if (impressao === null) {
    const atual = opcaoDoAcabamento(acabamento)
    return (
      <p className="acabamentos-nota">
        <span className="troca-arte__atual">
          <AmostraDeFoil acabamento={acabamento} />
          {atual.rotulo}
        </span>{' '}
        — esta impressão não está entre as que a galeria mostra agora. Abra a coleção dela para
        trocar o acabamento.
      </p>
    )
  }

  const opcoes = opcoesDeAcabamento(impressao.finishes, impressao.promoTypes)
  if (opcoes === null) {
    return (
      <p className="acabamentos-nota">
        O catálogo ainda não sabe em que acabamentos esta impressão saiu. Rode{' '}
        <code>mtg-import printings</code> para carregar.
      </p>
    )
  }

  return (
    <>
      <SeletorDeAcabamento
        opcoes={opcoes}
        valor={acabamento}
        onEscolher={onEscolher}
        rotulo={`Acabamento de ${impressao.name}, ${impressao.setName || impressao.setCode}`}
      />
      <p className="acabamentos-nota">
        {opcoes.length === 1
          ? `Esta impressão só saiu em ${opcoes[0].rotulo.toLowerCase()}.`
          : 'Passe o mouse na carta para ver o brilho. Na partida ele fica parado e só se mexe sob o mouse.'}
      </p>
    </>
  )
}
