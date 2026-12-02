/**
 * A mesa com que o lobby (`MatchSetup.tsx`) abre: a última que o jogador
 * montou, lembrada entre aberturas, ou a primeira mesa — Commander de 4, você
 * no assento 1 (decisão de 02/12/2026: o usuário joga Commander de 4 com os
 * baralhos dele e quer a tela pronta ao abrir).
 *
 * Lembra formato, número de jogadores, motor, velocidade e, por assento, o
 * baralho, o comandante, quem senta e o nível do bot. O que volta do
 * `localStorage` é entrada hostil e pode estar velho: o baralho guardado pode
 * ter sido apagado no Editor, ou ser um dos de exemplo que a grade agora
 * oculta. Nada disso é erro — o assento cai no primeiro baralho válido do
 * formato e a tela abre como se nada tivesse acontecido.
 *
 * Fora do componente para o `node --test` alcançar sem bundler — mesmo padrão
 * de `lobby.ts`: imports de VALOR com a extensão `.ts`, de tipo com `import type`.
 */
import type { DeckInfo, FormatInfo } from '../../net/api'
import { ENGINES } from '../../types/protocol.ts'
import type { Engine } from '../../types/protocol.ts'
import type { Armazenamento } from '../editor/modoDoCatalogo.ts'
import { comandanteDoDeck, deckIsLegal } from './lobby.ts'
import type { PedidoDeBaralho } from './pedidoDeBaralho.ts'

/** Chave versionada: forma nova, chave nova, conteúdo velho ignorado. */
export const CHAVE_DA_MESA = 'mtgpro.lobby.v1'

export type BotKind = 'random' | 'heuristic' | 'greedy'

/** Os níveis de bot do motor MTGPRO, na ordem do seletor. */
export const NIVEIS_DE_BOT: readonly BotKind[] = ['random', 'heuristic', 'greedy']

/** As velocidades que a mesa oferece — as mesmas das Configurações. */
export const VELOCIDADES_DA_MESA: readonly number[] = [0.5, 1, 2, 4]

/** Assentos que a mesa guarda. Quantos jogam é `jogadores`. */
export const MAX_ASSENTOS = 4

/** A primeira mesa, sem nada guardado: Commander de 4. */
export const FORMATO_INICIAL = 'commander'
export const JOGADORES_INICIAIS = 4

const BOT_INICIAL: BotKind = 'heuristic'

/** Escolha de um assento. `commander` vazio = usa o da própria lista. */
export interface SeatChoice {
  /** Id na lista do lobby. Vazio quando nenhum baralho visível serve. */
  deck: string
  bot: BotKind
  commander: string
  /**
   * Voce senta aqui. So UM assento por mesa: a conexao e uma so, e duas
   * respostas chegando por ela nao teriam como ser atribuidas ao assento
   * certo. O servidor tambem recusa (`build_table`), mas a tela nao deixa
   * chegar la — marcar o segundo desmarca o primeiro.
   *
   * O bot do assento continua escolhido e importa: ele vira a RESERVA que
   * decide se voce desconectar ou deixar o prazo passar.
   */
  human: boolean
}

export interface MesaDoLobby {
  formato: string
  jogadores: number
  motor: Engine
  velocidade: number
  /** Sempre `MAX_ASSENTOS`: o que sai da mesa ao reduzir jogadores volta igual. */
  assentos: readonly SeatChoice[]
}

/** O motor e a velocidade que as Configurações pedem agora. */
export interface PadraoDasConfiguracoes {
  motor: Engine
  velocidade: number
}

export interface ContextoDaMesa {
  configuracoes: PadraoDasConfiguracoes
  /** Os baralhos que a grade oferece agora (`decksDoLobby`). */
  decks: readonly DeckInfo[]
  /** Os formatos conhecidos. O guardado que não está aqui volta ao inicial. */
  formatos: readonly Pick<FormatInfo, 'slug' | 'minPlayers' | 'maxPlayers'>[]
  /** "Jogar" numa caixa do Editor: o formato e o SEU baralho vêm dele. */
  pedido: PedidoDeBaralho | null
}

/**
 * Os baralhos que o lobby oferece. Os de exemplo — o catálogo do servidor, ou
 * os embutidos quando ele não responde — só com a preferência ligada; os do
 * Editor, sempre.
 */
