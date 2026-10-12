// Extensão explícita no import de VALOR: é o que deixa `node --test
// --experimental-strip-types` carregar este módulo sem o bundler.
import { outcomeWinner } from '../../types/protocol.ts'
import type { Outcome } from '../../types/protocol.ts'
import type { TableSetup } from '../../state/matchStore'
import type { Baralho } from '../editor/deckModel'
import { listarBaralhos } from '../editor/deckStorage.ts'

/**
 * O histórico de partidas: a fonte do dado que o Profile mostra.
 *
 * ONDE ISSO MORA, E POR QUÊ NÃO NO SERVIDOR
 * O fato que interessa nasce no cliente, não no motor. O `mtg-server` transmite
 * frames e esquece a mesa assim que a conexão fecha; o `done` é a única linha de
 * resumo que ele produz, e no modo de demonstração não há servidor nenhum. Só o
 * navegador vê TODA partida chegar ao fim, então é ele quem tem o que gravar.
 *
 * O SQLite de `mtg-db` seria o outro candidato, e é o errado: aquele arquivo é
 * artefato DERIVADO — `mtg-import` o reconstrói a partir do Scryfall. Guardar
 * histórico de usuário dentro de algo que uma reimportação regenera é perder o
 * histórico num comando de manutenção. E com um usuário, uma máquina e nenhuma
 * conta, sincronizar não é requisito: durar entre recargas é.
 *
 * O que isto custa, dito sem enfeite: o histórico é por perfil de navegador,
 * some se o usuário limpar os dados do site, e a versão desktop só o enxerga se
 * usar o mesmo webview. Se um dia isso incomodar, `PartidaRegistrada` já é um
 * envelope versionado com uma fronteira de leitura única (`lerHistorico`) —
 * migrar para uma tabela no servidor troca o transporte, não o formato.
 */

/** Um assento como ele existiu na mesa que terminou. */
export interface AssentoRegistrado {
  /** Id do deck no servidor (slug). É o que a tela de abertura reenvia. */
  deck: string
  /** Nome de tela do deck NO DIA da partida — decks são renomeados. */
  nome: string
  bot: string
  /** CR 903.3 — só em Commander, e só quando o assento declarou um. */
  commander?: string
  /**
   * Quem sentou aqui foi o usuário (`SeatFrame.human`). Só aparece quando é
   * verdade, e só em partidas gravadas depois de 11/10/2026: registro antigo
   * sem o campo não diz que ninguém jogou — diz que não se sabe. Por isso a
   * tela só fala em Vitória/Derrota quando o campo está presente.
   */
  humano?: true
}

/** Como a partida acabou. `inconcluso` é o motor parando sem decidir. */
export type Encerramento = 'vitoria' | 'empate' | 'inconcluso'

export interface PartidaRegistrada {
  id: string
  /** Epoch em ms do instante em que o `done` chegou. */
  terminadaEm: number
  /** Slug do formato, como `GET /api/formats` o nomeia. */
  formato: string
  assentos: AssentoRegistrado[]
  /**
   * A semente do motor. É o único campo sem o qual o registro não vale nada:
   * mesma semente + mesmos assentos + mesmo formato = a MESMA partida, jogada
   * de novo lance a lance.
   */
  semente: number
  /** Multiplicador de ritmo pedido na mesa. Sem ele `duracaoMs` não compara. */
  velocidade: number
  encerramento: Encerramento
  /** Índice do assento vencedor; `null` em empate e em inconcluso. */
  vencedor: number | null
  turnos: number
  /**
   * O `duration_ms` do frame `done`: quanto a partida levou do início ao fim
   * TRANSMITIDA. O motor bloqueia no canal enquanto o servidor espaça os
   * frames, então isto é tempo de relógio no ritmo escolhido, não tempo de CPU.
   */
  duracaoMs: number
}

