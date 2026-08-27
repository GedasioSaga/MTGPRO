import { useLayoutEffect, useMemo, useRef, useState } from 'react'
import type { ReactNode, RefObject } from 'react'
import { clsx } from 'clsx'
import { useReducedMotion } from 'motion/react'
import type { CardView, Color, GameView, ObjectId, PlayerId, PlayerView } from '../../types/protocol'
import { colorsOf, defenderObject, defenderPlayer } from '../../types/protocol'
import { Card } from '../card/Card'
import { CARD_SIZES } from '../card/cardVisuals'
import { ArenaFrame } from './ArenaFrame'
import { CommanderDamage } from './CommanderDamage'
import { CommandZonePile } from './CommandZonePile'
import { COLORLESS_INK, DECK_INK } from './deckInk'
import { ExilePile } from './ExilePile'
import { GraveyardPile } from './GraveyardPile'
import { ManaPool } from './PlayerBar'
import { PhaseTrack } from './PhaseTrack'
import { StackPanel } from './StackPanel'
import { TargetArrows } from './TargetArrows'
import { buildCombatPlan } from './combatPlan'
import type { CombatPlan } from './combatPlan'
import { cssVars } from './boardVisuals'

/**
 * A mesa de TRÊS e QUATRO jogadores.
 *
 * `BoardLayout` desenha dois tapetes de verdade, com a geometria serigrafada e
 * o pareamento de combate por coluna — e essa geometria é de duelo por
 * construção (dois mats, uma costura entre eles). Em vez de esticá-la para
 * quatro assentos, esta é uma segunda vista, deliberadamente simples: um painel
 * por jogador, em grade, com o que precisa ser LEGÍVEL numa partida
 * multiplayer — vida, contagens de zona, campo de batalha e quem está atacando
 * quem.
 *
 * O acabamento reusa a MATERIALIDADE do tapete de duelo (feltro, grão, debrum
 * costurado — ver `.seat-mat` em `App.css`) sem herdar a geometria dele: não
 * há dois mats com costura no meio, e sim quatro poços de feltro num grid, um
 * por assento. `TargetArrows` também entra aqui — ele já existe para o duelo
 * e só precisava de âncora: `data-player-portrait`/`data-player-id` no
 * cabeçalho do assento, `data-card-id` em cada carta do campo. Sem eles
 * `anchorRect` (ver `TargetArrows.tsx`) já recusa o alvo com segurança — o
 * vetor não aparecia, não aparecia torto.
 */
export function TableLayout({
  view,
  cards,
}: {
  view: GameView
  cards: Record<ObjectId, CardView>
}) {
  const attacks = collectAttacks(view, cards)
  // Mesmo cálculo que o caminho de dois jogadores usa (`BoardLayout.tsx:54`).
  // `incoming`/`doomed` são por-carta e não dependem de quantos jogadores estão
  // na mesa — só `defender`/`breachDamage` colapsam para um jogador só, e por
  // isso este arquivo continua lendo quem-ataca-quem de `collectAttacks`
  // (abaixo), que já resolve um defensor por ataque.
  const plan = useMemo(() => buildCombatPlan(cards), [cards])

  return (
    // `pt-12` reserva a faixa do `VoltarAoMenu`, que MatchScreen.tsx:106 monta
    // como `fixed top-3 left-3 z-[90]` e portanto flutua sobre o que vier no
    // topo. Medido: o botão ocupa y 28…46; sem esta folga o prompt caía
    // exatamente em cima dele. Folga VERTICAL de propósito — a largura do
    // botão muda quando ele arma a confirmação, então reservar espaço
    // horizontal quebraria de novo.
    <div className="flex h-full w-full flex-col gap-3 p-4 pt-12">
      {/* A legenda que o motor escreve de propósito para quem assiste
          (`view.rs:110`): o que está pendente agora, sem precisar decifrar
          pelo estado da mesa. */}
      {view.prompt !== null ? (
        <p className="metal-well caps text-hud rounded-lg px-3 py-1.5 text-ink-muted">
          {view.prompt}
        </p>
      ) : null}

      {/* `commander-table`: âncora da luz de mesa única (App.css) — UMA luz e
          UMA sombra por cima do grid INTEIRO, não um tratamento repetido por
          `.seat-mat`. Ver o comentário grande em App.css para o porquê.

          `ArenaFrame` monta aqui com `variant="felt"` (RODADA 8) — não mais
          `"leather"`, o padrão do duelo. Medido em `r7-cheia.png`
          (`tools/olho/zoom.js` na costura central): o couro escuro do duelo
          (~L4-8%) pintando o `gap` entre os quatro assentos lia como corte
          preto contra a ardosia do feltro (~L20-27%) — a queixa "gutters
          pretos sólidos" que três rodadas de crítico repetiram, mesmo depois
          da rodada 5/6 já terem posto ESTE elemento aqui. `variant="felt"`
          pinta o mesmo tampo com a família de cor da ardosia, e `.seat-mat`
          (App.css) parou de repintar feltro por conta própria — então este é
          o ÚNICO lugar que pinta a superfície de jogo na mesa de Commander:
          um material, uma luz, atravessando os quatro assentos sem
          descontinuidade. `gap-2` (era `gap-3`): o vão lê como costura entre
          tapetes da MESMA mesa, não como painel de UI separado — a mesma
          ordem de grandeza que `--board-gap` já usa na costura do duelo
          (`App.css`). */}
      <div className="commander-table grid min-h-0 flex-1 grid-cols-2 gap-2">
        <ArenaFrame variant="felt" />
        <div className="commander-table__light" aria-hidden="true" />
        <div className="commander-table__shadow" aria-hidden="true" />
        {view.players.map((player, index) => (
          <SeatPanel
            key={player.id}
            player={player}
            active={player.id === view.activePlayer}
            permanents={view.battlefield[player.id] ?? []}
            cards={cards}
            incoming={attacks.filter((attack) => attack.defenderPlayer === player.id)}
            plan={plan}
            graveyardIds={view.graveyards[player.id] ?? []}
            exileIds={view.exiles[player.id] ?? []}
            // `command` é o campo mais novo do GameView. Os vizinhos acima
            // dispensam o `?.` porque o servidor sempre os mandou; este não.
            // Um cliente à frente do servidor lia `undefined[player.id]` e
            // derrubava a MESA INTEIRA — tela em branco, não zona faltando.
            commandIds={view.command?.[player.id] ?? []}
            // O assento de cima da grade abre a pilha para baixo; o de baixo,
            // para cima — mesma regra de `zone-pile__sheet` que o tapete usa,
            // só que aqui a "metade de cima" é a linha 0 do grid de 2 colunas.
            pileSide={index < 2 ? 'top' : 'bottom'}
          />
        ))}
      </div>

      <CombatStrip attacks={attacks} players={view.players} />

      <div className="flex flex-wrap items-center gap-3">
        {/* `flex-1 min-w-0`: sem flex-basis explicito a regua herdava
            `flex-basis: auto`, e o CONTEUDO dela (`.phase-rail__marks`) usa
            `grid-template-columns: minmax(0, 1fr) ...` de proposito, para
            poder encolher abaixo do texto quando o espaco aperta. Sem largura
            do pai para calcular contra, esse `minmax(0, ...)` colapsava para
            0 e a regua inteira virava ~22px — medido: `.phase-rail__marks`
            com `width: 0` e sete marcos ("UNT" "UPK" "DRW" "M1" …) empilhados
            no MESMO x, o borrao que a captura de tela mostrava. `flex-1` fixa
            `flex-basis: 0%`, que da a regua uma largura real para o grid
            resolver ANTES de aplicar o `minmax(0, ...)`. */}
        <PhaseTrack
          className="flex-1 min-w-0"
          turn={view.turn}
          step={view.step}
          activePlayer={view.activePlayer}
          players={view.players}
        />
        <StackPanel stack={view.stack} cards={cards} players={view.players} />
      </div>

      <TargetArrows view={view} plan={plan} />
    </div>
  )
}

