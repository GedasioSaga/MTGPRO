import { clsx } from 'clsx'
import { useEffect, useState } from 'react'
import type { CSSProperties, ReactElement } from 'react'
import { Brasas, CartaVitrine, PainelVidro, Pilula, useMovimentoReduzido } from '../../design/moderno'
import { usePreferenciasStore } from '../../state/preferenciasStore'
import type { Ritmo } from '../../state/preferenciasStore'
import { legendaDaPrevia, tempoDoLequeAberto } from './categorias'
import type { CategoriaId } from './categorias'

/**
 * Prévia ao vivo: uma mini-mesa que reage na hora a cada ajuste.
 *
 * A tela cobre o `body`, então a vinheta e o relevo de verdade ficam embaixo
 * dela e mudá-los não se veria daqui. A mini-mesa repete os dois com as MESMAS
 * variáveis da raiz (`--vinheta-alfa`, `--mat-felt`, `--tex-grain`), que a
 * store de preferências reescreve — por isso ela muda sem um re-render.
 *
 * - Partículas: as brasas daqui são as da base (`Brasas`), que somem com a
 *   preferência desligada ou com movimento reduzido.
 * - Textura: o feltro e o grão da mesa são `none` quando ela está desligada.
 * - Vinheta: mesma fórmula da vinheta do `body`.
 * - Movimento e ritmo: o leque de cartas abre no hover com a duração da
 *   interface, e trocar o ritmo toca a abertura uma vez. Reduzido, nada anda.
 *
 * As cartas são impressões reais do Scryfall (`normal`, 488×680) exibidas bem
 * abaixo do tamanho nativo; se a rede falhar, a `CartaVitrine` mostra o nome.
 */

interface CartaDaPrevia {
  nome: string
  src: string
  largura: number
  vaga: 'esquerda' | 'centro' | 'direita'
}

/** URLs do catálogo local (`data/catalog.db`, coluna `image_normal`). */
const CARTAS: readonly CartaDaPrevia[] = [
  {
    nome: 'Llanowar Elves',
    src: 'https://cards.scryfall.io/normal/front/6/a/6a0b230b-d391-4998-a3f7-7b158a0ec2cd.jpg?1783909057',
    largura: 76,
    vaga: 'esquerda',
  },
  {
    nome: 'Nicol Bolas, Dragon-God',
    src: 'https://cards.scryfall.io/normal/front/c/5/c5408607-af8f-48fe-bc40-32828d1976de.jpg?1783913282',
    largura: 88,
    vaga: 'centro',
  },
  {
    nome: 'Serra Angel',
    src: 'https://cards.scryfall.io/normal/front/b/8/b8c5e74c-96e7-4a1f-93b7-14d776fe4b2d.jpg?1787563091',
    largura: 76,
    vaga: 'direita',
  },
]

export interface PreviaAoVivoProps {
  /** A categoria aberta decide a legenda: cada uma diz o que olhar. */
  categoria: CategoriaId
  className?: string
  style?: CSSProperties
}

export function PreviaAoVivo({ categoria, className, style }: PreviaAoVivoProps): ReactElement {
  const ritmo = usePreferenciasStore((s) => s.ritmo)
  const velocidade = usePreferenciasStore((s) => s.velocidade)
  const reduzido = useMovimentoReduzido()
  const abrindo = useLequeDeDemonstracao(ritmo, reduzido)

  return (
    <PainelVidro
      elemento="aside"
      forte
      aria-labelledby="config-previa-titulo"
      className={clsx('config-previa', className)}
      style={style}
    >
      <h2 id="config-previa-titulo" className="config-previa__titulo">
        <span className="config-previa__ponto" aria-hidden="true" />
        Prévia ao vivo
      </h2>

      {/* Só repete visualmente o que os seletores já dizem: fora do leitor de tela. */}
      <div
        className="config-previa__mesa"
        data-parado={reduzido ? '' : undefined}
        data-abrindo={abrindo ? '' : undefined}
        aria-hidden="true"
      >
        <Brasas quantidade={16} semente={23} />
        <div className="config-previa__leque">
          {CARTAS.map((carta) => (
            <span
              key={carta.nome}
              className={clsx('config-previa__vaga', `config-previa__vaga--${carta.vaga}`)}
            >
              <CartaVitrine
                src={carta.src}
                alt={carta.nome}
                largura={carta.largura}
                grausMax={10}
                carregamento="eager"
              />
            </span>
          ))}
        </div>
        <Pilula ponto="var(--mod-brasa-ambar)" className="config-previa__ficha">
          Ficha 1/1
        </Pilula>
        <span className="config-previa__vinheta" />
      </div>

      <p className="mod-apoio config-previa__legenda">{legendaDaPrevia(categoria, velocidade)}</p>
    </PainelVidro>
  )
}

/**
 * Abre o leque quando o ritmo muda, ou quando o movimento volta de reduzido
 * para automático, e fecha depois de `tempoDoLequeAberto`.
 *
 * Abrir e fechar são TRANSIÇÕES (a mesma do hover), não quadros-chave: quem
 * passa pelo seletor com as setas troca o ritmo várias vezes por segundo, e a
 * transição retoma do ponto em que está — o leque fica aberto enquanto as
 * trocas chegam e fecha uma vez no fim, sem as cartas pularem de volta.
 *
 * A abertura é ajustada durante a renderização (o padrão do React para
 * "reagir a uma prop"), não num efeito: o atributo sai no mesmo quadro da
 * troca. O efeito só arma o relógio que fecha.
 */
function useLequeDeDemonstracao(ritmo: Ritmo, reduzido: boolean): boolean {
  const [visto, setVisto] = useState({ ritmo, reduzido })
  const [pulso, setPulso] = useState(0)
  const [aberto, setAberto] = useState(false)

  if (visto.ritmo !== ritmo || visto.reduzido !== reduzido) {
    setVisto({ ritmo, reduzido })
    if (!reduzido) {
      setPulso((n) => n + 1)
      setAberto(true)
    }
  }

  useEffect(() => {
    if (pulso === 0) return
    // A store já reescreveu `--duration-base` na raiz quando chegamos aqui.
    const base = getComputedStyle(document.documentElement).getPropertyValue('--duration-base')
    const relogio = window.setTimeout(() => setAberto(false), tempoDoLequeAberto(base))
    return () => window.clearTimeout(relogio)
  }, [pulso])

  return aberto && !reduzido
}
