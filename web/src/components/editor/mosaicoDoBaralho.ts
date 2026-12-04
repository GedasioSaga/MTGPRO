/**
 * O baralho em mosaico: seções empilhadas por tipo, cada uma com as cartas
 * inteiras numa grade que quebra linha pela largura do painel.
 *
 * Substitui as pilhas lado a lado da grade antiga, que rolavam para o lado — o
 * pedido de 04/12/2026 ("ficar arrastando para o lado é horrível"). Empilhar
 * por tipo de cima para baixo usa a rolagem que o painel já tem, e o
 * cabeçalho de cada seção recolhe o que o jogador não quer ver agora.
 *
 * Puro: a tela (`ListaDoDeck.tsx`) só desenha o que sai daqui.
 */
import type { Baralho, EntradaDeck, TipoContado, Zona } from './deckModel'
// Extensão explícita só no import de VALOR, para o `node --test`.
import { agruparPorTipo, totalDaZona } from './deckModel.ts'
import { rotuloDoGrupo } from './editorVisual.ts'

export type IdDaSecao = 'comandante' | TipoContado | 'reserva'

export interface SecaoDoMosaico {
  id: IdDaSecao
  /** Cabeçalho no plural, como na lista: "Criaturas". */
  rotulo: string
  /** Cópias, não linhas: 16 Swamp contam 16. */
  total: number
  zona: Zona
  entradas: readonly EntradaDeck[]
}

/**
 * Comandante primeiro, os tipos na ordem da lista (`agruparPorTipo`) e a
 * reserva por último. No formato com comandante a seção dele existe mesmo
 * vazia: é ali que o jogador procura, e a ausência é a informação.
 */
export function secoesDoMosaico(baralho: Baralho, exigeComandante: boolean): SecaoDoMosaico[] {
  const secoes: SecaoDoMosaico[] = []
  if (exigeComandante || baralho.comandante !== null) {
    const entradas = baralho.comandante === null ? [] : [baralho.comandante]
    secoes.push({ id: 'comandante', rotulo: 'Comandante', total: entradas.length, zona: 'comandante', entradas })
  }
  for (const grupo of agruparPorTipo(baralho.principal)) {
    secoes.push({
      id: grupo.tipo,
      rotulo: rotuloDoGrupo(grupo.tipo),
      total: totalDaZona(grupo.entradas),
      zona: 'principal',
      entradas: grupo.entradas,
    })
  }
  if (baralho.reserva.length > 0) {
    secoes.push({
      id: 'reserva',
      rotulo: 'Reserva',
      total: totalDaZona(baralho.reserva),
      zona: 'reserva',
      entradas: baralho.reserva,
    })
  }
  return secoes
}

/** Recolhe a seção aberta e reabre a recolhida, num conjunto novo. */
export function alternarSecao(recolhidas: ReadonlySet<IdDaSecao>, id: IdDaSecao): ReadonlySet<IdDaSecao> {
  const proximo = new Set(recolhidas)
  if (proximo.has(id)) proximo.delete(id)
  else proximo.add(id)
  return proximo
}
