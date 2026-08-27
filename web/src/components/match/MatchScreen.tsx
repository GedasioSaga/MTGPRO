import { useEffect } from 'react'
import type { ReactElement } from 'react'
import { ForgeMatch } from '../forge/ForgeMatch'
import { Hud } from '../hud/Hud'
import { MatchSetup } from '../hud/MatchSetup'
import { FxLayer } from '../../fx/FxLayer'
import { useMatchStore } from '../../state/matchStore'

/**
 * A mesa: tudo que existe enquanto uma partida está em cena.
 *
 * Ela existia separada do `App` para hospedar atalhos de teclado que abriam os
 * dois trilhos flutuantes. Os trilhos saíram em 27/08/2026 — o "Registro"
 * duplicava a aba `Log` do dock, e a "Leitura" virou aba junto dos outros
 * relatórios — e os atalhos com eles. O que sobra aqui é a composição: a mesa,
 * o HUD, os efeitos e a tela de abertura, nesta ordem de empilhamento.
 *
 * O teclado da partida mora hoje onde a decisão mora: `PromptPanel` trata
 * 1-9, Enter e Escape, porque é ele que sabe quais opções existem.
 */

/*
 * Os dois trilhos flutuantes — "Registro" e "Leitura" — sairam em 27/08/2026.
 *
 * O "Registro" duplicava a aba `Log` do dock: a mesma informacao em dois
 * lugares, e o trilho ainda cobria a mesa para mostra-la. A "Leitura" nao
 * duplicava nada, mas era um painel que o dock nao conhecia — nao dava para
 * mover, empilhar nem redimensionar como os outros. Virou a aba `Leitura`,
 * junto dos demais relatorios (`forge/layout.ts`).
 *
 * Com eles foram os atalhos `r` e `l`, que agora seriam atalhos para nada.
 */

export interface MatchScreenProps {
  /** Volta ao menu. Desmontar a mesa já chama `teardown` — ver o efeito abaixo. */
  onVoltarAoMenu: () => void
}

export function MatchScreen({ onVoltarAoMenu }: MatchScreenProps): ReactElement {
  const teardown = useMatchStore((s) => s.teardown)
  // Isto é um simulador: ninguém joga, mas alguém escolhe o confronto. Quem
  // dispara `start` é a tela de abertura; daí em diante o HUD assume.
  useEffect(() => teardown, [teardown])

  return (
    <>
      {/* Sem `table-felt`: o feltro era da mesa antiga, que desenhava o tapete
          ela mesma. A tela do Forge é uma janela de painéis, e o fundo dela
          vive em `forge.css`. */}
      <div className="app-shell__table" data-fx-shake>
        <ForgeMatch onVoltarAoMenu={onVoltarAoMenu} />
      </div>

      <Hud />
      <FxLayer />
      {/* A pergunta do jogador não é mais um painel flutuante por cima da
          mesa — mora no `PromptPanel` do Forge (`forge/panels/PromptPanel.tsx`),
          que é onde ela sempre devia estar. O `ChoicePanel` que cobria a mão
          foi apagado. */}
      <MatchSetup onVoltarAoMenu={onVoltarAoMenu} />

      {/* A saída da partida agora é o `x` da aba na barra de menu, como no
          Forge. O botão flutuante saiu daqui porque ele pousava exatamente
          sobre a célula superior esquerda do dock — o painel de pilha — e
          cobria as abas dela. */}
    </>
  )
}

