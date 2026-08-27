import { useCardArtUrl } from './artLookup'
import type { CardView } from '../../types/protocol'

/**
 * A partir da URL de art_crop que `artLookup.ts` já resolve (nome -> URL, em
 * lote, contra `/api/cards/lookup`), produz a URL da carta INTEIRA no mesmo
 * CDN do Scryfall — mesmo identificador de imagem, outro formato e outro
 * recorte.
 *
 * `/png/` e não `/jpg/`: o PNG do Scryfall já vem com cantos arredondados e
 * fundo transparente (`https://scryfall.com/docs/api/images`), então girar
 * 90° (carta virada) e empilhar as camadas de jogo por cima funciona sem
 * precisar de máscara própria — é assim que o Forge desenha a carta em jogo
 * (`CardPanel.java`), e é o motivo desta troca.
 *
 * Devolve `null` quando a URL não tem essa forma:
 *  - arte local (`/api/art/...`, o seletor de tapete — não é do Scryfall);
 *  - o último recurso de `artLookup.ts` (`urlEmCache`) para nome ausente do
 *    catálogo, que aponta para `api.scryfall.com/cards/named?...` — é a API
 *    de busca, não o CDN de imagem, e não carrega um id de carta no path
 *    para trocar de formato.
 * Nos dois casos quem chama cai na carta MONTADA (`card/Card.tsx`).
 */
export function wholeCardImageUrl(artCropUrl: string | null): string | null {
  if (artCropUrl === null) return null
  // A SEQUÊNCIA DE CACHE NO FIM NÃO É OPCIONAL DE IGNORAR.
  //
  // O catálogo devolve a URL com uma marca de versão do Scryfall no fim:
  // `.../art_crop/front/b/7/<id>.jpg?1785981659`. Um padrão ancorado em
  // `\.jpg$` não casa com isso, e o efeito era silencioso e quase total: das 26
  // cartas de uma mesa de três, só 3 viravam imagem impressa — justamente as
  // fichas curadas, que têm URL fixa sem sequência. As outras 23 caíam na
  // carta montada, e como o fallback existe e funciona, nada acusava.
  //
  // A sequência é preservada na saída: ela é o que faz o navegador buscar a
  // arte nova quando o Scryfall reimprime uma carta.
  const match = /^https:\/\/cards\.scryfall\.io\/art_crop\/(.+?)\.jpg(\?.*)?$/.exec(artCropUrl)
  if (match === null) return null
  return `https://cards.scryfall.io/png/${match[1]}.png${match[2] ?? ''}`
}

/**
 * URL da carta inteira para uma carta da mesa, da mão ou de um painel.
 * Mesmo contrato de `useCardArtUrl`: `null` enquanto a resolução em lote
 * ainda não voltou, ou quando a URL resolvida não tem a forma de CDN de
 * imagem do Scryfall (ver `wholeCardImageUrl`) — o consumidor cai na carta
 * montada nesse caso, nunca num buraco.
 */
export function useCardImageUrl(card: Pick<CardView, 'artKey' | 'name'>): string | null {
  const artUrl = useCardArtUrl(card)
  return wholeCardImageUrl(artUrl)
}
