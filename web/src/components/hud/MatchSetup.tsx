import { clsx } from 'clsx'
import { AnimatePresence, motion } from 'motion/react'
import { useCallback, useEffect, useId, useMemo, useRef, useState } from 'react'
import type { CSSProperties, FormEvent, MouseEvent, ReactElement } from 'react'
import {
  ALTURA_NATIVA_CARTA,
  Botao,
  Brasas,
  FundoAurora,
  LARGURA_NATIVA_CARTA,
  PainelVidro,
  Pilula,
  PontosDeMana,
  Seletor,
  TopoDeTela,
  estiloCascata,
  larguraSegura,
  useMovimentoReduzido,
} from '../../design/moderno'
import type { OpcaoSeletor } from '../../design/moderno'
import { fetchDecks, fetchEngines, fetchFormats } from '../../net/api'
import type { DeckInfo, FormatInfo } from '../../net/api'
import { useMatchStore } from '../../state/matchStore'
import { usePreferenciasStore } from '../../state/preferenciasStore'
import { ENGINES } from '../../types/protocol'
import type { Engine, SeatFrame } from '../../types/protocol'
import { BotaoDeRetrato } from '../avatar/Retrato'
import { chaveDoAssento, nomeDoComandante } from '../avatar/retratos'
import { useCardImageUrl } from '../card/cardImage'
import type { Baralho } from '../editor/deckModel'
import { listarBaralhos } from '../editor/deckStorage'
import { armazenamentoDoNavegador } from '../editor/modoDoCatalogo'
import { CardBrowser } from './CardBrowser'
import { assentoDoEditor, avisoForaDoMotor, baralhoComoDeckInfo, ehBaralhoDeEditor, idDeLobby } from './deckEmbutido'
import { GradeDeBaralhos } from './GradeDeBaralhos'
import { esquecerPedidoDeBaralho, lerPedidoDeBaralho } from './pedidoDeBaralho'
import {
  deckIsLegal,
  deckViolations,
  deslocamentoDoRealce,
  destaqueDoBaralho,
  deveIniciarComEnter,
  formatLabel,
  motivoDosJogadores,
  orderOf,
  quemSenta,
  resumoDaMesa,
  resumoDoAssento,
  seloDoLobby,
} from './lobby'
import type { Destaque } from './lobby'
import {
  VELOCIDADES_DA_MESA,
  decksDoLobby,
  gravarTextoDaMesa,
  lerTextoDaMesa,
  restaurarMesa,
  textoDaMesa,
} from './mesaDoLobby'
import type { BotKind, ContextoDaMesa, SeatChoice } from './mesaDoLobby'
import { decidirMotor, podeIniciar, rotuloDoMotor, situacaoDoForge } from './motorDaPartida'
import type { SituacaoDoForge } from './motorDaPartida'
import './matchSetup.css'

/**
 * Os decks de `crates/mtg-cards/src/decks.rs`, com o id no formato que o
 * servidor gera (slug do nome). Só entram em cena se `GET /api/decks` falhar —
 * sem eles a tela de abertura ficaria vazia justamente quando o motor está fora
 * do ar e a partida vai cair no replay de demonstração. São decks de exemplo:
 * como os do servidor, só aparecem com `mostrarDecksDeExemplo` ligado.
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
    // Os mesmos tetos de `EditorScreen.FORMATOS_EMBUTIDOS`: sem eles, com o
    // servidor fora, o lobby aprovaria 20 cópias que o editor reprova.
    maxCopies: slug === 'commander' ? 1 : slug === 'casual' ? null : 4,
    requiresCommander: slug === 'commander',
    minPlayers: 2,
    maxPlayers,
    deckCount: 0,
  }
}

/** Ordem de exibição dos formatos, independente da ordem que o servidor mande. */
const FORMAT_ORDER: readonly string[] = ['casual', 'commander', 'standard', 'modern', 'pauper']

const BOTS: readonly { kind: BotKind; label: string; blurb: string }[] = [
  { kind: 'random', label: 'Aleatório', blurb: 'Sorteia entre as jogadas legais.' },
  { kind: 'heuristic', label: 'Heurístico', blurb: 'Pesa tabuleiro, curva e vida.' },
  { kind: 'greedy', label: 'Ganancioso', blurb: 'Busca o maior ganho imediato.' },
]

/** O nível do bot no seletor segmentado. A descrição vira a dica (`title`) de
 *  cada opção e, a da escolhida, linha visível embaixo do seletor. */
const OPCOES_BOT: readonly OpcaoSeletor<BotKind>[] = BOTS.map((bot) => ({
  valor: bot.kind,
  rotulo: bot.label,
  dica: bot.blurb,
}))

const OPCOES_VELOCIDADE: readonly OpcaoSeletor<number>[] = VELOCIDADES_DA_MESA.map((speed) => ({
  valor: speed,
  rotulo: `${speed}×`,
}))

/** As contagens de jogadores que a tela oferece; o formato apaga as que não aceita. */
const CONTAGENS_DE_JOGADORES: readonly number[] = [2, 3, 4]

const MAX_SEED = 0x7fffffff

/**
 * Quanto tempo depois de abrir a tela um elemento novo ainda entra em cascata.
 * Cobre a cascata inteira (12 passos de 50 ms) e a lista do servidor chegando
 * logo depois; o que monta mais tarde entra sem atraso.
 */
const JANELA_DA_CASCATA_MS = 700

/** Miniatura da carta do baralho no cartão do assento — muito abaixo do nativo. */
const LARGURA_MINIATURA = larguraSegura(44, LARGURA_NATIVA_CARTA)
const ALTURA_MINIATURA = Math.round((LARGURA_MINIATURA * ALTURA_NATIVA_CARTA) / LARGURA_NATIVA_CARTA)

/**
 * O que já faz algo com `Enter` sozinho. Com o foco num destes, o atalho de
 * iniciar não age: o botão aperta a si mesmo e o campo de semente submete o
 * formulário pelo caminho nativo.
 */
const SELETOR_INTERATIVO =
  'button, a[href], input, select, textarea, summary, [role="button"], [role="radio"], [role="tab"], [contenteditable=""], [contenteditable="true"]'

