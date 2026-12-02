/**
 * O que o clique numa carta faz fora dos modos (alvo, combate, mão), e como o
 * menuzinho de ações dela escreve cada opção.
 *
 * Relato jogando (02/12/2026): o Cascading Cataracts tem duas habilidades de
 * mana ("{T}: Add {C}." e "{5}, {T}: Add five mana in any combination of
 * colors.") e a ponte agora manda as duas na prioridade, como "Gerar mana com
 * Cascading Cataracts: ...", ambas com a carta em `objects`. Uma carta com
 * mais de uma ação abre o menu; com uma só, o clique responde direto.
 *
 * O caso que escapava: uma habilidade com alvo e duas sem. O modo de alvo
 * abria, e clicar de novo na carta escolhia a PRIMEIRA sem alvo
 * (`modoAlvo.escolher`) — a segunda ficava sem gesto. Com duas ou mais ações
 * da própria carta sem alvo, quem resolve é o menu.
 *
 * Puro, sem React: entra a carta e as opções, sai a decisão.
 */

import type { ChoiceOption } from '../../../types/protocol.ts'
import { abrir, alvosCandidatos, opcoesComoFonte } from './modoAlvo.ts'
import type { ModoAlvo } from './modoAlvo.ts'

export type CliqueNaCarta =
  /** Carta sem opção: clique em carta morta. */
  | { readonly tipo: 'nada' }
  /** Uma ação só: responde a pergunta com ela. */
  | { readonly tipo: 'responde'; readonly index: number }
  /** A carta é fonte de algo que pede alvo: a mesa passa a apontar alvos. */
  | { readonly tipo: 'alvo'; readonly modo: ModoAlvo }
  /** Mais de uma ação que o clique não distingue: abre o menu da carta. */
  | { readonly tipo: 'menu' }

/** A opção não mira nada além da própria fonte. */
function semAlvo(fonte: number, opcao: ChoiceOption): boolean {
  return opcao.objects.every((id) => id === fonte) && (opcao.players ?? []).length === 0
}

/**
 * O clique em `fonte`, com as opções da pergunta que tocam essa carta.
 *
 * O cliente nunca escolhe sozinho entre duas ações: ou há uma só, ou o alvo
 * clicado depois as distingue, ou abre o menu.
 */
export function cliqueNaCarta(fonte: number, opcoes: readonly ChoiceOption[]): CliqueNaCarta {
  if (opcoes.length === 0) return { tipo: 'nada' }
  if (opcoes.length === 1) return { tipo: 'responde', index: opcoes[0].index }
  // Mais de uma opção com esta carta como FONTE. `opcoesComoFonte` tira as em
  // que ela é alvo de outra coisa: clicar numa criatura mirada por uma Bolt não
  // abre o modo da Bolt.
  const comoFonte = opcoesComoFonte(fonte, opcoes)
  if (comoFonte.length === 0) return { tipo: 'menu' }
  if (comoFonte.filter((opcao) => semAlvo(fonte, opcao)).length >= 2) return { tipo: 'menu' }
  const efeito = abrir(fonte, comoFonte)
  if (efeito.tipo === 'responde') return { tipo: 'responde', index: efeito.index }
  // O modo só serve quando há alvo para acender. Sem alvo (dois caminhos de
  // conjurar a mesma carta) quem resolve é o menu.
  if (efeito.tipo === 'segue' && alvosCandidatos(efeito.modo).length > 0) return { tipo: 'alvo', modo: efeito.modo }
  return { tipo: 'menu' }
}

// ---------------------------------------------------------------------------
// O texto de cada item do menu
// ---------------------------------------------------------------------------

/** Uma linha do menu: o verbo curto e, quando há, o que a ação faz. */
export interface ItemDoMenu {
  opcao: ChoiceOption
  /** "Gerar mana", "Ativar", "Conjurar", "Jogar" — ou o rótulo inteiro, quando ele não segue o padrão. */
  acao: string
  /** A habilidade, com símbolos ("{5}, {T}: Add five mana..."), ou `null`. */
  detalhe: string | null
}

/**
 * Os rótulos da prioridade na ponte (`Entradas.rotuloDeAcao`): "Jogar X",
 * "Conjurar X", "Conjurar X: <variante>", "Ativar X: <habilidade>" e "Gerar
 * mana com X: <habilidade>". O nome da carta sai: o menu já está colado nela
 * e diz o nome no topo.
 */
const PREFIXOS: readonly (readonly [string, string])[] = [
  ['Gerar mana com', 'Gerar mana'],
  ['Ativar', 'Ativar'],
  ['Conjurar', 'Conjurar'],
  ['Jogar', 'Jogar'],
]

/**
 * Corta pelo NOME da carta, não pelo primeiro ":" — há carta com dois-pontos
 * no nome ("Circle of Protection: Red"). Rótulo fora do padrão (alvo de outra
 * mágica, motor MTGPRO) volta inteiro em `acao`.
 */
export function itemDoMenu(opcao: ChoiceOption, nome: string | null): ItemDoMenu {
  const rotulo = opcao.label.trim()
  if (nome !== null && nome !== '') {
    for (const [prefixo, acao] of PREFIXOS) {
      const cabeca = `${prefixo} ${nome}`
      if (!rotulo.startsWith(cabeca)) continue
      const resto = rotulo.slice(cabeca.length)
      if (resto === '') return { opcao, acao, detalhe: null }
      if (resto.startsWith(':')) {
        const detalhe = resto.slice(1).trim()
        return { opcao, acao, detalhe: detalhe === '' ? null : detalhe }
      }
    }
  }
  return { opcao, acao: rotulo, detalhe: null }
}