/**
 * Rótulo de `AssentoRegistrado.deck` quando o assento jogou com `deckList`
 * embutido (baralho do Editor) em vez de um id do catálogo. O baralho embutido
 * não tem slug nenhum — inventar um id seria uma mentira mais específica que
 * a verdade, então o histórico registra o fato em vez de fingir uma origem.
 */
const DECK_EMBUTIDO_ROTULO = 'Baralho do Editor'

const CHAVE = 'mtgpro.historico'
const VERSAO = 1
/** Registros guardados. Acima disto a leitura pesa mais que a memória vale. */
const TETO = 200

interface Envelope {
  v: number
  partidas: unknown
}

function deposito(): Storage | null {
  try {
    return window.localStorage
  } catch {
    // Navegação privada e políticas de terceiros derrubam o acesso inteiro.
    return null
  }
}

/**
 * Tudo que sai do `localStorage` é entrada hostil: outra versão do aplicativo
 * escreveu ali, ou o usuário editou à mão. Linha que não passa é descartada,
 * nunca corrigida — dado remendado é dado inventado.
 */
export function lerHistorico(): PartidaRegistrada[] {
  const bruto = deposito()?.getItem(CHAVE)
  if (bruto === null || bruto === undefined) return []

  let lido: unknown
  try {
    lido = JSON.parse(bruto)
  } catch {
    return []
  }
  if (typeof lido !== 'object' || lido === null) return []

  const envelope = lido as Envelope
  if (envelope.v !== VERSAO || !Array.isArray(envelope.partidas)) return []
  return envelope.partidas.filter(partidaValida)
}

export function limparHistorico(): void {
  try {
    deposito()?.removeItem(CHAVE)
  } catch {
    // Sem depósito não há o que limpar.
  }
}

/** O estado da partida que acabou, na forma em que a store o tem. */
export interface FimDePartida {
  setup: TableSetup | null
  playerNames: readonly string[]
  offline: boolean
  outcome: Outcome
  turnos: number
  duracaoMs: number
}

/**
 * Grava a partida que acabou de terminar. Devolve o registro, ou `null` quando
 * a partida não merece entrar no histórico.
 */
/** A lista como o fio a manda, reduzida a um texto comparável (ordem e caixa não importam). */
function assinaturaDaLista(lista: readonly { name: string; count: number }[]): string {
  const somas = new Map<string, number>()
  for (const { name, count } of lista) {
    const chave = name.trim().toLowerCase()
    somas.set(chave, (somas.get(chave) ?? 0) + count)
  }
  return [...somas].map(([nome, n]) => `${n} ${nome}`).sort().join('\n')
}

/**
 * O baralho do Editor que jogou com este `deckList`, achado pela lista de
 * cartas. O fio não carrega o id do baralho (o servidor não precisa dele), e
 * sem isto todo deck do Editor virava uma linha só, "Baralho do Editor", no
 * Perfil. Baralho editado depois da partida não casa mais — aí o rótulo
 * genérico é a verdade.
 */
export function baralhoQueJogou(
  lista: readonly { name: string; count: number }[],
  salvos: readonly Baralho[],
): Baralho | null {
  const alvo = assinaturaDaLista(lista)
  return (
    salvos.find(
      (b) => assinaturaDaLista(b.principal.map((e) => ({ name: e.carta.nome, count: e.quantidade }))) === alvo,
    ) ?? null
  )
}

