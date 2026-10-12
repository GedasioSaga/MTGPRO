import { clsx } from 'clsx'
import { AnimatePresence, motion, useReducedMotion } from 'motion/react'
import { useCallback, useEffect, useMemo, useState } from 'react'
import type { CSSProperties, FormEvent, ReactNode } from 'react'
import { fetchDecks, fetchFormats } from '../../net/api'
import type { DeckInfo, FormatInfo } from '../../net/api'
import { useMatchStore } from '../../state/matchStore'
import { usePreferenciasStore } from '../../state/preferenciasStore'
import type { SeatFrame } from '../../types/protocol'
import type { Baralho } from '../editor/deckModel'
import { listarBaralhos } from '../editor/deckStorage'
import { SKIN, TARGETING_ARROW_FALLBACK } from '../forge/skin'
import type { SkinColor } from '../forge/skin'
import { CardBrowser } from './CardBrowser'
import { baralhoComoDeckInfo, ehBaralhoDeEditor, idDeLobby, paraCartasEmbutidas } from './deckEmbutido'
import { VoltarAoMenu } from '../nav/VoltarAoMenu'
import { IconButton } from '../ui/IconButton'
import './matchSetup.css'

/**
 * Os decks de `crates/mtg-cards/src/decks.rs`, com o id no formato que o
 * servidor gera (slug do nome). Só entram em cena se `GET /api/decks` falhar —
 * sem eles a tela de abertura ficaria vazia justamente quando o motor está fora
 * do ar e a partida vai cair no replay de demonstração.
 */
const FALLBACK_DECKS: readonly DeckInfo[] = [
  { id: 'goblin-onslaught', name: 'Goblin Onslaught', colorIdentity: ['R'], format: 'modern' },
  { id: 'azorius-control', name: 'Azorius Control', colorIdentity: ['W', 'U'], format: 'casual' },
  { id: 'selesnya-valor', name: 'Selesnya Valor', colorIdentity: ['W', 'G'], format: 'modern' },
  { id: 'gruul-stampede', name: 'Gruul Stampede', colorIdentity: ['R', 'G'], format: 'modern' },
  {
    id: 'conclave-of-emmara',
    name: 'Conclave of Emmara',
    colorIdentity: ['W', 'G'],
    format: 'commander',
    commander: 'Emmara, Soul of the Accord',
  },
  {
    id: 'storm-of-adeliz',
    name: 'Storm of Adeliz',
    colorIdentity: ['U', 'R'],
    format: 'commander',
    commander: 'Adeliz, the Cinder Wind',
  },
]

/**
 * Formatos embutidos, na ordem em que a tela os lista. Espelham
 * `Format::ALL` de `mtg-format`; `GET /api/formats` sobrescreve assim que
 * responde, e é ele quem traz a contagem de decks por formato.
 *
 * `casual` aparece como "Duelo" porque é isso que ele é aqui: dois jogadores,
 * sem lista de banidos. Só Commander é multiplayer (CR 903).
 */
const FALLBACK_FORMATS: readonly FormatInfo[] = [
  fallbackFormat('casual', 'Duelo', 40, 2),
  fallbackFormat('commander', 'Commander', 100, 4),
  fallbackFormat('standard', 'Standard', 60, 2),
  fallbackFormat('modern', 'Modern', 60, 2),
  fallbackFormat('pauper', 'Pauper', 60, 2),
]

function fallbackFormat(
  slug: string,
  name: string,
  minDeckSize: number,
  maxPlayers: number,
): FormatInfo {
  return {
    slug,
    name,
    minDeckSize,
    exactDeckSize: slug === 'commander' ? 100 : null,
    maxCopies: null,
    requiresCommander: slug === 'commander',
    minPlayers: 2,
    maxPlayers,
    deckCount: 0,
  }
}

/** Rótulo de tela por slug. O servidor manda "Casual"; a mesa chama de duelo. */
const FORMAT_LABEL: Readonly<Record<string, string>> = { casual: 'Duelo' }

/** Ordem de exibição dos formatos, independente da ordem que o servidor mande. */
const FORMAT_ORDER: readonly string[] = ['casual', 'commander', 'standard', 'modern', 'pauper']

type BotKind = 'random' | 'heuristic' | 'greedy'

const BOTS: readonly { kind: BotKind; label: string; blurb: string }[] = [
  { kind: 'random', label: 'Aleatório', blurb: 'Sorteia entre as jogadas legais.' },
  { kind: 'heuristic', label: 'Heurístico', blurb: 'Pesa tabuleiro, curva e vida.' },
  { kind: 'greedy', label: 'Ganancioso', blurb: 'Busca o maior ganho imediato.' },
]

const SPEEDS: readonly number[] = [0.5, 1, 2, 4]

const MAX_SEED = 0x7fffffff
const MAX_SEATS = 4
const SEAT_NUMERAL: readonly string[] = ['I', 'II', 'III', 'IV']

