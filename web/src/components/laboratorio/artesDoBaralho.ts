/**
 * A arte de cada carta do baralho em teste, para a miniatura da tabela
 * "Desempenho por carta".
 *
 * A tabela nasce da lista do próprio baralho (`cartasDoBaralho` em
 * `LaboratorioScreen.tsx`), então a arte vem dele também: nenhuma requisição
 * sai por carta. A impressão escolhida no Editor vence a padrão, como na lista
 * do deck (`ListaDoDeck.tsx`) — quem trocou a arte reconhece a carta pela arte
 * que escolheu.
 *
 * A chave é a de `chaveDaCarta` (a frente, sem caixa), a mesma com que a
 * tabela junta a carta às partidas: dupla face ("Frente // Verso") casa pelo
 * nome inteiro e pela frente.
 */
import type { Baralho } from '../editor/deckModel.ts'
import { chaveDaCarta } from './estatisticas.ts'

export function artesDoBaralho(b: Baralho | null): ReadonlyMap<string, string> {
  const artes = new Map<string, string>()
  if (b === null) return artes
  for (const e of b.principal) {
    // String vazia não é arte: num `src` ela pede a própria página.
    const arte = [e.imagemEscolhida, e.carta.imageArtCrop].find((u) => u !== null && u.trim() !== '') ?? null
    const chave = chaveDaCarta(e.carta.nome)
    // A primeira entrada COM arte fica: uma cópia sem arte não apaga a outra.
    if (arte === null || chave.length === 0 || artes.has(chave)) continue
    artes.set(chave, arte)
  }
  return artes
}

/** A arte da carta pelo nome da tabela; `null` quando o baralho não a traz. */
export function arteDaCarta(artes: ReadonlyMap<string, string>, nome: string): string | null {
  return artes.get(chaveDaCarta(nome)) ?? null
}