/** A opção já escolhida de um grupo (baralho, formato, seletor): ali o `Enter` inicia. */
const SELETOR_ESCOLHA_MARCADA = '[role="radio"][aria-checked="true"]'

/** O que impede um assento de entrar na mesa, já em texto de tela. */
interface SeatProblem {
  seat: number
  deckName: string
  messages: readonly string[]
  /**
   * O assento não tem baralho que resolva (nenhum seu serve no formato, ou o
   * escolhido sumiu). Trava nos dois motores: não há lista para mandar.
   */
  semBaralho: boolean
}

/** Nome de tela do baralho do assento, inclusive quando ele não resolve. */
function nomeDoBaralhoDoAssento(deck: DeckInfo | undefined, idEscolhido: string): string {
  if (deck !== undefined) return deck.name
  return idEscolhido === '' ? 'Sem baralho' : idEscolhido
}

function randomSeed(): number {
  return Math.floor(Math.random() * MAX_SEED)
}

function rotuloDoBot(kind: BotKind): string {
  return BOTS.find((bot) => bot.kind === kind)?.label ?? kind
}

/** Tela de abertura. Fica no lugar da mesa enquanto nenhuma partida começou
 * (`connection === 'idle'`) e some assim que `start` é chamado — quem controla
 * a partida a partir daí é o HUD.
 */
export interface MatchSetupProps {
  /** A saída da mesa. Nenhuma partida começou ainda, então não pergunta nada. */
  onVoltarAoMenu: () => void
  /** Vai ao Editor de Deck: o atalho da grade quando nenhum baralho serve no formato. */
  onAbrirEditor: () => void
}

