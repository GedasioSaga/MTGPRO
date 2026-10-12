/**
 * O relatório de dependências (`VDependencies.java:41-62`).
 *
 * Igual ao Combat: texto puro, rolável, somente leitura.
 *
 * `GameView` (`types/protocol.ts`) não carrega grafo de dependência de
 * habilidade — o Forge desenha isto a partir de uma estrutura interna do
 * motor Java que nosso `mtg-core` não serializa hoje. Inventar as linhas
 * aqui seria inventar dado; em vez disso o painel aceita `lines` como prop —
 * quando o protocolo passar a carregar esse dado, quem monta o dock preenche.
 * Até lá, `lines` vazio é um painel vazio, honesto sobre o que a UI sabe.
 */

import type { ReactElement } from 'react'
import type { PanelProps } from '../types'
import './panels.css'

export interface DependenciesPanelProps extends PanelProps {
  /** Uma linha de texto por dependência. Ver nota acima sobre a fonte de dado. */
  lines?: readonly string[]
}

export function DependenciesPanel({ lines = [] }: DependenciesPanelProps): ReactElement {
  // Vazio diz POR QUÊ: hoje é sempre vazio, porque o motor não manda o grafo.
  return (
    <div className="forgePanel forgeDependencies">
      {lines.length === 0 ? (
        <p className="forgePanel__empty">Sem dependências a mostrar — o motor ainda não envia esse dado.</p>
      ) : (
        <pre className="forgePlainText">{lines.join('\n')}</pre>
      )}
    </div>
  )
}
