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
   * A chave é a face de trás (ou a segunda metade) e `url` é a arte da FRENTE,
   * a única que o catálogo guarda. Acontece em aventura e split (uma imagem
   * impressa só para a carta toda) e quando o layout não diz que o verso tem
   * imagem própria (carta curada em Lua, sem `layout`). Carta que transforma
   * e modal de duas faces ganham a imagem do verso (`urlDoVerso`) e não
   * chegam aqui marcadas.
   */
  outraFace: boolean
}

/** Separador de faces no nome do catálogo, o mesmo do Scryfall e do servidor. */
const SEPARADOR_DE_FACES = ' // '

/**
 * Layouts do Scryfall em que cada face é impressa num lado do papel, com
 * imagem própria no CDN. Aventura, split e flip ficam de fora: a carta toda é
 * uma imagem só, e a da frente já é a certa.
 */
const LAYOUTS_COM_VERSO_IMPRESSO: ReadonlySet<string> = new Set([
  'transform',
  'modal_dfc',
  'double_faced_token',
  'reversible_card',
  'battle',
])

/** Recorte (ou carta inteira) da frente no CDN do Scryfall: o verso mora no mesmo id. */
const IMAGEM_DA_FRENTE = /^(https:\/\/cards\.scryfall\.io\/[a-z_]+\/)front\//

/**
 * A imagem do verso a partir da da frente: o catálogo guarda só a da frente,
 * e o Scryfall serve o verso no mesmo id, trocando `/front/` por `/back/`.
 * `null` quando a URL não é do CDN (arte local) e não há verso a derivar.
 */
function urlDoVerso(urlDaFrente: string): string | null {
  if (!IMAGEM_DA_FRENTE.test(urlDaFrente)) return null
  return urlDaFrente.replace(IMAGEM_DA_FRENTE, '$1back/')
}

/** O que a face de índice `indice` ganha da arte da frente do item. */
function arteDaFace(url: string | null, indice: number, layout: string | null): ArteDoLookup {
  if (indice === 0 || url === null) return { url, outraFace: indice > 0 }
  const verso = layout !== null && LAYOUTS_COM_VERSO_IMPRESSO.has(layout) ? urlDoVerso(url) : null
  return verso !== null ? { url: verso, outraFace: false } : { url, outraFace: true }
}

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
    const layoutCru = 'layout' in item ? item.layout : null
    const layout = typeof layoutCru === 'string' ? layoutCru : null
    inteiros.set(chaveDoNome(item.name), { url, outraFace: false })

    const faces = item.name.split(SEPARADOR_DE_FACES).map(chaveDoNome)
    if (faces.length < 2) continue
    faces.forEach((face, indice) => {
      if (face.length === 0) return
      const destino = indice === 0 ? frentes : outrasFaces
      if (!destino.has(face)) destino.set(face, arteDaFace(url, indice, layout))
    })
  }

  const artes = new Map(inteiros)
  for (const origem of [frentes, outrasFaces]) {
    for (const [chave, arte] of origem) if (!artes.has(chave)) artes.set(chave, arte)
  }
  return artes
}