export function MatchSetup({ onVoltarAoMenu, onAbrirEditor }: MatchSetupProps) {
  const connection = useMatchStore((s) => s.connection)
  const start = useMatchStore((s) => s.start)
  const serverError = useMatchStore((s) => s.error)
  const reduzido = useMovimentoReduzido()

  const [decks, setDecks] = useState<readonly DeckInfo[]>(FALLBACK_DECKS)
  const [formats, setFormats] = useState<readonly FormatInfo[]>(FALLBACK_FORMATS)
  // Lido uma vez, na montagem: esta tela desmonta inteira ao navegar para o
  // Editor (`App.tsx` só a mantém montada durante `igniting`/`match`) e volta
  // a montar ao entrar de novo, então reabrir o lobby já relê o que o Editor
  // acabou de salvar. `listarBaralhos` nunca lança — baralho corrompido no
  // `localStorage` já sai filtrado de lá.
  const [baralhosEditor, setBaralhosEditor] = useState<readonly Baralho[]>(() => listarBaralhos())
  /** "Importar do Forge" no estado vazio da grade gravou: relê os baralhos. */
  const relerBaralhosEditor = useCallback(() => setBaralhosEditor(listarBaralhos()), [])
  // "Jogar" numa caixa do Editor: o Jogador 1 já nasce com aquele baralho, e o
  // lobby abre no formato dele (`pedidoDeBaralho.ts`).
  const [pedido] = useState(lerPedidoDeBaralho)
  useEffect(() => esquecerPedidoDeBaralho(), [])
  // Salvar o baralho em OUTRA aba do mesmo endereço também chega aqui: o
  // evento `storage` só dispara nas outras abas, que é exatamente o caso.
  useEffect(() => {
    const aoMudar = (evento: StorageEvent): void => {
      if (evento.key === null || evento.key.startsWith('mtgpro.baralhos')) setBaralhosEditor(listarBaralhos())
    }
    window.addEventListener('storage', aoMudar)
    return () => window.removeEventListener('storage', aoMudar)
  }, [])
  const [live, setLive] = useState(false)
  // Os de exemplo (catálogo do servidor, ou os embutidos sem ele) só entram na
  // grade com a preferência ligada; os do Editor, sempre. Motor e velocidade
  // das Configurações vão junto da mesa guardada (`textoDaMesa`).
  const mostrarExemplos = usePreferenciasStore((s) => s.mostrarDecksDeExemplo)
  const motorPadrao = usePreferenciasStore((s) => s.motorPadrao)
  const velocidadePadrao = usePreferenciasStore((s) => s.velocidade)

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

  // A mesa com que a tela abre: a última que o jogador montou, revalidada
  // contra os baralhos de agora, ou a primeira mesa — Commander de 4, você no
  // assento 1 (`mesaDoLobby.ts`). Lida uma vez: voltar ao lobby remonta a tela
  // e lê de novo. Usa o `decksEditor` deste mesmo render, para a abertura não
  // validar os baralhos duas vezes.
  const [abertura] = useState(() => {
    const contexto: ContextoDaMesa = {
      configuracoes: { motor: motorPadrao, velocidade: velocidadePadrao },
      decks: decksDoLobby(FALLBACK_DECKS, decksEditor, mostrarExemplos),
      formatos: FALLBACK_FORMATS,
      pedido,
    }
    const bruto = lerTextoDaMesa(armazenamentoDoNavegador())
    return { bruto, contexto, decksEditor, mostrarExemplos, mesa: restaurarMesa(bruto, contexto) }
  })
  const [formatSlug, setFormatSlug] = useState(abertura.mesa.formato)
  const [seatCount, setSeatCount] = useState(abertura.mesa.jogadores)
  const [seats, setSeats] = useState<readonly SeatChoice[]>(abertura.mesa.assentos)
  const [seedText, setSeedText] = useState(() => String(randomSeed()))
  // Velocidade e motor abrem como na última mesa; as Configurações só mandam
  // quando foram trocadas depois dela (`restaurarMesa`). A barra de reprodução
  // segue mandando na velocidade depois que a partida começa, e o motor ainda
  // cai no MTGPRO sem apagar a escolha quando o Forge não responde
  // (`decidirMotor`).
  const [speed, setSpeed] = useState(abertura.mesa.velocidade)
  const [motorEscolhido, setMotorEscolhido] = useState<Engine>(abertura.mesa.motor)
  const [forge, setForge] = useState<SituacaoDoForge>({ tipo: 'consultando' })
  // Navegacao do catalogo amplo (~32 mil cartas do Scryfall). Sobrepoe a tela
  // de abertura em vez de substitui-la: a escolha de baralho continua intacta
  // atras dela quando o usuario volta.
  const [browsing, setBrowsing] = useState(false)
  // Qual assento a grade de baralhos edita agora. So apresentacao — o estado
  // de cada assento (deck/bot/human/commander) continua vivo em `seats` mesmo
  // fora de foco, e todos os cartoes de assento ficam a vista ao mesmo tempo.
  const [activeSeat, setActiveSeat] = useState(0)
  // A ultima escolha veio do teclado? Acao de teclado nao anima (o selo
  // "escolhido" e a troca no cartao do assento aparecem na hora).
  const [viaTeclado, setViaTeclado] = useState(false)
  // "Trocar" no cartao do assento leva o foco ate a grade; o contador faz o
  // efeito rodar de novo mesmo quando o assento ja era o ativo.
  const [pedidoDeFoco, setPedidoDeFoco] = useState(0)
  // A tela acabou de abrir? Só o que monta nesta janela entra em cascata; o
  // que aparece depois por ação do jogador (3º e 4º assento, por exemplo)
  // entra na hora — atraso de cascata numa resposta a clique é lentidão.
  const [abrindo, setAbrindo] = useState(true)

  const formRef = useRef<HTMLFormElement | null>(null)
  const gradeRef = useRef<HTMLDivElement | null>(null)
  // Lido pelo efeito de foco sem ser dependência dele: mudar a preferência de
  // movimento não é pedido de foco.
  const reduzidoRef = useRef(reduzido)
  useEffect(() => {
    reduzidoRef.current = reduzido
  }, [reduzido])
  const rotuloFormatoId = useId()

  useEffect(() => {
    const controller = new AbortController()
    let cancelled = false

    const load = async (): Promise<void> => {
      try {
        const list = await fetchDecks(controller.signal)
        if (cancelled || list.length === 0) return
        setDecks(list)
        setLive(true)
        // Com os de exemplo ocultos, a lista do servidor não muda o que a
        // grade oferece. À mostra, ela troca os embutidos (que não trazem
        // legalidade) e pode ter o baralho guardado que só o servidor conhece:
        // os assentos que o jogador ainda não mexeu são restaurados de novo
        // contra ela. Os que ele já trocou ficam — a lista chegando atrasada
        // não desfaz escolha.
        if (!abertura.mostrarExemplos) return
        const refeita = restaurarMesa(abertura.bruto, {
          ...abertura.contexto,
          decks: decksDoLobby(list, abertura.decksEditor, true),
        })
        setSeats((current) =>
          current.map((seat, index) => {
            const aberto = abertura.mesa.assentos[index]
            const novo = refeita.assentos[index]
            if (aberto === undefined || novo === undefined) return seat
            const intocado = seat.deck === aberto.deck && seat.commander === aberto.commander
            return intocado ? { ...seat, deck: novo.deck, commander: novo.commander } : seat
          }),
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

    const loadEngines = async (): Promise<void> => {
      try {
        const motores = await fetchEngines(controller.signal)
        if (cancelled) return
        setForge(situacaoDoForge(motores.forge))
      } catch {
        // Sem resposta, o Forge não é oferecido: o servidor recusaria a mesa,
        // ou nem está no ar e a partida cairia no replay de demonstração.
        if (cancelled) return
        setForge(situacaoDoForge(null))
      }
    }

    void load()
    void loadFormats()
    void loadEngines()
    return () => {
      cancelled = true
      controller.abort()
    }
    // `abertura` é estado sem setter: fixo desde a montagem, roda uma vez só.
  }, [abertura])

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
   * A lista que a mesa inteira enxerga: os de exemplo primeiro (só com a
   * preferência ligada), os do Editor depois. É ESTA lista, não `decks`, que
   * decide o que aparece na tela, o que pode ser escolhido e a contagem por
   * formato — `decks` continua existindo separado só porque é o que o efeito
   * de carga (`fetchDecks`) preenche.
   */
  const todosDecks = useMemo(
    () => decksDoLobby(decks, decksEditor, mostrarExemplos),
    [decks, decksEditor, mostrarExemplos],
  )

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

  // O assento em foco nunca pode apontar para fora da mesa atual — trocar de
  // formato pode reduzir `seatCount` (Duelo tem so 2), e sem isto a grade
  // ficaria editando um assento que a mesa nao tem mais.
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

  // Cada mudança na mesa fica guardada para a próxima abertura. Grava só
  // quando o texto muda: abrir a tela com a mesa intacta não reescreve nada.
  const textoDaMesaAtual = useMemo(
    () =>
      textoDaMesa(
        { formato: formatSlug, jogadores: seatCount, motor: motorEscolhido, velocidade: speed, assentos: seats },
        { motor: motorPadrao, velocidade: velocidadePadrao },
      ),
    [formatSlug, seatCount, motorEscolhido, speed, seats, motorPadrao, velocidadePadrao],
  )
  const ultimaGravada = useRef(abertura.bruto)
  useEffect(() => {
    if (textoDaMesaAtual === ultimaGravada.current) return
    ultimaGravada.current = textoDaMesaAtual
    gravarTextoDaMesa(armazenamentoDoNavegador(), textoDaMesaAtual)
  }, [textoDaMesaAtual])

  /** O motor que vai no `start`, se a legalidade trava e a nota sob o seletor. */
  const decisao = useMemo(() => decidirMotor({ escolhido: motorEscolhido, forge }), [motorEscolhido, forge])

  const problems = useMemo<readonly SeatProblem[]>(() => {
    const out: SeatProblem[] = []
    activeSeats.forEach((seat, index) => {
      const deck = todosDecks.find((entry) => entry.id === seat.deck)
      if (deck === undefined) {
        out.push({
          seat: index,
          deckName: nomeDoBaralhoDoAssento(undefined, seat.deck),
          messages: [seat.deck === '' ? 'escolha um baralho' : 'deck desconhecido'],
          semBaralho: true,
        })
        return
      }
      const messages = deckViolations(deck, formatSlug)
      // Carta sem regras não é ilegalidade, mas o motor MTGPRO recusa a mesa
      // por ela: melhor dizer quais antes do clique. Com o Forge não há aviso,
      // porque ele joga essas cartas.
      const editor = baralhosEditorPorId.get(seat.deck)
      const foraDoMotor = editor === undefined ? null : avisoForaDoMotor(editor, decisao.motor)
      const todas = foraDoMotor === null ? messages : [...messages, foraDoMotor]
      if (todas.length > 0) out.push({ seat: index, deckName: deck.name, messages: todas, semBaralho: false })
    })
    return out
  }, [activeSeats, todosDecks, formatSlug, baralhosEditorPorId, decisao.motor])

  /** Onde você senta, ou -1 com a mesa só de bots. */
  const assentoHumano = activeSeats.findIndex((entry) => entry.human)
  const algumHumano = assentoHumano >= 0

  // Legalidade só reprova quando o motor usa os baralhos escolhidos; assento
  // sem baralho reprova nos dois — com os de exemplo ocultos, é o que sobra
  // num formato em que nenhum baralho seu serve.
  const problemasQueTravam = decisao.legalidadeTrava ? problems : problems.filter((problem) => problem.semBaralho)
  const blocked = !podeIniciar(decisao, problems.length) || problemasQueTravam.length > 0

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

          // Cartas, NOME do baralho e comandante (ver `assentoDoEditor`): com
          // `deckList` não há lista prévia para declarar comandante — a
          // escolha do assento vence, e na ausência dela é o do próprio baralho.
          return assentoDoEditor(baralho, seat.bot, seat.human, seat.commander)
        }

        const frame: SeatFrame = { deck: seat.deck, bot: seat.bot, ...human }
        if (seat.commander.length > 0) frame.commander = seat.commander
        return frame
      })
      // No Forge os baralhos vão no fio do mesmo jeito: desde a Fase 2 da
      // ponte (merge 75ff2bc) o servidor joga com eles.
      start({ format: formatSlug, seats: frames, seed, speed, engine: decisao.motor })
    },
    [activeSeats, baralhosEditorPorId, blocked, decisao.motor, formatSlug, seedText, speed, start],
  )


  // `Enter` com o foco fora de qualquer controle, ou na opção já escolhida de
  // um grupo, inicia — o atalho que a dica embaixo do botão promete. Some com
  // o catálogo aberto (o `Enter` é dele) e com a mesa já em andamento.
  useEffect(() => {
    if (connection !== 'idle' || browsing) return
    function aoTeclar(evento: KeyboardEvent): void {
      const alvo = evento.target
      const elemento = alvo instanceof Element ? alvo : null
      const iniciar = deveIniciarComEnter({
        tecla: evento.key,
        repetida: evento.repeat,
        compondo: evento.isComposing,
        modificador: evento.ctrlKey || evento.altKey || evento.metaKey || evento.shiftKey,
        tratado: evento.defaultPrevented,
        alvoInterativo: elemento !== null && elemento.closest(SELETOR_INTERATIVO) !== null,
        alvoEscolhaMarcada: elemento !== null && elemento.closest(SELETOR_ESCOLHA_MARCADA) !== null,
      })
      if (!iniciar) return
      const form = formRef.current
      if (form === null) return
      evento.preventDefault()
      form.requestSubmit()
    }
    window.addEventListener('keydown', aoTeclar)
    return () => window.removeEventListener('keydown', aoTeclar)
  }, [connection, browsing])

  // A janela da cascata reabre a cada volta ao lobby (a tela remonta inteira
  // quando a conexão volta a `idle`).
  useEffect(() => {
    if (connection !== 'idle') {
      setAbrindo(true)
      return
    }
    const id = window.setTimeout(() => setAbrindo(false), JANELA_DA_CASCATA_MS)
    return () => window.clearTimeout(id)
  }, [connection])

  // "Trocar" leva o foco ao baralho escolhido na grade, rolando só o
  // necessário para ele aparecer.
  useEffect(() => {
    if (pedidoDeFoco === 0) return
    const grade = gradeRef.current
    if (grade === null) return
    const alvo =
      grade.querySelector<HTMLElement>('[aria-checked="true"]') ??
      grade.querySelector<HTMLElement>('[role="radio"]')
    if (alvo === null) return
    alvo.focus({ preventScroll: true })
    alvo.scrollIntoView({ block: 'nearest', behavior: reduzidoRef.current ? 'auto' : 'smooth' })
  }, [pedidoDeFoco])

  const trocarBaralho = useCallback((index: number) => {
    setActiveSeat(index)
    setPedidoDeFoco((n) => n + 1)
  }, [])

  // O assento que a grade edita, já preso à mesa atual: entre diminuir o número
  // de jogadores e o efeito acima corrigir `activeSeat`, existe um render em
  // que ele aponta para fora — e a grade mostra (e escreve em) o assento 1.
  const indiceDoSeat = activeSeats[activeSeat] !== undefined ? activeSeat : 0

  const escolherBaralho = useCallback(
    (deckId: string, evento: MouseEvent<HTMLButtonElement>) => {
      // `detail === 0`: clique sintetizado por Enter/Espaço, não pelo ponteiro.
      setViaTeclado(evento.detail === 0)
      patchSeat(indiceDoSeat, { deck: deckId, commander: '' })
    },
    [indiceDoSeat, patchSeat],
  )

  const commanderNames = useMemo(
    () =>
      todosDecks
        .map((deck) => deck.commander)
        .filter((name): name is string => typeof name === 'string' && name.length > 0),
    [todosDecks],
  )

  const opcoesJogadores = useMemo<readonly OpcaoSeletor<number>[]>(
    () =>
      CONTAGENS_DE_JOGADORES.map((count) => {
        // Só o formato limita: desde a Fase 4 o Forge joga as mesmas mesas do MTGPRO.
        const allowed = count >= format.minPlayers && count <= format.maxPlayers
        return {
          valor: count,
          rotulo: String(count),
          desabilitada: !allowed,
          dica: allowed ? undefined : 'O formato escolhido é de duelo',
        }
      }),
    [format.minPlayers, format.maxPlayers],
  )

  const opcoesMotor = useMemo<readonly OpcaoSeletor<Engine>[]>(
    () =>
      ENGINES.map((valor) => {
        const dica = valor === 'forge' ? decisao.forgeDesabilitado : null
        return { valor, rotulo: rotuloDoMotor(valor), desabilitada: dica !== null, dica: dica ?? undefined }
      }),
    [decisao.forgeDesabilitado],
  )

  /**
   * O assento que a grade edita (`indiceDoSeat` já cobre `activeSeat` fora de
   * faixa depois de diminuir o número de jogadores). `undefined` só com mesa
   * sem assento nenhum.
   *
   * NÃO entra na condição de visibilidade da tela, e isso é deliberado. Ele
   * entrava, e o efeito era que uma lista de assentos vazia — `/api/formats`
   * devolvendo `maxPlayers <= 0` para algum formato, dado que o cliente não
   * valida — apagava a tela INTEIRA, junto com o "Voltar ao menu". O usuário
   * ficaria preso numa tela preta sem saída, que é o modo de falha exato que
   * `MatchBooting` foi escrito para acabar. Visibilidade é do estado da
   * conexão; assento ausente é problema do miolo, e o miolo resolve abaixo.
   */
  const seat: SeatChoice | undefined = activeSeats[indiceDoSeat]
  // O Forge passou a aceitar 3-4 assentos (Fase 4), então a nota de jogadores
  // não depende mais do motor; `nenhumLegal` mora na grade (GradeDeBaralhos).
  const motivoJogadores = motivoDosJogadores(format, CONTAGENS_DE_JOGADORES)

  // Movimento reduzido: fade curto, sem o leve crescimento na saída.
  const transicaoTela = { duration: reduzido ? 0.16 : 0.26, ease: [0.23, 1, 0.32, 1] as const }

  return (
    <>
      <AnimatePresence>
        {connection === 'idle' ? (
          <motion.div
            key="match-setup"
            className="mod-tela matchSetup"
            initial={{ opacity: 0 }}
            animate={{ opacity: 1 }}
            exit={reduzido ? { opacity: 0 } : { opacity: 0, transform: 'scale(1.015)' }}
            transition={transicaoTela}
          >
            <FundoAurora intensidade={0.7} parallax />
            <Brasas quantidade={16} semente={41} />

            <form
              ref={formRef}
              onSubmit={handleSubmit}
              aria-label="Configuração da partida"
              className="matchSetup__casca"
              data-teclado={viaTeclado ? '' : undefined}
            >
              <div className="matchSetup__topo mod-entrada" style={estiloCascata(0)}>
                {/* Com o catálogo aberto, `Escape` é dele: fecha a sobreposição
                    em vez de largar a configuração inteira. */}
                <TopoDeTela
                  titulo="Duelo"
                  subtitulo="Escolha o formato, quem senta em cada lugar e os baralhos."
                  onVoltar={onVoltarAoMenu}
                  atalhoEsc={!browsing}
                  direita={
                    <Pilula tom={live ? 'sucesso' : 'neutro'} ponto>
                      {seloDoLobby(live, mostrarExemplos)}
                    </Pilula>
                  }
                />
              </div>

              <div className="matchSetup__corpo matchSetup__rolagem">
                <FormatRail
                  formats={formatosComContagem}
                  selected={formatSlug}
                  onSelect={(entry, teclado) => {
                    // A troca de formato pode trocar o baralho dos assentos;
                    // vinda do teclado, essa troca também não anima.
                    setViaTeclado(teclado)
                    chooseFormat(entry)
                  }}
                  labelId={rotuloFormatoId}
                />

                <div className="matchSetup__centro matchSetup__rolagem">
                  {serverError !== null ? <ServerRejection message={serverError} /> : null}

                  {seat === undefined ? (
                    /* Só acontece se o formato vier do servidor sem assento
                       nenhum. O miolo some, o resto da tela fica — inclusive a
                       pílula "Menu" do topo. */
                    <p className="matchSetup__vazio">
                      Este formato não declarou nenhum assento. Escolha outro formato à
                      esquerda, ou volte ao menu.
                    </p>
                  ) : (
                    <>
                      <div className="matchSetup__assentos">
                        {activeSeats.map((entry, index) => (
                          <SeatCard
                            key={index}
                            index={index}
                            seat={entry}
                            active={index === indiceDoSeat}
                            deck={todosDecks.find((deck) => deck.id === entry.deck)}
                            editorDeck={baralhosEditorPorId.get(entry.deck)}
                            motor={decisao.motor}
                            format={format}
                            commanderNames={commanderNames}
                            onPatch={patchSeat}
                            onActivate={setActiveSeat}
                            onSwap={trocarBaralho}
                            abrindo={abrindo}
                          />
                        ))}
                      </div>

                      <GradeDeBaralhos
                        decks={todosDecks}
                        baralhosDoEditor={baralhosEditorPorId}
                        format={format}
                        assento={indiceDoSeat}
                        escolhido={seat.deck}
                        onEscolher={escolherBaralho}
                        abrindo={abrindo}
                        onAbrirEditor={onAbrirEditor}
                        onBaralhosImportados={relerBaralhosEditor}
                        exemplosOcultos={!mostrarExemplos}
                        gradeRef={gradeRef}
                      />
                    </>
                  )}
                </div>

                <aside className="matchSetup__lateral" aria-label="Ajustes e início">
                  <SettingsPanel
                    motor={decisao.motor}
                    motorOptions={opcoesMotor}
                    motorNote={decisao.nota}
                    onMotor={setMotorEscolhido}
                    seatCount={seatCount}
                    playerOptions={opcoesJogadores}
                    playerNote={motivoJogadores}
                    onSeatCount={setSeatCount}
                    seed={seedText}
                    onSeed={setSeedText}
                    onRollSeed={() => setSeedText(String(randomSeed()))}
                    speed={speed}
                    onSpeed={setSpeed}
                    onExplore={() => setBrowsing(true)}
                  />

                  <div className="matchSetup__iniciar mod-entrada" style={estiloCascata(4)}>
                    {/* O porquê do botão apagado mora colado nele. No alto do
                        miolo, o painel empurrava a grade para baixo do ponteiro
                        no instante do clique num baralho ilegal. */}
                    {problemasQueTravam.length > 0 ? (
                      <ViolationPanel problems={problemasQueTravam} format={format} onJump={setActiveSeat} />
                    ) : null}
                    <Botao
                      type="submit"
                      variante="primario"
                      tamanho="grande"
                      disabled={blocked}
                      title={blocked ? 'Corrija as violações de legalidade para iniciar' : undefined}
                      className="matchSetup__iniciarBotao"
                    >
                      {seatCount === 2 ? 'Iniciar duelo' : `Iniciar mesa de ${seatCount}`}
                    </Botao>
                    {blocked ? null : (
                      <p className="matchSetup__dica">
                        Enter inicia · {resumoDaMesa(seatCount, algumHumano)}
                        {decisao.motor === 'forge' ? ' · motor do Forge' : null}
                      </p>
                    )}
                  </div>
                </aside>
              </div>
            </form>
          </motion.div>
        ) : null}
      </AnimatePresence>
      <CardBrowser open={browsing} onClose={() => setBrowsing(false)} />
    </>
  )
}