/**
 * A cor de identidade de cada assento, uma por aba/numeral/linha selecionada.
 *
 * Sourced de `skin.ts`, não inventada: `SKIN.ACTIVE` é o azul que já é "o"
 * acento do Forge nesta base (mesmo tom da barra de rolagem em `forge.css`),
 * e as outras três são `TARGETING_ARROW_FALLBACK` — as cores de seta de alvo
 * que o skin não define e que foram medidas do screenshot de referência
 * (`skin.ts`, comentário de `TARGETING_ARROW_FALLBACK`). Quatro cores porque
 * `MAX_SEATS` é 4.
 */
const SEAT_TINT: readonly SkinColor[] = [
  SKIN.ACTIVE,
  TARGETING_ARROW_FALLBACK.normal,
  TARGETING_ARROW_FALLBACK.combat,
  TARGETING_ARROW_FALLBACK.planeswalker,
]

/** `style` com a custom property que `matchSetup.css` lê para tingir o assento. */
interface SeatTintStyle extends CSSProperties {
  '--seat-tint': string
}

/**
 * A custom property, a partir de uma cor JÁ resolvida.
 *
 * Existe por um motivo de tipo, não de organização: TypeScript roda a checagem
 * de propriedade EXCEDENTE em literal de objeto escrito direto no lugar do
 * argumento. `style={{ '--seat-tint': x }}` é literal, e `--seat-tint` não
 * existe em `CSSProperties`, então ele reprova — mesmo com `satisfies
 * SeatTintStyle`, porque `satisfies` confere o tipo mas não desliga a checagem
 * na atribuição seguinte. Passar pelo RETORNO de uma função mata a checagem,
 * que é por isso que `seatTintStyle(index)` sempre funcionou nas outras três
 * chamadas e só a linha da lista de baralho quebrava.
 */
function tintStyle(css: string): SeatTintStyle {
  return { '--seat-tint': css }
}

function seatTintStyle(index: number): SeatTintStyle {
  return tintStyle(SEAT_NUMERAL[index] !== undefined ? SEAT_TINT[index].css : SEAT_TINT[0].css)
}

