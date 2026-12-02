/**
 * Contas puras do lobby (`MatchSetup.tsx`): legalidade lida por formato, os
 * textos que acompanham o estado da mesa, a carta que representa cada baralho
 * e o atalho de `Enter`.
 *
 * Fora do componente para o `node --test` alcançar sem bundler — por isso os
 * imports de VALOR levam a extensão `.ts` e os de tipo são `import type`, no
 * mesmo padrão de `deckEmbutido.ts`.
 */
import type { DeckInfo, FormatInfo } from '../../net/api'
import type { Baralho, EntradaDeck } from '../editor/deckModel.ts'
import { ehTerreno } from '../editor/deckModel.ts'

// ---------------------------------------------------------------------------
// Formato e legalidade (vieram de `MatchSetup.tsx`, sem mudar de sentido)
// ---------------------------------------------------------------------------

/** Rótulo de tela por slug. O servidor manda "Casual"; a mesa chama de duelo. */
const FORMAT_LABEL: Readonly<Record<string, string>> = { casual: 'Duelo' }

export function formatLabel(format: Pick<FormatInfo, 'slug' | 'name'>): string {
  return FORMAT_LABEL[format.slug] ?? format.name
}

/** Posição de `slug` na ordem de exibição; desconhecido vai para o fim. */
export function orderOf(slug: string, order: readonly string[]): number {
  const index = order.indexOf(slug)
  return index === -1 ? order.length : index
}

/** `true` quando a lista passa na validação do formato, ou quando não sabemos. */
export function deckIsLegal(deck: DeckInfo, slug: string): boolean {
  return deck.legality?.[slug]?.legal ?? true
}

export function deckViolations(deck: DeckInfo, slug: string): readonly string[] {
  return deck.legality?.[slug]?.violations ?? []
}

/** O comandante declarado pela lista, ou `null` (vazio conta como nenhum). */
export function comandanteDoDeck(deck: Pick<DeckInfo, 'commander'>): string | null {
  return typeof deck.commander === 'string' && deck.commander.length > 0 ? deck.commander : null
}

/**
 * Quantas cartas o baralho tem, com o comandante dentro (CR 903.5a: são 100
 * com ele). `null` quando ninguém contou — as listas embutidas de fallback não
 * trazem `cardCount`.
 *
 * As duas origens contam diferente, e é por isso que a conta mora aqui: o
 * `cardCount` do catálogo (`routes.rs`, `d.cards.len()`) é a BIBLIOTECA, que
 * num deck de Commander tem 99 (o comandante começa na zona de comando,
 * `decks.rs::deck_by_name`); o do Editor já é `tamanhoDoDeck`, que o inclui.
 * Sem somar o comandante no catálogo, a tela dizia "99 cartas" num Commander
 * legal ao lado de um baralho do Editor de "100 cartas".
 */
export function totalDeCartas(deck: DeckInfo): number | null {
  if (deck.cardCount === undefined) return null
  const somaComandante = deck.origin !== 'editor' && comandanteDoDeck(deck) !== null
  return deck.cardCount + (somaComandante ? 1 : 0)
}

/** "100 cartas", "1 carta". */
export function rotuloDeCartas(total: number): string {
  return total === 1 ? '1 carta' : `${total} cartas`
}

/** "mínimo 40 cartas" ou "100 cartas", como o formato exige. */
export function tamanhoExigido(format: Pick<FormatInfo, 'exactDeckSize' | 'minDeckSize'>): string {
  return format.exactDeckSize !== null
    ? `${format.exactDeckSize} cartas`
    : `mínimo ${format.minDeckSize} cartas`
}

// ---------------------------------------------------------------------------
// Textos que acompanham o estado
// ---------------------------------------------------------------------------

/**
 * A linha do baralho escolhido dentro do cartão do assento: "60 cartas · legal
 * no Duelo", ou a primeira violação quando a lista não passa. Baralho
 * desconhecido (id que não resolve mais) fala isso, com o mesmo texto que o
 * painel de violações usa.
 */