/** Um ataque declarado, já resolvido para nomes legíveis. */
interface Attack {
  attacker: CardView
  /** `null` quando o ataque é a um planeswalker ou batalha, não a um jogador. */
  defenderPlayer: number | null
  defenderObject: ObjectId | null
  blockers: readonly CardView[]
}

function collectAttacks(view: GameView, cards: Record<ObjectId, CardView>): Attack[] {
  const out: Attack[] = []
  for (const card of view.cards) {
    if (card.attacking === null) continue
    out.push({
      attacker: card,
      defenderPlayer: defenderPlayer(card.attacking),
      defenderObject: defenderObject(card.attacking),
      blockers: card.blockedBy
        .map((id) => cards[id])
        .filter((blocker): blocker is CardView => blocker !== undefined),
    })
  }
  return out
}

// ---------------------------------------------------------------------------
// Campo de batalha que NUNCA corta carta
// ---------------------------------------------------------------------------
//
// Medido em mesa de 4, turno ~30 (`tools/antes-corte.png`): o assento mais
// cheio chegou a 19 permanentes. Com `overflow-y-auto` e coluna presa em
// 150px, o painel (min-h-0 flex-1, ~campo com 300-330px de altura) só cabia
// 1,5 fileira — a fileira de baixo saía cortada pela metade, e quem assiste
// não rola quatro painéis enquanto os bots jogam a 4x. O painel não pode
// rolar; ele tem que caber.
//
// A correção é a combinação (d) do relatório: agrupar terreno repetido numa
// pilha com contador (função `groupBattlefield`, abaixo) — cinco Mountains
// viram um slot, não cinco — e encolher a carta em função de quantos slots
// sobraram (`fitCardWidth`), com piso de legibilidade em 74px (o mesmo piso
// que já existia no código antigo: abaixo disso a carta vira confete, pior
// que cortada porque finge estar visível). Fileiras por altura variável
// (opção c do relatório) foi descartada: uma vez que (a)+(b) já garantem que
// TUDO cabe, separar terreno/criatura em duas alturas só complicaria o grid
// sem resolver nada que a pilha e o encolhimento não resolvam sozinhos.

/** Mede a caixa de conteúdo real do elemento — não o nominal do CSS. */
function useElementSize<T extends HTMLElement>(): [RefObject<T | null>, { width: number; height: number }] {
  const ref = useRef<T | null>(null)
  const [size, setSize] = useState({ width: 0, height: 0 })

  useLayoutEffect(() => {
    const node = ref.current
    if (node === null) return
    setSize({ width: node.clientWidth, height: node.clientHeight })
    const observer = new ResizeObserver((entries) => {
      for (const entry of entries) {
        setSize({ width: entry.contentRect.width, height: entry.contentRect.height })
      }
    })
    observer.observe(node)
    return () => observer.disconnect()
  }, [])

  return [ref, size]
}

/**
 * Largura de carta que os slots cabem em grade dentro de
 * `containerW`×`containerH` sem transbordar verticalmente — mas NUNCA acima
 * de `nominal`: essa é a largura confortável fixa de design (mesmo
 * `CARD_SIZES.board.width` que `CardSlot` usa), não um teto a perseguir. Com
 * poucos slots a carta fica exatamente em `nominal` (campo vazio deve LER
 * como campo vazio, não como carta gigante boiando em feltro); só quando a
 * grade não fecha em `nominal` é que ela ENCOLHE, até o piso `floor`.
 *
 * Em BANDAS: `bandCounts` é uma contagem por faixa (ex.: `[não-terreno,
 * terreno]`), cada faixa é o próprio grid `auto-fit` empilhado sob a
 * anterior, com `bandGap` entre elas. Bandas vazias (`count === 0`) não
 * entram na conta — sem faixa fantasma cobrando altura por nada.
 *
 * A generalização do algoritmo antigo (uma faixa só) é direta: para um dado
 * número de colunas, cada faixa fecha suas PRÓPRIAS fileiras (`Math.ceil`
 * por faixa, não do total combinado) — duas faixas de 3 numa grade de 4
 * colunas gastam 2 fileiras (1+1), não 1 (`Math.ceil(6/4)`), porque a
 * segunda faixa começa numa fileira nova por definição de banda. É estrito
 * ao lado seguro: nunca subestima a altura necessária, então a garantia de
 * "nunca corta carta" sobrevive à separação em bandas.
 *
 * Busca por força bruta todo número de colunas de 1 ao total de slots — o
 * mesmo raciocínio do algoritmo anterior, e pela mesma razão (`count` nunca
 * passa de umas poucas dezenas, o laço é imperceptível).
 */
