/**
 * A arte e o acabamento que o jogador escolheu no Editor, levados à mesa.
 *
 * O servidor nunca vê isso, e é de propósito: o deck vai pelo fio como lista de
 * nomes (`SeatFrame.deckList`), e impressão e acabamento são só apresentação —
 * o motor não tem o que fazer com eles (ver `docs/DECK_EDITOR.md`). Então a
 * mesa descobre no próprio navegador: a `TableSetup` que a store guarda diz qual
 * assento é o humano e com que lista ele sentou, e essa lista acha o baralho
 * salvo que a produziu (`baralhoQueJogou`, o mesmo casamento que o Perfil usa).
 *
 * Só as cartas DESTE jogador ganham visual: o oponente não escolheu nada aqui,
 * e o assento humano é o único cujo baralho saiu deste navegador. Ficha também
 * fica de fora — não é carta do deck, mesmo quando tem o nome de uma.
 *
 * Os limites, ditos em voz alta: baralho editado depois de começar a partida
 * não casa mais (a mesa volta à arte do catálogo, sem brilho, o que é honesto);
 * e dois baralhos salvos com a MESMA lista ficam com o primeiro da ordem de
 * `listarBaralhos` (favoritos, depois o mais recente).
 */
import type { PlayerId, SeatFrame } from '../../types/protocol'
import type { Baralho, EntradaDeck } from '../editor/deckModel'
import { baralhoQueJogou } from '../profile/historico.ts'
import type { Acabamento } from './acabamento'

export interface VisualDaCarta {
  /** Imagem da impressão escolhida (`normal` do Scryfall); `null` = a do catálogo. */
  imagem: string | null
  acabamento: Acabamento | null
}

export interface VisualDoJogador {
  /** O assento humano: só as cartas cujo DONO é ele ganham visual. */
  dono: PlayerId
  /** Por nome normalizado (`chaveDoNome`). */
  porNome: ReadonlyMap<string, VisualDaCarta>
}

/** A mesma normalização de `artLookup.ts`: o motor e o editor escrevem o nome igual, a caixa pode não. */
export function chaveDoNome(nome: string): string {
  return nome.trim().toLowerCase()
}

/**
 * O visual do assento humano nesta mesa, ou `null` quando não há o que aplicar:
 * mesa só de bots, assento com deck do catálogo (sem escolha de arte nenhuma),
 * baralho que não casa com nenhum salvo, ou baralho sem arte nem acabamento
 * escolhidos.
 */
export function visualDoJogador(
  setup: { readonly seats: readonly SeatFrame[] } | null,
  salvos: readonly Baralho[],
): VisualDoJogador | null {
  if (setup === null) return null
  const dono = setup.seats.findIndex((assento) => assento.human === true)
  if (dono < 0) return null
  const lista = setup.seats[dono]?.deckList
  if (lista === undefined) return null
  const baralho = baralhoQueJogou(lista, salvos)
  if (baralho === null) return null

  const porNome = new Map<string, VisualDaCarta>()
  const entradas: readonly EntradaDeck[] =
    baralho.comandante === null ? baralho.principal : [...baralho.principal, baralho.comandante]
  for (const entrada of entradas) {
    const acabamento = entrada.acabamento ?? null
    if (entrada.imagemEscolhida === null && acabamento === null) continue
    porNome.set(chaveDoNome(entrada.carta.nome), { imagem: entrada.imagemEscolhida, acabamento })
  }
  return porNome.size === 0 ? null : { dono, porNome }
}

/** O visual de UMA carta da mesa, ou `null` quando ela fica como o catálogo manda. */
export function visualDaCarta(
  visual: VisualDoJogador | null,
  carta: { owner: PlayerId; name: string | null; isToken: boolean; faceDown: boolean },
): VisualDaCarta | null {
  if (visual === null || carta.name === null || carta.isToken || carta.faceDown) return null
  if (carta.owner !== visual.dono) return null
  return visual.porNome.get(chaveDoNome(carta.name)) ?? null
}
