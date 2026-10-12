/**
 * As linhas do log da partida: lidas, acumuladas e ligadas às cartas que
 * citam. Puro, para ter teste; quem liga isto à store é `historicoDoLog.ts`.
 *
 * DE ONDE VEM O TEXTO. O motor manda pronto, em `GameView.logTail`, as últimas
 * N linhas do log dele — o cliente não monta frase nenhuma:
 *
 * - motor MTGPRO: `"T{turno} {passo}: {texto}"` (`viewgen.rs:128`), com o
 *   texto já em português ("joga Mountain", "lança Mogg Fanatic");
 * - motor do Forge: a mensagem crua do `GameLogEntry`
 *   (`Tradutor.java::caudaDoLog`), que cita objeto como `"Nome (123)"`.
 *
 * COMO A CARTA CHEGA NA LINHA. Quando o texto traz o id do objeto (Forge),
 * casa pelo id — exato, e é o mesmo dado que `match.byId` indexa. O motor
 * MTGPRO não põe id no texto: `LogEntry` guarda só a frase (o campo `event`
 * existe mas nenhum `push_log` o preenche), e `viewgen.rs` só manda a frase.
 * Para ele a linha é lida contra um DICIONÁRIO dos nomes das cartas que esta
 * partida já mostrou — nome exato, maior primeiro, em fronteira de palavra,
 * com os nomes dos jogadores bloqueados. Não é regex sobre a gramática da
 * frase: "joga X", "X ataca Y" e "X causa 2 de dano a Y" casam igual, e uma
 * frase nova do motor não quebra nada.
 *
 * A resolução acontece UMA vez, quando a linha chega, com a visão daquele
 * instante — é quando a carta citada está garantidamente à vista (acabou de
 * ser jogada, de atacar, de ir ao cemitério).
 */

import type { CardView, ObjectId } from '../../../types/protocol'

// ---------------------------------------------------------------------------
// Leitura de uma linha
// ---------------------------------------------------------------------------

export type LinhaLida =
  /** Marco de começo de turno. */
  | { tipo: 'turno'; turno: number; jogador: string | null }
  | {
      tipo: 'acao'
      turno: number | null
      /** Rótulo do passo como o motor escreve ("Main 1"); `null` no Forge. */
      passo: string | null
      /** O texto sem o prefixo de turno e passo. */
      texto: string
    }

/** `"T12 Declare Attackers: Raging Goblin ataca ..."` — `viewgen.rs:128`. */
const PREFIXO_MTGPRO = /^T(\d+) ([A-Za-z0-9 ]+?): ([\s\S]*)$/
/** `"turno 12 — Goblin Onslaught"`, a linha que o motor grava no Untap. */
const TURNO_MTGPRO = /^turno (\d+)(?: — (.+))?$/
/** `"Turn 11 (Player)"` — `VLog.java:222-224`. */
const TURNO_FORGE = /^Turn (\d+)(?: \((.+)\))?/

export function lerLinha(bruta: string): LinhaLida {
  const prefixo = PREFIXO_MTGPRO.exec(bruta)
  if (prefixo !== null) {
    const turno = Number(prefixo[1])
    const texto = prefixo[3]
    const marco = TURNO_MTGPRO.exec(texto)
    if (marco !== null) return { tipo: 'turno', turno: Number(marco[1]), jogador: marco[2] ?? null }
    return { tipo: 'acao', turno, passo: prefixo[2], texto }
  }
  const forge = TURNO_FORGE.exec(bruta)
  if (forge !== null) return { tipo: 'turno', turno: Number(forge[1]), jogador: forge[2] ?? null }
  return { tipo: 'acao', turno: null, passo: null, texto: bruta }
}

/**
 * Sigla do passo, a MESMA da trilha de fases da mesa (`PHASE_TRACK` em
 * `forge/types.ts`), para que "DA" no log e "DA" na trilha sejam lidos como a
 * mesma coisa. As chaves são os rótulos de `Step::label` (`event.rs:188`). O
 * Untap não tem degrau na trilha — no Forge ninguém recebe prioridade nele —,
 * então ganha a sigla óbvia.
 */
const SIGLA_DO_PASSO: Readonly<Record<string, string>> = {
  Untap: 'UT',
  Upkeep: 'UP',
  Draw: 'DR',
  'Main 1': 'M1',
  'Begin Combat': 'BC',
  'Declare Attackers': 'DA',
  'Declare Blockers': 'DB',
  'First Strike Damage': 'FS',
  'Combat Damage': 'CD',
  'End Combat': 'EC',
  'Main 2': 'M2',
  'End Step': 'ET',
  Cleanup: 'CL',
}

export function siglaDoPasso(passo: string): string {
  return SIGLA_DO_PASSO[passo] ?? passo.slice(0, 2).toUpperCase()
}

