/**
 * A ponte entre o baralho do Editor de Deck e o `deckList` que o servidor
 * aceita em `SeatRequest` (`crates/mtg-server/src/protocol.rs`).
 *
 * O Editor guarda o baralho no `localStorage` deste navegador (`deckStorage.ts`)
 * e o servidor não tem rota de escrita nenhuma — a mensagem `start` carrega o
 * baralho INTEIRO a cada partida, e nada disto persiste no servidor. Este
 * módulo é só conversão e validação de forma; a legalidade de jogo (CR
 * 100.2/903) continua vivendo em `editor/deckValidation.ts`, que este módulo
 * reaproveita para que o lobby trave o botão de iniciar pelo mesmo motivo que
 * o Editor já mostra.
 */
import type { DeckInfo, DeckLegality, FormatInfo } from '../../net/api'
import type { Engine, SeatFrame } from '../../types/protocol.ts'
import type { Baralho } from '../editor/deckModel.ts'
// Extensão explícita nos dois imports de VALOR abaixo (e só neles — os
// `import type` acima são apagados pelo `--experimental-strip-types` antes de
// precisar resolver arquivo nenhum): é o que permite `node --test
// --experimental-strip-types` achar o módulo sem passar pelo bundler, no
// mesmo padrão de `hud/matchStats.ts` importando `design/tokens.ts`.
import { identidadeDoBaralho, tamanhoDoDeck } from '../editor/deckModel.ts'
import { cartasSemRegras, regrasDoFormato, validarBaralho } from '../editor/deckValidation.ts'

/** Quantos nomes a frase cita antes de virar "e mais N". */
const NOMES_CITADOS = 4

/**
 * As cartas do baralho que o motor MTGPRO não sabe jogar, sem repetir nome.
 *
 * O servidor recusa a mesa inteira por qualquer uma delas ("existe no
 * catálogo, mas o motor não sabe jogar esta carta", `routes.rs`), então o
 * lobby precisa dizer QUAIS antes do clique, e não depois.
 */
export function cartasForaDoMotor(baralho: Baralho): string[] {
  return [...new Set(cartasSemRegras(baralho).map((e) => e.carta.nome))]
}

/**
 * A frase do lobby para essas cartas; `null` quando o baralho roda inteiro ou
 * quando a mesa vai para o motor do Forge, que joga todas elas — com o Forge
 * escolhido o aviso só assustava sem haver nada a fazer (relato de 12/10/2026).
 */
export function avisoForaDoMotor(baralho: Baralho, motor: Engine): string | null {
  if (motor === 'forge') return null
  const nomes = cartasForaDoMotor(baralho)
  if (nomes.length === 0) return null
  const citados = nomes.slice(0, NOMES_CITADOS).join(', ')
  const resto = nomes.length > NOMES_CITADOS ? ` e mais ${nomes.length - NOMES_CITADOS}` : ''
  const quantas = nomes.length === 1 ? '1 carta não roda' : `${nomes.length} cartas não rodam`
  return (
    `${quantas} no motor MTGPRO: ${citados}${resto}. ` +
    'O MTGPRO recusa a partida com este baralho; o motor do Forge joga todas elas ' +
    '(em duelo, fora do Commander).'
  )
}

/** Prefixo que marca um id de lobby como vindo do Editor, não do catálogo. */
const PREFIXO_ID_EDITOR = 'editor:'

/** O id que a lista de baralhos do lobby usa para este baralho do Editor. */
export function idDeLobby(baralho: Baralho): string {
  return `${PREFIXO_ID_EDITOR}${baralho.id}`
}

/** `true` quando o id escolhido no lobby aponta para um baralho do Editor. */
export function ehBaralhoDeEditor(idEscolhido: string): boolean {
  return idEscolhido.startsWith(PREFIXO_ID_EDITOR)
}

// ---------------------------------------------------------------------------
// Limites hostis — espelham `routes.rs::resolve_embedded_deck`, não CR nenhuma.
// ---------------------------------------------------------------------------

/** Mesmo teto de `MAX_EMBEDDED_ENTRIES` em `crates/mtg-server/src/routes.rs`. */
const LIMITE_ENTRADAS = 300
/** Mesmo teto de `MAX_EMBEDDED_LIBRARY` em `crates/mtg-server/src/routes.rs`. */
const LIMITE_BIBLIOTECA = 1000
/** `EmbeddedCard::count` é `u8` no fio: acima disto a mensagem `start` INTEIRA
 *  falha na desserialização do servidor, não só este assento. */
const LIMITE_COPIAS = 255
/** Mesmo teto de nome que `resolve_embedded_deck` aplica, em bytes UTF-8. */
const LIMITE_NOME_BYTES = 256

const CODIFICADOR = new TextEncoder()
/** Uma unidade UTF-16 vira no máximo 3 bytes UTF-8 (o par substituto, 2 unidades, vira 4). */
const MAX_BYTES_POR_UNIDADE = 3

/**
 * `true` quando o nome passa de `LIMITE_NOME_BYTES` em UTF-8.
 *
 * Nome curto o bastante para não poder passar nem no pior caso dispensa o
 * `TextEncoder`: codificar todo nome de todo baralho era ~1/4 do tempo que a
 * tela Duelo gasta montando a lista ao abrir (profiler, 02/12/2026).
 */
function nomePassaDoLimite(nome: string): boolean {
  if (nome.length * MAX_BYTES_POR_UNIDADE <= LIMITE_NOME_BYTES) return false
  return CODIFICADOR.encode(nome).length > LIMITE_NOME_BYTES
}

