import {
  arteEmEspera,
  arteEmprestadaDaFrente,
  assinarArte,
  pedirArtePorNome,
  urlEmCache,
  useCardArtUrl,
} from './artLookup'
import { criarPreCarga } from './preCargaDeImpressas'
import type { PreCarga } from './preCargaDeImpressas'
import { visualDoJogador } from './visualNaMesa'
import type { VisualDoJogador } from './visualNaMesa'
import { listarBaralhos } from '../editor/deckStorage'
import type { TableSetup } from '../../state/matchStore'
import type { CardView } from '../../types/protocol'

/**
 * A partir da URL de art_crop que `artLookup.ts` já resolve (nome -> URL, em
 * lote, contra `/api/cards/lookup`), produz a URL da carta INTEIRA no mesmo
 * CDN do Scryfall — mesmo identificador de imagem, outro formato e outro
 * recorte.
 *
 * `/normal/` e NÃO `/png/`. O PNG do Scryfall vem com canto arredondado e
 * fundo transparente, o que dispensaria máscara própria — mas custa caro
 * demais para uma mesa inteira. Medido em 27/08/2026, na mesma carta
 * (Palladium Myr, `f7c6aba3`):
 *
 * | formato  | bytes   |
 * |----------|---------|
 * | `png`    | 840.967 |
 * | `large`  | 110.788 |
 * | `normal` |  72.885 |
 *
 * **11,5× de diferença**, e o custo real é maior que o download: o PNG é
 * 745×1040, então o navegador guarda ~3,1 MB de bitmap decodificado POR
 * CARTA. Numa mesa de 26 permanentes isso é ~22 MB de rede e ~80 MB de
 * textura — a causa medida do travamento, e também da "divisão estranha"
 * entre carta impressa e carta montada: a moldura de `CardFace.tsx` só
 * aparece enquanto a imagem não chegou, e com 840 KB ela demora a chegar.
 *
 * O canto arredondado que o PNG dava de graça é `border-radius: var(--r)`
 * em `.forgeCardFace__img` (`forge/play/play.css`), que já existia e custa
 * ~zero. `object-fit: contain` cobre a diferença de proporção (488×680 do
 * `normal` contra os 5:7 da vaga).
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
  return `https://cards.scryfall.io/normal/${match[1]}.jpg${match[2] ?? ''}`
}

/**
 * URL da carta inteira para uma carta da mesa, da mão ou de um painel.
 * Mesmo contrato de `useCardArtUrl`: `null` enquanto a resolução em lote
 * ainda não voltou, ou quando a URL resolvida não tem a forma de CDN de
 * imagem do Scryfall (ver `wholeCardImageUrl`) — o consumidor cai na carta
 * montada nesse caso, nunca num buraco.
 */
export function useCardImageUrl(
  card: Pick<CardView, 'artKey' | 'name'> & { isToken?: boolean },
): string | null {
  const artUrl = useCardArtUrl(card)
  // Face de trás com a arte da frente: a imagem impressa seria a da frente
  // (Delver of Secrets 1/1 no lugar de Insectile Aberration 3/2), então fica
  // a carta montada, que mostra o nome e o P/T da face em jogo.
  const nome = card.artKey ?? card.name
  if (nome !== null && arteEmprestadaDaFrente(nome)) return null
  return wholeCardImageUrl(artUrl)
}

/** A impressa do nome lida direto do cache, fora de componente: mesma regra de `useCardImageUrl`. */
function impressaEmCache(nome: string): string | null {
  if (arteEmprestadaDaFrente(nome)) return null
  return wholeCardImageUrl(urlEmCache(nome))
}

/**
 * Uma conta por mesa. Cache próprio, e não o de `useVisualDaCarta.ts`: aquele
 * importa a store da partida, e a store importa este módulo — o ciclo faria a
 * store ler `preCarregarImpressas` antes de ele existir.
 */
const visualPorMesa = new WeakMap<TableSetup, VisualDoJogador | null>()

function visualDaMesa(setup: TableSetup): VisualDoJogador | null {
  const guardado = visualPorMesa.get(setup)
  if (guardado !== undefined) return guardado
  const calculado = visualDoJogador(setup, listarBaralhos())
  visualPorMesa.set(setup, calculado)
  return calculado
}

function baixarImpressa(url: string): void {
  const imagem = new Image()
  imagem.decoding = 'async'
  // A mesma pressa da `<img>` de mão e campo (`imagemDaFace.ts`): a pré-carga
  // só sai antes, não fura a fila de ninguém.
  imagem.fetchPriority = 'high'
  imagem.src = url
}

/**
 * A pré-carga da mesa (`preCargaDeImpressas.ts`) ligada ao lote de verdade.
 * A store da partida chama isto a cada quadro que chega (`matchStore.ts`).
 */
export const preCarregarImpressas: PreCarga = criarPreCarga({
  pedirArte: (nome) => pedirArtePorNome(nome),
  emEspera: arteEmEspera,
  urlImpressa: impressaEmCache,
  assinar: assinarArte,
  visualDaMesa,
  baixar: baixarImpressa,
})