// ---------------------------------------------------------------------------
// Dicionário de nomes
// ---------------------------------------------------------------------------

/**
 * Os nomes de carta que esta partida já mostrou, indexados pela primeira
 * palavra: a leitura de uma linha anda palavra a palavra e só compara nome
 * inteiro contra os poucos candidatos que começam com aquela palavra.
 *
 * MUTÁVEL de propósito (`registrarCartas`): é estado interno de quem acumula,
 * atualizado a cada `GameView`, e nunca vai para render.
 */
export interface IndiceDeNomes {
  /** Primeira palavra (sem pontuação final) → nomes, do mais longo ao mais curto. */
  readonly porPrimeiraPalavra: Map<string, string[]>
  /** Nome → a carta mais recente vista com ele, de preferência com arte. */
  readonly cartaPorNome: Map<string, CardView>
}

export function novoIndice(): IndiceDeNomes {
  return { porPrimeiraPalavra: new Map(), cartaPorNome: new Map() }
}

const PONTUACAO_FINAL = /[.,;:!?)\]]+$/u
const LETRA_OU_DIGITO = /[\p{L}\p{N}]/u

function chaveDaPalavra(palavra: string): string {
  return palavra.replace(PONTUACAO_FINAL, '')
}

/** Registra as cartas de uma visão. Carta oculta (`name` nulo) não entra. */
export function registrarCartas(indice: IndiceDeNomes, cartas: readonly CardView[]): void {
  for (const carta of cartas) {
    const nome = carta.name
    if (nome === null || nome.length === 0 || carta.faceDown) continue
    const anterior = indice.cartaPorNome.get(nome)
    // Uma cópia sem arte não substitui uma com arte: a miniatura precisa dela.
    if (anterior === undefined || carta.artKey !== null || anterior.artKey === null) {
      indice.cartaPorNome.set(nome, carta)
    }
    if (anterior !== undefined) continue
    const chave = chaveDaPalavra(nome.split(' ')[0])
    if (chave.length === 0) continue
    const lista = indice.porPrimeiraPalavra.get(chave)
    if (lista === undefined) {
      indice.porPrimeiraPalavra.set(chave, [nome])
    } else {
      lista.push(nome)
      lista.sort((a, b) => b.length - a.length)
    }
  }
}

function ehFronteira(texto: string, posicao: number): boolean {
  if (posicao <= 0 || posicao >= texto.length) return true
  return !LETRA_OU_DIGITO.test(texto[posicao])
}

/** Trechos ocupados por nome de jogador: nenhuma carta casa começando dentro deles. */
function trechosDeJogadores(texto: string, jogadores: readonly string[]): Array<[number, number]> {
  const trechos: Array<[number, number]> = []
  for (const nome of jogadores) {
    if (nome.length === 0) continue
    let de = texto.indexOf(nome)
    while (de !== -1) {
      trechos.push([de, de + nome.length])
      de = texto.indexOf(nome, de + nome.length)
    }
  }
  return trechos
}

/** Nomes de carta citados no texto, na ordem em que aparecem, sem repetir. */
export function nomesCitados(texto: string, indice: IndiceDeNomes, jogadores: readonly string[]): string[] {
  const bloqueados = trechosDeJogadores(texto, jogadores)
  const achados: string[] = []
  let i = 0
  while (i < texto.length) {
    const comecaPalavra = LETRA_OU_DIGITO.test(texto[i]) && (i === 0 || !LETRA_OU_DIGITO.test(texto[i - 1]))
    if (!comecaPalavra) {
      i += 1
      continue
    }
    const bloqueio = bloqueados.find(([de, ate]) => i >= de && i < ate)
    if (bloqueio !== undefined) {
      i = bloqueio[1]
      continue
    }
    const fimDaPalavra = texto.indexOf(' ', i)
    const palavra = texto.slice(i, fimDaPalavra === -1 ? texto.length : fimDaPalavra)
    const candidatos = indice.porPrimeiraPalavra.get(chaveDaPalavra(palavra))
    const nome = candidatos?.find((c) => texto.startsWith(c, i) && ehFronteira(texto, i + c.length))
    if (nome !== undefined) {
      if (!achados.includes(nome)) achados.push(nome)
      i += nome.length
      continue
    }
    i += Math.max(1, palavra.length)
  }
  return achados
}

/** `"Nome da carta (123)"` — o id que o Forge escreve. O nome pode ter vírgula e apóstrofo, então só se ancora no `(dígitos)`. */
const ID_NO_TEXTO = /\((\d+)\)/g

function idsCitados(texto: string): ObjectId[] {
  const ids: ObjectId[] = []
  for (const achado of texto.matchAll(ID_NO_TEXTO)) ids.push(Number(achado[1]))
  return ids
}

/**
 * As cartas que uma linha cita, uma por nome. Id no texto vence (é exato);
 * sem id, o dicionário de nomes. Marco de turno não cita carta: o nome nele é
 * o do jogador.
 */
