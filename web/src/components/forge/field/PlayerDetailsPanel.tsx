/**
 * O painel de detalhes do assento: `FIELD.DETAIL_ROWS = 7` linhas de altura
 * igual, duas células cada — `PlayerDetailsPanel.java:117-124`.
 *
 * Cada célula usa o ícone como FUNDO e o número alinhado à direita por cima
 * dele (`iconInBackground()` + `fontAlign(RIGHT)`, `PlayerDetailsPanel.java:
 * 187-191`). A ordem das linhas é a do Forge, verificada contra
 * `docs/ref/forge/_crop-avatar-stats-fases.png`:
 *
 *   1. mão        | biblioteca
 *   2. cemitério   | exílio
 *   3. flashback   | zona de comando
 *   4. extra       | sideboard
 *   5. mana branco | mana azul
 *   6. mana preto  | mana vermelho
 *   7. mana verde  | mana incolor
 */

import clsx from 'clsx'
import type { ReactElement } from 'react'
import { motion } from 'motion/react'
import { useMovimentoReduzido } from '../../../design/moderno'
import { EASE } from '../../../fx/fxMotion'
import { CrownIcon, ExileIcon, GraveyardIcon, HandIcon, LibraryIcon } from '../../board/BoardIcons'
import { ManaSymbol } from '../../card/ManaCost'
import type { Seat } from '../types'
import './field.css'

/** As oito zonas que este painel expõe — as duas linhas de mana não são zona, não abrem nada ao clicar. */
export type FieldZoneKey =
  | 'hand'
  | 'library'
  | 'graveyard'
  | 'exile'
  | 'flashback'
  | 'command'
  | 'extra'
  | 'sideboard'

interface IconProps {
  className?: string
}

// Ícones locais: extra e sideboard não têm equivalente em
// `board/BoardIcons.tsx` (que só cobre as quatro zonas de carta). O resto do
// painel REUSA aquele arquivo, como pedido — command zone usa `CrownIcon`,
// já existente lá, em vez de redesenhar uma coroa. Flashback e a coroa são
// os glifos oficiais da Mana font (`ms-flashback`, `ms-commander`).

function FlashbackIcon() {
  return <i className="ms ms-flashback" aria-hidden="true" />
}

function ExtraIcon({ className }: IconProps) {
  return (
    <svg viewBox="0 0 24 24" fill="none" className={className} aria-hidden="true">
      <rect x="4.5" y="7" width="10" height="13.5" rx="1.4" stroke="currentColor" strokeWidth="1.5" />
      <path d="M8 4.5h9a1.5 1.5 0 0 1 1.5 1.5v9" stroke="currentColor" strokeWidth="1.5" />
      <path d="M17.5 10v6M14.5 13h6" stroke="currentColor" strokeWidth="1.5" strokeLinecap="round" />
    </svg>
  )
}

function SideboardIcon({ className }: IconProps) {
  return (
    <svg viewBox="0 0 24 24" fill="none" className={className} aria-hidden="true">
      <rect x="2.5" y="6" width="7.5" height="12" rx="1.3" stroke="currentColor" strokeWidth="1.5" />
      <rect x="14" y="6" width="7.5" height="12" rx="1.3" stroke="currentColor" strokeWidth="1.5" />
      <path
        d="M9.5 12h5M12 9.3 14.5 12 12 14.7"
        stroke="currentColor"
        strokeWidth="1.5"
        strokeLinecap="round"
        strokeLinejoin="round"
      />
    </svg>
  )
}

/**
 * Número da célula, com um tique sutil quando muda. A troca de `key` faz o
 * span remontar — a entrada `initial -> animate` É o tique; não precisa de
 * `AnimatePresence` porque o span antigo não deixa rastro, ele só some.
 */
function TickingNumber({ value }: { value: number }) {
  const reduced = useMovimentoReduzido()
  if (reduced) return <span className="forge-detail-cell__count">{value}</span>
  // `transform` como string inteira: o motion a acelera no compositor; a
  // escala solta (`scale`) ele anima pela thread principal.
  return (
    <motion.span
      key={value}
      className="forge-detail-cell__count"
      initial={{ transform: 'scale(1.22)', opacity: 0.55 }}
      animate={{ transform: 'scale(1)', opacity: 1 }}
      transition={{ duration: 0.16, ease: EASE.out }}
    >
      {value}
    </motion.span>
  )
}

interface CellSpec {
  /** Presente só nas 8 células de zona (linhas 1-4); ausente nas de mana (linhas 5-7). */
  zone?: FieldZoneKey
  label: string
  icon: ReactElement
  count: number
}

