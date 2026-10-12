/**
 * A carta que vai na janela da caixa do baralho, e a arte dela.
 *
 * A regra, nesta ordem:
 * 1. a carta que o jogador escolheu com "Usar como capa", se ainda está no deck;
 * 2. o comandante — é a carta que define o baralho em Commander;
 * 3. a carta com MAIS cópias que não seja terreno básico — num 60 cartas é o
 *    plano do deck (4 Lightning Bolt diz "burn" melhor que 1 bomba solta), e
 *    sem a exceção 20 Mountain ganharia de tudo;
 * 4. empate: maior raridade, depois maior custo, depois o nome — determinístico,
 *    para a capa não trocar sozinha quando a lista é reordenada.
 */
import type { Baralho, EntradaDeck } from './deckModel'
// Extensão explícita só no import de VALOR, para o `node --test`.
import { ehTerrenoBasico } from './deckModel.ts'

const PESO_RARIDADE: Readonly<Record<string, number>> = { mythic: 4, rare: 3, uncommon: 2, common: 1 }

function pesoDaRaridade(raridade: string): number {
  return PESO_RARIDADE[raridade.toLowerCase()] ?? 1
}

/** `a` vem antes de `b` como capa? */
function melhorCapa(a: EntradaDeck, b: EntradaDeck): boolean {
  if (a.quantidade !== b.quantidade) return a.quantidade > b.quantidade
  const raridade = pesoDaRaridade(a.carta.rarity) - pesoDaRaridade(b.carta.rarity)
  if (raridade !== 0) return raridade > 0
  if (a.carta.manaValue !== b.carta.manaValue) return a.carta.manaValue > b.carta.manaValue
  return a.carta.nome.localeCompare(b.carta.nome, 'en') < 0
}

export function entradaDeCapa(baralho: Baralho): EntradaDeck | null {
  const todas = [
    ...(baralho.comandante === null ? [] : [baralho.comandante]),
    ...baralho.principal,
    ...baralho.reserva,
  ]
  const escolhida = baralho.capa ?? null
  if (escolhida !== null) {
    const achada = todas.find((e) => e.carta.chave === escolhida)
    if (achada !== undefined) return achada
  }
  if (baralho.comandante !== null) return baralho.comandante

  let melhor: EntradaDeck | null = null
  for (const entrada of baralho.principal) {
    if (ehTerrenoBasico(entrada.carta)) continue
    if (melhor === null || melhorCapa(entrada, melhor)) melhor = entrada
  }
  // Deck só de básicos (ou vazio de não-básicos): o básico ainda é melhor
  // que uma caixa sem janela.
  return melhor ?? baralho.principal[0] ?? null
}

/**
 * Imagem do Scryfall no recorte de arte. A impressão escolhida guarda a carta
 * inteira (`/normal/`); o Scryfall serve o recorte da MESMA impressão em
 * `/art_crop/`, então a capa respeita a arte que o jogador escolheu.
 */
export function recorteDeArte(url: string): string | null {
  if (!/^https:\/\/cards\.scryfall\.io\//.test(url)) return null
  if (url.includes('/art_crop/')) return url
  const trocada = url.replace(/\/(?:normal|large|small|png|border_crop)\//, '/art_crop/')
  if (trocada === url) return null
  // O recorte só existe em JPG; o PNG da carta inteira não tem par em PNG.
  return trocada.replace(/\.png(\?|$)/, '.jpg$1')
}

/** A arte da janela: a impressão escolhida, recortada; senão a padrão da carta. */
export function arteDaCapa(entrada: EntradaDeck | null): string | null {
  if (entrada === null) return null
  if (entrada.imagemEscolhida !== null) {
    const recorte = recorteDeArte(entrada.imagemEscolhida)
    if (recorte !== null) return recorte
  }
  return entrada.carta.imageArtCrop ?? entrada.carta.imageNormal
}
