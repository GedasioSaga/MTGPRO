/**
 * A consulta que o catálogo do Editor manda a `GET /api/cards`, montada a
 * partir dos filtros da tela. Fora do componente para dar para testar sem
 * React: é aqui que se decide o que vai e o que não vai para o servidor.
 *
 * Não manda `playable`: o Forge joga todas as cartas, então o catálogo mostra
 * as ~34 mil. A flag segue no servidor só para o motor MTGPRO.
 */
import type { CardSearch, ColorMode } from '../../net/api'
import { LIMITE_DOS_BASICOS, LINHA_DOS_BASICOS } from './terrenosBasicos.ts'

/** Os filtros da busca do catálogo, já com o atraso de digitação aplicado. */
export interface FiltrosDoCatalogo {
  texto: string
  cores: readonly string[]
  tipos: readonly string[]
  /** O atalho "Terreno básico": troca a busca pela dos cinco básicos. */
  soBasicos: boolean
  custo: number | null
  colecao: string
  modoCor: ColorMode
  oraculo: string
  subtipo: string
  raridade: string | null
}

export function buscaDoCatalogo(
  filtros: FiltrosDoCatalogo,
  porPagina: number,
  offset: number,
): CardSearch {
  const busca: CardSearch = {
    text: filtros.texto,
    colors: filtros.cores,
    types: filtros.tipos,
    manaValue: filtros.custo ?? undefined,
    setCode: filtros.colecao,
    colorMode: filtros.modoCor,
    oracle: filtros.oraculo,
    typeText: filtros.subtipo,
    rarity: filtros.raridade ?? undefined,
    limit: porPagina,
    offset,
  }
  // Básico é incolor (`colors` vazio): mandar a cor ao servidor zeraria o
  // resultado. A cor e o subtipo digitado recortam no cliente, em cima das
  // sete cartas que `Basic Land` devolve (`terrenosBasicos.ts`).
  if (!filtros.soBasicos) return busca
  return {
    ...busca,
    colors: [],
    colorMode: 'intersects',
    types: [],
    typeText: LINHA_DOS_BASICOS,
    limit: LIMITE_DOS_BASICOS,
    offset: 0,
  }
}
