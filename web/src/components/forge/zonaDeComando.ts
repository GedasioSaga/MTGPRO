/**
 * O que está na zona de comando de um jogador, separado em carta e efeito.
 *
 * A ponte manda a zona de comando do Forge inteira (`Tradutor.java`, o
 * `juntar(p.getCards(ZoneType.Command), ...)`), e ali o Forge não guarda só
 * cartas: Monarca, Iniciativa, Bênção da Cidade, emblemas e efeitos internos
 * ("Keyword Effects", "X's Effect") são `Card` de `GamePieceType.EFFECT`
 * (`Player.java::createMonarchEffect` e vizinhos). Contar tudo inflava o
 * número da célula da zona — "3" com um comandante só — e escondia QUEM é o
 * Monarca, que é a pergunta que a mesa inteira faz depois de um Palace Jailer.
 *
 * O Forge não diz qual é qual pelo protocolo (não há `gamePieceType` no
 * `CardView`). O que sobra para distinguir é o que ele escreve nessas cartas:
 * o NOME, fixo no código, e o TIPO, que carta de efeito não tem
 * (`new Card(id, null, game)` nasce com `CardType` vazio, e a ponte manda
 * `typeLine` "").
 */

import type { CardView } from '../../types/protocol'
import { nomeCurtoDoComandante } from './field/textoDoDanoDeComandante.ts'
import type { SeloDeComando } from './types'

/** Os nomes que o Forge dá às cartas de efeito (`Player.java`: createMonarchEffect, createInitiativeEffect, setBlessing). */
const NOME_DO_MONARCA = 'The Monarch'
const NOME_DA_INICIATIVA = 'The Initiative'
const NOME_DA_BENCAO = "City's Blessing"

/**
 * `SpellAbilityEffect.createEffect`: nome que começa com "Emblem" vira
 * emblema. Os roteiros escrevem "Emblem — Ajani, Adversary of Tyrants"; o
 * hífen comum também aparece em roteiro antigo.
 */
const PREFIXO_DE_EMBLEMA = /^Emblem\b\s*[—–-]?\s*/

/** Masmorra é carta sem baralho (`Types:Dungeon Undercity`), que o Forge põe na zona ao aventurar. */
const TIPO_DE_MASMORRA = /\bDungeon\b/

export type ClasseNoComando = 'comandante' | 'carta' | 'efeito' | SeloDeComando['tipo']

/** De que espécie é um objeto da zona de comando. */
export function classificarNoComando(carta: Pick<CardView, 'name' | 'typeLine' | 'isCommander'>): ClasseNoComando {
  if (carta.isCommander) return 'comandante'
  // Oculta: não há como saber. Conta como carta, que é o que a zona sempre contou.
  if (carta.name === null) return 'carta'
  if (carta.name === NOME_DO_MONARCA) return 'monarca'
  if (carta.name === NOME_DA_INICIATIVA) return 'iniciativa'
  if (carta.name === NOME_DA_BENCAO) return 'bencao'
  if (PREFIXO_DE_EMBLEMA.test(carta.name)) return 'emblema'
  const tipo = carta.typeLine === null ? '' : carta.typeLine.trim()
  if (TIPO_DE_MASMORRA.test(tipo)) return 'masmorra'
  // Toda carta impressa tem tipo; carta de efeito do motor nasce sem nenhum.
  return tipo === '' ? 'efeito' : 'carta'
}

/** "Emblem — Ajani, Adversary of Tyrants" -> "Ajani, Adversary of Tyrants"; sem nada depois, `null`. */
export function nomeDoEmblema(nome: string): string | null {
  const resto = nome.replace(PREFIXO_DE_EMBLEMA, '').trim()
  return resto === '' ? null : resto
}

export interface ZonaDeComandoLida {
  /** Comandantes que estão na zona, na ordem do motor. */
  comandantes: CardView[]
  /** Monarca, Iniciativa, masmorras, Bênção e emblemas — nesta ordem. */
  selos: SeloDeComando[]
  /** Cartas de verdade: comandantes e o que mais for carta impressa. */
  cartas: number
}

