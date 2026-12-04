/**
 * O modo de combate — atacar e bloquear — portado de `InputAttack.java` e
 * `InputBlock.java`.
 *
 * # O problema que isto resolve (defeito 9)
 *
 * O motor e o protocolo já validam ataque e bloqueio montados par a par
 * (`Game::validate_combat_action`, `DeclareAttackFrame`/`DeclareBlockFrame`)
 * — o buraco era só o cliente, que não mandava essas mensagens. E não dava
 * para tapar o buraco com o cardápio de `ChoiceFrame` de sempre:
 * `combat::attack_options`/`block_options` (combat.rs) ENUMERAM uma amostra
 * de combinações representativas, não o espaço todo — com três oponentes e
 * seis criaturas, "cada atacante no defensor que EU escolhi" quase certamente
 * não está na amostra. `block_options` documenta o mesmo buraco para
 * espalhamento com três ou mais atacantes (combat.rs:695-721). A única forma
 * de o jogador expressar a combinação exata que quer é montar par a par, e é
 * isso que este arquivo modela.
 *
 * # O fluxo (a bar)
 *
 * ATAQUE (`InputAttack.java:169-315`): clique num defensor (jogador ou
 * planeswalker) troca o "defensor corrente"; clique numa criatura própria
 * declara que ela ataca esse defensor — se ela já estava atacando outro
 * defensor, ela É REATRIBUÍDA (mesma criatura, um ataque só, CR 508.1a);
 * clique de novo na MESMA criatura enquanto ela ataca o defensor corrente
 * desfaz. Ao abrir, o primeiro defensor da lista já é o corrente
 * (`InputAttack.showMessage` chama `setCurrentDefender(defenders.getFirst())`
 * antes de esperar qualquer clique) — em duelo 1x1 isso já deixa o jogador
 * clicar direto nas criaturas, sem precisar escolher defensor primeiro.
 *
 * BLOQUEIO (`InputBlock.java:115-172`) é o gêmeo com os papéis trocados:
 * clique num atacante troca o "atacante corrente"; clique numa criatura
 * própria a atribui como bloqueadora dele — reatribuindo se ela já bloqueava
 * outro atacante (CR 509.1c, um bloqueador só bloqueia um atacante); clique
 * de novo desfaz. `InputBlock` também auto-seleciona um atacante inicial.
 *
 * # Por que é função pura
 *
 * Mesma razão de `modoAlvo.ts`: nada de React, nada de DOM, nada de rede.
 * Entra estado e evento, sai estado — testável sem navegador, e o que impede
 * a regra de "quem pode atacar quem" se espalhar por três componentes.
 *
 * # O que NÃO fica aqui
 *
 * Legalidade fina — voar, medo, "não pode ser bloqueada", Ameaçar exigindo
 * dois bloqueadores — é do motor (`combat::can_block`, `menace_ok`) e chega
 * pronta via `criaturasElegiveis`/`bloqueadoresElegiveis` (espelho exato de
 * `eligible_attackers`/`eligible_blockers`, que o servidor já filtrou) ou é
 * validada só na hora de mandar o frame (`Game::validate_combat_action`,
 * com `RejectedFrame` se o par proposto for ilegal mesmo assim — ver
 * `human.rs:esperar_combate`). Este arquivo só decide o que a tela ACENDE e
 * o que um clique FAZ com o que já foi dado como elegível; nunca decide se
 * algo É elegível.
 *
 * As duas exceções — `defensoresLegais` e `atacantesRelevantes` abaixo — não
 * são infração dessa regra: são espelho ESTRUTURAL de `attack_targets` e
 * `blockable_attackers`, que filtram por "de quem é" (jogador != atacante,
 * defensor == este jogador), não por regra de combate nenhuma. Sem elas o
 * cliente não teria COMO saber quem é defensor legal — o protocolo não manda
 * essa lista pronta (só `criaturasElegiveis` chega pronta, via
 * `CardView.isLegalTarget`; ver comentário de `defensoresLegais`).
 */

import type { Alvo } from './modoAlvo'
import {
  defenderObject,
  defenderPlayer,
  type Defender,
  type ObjectId,
  type PlayerId,
} from '../../../types/protocol.ts'