function fitCardWidth(
  containerW: number,
  containerH: number,
  bandCounts: readonly number[],
  gap: number,
  bandGap: number,
  floor: number,
  nominal: number,
): number {
  const bands = bandCounts.filter((count) => count > 0)
  const total = bands.reduce((sum, count) => sum + count, 0)
  if (total <= 0 || containerW <= 0 || containerH <= 0) return nominal
  const HEIGHT_OVER_WIDTH = 7 / 5
  const seams = Math.max(0, bands.length - 1) * bandGap
  let best = floor
  for (let cols = 1; cols <= total; cols += 1) {
    const rowsPerBand = bands.map((count) => Math.ceil(count / cols))
    const rows = rowsPerBand.reduce((sum, r) => sum + r, 0)
    // Gaps VERTICAIS internos a cada faixa somam `linhas da faixa - 1`; a
    // costura ENTRE faixas (`seams`) é separada porque só existe uma vez por
    // par de faixas adjacentes, não uma vez por fileira.
    const innerGaps = gap * (rows - rowsPerBand.length)
    const widthByCols = (containerW - gap * (cols - 1)) / cols
    const heightByRows = (containerH - innerGaps - seams) / rows
    const widthByRows = heightByRows / HEIGHT_OVER_WIDTH
    const width = Math.min(widthByCols, widthByRows)
    if (width > best) best = width
  }
  // `- 2`: folga de segurança contra o arredondamento sub-pixel do navegador.
  // `Math.floor` sozinho não basta — o Chromium resolve
  // `repeat(auto-fit, Npx)` com fração própria, e a última carta da fileira
  // absorve a sobra. MEDIDO num teste de estresse no turno 72: Radiant
  // Fountain no assento 2 ultrapassava a caixa do campo em `+1,02px`, cortada
  // pelo `overflow-hidden`. Era invisível a olho nu — o zoom em pixel real
  // mostrava borda, arte e nome inteiros — mas 1px de corte é corte, e dois
  // pixels de folga custam menos que a dúvida.
  return Math.min(nominal, Math.max(floor, Math.floor(best) - 2))
}

/** Um slot do campo: uma carta avulsa, ou uma pilha de terreno repetido. */
interface BoardSlot {
  key: string
  card: CardView
  /** >1 só numa pilha de terreno — o contador que a badge mostra. */
  stackCount: number
}

/** As duas bandas do campo — ver `BoardBands` (o "porquê" de bandar mora lá). */
interface BoardBands {
  /** Criaturas, artefatos, encantamentos, planeswalkers — a banda de cima. */
  nonland: BoardSlot[]
  /** Terreno já compactado em pilha — a banda de baixo. */
  land: BoardSlot[]
}

/**
 * Agrupa terreno IDÊNTICO (mesmo nome) numa pilha só, com contador — cinco
 * Mountains ocupam um slot, não cinco. Terreno básico é o único permanente
 * onde "quantos e de que cor" já É toda a informação que importa (CR 305);
 * ele não tem dano, P/T nem ataque para esconder atrás da pilha.
 *
 * Criatura, artefato e encantamento NUNCA agrupam aqui, de propósito: cada
 * um carrega dano marcado, contadores, estado de ataque/bloqueio e virada
 * PRÓPRIOS — uma pilha escondia exatamente o que decide o jogo.
 *
 * Devolve as duas bandas SEPARADAS (não uma lista achatada): terreno e
 * não-terreno vivem em fileiras próprias — a mesma separação que a barra
 * (MTGO, Arena) sempre faz, e que esconder numa grade única apagava (ver
 * `SeatPanel`, onde as duas bandas empilham com uma costura entre elas).
 */
function groupBattlefield(board: readonly CardView[]): BoardBands {
  const nonland: BoardSlot[] = []
  const landGroups = new Map<string, CardView[]>()
  const landOrder: string[] = []

  for (const card of board) {
    const isLand = (card.typeLine ?? '').toLowerCase().includes('land')
    if (!isLand) {
      nonland.push({ key: `c:${card.id}`, card, stackCount: 1 })
      continue
    }
    const name = card.name ?? `id:${card.id}`
    const group = landGroups.get(name)
    if (group === undefined) {
      landGroups.set(name, [card])
      landOrder.push(name)
    } else {
      group.push(card)
    }
  }

  const land: BoardSlot[] = landOrder.map((name) => {
    const group = landGroups.get(name) as CardView[]
    // A carta destapada representa a pilha: é a que "está disponível", a
    // leitura que mais importa numa pilha de mana.
    const representative = group.find((card) => !card.tapped) ?? group[0]
    return { key: `land:${name}`, card: representative, stackCount: group.length }
  })

  return { nonland, land }
}

