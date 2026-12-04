/**
 * O que o Forge guarda e a carta sozinha não mostrava.
 *
 * Marcadores do jogador: só o veneno chegava; energia (Aetherworks Marvel),
 * experiência (Meren of Clan Nel Toth), rad e ingresso sumiam. O veneno segue
 * na gota da barra de vida; o resto vira pílula no canto do assento.
 *
 * Exílio vinculado: com Oblivion Ring ou Hostage Taker ninguém sabia qual
 * carta volta quando o encantamento sai, nem qual dá para lançar. O detalhe
 * diz "Exilada por X" na exilada e "Exilou: ..." em quem exilou.
 *
 * Escolhas ao entrar: tipo (Vanquisher's Banner, Herald's Horn), cor, carta
 * nomeada (Pithing Needle) e jogador (Stuffy Doll).
 */
import type { CardView, ObjectId } from '../../types/protocol'
import { nomeDoAssento } from './estadoNaMesa.ts'
import type { NomesDaMesa } from './estadoNaMesa.ts'
import type { MarcadorDoJogador } from './types'

/** Rótulo de cada marcador de jogador que o Forge conhece; o resto sai com o nome dele. */
const ROTULO_DO_MARCADOR: Readonly<Record<string, string>> = {
  Energy: 'Energia',
  Experience: 'Experiência',
  Rad: 'Rad',
  Ticket: 'Ingresso',
}

/** O veneno já tem lugar próprio (a gota na barra de vida). */
const MARCADOR_COM_LUGAR_PROPRIO = 'Poison'

const COR_ESCOLHIDA: Readonly<Record<string, string>> = {
  white: 'branco',
  blue: 'azul',
  black: 'preto',
  red: 'vermelho',
  green: 'verde',
  colorless: 'incolor',
}

/** Os marcadores do jogador com valor, menos o veneno, na ordem em que chegaram. */
export function marcadoresDoJogador(counters: readonly (readonly [string, number])[] | undefined): MarcadorDoJogador[] {
  if (counters === undefined) return []
  return counters
    .filter(([chave, valor]) => valor !== 0 && chave !== MARCADOR_COM_LUGAR_PROPRIO)
    .map(([chave, valor]) => ({ chave, rotulo: ROTULO_DO_MARCADOR[chave] ?? chave, valor }))
}

export function mesmosMarcadores(a: readonly MarcadorDoJogador[], b: readonly MarcadorDoJogador[]): boolean {
  if (a === b) return true
  if (a.length !== b.length) return false
  return a.every((m, i) => m.chave === b[i]?.chave && m.valor === b[i]?.valor)
}

function nomeDaCarta(card: CardView | undefined, seAusente: string): string {
  if (card === undefined) return seAusente
  return card.name ?? 'carta virada para baixo'
}

/**
 * As linhas extras do detalhe da carta: exílio vinculado e escolhas ao entrar.
 * `porId` é o índice da mesa; a reversa ("Exilou") varre as cartas à vista.
 */
export function linhasDeInfo(card: CardView, porId: Readonly<Record<ObjectId, CardView>>, nomes: NomesDaMesa): string[] {
  const linhas: string[] = []
  const exilou = card.exiledWith
  if (exilou !== undefined && exilou !== null) {
    linhas.push(`Exilada por ${nomeDaCarta(porId[exilou], 'outra carta')}`)
  }
  const presas = Object.values(porId).filter((c) => c.exiledWith === card.id)
  if (presas.length > 0) {
    linhas.push(`Exilou: ${presas.map((c) => nomeDaCarta(c, '')).join(', ')}`)
  }
  for (const escolha of escolhasAoEntrar(card, nomes)) linhas.push(`${escolha.rotulo}: ${escolha.valor}`)
  return linhas
}

/** Uma escolha feita ao entrar: o que foi escolhido e o valor ("Tipo escolhido", "Myr"). */
export interface EscolhaAoEntrar {
  rotulo: string
  valor: string
}

/**
 * As escolhas ao entrar, na ordem do detalhe. O detalhe as escreve por
 * extenso; o selo da carta no campo (`play/selosDaCarta.ts`) junta só os valores.
 */
export function escolhasAoEntrar(card: CardView, nomes: NomesDaMesa): EscolhaAoEntrar[] {
  const escolhas: EscolhaAoEntrar[] = []
  if (card.chosenType !== undefined && card.chosenType !== null && card.chosenType !== '') {
    escolhas.push({ rotulo: 'Tipo escolhido', valor: card.chosenType })
  }
  const cores = card.chosenColors ?? []
  if (cores.length > 0) {
    escolhas.push({
      rotulo: cores.length === 1 ? 'Cor escolhida' : 'Cores escolhidas',
      valor: cores.map((c) => COR_ESCOLHIDA[c.toLowerCase()] ?? c).join(', '),
    })
  }
  const nomeadas = card.namedCards ?? []
  if (nomeadas.length > 0) {
    escolhas.push({ rotulo: nomeadas.length === 1 ? 'Carta nomeada' : 'Cartas nomeadas', valor: nomeadas.join(', ') })
  }
  const escolhido = card.chosenPlayer
  if (escolhido !== undefined && escolhido !== null) {
    escolhas.push({ rotulo: 'Jogador escolhido', valor: nomeDoAssento(escolhido, nomes) })
  }
  return escolhas
}
