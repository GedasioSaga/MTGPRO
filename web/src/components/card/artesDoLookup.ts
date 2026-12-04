/**
 * Lê a resposta de `POST /api/cards/lookup` e diz que arte cada chave de
 * cache de `artLookup.ts` ganha. Sem rede e sem React, para ser testado com
 * `node:test` — `artLookup.ts` importa `net/api.ts`, que lê `import.meta.env`
 * do Vite e não carrega fora dele.
 *
 * Por que não basta a chave do nome do item: carta de duas faces, aventura e
 * split vêm do servidor com o nome INTEIRO ("Brazen Borrower // Petty
 * Theft"), mas o motor pede pela face que está em jogo ("Brazen Borrower",
 * "Petty Theft"). Gravando só o nome inteiro, o nome pedido não casava com
 * nada, caía no último recurso (`cards/named` do Scryfall, que não vira
 * imagem de carta inteira) e a carta ficava montada para sempre.
 */

/** O que uma chave de cache ganha de um item do lote. */
export interface ArteDoLookup {
  /** `image_art_crop` do catálogo; `null` quando o item não traz imagem. */
  url: string | null
  /**
   * A chave é a face de trás (ou a segunda metade) e `url` é a arte da FRENTE:
   * o catálogo guarda uma imagem só por carta e o lote não diz o layout.
   * Para aventura e split é a mesma imagem impressa; para carta que
   * transforma, a carta inteira da frente mostraria o nome e o P/T errados.
   */
  outraFace: boolean
}

/** Separador de faces no nome do catálogo, o mesmo do Scryfall e do servidor. */
const SEPARADOR_DE_FACES = ' // '

/** Chave de cache: o motor e o editor escrevem o nome igual, a caixa pode não. */
export function chaveDoNome(nome: string): string {
  return nome.trim().toLowerCase()
}

/**
 * Uma entrada por nome inteiro e por face de cada item. Prioridade, em
 * qualquer ordem do lote: nome inteiro de um item > frente de outro > outra
 * face — uma carta chamada exatamente como a face de outra fica com a arte
 * dela mesma.
 */
export function artesDoLookup(corpo: unknown): Map<string, ArteDoLookup> {
  if (typeof corpo !== 'object' || corpo === null || !('items' in corpo)) return new Map()
  const inteiros = new Map<string, ArteDoLookup>()
  const frentes = new Map<string, ArteDoLookup>()
  const outrasFaces = new Map<string, ArteDoLookup>()
  const itens: readonly unknown[] = Array.isArray(corpo.items) ? corpo.items : []
  for (const item of itens) {
    if (typeof item !== 'object' || item === null || !('name' in item)) continue
    if (typeof item.name !== 'string' || item.name.length === 0) continue
    const imagem = 'image_art_crop' in item ? item.image_art_crop : null
    const url = typeof imagem === 'string' && imagem.length > 0 ? imagem : null
    inteiros.set(chaveDoNome(item.name), { url, outraFace: false })

    const faces = item.name.split(SEPARADOR_DE_FACES).map(chaveDoNome)
    if (faces.length < 2) continue
    faces.forEach((face, indice) => {
      if (face.length === 0) return
      const destino = indice === 0 ? frentes : outrasFaces
      if (!destino.has(face)) destino.set(face, { url, outraFace: indice > 0 })
    })
  }

  const artes = new Map(inteiros)
  for (const origem of [frentes, outrasFaces]) {
    for (const [chave, arte] of origem) if (!artes.has(chave)) artes.set(chave, arte)
  }
  return artes
}