// ---------------------------------------------------------------------------
// Identidade do assento: quatro tapetes, não um fotocopiado quatro vezes
// ---------------------------------------------------------------------------
//
// A barra (`docs/bar/spelltable-commander.png`) tem arte PRÓPRIA por
// jogador; aqui os quatro poços de feltro compartilham a MESMA trama
// (`.seat-mat`, App.css) e só se distinguiam por um brilho de canto que
// alternava em duas cores em xadrez (`data-seat={player.id % 2}` abaixo,
// consumido por `[data-seat]` em `design/theme.css`) — 1↔3 e 2↔4 caíam na
// mesma cor, e a mesa lia como uma mesa fotocopiada, não quatro.
//
// A correção NÃO estende `playmatStore` para N assentos: `TableLayout` nunca
// consumiu aquele store (é `Seat = 0 | 1` por construção, ver
// `playmatZones.ts`), e o caminho caro seria dar ao usuário uma escolha de
// arte por assento que a tela de 3-4 jogadores nunca teve. Em vez disso, o
// assento deriva a identidade de algo que o `GameView` JÁ entrega: a cor do
// comandante (CR 903.3, `CardView.isCommander`) aproxima a identidade de cor
// do baralho (CR 903.4) sem precisar do `DeckInfo` que este componente nunca
// recebeu. Comparado com as outras saídas cotadas:
//   - arte do comandante como marca d'água: é a MESMA imagem que já aparece
//     na carta — repetida grande atrás dela compete com o objeto que o olho
//     deve encontrar primeiro, que continua sendo a carta.
//   - geometria/rotação da trama por assento: barato, mas um brilho de canto
//     sem cor já é sutil demais para o olho separar quatro quadrantes — girar
//     a MESMA trama sem cor seria mais sutil ainda.
//   - estender o store para N assentos: monta escolha de UI que o produto
//     não pede aqui e reabre o mesmo raio de mudança que este arquivo evitou
//     desde a rodada anterior.
// Pigmento por cor em `deckInk.ts`, a MESMA paleta que o tapete de duelo usa
// para o chão sem arte — é a mesma pergunta ("que cor é este baralho?") nos
// dois lugares.

/**
 * Cores do(s) comandante(s) do jogador, em ordem WUBRG. Parceiro (CR 716) ou
 * pano de fundo somam as duas máscaras — a identidade do baralho é a UNIÃO,
 * não só a do primeiro comandante achado. `isCommander` já é `true` em
 * qualquer zona (mão, zona de comando, campo, cemitério de um comandante que
 * morreu), então isto continua valendo o jogo inteiro, não só enquanto o
 * comandante está na zona de comando.
 */
function commanderColors(playerId: PlayerId, cards: Record<ObjectId, CardView>): Color[] {
  let mask = 0
  for (const card of Object.values(cards)) {
    if (card.isCommander && card.owner === playerId) mask |= card.colors
  }
  return colorsOf(mask)
}

/**
 * Até DOIS pigmentos por assento — mancha de canto, não tie-dye do tapete
 * inteiro (a diferença de escopo com `Playmat.tsx`'s `groundPaint`, que
 * cobre o chão inteiro porque lá é UM tapete só na tela; aqui são quatro).
 * Baralho de 3+ cores mostra só os dois primeiros em ordem WUBRG: o mesmo
 * piso de legibilidade que `fitCardWidth` já aplica à carta — mais que isso
 * e o canto vira confete antes de virar identidade.
 */
function seatInk(colors: readonly Color[]): { primary: string; secondary: string | null } {
  if (colors.length === 0) return { primary: COLORLESS_INK, secondary: null }
  return { primary: DECK_INK[colors[0]], secondary: colors[1] !== undefined ? DECK_INK[colors[1]] : null }
}

const BOARD_GAP_PX = 6
/** A costura ENTRE a banda de não-terreno e a de terreno — ver `BoardBands`. */
const BOARD_BAND_GAP_PX = 12
/** Mesmo piso que o código anterior já usava (`minmax(74px, …)`). */
const BOARD_CARD_FLOOR_PX = 74
// REGRESSÃO da rodada anterior: subir isto para 210 (de 150) fez a carta
// CRESCER para preencher o vazio — um assento com UM Island virava ~290px de
// altura, mais da metade do quadrante, maior que a própria mão do jogador
// (medido em `docs/shots/r2-mesa.png`, turno 11, assento 1). O raciocínio de
// então ("teto raso deixa campo esparso com cartas minúsculas") tratava o
// teto como alvo a perseguir; o comportamento certo — o dos jogos da bar,
// que já venceram a comparação cega duas vezes — é o OPOSTO: a carta tem um
// tamanho NOMINAL confortável e só ENCOLHE quando o campo enche, nunca
// cresce para comer espaço vazio. Campo vazio deve LER como campo vazio.
//
// O valor volta a ser o mesmo `CARD_SIZES.board.width` do design system
// (`cardVisuals.ts`) que `CardSlot`/`CardBack` já usam como largura nominal
// de carta em mesa — não um número novo, o MESMO nominal em dois lugares.
// `fitCardWidth` continua podendo ENCOLHER abaixo disto até `FLOOR_PX`
// quando o assento lota (20+ permanentes no turno 25, ver `misto5.js` e
// `corte.js`); ele só deixou de ter licença para crescer além disto.
const BOARD_CARD_NOMINAL_PX = CARD_SIZES.board.width

