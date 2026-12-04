/**
 * A coluna da direita do editor: abas Análise / EDHREC / Carta e o "Expandir",
 * que dá à aba a área do Baralho também (pedido de 04/12/2026: a Análise
 * ficava pequena e mal dava para ver).
 *
 * Um estado só, levantado no `EditorScreen`, porque o Expandir mexe na grade
 * das três colunas e o Esc que recolhe disputa a tecla com o "voltar ao menu".
 * Puro, para as transições terem teste.
 */
import type { OpcaoSeletor } from '../../design/moderno'
import { ehCampoDeTexto } from '../nav/campoDeTexto.ts'
import { listaAbertaNoAlvo } from './listaAberta.ts'

export type AbaDireita = 'analise' | 'edhrec' | 'carta'

export interface EstadoDoPainel {
  aba: AbaDireita
  expandido: boolean
}

export type AcaoDoPainel =
  | { tipo: 'aba'; aba: AbaDireita }
  /** O botão Expandir/Recolher. */
  | { tipo: 'expandir' }
  /** O Esc: só recolhe, nunca expande. */
  | { tipo: 'recolher' }

/** A Análise é a aba padrão: é a que responde "este baralho está pronto?". */
export const PAINEL_INICIAL: EstadoDoPainel = { aba: 'analise', expandido: false }

/** Ação que não muda nada devolve o MESMO objeto, e o React não re-renderiza. */
export function reduzirPainel(estado: EstadoDoPainel, acao: AcaoDoPainel): EstadoDoPainel {
  switch (acao.tipo) {
    case 'aba':
      return estado.aba === acao.aba ? estado : { ...estado, aba: acao.aba }
    case 'expandir':
      return { ...estado, expandido: !estado.expandido }
    case 'recolher':
      return estado.expandido ? { ...estado, expandido: false } : estado
  }
}

/**
 * O Esc ouvido na janela recolhe o painel expandido? Não quando outro dono já
 * tratou a tecla, nem quando ela saiu de um campo de texto ou de uma lista de
 * sugestões aberta: lá o Esc é do campo, e o `preventDefault` do recolher
 * cancelaria a limpeza da busca e fecharia o painel sem o jogador pedir.
 */
export function escRecolheOPainel(evento: Pick<KeyboardEvent, 'key' | 'defaultPrevented' | 'target'>): boolean {
  if (evento.key !== 'Escape' || evento.defaultPrevented) return false
  return !ehCampoDeTexto(evento.target) && !listaAbertaNoAlvo(evento)
}

/**
 * A aba que aparece. O EDHREC só existe para Commander com comandante; sem ele
 * a Análise toma o lugar, mas a escolha fica guardada — declarar o comandante
 * de volta reabre o EDHREC sem mais um clique.
 */
export function abaMostrada(estado: EstadoDoPainel, podeEdhrec: boolean): AbaDireita {
  return estado.aba === 'edhrec' && !podeEdhrec ? 'analise' : estado.aba
}

export interface OpcaoDaAba extends OpcaoSeletor<AbaDireita> {
  selo?: string
  rotuloDoSelo?: string
}

/**
 * As três abas, sempre as três: o EDHREC sem comandante fica desabilitado com
 * o motivo na dica, em vez de sumir — aba que aparece e some ensina o olho a
 * desconfiar do lugar. A Análise leva o número de problemas num selo, para o
 * jogador saber que há o que ver sem abrir a aba.
 */
export function opcoesDasAbas({ podeEdhrec, problemas }: { podeEdhrec: boolean; problemas: number }): OpcaoDaAba[] {
  return [
    {
      valor: 'analise',
      rotulo: 'Análise',
      ...(problemas > 0
        ? { selo: String(problemas), rotuloDoSelo: problemas === 1 ? '1 problema' : `${problemas} problemas` }
        : {}),
    },
    {
      valor: 'edhrec',
      rotulo: 'EDHREC',
      desabilitada: !podeEdhrec,
      dica: podeEdhrec ? 'Comparar com os decks do comandante no EDHREC' : 'Só em Commander, com o comandante declarado',
    },
    { valor: 'carta', rotulo: 'Carta', dica: 'A última carta olhada, inteira' },
  ]
}