export function decksDoLobby(
  exemplos: readonly DeckInfo[],
  doEditor: readonly DeckInfo[],
  mostrarExemplos: boolean,
): readonly DeckInfo[] {
  return mostrarExemplos ? [...exemplos, ...doEditor] : doEditor
}

// ---------------------------------------------------------------------------
// Restaurar
// ---------------------------------------------------------------------------

/**
 * A mesa com que a tela abre, a partir do texto guardado (`null` = primeira
 * vez). Cada campo é revalidado; o que não passa cai no padrão daquele campo,
 * e texto que nem é um objeto JSON vale como primeira vez.
 */
export function restaurarMesa(bruto: string | null, contexto: ContextoDaMesa): MesaDoLobby {
  const guardada = objetoGuardado(bruto)
  const formato = formatoDaMesa(guardada?.formato, contexto)
  const faixa = contexto.formatos.find((f) => f.slug === formato)
  const jogadores = jogadoresDaMesa(guardada?.jogadores, faixa)
  const visto = objetoOuNulo(guardada?.padraoVisto)

  const motor = guardadoOuConfiguracao(
    umDe(guardada?.motor, ENGINES),
    umDe(visto?.motor, ENGINES),
    contexto.configuracoes.motor,
  )
  const velocidade = guardadoOuConfiguracao(
    umDe(guardada?.velocidade, VELOCIDADES_DA_MESA),
    umDe(visto?.velocidade, VELOCIDADES_DA_MESA),
    contexto.configuracoes.velocidade,
  )

  const assentos = assentosGuardados(guardada?.assentos)
  return { formato, jogadores, motor, velocidade, assentos: resolverBaralhos(assentos, formato, jogadores, contexto) }
}

/**
 * O motor e a velocidade guardados, salvo quando as Configurações mudaram
 * depois da última mesa: aí a troca feita lá é a escolha mais nova. Sem isso o
 * "Motor padrão" e a "Velocidade inicial" das Configurações viravam controles
 * decorativos depois da primeira partida.
 */
function guardadoOuConfiguracao<T>(guardado: T | null, visto: T | null, atual: T): T {
  if (guardado === null || visto !== atual) return atual
  return guardado
}

function objetoGuardado(bruto: string | null): Readonly<Record<string, unknown>> | null {
  if (bruto === null) return null
  try {
    return objetoOuNulo(JSON.parse(bruto))
  } catch {
    return null
  }
}

function objetoOuNulo(valor: unknown): Readonly<Record<string, unknown>> | null {
  return ehObjeto(valor) ? valor : null
}

function ehObjeto(valor: unknown): valor is Readonly<Record<string, unknown>> {
  return typeof valor === 'object' && valor !== null && !Array.isArray(valor)
}

function umDe<T>(valor: unknown, opcoes: readonly T[]): T | null {
  return opcoes.find((opcao) => opcao === valor) ?? null
}

/** O pedido do Editor manda; depois o guardado; depois o inicial. */
function formatoDaMesa(guardado: unknown, contexto: ContextoDaMesa): string {
  const conhecido = (slug: unknown): slug is string =>
    typeof slug === 'string' && contexto.formatos.some((f) => f.slug === slug)
  if (contexto.pedido !== null && conhecido(contexto.pedido.formato)) return contexto.pedido.formato
  if (conhecido(guardado)) return guardado
  if (conhecido(FORMATO_INICIAL)) return FORMATO_INICIAL
  return contexto.formatos[0]?.slug ?? FORMATO_INICIAL
}

/** O número guardado, dentro da faixa do formato — a mesma conta de `chooseFormat`. */
function jogadoresDaMesa(
  guardado: unknown,
  faixa: Pick<FormatInfo, 'minPlayers' | 'maxPlayers'> | undefined,
): number {
  const desejado = typeof guardado === 'number' && Number.isInteger(guardado) ? guardado : JOGADORES_INICIAIS
  const minimo = faixa?.minPlayers ?? 2
  const maximo = Math.min(faixa?.maxPlayers ?? MAX_ASSENTOS, MAX_ASSENTOS)
  return Math.min(Math.max(desejado, minimo), maximo)
}

/**
 * Os assentos como foram guardados, ainda sem conferir os baralhos. Sem lista
 * guardada é a primeira mesa: você no assento 1, bots heurísticos no resto.
 */