function SeatPanel({
  player,
  active,
  permanents,
  cards,
  incoming,
  plan,
  graveyardIds,
  exileIds,
  commandIds,
  pileSide,
}: {
  player: PlayerView
  active: boolean
  permanents: readonly ObjectId[]
  cards: Record<ObjectId, CardView>
  incoming: readonly Attack[]
  plan: CombatPlan
  graveyardIds: readonly ObjectId[]
  exileIds: readonly ObjectId[]
  commandIds: readonly ObjectId[]
  pileSide: 'top' | 'bottom'
}) {
  const board = permanents
    .map((id) => cards[id])
    .filter((card): card is CardView => card !== undefined)

  // Terreno repetido vira pilha (ver `groupBattlefield` acima); o que sobra
  // decide quantos slots o campo realmente precisa caber — agora em DUAS
  // bandas (não-terreno em cima, terreno embaixo), a separação que a barra
  // sempre faz e que uma grade única escondia.
  const bands = groupBattlefield(board)
  const totalSlots = bands.nonland.length + bands.land.length
  const [fieldRef, fieldSize] = useElementSize<HTMLDivElement>()
  const cardWidth = fitCardWidth(
    fieldSize.width,
    fieldSize.height,
    [bands.nonland.length, bands.land.length],
    BOARD_GAP_PX,
    BOARD_BAND_GAP_PX,
    BOARD_CARD_FLOOR_PX,
    BOARD_CARD_NOMINAL_PX,
  )
  const ink = seatInk(commanderColors(player.id, cards))
  const reduceMotion = useReducedMotion()
  // Mesmo piso que `PlayerLife` usa no tapete de duelo (`PlayerBar.tsx`) —
  // vida crítica pulsa para chamar atenção, sem depender de cor nova.
  const critical = player.life <= 5 && !player.hasLost

  return (
    <section
      // `player.id` CRU, não `% 2`. O xadrez de dois vinha do duelo, onde só
      // existem dois assentos; numa mesa de quatro ele dava a MESMA cor para
      // 1 e 3, e para 2 e 4. `player.id` é o único campo do `GameView` que
      // não pode colidir entre assentos — a cor do comandante pode (os quatro
      // jogando o mesmo baralho é o teste padrão da mesa espelho, e hoje só
      // há dois decks legais em Commander), então ela tinge o FELTRO abaixo
      // e o assento decide o acento.
      data-seat={player.id}
      data-active={active ? '' : undefined}
      className={clsx(
        'seat-mat flex min-h-0 flex-col gap-2 rounded-lg p-3',
        player.hasLost ? 'opacity-45' : '',
      )}
      style={cssVars({
        '--seat-ink': ink.primary,
        // `?? 'transparent'`: baralho monocor não tem segundo brilho. O CSS
        // já cai em `var(--seat-ink-2, transparent)` sozinho se a variável
        // nunca for definida, mas setar explícito aqui deixa o estado "sem
        // segunda cor" no mesmo lugar que o estado "com segunda cor" — um só
        // caminho de dados, não CSS cobrindo o buraco que o JS deixou.
        '--seat-ink-2': ink.secondary ?? 'transparent',
      })}
      aria-label={`Jogador ${player.id + 1}: ${player.name}`}
    >
      {/*
        CABEÇALHO EM DUAS LINHAS, NÃO UMA.
        Linha 1 é IDENTIDADE — quem, se é a vez dele, quanta vida tem: as três
        respostas que a bar (MTGO, Arena) entrega no primeiro olhar, e que a
        versão de uma linha só espremia ao lado de sete outros elementos. A
        vida em particular estava presa em `height:32px`/`font-size:20px` —
        "fonte pequena num canto" era o diagnóstico certo. Ela agora tem a
        linha praticamente só para si.
        Linha 2 é MEDIDOR — mana flutuante, mão/deck/terrenos, dano de
        comandante: informação que importa mas não decide o olhar em dois
        segundos, então desce um andar. Custa uma linha de texto (~22px) do
        painel; a linha de leque completo que o comentário antigo recusava
        (125px) é outra coisa — isto aqui nunca foi essa opção.
      */}
      <header className="flex flex-col gap-1">
        <div className="flex items-center gap-2.5">
          {/* Âncora do dano de arrombamento (`TargetArrows.tsx:161`) — mesmo
              atributo que `Portrait` desenha em `PlayerBar.tsx` para o duelo.
              O assento de 3-4 não monta `CombatSeam`, então esta âncora só vira
              alvo de vetor se o combate ganhar leitura própria aqui um dia; até
              lá é barata e não muda nada visível. */}
          <span
            data-player-portrait={player.id}
            className="metal-plate accent-ring numeral grid size-8 shrink-0 place-items-center rounded-full text-[14px] text-accent-bright"
          >
            {player.id + 1}
          </span>
          <span className="min-w-0 truncate text-[14px] text-ink-strong">{player.name}</span>

          {/* `seat-pile-label`: só nos dois rótulos que um crítico cego
              apontou como os últimos escritos direto sobre o grão do
              feltro, sem chapa atrás — "turno" e "prioridade" (ver
              comentário grande acima de `seat-pile-label`, App.css). O
              mesmo crítico elogiou vida/CEMITÉRIO/régua de fases, que já
              têm chapa; isto fecha o conjunto. "eliminado" e "sob ataque"
              não entraram no apontamento e ficam como estão, fora de
              escopo desta rodada. */}
          {player.hasLost ? (
            <span className="caps text-[10px] tracking-wide-caps text-danger">eliminado</span>
          ) : active ? (
            <span className="seat-pile-label caps text-[10px] tracking-wide-caps text-accent-bright">
              turno
            </span>
          ) : null}

          {player.hasPriority ? (
            <span className="seat-pile-label caps text-[10px] tracking-wide-caps text-ink-muted">
              prioridade
            </span>
          ) : null}

          {incoming.length > 0 ? (
            <span className="caps text-[10px] tracking-wide-caps text-danger">
              sob ataque ({incoming.length})
            </span>
          ) : null}

          <span className="min-w-0 flex-1" aria-hidden="true" />

          {/* Âncora da seta de alvo (`TargetArrows.tsx`'s `playerAnchor`, que lê
              `data-player-id`): mesmo par `data-player-id`/`data-fx-player`
              que `PlayerLife` desenha na vida serigrafada do duelo — é onde o
              dano de mágica e a vida flutuante do `FxLayer` pousam.
              `.seat-life`: pílula com moldura própria (App.css) — o número que
              decide a partida não pode ler como texto solto ao lado dos pips
              de mana e das miniaturas de zona. */}
          <span
            data-player-id={player.id}
            data-fx-player={player.id}
            data-critical={critical ? '' : undefined}
            className={clsx('seat-life', critical && !reduceMotion && 'board-life-pulse')}
            title="Pontos de vida"
          >
            <span className="seat-life__value">{player.life}</span>
          </span>
          {player.poison > 0 ? (
            <span className="text-[12px] tabular-nums text-poison" title="Contadores de veneno">
              ☠ {player.poison}
            </span>
          ) : null}
        </div>

        <div className="flex items-center gap-2.5">
          <ManaPool player={player} />

          {/* CR 903.10 — os 21 de dano de um mesmo comandante que decidem a
              partida sem depender da vida. Até 3 fontes por jogador numa mesa
              de 4, e cada uma é um selo curto. */}
          <CommanderDamage damage={player.commanderDamage} cards={cards} />

          {/* `data-fx-hand`: a âncora de onde o `CastBeam` faz a mágica sair ao
              ser conjurada. Sem ela, `fxAnchors.ts::handPoint` cai no fallback
              `{x: w*0.5, y: h*0.1|0.9}` — metade da TELA, geometria de duelo —
              e o feixe atravessa três quadrantes saindo do topo-centro em vez
              do assento de quem conjurou. Medido: era o objeto MAIS brilhante
              e maior da tela quando disparava, e em Commander dispara o tempo
              todo.
              A mão não é desenhada aqui (não cabe com quatro assentos), mas ela
              TEM representação: esta contagem. É de onde a carta sai, do ponto
              de vista de quem assiste.
              `text-ink` (era `text-ink-faint`) — RODADA 8: medido com
              `tools/contraste.mjs` contra o feltro da mesa, `ink-faint`
              (`#4f5a73`) dava 1,6-2,1:1, bem abaixo dos 4,5:1 da WCAG; a
              rota é a mesma que `PhaseTrack` levou (ver `phaseTrack.css`).
              `seat-pile-label`: mesma chapa escura que CEMITÉRIO/EXÍLIO/
              COMANDO já usam (App.css) — sem ela esta linha era a única do
              cabeçalho ainda escrita direto sobre o grão do feltro, sem
              nenhum pixel sólido atrás; um crítico cego apontou o
              tratamento como não-sistemático contra o resto da própria
              tela. `flex-1` saiu: a chapa é pílula que abraça o TEXTO —
              esticada por `flex-1` ela virava uma barra vazia do tamanho
              da linha inteira. `min-w-0` também saiu por ser inútil sem
              `flex-1` (nada aqui cresce, então nada precisa do piso
              zerado pra poder encolher). */}
          <p
            className="seat-pile-label caps text-hud truncate text-ink"
            data-fx-hand={player.id}
          >
            mão {player.handCount} · deck {player.libraryCount} · terrenos{' '}
            {player.landsPlayedThisTurn}/{player.maxLandsPerTurn}
          </p>
        </div>
      </header>

      {/*
        AS PILHAS DE ZONA VIRARAM COLUNA, NÃO LINHA.
        Elas moravam numa segunda linha de `h-16` entre o cabeçalho e o campo.
        Medido em `chrome.js`: do topo do painel até o topo da grade eram 125px
        de um painel de 434 — 28,8% do quadrante gasto antes da primeira carta
        aparecer, nos quatro assentos. Na barra (`docs/bar/`) essa informação
        vive numa faixa fina de canto (SpellTable) ou numa tira central
        compartilhada (Arena), nunca empilhada dentro de cada metade.
        Coluna e não linha porque ALTURA é o recurso escasso aqui: a carta é
        5:7, então cada pixel vertical vale 1,4 horizontal, e o painel tem
        ~940px de largura contra ~434 de altura. Trocar 72px de altura por
        ~54px de largura é troca boa por construção.
      */}
      <div className="flex min-h-0 flex-1 gap-2">
        <div
          ref={fieldRef}
          // SEM `overflow-y-auto`: quem assiste não rola quatro painéis ao
          // mesmo tempo enquanto os bots jogam a 4x — rolar é esconder. A
          // largura de coluna sai de `fitCardWidth` (medida contra a caixa
          // real do elemento via `useElementSize`/ResizeObserver), não de um
          // teto fixo em CSS. `overflow-hidden` fica só de rede de segurança
          // para arredondamento de sub-pixel; `fitCardWidth` já calcula para
          // não precisar dele.
          // `flex-col justify-center`: as DUAS bandas (não-terreno em cima,
          // terreno embaixo — ver `groupBattlefield`) empilham e o BLOCO
          // inteiro se centra na vertical do poço. Ancorado no topo, um
          // campo com poucas cartas deixava dois terços do quadrante em
          // feltro morto, e a mesa inteira lia como vazia mesmo cheia.
          // `min-w-0`: o pai é flex-ROW (a coluna de pilhas ficou ao lado),
          // então o `flex-1` daqui cresce na HORIZONTAL. Sem `min-w-0` o
          // conteúdo seria o piso de largura e o painel transbordaria em vez
          // de a carta encolher.
          className="flex min-h-0 min-w-0 flex-1 flex-col justify-center overflow-hidden"
          style={{ gap: BOARD_BAND_GAP_PX }}
        >
          {totalSlots === 0 ? (
            <p className="text-center text-[12px] text-ink-faint">campo vazio</p>
          ) : (
            <>
              {bands.nonland.length > 0 ? (
                <div
                  // `content-start`: dentro da banda as fileiras empilham do
                  // topo dela para baixo — é o BLOCO das duas bandas, lá em
                  // cima, que se centra no poço; a banda em si não precisa
                  // centrar de novo.
                  className="board-band grid content-start items-start justify-center gap-1.5"
                  style={{ gridTemplateColumns: `repeat(auto-fit, ${cardWidth}px)` }}
                >
                  {bands.nonland.map((slot) => (
                    <BoardCardSlot key={slot.key} slot={slot} cardWidth={cardWidth} plan={plan} />
                  ))}
                </div>
              ) : null}

              {bands.land.length > 0 ? (
                <div
                  // `board-band--land`: costura fina no topo da banda
                  // (App.css) — a mesma separação visual terreno/criatura que
                  // a barra sempre faz, sem depender só da posição pra ler.
                  // Só entra quando há banda de não-terreno ACIMA — sem ela a
                  // linha flutuaria sozinha no meio do poço vazio, separando
                  // terreno de nada.
                  className={clsx(
                    'board-band grid content-start items-start justify-center gap-1.5',
                    bands.nonland.length > 0 && 'board-band--land',
                  )}
                  style={{ gridTemplateColumns: `repeat(auto-fit, ${cardWidth}px)` }}
                >
                  {bands.land.map((slot) => (
                    <BoardCardSlot key={slot.key} slot={slot} cardWidth={cardWidth} plan={plan} />
                  ))}
                </div>
              ) : null}
            </>
          )}
        </div>

        {/* Cemitério, exílio e zona de comando como pilhas de verdade, não
            texto: mesmo par que o tapete usa (`GraveyardPile`/`ExilePile`
            sobre `ZonePile`), só que aqui o quadro não vem serigrafado — a
            caixa de tamanho fixo faz esse papel para o `height:100%`/
            `width:100%` do `ZonePile`, e `SeatPileSlot` (abaixo) escreve o
            RÓTULO que o quadro impresso do duelo dispensava. A mão em leque
            (`HandRow`) continua fora: com quatro assentos na grade, um leque
            de sete a dez cartas por jogador não cabe sem espremer o campo,
            que é a zona que decide a partida.
            `w-[46px]`: a miniatura de ~38px estava pequena demais pra
            reconhecer a carta. O campo mede a própria caixa em tempo real
            (`useElementSize`), então esta coluna sair da altura e entrar na
            largura não reabre o corte — `fitCardWidth` recalcula sozinho. */}
        <aside className="flex w-[46px] shrink-0 flex-col justify-start gap-2">
          {/* CR 903.6 — só aparece com carta dentro: some sozinha assim que o
              comandante é lançado (a coroa em campo assume dali em diante) e
              nunca aparece fora de Commander, onde a zona fica sempre vazia. */}
          {commandIds.length > 0 ? (
            <SeatPileSlot label="comando" title="Zona de comando">
              <CommandZonePile ids={[...commandIds]} cards={cards} count={commandIds.length} side={pileSide} />
            </SeatPileSlot>
          ) : null}
          <SeatPileSlot label="cemitério" title="Cemitério">
            <GraveyardPile ids={[...graveyardIds]} cards={cards} count={player.graveyardCount} side={pileSide} />
          </SeatPileSlot>
          <SeatPileSlot label="exílio" title="Exílio">
            <ExilePile ids={[...exileIds]} cards={cards} count={player.exileCount} side={pileSide} />
          </SeatPileSlot>
        </aside>
      </div>
    </section>
  )
}