export function registrarFimDePartida(
  fim: FimDePartida,
  salvos: readonly Baralho[] = listarBaralhos(),
): PartidaRegistrada | null {
  // Sem a mesa pedida não há formato, deck nem semente, e registro sem semente
  // não reproduz nada — que é a única razão de guardar partida.
  if (fim.setup === null) return null
  // O replay de demonstração não é partida: são frames enlatados tocados quando
  // o motor não responde, e a semente deles não gera aquele jogo. Deixá-lo
  // entrar seria estatística de um duelo que ninguém simulou.
  if (fim.offline) return null
  // Motor do Forge, Fase 1 da ponte: ele joga com baralhos de teste dele e
  // ignora os do lobby. O registro atribuiria vitória e derrota a baralhos que
  // nem entraram em jogo, e o perfil viraria estatística de partida que não
  // aconteceu. Volta a contar quando o Forge passar a usar o baralho escolhido.
  if (fim.setup.engine === 'forge') return null
  if (fim.setup.seats.length === 0) return null

  const vencedor = outcomeWinner(fim.outcome)
  const partida: PartidaRegistrada = {
    id: novoId(fim.setup.seed),
    terminadaEm: Date.now(),
    formato: fim.setup.format,
    assentos: fim.setup.seats.map((assento, indice) => {
      const doEditor =
        assento.deck === undefined && assento.deckList !== undefined
          ? baralhoQueJogou(assento.deckList, salvos)
          : null
      // O mesmo id que o lobby usa (`deckEmbutido.idDeLobby`), para o Perfil
      // separar um deck do Editor do outro.
      const deck = assento.deck ?? (doEditor === null ? DECK_EMBUTIDO_ROTULO : `editor:${doEditor.id}`)
      return {
        deck,
        nome: doEditor?.nome ?? fim.playerNames[indice] ?? deck,
        bot: assento.bot,
        ...(assento.commander ? { commander: assento.commander } : {}),
        ...(assento.human === true ? { humano: true as const } : {}),
      }
    }),
    semente: fim.setup.seed,
    velocidade: fim.setup.speed,
    encerramento: encerramentoDe(fim.outcome),
    vencedor,
    turnos: fim.turnos,
    duracaoMs: fim.duracaoMs,
  }

  const partidas = lerHistorico()
  partidas.push(partida)
  gravar(partidas)
  return partida
}

function encerramentoDe(outcome: Outcome): Encerramento {
  if (outcome === 'Ongoing') return 'inconcluso'
  if (outcome === 'Draw') return 'empate'
  return 'vitoria'
}

/**
 * Instante mais semente. Duas partidas só colidiriam se começassem na mesma
 * milissegundo com a mesma semente, o que exigiria duas abas em uníssono.
 */
function novoId(semente: number): string {
  return `${Date.now().toString(36)}-${Math.trunc(semente).toString(36)}`
}

function gravar(partidas: readonly PartidaRegistrada[]): void {
  const loja = deposito()
  if (loja === null) return
  const envelope: Envelope = { v: VERSAO, partidas: partidas.slice(-TETO) }
  try {
    loja.setItem(CHAVE, JSON.stringify(envelope))
  } catch {
    // Cota cheia. Perder o registro é melhor do que derrubar o fim da partida.
  }
}

function partidaValida(valor: unknown): valor is PartidaRegistrada {
  if (typeof valor !== 'object' || valor === null) return false
  const p = valor as PartidaRegistrada
  return (
    typeof p.id === 'string' &&
    Number.isFinite(p.terminadaEm) &&
    typeof p.formato === 'string' &&
    Array.isArray(p.assentos) &&
    p.assentos.length > 0 &&
    p.assentos.every(assentoValido) &&
    Number.isFinite(p.semente) &&
    Number.isFinite(p.velocidade) &&
    (p.encerramento === 'vitoria' ||
      p.encerramento === 'empate' ||
      p.encerramento === 'inconcluso') &&
    (p.vencedor === null || Number.isInteger(p.vencedor)) &&
    Number.isInteger(p.turnos) &&
    Number.isFinite(p.duracaoMs)
  )
}

function assentoValido(valor: unknown): boolean {
  if (typeof valor !== 'object' || valor === null) return false
  const a = valor as AssentoRegistrado
  return (
    typeof a.deck === 'string' &&
    typeof a.nome === 'string' &&
    typeof a.bot === 'string' &&
    (a.humano === undefined || a.humano === true)
  )
}
