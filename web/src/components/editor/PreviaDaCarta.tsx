import { clsx } from 'clsx'
import { useLayoutEffect, useMemo, useRef, useState } from 'react'
import type { CSSProperties, ReactElement, RefObject } from 'react'
import { CartaVitrine, Pilula } from '../../design/moderno'
import { AmostraDeFoil, CamadaFoil } from '../card/CamadaFoil'
import { Card } from '../card/Card'
import { ManaCost } from '../card/ManaCost'
import { opcaoDoAcabamento } from '../card/acabamento'
import { TextoComSimbolos } from '../card/TextoComSimbolos'
import { toCardView } from '../hud/CardBrowser'
import type { CartaDaPrevia, GeometriaDaPrevia } from './editorVisual'
import {
  geometriaDaPrevia,
  linhaDeApoioDaPrevia,
  poderEResistencia,
  resumoDaPrevia,
} from './editorVisual'
import './previaDaCarta.css'

export interface PreviaDaCartaProps {
  /** Carta em foco. `null` só antes da primeira carta olhada. */
  carta: CartaDaPrevia | null
  className?: string
  style?: CSSProperties
}

interface Caixa {
  largura: number
  altura: number
}

type EstiloDaPrevia = CSSProperties & {
  '--previa-carta': string
  '--previa-altura': string
}

/**
 * A carta em foco, grande e legível, no alto da coluna da direita.
 *
 * # Por que aqui e não num tooltip
 *
 * Numa lista de 30 linhas o flutuante pisca a cada linha atravessada e tapa
 * justamente as vizinhas que o jogador está comparando — que é a única razão de
 * ele estar passando o mouse por elas. Slot fixo não pisca, não tapa nada, e o
 * olho aprende o lugar uma vez. É a divisão que o MTGO usa.
 *
 * # Arranjo e tamanho
 *
 * O painel é mais largo que alto, então a carta vai à esquerda com a altura
 * inteira e o texto ocupa a direita; só na coluna estreita do celular ela volta
 * a empilhar. Quem decide é `geometriaDaPrevia`, pela carta maior — nunca acima
 * do nativo de 488 px. A caixa tem tamanho fixo na coluna, então a carta não
 * muda de tamanho de uma linha para outra.
 *
 * # Movimento
 *
 * A prévia troca a cada linha atravessada, dezenas de vezes por minuto: a troca
 * é seca, sem entrada nem esmaecimento — animar ali só atrasaria a leitura. O
 * único movimento é o da `CartaVitrine` quando o ponteiro está SOBRE a carta
 * (inclinação por mola e reflexo), que só liga com mouse e some com movimento
 * reduzido.
 *
 * # Por que não custa requisição
 *
 * `imageNormal` e `oracleText` já vêm em `CardSummary`, na mesma resposta que
 * desenhou a lista. Passar o mouse não fala com o servidor.
 */
export function PreviaDaCarta({ carta, className, style }: PreviaDaCartaProps): ReactElement {
  const caixaRef = useRef<HTMLElement | null>(null)
  const [caixa, setCaixa] = useState<Caixa>({ largura: 0, altura: 0 })

  // Medida antes da pintura: a carta já nasce do tamanho certo, sem pulo.
  useLayoutEffect(() => {
    const no = caixaRef.current
    if (no === null) return
    const medir = (largura: number, altura: number): void => {
      setCaixa((atual) =>
        atual.largura === largura && atual.altura === altura ? atual : { largura, altura },
      )
    }
    medir(no.clientWidth, no.clientHeight)
    const observador = new ResizeObserver(() => medir(no.clientWidth, no.clientHeight))
    observador.observe(no)
    return () => observador.disconnect()
  }, [])

  const geometria = geometriaDaPrevia(caixa.largura, caixa.altura)
  const estilo: EstiloDaPrevia = {
    ...style,
    '--previa-carta': `${geometria.largura}px`,
    '--previa-altura': `${geometria.altura}px`,
  }

  return (
    <section
      ref={caixaRef}
      className={clsx('mod-vidro editor-painel editor-previa', className)}
      style={estilo}
      data-arranjo={geometria.arranjo}
      aria-label="Carta em foco"
      aria-live="polite"
    >
      {carta === null ? (
        <>
          <div className="editor-previa__carta">
            <div className="editor-previa__vaga" aria-hidden="true" />
          </div>
          <div className="editor-previa__texto editor-previa__texto--repouso">
            <p className="editor-previa__dica">
              Passe o mouse por uma carta para ver o texto dela. Clique para abrir em detalhe.
            </p>
          </div>
        </>
      ) : (
        <>
          <ImagemDaCarta carta={carta} geometria={geometria} />
          {/* `key`: a carta nova começa do topo do texto, não de onde a anterior foi rolada. */}
          <TextoDaCarta key={carta.oracleId ?? carta.nome} carta={carta} />
        </>
      )}
    </section>
  )
}

interface ImagemDaCartaProps {
  carta: CartaDaPrevia
  geometria: GeometriaDaPrevia
}