/**
 * Hash determinístico de uma string curta — sem dependência nova, sem estado:
 * a mesma `key` sempre devolve o mesmo número, em qualquer render.
 */
function hashKey(key: string): number {
  let hash = 0
  for (let i = 0; i < key.length; i += 1) {
    hash = (hash * 31 + key.charCodeAt(i)) | 0
  }
  return Math.abs(hash)
}

/**
 * Pose de "carta pousada à mão", não de célula de planilha — a queixa de um
 * crítico numa dimensão vizinha: "a grade perfeitamente alinhada precisaria
 * de leve rotação/sobreposição para sugerir peças numa mesa em vez de células
 * de planilha". `slot.key` (não `card.id` sozinho) porque uma pilha de
 * terreno usa `land:<nome>` como chave estável — a MESMA pilha sempre com a
 * MESMA pose, mesmo trocando qual carta destapada a representa.
 *
 * Determinístico por hash, não `Math.random()`: aleatório de verdade
 * "tremeria" a cada re-render (a carta gira de novo toda vez que alguém
 * ganha um contador).
 *
 * ±1.7°/±2px (rodada 5) mediu como reta: um crítico cego contou 13 de 14
 * cartas sem NENHUMA indicação de pose, e o hash é uniforme — um terço das
 * cartas cai perto de zero por sorteio de amostra, e o resto ficava fino
 * demais pra ler contra o ruído de compressão do screenshot. ±3.5°/±4px é o
 * dobro: ainda não compete com a leitura de P/T (a carta continua alinhada
 * o bastante pra ler o número num relance) mas desloca o canto de uma carta
 * de ~210px em ~13px a 3.5° — visível sem precisar de sorte no hash.
 *
 * `tapped`: a medição de ±3.5° de pose (rodada 5) que motivava travar em 0°
 * era contra o sistema ANTIGO — carta girada e ESCALADA (`--tapped-scale`)
 * boiando dentro de uma vaga que continuava 5:7, com folga sobrando nas
 * bordas. Qualquer pose extra ali empurrava a caixa rotacionada (AABB) até
 * 30px pra fora da coluna. Esse sistema não existe mais na mesa de
 * Commander: a vaga hoje DEITA junto com a carta (`.mtgc--fill.mtgc--tapped`,
 * `card.css`) e vira 7:5 sem escala nem folga — a rotação de 90° já enche a
 * própria vaga por construção, sem sobra pra estourar.
 *
 * E travar em 0° criou um gap NOVO, medido por um crítico cego duas rodadas
 * seguidas: uma vaga 7:5 perfeitamente encaixada, com o nome fora do giro
 * (`mtgc__nameplate`) sempre horizontal por cima, lê como "carta desenhada
 * mais larga" — não como "carta virada de lado". Sem ângulo nenhum, nada na
 * silhueta diz "isto caiu". A carta ereta ao lado é 5:7; a virada passa a
 * ser só outra caixa reta, só que 7:5.
 *
 * Por isso a virada AGORA ganha pose própria — mais forte que a da ereta
 * (±12° contra ±3.5°, outra fatia do hash pra não correlacionar com
 * `driftY`), porque aqui o ângulo faz um trabalho que a ereta não precisa
 * fazer: ele é a ÚNICA pista de "isto está deitado" que sobrevive a um
 * relance. Overflow de alguns pixels no gap entre colunas (6px,
 * `gap-1.5`) — ou leve sobreposição na vizinha — deixou de ser bug: é
 * exatamente a "sobreposição" que o mesmo crítico pediu ao lado da
 * inclinação, e replica o que uma carta física faz ao ser virada sobre uma
 * mesa apertada.
 */
