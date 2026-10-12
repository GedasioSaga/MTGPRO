import { useEffect } from 'react'
import type { ReactElement } from 'react'
import { chaveDaPartida } from '../forge/chaveDaPartida'
import { FimDePartida } from '../forge/FimDePartida'
import { ForgeMatch } from '../forge/ForgeMatch'
import { MatchSetup } from '../hud/MatchSetup'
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
 * A CAMADA DE EFEITOS E O HUD SAÍRAM DA MESA EM 27/08/2026.
 *
 * Não foi gosto: `FxLayer` estava ÓRFÃ da mesa do Forge. Ela posiciona cada
 * efeito por `fx/fxAnchors.ts`, que procura `data-fx-card`, `data-fx-hand`,
 * `data-fx-player`, `data-fx-stack` e `data-fx-steps` no DOM. Depois do porte,
 * o único desses atributos que a mesa ainda emitia era `data-fx-shake` — os
 * outros cinco só existem em `fx/FxDemo.tsx`, que é a tela de demonstração e
 * não entra em partida nenhuma.
 *
 * Sem âncora, cada função de `fxAnchors` cai no palpite dela: `stepsRect()`
 * devolve uma faixa de `6% × 46%` no meio do viewport, `handPoint()` chuta
 * `90%` da altura, `cardRect()` chuta o centro da tela. O resultado eram
 * efeitos desenhados em cima de nada — o "TURN 12" atravessando a tela e a
 * coluna fantasma escrita "END COMBAT" que o usuário capturou em 27/08.
 *
 * E o Forge desktop não tem nada disso: nem banner de turno, nem vinheta, nem
 * tremor de tela, nem partícula. Ele anuncia turno e passo na trilha de fases
 * e no log do dock, que é onde a informação já mora aqui também. Manter a
 * camada exigiria marcar cinco âncoras novas para reproduzir um efeito que a
 * referência não faz.
 *
 * `Hud`/`Toast` saíram pelo mesmo motivo: aviso de conexão em balão flutuante
 * sobre o tabuleiro é vocabulário da mesa antiga; no Forge isso é linha de log.
 *
 * `fx/particles/` e `fx/fxBus.ts` sobreviveram a isso por serem do menu, e
 * saíram no redesign moderno (11/10/2026): as brasas de hoje são CSS puro
 * (`design/moderno/Brasas.tsx`), e o canal ficou sem emissor nem ouvinte.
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
  /** Vai ao Editor de Deck, a partir do lobby (nenhum baralho serve no formato). */
  onAbrirEditor: () => void
}

export function MatchScreen({ onVoltarAoMenu, onAbrirEditor }: MatchScreenProps): ReactElement {
  const teardown = useMatchStore((s) => s.teardown)
  // Isto é um simulador: ninguém joga, mas alguém escolhe o confronto. Quem
  // dispara `start` é a tela de abertura; daí em diante o HUD assume.
  useEffect(() => teardown, [teardown])
  // Uma mesa por partida: "Jogar de novo" monta a mesa do zero, sem as
  // paradas, o Auto-Pass e as macros da anterior (ver `chaveDaPartida.ts`).
  const partida = useMatchStore((s) => chaveDaPartida(s.setup))

  return (
    <>
      {/* Sem `table-felt`: o feltro era da mesa antiga, que desenhava o tapete
          ela mesma. A tela do Forge é uma janela de painéis, e o fundo dela
          vive em `forge.css`. */}
      <div className="app-shell__table">
        <ForgeMatch key={partida} onVoltarAoMenu={onVoltarAoMenu} />
      </div>

      {/* A pergunta do jogador não é mais um painel flutuante por cima da
          mesa — mora no `PromptPanel` do Forge (`forge/panels/PromptPanel.tsx`),
          que é onde ela sempre devia estar. O `ChoicePanel` que cobria a mão
          foi apagado. */}
      <MatchSetup onVoltarAoMenu={onVoltarAoMenu} onAbrirEditor={onAbrirEditor} />

      {/* Fim de partida: vitória/derrota e o próximo passo. Só aparece com a
          partida encerrada e depois do último evento tocado. */}
      <FimDePartida onVoltarAoMenu={onVoltarAoMenu} />

      {/* A saída da partida agora é o `x` da aba na barra de menu, como no
          Forge. O botão flutuante saiu daqui porque ele pousava exatamente
          sobre a célula superior esquerda do dock — o painel de pilha — e
          cobria as abas dela. */}
    </>
  )
}

