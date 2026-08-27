import { useEffect, useRef, useState } from 'react'
import { useReducedMotion } from 'motion/react'
import type { CSSProperties, ReactElement } from 'react'
import { mana, seatAccent } from '../../design/tokens'
import { emitBursts } from '../../fx/fxBus'
import type { FxPoint, FxRect } from '../../fx/fxTypes'
import { ParticleCanvas } from '../../fx/particles/ParticleCanvas'
import { EYE_FOCUS_X, EYE_FOCUS_Y } from './BolasPlate'
import { MenuBackdrop } from './MenuBackdrop'
import { MenuNav } from './MenuNav'
import { MenuStatus } from './MenuStatus'
import type { MenuId } from './menuItems'
import './menu.css'

/**
 * A tela de entrada do MTGPRO.
 *
 * Casca e maestro: hospeda a cena, a coluna, o emissor de brasas e a ignição.
 * Decide `reduced` UMA vez e passa adiante — sob movimento reduzido o efeito não
 * é zerado, ele não é criado, porque `@media` a 1ms não mata um `requestAnimationFrame`.
 *
 * O `ParticleCanvas` é dela: a `FxLayer` é da partida e não existe aqui. O
 * canvas escuta o `fxBus` sozinho e é autossuficiente.
 */

/** Uma rajada a cada 1100ms mantém ~42 brasas vivas — 5,8% do pool de 720 para
 *  o qual `particleField` foi dimensionado. `ember()` solta 36 de uma vez, com
 *  vida de 520 a 1050ms; a 900ms o regime passaria de 50. */
const EMBER_PERIOD_MS = 1100

/** Brasa nenhuma à esquerda daqui. Uma passando atrás de "Configurações" é
 *  regressão de legibilidade, não charme. */
const EMBER_LEFT_EDGE = 0.55

/** A mesma brasa que consome uma criatura morrendo na mesa: continuidade de
 *  material, não semelhança de estilo. */
const EMBER_WARM = seatAccent[0].core
const EMBER_COLD = mana.B.core

/** O trilho dispara o rastro depois do feedback de pressão, não junto. */
const IGNITION_TRAIL_MS = 110

/** Faixa vertical de onde as brasas sobem, em fração da altura. */
const EMBER_BAND_TOP = 0.72
const EMBER_BAND_BOTTOM = 1

/** Teto de espera pela fonte. Cinzel vem com `display=swap`: sem este portão o
 *  título trocaria de fonte no meio do fade, e a 64px isso é visível. */
const FONT_GATE_MS = 400

/**
 * O foco da cena entregue ao CSS.
 *
 * `menu.css` deriva daqui `--menu-eye-x/y` e `--menu-eye-vx/vy` em vez de
 * repetir os números. Antes eram duas cópias com um comentário pedindo que
 * ficassem iguais — e elas não ficaram. Como string porque o React só repassa
 * propriedade customizada sem inventar unidade quando o valor já é texto.
 */
const EYE_VARS = {
  '--menu-eye-fx': String(EYE_FOCUS_X),
  '--menu-eye-fy': String(EYE_FOCUS_Y),
} as CSSProperties

export interface MenuScreenProps {
  /** Fase em que a mesa já monta por baixo e o menu se resolve na escolha. */
  igniting: boolean
  /** Item que reconquista o foco quando o menu volta de uma sala. */
  returnFocus: MenuId | null
  onChoose: (id: MenuId) => void
  onFarewell: () => void
}

function emberRect(): FxRect {
  const width = window.innerWidth
  const height = window.innerHeight
  const bandW = width * (1 - EMBER_LEFT_EDGE)
  const bandH = height * (EMBER_BAND_BOTTOM - EMBER_BAND_TOP)
  return {
    x: width * EMBER_LEFT_EDGE + bandW / 2,
    y: height * EMBER_BAND_TOP + bandH / 2,
    w: bandW,
    h: bandH,
  }
}