function assentosGuardados(guardados: unknown): SeatChoice[] {
  const lista: readonly unknown[] | null = Array.isArray(guardados) ? guardados : null
  let algumHumano = false
  return Array.from({ length: MAX_ASSENTOS }, (_, indice) => {
    if (lista === null) return { deck: '', bot: BOT_INICIAL, commander: '', human: indice === 0 }
    const r = objetoOuNulo(lista[indice])
    // Dois assentos humanos não existem na tela (`patchSeat`): vale o primeiro.
    const human = r?.human === true && !algumHumano
    if (human) algumHumano = true
    return {
      deck: typeof r?.deck === 'string' ? r.deck : '',
      bot: umDe(r?.bot, NIVEIS_DE_BOT) ?? BOT_INICIAL,
      commander: typeof r?.commander === 'string' ? r.commander : '',
      human,
    }
  })
}

/**
 * Confere o baralho de cada assento contra o que a grade oferece agora.
 *
 * - O que existe e serve no formato fica, com o comandante se ele ainda é
 *   uma opção do seletor.
 * - O que sumiu (apagado, ou entre os de exemplo ocultos) ou não serve cai no
 *   primeiro válido do formato. Assento que nunca teve baralho — a primeira
 *   mesa — pega o válido da posição dele, para os quatro não nascerem iguais.
 * - Sem nenhum válido, o escolhido que ainda existe fica (a grade o mostra em
 *   vermelho); o que não existe vira vazio, e a grade mostra o estado vazio.
 * - O baralho do "Jogar" do Editor vai para o SEU assento, mesmo fora do
 *   formato: foi escolha deliberada.
 */
function resolverBaralhos(
  assentos: readonly SeatChoice[],
  formato: string,
  jogadores: number,
  contexto: ContextoDaMesa,
): SeatChoice[] {
  const { decks, pedido } = contexto
  const validos = decks.filter((deck) => deckIsLegal(deck, formato))
  const comandantes = new Set(decks.map(comandanteDoDeck).filter((nome): nome is string => nome !== null))
  const doPedido = pedido !== null && decks.some((deck) => deck.id === pedido.idDeLobby) ? pedido.idDeLobby : null
  const humanoNaMesa = assentos.findIndex((assento, indice) => assento.human && indice < jogadores)
  const assentoDoPedido = humanoNaMesa >= 0 ? humanoNaMesa : 0

  return assentos.map((assento, indice) => {
    if (doPedido !== null && indice === assentoDoPedido) return { ...assento, deck: doPedido, commander: '' }
    const escolhido = decks.find((deck) => deck.id === assento.deck)
    const commander = comandantes.has(assento.commander) ? assento.commander : ''
    if (escolhido !== undefined && deckIsLegal(escolhido, formato)) return { ...assento, commander }
    if (validos.length > 0) {
      const posicao = assento.deck === '' ? Math.min(indice, validos.length - 1) : 0
      return { ...assento, deck: validos[posicao].id, commander: '' }
    }
    if (escolhido !== undefined) return { ...assento, commander }
    return { ...assento, deck: '', commander: '' }
  })
}

// ---------------------------------------------------------------------------
// Guardar
// ---------------------------------------------------------------------------

/**
 * O texto que vai para o `localStorage`. Leva junto o que as Configurações
 * pediam neste instante (`padraoVisto`), que é como a próxima abertura sabe se
 * elas mudaram depois (`guardadoOuConfiguracao`).
 */
export function textoDaMesa(mesa: MesaDoLobby, configuracoes: PadraoDasConfiguracoes): string {
  return JSON.stringify({
    formato: mesa.formato,
    jogadores: mesa.jogadores,
    motor: mesa.motor,
    velocidade: mesa.velocidade,
    assentos: mesa.assentos.map(({ deck, bot, commander, human }) => ({ deck, bot, commander, human })),
    padraoVisto: { motor: configuracoes.motor, velocidade: configuracoes.velocidade },
  })
}

/** O texto guardado, ou `null` sem armazenamento (janela anônima, bloqueio). */
export function lerTextoDaMesa(armazenamento: Armazenamento | null): string | null {
  if (armazenamento === null) return null
  try {
    return armazenamento.getItem(CHAVE_DA_MESA)
  } catch {
    return null
  }
}

export function gravarTextoDaMesa(armazenamento: Armazenamento | null, texto: string): void {
  if (armazenamento === null) return
  try {
    armazenamento.setItem(CHAVE_DA_MESA, texto)
  } catch {
    // Cota cheia ou armazenamento bloqueado: a mesa vale nesta abertura e só
    // não é lembrada na próxima.
  }
}
