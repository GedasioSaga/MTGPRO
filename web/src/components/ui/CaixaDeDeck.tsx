import { clsx } from 'clsx'
import type { ReactElement, ReactNode } from 'react'
import { ManaSymbol } from '../card/ManaCost'
import { parseManaCost } from '../card/cardVisuals'
import './caixaDeDeck.css'

const NOME_DA_COR: Readonly<Record<string, string>> = {
  W: 'branco',
  U: 'azul',
  B: 'preto',
  R: 'vermelho',
  G: 'verde',
}

export interface CaixaDeDeckProps {
  /** O nome gravado na tampa. */
  nome: string
  /** `id` do nome, para quem rotula a caixa por ele (`aria-labelledby`). */
  nomeId?: string
  /**
   * `h3` na grade do Editor, que é uma lista de baralhos com título próprio;
   * `false` quando quem nomeia a caixa para o leitor de tela é o controle
   * esticado (o rádio do lobby) — um título por opção só faria ruído na
   * navegação por títulos.
   */
  nomeComoTitulo?: boolean
  /** Arte da janela (o recorte do Scryfall), ou `null` para a inicial. */
  arte: string | null
  /** Dica da janela: "Capa: <carta>". */
  dicaDaArte?: string
  /** Identidade de cor em letras WUBRG; vazia é incolor. */
  cores: readonly string[]
  /** Aresta ciano na tampa: o baralho aberto no Editor, o escolhido no lobby. */
  realce?: boolean
  /** À direita do nome, na tampa (a estrela). */
  naTampa?: ReactNode
  /** Por cima da arte. Quem usa posiciona os próprios selos. */
  selos?: ReactNode
  /** A base do corpo: formato, contagem, comandante. */
  meta: ReactNode
  /** O controle que cobre a caixa inteira (abrir, escolher) — o "link esticado". */
  acao: ReactNode
  /** Fora da caixa, logo abaixo dela (Jogar, Apagar). */
  rodape?: ReactNode
  /** `article` na grade do Editor; `div` quando a caixa é uma opção de um grupo. */
  elemento?: 'article' | 'div'
  className?: string
}

/**
 * Um baralho desenhado como a caixa de deck de verdade: corpo de metal escuro,
 * tampa por cima com o nome gravado e uma janela recortada mostrando a arte da
 * capa. A identidade de cor sobe pela lateral em símbolos oficiais de mana — é
 * a primeira pergunta de quem procura um deck ("qual é o azul?").
 *
 * Só o desenho mora aqui. O que a caixa FAZ é de quem a usa: no Editor ela
 * abre o baralho e tem estrela, Jogar e Apagar (`editor/CaixaDeBaralho.tsx`);
 * no lobby ela é uma opção de rádio (`hud/GradeDeBaralhos.tsx`).
 *
 * Os controles da tampa e do rodapé são irmãos, não filhos, de `acao`: ela
 * cobre a caixa inteira por baixo deles, e assim Enter na estrela nunca aciona
 * a caixa por engano — o defeito do tile antigo, que era um `div` clicável com
 * botões dentro.
 *
 * Tudo é CSS sobre a arte do Scryfall: nada de imagem de caixa no repositório.
 */
export function CaixaDeDeck({
  nome,
  nomeId,
  nomeComoTitulo = true,
  arte,
  dicaDaArte,
  cores,
  realce = false,
  naTampa,
  selos,
  meta,
  acao,
  rodape,
  elemento = 'article',
  className,
}: CaixaDeDeckProps): ReactElement {
  const simbolos = parseManaCost(cores.length === 0 ? '{C}' : cores.map((c) => `{${c}}`).join(''))
  const rotuloDasCores = cores.length === 0 ? 'incolor' : cores.map((c) => NOME_DA_COR[c] ?? c).join(', ')
  const Raiz = elemento
  const Nome = nomeComoTitulo ? 'h3' : 'span'

  return (
    <Raiz
      className={clsx('caixa', className)}
      aria-labelledby={elemento === 'article' ? nomeId : undefined}
      data-realce={realce ? '' : undefined}
    >
      <div className="caixa__caixa">
        <div className="caixa__tampa">
          <Nome id={nomeId} className="caixa__nome">
            {nome}
          </Nome>
          {naTampa}
        </div>

        <div className="caixa__corpo">
          <div
            className="caixa__janela"
            style={arte !== null ? { backgroundImage: `url(${JSON.stringify(arte)})` } : undefined}
            title={dicaDaArte}
          >
            {arte === null ? (
              <span className="caixa__inicial" aria-hidden="true">
                {nome.slice(0, 1).toUpperCase()}
              </span>
            ) : null}
            {selos}
          </div>

          <span className="caixa__cores" role="img" aria-label={`Identidade de cor: ${rotuloDasCores}`}>
            {simbolos.map((token, i) => (
              <ManaSymbol key={`${token.kind}-${i}`} token={token} />
            ))}
          </span>

          <div className="caixa__meta">{meta}</div>
        </div>

        {/* Por baixo da estrela, por cima do resto: a caixa inteira responde. */}
        {acao}
      </div>

      {rodape}
    </Raiz>
  )
}
