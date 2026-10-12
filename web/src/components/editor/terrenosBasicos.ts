/**
 * O atalho "Terreno básico" da busca: os cinco básicos, e só eles.
 *
 * Por que o filtro termina no cliente: `GET /api/cards` só sabe casar a linha
 * de tipo por substring, e `tl=Basic Land` devolve SETE cartas — os cinco,
 * mais *Wastes* (básico incolor) e *Barry's Land* (básico de coleção-piada). O
 * servidor já corta o catálogo de 33 mil para sete; separar os cinco aqui custa
 * uma lista de nomes, e evita mexer na rota (e reiniciar o motor) por causa de
 * um atalho de tela.
 */
import type { CardSummary } from '../../net/api'

/** O que vai em `typeText` para o servidor já devolver só básicos. */
export const LINHA_DOS_BASICOS = 'Basic Land'

/**
 * Página pedida ao servidor no modo básico. Sete cartas casam hoje; a folga é
 * para coleção nova com básico esquisito não empurrar um dos cinco para fora.
 */
export const LIMITE_DOS_BASICOS = 40

/** Os cinco, em ordem WUBRG — a ordem em que todo jogador os procura. */
export const BASICOS: readonly { nome: string; cor: string }[] = [
  { nome: 'Plains', cor: 'W' },
  { nome: 'Island', cor: 'U' },
  { nome: 'Swamp', cor: 'B' },
  { nome: 'Mountain', cor: 'R' },
  { nome: 'Forest', cor: 'G' },
]

export interface FiltroDosBasicos {
  /** Letras WUBRG marcadas na busca. Vazio não filtra. */
  cores: readonly string[]
  /** "Subtipo ou linha de tipo" digitado; vazio não filtra. */
  linha: string
}

/**
 * Dos resultados do servidor, só os cinco básicos, em ordem WUBRG.
 *
 * A cor do básico é a do mana que ele gera, não `colors` (que é vazio: terreno
 * não tem custo). Marcar Vermelho e pedir básicos tem de trazer Mountain, não
 * "nenhum resultado".
 */
export function filtrarBasicos(
  itens: readonly CardSummary[],
  filtro: FiltroDosBasicos,
): CardSummary[] {
  const linha = filtro.linha.trim().toLowerCase()
  const saida: CardSummary[] = []
  for (const basico of BASICOS) {
    if (filtro.cores.length > 0 && !filtro.cores.includes(basico.cor)) continue
    const carta = itens.find((c) => c.name === basico.nome)
    if (carta === undefined) continue
    if (linha.length > 0 && !carta.typeLine.toLowerCase().includes(linha)) continue
    saida.push(carta)
  }
  return saida
}
