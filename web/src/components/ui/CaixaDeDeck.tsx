import { clsx } from 'clsx'
import type { CSSProperties, ReactElement, ReactNode } from 'react'
import { ManaSymbol } from '../card/ManaCost'
import { parseManaCost } from '../card/cardVisuals'
import { nomeLongoNaLombada } from './lombada'
import { reguaDaCaixa } from './reguaDaCaixa'
import './caixaDeDeck.css'

const NOME_DA_COR: Readonly<Record<string, string>> = {
  W: 'branco',
  U: 'azul',
  B: 'preto',
  R: 'vermelho',
  G: 'verde',
}

/** A cor de cada fatia da faixa na emenda da tampa: os tokens de mana. */
const LETRA_DA_COR: Readonly<Record<string, string>> = { W: 'w', U: 'u', B: 'b', R: 'r', G: 'g' }

export interface CaixaDeDeckProps {
  /** O nome escrito em pé na lombada. */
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
  /** Arte da frente (o recorte do Scryfall), ou `null` para a inicial. */
  arte: string | null
  /** Dica da arte: "Capa: <carta>". */
  dicaDaArte?: string
  /** Identidade de cor em letras WUBRG; vazia é incolor. */
  cores: readonly string[]
  /**
   * A caixa em destaque — o baralho aberto no Editor, o escolhido no lobby: a
   * tampa fica aberta, com as cartas à mostra, e a caixa ganha o contorno ciano.
   */
  realce?: boolean
  /** O texto do selo que aparece com o `realce` ("escolhido", "aberto"). */
  selo?: string
  /** Fora do formato: continua escolhível, mas a caixa fala mais baixo. */
  fora?: boolean
  /** No canto direito da legenda, por cima do controle esticado (a estrela). */
  naLegenda?: ReactNode
  /** A legenda embaixo da caixa: comandante, contagem, formato. */
  meta: ReactNode
  /** `id` da legenda, para o controle esticado se descrever por ela. */
  metaId?: string
  /** O controle que cobre caixa e legenda (abrir, escolher) — o "link esticado". */
  acao: ReactNode
  /** Fora da peça, logo abaixo dela (Jogar, Apagar). */
  rodape?: ReactNode
  /** `article` na grade do Editor; `div` quando a caixa é uma opção de um grupo. */
  elemento?: 'article' | 'div'
  className?: string
}

/**
 * Um baralho desenhado como a caixa de deck de verdade, em 3/4: a frente com a
 * arte da capa, a lombada com o nome em pé e a tampa de quatro faces por cima,
 * que se abre no hover (16°) e fica aberta no destaque (40°), mostrando o topo
 * das cartas. A identidade de cor aparece duas vezes: em símbolos oficiais de
 * mana na frente — a primeira pergunta de quem procura um deck ("qual é o
 * azul?") — e na faixa da emenda, que é o que a tampa descobre primeiro.
 *
 * Só o desenho mora aqui. O que a caixa FAZ é de quem a usa: no Editor ela
 * abre o baralho e tem estrela, Jogar e Apagar (`editor/CaixaDeBaralho.tsx`);
 * no lobby ela é uma opção de rádio (`hud/GradeDeBaralhos.tsx`).
 *
 * A estrela e o rodapé são irmãos, não filhos, de `acao`: ela cobre caixa e
 * legenda por baixo deles, e assim Enter na estrela nunca aciona a caixa por
 * engano — o defeito do tile antigo, que era um `div` clicável com botões
 * dentro.
 *
 * Tudo é CSS sobre a arte do Scryfall: nada de imagem de caixa no repositório.
 * As faces 3D são desenho (`aria-hidden`); o que elas dizem — nome e cores —
 * chega ao leitor de tela pelo nome na lombada e pelo rótulo dos símbolos.
 */