export function MenuScreen({
  igniting,
  returnFocus,
  onChoose,
  onFarewell,
}: MenuScreenProps): ReactElement {
  const reduced = useReducedMotion() === true
  // Sob movimento reduzido a entrada é marcada no MESMO quadro. Sem isso a
  // coluna nasceria em opacidade zero esperando uma animação que o bloco de
  // `theme.css` derruba para 1ms — e ficaria invisível para sempre.
  const [entered, setEntered] = useState(reduced)
  const [chosen, setChosen] = useState<MenuId | null>(null)
  const originRef = useRef<FxPoint | null>(null)

  useEffect(() => {
    if (entered) return
    let live = true
    const ready = Promise.race([
      document.fonts.ready,
      new Promise((resolve) => window.setTimeout(resolve, FONT_GATE_MS)),
    ])
    void ready.then(() => {
      if (live) setEntered(true)
    })
    return () => {
      live = false
    }
  }, [entered])

  useEffect(() => {
    if (reduced || igniting) return
    let warm = true
    const id = window.setInterval(() => {
      warm = !warm
      emitBursts([{ kind: 'ember', rect: emberRect(), color: warm ? EMBER_WARM : EMBER_COLD }])
    }, EMBER_PERIOD_MS)
    return () => window.clearInterval(id)
  }, [reduced, igniting])

  useEffect(() => {
    const origin = originRef.current
    if (!igniting || reduced || origin === null) return
    const id = window.setTimeout(() => {
      emitBursts([
        {
          kind: 'trail',
          from: origin,
          to: { x: window.innerWidth * EYE_FOCUS_X, y: window.innerHeight * EYE_FOCUS_Y },
          color: seatAccent[0].bright,
        },
      ])
    }, IGNITION_TRAIL_MS)
    return () => window.clearTimeout(id)
  }, [igniting, reduced])

  function choose(id: MenuId, origin: FxPoint): void {
    originRef.current = origin
    setChosen(id)
    onChoose(id)
  }

  return (
    <div
      className="menu-screen"
      data-entered={entered}
      data-igniting={igniting}
      data-reduced={reduced}
      style={EYE_VARS}
    >
      <MenuBackdrop reduced={reduced} />

      {/* A chapa: metal escovado real atrás da coluna, não texto solto sobre
          a cena. Ver o bloco "A chapa da coluna" em menu.css para o porquê. */}
      <span className="menu-plaque" aria-hidden="true" />

      {/* A moldura: cantoneiras e legenda em volta da arte, para que ela leia
          como ilustração composta e não como wallpaper sangrando na tela. */}
      <div className="menu-art-frame" aria-hidden="true">
        <span className="menu-art-frame__corner menu-art-frame__corner--tl" />
        <span className="menu-art-frame__corner menu-art-frame__corner--tr" />
        <span className="menu-art-frame__corner menu-art-frame__corner--bl" />
        <span className="menu-art-frame__credit glass">
          Nicol Bolas, Dragon-God · Raymond Swanland
        </span>
      </div>

      {/* Brasas acima da cena e abaixo da coluna: elas são atmosfera, não UI. */}
      <div className="menu-embers" aria-hidden="true">
        <ParticleCanvas />
      </div>

      <div className="menu-column">
        <p className="menu-kicker">Magic: The Gathering</p>
        <h1 className="menu-wordmark">MTGPRO</h1>
        <span className="menu-ornament" aria-hidden="true">
          <span className="menu-ornament__rule rule-soft" />
          <span className="menu-ornament__gem" />
          <span className="menu-ornament__rule rule-soft" />
        </span>
        <p className="menu-tagline">Simulador de duelos</p>

        <MenuNav
          chosen={chosen}
          returnFocus={returnFocus}
          onChoose={choose}
          onFarewell={onFarewell}
        />
      </div>

      <footer className="menu-foot metal-plate">
        <span className="menu-foot__hint">↑↓ navegar · Enter escolher</span>
        <MenuStatus />
        <span className="menu-foot__mark">MTGPRO · motor Rust</span>
      </footer>

      <span className="menu-flash" aria-hidden="true" />
    </div>
  )
}