// ---------------------------------------------------------------------------
// Derivar candidatos a partir da visão (equivalente ESTRUTURAL do motor)
// ---------------------------------------------------------------------------

/** Um planeswalker/battle no campo — o bastante para saber de quem é. */
export interface PermanenteControlado {
  readonly id: ObjectId
  readonly controller: PlayerId
}

/** Um jogador na mesa — o bastante para saber se ainda está no jogo. */
export interface JogadorNaPartida {
  readonly id: PlayerId
  readonly hasLost: boolean
}

/**
 * Espelho de `attack_targets` (combat.rs:273-293): todo jogador que não é o
 * atacante e ainda não perdeu, mais todo planeswalker que o atacante não
 * controla. É TODA a função no motor — não há "não pode ser atacado" nem
 * redirecionamento modelados ali, então não há regra extra para reimplementar
 * aqui, só a mesma filtragem por dono.
 *
 * Precisa existir porque nada no protocolo manda "defensores legais" pronto:
 * `CardView.isLegalTarget`, durante `DeclareAttackers`, é só `eligible`
 * (`viewgen.rs:441`) — as CRIATURAS que podem atacar, não os alvos delas.
 */
export function defensoresLegais(
  atacante: PlayerId,
  jogadores: readonly JogadorNaPartida[],
  planeswalkers: readonly PermanenteControlado[],
): Defender[] {
  const deJogadores: Defender[] = jogadores
    .filter((j) => j.id !== atacante && !j.hasLost)
    .map((j) => ({ Player: j.id }))
  const deWalkers: Defender[] = planeswalkers
    .filter((p) => p.controller !== atacante)
    .map((p) => ({ Planeswalker: p.id }))
  return [...deJogadores, ...deWalkers]
}

/** Um atacante deste combate e quem ele está atacando. */
export interface AtacanteEmCombate {
  readonly id: ObjectId
  readonly atacando: Defender
}

function jogadorDefendidoPor(
  defensor: Defender,
  permanentes: readonly PermanenteControlado[],
): PlayerId | null {
  const jogador = defenderPlayer(defensor)
  if (jogador !== null) return jogador
  const id = defenderObject(defensor)
  if (id === null) return null
  return permanentes.find((p) => p.id === id)?.controller ?? null
}

/**
 * Espelho de `blockable_attackers` (combat.rs:553-565): só os atacantes cujo
 * defensor é ESTE jogador (ou permanente dele). Precisa existir porque
 * `Request::DeclareBlockers.attackers` chega com TODO atacante do combate,
 * sem filtrar por defensor (`turn.rs:580` manda `attackers.clone()`) — com
 * três ou quatro jogadores isso inclui gente que outro jogador está
 * atacando, que CR 509.1a proíbe este jogador de bloquear.
 */
export function atacantesRelevantes(
  jogador: PlayerId,
  atacantes: readonly AtacanteEmCombate[],
  permanentes: readonly PermanenteControlado[],
): ObjectId[] {
  return atacantes
    .filter((a) => jogadorDefendidoPor(a.atacando, permanentes) === jogador)
    .map((a) => a.id)
}

// ---------------------------------------------------------------------------
// Ataque
// ---------------------------------------------------------------------------

export interface ModoAtaque {
  readonly jogador: PlayerId
  /** Espelho exato de `eligible_attackers` — o servidor já filtrou. */
  readonly criaturasElegiveis: readonly ObjectId[]
  readonly defensores: readonly Defender[]
  readonly defensorCorrente: Defender | null
  /** `[criatura, defensor]`, na forma que `DeclareAttackFrame.assignments` espera. */
  readonly plano: readonly (readonly [ObjectId, Defender])[]
}

/** O que clicar em `alvo` faz agora, dado o estado do modo. */
export type AcaoDeClique =
  | { readonly tipo: 'nenhuma' }
  | { readonly tipo: 'escolheDefensor' }
  | { readonly tipo: 'atribui' }
  | { readonly tipo: 'desfaz' }

function mesmoDefensor(a: Defender, b: Defender): boolean {
  const jogadorDeA = defenderPlayer(a)
  if (jogadorDeA !== null) return defenderPlayer(b) === jogadorDeA
  return defenderObject(a) === defenderObject(b)
}

