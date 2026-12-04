/**
 * Que imagens a carta em jogo (`CardFace.tsx`) pede ao CDN do Scryfall, e com
 * que pressa.
 *
 * Antes, enquanto a impressa (`/normal/`, ~84 KB) não chegava, o reserva (a
 * carta montada, `card/Card.tsx`) buscava o recorte de arte (`/art_crop/`,
 * ~54 KB) ao mesmo tempo: duas imagens por carta na primeira vez, disputando
 * a banda com a que de fato fica na tela. Medido: 10 cartas viravam 20
 * imagens, 1,34 MB em 3,1 s com 6 conexões. Agora o reserva só busca o
 * recorte quando ele é a única foto que a carta vai ter.
 */
import type { CardView } from '../../../types/protocol'

export type EstadoDaImagem = 'loading' | 'ready' | 'failed'

/** O estado da imagem junto da URL a que ele se refere. */
export interface ImagemGuardada {
  url: string | null
  estado: EstadoDaImagem
}

/**
 * O estado da imagem da URL ATUAL. O guardado só vale se for da mesma URL:
 * quando o lote de `artLookup.ts` volta, a URL passa de `null` para a
 * impressa e o guardado ainda é o `'failed'` da URL nula. Lido como está, esse
 * render montaria a foto do reserva, e o pedido sairia antes de qualquer
 * efeito corrigir o estado.
 */
export function estadoDaImagem(
  guardada: ImagemGuardada,
  url: string | null,
  resolvidas: ReadonlyMap<string, EstadoDaImagem>,
): EstadoDaImagem {
  if (guardada.url === url) return guardada.estado
  if (url === null) return 'failed'
  return resolvidas.get(url) ?? 'loading'
}

/**
 * - `nenhum`: a impressa já está na tela, o reserva desmonta;
 * - `semFoto`: a impressa está a caminho, o reserva é só moldura, nome e o
 *   fundo procedural (`CardArt` sem a `<img>`);
 * - `comFoto`: não há impressa (arte local, face de trás com a arte da
 *   frente, nome fora do catálogo — ver `card/cardImage.ts`) ou ela falhou,
 *   e o recorte é a única foto que a carta tem.
 */
export type Reserva = 'nenhum' | 'semFoto' | 'comFoto'

export function reservaDaFace(urlImpressa: string | null, estado: EstadoDaImagem): Reserva {
  if (estado === 'ready') return 'nenhum'
  if (urlImpressa !== null && estado === 'loading') return 'semFoto'
  return 'comFoto'
}

/**
 * A carta que o reserva desenha: sempre de pé. Ele mora dentro da camada que
 * gira (`.forgeCardFace__tilt`), junto da impressa, e é a camada que vira, com
 * o pivô e o tamanho da impressa. Virada aqui, `Card` giraria de novo por
 * conta própria e, em `fill`, cairia na regra da mesa de Commander
 * (`card.css`, `.mtgc--fill.mtgc--tapped`: vaga 7:5, carta a 5/7): outro
 * tamanho e outro pivô ao lado da impressa. De pé, a mesma referência, para o
 * `useMemo` de `Card` não recalcular à toa.
 */
export function cartaDoReserva(card: CardView): CardView {
  return card.tapped ? { ...card, tapped: false } : card
}

export interface CarregamentoDaImagem {
  loading: 'eager' | 'lazy'
  fetchPriority: 'high' | 'auto'
}

/**
 * `loading="lazy"` no Chromium só pede a imagem depois do layout, e com
 * prioridade baixa. Mão e campo estão sempre à vista: pedem já, na frente.
 * Listas e painéis (cemitério, pilha, log) continuam lazy.
 */
export function carregamentoDaImpressa(eager: boolean): CarregamentoDaImagem {
  return eager ? { loading: 'eager', fetchPriority: 'high' } : { loading: 'lazy', fetchPriority: 'auto' }
}