function cardPose(key: string, tapped: boolean): { rotate: number; driftY: number } {
  const h = hashKey(key)
  return {
    rotate: tapped ? ((h % 2401) / 100) - 12 : ((h % 701) / 100) - 3.5,
    driftY: (((h >> 8) % 81) / 10) - 4,
  }
}

/** Uma vaga do campo — carta avulsa ou pilha de terreno já compactada — dentro de uma banda. */
function BoardCardSlot({
  slot,
  cardWidth,
  plan,
}: {
  slot: BoardSlot
  cardWidth: number
  plan: CombatPlan
}) {
  const pose = cardPose(slot.key, slot.card.tapped)
  return (
    <div
      // `data-card-id`/`data-fx-card`: mesmo par que `CardSlot.tsx` desenha
      // no duelo (ver comentário lá). Sem isto uma seta de alvo mirando uma
      // criatura, ou o flash de dano do `FxLayer`, não achava onde pousar
      // nesta mesa — `anchorRect` já recusa com segurança quando falta,
      // então o sintoma era vetor ausente, não vetor torto.
      data-card-id={slot.card.id}
      data-fx-card={slot.card.id}
      // `seat-card-slot` (App.css) é a sombra. NÃO dá para reusar
      // `.board-card-slot` do duelo: ele traz junto `width` calculada de
      // `--slot-natural`/`--slot-factor` e `aspect-ratio: 5/7` fixo, e esta
      // mesa dimensiona a vaga por `fitCardWidth` e a deita em 7:5 quando a
      // carta está virada. Só a sombra viaja.
      className="seat-card-slot relative"
      // A vaga deita junto com a carta. `card.css` já faz a CARTA virada
      // medir 7:5; sem o mesmo aqui, a vaga continuava 5:7 e a badge `×N`
      // (posicionada contra ESTA caixa, logo abaixo) ficava órfã, flutuando
      // um terço de carta abaixo da carta que ela conta.
      // `transform`: a pose determinística acima — gira e desloca a caixa
      // INTEIRA (sombra `::after` incluída, então a sombra acompanha a
      // inclinação da carta, não fica reta debaixo de uma carta torta).
      style={{
        width: cardWidth,
        aspectRatio: slot.card.tapped ? '7 / 5' : '5 / 7',
        transform: `rotate(${pose.rotate}deg) translateY(${pose.driftY}px)`,
      }}
    >
      <Card
        card={slot.card}
        size="board"
        fill
        doomed={plan.doomed.has(slot.card.id)}
        incoming={plan.incoming.get(slot.card.id) ?? 0}
      />
      {slot.stackCount > 1 ? (
        // Mesma badge de contagem que `ZonePile` usa no cemitério e no
        // exílio (`.zone-pile__count`, `App.css`) — é só um selo numérico,
        // não precisa de CSS novo para isso.
        <span className="zone-pile__count" aria-hidden="true">
          ×{slot.stackCount}
        </span>
      ) : null}
    </div>
  )
}

