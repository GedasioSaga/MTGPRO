/**
 * A conta do painel de divisão do dano de combate (`DivisaoDeDanoPanel.tsx`),
 * sem React: quanto falta dividir, o que cada "+" pode e a mesma regra que a
 * ponte confere (`DivisaoDeCombate.java::problema`). A ponte é a fonte de
 * verdade — divisão que passar aqui e não lá volta como `rejected` —; a regra
 * repetida aqui só existe para o painel não oferecer o que vai ser recusado.
 */
import type { DivisaoDeDanoDeCombate, ObjectId } from '../../../types/protocol'

/** Quanto vai a cada bloqueador (por id) e ao defensor. */
export interface ValoresDaDivisao {
  readonly porBloqueador: ReadonlyMap<ObjectId, number>
  readonly aoDefensor: number
}

/** A divisão padrão da ponte: o ponto de partida do painel e o botão "Padrão". */
export function divisaoPadrao(d: DivisaoDeDanoDeCombate): ValoresDaDivisao {
  const porBloqueador = new Map<ObjectId, number>()
  for (const b of d.blockers) porBloqueador.set(b.id, 0)
  for (const [id, dano] of d.defaultAssignment) {
    if (porBloqueador.has(id)) porBloqueador.set(id, Math.max(0, dano))
  }
  return { porBloqueador, aoDefensor: d.defender === null ? 0 : Math.max(0, d.defaultToDefender) }
}

export function totalDividido(v: ValoresDaDivisao): number {
  let soma = v.aoDefensor
  for (const dano of v.porBloqueador.values()) soma += dano
  return soma
}

/** Dano que ainda falta dividir; negativo quando passou do total. */
export function restante(d: DivisaoDeDanoDeCombate, v: ValoresDaDivisao): number {
  return d.damage - totalDividido(v)
}

/** Todo bloqueador já tem o letal (o defensor pode receber). */
export function todosLetais(d: DivisaoDeDanoDeCombate, v: ValoresDaDivisao): boolean {
  return d.blockers.every((b) => (v.porBloqueador.get(b.id) ?? 0) >= b.lethal)
}

/** `null` = soma 1 neste alvo; senão o porquê, para o `title` do botão. */
export function motivoParaNaoSomar(
  d: DivisaoDeDanoDeCombate,
  v: ValoresDaDivisao,
  alvo: ObjectId | 'defensor',
): string | null {
  if (restante(d, v) <= 0) return 'Todo o dano já foi dividido — tire de outro antes'
  if (alvo === 'defensor') {
    if (d.defender === null) return 'Sem atropelar, o dano não vai ao jogador'
    if (d.lethalBeforeDefender && !todosLetais(d, v)) return 'Antes do jogador, cada bloqueador precisa de dano letal'
    return null
  }
  if (!d.anyOrder) {
    for (const b of d.blockers) {
      if (b.id === alvo) return null
      if ((v.porBloqueador.get(b.id) ?? 0) < b.lethal) return `Em ordem: ${b.name ?? 'o anterior'} precisa de dano letal antes`
    }
  }
  return null
}

/** Soma (`delta` 1) ou tira (`-1`) um ponto do alvo, sem passar dos limites. */
export function ajustar(
  d: DivisaoDeDanoDeCombate,
  v: ValoresDaDivisao,
  alvo: ObjectId | 'defensor',
  delta: 1 | -1,
): ValoresDaDivisao {
  if (delta === 1 && motivoParaNaoSomar(d, v, alvo) !== null) return v
  if (alvo === 'defensor') {
    const novo = v.aoDefensor + delta
    return novo < 0 ? v : { porBloqueador: v.porBloqueador, aoDefensor: novo }
  }
  const atual = v.porBloqueador.get(alvo)
  if (atual === undefined) return v
  const novo = atual + delta
  if (novo < 0) return v
  const porBloqueador = new Map(v.porBloqueador)
  porBloqueador.set(alvo, novo)
  // Tirar o letal de um bloqueador desfaz o que dependia dele: o dano no
  // defensor (letal antes do jogador) volta para a conta do que falta.
  const aoDefensor = d.lethalBeforeDefender && novo < (d.blockers.find((b) => b.id === alvo)?.lethal ?? 0) ? 0 : v.aoDefensor
  return { porBloqueador, aoDefensor }
}

/**
 * A regra da ponte (`DivisaoDeCombate.java::problema`): `null` se a divisão
 * vale. As mensagens são as mesmas da ponte, para a recusa do servidor e o
 * aviso do painel dizerem a mesma coisa.
 */
export function problemaDaDivisao(d: DivisaoDeDanoDeCombate, v: ValoresDaDivisao): string | null {
  if (v.aoDefensor < 0) return 'dano negativo ao defensor'
  for (const b of d.blockers) {
    if ((v.porBloqueador.get(b.id) ?? 0) < 0) return `dano negativo em ${b.name ?? `carta ${b.id}`}`
  }
  const soma = totalDividido(v)
  if (soma !== d.damage) return `a divisão soma ${soma}, e o dano a dividir é ${d.damage}`
  if (v.aoDefensor > 0 && d.defender === null) return 'sem atropelar, o dano não pode ir ao jogador defensor'
  if (v.aoDefensor > 0 && d.lethalBeforeDefender) {
    for (const b of d.blockers) {
      if ((v.porBloqueador.get(b.id) ?? 0) < b.lethal) {
        return `antes do jogador, ${b.name ?? `carta ${b.id}`} precisa de dano letal (${b.lethal})`
      }
    }
  }
  if (!d.anyOrder) {
    let semLetal: (typeof d.blockers)[number] | null = null
    for (const b of d.blockers) {
      const recebe = v.porBloqueador.get(b.id) ?? 0
      if (semLetal !== null && recebe > 0) {
        return `em ordem: ${semLetal.name ?? `carta ${semLetal.id}`} precisa de dano letal (${semLetal.lethal}) antes de ${b.name ?? `carta ${b.id}`} receber dano`
      }
      if (semLetal === null && recebe < b.lethal) semLetal = b
    }
  }
  return null
}

/** O `assignments` do `AssignCombatDamageFrame`, na ordem dos bloqueadores. */
export function paraResposta(d: DivisaoDeDanoDeCombate, v: ValoresDaDivisao): [ObjectId, number][] {
  return d.blockers.map((b): [ObjectId, number] => [b.id, v.porBloqueador.get(b.id) ?? 0])
}
