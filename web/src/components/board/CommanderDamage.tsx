import clsx from 'clsx'
import type { CardView, ObjectId } from '../../types/protocol'
import { CrownIcon } from './BoardIcons'

/** CR 903.10 — 21 do MESMO comandante deixa o jogador fora, não importa a vida. */
export const LETHAL_COMMANDER_DAMAGE = 21
/**
 * A partir daqui o número merece o acento crítico. Não é a metade do caminho
 * (10.5) nem o próprio letal (21): é perto o bastante do fim para o olho
 * notar, longe o bastante para não gastar o alarme cedo demais.
 */
const NEAR_LETHAL_COMMANDER_DAMAGE = 15

export interface CommanderDamageProps {
  /** `PlayerView.commanderDamage`: pares (objeto-fonte, dano acumulado). */
  damage: readonly (readonly [ObjectId, number])[]
  /** Para resolver o nome do comandante-fonte — a zona de comando é pública,
   *  então o card sempre está em `GameView.cards`. */
  cards: Record<ObjectId, CardView>
  className?: string
}

/**
 * Quanto do caminho para os 21 cada comandante inimigo já andou contra este
 * jogador (CR 903.10) — o número que decide o fim da partida e que, antes
 * desta rodada, não chegava à tela. Compartilhado entre `PlayerBar` (duelo) e
 * `TableLayout` (mesa de 3-4): é o mesmo dado, só a moldura ao redor muda.
 *
 * Sem entradas, não desenha nada — cobre de graça o caso comum de formato que
 * não é Commander, onde `commanderDamage` nunca deixa de vir vazio.
 */
export function CommanderDamage({ damage, cards, className }: CommanderDamageProps) {
  if (damage.length === 0) return null

  const sorted = [...damage].sort((a, b) => b[1] - a[1])

  return (
    <div className={clsx('commander-dmg', className)} aria-label="Dano de comandante recebido">
      {sorted.map(([sourceId, amount]) => {
        const name = cards[sourceId]?.name ?? 'comandante'
        const critical = amount >= NEAR_LETHAL_COMMANDER_DAMAGE
        return (
          <span
            key={sourceId}
            className={clsx('commander-dmg__pip', critical && 'commander-dmg__pip--critical')}
            title={`${name}: ${amount}/${LETHAL_COMMANDER_DAMAGE} de dano de comandante`}
          >
            <CrownIcon className="commander-dmg__icon" />
            <span className="commander-dmg__value">{amount}</span>
          </span>
        )
      })}
    </div>
  )
}
