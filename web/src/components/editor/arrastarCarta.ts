import type { DragEvent } from 'react'
import type { CardSummary } from '../../net/api'
import type { Zona } from './deckModel'

/**
 * Arrastar carta entre o catálogo e o baralho.
 *
 * # Por que módulo com estado, e não só `dataTransfer`
 *
 * `dataTransfer.getData()` só é legível no **drop** — durante o `dragover` o
 * navegador esconde o conteúdo de propósito (é o que impede uma página de ler
 * o que você arrastou de outra). Mas é no `dragover` que a zona precisa decidir
 * se aceita, senão o cursor mente e o `drop` nunca dispara.
 *
 * A saída padrão é a que está aqui: o **tipo** MIME vai no `dataTransfer` e é
 * legível em `types` durante o `dragover`; a **carga** fica num módulo, porque
 * o arraste nunca sai deste documento. Serializar a carta em JSON funcionaria
 * para o catálogo, mas passaria a carta inteira por string a cada pixel de
 * movimento, e ainda perderia os tipos na volta.
 *
 * # Isto é adição, não substituição
 *
 * Arrastar não é alcançável por teclado. Os botões `+`, `−`, `SB` e `★`
 * continuam sendo o caminho completo — quem navega por teclado não perde nada.
 */

/** Vindo do catálogo: soltar no baralho adiciona. */
export const TIPO_CATALOGO = 'application/x-mtgpro-catalogo'
/** Vindo do baralho: soltar no catálogo remove. */
export const TIPO_DECK = 'application/x-mtgpro-deck'

export type CargaDeArraste =
  | { origem: 'catalogo'; carta: CardSummary }
  | { origem: 'deck'; zona: Zona; chave: string; nome: string }

let carga: CargaDeArraste | null = null

export function iniciarArraste(evento: DragEvent, nova: CargaDeArraste): void {
  carga = nova
  const tipo = nova.origem === 'catalogo' ? TIPO_CATALOGO : TIPO_DECK
  // O valor não é lido em lugar nenhum — quem carrega o dado é o módulo. Mas
  // `setData` precisa ser chamado, senão o Firefox cancela o arraste inteiro.
  evento.dataTransfer.setData(tipo, nova.origem === 'catalogo' ? nova.carta.name : nova.nome)
  evento.dataTransfer.setData('text/plain', nova.origem === 'catalogo' ? nova.carta.name : nova.nome)
  evento.dataTransfer.effectAllowed = nova.origem === 'catalogo' ? 'copy' : 'move'
}

export function encerrarArraste(): void {
  carga = null
}

export function cargaAtual(): CargaDeArraste | null {
  return carga
}

/**
 * `true` quando o que está sendo arrastado tem o tipo esperado.
 *
 * Lê `types` e não `getData` de propósito — ver o comentário do topo. E compara
 * em minúsculas porque o Internet Explorer legado normalizava o tipo, e alguns
 * navegadores ainda o fazem.
 */
export function aceitaTipo(evento: DragEvent, tipo: string): boolean {
  return [...evento.dataTransfer.types].some((t) => t.toLowerCase() === tipo)
}