export function resumoDoAssento(
  deck: DeckInfo | undefined,
  format: Pick<FormatInfo, 'slug' | 'name'>,
): { texto: string; legal: boolean } {
  if (deck === undefined) return { texto: 'deck desconhecido', legal: false }
  const violations = deckViolations(deck, format.slug)
  if (violations.length > 0) return { texto: violations[0], legal: false }
  const legal = `legal no ${formatLabel(format)}`
  const total = totalDeCartas(deck)
  return {
    texto: total !== null ? `${rotuloDeCartas(total)} · ${legal}` : legal,
    legal: true,
  }
}

/**
 * Quem joga, em uma linha, embaixo de "Iniciar duelo". Precisa acompanhar o
 * assento humano: com um assento marcado como seu, "nenhuma mão humana"
 * contradiria o cartão logo acima (o defeito 2 e 5 do HANDOFF).
 */
export function resumoDaMesa(seatCount: number, algumHumano: boolean): string {
  if (algumHumano) {
    const bots = Math.max(seatCount - 1, 0)
    return bots === 1 ? 'você contra 1 bot' : `você contra ${bots} bots`
  }
  return seatCount === 1 ? '1 bot, nenhuma mão humana' : `${seatCount} bots, nenhuma mão humana`
}

/**
 * A pílula do topo do lobby. Só fala dos baralhos com os de exemplo à mostra:
 * ocultos, a grade tem só os do Editor e "baralhos vindos do motor" seria
 * mentira — sobra o que ainda vale saber, se o motor responde (fora do ar, a
 * partida cai no replay de demonstração).
 */
export function seloDoLobby(conectado: boolean, mostrandoExemplos: boolean): string {
  if (mostrandoExemplos) return conectado ? 'Baralhos vindos do motor' : 'Motor offline — baralhos embutidos'
  return conectado ? 'Motor conectado' : 'Motor offline'
}

/** Quem senta no assento, embaixo do nome: "Você" ou "Bot Heurístico". */
export function quemSenta(human: boolean, rotuloDoBot: string): string {
  return human ? 'Você' : `Bot ${rotuloDoBot}`
}

/**
 * Por que algumas opções de "Jogadores" estão apagadas, escrito na tela
 * (controle desabilitado sem motivo visível é defeito). `null` quando todas as
 * opções servem.
 */
export function motivoDosJogadores(
  format: Pick<FormatInfo, 'slug' | 'name' | 'minPlayers' | 'maxPlayers'>,
  opcoes: readonly number[],
): string | null {
  const algumaFora = opcoes.some((n) => n < format.minPlayers || n > format.maxPlayers)
  if (!algumaFora) return null
  const nome = formatLabel(format)
  if (format.minPlayers === format.maxPlayers) return `${nome} é de ${format.maxPlayers} jogadores.`
  return `${nome} aceita de ${format.minPlayers} a ${format.maxPlayers} jogadores.`
}

// ---------------------------------------------------------------------------
// A carta que representa o baralho
// ---------------------------------------------------------------------------

/**
 * A carta da miniatura do assento. `url` já pronta quando o Editor guardou a
 * imagem; `null` manda resolver pelo nome (`card/artLookup.ts`, em lote contra
 * o catálogo local).
 */
export interface Destaque {
  nome: string
  url: string | null
}

/**
 * Carta de destaque das quatro listas de 60 de `crates/mtg-cards/src/decks.rs`,
 * pelo id que o servidor gera (slug do nome). Lista de 60 não declara
 * comandante, então alguém precisa dizer qual carta a representa: a ameaça de
 * topo de curva de cada uma, que é a carta que o jogador reconhece no baralho.
 * Lista do servidor fora daqui e sem comandante fica com a inicial.
 */
export const DESTAQUE_DO_CATALOGO: Readonly<Record<string, string>> = {
  'goblin-onslaught': 'Goblin Chieftain',
  'azorius-control': 'Serra Angel',
  'selesnya-valor': 'Thragtusk',
  'gruul-stampede': 'Shivan Dragon',
}

function imagemDaEntrada(entrada: EntradaDeck): string | null {
  const url = entrada.imagemEscolhida ?? entrada.carta.imageNormal
  return url !== null && url.length > 0 ? url : null
}