function defensorDoAlvo(alvo: Alvo, defensores: readonly Defender[]): Defender | null {
  if (alvo.tipo === 'jogador') {
    return defensores.find((d) => defenderPlayer(d) === alvo.id) ?? null
  }
  return defensores.find((d) => defenderObject(d) === alvo.id) ?? null
}

/**
 * Abre o modo de ataque. O primeiro defensor já nasce corrente
 * (`InputAttack.showMessage`), para o caso comum de duelo — um defensor só —
 * não obrigar o jogador a clicar nele antes de poder clicar nas criaturas.
 */
export function abrirAtaque(
  jogador: PlayerId,
  criaturasElegiveis: readonly ObjectId[],
  defensores: readonly Defender[],
): ModoAtaque {
  return {
    jogador,
    criaturasElegiveis,
    defensores,
    defensorCorrente: defensores[0] ?? null,
    plano: [],
  }
}

/** O que clicar em `alvo` faria agora — usado tanto para decidir quanto para acender. */
export function acaoDeCliqueAtaque(modo: ModoAtaque, alvo: Alvo): AcaoDeClique {
  if (defensorDoAlvo(alvo, modo.defensores) !== null) return { tipo: 'escolheDefensor' }
  if (alvo.tipo === 'carta' && modo.criaturasElegiveis.includes(alvo.id)) {
    if (modo.defensorCorrente === null) return { tipo: 'nenhuma' }
    const atual = modo.plano.find(([criatura]) => criatura === alvo.id)
    if (atual !== undefined && mesmoDefensor(atual[1], modo.defensorCorrente)) {
      return { tipo: 'desfaz' }
    }
    return { tipo: 'atribui' }
  }
  return { tipo: 'nenhuma' }
}

/** Esta carta/jogador está aceso agora — clicável de algum jeito? */
export function estaAcesoAtaque(modo: ModoAtaque | null, alvo: Alvo): boolean {
  if (modo === null) return false
  return acaoDeCliqueAtaque(modo, alvo).tipo !== 'nenhuma'
}

/**
 * Clique durante o ataque. Alvo fora de `criaturasElegiveis`/`defensores` é
 * IGNORADO, não é erro — mesma regra de `modoAlvo.escolher`: a mesa inteira
 * continua clicável durante o modo, e clicar em algo que não participa é uma
 * coisa que o jogador faz o tempo todo.
 */
export function clicarAtaque(modo: ModoAtaque, alvo: Alvo): ModoAtaque {
  const defensor = defensorDoAlvo(alvo, modo.defensores)
  if (defensor !== null) {
    return { ...modo, defensorCorrente: defensor }
  }
  if (alvo.tipo !== 'carta' || !modo.criaturasElegiveis.includes(alvo.id)) {
    return modo
  }
  if (modo.defensorCorrente === null) return modo // nenhum defensor escolhido ainda

  const atual = modo.plano.find(([criatura]) => criatura === alvo.id)
  if (atual !== undefined && mesmoDefensor(atual[1], modo.defensorCorrente)) {
    // Já ataca o defensor corrente: clique de novo desfaz (CR 508.1a — um
    // ataque por criatura, então "desfazer" é só tirar do plano).
    return { ...modo, plano: modo.plano.filter(([criatura]) => criatura !== alvo.id) }
  }
  // Ou não atacava nada, ou atacava OUTRO defensor — nos dois casos o clique
  // (re)declara para o defensor corrente. `InputAttack.declareAttacker` faz
  // o mesmo: `removeFromCombat` seguido de `addAttacker`.
  const semEstaCriatura = modo.plano.filter(([criatura]) => criatura !== alvo.id)
  return { ...modo, plano: [...semEstaCriatura, [alvo.id, modo.defensorCorrente]] }
}

/**
 * Shift+clique numa pilha de criaturas iguais: o clique na `clicada` vale para
 * a pilha inteira. O que a clicada faria decide para todas — se ela passaria a
 * atacar, todas as aptas atacam o defensor corrente; se ela deixaria de atacar,
 * todas saem. Quem não pode atacar (virada, enjoada) fica de fora, como no
 * clique simples.
 */
