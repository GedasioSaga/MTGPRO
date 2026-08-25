import { useMemo } from 'react'
import { clsx } from 'clsx'
import type { CardView, GameView, ObjectId, PlayerView } from '../../types/protocol'
import { defenderObject, defenderPlayer } from '../../types/protocol'
import { Card } from '../card/Card'
import { CommanderDamage } from './CommanderDamage'
import { CommandZonePile } from './CommandZonePile'
import { ExilePile } from './ExilePile'
import { GraveyardPile } from './GraveyardPile'
import { ManaPool } from './PlayerBar'
import { PhaseTrack } from './PhaseTrack'
import { StackPanel } from './StackPanel'
import { buildCombatPlan } from './combatPlan'
import type { CombatPlan } from './combatPlan'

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
 * **Isto ainda não é o acabamento visual.** Não há tapete, nem perspectiva, nem
 * setas de alvo; o polimento da mesa de três e quatro é trabalho separado. O
 * que esta vista garante é correção: nenhum jogador some, nenhuma vida fica
 * fora da tela e o combate é lido pelo nome do defensor, não pela posição.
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

      <div className="grid min-h-0 flex-1 grid-cols-2 gap-3">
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

  return (
    <section
      data-seat={player.id % 2}
      className={clsx(
        'metal-well flex min-h-0 flex-col gap-2 rounded-lg p-3',
        active ? 'ring-1 ring-accent/60' : '',
        player.hasLost ? 'opacity-45' : '',
      )}
      aria-label={`Jogador ${player.id + 1}: ${player.name}`}
    >
      <header className="flex items-center gap-3">
        <span className="metal-plate accent-ring numeral grid size-8 shrink-0 place-items-center rounded-full text-[14px] text-accent-bright">
          {player.id + 1}
        </span>
        <span className="min-w-0 flex-1 truncate text-[14px] text-ink-strong">{player.name}</span>

        {player.hasLost ? (
          <span className="caps text-[10px] tracking-wide-caps text-danger">eliminado</span>
        ) : active ? (
          <span className="caps text-[10px] tracking-wide-caps text-accent-bright">turno</span>
        ) : null}

        {player.hasPriority ? (
          <span className="caps text-[10px] tracking-wide-caps text-ink-muted">prioridade</span>
        ) : null}

        {incoming.length > 0 ? (
          <span className="caps text-[10px] tracking-wide-caps text-danger">
            sob ataque ({incoming.length})
          </span>
        ) : null}

        <ManaPool player={player} />

        <span
          className="font-display text-[30px] leading-none tabular-nums text-life"
          title="Pontos de vida"
        >
          {player.life}
        </span>
        {player.poison > 0 ? (
          <span className="text-[12px] tabular-nums text-poison" title="Contadores de veneno">
            ☠ {player.poison}
          </span>
        ) : null}
      </header>

      <div className="flex items-center gap-2">
        <p className="caps text-hud text-ink-faint">
          mão {player.handCount} · deck {player.libraryCount} · terrenos{' '}
          {player.landsPlayedThisTurn}/{player.maxLandsPerTurn}
        </p>
        {/* CR 903.10 — os 21 de dano de um mesmo comandante que decidem a
            partida sem depender da vida. Até 3 fontes por jogador numa mesa de
            4, então fica na linha de contagens, não no cabeçalho já cheio. */}
        <CommanderDamage damage={player.commanderDamage} cards={cards} />
        {/* Cemitério e exílio como pilhas de verdade, não texto: mesmo par que
            o tapete usa (`GraveyardPile`/`ExilePile` sobre `ZonePile`), só que
            aqui o quadro não vem serigrafado — a caixa de tamanho fixo abaixo
            faz esse papel para o `height:100%`/`width:100%` do `ZonePile`. A
            mão em leque (`HandRow`) ficou de fora desta rodada: com até quatro
            assentos na grade, um leque de sete a dez cartas por jogador não
            cabe sem espremer o campo de batalha, que é a zona que decide a
            partida. */}
        <div className="ml-auto flex items-center gap-1.5">
          {/* CR 903.6 — só aparece com carta dentro: some sozinha assim que o
              comandante é lançado (a coroa em campo assume dali em diante) e
              nunca aparece fora de Commander, onde a zona fica sempre vazia. */}
          {commandIds.length > 0 ? (
            <div className="h-[54px] w-[38px] shrink-0" title="Zona de comando">
              <CommandZonePile ids={[...commandIds]} cards={cards} count={commandIds.length} side={pileSide} />
            </div>
          ) : null}
          <div className="h-[54px] w-[38px] shrink-0" title="Cemitério">
            <GraveyardPile ids={[...graveyardIds]} cards={cards} count={player.graveyardCount} side={pileSide} />
          </div>
          <div className="h-[54px] w-[38px] shrink-0" title="Exílio">
            <ExilePile ids={[...exileIds]} cards={cards} count={player.exileCount} side={pileSide} />
          </div>
        </div>
      </div>

      <div
        className="grid min-h-0 flex-1 content-start justify-center gap-1.5 overflow-y-auto grid-cols-[repeat(auto-fit,minmax(74px,150px))]"
      >
        {board.length === 0 ? (
          <p className="text-[12px] text-ink-faint">campo vazio</p>
        ) : (
          board.map((card) => (
            // Grade responsiva, não fileira: com poucas permanentes (o caso
            // comum logo no início da partida) cada coluna cresce até 150px —
            // o mesmo `size="board"` que o duelo usa — em vez de empilhar sete
            // cartas de 102px no canto e devolver o resto do painel vazio.
            // `minmax(74px,150px)` é o teto; `auto-fit` colapsa as colunas sem
            // conteúdo e `justify-content:center` centra a fileira em vez de
            // grudá-la na borda esquerda. `size="board"` já é compacto (esconde
            // tipo e texto, ver `cardVisuals.ts`) — isto não é "carta gigante",
            // é a MESMA miniatura do duelo, só com fôlego pra não truncar o
            // nome. `fill`: a largura vem da coluna do grid, não do nominal do
            // tamanho — testado à parte (headless, fora do app) que trocar o
            // teto fixo por `min(150px, 1fr)` para a carta também ESTICAR até
            // sobrar espaço colapsa a coluna inteira pra 0px: `fr` não é uma
            // entrada válida de `min()`, e o Chromium não avisa, só desenha
            // nada. `detailOnHover` fica no padrão (ligado): mesmo caminho que
            // `BattlefieldRow`/`CardSlot` usa no duelo — o texto de regras mora
            // no zoom de hover, não na miniatura. Quem assiste passa o mouse
            // para ler, não clica para abrir um painel — não há
            // `onSelect`/`CardModal` aqui de propósito.
            <Card
              key={card.id}
              card={card}
              size="board"
              fill
              doomed={plan.doomed.has(card.id)}
              incoming={plan.incoming.get(card.id) ?? 0}
            />
          ))
        )}
      </div>
    </section>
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