function DetailCell({
  spec,
  onOpenZone,
  acesa = false,
}: {
  spec: CellSpec
  onOpenZone?: (zone: FieldZoneKey) => void
  /** A zona guarda carta da pergunta em aberto (o comandante conjurável). */
  acesa?: boolean
}) {
  const content = (
    <>
      <span className="forge-detail-cell__icon">{spec.icon}</span>
      <TickingNumber value={spec.count} />
    </>
  )

  if (spec.zone !== undefined) {
    const zone = spec.zone
    return (
      <button
        type="button"
        className={clsx('forge-detail-cell forge-detail-cell--clickable', acesa && 'forge-detail-cell--acao')}
        onClick={() => onOpenZone?.(zone)}
        aria-label={`${spec.label}: ${spec.count}${acesa ? ' (tem jogada agora)' : ''}`}
        // O ícone sozinho não diz o nome da zona a quem enxerga a tela; o
        // `title` diz, sem ocupar espaço na coluna estreita.
        title={acesa ? `${spec.label}: tem jogada agora` : spec.label}
      >
        {content}
      </button>
    )
  }

  return (
    <div className="forge-detail-cell" aria-label={`${spec.label}: ${spec.count}`} title={spec.label}>
      {content}
    </div>
  )
}

export interface PlayerDetailsPanelProps {
  seat: Seat
  /** Clicar numa célula de ZONA (não de mana) abre aquela zona. Opcional: quem não passa não recebe clique nenhum. */
  onOpenZone?: (zone: FieldZoneKey) => void
  /** Zonas com carta da pergunta em aberto dentro (`zonasComAcao`): o ícone acende. */
  zonasAcesas?: ReadonlySet<FieldZoneKey>
  className?: string
}

export function PlayerDetailsPanel({ seat, onOpenZone, zonasAcesas, className }: PlayerDetailsPanelProps) {
  const [poolW, poolU, poolB, poolR, poolG, poolC] = seat.manaPool

  const rows: readonly (readonly [CellSpec, CellSpec])[] = [
    [
      { zone: 'hand', label: 'Mão', icon: <HandIcon />, count: seat.handCount },
      { zone: 'library', label: 'Biblioteca', icon: <LibraryIcon />, count: seat.libraryCount },
    ],
    [
      { zone: 'graveyard', label: 'Cemitério', icon: <GraveyardIcon />, count: seat.graveyardCount },
      { zone: 'exile', label: 'Exílio', icon: <ExileIcon />, count: seat.exileCount },
    ],
    [
      // `Seat` (forge/types.ts) não expõe flashback nem sideboard — mostra 0
      // aqui para manter a grade de 7 linhas fiel ao Forge, que é como quem
      // joga Forge lê este painel por POSIÇÃO, não por rótulo.
      { zone: 'flashback', label: 'Flashback', icon: <FlashbackIcon />, count: 0 },
      { zone: 'command', label: 'Zona de comando', icon: <CrownIcon />, count: seat.commandCount },
    ],
    [
      { zone: 'extra', label: 'Extra', icon: <ExtraIcon />, count: 0 },
      { zone: 'sideboard', label: 'Sideboard', icon: <SideboardIcon />, count: 0 },
    ],
    [
      { label: 'Mana branco', icon: <ManaSymbol size="1em" token={{ kind: 'color', color: 'W' }} />, count: poolW },
      { label: 'Mana azul', icon: <ManaSymbol size="1em" token={{ kind: 'color', color: 'U' }} />, count: poolU },
    ],
    [
      { label: 'Mana preto', icon: <ManaSymbol size="1em" token={{ kind: 'color', color: 'B' }} />, count: poolB },
      { label: 'Mana vermelho', icon: <ManaSymbol size="1em" token={{ kind: 'color', color: 'R' }} />, count: poolR },
    ],
    [
      { label: 'Mana verde', icon: <ManaSymbol size="1em" token={{ kind: 'color', color: 'G' }} />, count: poolG },
      { label: 'Mana incolor', icon: <ManaSymbol size="1em" token={{ kind: 'colorless' }} />, count: poolC },
    ],
  ]

  return (
    <div className={clsx('forge-details', className)}>
      {rows.map((pair, rowIndex) => (
        // Índice como key é seguro aqui: a grade é estrutural e fixa (sempre 7 linhas,
        // sempre a mesma ordem) — não é uma lista que reordena ou filtra.
        <div key={rowIndex} className="forge-details__row">
          <DetailCell
            spec={pair[0]}
            onOpenZone={onOpenZone}
            acesa={pair[0].zone !== undefined && zonasAcesas?.has(pair[0].zone) === true}
          />
          <DetailCell
            spec={pair[1]}
            onOpenZone={onOpenZone}
            acesa={pair[1].zone !== undefined && zonasAcesas?.has(pair[1].zone) === true}
          />
        </div>
      ))}
    </div>
  )
}
