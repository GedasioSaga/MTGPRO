import { clsx } from 'clsx'
import type { ReactElement, ReactNode } from 'react'
import { VoltarAoMenu } from '../../components/nav/VoltarAoMenu'

export interface TopoDeTelaProps {
  titulo: ReactNode
  subtitulo?: ReactNode
  /** O caminho de volta ao menu. A pílula "Menu" e o `Escape` chamam isto. */
  onVoltar: () => void
  /** Pergunta antes de sair (dois cliques). Ver `VoltarAoMenu.confirmacao`. */
  confirmacaoVoltar?: string
  /** A pílula recebe o foco na montagem. */
  focoVoltar?: boolean
  /** `false` devolve o `Escape` à tela (sobreposição aberta). Padrão `true`. */
  atalhoEsc?: boolean
  /** Ações à direita: "Restaurar padrões", "Salvar". */
  direita?: ReactNode
  /** `id` do `<h1>`, para a tela usar em `aria-labelledby`. */
  tituloId?: string
  className?: string
}

/**
 * Cabeçalho de tela: pílula "Menu", título de 34 px, subtítulo e um espaço à
 * direita. A pílula é o próprio `VoltarAoMenu` — mesma confirmação, mesmo
 * `Escape`, mesma volta de foco que as telas já tinham.
 */
export function TopoDeTela({
  titulo,
  subtitulo,
  onVoltar,
  confirmacaoVoltar,
  focoVoltar = false,
  atalhoEsc = true,
  direita,
  tituloId,
  className,
}: TopoDeTelaProps): ReactElement {
  return (
    <header className={clsx('mod-topo', className)}>
      <VoltarAoMenu
        className="mod-topo__voltar"
        onBack={onVoltar}
        confirmacao={confirmacaoVoltar}
        foco={focoVoltar}
        atalhoEsc={atalhoEsc}
      />
      <div className="mod-topo__textos">
        <h1 id={tituloId} className="mod-titulo-tela">
          {titulo}
        </h1>
        {subtitulo ? <p className="mod-topo__subtitulo">{subtitulo}</p> : null}
      </div>
      {direita ? <div className="mod-topo__direita">{direita}</div> : null}
    </header>
  )
}