/** Escolha de um assento. `commander` vazio = usa o da própria lista. */
interface SeatChoice {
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

/** O que impede um assento de entrar na mesa, já em texto de tela. */
interface SeatProblem {
  seat: number
  deckName: string
  messages: readonly string[]
}

function randomSeed(): number {
  return Math.floor(Math.random() * MAX_SEED)
}

function formatLabel(format: FormatInfo): string {
  return FORMAT_LABEL[format.slug] ?? format.name
}

/** `true` quando a lista passa na validação do formato, ou quando não sabemos. */
function deckIsLegal(deck: DeckInfo, slug: string): boolean {
  return deck.legality?.[slug]?.legal ?? true
}

function deckViolations(deck: DeckInfo, slug: string): readonly string[] {
  return deck.legality?.[slug]?.violations ?? []
}

/**
 * A linha de descrição de um baralho na lista grande do centro. Ilegal fala
 * primeiro — é o que impede a mesa de começar, então é a informação que mais
 * importa naquele instante. Legal cai para o que a lista TEM: contagem de
 * cartas e comandante, cada um só se o servidor mandou (`cardCount` e
 * `commander` são opcionais — as listas embutidas de fallback não trazem
 * `cardCount` nenhuma).
 */
function deckSubtitle(deck: DeckInfo, formatSlug: string): string {
  const violations = deckViolations(deck, formatSlug)
  if (violations.length > 0) return violations.join(' · ')
  const parts: string[] = []
  if (deck.cardCount !== undefined) parts.push(`${deck.cardCount} cartas`)
  if (deck.commander !== null && deck.commander !== undefined) parts.push(`Comandante: ${deck.commander}`)
  return parts.length > 0 ? parts.join(' · ') : 'Baralho legal neste formato'
}

/** Tela de abertura. Fica no lugar da mesa enquanto nenhuma partida começou
 * (`connection === 'idle'`) e some assim que `start` é chamado — quem controla
 * a partida a partir daí é o HUD.
 */
export interface MatchSetupProps {
  /** A saída da mesa. Nenhuma partida começou ainda, então não pergunta nada. */
  onVoltarAoMenu: () => void
}

export function MatchSetup({ onVoltarAoMenu }: MatchSetupProps) {
  const connection = useMatchStore((s) => s.connection)
  const start = useMatchStore((s) => s.start)
  const serverError = useMatchStore((s) => s.error)
  const reduceMotion = useReducedMotion()

  const [decks, setDecks] = useState<readonly DeckInfo[]>(FALLBACK_DECKS)
  const [formats, setFormats] = useState<readonly FormatInfo[]>(FALLBACK_FORMATS)
  // Lido uma vez, na montagem: esta tela desmonta inteira ao navegar para o
  // Editor (`App.tsx` só a mantém montada durante `igniting`/`match`) e volta
  // a montar ao entrar de novo, então reabrir o lobby já relê o que o Editor
  // acabou de salvar. `listarBaralhos` nunca lança — baralho corrompido no
  // `localStorage` já sai filtrado de lá.
  const [baralhosEditor] = useState<readonly Baralho[]>(() => listarBaralhos())
  const [live, setLive] = useState(false)
  const [formatSlug, setFormatSlug] = useState('casual')
  const [seatCount, setSeatCount] = useState(2)
  const [seats, setSeats] = useState<readonly SeatChoice[]>(() =>
    FALLBACK_DECKS.slice(0, MAX_SEATS).map((deck) => ({
      deck: deck.id,
      bot: 'heuristic' as BotKind,
      human: false,
      commander: '',
    })),
  )
  const [seedText, setSeedText] = useState(() => String(randomSeed()))
  // A velocidade com que a mesa abre e preferencia do usuario, nao constante da
  // tela: as configuracoes mandam nela. A barra de reproducao segue mandando
  // depois que a partida comeca.
  const [speed, setSpeed] = useState(() => usePreferenciasStore.getState().velocidade)
  // Navegacao do catalogo amplo (~32 mil cartas do Scryfall). Sobrepoe a tela
  // de abertura em vez de substitui-la: a escolha de baralho continua intacta
  // atras dela quando o usuario volta.
  const [browsing, setBrowsing] = useState(false)
  // Qual assento o centro mostra agora. So apresentacao — o estado de cada
  // assento (deck/bot/human/commander) continua vivo em `seats` mesmo fora
  // de tela, exatamente como as quatro colunas simultaneas faziam antes.
  const [activeSeat, setActiveSeat] = useState(0)

  useEffect(() => {
    const controller = new AbortController()
    let cancelled = false

    const load = async (): Promise<void> => {
      try {
        const list = await fetchDecks(controller.signal)
        if (cancelled || list.length === 0) return
        setDecks(list)
        setLive(true)
        setSeats((current) =>
          current.map((seat, index) => ({
            ...seat,
            deck: (list[Math.min(index, list.length - 1)] ?? list[0]).id,
          })),
        )
      } catch {
        // Servidor fora do ar: a lista embutida sustenta a escolha, e o socket
        // cai sozinho no replay de demonstração quando a partida começar.
      }
    }

    const loadFormats = async (): Promise<void> => {
      try {
        const list = await fetchFormats(controller.signal)
        if (cancelled || list.length === 0) return
        setFormats(list)
      } catch {
        // Ficam os formatos embutidos.
      }
    }

    void load()
    void loadFormats()
    return () => {
      cancelled = true
      controller.abort()
    }
  }, [])

  const ordered = useMemo(
    () =>
      [...formats].sort(
        (a, b) => orderOf(a.slug, FORMAT_ORDER) - orderOf(b.slug, FORMAT_ORDER),
      ),
    [formats],
  )

  const format = useMemo(
    () => ordered.find((entry) => entry.slug === formatSlug) ?? ordered[0],
    [ordered, formatSlug],
  )

  /**
   * Os baralhos do Editor, na forma que o resto da tela já sabe desenhar e
   * validar. `legality` é calculada para TODOS os formatos de uma vez
   * (`baralhoComoDeckInfo`), então trocar `formatSlug` não recalcula nada
   * aqui — só troca qual chave `deckIsLegal`/`deckViolations` leem.
   */
  const decksEditor = useMemo(
    () => baralhosEditor.map((baralho) => baralhoComoDeckInfo(baralho, formats)),
    [baralhosEditor, formats],
  )

  /**
   * A lista que a mesa inteira enxerga: catálogo primeiro, Editor depois. É
   * ESTA lista, não `decks`, que decide o que aparece na tela e o que pode ser
   * escolhido — `decks` continua existindo separado só porque é o que o efeito
   * de carga (`fetchDecks`) e o selo "Baralhos vindos do motor" precisam.
   */
  const todosDecks = useMemo(() => [...decks, ...decksEditor], [decks, decksEditor])

  /**
   * O contador ao lado de cada formato, recontado sobre `todosDecks`.
   *
   * O `deckCount` que `GET /api/formats` manda conta só os `.lua` do motor —
   * o servidor não tem como saber dos baralhos do Editor, que vivem no
   * `localStorage` deste navegador. Sem esta recontagem a barra lateral diz
   * "Commander 2" com seis baralhos legais logo ao lado, e o número que o
   * jogador lê primeiro é o único errado da tela.
   */
  const formatosComContagem = useMemo(
    () =>
      ordered.map((entry) => ({
        ...entry,
        deckCount: todosDecks.filter((deck) => deckIsLegal(deck, entry.slug)).length,
      })),
    [ordered, todosDecks],
  )

  /** Baralho do Editor por id de lobby — o que `handleSubmit` consulta para
   *  montar o `deckList` do assento, sem precisar varrer o array de novo. */
  const baralhosEditorPorId = useMemo(
    () => new Map(baralhosEditor.map((baralho) => [idDeLobby(baralho), baralho])),
    [baralhosEditor],
  )

  const activeSeats = useMemo(() => seats.slice(0, seatCount), [seats, seatCount])

  // O assento em foco no centro nunca pode apontar para fora da mesa atual —
  // trocar de formato pode reduzir `seatCount` (Duelo tem so 2), e sem isto o
  // centro ficaria mostrando um assento que a mesa nao tem mais.
  useEffect(() => {
    setActiveSeat((current) => Math.min(current, seatCount - 1))
  }, [seatCount])

  /**
   * Troca de formato reescreve a mesa: o número de jogadores volta para dentro
   * da faixa e cada assento que ficou com deck ilegal pega o primeiro legal.
   * Sem isso, mudar para Commander deixaria quatro decks de 60 na tela e o
   * botão de iniciar morto sem explicação óbvia.
   */
  const chooseFormat = useCallback(
    (next: FormatInfo) => {
      setFormatSlug(next.slug)
      setSeatCount((count) => Math.min(Math.max(count, next.minPlayers), next.maxPlayers))
      setSeats((current) =>
        current.map((seat) => {
          const chosen = todosDecks.find((entry) => entry.id === seat.deck)
          if (chosen !== undefined && deckIsLegal(chosen, next.slug)) return seat
          const legal = todosDecks.find((entry) => deckIsLegal(entry, next.slug))
          return legal === undefined ? seat : { ...seat, deck: legal.id, commander: '' }
        }),
      )
    },
    [todosDecks],
  )

  const patchSeat = useCallback((index: number, patch: Partial<SeatChoice>) => {
    setSeats((current) =>
      current.map((seat, i) => {
        if (i === index) return { ...seat, ...patch }
        // Marcar um assento como seu DESMARCA os outros. A exclusividade vive
        // aqui, e nao numa validacao que reprova depois: a mesa nunca chega a
        // um estado invalido, entao nao ha o que explicar ao usuario.
        if (patch.human === true) return { ...seat, human: false }
        return seat
      }),
    )
  }, [])

  const problems = useMemo<readonly SeatProblem[]>(() => {
    const out: SeatProblem[] = []
    activeSeats.forEach((seat, index) => {
      const deck = todosDecks.find((entry) => entry.id === seat.deck)
      if (deck === undefined) {
        out.push({ seat: index, deckName: seat.deck, messages: ['deck desconhecido'] })
        return
      }
      const messages = deckViolations(deck, formatSlug)
      if (messages.length > 0) out.push({ seat: index, deckName: deck.name, messages })
    })
    return out
  }, [activeSeats, todosDecks, formatSlug])

  const blocked = problems.length > 0

  const handleSubmit = useCallback(
    (event: FormEvent<HTMLFormElement>) => {
      event.preventDefault()
      if (blocked) return
      const parsed = Number.parseInt(seedText, 10)
      const seed = Number.isFinite(parsed) && parsed >= 0 ? parsed % (MAX_SEED + 1) : randomSeed()
      const frames: SeatFrame[] = activeSeats.map((seat) => {
        // So vai no fio quando e verdade: `human: false` em quatro assentos
        // seria ruido num frame que o cliente antigo tambem manda.
        const human = seat.human ? { human: true as const } : {}

        if (ehBaralhoDeEditor(seat.deck)) {
          const baralho = baralhosEditorPorId.get(seat.deck)
          // `blocked` já teria barrado o envio se este id não resolvesse mais
          // para um baralho — só chegaria aqui se o `localStorage` mudasse
          // ENTRE o clique e este map. Sem o baralho não há `deckList` para
          // montar; cai para `deck` como o catálogo faria com um id
          // desconhecido, e o servidor recusa com o mesmo "deck desconhecido".
          if (baralho === undefined) return { deck: seat.deck, bot: seat.bot, ...human }

          const frame: SeatFrame = { deckList: paraCartasEmbutidas(baralho), bot: seat.bot, ...human }
          // Com `deckList` não há lista prévia para declarar comandante — a
          // escolha do assento vence, e na ausência dela é o comandante que o
          // próprio baralho do Editor tem (ver `SeatRequest::commander`).
          const comandante = seat.commander.length > 0 ? seat.commander : baralho.comandante?.carta.nome
          if (comandante !== undefined && comandante.length > 0) frame.commander = comandante
          return frame
        }

        const frame: SeatFrame = { deck: seat.deck, bot: seat.bot, ...human }
        if (seat.commander.length > 0) frame.commander = seat.commander
        return frame
      })
      start({ format: formatSlug, seats: frames, seed, speed })
    },
    [activeSeats, baralhosEditorPorId, blocked, formatSlug, seedText, speed, start],
  )

  const fade = reduceMotion ? undefined : { duration: 0.26, ease: [0.16, 1, 0.3, 1] as const }
  const rise = (delay: number) =>
    reduceMotion ? undefined : { duration: 0.42, delay, ease: [0.16, 1, 0.3, 1] as const }
  // Troca de aba de assento: acao de media frequencia (algumas vezes por
  // sessao, nao dezenas por dia), entao ganha um deslize curto — abaixo de
  // 300ms, ease-out por ser entrada em tela (emil-kowalski-ui-craft).
  const seatSwap = reduceMotion ? undefined : { duration: 0.16, ease: [0.16, 1, 0.3, 1] as const }

  const commanderNames = useMemo(
    () =>
      todosDecks
        .map((deck) => deck.commander)
        .filter((name): name is string => typeof name === 'string' && name.length > 0),
    [todosDecks],
  )

  const size =
    format.exactDeckSize !== null
      ? `${format.exactDeckSize} cartas`
      : `mínimo ${format.minDeckSize} cartas`

  /**
   * O assento em foco. O `??` cobre `activeSeat` fora de faixa depois de
   * diminuir o número de jogadores.
   *
   * NÃO entra na condição de visibilidade da tela, e isso é deliberado. Ele
   * entrava, e o efeito era que uma lista de assentos vazia — `/api/formats`
   * devolvendo `maxPlayers <= 0` para algum formato, dado que o cliente não
   * valida — apagava a tela INTEIRA, junto com o "Voltar ao menu". O usuário
   * ficaria preso numa tela preta sem saída, que é o modo de falha exato que
   * `MatchBooting` foi escrito para acabar. Visibilidade é do estado da
   * conexão; assento ausente é problema do miolo, e o miolo resolve abaixo.
   */
  const seat: SeatChoice | undefined = activeSeats[activeSeat] ?? activeSeats[0]

  return (
    <>
      <AnimatePresence>
        {connection === 'idle' ? (
          <motion.div
            key="match-setup"
            className="matchSetup"
            initial={reduceMotion ? false : { opacity: 0 }}
            animate={{ opacity: 1 }}
            exit={reduceMotion ? { opacity: 0 } : { opacity: 0, scale: 1.015 }}
            transition={fade}
          >
            <Backdrop />

            <motion.form
              onSubmit={handleSubmit}
              aria-label="Configuração da partida"
              className="matchSetup__shell"
              initial={reduceMotion ? false : { opacity: 0, y: 16 }}
              animate={{ opacity: 1, y: 0 }}
              transition={rise(0.04)}
            >
              <NavRail
                formats={formatosComContagem}
                selected={formatSlug}
                onSelect={chooseFormat}
                onVoltarAoMenu={onVoltarAoMenu}
                browsing={browsing}
              />

              <div className="matchSetup__center">
                <header className="matchSetup__header">
                  <h1 className="matchSetup__title">Selecionar baralhos</h1>
                  <p className="matchSetup__subtitle">
                    {/* O texto precisa acompanhar o estado da própria tela: com um
                        assento marcado como seu, "nenhuma mão humana" contradiz o
                        botão logo abaixo, que já diz "Você joga neste assento". */}
                    {seats.some((s) => s.human)
                      ? seatCount - 1 === 1
                        ? 'Você joga num assento, um bot joga no outro.'
                        : `Você joga num assento, ${seatCount - 1} bots jogam nos outros.`
                      : `${seatCount} bots, um baralho cada, nenhuma mão humana.`}{' '}
                    {formatLabel(format)}, {size}.
                  </p>
                  <span
                    className={clsx('matchSetup__engineBadge', live && 'matchSetup__engineBadge--live')}
                  >
                    <span className="matchSetup__engineDot" aria-hidden="true" />
                    {live ? 'Baralhos vindos do motor' : 'Motor offline — baralhos embutidos'}
                  </span>
                </header>

                {serverError !== null ? <ServerRejection message={serverError} /> : null}

                <div className="matchSetup__seatTabs" role="tablist" aria-label="Assento em edição">
                  {activeSeats.map((entry, index) => (
                    <button
                      key={index}
                      type="button"
                      role="tab"
                      aria-selected={index === activeSeat}
                      className={clsx(
                        'matchSetup__seatTab',
                        index === activeSeat && 'matchSetup__seatTab--selected',
                      )}
                      style={seatTintStyle(index)}
                      onClick={() => setActiveSeat(index)}
                    >
                      <span className="matchSetup__seatTabNumeral" aria-hidden="true">
                        {SEAT_NUMERAL[index]}
                      </span>
                      Jogador {index + 1}
                      {entry.human ? (
                        <span className="matchSetup__seatTabHuman" aria-hidden="true">
                          ●
                        </span>
                      ) : null}
                    </button>
                  ))}
                </div>

                <AnimatePresence mode="wait" initial={false}>
                  <motion.div
                    key={activeSeat}
                    className="matchSetup__seatPanel matchSetup__scroll"
                    initial={reduceMotion ? false : { opacity: 0, x: 6 }}
                    animate={{ opacity: 1, x: 0 }}
                    exit={reduceMotion ? { opacity: 0 } : { opacity: 0, x: -6 }}
                    transition={seatSwap}
                  >
                    {seat === undefined ? (
                      /* Só acontece se o formato vier do servidor sem assento
                         nenhum. O miolo some, o resto da tela fica — inclusive
                         o "Voltar ao menu" do trilho esquerdo. */
                      <p className="matchSetup__empty">
                        Este formato não declarou nenhum assento. Escolha outro no trilho à
                        esquerda, ou volte ao menu.
                      </p>
                    ) : (
                      <SeatPanel
                        index={activeSeat}
                        seat={seat}
                        decks={todosDecks}
                        formatSlug={formatSlug}
                        requiresCommander={format.requiresCommander}
                        commanderNames={commanderNames}
                        onPatch={patchSeat}
                      />
                    )}
                  </motion.div>
                </AnimatePresence>

                {blocked ? (
                  <ViolationPanel problems={problems} format={format} onJump={setActiveSeat} />
                ) : null}

                <div className="matchSetup__footer">
                  <button
                    type="submit"
                    disabled={blocked}
                    title={blocked ? 'Corrija as violações de legalidade para iniciar' : undefined}
                    className="matchSetup__start"
                  >
                    {seatCount === 2 ? 'Iniciar duelo' : `Iniciar mesa de ${seatCount}`}
                  </button>
                </div>
              </div>

              <SubRail
                seatCount={seatCount}
                minPlayers={format.minPlayers}
                maxPlayers={format.maxPlayers}
                onSeatCount={setSeatCount}
                seed={seedText}
                onSeed={setSeedText}
                onRollSeed={() => setSeedText(String(randomSeed()))}
                speed={speed}
                onSpeed={setSpeed}
                onExplore={() => setBrowsing(true)}
              />
            </motion.form>
          </motion.div>
        ) : null}
      </AnimatePresence>
      <CardBrowser open={browsing} onClose={() => setBrowsing(false)} />
    </>
  )
}

function orderOf(slug: string, order: readonly string[]): number {
  const index = order.indexOf(slug)
  return index === -1 ? order.length : index
}

/** Feltro sob holofote atrás da casca — a mesa aparece antes da partida. */
function Backdrop() {
  return (
    <div aria-hidden="true" className="matchSetup__backdrop table-felt">
      <div className="matchSetup__backdropGlow" />
    </div>
  )
}

/** O que o servidor respondeu ao recusar o último `start`. */
function ServerRejection({ message }: { message: string }) {
  return (
    <div role="alert" className="matchSetup__banner">
      <p className="matchSetup__bannerTitle">O motor recusou a mesa</p>
      <ul className="matchSetup__bannerList">
        {message.split('\n').map((line, index) => (
          <li key={index}>{line}</li>
        ))}
      </ul>
    </div>
  )
}

/**
 * Trilho de navegação primário — o formato decide a mesa inteira (jogadores
 * possíveis, legalidade de cada deck), então é ele que ocupa o nav, no mesmo
 * papel que o menu de modo do Forge tem sobre o resto da tela.
 */
function NavRail({
  formats,
  selected,
  onSelect,
  onVoltarAoMenu,
  browsing,
}: {
  formats: readonly FormatInfo[]
  selected: string
  onSelect: (format: FormatInfo) => void
  onVoltarAoMenu: () => void
  browsing: boolean
}) {
  return (
    <aside className="matchSetup__railNav matchSetup__scroll">
      <p className="matchSetup__brand">Magic: The Gathering</p>

      <div>
        <p className="matchSetup__navLabel">Formato</p>
        <div className="matchSetup__navList" role="radiogroup" aria-label="Formato da partida">
          {formats.map((entry) => (
            <button
              key={entry.slug}
              type="button"
              role="radio"
              aria-checked={entry.slug === selected}
              title={`${entry.deckCount} baralho(s) legal(is) neste formato`}
              className={clsx(
                'matchSetup__navItem',
                entry.slug === selected && 'matchSetup__navItem--selected',
              )}
              onClick={() => onSelect(entry)}
            >
              <span>{formatLabel(entry)}</span>
              <span className="matchSetup__navCount">{entry.deckCount}</span>
            </button>
          ))}
        </div>
      </div>

      <div className="matchSetup__backSlot">
        {/* Com o catálogo aberto, `Escape` é dele: fecha a sobreposição em
            vez de largar a configuração inteira. */}
        <VoltarAoMenu
          className="matchSetup__backBtn"
          atalhoEsc={!browsing}
          onBack={onVoltarAoMenu}
        />
      </div>
    </aside>
  )
}

/** Tudo que impede a mesa de começar, por assento. */
function ViolationPanel({
  problems,
  format,
  onJump,
}: {
  problems: readonly SeatProblem[]
  format: FormatInfo
  onJump: (seat: number) => void
}) {
  return (
    <div role="alert" className="matchSetup__banner">
      <p className="matchSetup__bannerTitle">
        Legalidade em {formatLabel(format)} — corrija para iniciar
      </p>
      <div style={{ display: 'grid', gap: 6 }}>
        {problems.map((problem) => (
          <div key={problem.seat}>
            <button
              type="button"
              onClick={() => onJump(problem.seat)}
              style={{
                background: 'none',
                border: 'none',
                padding: 0,
                margin: 0,
                font: 'inherit',
                fontWeight: 600,
                fontSize: '12.5px',
                color: '#fff',
                cursor: 'pointer',
                textAlign: 'left',
              }}
            >
              Jogador {problem.seat + 1} — {problem.deckName}
            </button>
            <ul className="matchSetup__bannerList">
              {problem.messages.map((message, index) => (
                <li key={index}>{message}</li>
              ))}
            </ul>
          </div>
        ))}
      </div>
    </div>
  )
}

interface SeatPanelProps {
  index: number
  seat: SeatChoice
  decks: readonly DeckInfo[]
  formatSlug: string
  requiresCommander: boolean
  commanderNames: readonly string[]
  onPatch: (index: number, patch: Partial<SeatChoice>) => void
}

/**
 * O conteúdo do centro para UM assento — a linha grande por escolha que o
 * Forge usa em `quest-duels.png` (miniatura + nome + descrição + seletor à
 * direita), em vez da listinha de texto rolável de 4 linhas da tela antiga.
 */
function SeatPanel({
  index,
  seat,
  decks,
  formatSlug,
  requiresCommander,
  commanderNames,
  onPatch,
}: SeatPanelProps) {
  const selectedDeck = decks.find((entry) => entry.id === seat.deck) ?? decks[0]
  const declared = selectedDeck?.commander ?? null

  // `minInlineSize: 0` não é enfeite: o UA stylesheet dá a TODO `fieldset` um
  // `min-inline-size: min-content`, e sem anular isso ele se recusa a encolher
  // abaixo do próprio conteúdo. Uma linha de violação longa ("formato exige
  // comandante e a lista não declara nenhum · …") esticava a coluna inteira
  // para ~2200px dentro de um painel de 730px, e o `text-overflow: ellipsis`
  // de `.matchSetup__deckSub` nunca disparava porque o elemento nunca chegava
  // a ser apertado.
  return (
    <fieldset
      style={{
        border: 'none',
        margin: 0,
        padding: 0,
        minInlineSize: 0,
        display: 'flex',
        flexDirection: 'column',
        gap: 14,
      }}
    >
      <legend className="sr-only">Jogador {index + 1}</legend>

      <div className="matchSetup__seatHead">
        <div className="matchSetup__seatWho">
          <span className="matchSetup__numeral" style={seatTintStyle(index)} aria-hidden="true">
            {SEAT_NUMERAL[index]}
          </span>
          <span className="matchSetup__seatName">Jogador {index + 1}</span>
        </div>

        {/* Quem senta. Fica ao lado do numeral de proposito: marcado, o bot
            deixa de ser o adversario e vira a sua reserva. */}
        <button
          type="button"
          aria-pressed={seat.human}
          className={clsx('matchSetup__humanToggle', seat.human && 'matchSetup__humanToggle--on')}
          style={seat.human ? seatTintStyle(index) : undefined}
          onClick={() => onPatch(index, { human: !seat.human })}
        >
          {seat.human ? 'Você joga neste assento' : 'Eu jogo neste assento'}
        </button>
      </div>

      {requiresCommander ? (
        <CommanderField
          seat={index}
          value={seat.commander}
          declared={declared}
          options={commanderNames}
          onChange={(next) => onPatch(index, { commander: next })}
        />
      ) : null}

      <div
        className="matchSetup__field"
        role="radiogroup"
        aria-label={seat.human ? `Reserva do jogador ${index + 1}` : `Bot do jogador ${index + 1}`}
      >
        <span className="matchSetup__fieldLabel">{seat.human ? 'Reserva' : 'Bot'}</span>
        <div className="matchSetup__segRow">
          {BOTS.map((option) => (
            <Segment
              key={option.kind}
              selected={option.kind === seat.bot}
              title={option.blurb}
              onSelect={() => onPatch(index, { bot: option.kind })}
            >
              {option.label}
            </Segment>
          ))}
        </div>
        <p className="matchSetup__botHint">
          {seat.human
            ? 'Decide por voce se a conexao cair ou o prazo passar.'
            : BOTS.find((option) => option.kind === seat.bot)?.blurb}
        </p>
      </div>

      <div
        className="matchSetup__deckList"
        role="radiogroup"
        aria-label={`Baralho do jogador ${index + 1}`}
      >
        {decks.map((entry) => (
          <DeckRow
            key={entry.id}
            deck={entry}
            selected={entry.id === seat.deck}
            legal={deckIsLegal(entry, formatSlug)}
            subtitle={deckSubtitle(entry, formatSlug)}
            tint={SEAT_TINT[index]}
            onSelect={() => onPatch(index, { deck: entry.id, commander: '' })}
          />
        ))}
      </div>
    </fieldset>
  )
}

/** CR 903.3 — quem comanda o deck. Vazio significa "o que a lista declara". */
function CommanderField({
  seat,
  value,
  declared,
  options,
  onChange,
}: {
  seat: number
  value: string
  declared: string | null
  options: readonly string[]
  onChange: (next: string) => void
}) {
  const id = `commander-${seat}`
  return (
    <div className="matchSetup__field">
      <label htmlFor={id} className="matchSetup__fieldLabel">
        Comandante
      </label>
      <select
        id={id}
        value={value}
        onChange={(event) => onChange(event.target.value)}
        className="matchSetup__select"
      >
        <option value="">
          {declared === null ? 'Padrão da lista' : `${declared} (da lista)`}
        </option>
        {options.map((name) => (
          <option key={name} value={name}>
            {name}
          </option>
        ))}
      </select>
    </div>
  )
}

function DeckRow({
  deck,
  selected,
  legal,
  subtitle,
  tint,
  onSelect,
}: {
  deck: DeckInfo
  selected: boolean
  legal: boolean
  subtitle: string
  tint: SkinColor
  onSelect: () => void
}) {
  const colors = deck.colorIdentity !== undefined && deck.colorIdentity.length > 0
    ? deck.colorIdentity.join('')
    : null
  return (
    <button
      type="button"
      role="radio"
      aria-checked={selected}
      onClick={onSelect}
      title={legal ? undefined : 'Não é legal no formato escolhido'}
      style={selected ? tintStyle(tint.css) : undefined}
      className={clsx(
        'matchSetup__deckRow',
        selected && 'matchSetup__deckRow--selected',
        !legal && 'matchSetup__deckRow--illegal',
      )}
    >
      <span className="matchSetup__deckThumb" aria-hidden="true">
        {deck.name.charAt(0)}
        {colors !== null ? <span className="matchSetup__deckColors">{colors}</span> : null}
      </span>
      <span className="matchSetup__deckMeta">
        <span className="matchSetup__deckNameRow">
          <span className="matchSetup__deckName">{deck.name}</span>
          {/* Requisito 1: de onde o baralho veio não pode exigir adivinhação.
              Só o Editor ganha etiqueta — o catálogo é o padrão silencioso. */}
          {deck.origin === 'editor' ? (
            <span className="matchSetup__deckOriginTag">Meu baralho</span>
          ) : null}
        </span>
        <span className={clsx('matchSetup__deckSub', !legal && 'matchSetup__deckSub--illegal')}>
          {subtitle}
        </span>
      </span>
      <span className="matchSetup__deckRadio" aria-hidden="true" />
    </button>
  )
}

function Segment({
  selected,
  title,
  disabled = false,
  onSelect,
  children,
}: {
  selected: boolean
  title?: string
  disabled?: boolean
  onSelect: () => void
  children: ReactNode
}) {
  return (
    <button
      type="button"
      role="radio"
      aria-checked={selected}
      aria-disabled={disabled}
      disabled={disabled}
      title={title}
      onClick={onSelect}
      className={clsx('matchSetup__seg', selected && !disabled && 'matchSetup__seg--selected')}
    >
      {children}
    </button>
  )
}

/** Submenu à direita: ajustes finos que não decidem a mesa, só como ela roda. */
function SubRail({
  seatCount,
  minPlayers,
  maxPlayers,
  onSeatCount,
  seed,
  onSeed,
  onRollSeed,
  speed,
  onSpeed,
  onExplore,
}: {
  seatCount: number
  minPlayers: number
  maxPlayers: number
  onSeatCount: (next: number) => void
  seed: string
  onSeed: (next: string) => void
  onRollSeed: () => void
  speed: number
  onSpeed: (next: number) => void
  onExplore: () => void
}) {
  const options = [2, 3, 4]
  return (
    <aside className="matchSetup__railSub matchSetup__scroll">
      <div className="matchSetup__field" role="radiogroup" aria-label="Número de jogadores">
        <span className="matchSetup__fieldLabel">Jogadores</span>
        <div className="matchSetup__segRow">
          {options.map((count) => {
            const allowed = count >= minPlayers && count <= maxPlayers
            return (
              <Segment
                key={count}
                selected={count === seatCount}
                disabled={!allowed}
                title={allowed ? undefined : 'O formato escolhido é de duelo'}
                onSelect={() => onSeatCount(count)}
              >
                {count}
              </Segment>
            )
          })}
        </div>
      </div>

      <div className="matchSetup__field">
        <label htmlFor="match-seed" className="matchSetup__fieldLabel">
          Semente
        </label>
        <div className="matchSetup__seedRow">
          <input
            id="match-seed"
            type="number"
            min={0}
            max={MAX_SEED}
            inputMode="numeric"
            value={seed}
            onChange={(event) => onSeed(event.target.value)}
            className="matchSetup__seedInput"
          />
          <IconButton label="Sortear semente" icon={<DiceIcon />} tone="metal" onClick={onRollSeed} />
        </div>
      </div>

      <div className="matchSetup__field" role="radiogroup" aria-label="Velocidade inicial">
        <span className="matchSetup__fieldLabel">Velocidade</span>
        <div className="matchSetup__segRow">
          {SPEEDS.map((option) => (
            <Segment key={option} selected={option === speed} onSelect={() => onSpeed(option)}>
              {option}×
            </Segment>
          ))}
        </div>
      </div>

      <button type="button" onClick={onExplore} className="matchSetup__explore">
        Explorar cartas
      </button>
    </aside>
  )
}

function DiceIcon() {
  return (
    <svg viewBox="0 0 24 24" fill="none" aria-hidden="true">
      <rect x="3.5" y="3.5" width="17" height="17" rx="4" stroke="currentColor" strokeWidth="1.6" />
      <circle cx="8.5" cy="8.5" r="1.5" fill="currentColor" />
      <circle cx="15.5" cy="15.5" r="1.5" fill="currentColor" />
      <circle cx="12" cy="12" r="1.5" fill="currentColor" />
    </svg>
  )
}