export function clicarAtaqueEmPilha(modo: ModoAtaque, clicada: ObjectId, pilha: readonly ObjectId[]): ModoAtaque {
  const acao = acaoDeCliqueAtaque(modo, { tipo: 'carta', id: clicada })
  if (modo.defensorCorrente === null || (acao.tipo !== 'atribui' && acao.tipo !== 'desfaz')) return modo
  const aptas = pilha.filter((id) => modo.criaturasElegiveis.includes(id))
  const semAPilha = modo.plano.filter(([criatura]) => !aptas.includes(criatura))
  if (acao.tipo === 'desfaz') return { ...modo, plano: semAPilha }
  const defensor = modo.defensorCorrente
  return { ...modo, plano: [...semAPilha, ...aptas.map((id): [ObjectId, Defender] => [id, defensor])] }
}

/** O plano montado até agora, pronto para `DeclareAttackFrame.assignments`. */
export function paresAtaque(modo: ModoAtaque): [ObjectId, Defender][] {
  return modo.plano.map(([criatura, defensor]) => [criatura, defensor])
}

/** Defensor que já recebe atacante, ou que é o corrente — sai do verde de "dá para atacar". */
export interface DefensorEscolhido {
  readonly tipo: 'escolhido'
  /** Quantas criaturas do plano atacam este defensor (0 no corrente ainda vazio). */
  readonly atacantes: number
  /** É o defensor corrente: a próxima criatura clicada vai nele. */
  readonly corrente: boolean
}

/** Como um defensor (retrato do jogador, planeswalker, batalha) aparece no ataque. */
export type EstadoDoDefensor = { readonly tipo: 'nenhum' } | { readonly tipo: 'atacavel' } | DefensorEscolhido

/**
 * O estado do defensor `alvo` no modo de ataque.
 *
 * O corrente conta como escolhido mesmo sem atacante: clicar no retrato é o
 * gesto de "vou atacar este", e sem resposta visível na hora o jogador não
 * sabe para quem a próxima criatura vai (relato de 04/12/2026: os dois
 * retratos no mesmo verde, o escolhido indistinguível). Quem já recebe
 * atacante continua escolhido quando o corrente muda para outro — é para lá
 * que as setas apontam.
 */
export function estadoDoDefensor(modo: ModoAtaque | null, alvo: Alvo): EstadoDoDefensor {
  if (modo === null) return { tipo: 'nenhum' }
  const defensor = defensorDoAlvo(alvo, modo.defensores)
  if (defensor === null) return { tipo: 'nenhum' }
  const atacantes = modo.plano.filter(([, d]) => mesmoDefensor(d, defensor)).length
  const corrente = modo.defensorCorrente !== null && mesmoDefensor(modo.defensorCorrente, defensor)
  if (atacantes === 0 && !corrente) return { tipo: 'atacavel' }
  return { tipo: 'escolhido', atacantes, corrente }
}

/** Leitura do selo de atacantes do defensor: "2 criaturas atacando Gosford". */
export function textoDosAtacantes(atacantes: number, defensor: string): string {
  return `${atacantes} ${atacantes === 1 ? 'criatura atacando' : 'criaturas atacando'} ${defensor}`
}

/** Os defensores escolhidos agora, separados em retrato (jogador) e carta (planeswalker/batalha). */
export interface DefensoresEscolhidos {
  readonly jogadores: ReadonlyMap<PlayerId, DefensorEscolhido>
  readonly cartas: ReadonlyMap<ObjectId, DefensorEscolhido>
}

/** `estadoDoDefensor` de cada defensor do modo, só os escolhidos — o que a mesa pinta de laranja. */
export function defensoresEscolhidos(modo: ModoAtaque | null): DefensoresEscolhidos {
  const jogadores = new Map<PlayerId, DefensorEscolhido>()
  const cartas = new Map<ObjectId, DefensorEscolhido>()
  if (modo === null) return { jogadores, cartas }
  for (const defensor of modo.defensores) {
    const jogador = defenderPlayer(defensor)
    const objeto = defenderObject(defensor)
    const alvo: Alvo | null =
      jogador !== null ? { tipo: 'jogador', id: jogador } : objeto !== null ? { tipo: 'carta', id: objeto } : null
    if (alvo === null) continue
    const estado = estadoDoDefensor(modo, alvo)
    if (estado.tipo !== 'escolhido') continue
    if (alvo.tipo === 'jogador') jogadores.set(alvo.id, estado)
    else cartas.set(alvo.id, estado)
  }
  return { jogadores, cartas }
}

