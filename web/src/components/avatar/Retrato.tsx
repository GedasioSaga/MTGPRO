import { clsx } from 'clsx'
import { useState } from 'react'
import type { CSSProperties, ReactElement, ReactNode } from 'react'
import { ImagemDoRetrato } from './ImagemDoRetrato'
import type { ChaveDeRetrato } from './retratos'
import TrocaDeRetrato from './TrocaDeRetrato'
import { useRetratoDoJogador } from './useRetratoDoJogador'
import './retrato.css'

export { ImagemDoRetrato }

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
  /** Comandante do assento: sem retrato salvo, a arte dele ocupa o disco. */
  comandante?: string | null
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
  comandante = null,
  className,
}: BotaoDeRetratoProps): ReactElement {
  const retrato = useRetratoDoJogador(chave, comandante)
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

/**
 * O diálogo de troca. Monte só enquanto estiver aberto.
 *
 * Importado direto, não sob demanda: com o diálogo carregando depois do
 * clique, um Esc apertado nesse intervalo caía na tela de trás (e o perfil
 * voltava ao menu). São poucos KB.
 */
export function JanelaDeRetrato({ chave, contexto, onFechar }: JanelaDeRetratoProps): ReactElement {
  return <TrocaDeRetrato chave={chave} contexto={contexto} onFechar={onFechar} />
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
