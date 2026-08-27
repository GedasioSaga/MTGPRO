/**
 * A barra de menu do topo.
 *
 * No Forge desktop ela é a primeira linha da janela e mistura duas coisas que
 * parecem uma: à esquerda a navegação do aplicativo (`Forge`, `Home`,
 * `Deck Editor`, `Workshop`) e, coladas nela, as PARTIDAS ABERTAS como abas
 * (`Multiplayer Game (3 players) (0-0-0)` com um `x` para fechar). À direita,
 * os controles de janela.
 *
 * Ela importa para a geometria, não só para a decoração: as frações do
 * `match.xml` são da área de conteúdo ABAIXO desta barra, nunca do viewport
 * inteiro (no Forge, `pnlContent` já desconta a barra antes de converter fração
 * em pixel — `SResizingUtil.java:145-191`). Por isso a altura daqui é fixa e
 * declarada, e o dock recebe o que sobra.
 *
 * O placar `(0-0-0)` do original é vitórias por jogador na melhor-de-N. Nós
 * jogamos partida avulsa, então ele só aparece quando há mais de uma partida na
 * série; mostrar `(0-0-0)` sempre seria copiar a forma sem a função.
 */

import { clsx } from 'clsx'
import type { ReactElement } from 'react'
import { SKIN } from './skin'
import './menuBar.css'

/** Altura da barra, em px. O dock recebe `100% - MENU_BAR_H`. */
export const MENU_BAR_H = 28

export interface MenuBarProps {
  /** Quantos assentos a partida em cena tem. */
  seats: number
  /** Volta ao menu principal. É o `x` da aba da partida. */
  onClose: () => void
  /** Navegação para as outras telas. Ausente enquanto não houver destino. */
  onNavigate?: (destino: 'menu' | 'editor' | 'perfil' | 'config') => void
}

interface Aba {
  id: 'menu' | 'editor' | 'perfil' | 'config'
  rotulo: string
}

const ABAS: Aba[] = [
  { id: 'menu', rotulo: 'Início' },
  { id: 'editor', rotulo: 'Editor de Baralho' },
  { id: 'perfil', rotulo: 'Perfil' },
  { id: 'config', rotulo: 'Ajustes' },
]

export function MenuBar({ seats, onClose, onNavigate }: MenuBarProps): ReactElement {
  return (
    <div
      className="forge-menubar"
      style={{ height: MENU_BAR_H, borderBottomColor: SKIN.BORDERS.css }}
      data-menu-bar
    >
      <span className="forge-menubar__brand">MTGPRO</span>

      {ABAS.map((aba) => (
        <button
          key={aba.id}
          type="button"
          className="forge-menubar__tab"
          onClick={() => onNavigate?.(aba.id)}
          // Sem destino ligado, o botão existe mas não finge funcionar.
          disabled={onNavigate === undefined}
        >
          {aba.rotulo}
        </button>
      ))}

      {/* A partida em cena. É a aba ativa, e a única que fecha. */}
      <span
        className={clsx('forge-menubar__tab', 'forge-menubar__tab--active')}
        style={{ background: SKIN.ACTIVE.css }}
      >
        {seats > 2 ? `Partida Multijogador (${seats} jogadores)` : 'Duelo'}
        <button
          type="button"
          className="forge-menubar__close"
          onClick={onClose}
          title="Abandonar o duelo"
          aria-label="Abandonar o duelo"
        >
          ✕
        </button>
      </span>
    </div>
  )
}