// ---------------------------------------------------------------------------
// Bloqueio
// ---------------------------------------------------------------------------

export interface ModoBloqueio {
  readonly jogador: PlayerId
  /** Só os atacantes que miram este jogador — já passou por `atacantesRelevantes`. */
  readonly atacantes: readonly ObjectId[]
  /** Espelho exato de `eligible_blockers`. */
  readonly bloqueadoresElegiveis: readonly ObjectId[]
  readonly atacanteCorrente: ObjectId | null
  /** `[bloqueador, atacante]`, na forma que `DeclareBlockFrame.assignments` espera. */
  readonly plano: readonly (readonly [ObjectId, ObjectId])[]
}

/**
 * Abre o modo de bloqueio. `InputBlock` auto-seleciona o primeiro atacante
 * que tem ALGUM bloqueador legal (`CombatUtil.canBlock` par a par) — checar
 * isso aqui reimplementaria voar/medo/etc., que é exatamente o que este
 * arquivo não faz. Selecionar o primeiro atacante da lista, sem esse filtro,
 * é o mesmo ponto de partida (o jogador troca com um clique se for o caso
 * errado) sem precisar da regra fina.
 */
export function abrirBloqueio(
  jogador: PlayerId,
  atacantes: readonly ObjectId[],
  bloqueadoresElegiveis: readonly ObjectId[],
): ModoBloqueio {
  return {
    jogador,
    atacantes,
    bloqueadoresElegiveis,
    atacanteCorrente: atacantes[0] ?? null,
    plano: [],
  }
}

export function acaoDeCliqueBloqueio(modo: ModoBloqueio, alvo: Alvo): AcaoDeClique {
  if (alvo.tipo !== 'carta') return { tipo: 'nenhuma' }
  if (modo.atacantes.includes(alvo.id)) return { tipo: 'escolheDefensor' }
  if (modo.bloqueadoresElegiveis.includes(alvo.id)) {
    if (modo.atacanteCorrente === null) return { tipo: 'nenhuma' }
    const atual = modo.plano.find(([bloqueador]) => bloqueador === alvo.id)
    if (atual !== undefined && atual[1] === modo.atacanteCorrente) return { tipo: 'desfaz' }
    return { tipo: 'atribui' }
  }
  return { tipo: 'nenhuma' }
}

export function estaAcesoBloqueio(modo: ModoBloqueio | null, alvo: Alvo): boolean {
  if (modo === null) return false
  return acaoDeCliqueBloqueio(modo, alvo).tipo !== 'nenhuma'
}

/**
 * Clique durante o bloqueio. Mesma regra de "fora do elegível é ignorado" do
 * ataque. Um bloqueador que já bloqueava OUTRO atacante é reatribuído ao
 * atacante corrente (CR 509.1c — um bloqueador, um atacante só); um atacante
 * pode ganhar vários bloqueadores (CR 509.1b não limita o outro lado).
 */
export function clicarBloqueio(modo: ModoBloqueio, alvo: Alvo): ModoBloqueio {
  if (alvo.tipo !== 'carta') return modo
  if (modo.atacantes.includes(alvo.id)) {
    return { ...modo, atacanteCorrente: alvo.id }
  }
  if (!modo.bloqueadoresElegiveis.includes(alvo.id)) return modo
  if (modo.atacanteCorrente === null) return modo // nenhum atacante escolhido ainda

  const atual = modo.plano.find(([bloqueador]) => bloqueador === alvo.id)
  if (atual !== undefined && atual[1] === modo.atacanteCorrente) {
    return { ...modo, plano: modo.plano.filter(([bloqueador]) => bloqueador !== alvo.id) }
  }
  const semEsteBloqueador = modo.plano.filter(([bloqueador]) => bloqueador !== alvo.id)
  return { ...modo, plano: [...semEsteBloqueador, [alvo.id, modo.atacanteCorrente]] }
}

/** O plano montado até agora, pronto para `DeclareBlockFrame.assignments`. */
export function paresBloqueio(modo: ModoBloqueio): [ObjectId, ObjectId][] {
  return modo.plano.map(([bloqueador, atacante]) => [bloqueador, atacante])
}
