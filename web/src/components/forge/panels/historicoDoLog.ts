/**
 * O log da partida inteira, acumulado fora do painel.
 *
 * Por que fora: o dock só monta a aba ATIVA, então um acúmulo dentro de
 * `LogPanel` recomeçava do zero cada vez que o jogador olhava outra aba e
 * voltava — e o painel só tinha as 30 linhas que o motor manda por visão.
 * Aqui a assinatura vale desde o carregamento do módulo e junta cada
 * `view.logTail` (ver `linhasDoLog.ts`) num histórico com posição absoluta.
 *
 * Não lê `matchStore.log`: aquele mistura a cauda da visão com o texto dos
 * eventos `log`, que chega sem o prefixo de turno e duplica linhas.
 */

import { create } from 'zustand'
import { useMatchStore } from '../../../state/matchStore'
import type { GameView } from '../../../types/protocol'
import { acumularCauda, cartasCitadas, HISTORICO_VAZIO, novoIndice, registrarCartas } from './linhasDoLog'
import type { HistoricoDoLog, IndiceDeNomes } from './linhasDoLog'

/** Linhas guardadas. Uma partida longa de duelo passa de 600; o começo dela já não é lido. */
const TETO_DE_LINHAS = 600

export const useHistoricoDoLog = create<HistoricoDoLog>(() => HISTORICO_VAZIO)

let indice: IndiceDeNomes = novoIndice()
let ultimaVisao: GameView | null = null

function aplicar(view: GameView | null, porId: Parameters<typeof cartasCitadas>[3]): void {
  if (view === ultimaVisao) return
  ultimaVisao = view
  // Visão nula = mesa desmontada ou partida nova começando (`start` zera a
  // visão antes do primeiro quadro): o histórico da anterior não continua.
  if (view === null) {
    indice = novoIndice()
    useHistoricoDoLog.setState(HISTORICO_VAZIO, true)
    return
  }
  registrarCartas(indice, view.cards)
  const jogadores = view.players.map((p) => p.name)
  const atual = useHistoricoDoLog.getState()
  const proximo = acumularCauda(
    atual,
    view.logTail,
    (lida, bruta) => cartasCitadas(lida, bruta, indice, porId, jogadores),
    TETO_DE_LINHAS,
  )
  if (proximo !== atual) useHistoricoDoLog.setState(proximo, true)
}

// A mesa congelada de `?fixture=` entra na store ANTES deste módulo carregar;
// sem esta leitura inicial ela apareceria com o log vazio.
aplicar(useMatchStore.getState().view, useMatchStore.getState().cards)
const desassinar = useMatchStore.subscribe((s) => aplicar(s.view, s.cards))

if (import.meta.hot) import.meta.hot.dispose(desassinar)
