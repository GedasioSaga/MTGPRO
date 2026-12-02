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
   * fora dele, os fixados (ver `separarPorFormato`).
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
 * A exceção são os `fixados` — o baralho que o assento JÁ tem escolhido, e o
 * que estava fixado antes dele (`fixadosDaGrade`): ficam na grade principal
 * mesmo fora do formato, no lugar deles na lista, com o motivo em vermelho.
 * Trocar de formato já leva cada assento ao primeiro baralho legal
 * (`MatchSetup.chooseFormat`), então isto só acontece quando a escolha foi
 * deliberada (o "Jogar" do Editor com um baralho incompleto, ou um baralho
 * escolhido com "Mostrar" ligado) ou quando nenhum baralho serve. Nos dois
 * casos, trocar sozinho apagaria uma escolha do jogador; esconder deixaria o
 * botão de iniciar travado por um baralho que a tela não mostra.
 */
export function separarPorFormato(
  decks: readonly DeckInfo[],
  formatSlug: string,
  fixados: readonly string[],
): GradeDoFormato {
  const principais: DeckInfo[] = []
  const foraDoFormato: DeckInfo[] = []
  let validos = 0
  for (const deck of decks) {
    const legal = deckIsLegal(deck, formatSlug)
    if (legal) validos += 1
    if (legal || fixados.includes(deck.id)) principais.push(deck)
    else foraDoFormato.push(deck)
  }
  return { principais, foraDoFormato, validos }
}

/** Quem a grade mantém fixado, e em que contexto (formato, assento, "Mostrar"). */
export interface Fixados {
  contexto: string
  ids: readonly string[]
}

/**
 * Quem fica fixado na grade principal: o escolhido de agora e, no mesmo
 * contexto, todo baralho que já esteve fixado.
 *
 * Sem a memória, escolher um baralho válido no lugar de um fixado fora do
 * formato tirava o fixado da grade NO MESMO clique: tudo deslizava uma casa e
 * outra caixa parava sob o ponteiro — um segundo clique rápido escolhia o
 * baralho errado. Ele só sai quando a grade muda de contexto (outro formato,
 * outro assento, "Mostrar"/"Ocultar"), momento em que a grade já se refaz.
 *
 * Com os de fora à mostra (`mostrandoFora`) a lista congela: tudo já está
 * visível, e acrescentar o escolhido puxaria a caixa clicada da seção "Fora
 * do formato" para a grade principal — o mesmo salto, por outro caminho.
 *
 * Devolve o MESMO objeto quando nada muda, para quem guarda isto em estado
 * saber que não precisa gravar de novo.
 */
export function fixadosDaGrade(
  anterior: Fixados,
  contexto: string,
  escolhido: string,
  mostrandoFora: boolean,
): Fixados {
  if (anterior.contexto !== contexto) return { contexto, ids: [escolhido] }
  if (mostrandoFora || anterior.ids.includes(escolhido)) return anterior
  return { contexto, ids: [...anterior.ids, escolhido] }
}

/**
 * O estado vazio da grade, quando nenhum baralho serve no formato. Com os de
 * exemplo ocultos, os que faltam são só os do jogador, e o caminho de volta
 * aos exemplos é o interruptor das Configurações.
 */
export function textoDaGradeVazia(nomeDoFormato: string, exemplosOcultos: boolean): string {
  if (exemplosOcultos) {
    return (
      `Nenhum baralho seu serve em ${nomeDoFormato}. Monte um no Editor de Deck, ou ligue ` +
      '“Mostrar decks de exemplo” nas Configurações.'
    )
  }
  return (
    `Nenhum baralho é legal em ${nomeDoFormato} ainda. Monte um no Editor de Deck, ou escolha ` +
    'outro formato à esquerda.'
  )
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
 * A segunda linha da legenda, embaixo da caixa: a contagem e de onde o baralho
 * veio ("100 cartas · Meu baralho"). Fora do formato, só o motivo — é ele que
 * vai em vermelho, e "Meu baralho" ali disputaria as duas linhas com ele.
 *
 * Sem contagem (as listas embutidas de fallback), sobra só a origem; sem as
 * duas, a linha fica vazia e quem desenha não a mostra.
 */
export function linhaDaLegenda(
  meta: MetaDaCaixa,
  origem: DeckInfo['origin'],
  /** Como dizer a origem do baralho do Editor: "Deck pronto", "Deck médio do EDHREC"… */
  rotuloDoEditor = 'Meu baralho',
): string {
  if (!meta.legal) return meta.linha
  const partes = [meta.linha]
  if (origem === 'editor') partes.push(rotuloDoEditor)
  return partes.filter((parte) => parte !== '').join(' · ')
}

/**
 * O nome do rádio para o leitor de tela. A caixa é desenho; o que ela diz em
 * selos (meu baralho, favorito) precisa estar aqui também.
 */
export function rotuloDaCaixa(deck: DeckInfo, favorito: boolean, rotuloDoEditor = 'Meu baralho'): string {
  const partes = [deck.name]
  if (deck.origin === 'editor') partes.push(rotuloDoEditor.toLowerCase())
  if (favorito) partes.push('favorito')
  return partes.join(', ')
}