function ImagemDaCarta({ carta, geometria }: ImagemDaCartaProps): ReactElement {
  const celulaRef = useRef<HTMLDivElement | null>(null)
  const assentada = useImagemAssentada(celulaRef, carta.imageNormal)
  return (
    <div
      ref={celulaRef}
      className="editor-previa__carta"
      data-carregando={assentada ? undefined : ''}
    >
      {carta.imageNormal === null ? (
        <CartaDesenhada carta={carta} geometria={geometria} />
      ) : (
        <CartaVitrine
          src={carta.imageNormal}
          alt={carta.nome}
          largura={geometria.largura}
          carregamento="eager"
          grausMax={7}
          className={(carta.acabamento ?? null) !== null ? 'foil-gatilho' : undefined}
          renderCamada={(luz) => (
            <CamadaFoil acabamento={carta.acabamento} contexto="ponteiro" transformDaLuz={luz} />
          )}
        />
      )}
    </div>
  )
}

/**
 * `true` quando o `<img>` dentro de `raiz` já mostra `src` (ou já falhou e a
 * vitrine pôs o nome no lugar). `null` não tem imagem a esperar.
 *
 * Existe porque o navegador, ao trocar o `src`, continua pintando a imagem
 * ANTERIOR até a nova chegar: sem isto o texto da carta nova ficaria ao lado da
 * arte da carta velha. Imagem em cache já está completa na troca e responde
 * `true` antes da pintura — trocar entre cartas já vistas não escurece nada.
 */
function useImagemAssentada(raiz: RefObject<HTMLElement | null>, src: string | null): boolean {
  const [assentada, setAssentada] = useState<string | null>(null)

  useLayoutEffect(() => {
    const no = raiz.current
    if (no === null || src === null) return
    const img = no.querySelector('img')
    // Sem `<img>`, a vitrine já trocou a imagem quebrada pelo nome da carta.
    if (img === null || (img.complete && img.getAttribute('src') === src)) setAssentada(src)
    // `load` e `error` não sobem; na fase de captura o contêiner os vê.
    const aoAssentar = (evento: Event): void => {
      if (evento.target instanceof HTMLImageElement && evento.target.getAttribute('src') === src) {
        setAssentada(src)
      }
    }
    no.addEventListener('load', aoAssentar, true)
    no.addEventListener('error', aoAssentar, true)
    return () => {
      no.removeEventListener('load', aoAssentar, true)
      no.removeEventListener('error', aoAssentar, true)
    }
  }, [raiz, src])

  return src === null || assentada === src
}

/**
 * Carta curada em Lua não tem impressão no Scryfall: o motor de render a
 * desenha, como na grade do catálogo — nunca um buraco no lugar da carta.
 */
function CartaDesenhada({ carta, geometria }: ImagemDaCartaProps): ReactElement {
  const vista = useMemo(() => toCardView(resumoDaPrevia(carta), 0), [carta])
  return (
    <div
      className="editor-previa__desenhada"
      style={{ width: geometria.largura, height: geometria.altura }}
    >
      {/* `large` é o layout com texto e flavor; `fill` escala tudo para a vaga. */}
      <Card card={vista} size="large" fill detailOnHover={false} />
    </div>
  )
}

function TextoDaCarta({ carta }: { carta: CartaDaPrevia }): ReactElement {
  const apoio = linhaDeApoioDaPrevia(carta)
  const pt = poderEResistencia(carta)
  const acabamento = opcaoDoAcabamento(carta.acabamento ?? null)
  const temRegras = carta.oracleText.trim().length > 0

  return (
    <div className="editor-previa__texto">
      <header className="editor-previa__topo">
        <p className="editor-previa__nome">
          <span className="editor-previa__nome-texto">{carta.nome}</span>
          {carta.manaCost.length > 0 ? (
            <ManaCost cost={carta.manaCost} size="15px" className="editor-previa__custo" />
          ) : null}
        </p>
        {apoio.length > 0 ? <p className="editor-previa__apoio">{apoio}</p> : null}
      </header>

      {temRegras ? (
        <p className="editor-previa__regras">
          <TextoComSimbolos texto={carta.oracleText} />
        </p>
      ) : null}

      <footer className="editor-previa__rodape">
        <div className="editor-previa__estado">
          {carta.playable ? (
            <Pilula tom="sucesso" ponto>
              Jogável
            </Pilula>
          ) : (
            <Pilula ponto>Sem regras</Pilula>
          )}
          {acabamento.estilo !== null ? (
            <Pilula className="foil-gatilho editor-previa__acabamento">
              <AmostraDeFoil acabamento={carta.acabamento} />
              {acabamento.rotulo}
            </Pilula>
          ) : null}
          {pt !== null ? (
            <span className="mod-numero editor-previa__pt" aria-label={`Poder e resistência ${pt}`}>
              {pt}
            </span>
          ) : null}
        </div>
        {carta.playable ? null : (
          <p className="editor-previa__motivo">
            Motivo: {carta.unsupportedReason ?? 'texto não compilado'}
          </p>
        )}
      </footer>
    </div>
  )
}
