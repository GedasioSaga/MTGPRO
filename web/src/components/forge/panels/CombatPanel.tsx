/**
 * O relatório de combate (`CCombat.java:62-140`).
 *
 * Texto puro, multilinha, somente leitura, rolável — o painel inteiro É a
 * formatação ASCII: `" > BAND"` para a banda de ataque, `"     >>>"` para o
 * atacante, `"     < "` para o bloqueador.
 *
 * `GameView` não modela banda (CR 509.2, `keywords` de banding) nem grafo de
 * dependência de combate — só `CardView.attacking`/`blocking`/`blockedBy`.
 * Então cada atacante vira a própria banda de um membro só, que é o caso comum
 * (banding é raríssimo em Magic moderno); se o motor um dia expuser bandas de
 * verdade, é aqui que a leitura de `view` muda, não a formatação abaixo dela.
 */

import type { CSSProperties, ReactElement } from 'react'
import { useMemo } from 'react'
import type { CardView, GameView, ObjectId, PlayerId } from '../../../types/protocol'
import { defenderObject, defenderPlayer } from '../../../types/protocol'
import { SKIN, FONT_SIZE, FORGE_FONT_STACK } from '../skin'
import type { MatchState, PanelProps } from '../types'
import './panels.css'

export function CombatPanel({ match }: PanelProps): ReactElement {
  const chrome: CSSProperties = {
    background: SKIN.THEME.css,
    color: SKIN.TEXT.css,
    fontFamily: FORGE_FONT_STACK,
    fontSize: FONT_SIZE.default,
  }

  const text = useMemo(() => combatReport(match), [match])

  return (
    <div className="forgePanel forgeCombat" style={chrome}>
      <pre className="forgePlainText">{text}</pre>
    </div>
  )
}

function combatReport(match: MatchState): string {
  const view = match.view
  const attackers = view.cards.filter((card) => card.attacking !== null)
  if (attackers.length === 0) return ''

  const lines: string[] = []
  for (const attacker of attackers) {
    lines.push(' > BAND')
    lines.push(`     >>> ${attacker.name ?? 'carta oculta'} — ${defenderText(match, attacker.attacking)}`)
    for (const blockerId of attacker.blockedBy) {
      const blocker = match.byId[blockerId]
      lines.push(`     < ${blocker?.name ?? blockerId}`)
    }
  }
  return lines.join('\n')
}

function defenderText(match: MatchState, defender: CardView['attacking']): string {
  if (defender === null) return ''
  const player = defenderPlayer(defender)
  if (player !== null) return playerName(match.view, player)
  const objectId = defenderObject(defender)
  if (objectId !== null) return targetName(match.byId, objectId)
  return 'defensor desconhecido'
}

function playerName(view: GameView, id: PlayerId): string {
  return view.players.find((player) => player.id === id)?.name ?? `Player ${id + 1}`
}

function targetName(byId: Record<ObjectId, CardView>, id: ObjectId): string {
  return byId[id]?.name ?? `objeto ${id}`
}