/** O que o servidor respondeu ao recusar o último `start`. */
function ServerRejection({ message }: { message: string }) {
  return (
    <div role="alert" className="matchSetup__alerta mod-entrada">
      <p className="matchSetup__alertaTitulo">O motor recusou a mesa</p>
      <ul className="matchSetup__alertaLista">
        {message.split('\n').map((line, index) => (
          <li key={index}>{line}</li>
        ))}
      </ul>
    </div>
  )
}

/**
 * A coluna dos formatos. O formato decide a mesa inteira (jogadores possíveis,
 * legalidade de cada deck), então é a primeira coisa que o olho lê.
 *
 * O realce de vidro atrás do escolhido DESLIZA até o novo quando a troca vem
 * do ponteiro (220 ms, ease-in-out: é movimento na tela) e salta na hora
 * quando vem do teclado — ação de teclado não anima.
 */
function FormatRail({
  formats,
  selected,
  onSelect,
  labelId,
}: {
  formats: readonly FormatInfo[]
  selected: string
  /** `teclado`: a escolha veio de Enter/Espaço, não do ponteiro. */
  onSelect: (format: FormatInfo, teclado: boolean) => void
  labelId: string
}) {
  const [animar, setAnimar] = useState(false)
  const indice = formats.findIndex((entry) => entry.slug === selected)
  const realce: CSSProperties = {
    transform: `translate3d(0, ${deslocamentoDoRealce(indice)}px, 0)`,
  }

  return (
    <div className="matchSetup__formatos mod-entrada" style={estiloCascata(1)}>
      <p id={labelId} className="mod-rotulo matchSetup__formatosRotulo">
        Formato
      </p>
      <div className="matchSetup__formatoLista" role="radiogroup" aria-labelledby={labelId}>
        {indice >= 0 ? (
          <span
            className="matchSetup__formatoRealce"
            style={realce}
            data-animar={animar ? '' : undefined}
            aria-hidden="true"
          />
        ) : null}
        {formats.map((entry) => {
          const escolhido = entry.slug === selected
          return (
            <button
              key={entry.slug}
              type="button"
              role="radio"
              aria-checked={escolhido}
              title={`${entry.deckCount} baralho(s) legal(is) neste formato`}
              className={clsx(
                'matchSetup__formato mod-pressionavel',
                escolhido && 'matchSetup__formato--escolhido',
                entry.deckCount === 0 && 'matchSetup__formato--vazio',
              )}
              onClick={(evento) => {
                // `detail === 0`: clique sintetizado por Enter/Espaço.
                const teclado = evento.detail === 0
                setAnimar(!teclado)
                onSelect(entry, teclado)
              }}
            >
              <span className="matchSetup__formatoNome">{formatLabel(entry)}</span>
              <Pilula tom={escolhido ? 'ciano' : 'neutro'} className="matchSetup__contagem mod-numero">
                {entry.deckCount}
              </Pilula>
            </button>
          )
        })}
      </div>
    </div>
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
    <div role="alert" className="matchSetup__alerta mod-entrada">
      <p className="matchSetup__alertaTitulo">
        Legalidade em {formatLabel(format)} — corrija para iniciar
      </p>
      <div className="matchSetup__alertaGrupos">
        {problems.map((problem) => (
          <div key={problem.seat}>
            <button
              type="button"
              className="matchSetup__alertaAssento"
              onClick={() => onJump(problem.seat)}
            >
              Jogador {problem.seat + 1} — {problem.deckName}
            </button>
            <ul className="matchSetup__alertaLista">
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

interface SeatCardProps {
  index: number
  seat: SeatChoice
  active: boolean
  deck: DeckInfo | undefined
  editorDeck: Baralho | undefined
  /** O motor da mesa: com o Forge, carta sem regras no MTGPRO não é aviso. */
  motor: Engine
  format: FormatInfo
  commanderNames: readonly string[]
  onPatch: (index: number, patch: Partial<SeatChoice>) => void
  onActivate: (index: number) => void
  onSwap: (index: number) => void
  /** A tela acabou de abrir: este cartão entra na cascata. */
  abrindo: boolean
}

/**
 * Um assento: quem senta, o baralho escolhido (com a carta que o representa),
 * o comandante quando o formato pede e, no MTGPRO, o nível do bot. Os três
 * níveis são bots do motor próprio; a IA do Forge tem um perfil só, então com
 * ele o seletor some e o assento diz só "Bot do Forge".
 *
 * Qualquer interação dentro do cartão — foco por teclado ou toque do ponteiro —
 * faz dele o assento que a grade de baralhos edita. O caminho explícito é o
 * "Trocar", que também leva o foco até a grade.
 *
 * Sem `fieldset` de propósito: o UA stylesheet dá a todo `fieldset` um
 * `min-inline-size: min-content`, e uma violação longa já esticou a coluna da
 * tela antiga a ~2200 px dentro de 730 px. Um `article` com `min-width: 0` não
 * tem essa armadilha.
 */
function SeatCard({
  index,
  seat,
  active,
  deck,
  editorDeck,
  motor,
  format,
  commanderNames,
  onPatch,
  onActivate,
  onSwap,
  abrindo,
}: SeatCardProps) {
  // Lido só na montagem: o 3º assento que aparece por clique entra sem atraso.
  const [passoDaCascata] = useState(() => (abrindo ? 2 + index : 0))
  const nomeId = useId()
  const nivelId = useId()
  const descricaoNivelId = useId()
  const nivel = BOTS.find((bot) => bot.kind === seat.bot)
  const comNivel = motor === 'mtgpro'
  const resumo =
    deck === undefined && seat.deck === '' ? { texto: 'escolha um baralho', legal: false } : resumoDoAssento(deck, format)
  const destaque = deck === undefined ? null : destaqueDoBaralho(deck, editorDeck)
  const nomeDoBaralho = nomeDoBaralhoDoAssento(deck, seat.deck)
  const declared = deck?.commander ?? null
  const foraDoMotor = editorDeck === undefined ? null : avisoForaDoMotor(editorDeck, motor)

  return (
    <PainelVidro
      elemento="article"
      realce={active}
      aria-labelledby={nomeId}
      className="matchSetup__assento mod-entrada"
      style={estiloCascata(passoDaCascata)}
      onFocus={() => onActivate(index)}
      onPointerDown={() => onActivate(index)}
    >
      <div className="matchSetup__assentoTopo">
        {/* O retrato da cadeira (ou o seu, quando você senta aqui) e o botão
            de trocá-lo. Sem retrato, a arte do comandante no Commander, e o
            número do assento de sempre nos outros formatos. */}
        <BotaoDeRetrato
          chave={chaveDoAssento(index, seat.human)}
          rotulo={seat.human ? 'Trocar o seu retrato' : `Trocar o retrato do Jogador ${index + 1}`}
          tamanho={40}
          vazio={index + 1}
          classeDoDisco={`matchSetup__avatar matchSetup__avatar--${index}`}
          comandante={format.requiresCommander ? nomeDoComandante(seat.commander, declared) : null}
        />
        <div className="matchSetup__assentoQuem">
          <h3 id={nomeId} className="matchSetup__assentoNome">
            Jogador {index + 1}
          </h3>
          <p className="matchSetup__assentoSub">
            {quemSenta(seat.human, comNivel ? rotuloDoBot(seat.bot) : 'do Forge')}
          </p>
        </div>

        {/* Quem senta. Marcado, o bot deixa de ser o adversario e vira a sua
            reserva — o rótulo do nível logo abaixo muda junto. */}
        <button
          type="button"
          aria-pressed={seat.human}
          className={clsx('mod-pilula mod-pressionavel matchSetup__humano', seat.human && 'mod-pilula--ciano')}
          onClick={() => onPatch(index, { human: !seat.human })}
        >
          <span className="mod-pilula__ponto" aria-hidden="true" />
          {seat.human ? 'Você joga aqui' : 'Eu jogo aqui'}
        </button>
      </div>

      <button
        type="button"
        className="mod-vidro mod-vidro--item mod-vidro--interativo matchSetup__escolhido"
        aria-label={`Trocar o baralho do Jogador ${index + 1} (${nomeDoBaralho})`}
        onClick={() => onSwap(index)}
      >
        {/* A chave reinicia a entrada curta quando o baralho muda. */}
        <span key={seat.deck} className="matchSetup__escolhidoMiolo">
          <MiniaturaDoBaralho destaque={destaque} inicial={nomeDoBaralho.charAt(0)} />
          <span className="matchSetup__escolhidoTextos">
            <span className="matchSetup__escolhidoNome">{nomeDoBaralho}</span>
            <span className="matchSetup__escolhidoLinha">
              {deck?.colorIdentity !== undefined ? (
                <PontosDeMana cores={deck.colorIdentity} tamanho={8} />
              ) : null}
              <span
                className={clsx(
                  'matchSetup__escolhidoResumo',
                  !resumo.legal && 'matchSetup__escolhidoResumo--ilegal',
                )}
                title={resumo.texto}
              >
                {resumo.texto}
              </span>
            </span>
          </span>
        </span>
        <span className="matchSetup__trocar" aria-hidden="true">
          Trocar
        </span>
      </button>

      {foraDoMotor !== null ? <p className="matchSetup__foraDoMotor">{foraDoMotor}</p> : null}

      {format.requiresCommander ? (
        <CommanderField
          seat={index}
          value={seat.commander}
          declared={declared}
          options={commanderNames}
          onChange={(next) => onPatch(index, { commander: next })}
        />
      ) : null}

      {comNivel ? (
        <div className="matchSetup__campo">
          <span id={nivelId} className="matchSetup__rotuloCampo">
            {seat.human ? 'Se você sair do lugar, o bot assume' : 'Nível do bot'}
          </span>
          {/* Nome = "Jogador N" + o rótulo visível: o rótulo sozinho não diz de
              qual assento é o seletor. */}
          <Seletor
            rotulo={seat.human ? `Reserva do jogador ${index + 1}` : `Bot do jogador ${index + 1}`}
            aria-labelledby={`${nomeId} ${nivelId}`}
            aria-describedby={nivel === undefined ? undefined : descricaoNivelId}
            opcoes={OPCOES_BOT}
            valor={seat.bot}
            onEscolher={(bot) => onPatch(index, { bot })}
            compacto
            className="matchSetup__nivel"
          />
          {nivel !== undefined ? (
            <p id={descricaoNivelId} className="matchSetup__nota">
              {nivel.blurb}
            </p>
          ) : null}
        </div>
      ) : null}
    </PainelVidro>
  )
}

/**
 * A carta que representa o baralho, em miniatura. Imagem do Editor quando ele
 * guardou uma; senão o nome vira URL pelo mesmo lote da mesa
 * (`card/artLookup.ts`). Enquanto não chega — ou se não houver carta, ou se a
 * imagem falhar — fica a inicial do baralho num quadro de vidro do mesmo
 * tamanho, e a arte entra por cima com um fade.
 */
function MiniaturaDoBaralho({ destaque, inicial }: { destaque: Destaque | null; inicial: string }) {
  const direta = destaque?.url ?? null
  const porNome = useCardImageUrl({
    artKey: direta === null && destaque !== null ? destaque.nome : null,
    name: null,
  })
  const src = direta ?? porNome
  const [resultado, setResultado] = useState<{ src: string; ok: boolean } | null>(null)
  const carregada = resultado !== null && resultado.src === src && resultado.ok
  const falhou = resultado !== null && resultado.src === src && !resultado.ok

  return (
    <span
      className="matchSetup__mini"
      style={{ width: LARGURA_MINIATURA, height: ALTURA_MINIATURA }}
      aria-hidden="true"
    >
      <span className="matchSetup__miniInicial">{inicial}</span>
      {src !== null && !falhou ? (
        <img
          className="matchSetup__miniImg"
          src={src}
          alt=""
          width={LARGURA_MINIATURA}
          height={ALTURA_MINIATURA}
          loading="lazy"
          decoding="async"
          draggable={false}
          data-carregada={carregada ? '' : undefined}
          onLoad={() => setResultado({ src, ok: true })}
          onError={() => setResultado({ src, ok: false })}
        />
      ) : null}
    </span>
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
    <div className="matchSetup__campo">
      <label htmlFor={id} className="matchSetup__rotuloCampo">
        Comandante
      </label>
      <select
        id={id}
        value={value}
        onChange={(event) => onChange(event.target.value)}
        className="mod-campo matchSetup__select"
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


/**
 * A coluna direita: ajustes que não decidem os baralhos, só como a mesa roda.
 * O motor abre a coluna porque restringe o resto dela (jogadores, quem senta).
 */
function SettingsPanel({
  motor,
  motorOptions,
  motorNote,
  onMotor,
  seatCount,
  playerOptions,
  playerNote,
  onSeatCount,
  seed,
  onSeed,
  onRollSeed,
  speed,
  onSpeed,
  onExplore,
}: {
  motor: Engine
  motorOptions: readonly OpcaoSeletor<Engine>[]
  motorNote: string | null
  onMotor: (next: Engine) => void
  seatCount: number
  playerOptions: readonly OpcaoSeletor<number>[]
  playerNote: string | null
  onSeatCount: (next: number) => void
  seed: string
  onSeed: (next: string) => void
  onRollSeed: () => void
  speed: number
  onSpeed: (next: number) => void
  onExplore: () => void
}) {
  const motorId = useId()
  const motorNotaId = useId()
  const jogadoresId = useId()
  const velocidadeId = useId()
  // Cada sorteio pelo ponteiro gira o dado meia volta. Pelo teclado a semente
  // troca do mesmo jeito, sem o giro.
  const [giros, setGiros] = useState(0)

  return (
    <PainelVidro elemento="section" aria-label="Ajustes da partida" className="matchSetup__ajustes mod-entrada" style={estiloCascata(3)}>
      <div className="matchSetup__campo">
        <span id={motorId} className="matchSetup__rotuloCampo">
          Motor
        </span>
        <Seletor
          rotulo="Motor da partida"
          aria-labelledby={motorId}
          aria-describedby={motorNote !== null ? motorNotaId : undefined}
          opcoes={motorOptions}
          valor={motor}
          onEscolher={onMotor}
          compacto
        />
        {motorNote !== null ? (
          <p id={motorNotaId} className="matchSetup__nota">
            {motorNote}
          </p>
        ) : null}
      </div>

      <div className="matchSetup__campo">
        <span id={jogadoresId} className="matchSetup__rotuloCampo">
          Jogadores
        </span>
        <Seletor
          rotulo="Número de jogadores"
          aria-labelledby={jogadoresId}
          opcoes={playerOptions}
          valor={seatCount}
          onEscolher={onSeatCount}
          compacto
        />
        {playerNote !== null ? <p className="matchSetup__nota">{playerNote}</p> : null}
      </div>

      <div className="matchSetup__campo">
        <label htmlFor="match-seed" className="matchSetup__rotuloCampo">
          Semente
        </label>
        <div className="matchSetup__semente">
          <input
            id="match-seed"
            type="number"
            min={0}
            max={MAX_SEED}
            inputMode="numeric"
            value={seed}
            onChange={(event) => onSeed(event.target.value)}
            className="mod-campo mod-numero matchSetup__sementeCampo"
          />
          <Botao
            aria-label="Sortear semente"
            title="Sortear semente"
            className="matchSetup__dado"
            onClick={(evento) => {
              onRollSeed()
              if (evento.detail !== 0) setGiros((n) => n + 1)
            }}
          >
            <DiceIcon giros={giros} />
          </Botao>
        </div>
      </div>

      <div className="matchSetup__campo">
        <span id={velocidadeId} className="matchSetup__rotuloCampo">
          Velocidade
        </span>
        <Seletor
          rotulo="Velocidade inicial"
          aria-labelledby={velocidadeId}
          opcoes={OPCOES_VELOCIDADE}
          valor={speed}
          onEscolher={onSpeed}
          compacto
        />
      </div>

      <Botao onClick={onExplore} className="matchSetup__explorar">
        Explorar cartas
      </Botao>
    </PainelVidro>
  )
}

function DiceIcon({ giros }: { giros: number }): ReactElement {
  return (
    <svg
      viewBox="0 0 24 24"
      fill="none"
      aria-hidden="true"
      className="matchSetup__dadoIcone"
      style={{ transform: `rotate(${giros * 180}deg)` }}
    >
      <rect x="3.5" y="3.5" width="17" height="17" rx="4" stroke="currentColor" strokeWidth="1.6" />
      <circle cx="8.5" cy="8.5" r="1.5" fill="currentColor" />
      <circle cx="15.5" cy="15.5" r="1.5" fill="currentColor" />
      <circle cx="12" cy="12" r="1.5" fill="currentColor" />
    </svg>
  )
}
