/**
 * Contas puras da grade de baralhos do lobby (`GradeDeBaralhos.tsx`; o nome
 * difere do componente porque `gradeDeBaralhos.ts` colide com ele em disco que
 * não distingue caixa, como o do Windows): quem
 * aparece no formato escolhido, que carta vai na janela da caixa e o que a
 * base da caixa diz.
 *
 * Fora do componente para o `node --test` alcançar sem bundler — por isso os
 * imports de VALOR levam a extensão `.ts`, no padrão de `lobby.ts`.
 */
import type { DeckInfo } from '../../net/api'
import type { Baralho } from '../editor/deckModel.ts'
import { arteDaCapa, entradaDeCapa } from '../editor/capaDoBaralho.ts'
import {
  DESTAQUE_DO_CATALOGO,
  comandanteDoDeck,
  deckIsLegal,
  deckViolations,
  rotuloDeCartas,
  totalDeCartas,
} from './lobby.ts'

// ---------------------------------------------------------------------------
// Quem aparece
// ---------------------------------------------------------------------------

/** A grade de um assento, já separada pelo formato. */
export interface GradeDoFormato {
  /**
   * A grade principal, na ordem da lista: os que servem no formato e, mesmo
   * fora dele, o baralho que o assento já tem escolhido (ver
   * `separarPorFormato`).
   */
  principais: readonly DeckInfo[]
  /** Fora do formato e fora da grade principal: só aparecem com "Mostrar". */
  foraDoFormato: readonly DeckInfo[]
  /** Quantos servem no formato. Zero é o estado vazio da grade. */
  validos: number
}

/**
 * Separa os baralhos pelo formato, com a mesma legalidade que gera a linha
 * vermelha (`deckIsLegal`/`deckViolations`): quem não serve sai da grade
 * principal e só volta com "Mostrar N fora do formato".
 *
 * A exceção é o baralho que o assento JÁ tem escolhido: ele fica na grade
 * principal mesmo fora do formato, no lugar dele na lista, com o motivo em
 * vermelho. Trocar de formato já leva cada assento ao primeiro baralho legal
 * (`MatchSetup.chooseFormat`), então isto só acontece quando a escolha foi
 * deliberada (o "Jogar" do Editor com um baralho incompleto, ou um baralho
 * escolhido com "Mostrar" ligado) ou quando nenhum baralho serve. Nos dois
 * casos, trocar sozinho apagaria uma escolha do jogador; esconder deixaria o
 * botão de iniciar travado por um baralho que a tela não mostra.
 */
export function separarPorFormato(
  decks: readonly DeckInfo[],
  formatSlug: string,
  escolhido: string | undefined,
): GradeDoFormato {
  const principais: DeckInfo[] = []
  const foraDoFormato: DeckInfo[] = []
  let validos = 0
  for (const deck of decks) {
    const legal = deckIsLegal(deck, formatSlug)
    if (legal) validos += 1
    if (legal || deck.id === escolhido) principais.push(deck)
    else foraDoFormato.push(deck)
  }
  return { principais, foraDoFormato, validos }
}

/** O texto do controle que revela os baralhos fora do formato. */
export function rotuloDoMostrar(quantos: number, mostrando: boolean): string {
  return mostrando ? `Ocultar ${quantos} fora do formato` : `Mostrar ${quantos} fora do formato`
}

// ---------------------------------------------------------------------------
// A janela da caixa
// ---------------------------------------------------------------------------

/**
 * A carta da janela. `arte` já pronta quando o Editor guardou a imagem
 * (recorte da impressão escolhida); `null` manda resolver o recorte pelo nome
 * (`card/artLookup.ts`, em lote contra o catálogo local).
 */
export interface CapaDoDeck {
  nome: string
  arte: string | null
}

/**
 * A capa da caixa no lobby, pela MESMA regra da caixa do Editor
 * (`editor/capaDoBaralho.ts`): a carta escolhida em "Usar como capa", senão o
 * comandante, senão a com mais cópias que não seja terreno básico. Assim o
 * mesmo baralho tem a mesma caixa nas duas telas.
 *
 * Do catálogo do servidor: o comandante, senão a carta que representa a lista
 * de 60 (`DESTAQUE_DO_CATALOGO`). Lista desconhecida sem comandante fica com
 * a inicial (`null`).
 */
export function capaDoDeck(deck: DeckInfo, doEditor: Baralho | undefined): CapaDoDeck | null {
  if (doEditor !== undefined) {
    const entrada = entradaDeCapa(doEditor)
    return entrada === null ? null : { nome: entrada.carta.nome, arte: arteDaCapa(entrada) }
  }
  const comandante = comandanteDoDeck(deck)
  if (comandante !== null) return { nome: comandante, arte: null }
  const nome = DESTAQUE_DO_CATALOGO[deck.id]
  return nome !== undefined ? { nome, arte: null } : null
}

// ---------------------------------------------------------------------------
// A base da caixa
// ---------------------------------------------------------------------------

export interface MetaDaCaixa {
  /** Quem comanda a lista, para ler por inteiro na base da caixa. */
  comandante: string | null
  /** "100 cartas" quando serve; a primeira violação quando não. */
  linha: string
  legal: boolean
  /** Todas as violações numa frase, para a dica; vazia quando serve. */
  motivos: string
}

export function metaDaCaixa(deck: DeckInfo, formatSlug: string): MetaDaCaixa {
  const comandante = comandanteDoDeck(deck)
  const violacoes = deckViolations(deck, formatSlug)
  if (violacoes.length > 0) {
    return { comandante, linha: violacoes[0], legal: false, motivos: violacoes.join(' · ') }
  }
  // Sem veredito do servidor nem contagem (as listas embutidas de fallback):
  // não há o que contar, e dizer "legal" seria inventar.
  const total = totalDeCartas(deck)
  return { comandante, linha: total === null ? '' : rotuloDeCartas(total), legal: true, motivos: '' }
}

/**
 * O nome do rádio para o leitor de tela. A caixa é desenho; o que ela diz em
 * selos (meu baralho, favorito) precisa estar aqui também.
 */
export function rotuloDaCaixa(deck: DeckInfo, favorito: boolean): string {
  const partes = [deck.name]
  if (deck.origin === 'editor') partes.push('meu baralho')
  if (favorito) partes.push('favorito')
  return partes.join(', ')
}