/**
 * Do baralho do Editor: o comandante, com a arte que o jogador escolheu; sem
 * comandante, a mágica de maior custo do principal (empate: mais cópias, depois
 * a primeira da lista). Terreno só representa um baralho que só tem terreno.
 */
export function destaqueDoEditor(baralho: Baralho): Destaque | null {
  if (baralho.comandante !== null) {
    return { nome: baralho.comandante.carta.nome, url: imagemDaEntrada(baralho.comandante) }
  }
  let melhor: EntradaDeck | null = null
  for (const entrada of baralho.principal) {
    if (ehTerreno(entrada.carta)) continue
    if (
      melhor === null ||
      entrada.carta.manaValue > melhor.carta.manaValue ||
      (entrada.carta.manaValue === melhor.carta.manaValue && entrada.quantidade > melhor.quantidade)
    ) {
      melhor = entrada
    }
  }
  const escolhida = melhor ?? baralho.principal[0] ?? null
  return escolhida === null ? null : { nome: escolhida.carta.nome, url: imagemDaEntrada(escolhida) }
}

/** A carta que representa `deck` na miniatura do assento, ou `null` (inicial). */
export function destaqueDoBaralho(deck: DeckInfo, doEditor: Baralho | undefined): Destaque | null {
  if (doEditor !== undefined) return destaqueDoEditor(doEditor)
  if (typeof deck.commander === 'string' && deck.commander.length > 0) {
    return { nome: deck.commander, url: null }
  }
  const nome = DESTAQUE_DO_CATALOGO[deck.id]
  return nome !== undefined ? { nome, url: null } : null
}

// ---------------------------------------------------------------------------
// Teclado e movimento
// ---------------------------------------------------------------------------

/** O que `deveIniciarComEnter` precisa saber de um `keydown`. */
export interface TeclaDoLobby {
  tecla: string
  repetida: boolean
  /** IME no meio de uma composição: o `Enter` confirma o texto, não a tela. */
  compondo: boolean
  /** Ctrl, Alt, Meta ou Shift apertado junto. */
  modificador: boolean
  /** Já tratado por alguém (outro atalho, um diálogo). */
  tratado: boolean
  /** O foco está num controle que já faz algo com `Enter` (botão, campo...). */
  alvoInterativo: boolean
  /**
   * O foco está na opção JÁ marcada de um grupo de escolha (baralho, formato,
   * nível do bot, velocidade). Ali o `Enter` não tem o que fazer — escolheria
   * de novo o escolhido —, então inicia, como num rádio nativo de formulário.
   */
  alvoEscolhaMarcada: boolean
}

/**
 * `Enter` inicia a partida — o atalho que a dica embaixo de "Iniciar duelo"
 * promete — com o foco "em lugar nenhum" ou na opção marcada de um grupo de
 * escolha (é onde o foco fica depois de clicar num baralho). Nunca rouba o
 * `Enter` de um controle: num botão ele aperta o botão, numa opção ainda não
 * marcada ele a escolhe, no campo de semente o próprio formulário já submete.
 * Tecla segurada não dispara (o `Enter` que abriu o lobby a partir do menu
 * chega aqui como repetição).
 */
export function deveIniciarComEnter(evento: TeclaDoLobby): boolean {
  return (
    evento.tecla === 'Enter' &&
    !evento.repetida &&
    !evento.compondo &&
    !evento.modificador &&
    !evento.tratado &&
    (!evento.alvoInterativo || evento.alvoEscolhaMarcada)
  )
}

/** Altura de um item da lista de formatos, em px (`matchSetup.css`). */
export const ALTURA_ITEM_FORMATO = 44
/** Espaço entre itens da lista de formatos, em px (`matchSetup.css`). */
export const VAO_ITEM_FORMATO = 4

/**
 * Quanto o realce de vidro desce para ficar atrás do formato escolhido. Itens
 * de altura fixa, então a conta não precisa medir o DOM. Índice inválido
 * (formato que sumiu da lista) fica no topo.
 */
export function deslocamentoDoRealce(indice: number): number {
  if (!Number.isFinite(indice) || indice < 0) return 0
  return Math.floor(indice) * (ALTURA_ITEM_FORMATO + VAO_ITEM_FORMATO)
}
