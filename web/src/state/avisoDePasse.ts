/**
 * Quando a mesa deve dizer "Nada a fazer, passando".
 *
 * O motor passa a prioridade do humano SOZINHO quando ele não tem jogada:
 * no MTGPRO é `human.rs::vale_perguntar` (só sobrou "Passar"), no Forge é o
 * `YIELD_AUTO_PASS_NO_ACTIONS` do próprio Forge mais o cardápio da ponte
 * (`Cardapio.java`). Nenhum dos dois manda frame dizendo que passou — o
 * cliente só vê o passo andar sem pergunta nenhuma no meio. O auto-passe fica
 * (decisão do usuário em 12/10/2026); o que faltava era a tela dizer por que o
 * turno andou, porque em silêncio parece defeito.
 *
 * A regra lê o que a mesa ANIMA (o `stepChange`/`turnStart` consumido da
 * fila), não o que chegou no fio: o aviso aparece no instante em que o passo
 * muda na tela. Dois casos, os dois só para o jogador desta tela:
 *
 *  1. Ele fez uma jogada numa janela de prioridade (resposta que não é
 *     passar) e o passo mudou sem abrir janela nova para ele: gastou a mana,
 *     a mágica resolveu e a fase seguiu sozinha.
 *  2. Uma fase principal DO TURNO DELE terminou sem nenhuma janela: nada na
 *     mão para jogar, e a fase passou inteira sem perguntar.
 *
 * Pergunta que não é janela de prioridade (alvo, pagar, dividir, mulligan)
 * não conta nem como jogada nem como janela: é o meio de uma jogada.
 *
 * Puro — sem store, sem relógio —, para o `node --test`.
 */
import type { PlayerId, Step } from '../types/protocol'

/** As fases em que o jogador espera agir no próprio turno (CR 505). */
const FASES_PRINCIPAIS: readonly Step[] = ['PrecombatMain', 'PostcombatMain']

export interface RastroDoPasse {
  /** Jogou numa janela de prioridade e nenhuma janela nova abriu desde então. */
  jogouSemNovaJanela: boolean
  /** O passo que a mesa está mostrando (`null` antes do primeiro). */
  passo: Step | null
  /** De quem é o turno que a mesa está mostrando. */
  turnoDe: PlayerId | null
  /** Abriu janela de prioridade para o jogador no passo atual. */
  janelaNoPasso: boolean
}

export const RASTRO_VAZIO: RastroDoPasse = {
  jogouSemNovaJanela: false,
  passo: null,
  turnoDe: null,
  janelaNoPasso: false,
}

/** O que a store conta para a regra, na ordem em que acontece na tela. */
export type FatoDoPasse =
  /** A mesa inteira chegou (`init`): o ponto de partida. */
  | { tipo: 'mesa'; passo: Step; turnoDe: PlayerId }
  /** Uma pergunta COM opção de passar apareceu para o jogador. */
  | { tipo: 'janela' }
  /** O jogador respondeu uma janela de prioridade. */
  | { tipo: 'resposta'; passou: boolean }
  /** `turnStart` animado. */
  | { tipo: 'turno'; jogador: PlayerId }
  /** `stepChange` animado. */
  | { tipo: 'passo'; passo: Step }

export interface DepoisDoFato {
  rastro: RastroDoPasse
  /** Mostrar "Nada a fazer, passando" agora. */
  avisar: boolean
}

/** O passo que a mesa está deixando passou sozinho para o jogador `eu`? */
function passouSozinho(r: RastroDoPasse, eu: PlayerId): boolean {
  if (r.jogouSemNovaJanela) return true
  return r.turnoDe === eu && r.passo !== null && FASES_PRINCIPAIS.includes(r.passo) && !r.janelaNoPasso
}

export function registrarNoRastro(r: RastroDoPasse, fato: FatoDoPasse, eu: PlayerId): DepoisDoFato {
  switch (fato.tipo) {
    case 'mesa':
      return { rastro: { ...RASTRO_VAZIO, passo: fato.passo, turnoDe: fato.turnoDe }, avisar: false }
    case 'janela':
      return { rastro: { ...r, jogouSemNovaJanela: false, janelaNoPasso: true }, avisar: false }
    case 'resposta':
      return { rastro: { ...r, jogouSemNovaJanela: !fato.passou }, avisar: false }
    case 'turno':
      return {
        rastro: { ...RASTRO_VAZIO, turnoDe: fato.jogador },
        avisar: passouSozinho(r, eu),
      }
    case 'passo':
      // `stepChange` para o passo em que a mesa já está não é a mesa andando.
      if (fato.passo === r.passo) return { rastro: r, avisar: false }
      return {
        rastro: { ...r, jogouSemNovaJanela: false, passo: fato.passo, janelaNoPasso: false },
        avisar: passouSozinho(r, eu),
      }
  }
}
