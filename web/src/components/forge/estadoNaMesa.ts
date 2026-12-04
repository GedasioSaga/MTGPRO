/**
 * Estados de permanente que a carta sozinha não mostrava: em fase, maldição
 * presa a jogador, transformada e virada para baixo vista pelo dono.
 *
 * Em fase (CR 702.26): o Forge deixa o permanente na lista do campo e só o
 * marca. Sem selo, a mesa mostrava as criaturas de um Teferi's Protection
 * presentes e atacáveis.
 *
 * Maldição: aura presa a JOGADOR não tem carta hospedeira (`attachedTo` nulo)
 * e caía solta no campo de quem lançou; com Curse of Opulence ninguém sabia
 * qual oponente estava amaldiçoado. A carta continua no campo de quem lançou
 * (é lá que ela é alvo e tem habilidade), com o selo "Em <jogador>", e o
 * assento amaldiçoado ganha a pílula no canto (`Seat.maldicoes`).
 */
import type { CardView, GameView, ObjectId, PlayerId } from '../../types/protocol'

export interface EstadoNaMesa {
  tipo: 'fase' | 'maldicao' | 'virada' | 'transformada'
  /** Selo curto na carta. */
  rotulo: string
  /** Dica e leitor de tela. */
  descricao: string
}

/** Os nomes da mesa: o mapa de `PlayArea` ou a função de `Field`. */
export type NomesDaMesa = ReadonlyMap<PlayerId, string> | ((id: PlayerId) => string) | undefined

export function nomeDoAssento(id: PlayerId, nomes: NomesDaMesa): string {
  if (typeof nomes === 'function') return nomes(id)
  return nomes?.get(id) ?? `Jogador ${id + 1}`
}

/** Fase ganha de maldição no selo: em fase, a maldição não faz nada até voltar. */
export function estadoNaMesa(
  card: CardView,
  nomes: NomesDaMesa,
): EstadoNaMesa | null {
  const nome = card.name ?? 'Esta carta'
  if (card.phasedOut === true) {
    return {
      tipo: 'fase',
      rotulo: 'Em fase',
      descricao: `${nome} está em fase: fora do jogo até a próxima etapa de desvirar de quem a controla`,
    }
  }
  const alvo = card.enchantedPlayer
  if (alvo !== undefined && alvo !== null) {
    return { tipo: 'maldicao', rotulo: `Em ${nomeDoAssento(alvo, nomes)}`, descricao: descricaoDaMaldicao(card, nomes) }
  }
  return estadoDaFace(card)
}

/**
 * Virada que o observador pode olhar (a mesa desenha a face real, `duasFaces.ts`)
 * e transformada: sem o selo, o dono confundia o próprio morph com carta
 * desvirada, e ninguém sabia que o Delver já era a Insectile Aberration.
 */
function estadoDaFace(card: CardView): EstadoNaMesa | null {
  const real = card.realFace
  if (card.faceDown && real !== undefined && real !== null) {
    return {
      tipo: 'virada',
      rotulo: 'Virada',
      descricao: `${real.name ?? 'Esta carta'} virada para baixo: só você vê esta face, os outros veem uma carta sem nome`,
    }
  }
  if (card.transformed !== true) return null
  const frente = card.otherFace?.name
  const nome = card.name ?? 'Esta carta'
  return {
    tipo: 'transformada',
    rotulo: 'Verso',
    descricao: frente === undefined || frente === null ? `${nome} está transformada` : `${nome}, transformada (verso de ${frente})`,
  }
}

export function descricaoDaMaldicao(card: CardView, nomes: NomesDaMesa): string {
  const nome = card.name ?? 'Maldição'
  const alvo = card.enchantedPlayer ?? card.controller
  return `${nome}, de ${nomeDoAssento(card.controller, nomes)}, presa a ${nomeDoAssento(alvo, nomes)}`
}

/**
 * As auras presas a `seat`, de qualquer campo da mesa, em ordem de id. Varre
 * `view.battlefield` (e não `view.cards`) para só contar o que está em jogo.
 */
export function maldicoesSobre(view: GameView, seat: PlayerId, byId: Record<ObjectId, CardView>): CardView[] {
  const out: CardView[] = []
  for (const ids of view.battlefield) {
    for (const id of ids) {
      const card = byId[id]
      if (card !== undefined && card.enchantedPlayer === seat) out.push(card)
    }
  }
  return out.sort((a, b) => a.id - b.id)
}