/**
 * Problemas de FORMA da mensagem — antes de qualquer regra de jogo.
 *
 * Separado de `validarBaralho` (que espelha `mtg-format` e assume um
 * `Baralho` bem-formado): isto cobre o que `deckStorage.ler` normaliza sem
 * rejeitar — campo do tipo certo mas com um valor que a UI do Editor nunca
 * digitaria (`MAX_COPIAS_ABSOLUTO` limita o clique a 99, não o que uma versão
 * antiga do formato ou uma edição manual do `localStorage` pode ter escrito).
 * Sem isto, um `localStorage` hostil só falharia no servidor — depois de o
 * jogador já ter clicado "Iniciar" e esperado a resposta.
 */
export function problemasEstruturais(baralho: Baralho): string[] {
  const problemas: string[] = []
  const entradas = baralho.principal

  if (entradas.length > LIMITE_ENTRADAS) {
    problemas.push(`baralho tem ${entradas.length} cartas distintas, o teto é ${LIMITE_ENTRADAS}`)
  }

  const soma = entradas.reduce((total, entrada) => total + entrada.quantidade, 0)
  if (soma > LIMITE_BIBLIOTECA) {
    problemas.push(`baralho passa de ${LIMITE_BIBLIOTECA} cartas somadas`)
  }

  for (const entrada of entradas) {
    if (entrada.quantidade < 1 || entrada.quantidade > LIMITE_COPIAS) {
      problemas.push(
        `${entrada.carta.nome}: quantidade ${entrada.quantidade} fora da faixa 1–${LIMITE_COPIAS}`,
      )
    }
    if (nomePassaDoLimite(entrada.carta.nome)) {
      problemas.push(`${entrada.carta.nome}: nome passa de ${LIMITE_NOME_BYTES} bytes`)
    }
  }

  const comandante = baralho.comandante
  if (comandante !== null) {
    // CR 903.3 — a zona de comando é sempre uma cópia. `deckModel` garante
    // isto na escrita; a leitura do `localStorage` trata isto como hostil.
    if (comandante.quantidade !== 1) {
      problemas.push(`${comandante.carta.nome}: comandante precisa ser uma única cópia`)
    }
    if (nomePassaDoLimite(comandante.carta.nome)) {
      problemas.push(`${comandante.carta.nome}: nome do comandante passa de ${LIMITE_NOME_BYTES} bytes`)
    }
  }

  return problemas
}

/** Uma carta do baralho embutido, na forma exata de `SeatFrame.deckList`. */
export interface CartaEmbutida {
  name: string
  count: number
}

/**
 * O deck principal do Editor, na forma que `SeatFrame.deckList` espera.
 *
 * O comandante NUNCA entra aqui — CR 903.3 o mantém numa zona própria, fora
 * do deck de 99, e o contrato do servidor só o aceita via `SeatFrame.commander`
 * (ver o comentário grande de `SeatRequest` em `protocol.rs`). A reserva
 * também fica de fora: nem o catálogo manda sideboard hoje (`mtg-format` não
 * tem essa zona), e um baralho embutido não abre exceção.
 */
export function paraCartasEmbutidas(baralho: Baralho): CartaEmbutida[] {
  return baralho.principal.map((entrada) => ({
    name: entrada.carta.nome,
    count: entrada.quantidade,
  }))
}

/**
 * O assento do `start` para um baralho do Editor: as cartas embutidas, o NOME
 * que o jogador deu e o comandante.
 *
 * O nome vai junto porque, sem ele, o servidor chamava todo baralho do Editor
 * de "Baralho personalizado" — na mesa e no fim de partida, nos dois motores
 * (achado jogando contra o Forge em 12/10/2026). O comandante escolhido no
 * assento vence; sem ele, vale o que o próprio baralho tem (`SeatRequest::
 * commander`). `human` só vai no fio quando é verdade.
 */
export function assentoDoEditor(baralho: Baralho, bot: string, humano: boolean, comandanteEscolhido: string): SeatFrame {
  const frame: SeatFrame = {
    deckList: paraCartasEmbutidas(baralho),
    deckName: baralho.nome,
    bot,
    ...(humano ? { human: true as const } : {}),
  }
  const comandante = comandanteEscolhido.length > 0 ? comandanteEscolhido : baralho.comandante?.carta.nome
  if (comandante !== undefined && comandante.length > 0) frame.commander = comandante
  return frame
}

/**
 * O baralho do Editor, na forma que a lista do lobby (`MatchSetup`) já sabe
 * desenhar e travar — o mesmo `DeckInfo` que `GET /api/decks` devolve, com
 * `legality` calculada NESTE navegador em vez de vinda do servidor.
 *
 * `legality` cobre TODOS os formatos recebidos, não só o escolhido agora: a
 * troca de formato no lobby só troca qual chave é lida, sem refazer conta.
 * Os problemas estruturais (`problemasEstruturais`) entram na lista de TODO
 * formato — eles não são uma regra de CR, então não fariam sentido presos a
 * um formato só.
 */
export function baralhoComoDeckInfo(baralho: Baralho, formatos: readonly FormatInfo[]): DeckInfo {
  const estruturais = problemasEstruturais(baralho)
  const legality: Record<string, DeckLegality> = {}
  for (const formato of formatos) {
    const violacoes = validarBaralho(baralho, regrasDoFormato(formato)).map((v) => v.mensagem)
    const mensagens = [...estruturais, ...violacoes]
    legality[formato.slug] = { legal: mensagens.length === 0, violations: mensagens }
  }
  return {
    id: idDeLobby(baralho),
    name: baralho.nome,
    colorIdentity: identidadeDoBaralho(baralho),
    format: baralho.formato,
    commander: baralho.comandante?.carta.nome ?? null,
    cardCount: tamanhoDoDeck(baralho),
    legality,
    origin: 'editor',
  }
}