/** Lê a zona de comando já resolvida em cartas (`matchState.ts::resolve`). */
export function lerZonaDeComando(objetos: readonly CardView[]): ZonaDeComandoLida {
  const comandantes: CardView[] = []
  let cartas = 0
  let monarca = false
  let iniciativa = false
  let bencao = false
  const masmorras: string[] = []
  // Map guarda a ordem de chegada: o primeiro emblema ganho fica à esquerda.
  const emblemas = new Map<string | null, number>()

  for (const objeto of objetos) {
    const classe = classificarNoComando(objeto)
    switch (classe) {
      case 'comandante':
        comandantes.push(objeto)
        cartas++
        break
      case 'carta':
        cartas++
        break
      case 'monarca':
        monarca = true
        break
      case 'iniciativa':
        iniciativa = true
        break
      case 'bencao':
        bencao = true
        break
      case 'masmorra':
        if (objeto.name !== null) masmorras.push(objeto.name)
        break
      case 'emblema': {
        const nome = objeto.name === null ? null : nomeDoEmblema(objeto.name)
        emblemas.set(nome, (emblemas.get(nome) ?? 0) + 1)
        break
      }
      case 'efeito':
        break
    }
  }

  const selos: SeloDeComando[] = []
  if (monarca) selos.push({ tipo: 'monarca' })
  if (iniciativa) selos.push({ tipo: 'iniciativa' })
  for (const nome of masmorras) selos.push({ tipo: 'masmorra', nome })
  if (bencao) selos.push({ tipo: 'bencao' })
  for (const [nome, quantos] of emblemas) selos.push({ tipo: 'emblema', nome, quantos })
  return { comandantes, selos, cartas }
}

/** Mesmos selos, campo a campo — para o assento reaproveitar a referência entre quadros. */
export function mesmosSelos(a: readonly SeloDeComando[], b: readonly SeloDeComando[]): boolean {
  if (a === b) return true
  if (a.length !== b.length) return false
  return a.every((x, i) => {
    const y = b[i]
    if (y === undefined || x.tipo !== y.tipo) return false
    if (x.tipo === 'masmorra' && y.tipo === 'masmorra') return x.nome === y.nome
    if (x.tipo === 'emblema' && y.tipo === 'emblema') return x.nome === y.nome && x.quantos === y.quantos
    return true
  })
}

// ---------------------------------------------------------------------------
// Textos dos selos e do imposto (`field/SelosDeComando.tsx`)
// ---------------------------------------------------------------------------

/** CR 903.8: "+4" quando já custa mais; nada quando ainda sai pelo custo impresso. */
export function textoDoImposto(imposto: number | null): string | null {
  return imposto !== null && imposto > 0 ? `+${imposto}` : null
}

/** O texto do selo, curto o bastante para a pílula. */
export function rotuloDoSelo(selo: SeloDeComando): string {
  switch (selo.tipo) {
    case 'monarca':
      return 'Monarca'
    case 'iniciativa':
      return 'Iniciativa'
    case 'bencao':
      return 'Bênção da Cidade'
    case 'masmorra':
      return selo.nome
    case 'emblema': {
      // "Ajani, Adversary of Tyrants" -> "Ajani", a mesma regra do selo de dano de comandante.
      const curto = selo.nome === null ? 'Emblema' : nomeCurtoDoComandante(selo.nome)
      return selo.quantos > 1 ? `${curto} ×${selo.quantos}` : curto
    }
  }
}

/** A frase do `title`/leitor de tela: o que o selo É e o que ele faz na mesa. */
export function descricaoDoSelo(selo: SeloDeComando, jogador: string): string {
  switch (selo.tipo) {
    case 'monarca':
      return `${jogador} é o Monarca: compra 1 carta na etapa final; quem causar dano de combate a ele toma a coroa`
    case 'iniciativa':
      return `${jogador} tem a Iniciativa: avança na Undercity ao tomá-la e a cada manutenção; dano de combate nele passa a Iniciativa`
    case 'bencao':
      return `${jogador} tem a Bênção da Cidade (ascender): dura até o fim da partida`
    case 'masmorra':
      return `${jogador} está na masmorra ${selo.nome}`
    case 'emblema': {
      const de = selo.nome === null ? 'Emblema' : `Emblema de ${selo.nome}`
      return `${jogador}: ${de}${selo.quantos > 1 ? ` (${selo.quantos})` : ''}`
    }
  }
}
