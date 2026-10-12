/**
 * O que o modal de zona (`ZoneModal`) mostra, e para quem.
 *
 * Derivado da mesa a cada render, nunca copiado no clique: o modal guardava as
 * cartas do instante em que abriu, e uma carta que caía no cemitério com ele
 * aberto só aparecia depois de fechar e abrir de novo (revisão R2,
 * `ForgeMatch.tsx:1250`). Quem guarda estado agora guarda só QUAL zona está
 * aberta.
 *
 * - **biblioteca**: oculta para TODO MUNDO, inclusive o dono (CR 401.1 — a
 *   ordem é segredo até do próprio jogador). O motor nem manda os ids
 *   (`GameView` não tem campo `libraries`), só a contagem.
 * - **mão alheia**: oculta — só o dono vê o que carrega. O motor já redige
 *   nome e texto para `null` quando a mão não é do observador.
 * - **cemitério, exílio, comando**: públicos (CR 400.2, 406.2, 903.6).
 * - **flashback, extra, sideboard**: o motor não modela essas zonas hoje
 *   (`PlayerDetailsPanel.tsx`, contagem sempre 0) — abrir avisa isso em vez de
 *   um clique morto e silencioso (defeito 10).
 */

import type { CardView, GameView, ObjectId, PlayerId } from '../../../types/protocol'
import { resolve } from '../matchState.ts'
import type { Seat } from '../types'
import type { FieldZoneKey } from './PlayerDetailsPanel'

/** O pedaço da mesa (`MatchState`) que uma zona precisa. */
export interface MesaDaZona {
  seats: readonly Pick<Seat, 'id' | 'name' | 'hand'>[]
  view: Pick<GameView, 'graveyards' | 'exiles' | 'command'>
  byId: Record<ObjectId, CardView>
  localSeat: PlayerId
}

export interface ConteudoDaZona {
  titulo: string
  cartas: readonly CardView[]
  /** Mensagem no lugar da grade: zona oculta por regra, ou que o motor não modela. */
  aviso?: string
}

const ROTULO_SEM_MOTOR: Record<'flashback' | 'extra' | 'sideboard', string> = {
  flashback: 'Flashback',
  extra: 'Extra',
  sideboard: 'Sideboard',
}

/**
 * As zonas de LEITURA do assento (comando, cemitério, exílio) que guardam uma
 * carta da pergunta em aberto — o comandante conjurável, um flashback, um alvo.
 *
 * A mão e o campo acendem a própria carta; essas zonas só têm o ícone no
 * painel do jogador, e é ele que precisa acender. Relato de 12/10/2026: o
 * Forge oferecia "Conjurar Urabrask", mas o jogador abriu a zona de comando,
 * viu a carta e não achou como conjurar.
 */
export function zonasComAcao(
  view: Pick<GameView, 'graveyards' | 'exiles' | 'command'>,
  seat: PlayerId,
  acionaveis: ReadonlyMap<ObjectId, unknown>,
): ReadonlySet<FieldZoneKey> {
  const zonas = new Set<FieldZoneKey>()
  const tem = (ids: readonly ObjectId[] | undefined): boolean => (ids ?? []).some((id) => acionaveis.has(id))
  if (tem(view.command[seat])) zonas.add('command')
  if (tem(view.graveyards[seat])) zonas.add('graveyard')
  if (tem(view.exiles[seat])) zonas.add('exile')
  return zonas
}

/** O conteúdo de uma zona agora, ou `null` quando o assento não está mais na mesa. */
export function conteudoDaZona(mesa: MesaDaZona, seat: PlayerId, zone: FieldZoneKey): ConteudoDaZona | null {
  const assento = mesa.seats.find((s) => s.id === seat)
  if (assento === undefined) return null
  const nome = assento.name

  switch (zone) {
    case 'library':
      return {
        titulo: `Biblioteca de ${nome}`,
        cartas: [],
        aviso: 'Oculta por regra — ninguém vê a própria biblioteca (CR 401.1), nem o motor manda o conteúdo dela.',
      }
    case 'hand':
      if (seat === mesa.localSeat) return { titulo: 'Sua mão', cartas: assento.hand }
      return { titulo: `Mão de ${nome}`, cartas: [], aviso: 'Mão oculta — só o dono vê o que carrega.' }
    case 'graveyard':
      return { titulo: `Cemitério de ${nome}`, cartas: resolve(mesa.view.graveyards[seat], mesa.byId) }
    case 'exile':
      return { titulo: `Exílio de ${nome}`, cartas: resolve(mesa.view.exiles[seat], mesa.byId) }
    case 'command':
      return { titulo: `Zona de comando de ${nome}`, cartas: resolve(mesa.view.command[seat], mesa.byId) }
    case 'flashback':
    case 'extra':
    case 'sideboard':
      return {
        titulo: `${ROTULO_SEM_MOTOR[zone]} de ${nome}`,
        cartas: [],
        aviso: 'Esta zona ainda não existe no motor — o contador é sempre 0 porque não há o que contar.',
      }
  }
}