/**
 * Uma pilha de zona (comando/cemitério/exílio) com RÓTULO visível abaixo.
 * `ZonePile` de propósito NÃO desenha rótulo (ver `App.css`, comentário
 * acima de `.zone-pile`): no tapete de duelo a palavra já vem IMPRESSA no
 * quadro serigrafado do mat, e repeti-la ali devolveria a caixa de interface
 * que o tapete veio tirar. Esta mesa não tem quadro impresso — são quatro
 * poços de feltro liso (`.seat-mat`) — então sem rótulo aqui a pilha só se
 * identificava pelo `title` do HTML: um tooltip que só aparece depois de
 * passar o mouse e ficar parado, não uma leitura de relance como a barra
 * (SpellTable, Cockatrice) sempre tem.
 */
function SeatPileSlot({
  label,
  title,
  children,
}: {
  label: string
  title: string
  children: ReactNode
}) {
  return (
    <div className="flex w-[46px] shrink-0 flex-col items-center gap-[3px]" title={title}>
      <div className="h-16 w-[46px] shrink-0">{children}</div>
      {/* `text-ink-faint` (contraste ~2,7:1 contra o feltro escuro, medido) é o
          MESMO cinza-escuro-sobre-escuro que já some no rótulo impresso do mat
          de duelo (`--playmat-ink`, `playmat.css`) — aqui sem sequer o
          `text-shadow` que lá dava um halo. `text-ink-muted` sobe para ~6,3:1
          na mesma medida, e ainda lê como rótulo discreto, não como HUD.
          RODADA 9: contraste de COR não bastava — no zoom 6-10x o texto
          continuava borrado porque não havia PIXEL SÓLIDO atrás dele, só o
          grão da pedra. `.seat-pile-label` (App.css) dá a mesma chapa que os
          discos de vida grandes já têm — é o que o crítico pediu. */}
      <span className="seat-pile-label caps text-[8px] leading-none tracking-wide-caps text-ink-muted">
        {label}
      </span>
    </div>
  )
}

/** Quem ataca quem, em texto — a leitura de combate que a grade não dá. */
function CombatStrip({
  attacks,
  players,
}: {
  attacks: readonly Attack[]
  players: readonly PlayerView[]
}) {
  if (attacks.length === 0) return null

  const nameOf = (id: number | null): string =>
    players.find((player) => player.id === id)?.name ?? 'planeswalker/batalha'

  return (
    <div className="metal-well rounded-lg px-3 py-2">
      <p className="caps text-hud text-ink-muted">Combate</p>
      <ul className="mt-1 flex flex-wrap gap-x-5 gap-y-1">
        {attacks.map((attack) => (
          <li key={attack.attacker.id} className="text-[12.5px] text-ink">
            <span className="text-ink-strong">{attack.attacker.name ?? 'criatura'}</span>
            <span className="text-ink-faint">
              {' '}
              {attack.attacker.power ?? '?'}/{attack.attacker.toughness ?? '?'}{' '}
            </span>
            → {attack.defenderObject !== null ? 'permanente' : nameOf(attack.defenderPlayer)}
            {attack.blockers.length > 0 ? (
              <span className="text-ink-muted">
                {' '}
                (bloqueado por {attack.blockers.map((b) => b.name ?? 'criatura').join(', ')})
              </span>
            ) : null}
          </li>
        ))}
      </ul>
    </div>
  )
}
