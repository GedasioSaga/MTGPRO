import { clsx } from 'clsx'
import { lazy, Suspense, useState } from 'react'
import type { CSSProperties, ReactElement, ReactNode } from 'react'
import { useRetrato } from '../../state/retratosStore'
import { posicaoDaImagem } from './retratos'
import type { ChaveDeRetrato, RetratoVisivel } from './retratos'
import './retrato.css'

// O diálogo de troca só carrega quando alguém abre — a mesa e o lobby não
// pagam a busca de cartas e o enquadrador no primeiro quadro.
const TrocaDeRetrato = lazy(() => import('./TrocaDeRetrato'))

export interface ImagemDoRetratoProps {
  retrato: RetratoVisivel | null
  className?: string
}

/**
 * A imagem do retrato, cobrindo o pai inteiro por cima do que estiver nele
 * (as iniciais, o número do assento). Sem retrato, ou se a imagem falhar
 * (offline, arte que saiu do CDN), não desenha nada e o pai aparece.
 *
 * O pai precisa de `position: relative` e da forma (círculo, cantos); a
 * imagem herda o arredondamento.
 *
 * Funciona em caixa de qualquer proporção: um quadrado do lado do MAIOR lado
 * da caixa fica centrado nela (`retrato.css`, unidades de contêiner), e a
 * imagem se posiciona dentro do quadrado em porcentagem — então o painel
 * baixo e largo da mesa de 4 mostra o miolo do mesmo enquadramento que o
 * círculo do lobby, sem esticar.
 */
export function ImagemDoRetrato({ retrato, className }: ImagemDoRetratoProps): ReactElement | null {
  const [falhou, setFalhou] = useState<string | null>(null)
  const [pronta, setPronta] = useState<string | null>(null)
  if (retrato === null || falhou === retrato.src) return null
  const { src } = retrato
  return (
    <span className={clsx('retrato', className)} aria-hidden="true">
      <span className="retrato__quadro">
        <img
          className="retrato__img"
          src={src}
          alt=""
          draggable={false}
          decoding="async"
          style={posicaoDaImagem(retrato.aspecto, retrato.enquadramento)}
          data-pronta={pronta === src ? '' : undefined}
          onLoad={() => setPronta(src)}
          onError={() => setFalhou(src)}
        />
      </span>
    </span>
  )
}

export interface BotaoDeRetratoProps {
  chave: ChaveDeRetrato
  /** Nome acessível: "Trocar o retrato do Jogador 2". */
  rotulo: string
  /** Lado do disco, em px. */
  tamanho: number
  /** O que aparece sem retrato: número do assento, iniciais, um ícone. */
  vazio: ReactNode
  /** Classes do disco (cor de fundo do vazio, por exemplo). */
  classeDoDisco?: string
  /** Onde o diálogo foi aberto, para o texto de apoio dele. */
  contexto?: 'lobby' | 'perfil' | 'mesa'
  className?: string
}

/**
 * Disco do retrato que é também o botão de trocá-lo. Um lápis no canto diz
 * que dá para clicar; o diálogo abre por cima de tudo (portal no `body`).
 */
export function BotaoDeRetrato({
  chave,
  rotulo,
  tamanho,
  vazio,
  classeDoDisco,
  contexto = 'lobby',
  className,
}: BotaoDeRetratoProps): ReactElement {
  const retrato = useRetrato(chave)
  const [aberto, setAberto] = useState(false)
  const estilo = { '--retrato-tam': `${tamanho}px` } as CSSProperties

  return (
    <>
      <button
        type="button"
        className={clsx('retratoBotao mod-pressionavel', className)}
        style={estilo}
        aria-label={rotulo}
        title={rotulo}
        aria-haspopup="dialog"
        onClick={() => setAberto(true)}
      >
        <span className={clsx('retratoBotao__disco', classeDoDisco)}>
          {vazio}
          <ImagemDoRetrato retrato={retrato} />
        </span>
        <span className="retratoBotao__lapis" aria-hidden="true">
          <IconeLapis />
        </span>
      </button>
      {aberto ? <JanelaDeRetrato chave={chave} contexto={contexto} onFechar={() => setAberto(false)} /> : null}
    </>
  )
}

export interface JanelaDeRetratoProps {
  chave: ChaveDeRetrato
  contexto: 'lobby' | 'perfil' | 'mesa'
  onFechar: () => void
}

/** O diálogo de troca, carregado sob demanda. Monte só enquanto estiver aberto. */
export function JanelaDeRetrato({ chave, contexto, onFechar }: JanelaDeRetratoProps): ReactElement {
  return (
    <Suspense fallback={null}>
      <TrocaDeRetrato chave={chave} contexto={contexto} onFechar={onFechar} />
    </Suspense>
  )
}

export function IconeLapis(): ReactElement {
  return (
    <svg viewBox="0 0 16 16" fill="none" aria-hidden="true">
      <path
        d="M10.6 2.6a1.6 1.6 0 0 1 2.3 0l.5.5a1.6 1.6 0 0 1 0 2.3L6 12.8l-3.2.8.8-3.2 7-7.8Z"
        stroke="currentColor"
        strokeWidth="1.5"
        strokeLinejoin="round"
      />
    </svg>
  )
}

/** Silhueta neutra para quem ainda não escolheu retrato no perfil. */
export function IconePessoa(): ReactElement {
  return (
    <svg viewBox="0 0 24 24" fill="none" aria-hidden="true" className="retrato__pessoa">
      <circle cx="12" cy="9" r="3.6" stroke="currentColor" strokeWidth="1.6" />
      <path d="M5 19.5c1.3-3.2 4-4.8 7-4.8s5.7 1.6 7 4.8" stroke="currentColor" strokeWidth="1.6" strokeLinecap="round" />
    </svg>
  )
}