export function cartasCitadas(
  lida: LinhaLida,
  bruta: string,
  indice: IndiceDeNomes,
  porId: Readonly<Record<ObjectId, CardView>>,
  jogadores: readonly string[],
): CardView[] {
  if (lida.tipo === 'turno') return []

  const porIdNoTexto: CardView[] = []
  for (const id of idsCitados(bruta)) {
    const carta = porId[id]
    if (carta === undefined || carta.name === null) continue
    if (porIdNoTexto.some((c) => c.name === carta.name)) continue
    porIdNoTexto.push(carta)
  }
  if (porIdNoTexto.length > 0) return porIdNoTexto

  const cartas: CardView[] = []
  for (const nome of nomesCitados(lida.texto, indice, jogadores)) {
    const carta = indice.cartaPorNome.get(nome)
    if (carta !== undefined) cartas.push(carta)
  }
  return cartas
}

// ---------------------------------------------------------------------------
// Acúmulo
// ---------------------------------------------------------------------------

export interface EntradaDoLog {
  /**
   * Posição absoluta desde o começo da partida. É a chave do React e a
   * paridade da zebra: com o índice da janela, cada linha nova trocava a
   * chave e a cor de TODAS as outras.
   */
  seq: number
  bruta: string
  lida: LinhaLida
  /** Cartas citadas, uma por nome, na ordem do texto. */
  cartas: readonly CardView[]
  /** O passo mudou desde a linha anterior: só então a sigla aparece. */
  mostraPasso: boolean
}

export interface HistoricoDoLog {
  entradas: readonly EntradaDoLog[]
  proximoSeq: number
}

export const HISTORICO_VAZIO: HistoricoDoLog = { entradas: [], proximoSeq: 0 }

/**
 * Quantas linhas novas a cauda traz. O motor manda as últimas N linhas a cada
 * visão, então visões seguidas se sobrepõem: o maior sufixo do que já temos
 * que é prefixo da cauda é o que já foi contado. Sem sobreposição (o servidor
 * pulou mais de N linhas entre duas visões), a cauda inteira é nova.
 */
export function linhasNovas(entradas: readonly EntradaDoLog[], cauda: readonly string[]): number {
  const maximo = Math.min(entradas.length, cauda.length)
  for (let sobreposicao = maximo; sobreposicao > 0; sobreposicao -= 1) {
    let casa = true
    for (let i = 0; i < sobreposicao; i += 1) {
      if (entradas[entradas.length - sobreposicao + i].bruta !== cauda[i]) {
        casa = false
        break
      }
    }
    if (casa) return cauda.length - sobreposicao
  }
  return cauda.length
}

/** Até quantas linhas a janela recua para começar num marco de turno. */
const RECUO_ATE_O_MARCO = 40

/**
 * Onde começa a janela das últimas `tamanho` linhas. Recua até o marco de
 * turno mais próximo (se estiver perto), para a primeira linha visível não
 * aparecer sem saber de quem era a vez.
 */
export function inicioDaJanela(entradas: readonly EntradaDoLog[], tamanho: number): number {
  const inicio = Math.max(0, entradas.length - tamanho)
  const limite = Math.max(0, inicio - RECUO_ATE_O_MARCO)
  for (let i = inicio; i >= limite; i -= 1) {
    if (entradas[i]?.lida.tipo === 'turno') return i
  }
  return inicio
}

function passoMudou(anterior: EntradaDoLog | undefined, lida: LinhaLida): boolean {
  if (lida.tipo !== 'acao' || lida.passo === null) return false
  if (anterior === undefined || anterior.lida.tipo !== 'acao') return true
  return anterior.lida.passo !== lida.passo || anterior.lida.turno !== lida.turno
}

/**
 * Junta a cauda de uma visão ao histórico. Devolve o MESMO objeto quando não
 * há linha nova — quem assina compara por identidade e não re-renderiza.
 */
export function acumularCauda(
  historico: HistoricoDoLog,
  cauda: readonly string[],
  citadas: (lida: LinhaLida, bruta: string) => CardView[],
  teto: number,
): HistoricoDoLog {
  const novas = linhasNovas(historico.entradas, cauda)
  if (novas === 0) return historico

  const entradas = historico.entradas.slice()
  let seq = historico.proximoSeq
  for (const bruta of cauda.slice(cauda.length - novas)) {
    const lida = lerLinha(bruta)
    entradas.push({
      seq,
      bruta,
      lida,
      cartas: citadas(lida, bruta),
      mostraPasso: passoMudou(entradas[entradas.length - 1], lida),
    })
    seq += 1
  }
  return {
    entradas: entradas.length > teto ? entradas.slice(entradas.length - teto) : entradas,
    proximoSeq: seq,
  }
}
