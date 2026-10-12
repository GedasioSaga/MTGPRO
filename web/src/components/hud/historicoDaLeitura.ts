/**
 * O histórico que a aba "Leitura" desenha (vida ao longo da partida, dano por
 * turno), acumulado fora do painel.
 *
 * Morava num `useState` dentro de `StatsPanel`. O dock só monta a aba ATIVA,
 * então quem abria "Leitura" no meio da partida via o gráfico começar ali, e
 * cada ida a outra aba apagava o que já tinha sido acumulado. Aqui a
 * assinatura vale desde o carregamento do módulo e conta cada `MatchEvent`
 * exatamente uma vez, com a aba aberta ou não.
 */

import { create } from 'zustand'
import { useMatchStore } from '../../state/matchStore'
import type { MatchStore } from '../../state/matchStore'
import { EMPTY_STATS, reduceStats } from './matchStats'
import type { MatchStats } from './matchStats'

export const useHistoricoDaLeitura = create<MatchStats>(() => EMPTY_STATS)

let visaoAnterior: MatchStore['view'] = null
let eventoAnterior: MatchStore['currentEvent'] = null

function aplicar(estado: Pick<MatchStore, 'view' | 'currentEvent'>): void {
  const { view, currentEvent } = estado
  if (view === visaoAnterior && currentEvent === eventoAnterior) return

  // Visão nula = mesa desmontada ou partida nova (`start` zera a visão antes
  // do primeiro quadro).
  if (view === null) {
    visaoAnterior = null
    eventoAnterior = currentEvent
    useHistoricoDaLeitura.setState(EMPTY_STATS, true)
    return
  }

  let stats = useHistoricoDaLeitura.getState()
  // `currentEvent` é escrito junto com a visão DEPOIS dele (`consumeOne`), a
  // mesma leitura de turno que o painel fazia antes.
  if (currentEvent !== null && currentEvent !== eventoAnterior) {
    stats = reduceStats(stats, currentEvent, view.turn, view)
  }
  // Linha de base: sem ela a curva começaria no primeiro dano, e não na vida
  // inicial de cada assento.
  if (stats.samples.length === 0 && view.players.length >= 2) {
    stats = { ...stats, samples: [{ turn: view.turn, life: view.players.map((p) => p.life) }] }
  }

  visaoAnterior = view
  eventoAnterior = currentEvent
  if (stats !== useHistoricoDaLeitura.getState()) useHistoricoDaLeitura.setState(stats, true)
}

aplicar(useMatchStore.getState())
const desassinar = useMatchStore.subscribe(aplicar)

if (import.meta.hot) import.meta.hot.dispose(desassinar)