export function CaixaDeDeck({
  nome,
  nomeId,
  nomeComoTitulo = true,
  arte,
  dicaDaArte,
  cores,
  realce = false,
  selo,
  fora = false,
  naLegenda,
  meta,
  metaId,
  acao,
  rodape,
  elemento = 'article',
  className,
}: CaixaDeDeckProps): ReactElement {
  const simbolos = parseManaCost(cores.length === 0 ? '{C}' : cores.map((c) => `{${c}}`).join(''))
  const rotuloDasCores = cores.length === 0 ? 'incolor' : cores.map((c) => NOME_DA_COR[c] ?? c).join(', ')
  const fatias = cores.length === 0 ? ['c'] : cores.map((c) => LETRA_DA_COR[c] ?? 'c')
  const Raiz = elemento
  const Nome = nomeComoTitulo ? 'h3' : 'span'
  // A mesma estampa vai na frente do corpo e na frente da tampa, alinhadas: a
  // emenda corta a arte, como na caixa impressa.
  const estiloDaArte: CSSProperties | undefined =
    arte !== null ? { backgroundImage: `url(${JSON.stringify(arte)})` } : undefined

  return (
    <Raiz
      ref={reguaDaCaixa}
      className={clsx('caixa', className)}
      aria-labelledby={elemento === 'article' ? nomeId : undefined}
      data-realce={realce ? '' : undefined}
      data-fora={fora ? '' : undefined}
      data-canto={naLegenda !== undefined && naLegenda !== null ? '' : undefined}
    >
      <div className="caixa__peca">
        <div className="caixa__cena" title={dicaDaArte}>
          <div className="caixa__chao" aria-hidden="true" />
          <div className="caixa__solido">
            <div className="caixa__face caixa__fundoInterno" aria-hidden="true" />
            <div className="caixa__face caixa__ladoInterno" aria-hidden="true" />
            <div className="caixa__face caixa__cartas" aria-hidden="true" />

            <div className="caixa__face caixa__frente caixa__grao">
              <div className="caixa__bandeja" aria-hidden="true">
                <span className="caixa__faixa">
                  {fatias.map((letra, i) => (
                    <span key={`${letra}-${i}`} style={{ backgroundColor: `var(--mod-mana-${letra})` }} />
                  ))}
                </span>
              </div>
              {arte !== null ? (
                <div className="caixa__arte" style={estiloDaArte} aria-hidden="true" />
              ) : (
                <span className="caixa__inicial" aria-hidden="true">
                  {nome.slice(0, 1).toUpperCase()}
                </span>
              )}
              <span className="caixa__cores" role="img" aria-label={`Identidade de cor: ${rotuloDasCores}`}>
                {simbolos.map((token, i) => (
                  <ManaSymbol key={`${token.kind}-${i}`} token={token} />
                ))}
              </span>
            </div>

            <div className="caixa__face caixa__lombada caixa__grao">
              <Nome id={nomeId} className="caixa__nome" data-longo={nomeLongoNaLombada(nome) ? '' : undefined}>
                {nome}
              </Nome>
            </div>

            <div className="caixa__tampa" aria-hidden="true">
              <div className="caixa__face caixa__tInterno" />
              <div className="caixa__face caixa__tTopo caixa__grao" />
              <div className="caixa__face caixa__tLado caixa__grao" />
              <div className="caixa__face caixa__tFrente caixa__grao">
                {arte !== null ? <div className="caixa__arte" style={estiloDaArte} /> : null}
              </div>
            </div>
          </div>

          {selo !== undefined ? (
            <span className="caixa__selo" aria-hidden="true">
              <IconeVisto />
              {selo}
            </span>
          ) : null}
        </div>

        <div id={metaId} className="caixa__legenda">
          {meta}
        </div>

        {/* Por baixo da estrela, por cima do resto: a peça inteira responde. */}
        {acao}

        {naLegenda !== undefined && naLegenda !== null ? <div className="caixa__canto">{naLegenda}</div> : null}
      </div>

      {rodape}
    </Raiz>
  )
}

function IconeVisto(): ReactElement {
  return (
    <svg viewBox="0 0 16 16" fill="none" aria-hidden="true" focusable="false" className="caixa__visto">
      <path d="M3.5 8.5l3 3 6-7" stroke="currentColor" strokeWidth="1.9" strokeLinecap="round" strokeLinejoin="round" />
    </svg>
  )
}
