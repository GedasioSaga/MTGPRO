/**
 * O que o clique numa carta da janela de zona faz (`ZoneModal`, a zona que o
 * jogador abriu: o comandante conjurável na zona de comando, um flashback no
 * cemitério).
 *
 * Pedido de 04/12/2026: saiu o botão azul "Conjurar Urtet, Remnant of
 * Memnarch" embaixo da carta. A carta acende com a aura de jogável e é o
 * próprio gatilho, como na mão. Com uma ação, o clique responde; com mais de
 * uma, abre o menu de desempate (`play/MenuDeDesempate.tsx`), porque o cliente
 * nunca escolhe sozinho entre duas ações.
 *
 * Sem o modo de alvo da mão (`input/acoesDaCarta.ts`, `cliqueNaCarta`): os
 * botões que saíram respondiam a opção direto e a janela fechava, e o menu faz
 * o mesmo com uma opção por item. Puro, sem React.
 */

import type { ChoiceOption } from '../../../types/protocol.ts'

export type GatilhoDaZona =
  /** Carta sem opção: a janela é só leitura para ela. */
  | { readonly tipo: 'nada' }
  /** Uma ação: o clique responde a pergunta com ela. */
  | { readonly tipo: 'responde'; readonly index: number; readonly rotulo: string }
  /** Mais de uma ação: o clique abre (ou fecha) o menu da carta. */
  | { readonly tipo: 'menu'; readonly opcoes: readonly ChoiceOption[]; readonly rotulo: string }

/**
 * `rotulo` vai no `title` e no nome acessível da carta: sem o botão embaixo, é
 * ele que diz o que o clique oferece. Mesmo texto da mão (`Hand.tsx`).
 */
export function gatilhoDaZona(opcoes: readonly ChoiceOption[]): GatilhoDaZona {
  const [unica, ...resto] = opcoes
  if (unica === undefined) return { tipo: 'nada' }
  if (resto.length === 0) return { tipo: 'responde', index: unica.index, rotulo: unica.label }
  return { tipo: 'menu', opcoes, rotulo: `Escolher: ${opcoes.map((opcao) => opcao.label).join(' / ')}` }
}
