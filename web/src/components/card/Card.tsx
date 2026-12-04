import { useMemo, useRef, useState } from 'react'
import type { CSSProperties, KeyboardEvent, PointerEvent, ReactElement } from 'react'
import clsx from 'clsx'
import type { CardView } from '../../types/protocol'
import { CardArt } from './CardArt'
import { CardBack } from './CardBack'
import { CardDetail } from './CardDetail'
import { KeywordBadges } from './KeywordBadges'
import { ColorPips, ManaCost } from './ManaCost'
import { MarcaDoMarcador } from './MarcaDoMarcador'
import { SimboloDeColecao } from './SimboloDeColecao'
import { TrechosComSimbolos } from './TextoComSimbolos'
import type { CardSize, PtDisplay } from './cardVisuals'
import {
  CARD_SIZES,
  cardCssVars,
  combatRole,
  counterBadges,
  framePaintFor,
  parseRulesText,
  ptDisplay,
  setStamp,
} from './cardVisuals'
import { classeDaColecao } from './simbolos'
import './card.css'

export interface CardProps {
  card: CardView
  size?: CardSize
  /** `false` mostra o verso mesmo quando o observador tem os dados. */
  revealed?: boolean
  /** Preenche o contêiner do pai em vez de usar a largura nominal do tamanho. */
  fill?: boolean
  /** Painel de zoom ao passar o mouse. Desligado no próprio zoom. */
  detailOnHover?: boolean
  interactive?: boolean
  /** A criatura não sobrevive ao combate em curso (calculado em `combatPlan`). */
  doomed?: boolean
  /** Dano que ainda vai chegar nela neste combate. */
  incoming?: number
  /** Janela de arte sem a foto (ver `CardArt`): reserva de `CardFace`
   *  enquanto a carta impressa baixa, para não pedir duas imagens. */
  semFoto?: boolean
  className?: string
  style?: CSSProperties
  onSelect?: () => void
}

/**
 * Uma carta de Magic. A mesma marcação serve de 44px a 316px: tudo é derivado
 * de `--cw`, então trocar de tamanho é trocar uma variável, não um layout.
 */
export function Card({
  card,
  size = 'medium',
  revealed = true,
  fill = false,
  detailOnHover = true,
  interactive = false,
  doomed = false,
  incoming = 0,
  semFoto = false,
  className,
  style,
  onSelect,
}: CardProps): ReactElement {
  const rootRef = useRef<HTMLDivElement | null>(null)
  const [anchor, setAnchor] = useState<DOMRect | null>(null)

  const hidden = !revealed || card.faceDown || card.name === null
  const paint = useMemo(() => framePaintFor(card), [card])

  if (hidden) {
    return (
      <CardBack size={size} fill={fill} seed={String(card.id)} className={className} style={style} />
    )
  }

  const spec = CARD_SIZES[size]
  const compact = spec.layout === 'compact'
  const pt = ptDisplay(card)
  const role = combatRole(card)
  const counters = counterBadges(card)
  const showDetail = detailOnHover && size !== 'large'
  // Micro nao tem area para o glifo; large ja traz a palavra no texto de regras.
  const showKeywords = size !== 'micro' && size !== 'large'

  const vars: CSSProperties = {
    ...cardCssVars(paint, size, card.controller, card.rarity),
    // Na mesa o custo de mana já foi pago: esconder o custo devolve a largura
    // da placa ao nome, que é o que identifica a permanente.
    ...nameFit(card.name, size === 'board' ? null : card.manaCost, size),
    ...typeFit(card.typeLine, card.isToken),
    ...style,
  }

  const clickable = interactive || onSelect !== undefined

  function openDetail(event: PointerEvent<HTMLDivElement>): void {
    if (!showDetail || event.pointerType === 'touch') return
    setAnchor(rootRef.current?.getBoundingClientRect() ?? null)
  }

  function closeDetail(): void {
    setAnchor(null)
  }

  function handleKeyDown(event: KeyboardEvent<HTMLDivElement>): void {
    if (onSelect === undefined) return
    if (event.key !== 'Enter' && event.key !== ' ') return
    event.preventDefault()
    onSelect()
  }

  return (
    <div
      ref={rootRef}
      className={clsx(
        'mtgc',
        `mtgc--${size}`,
        compact && 'mtgc--compact',
        fill && 'mtgc--fill',
        paint.secondKind !== null && 'mtgc--dual',
        card.isToken && 'mtgc--token',
        card.isCommander && 'mtgc--commander',
        card.tapped && 'mtgc--tapped',
        card.summoningSick && 'mtgc--sick',
        card.isLegalTarget && 'mtgc--target',
        role !== null && `mtgc--${role}`,
        pt !== null && pt.damage > 0 && 'mtgc--damaged',
        pt !== null && pt.lethal && 'mtgc--lethal',
        pt !== null && doomed && 'mtgc--doomed',
        pt !== null && !doomed && incoming > 0 && 'mtgc--survives',
        pt !== null && pt.buffed && 'mtgc--buffed',
        pt !== null && pt.weakened && 'mtgc--weakened',
        clickable && 'mtgc--interactive',
        className,
      )}
      style={vars}
      role={clickable ? 'button' : 'img'}
      tabIndex={clickable ? 0 : undefined}
      aria-label={describe(card, pt)}
      onClick={onSelect}
      onKeyDown={handleKeyDown}
      onPointerEnter={openDetail}
      onPointerLeave={closeDetail}
    >
      <div className="mtgc__tilt">
        <div className="mtgc__bezel">
          <div className="mtgc__frame">
            {/* No modo compacto o nome sai da placa que gira — ver `mtgc__nameplate`
                logo abaixo, fora de `__tilt`. Aqui dentro ele só sobrevive para o
                layout completo (medium/large), que nunca aparece virado em campo. */}
            {compact ? null : (
              <div className="mtgc__bar mtgc__title">
                <span className="mtgc__name">{card.name}</span>
                <ManaCost cost={card.manaCost} />
              </div>
            )}

            <div className="mtgc__artwin">
              <CardArt card={card} paint={paint} eager={size === 'large'} semFoto={semFoto} />
            </div>

            {compact ? null : (
              <>
                <div className="mtgc__bar mtgc__type">
                  <span className="mtgc__typeText">{card.typeLine ?? ''}</span>
                  {card.isToken ? <span className="mtgc__tokenTag">FICHA</span> : null}
                  {classeDaColecao(card.setCode) !== null ? (
                    <SimboloDeColecao
                      setCode={card.setCode}
                      raridade={card.rarity}
                      className="mtgc__setSymbol"
                    />
                  ) : (
                    <span className="mtgc__stamp">{setStamp(card)}</span>
                  )}
                </div>

                <div className="mtgc__text">
                  {card.oracleText ? <RulesText text={card.oracleText} /> : null}
                  {/* Criatura baunilha tem a caixa preenchida pelo flavor; caixa
                      vazia na mesa parece carta quebrada. */}
                  {card.flavorText && (spec.showFlavor || !card.oracleText) ? (
                    <>
                      {card.oracleText ? <hr className="mtgc__flavorRule" /> : null}
                      <p className="mtgc__flavor">{card.flavorText}</p>
                    </>
                  ) : null}
                </div>

                <div className="mtgc__foot" />
              </>
            )}
          </div>

          {card.isToken ? <span className="mtgc__fold" aria-hidden="true" /> : null}
          {card.summoningSick ? <span className="mtgc__sickWash" aria-hidden="true" /> : null}

          <StateBadges
            attacking={role === 'attacking'}
            blocking={role === 'blocking'}
            sick={card.summoningSick}
            commander={card.isCommander}
          />

          {counters.length > 0 ? (
            <div className="mtgc__counters">
              {counters.map((badge) => (
                <span
                  key={badge.kind}
                  className={`mtgc__counter mtgc__counter--${badge.tone}`}
                  title={`Marcador ${badge.label}`}
                >
                  <MarcaDoMarcador badge={badge} className="mtgc__counterIcon" />
                  <span className="mtgc__counterCount">{badge.count}</span>
                </span>
              ))}
            </div>
          ) : null}

          {doomed ? <span className="mtgc__doomWash" aria-hidden="true" /> : null}
        </div>

        <span className="mtgc__glow" aria-hidden="true" />
        <span className="mtgc__halo" aria-hidden="true" />
      </div>

      {/* Fora de `__tilt` de propósito: a carta virada gira 90 graus, e um P/T
          deitado obriga a inclinar a cabeça para ler a informação mais
          consultada da mesa. Aqui ele fica horizontal e no rodapé em qualquer
          orientação. Pelo mesmo motivo o NOME sai do giro no modo compacto: é
          a única identificação da carta ali (sem tipo, sem texto de regras),
          e um terreno virado — o estado mais comum em campo, ele paga mana o
          jogo inteiro — ficava de lado e vazando para fora do próprio slot. */}
      {compact ? (
        <div className="mtgc__bar mtgc__title mtgc__nameplate">
          <span className="mtgc__name">{card.name}</span>
          {size === 'micro' ? null : size === 'board' ? (
            // A mesa esconde o custo pago, mas ainda precisa dizer "que cor é
            // essa carta" sem exigir hover — ver `ColorPips`.
            <ColorPips colors={paint.colors} />
          ) : (
            <ManaCost cost={card.manaCost} />
          )}
        </div>
      ) : null}
      {showKeywords ? <KeywordBadges keywords={card.keywords} /> : null}
      {pt !== null ? <PtBox pt={pt} incoming={incoming} doomed={doomed} /> : null}
      {pt === null && card.loyalty !== null ? <EscudoDeLealdade valor={card.loyalty} /> : null}
      {doomed ? (
        <span className="mtgc__doomMark" title="Morre neste combate">
          <SkullIcon />
        </span>
      ) : null}

      {anchor !== null ? <CardDetail card={card} anchor={anchor} /> : null}
    </div>
  )
}

/**
 * Quadro de P/T. Três informações moram aqui e precisam ser lidas de relance:
 * o valor atual, quanto dano já entrou e qual era o valor impresso.
 */
function PtBox({
  pt,
  incoming,
  doomed,
}: {
  pt: PtDisplay
  incoming: number
  doomed: boolean
}): ReactElement {
  const damaged = pt.damage > 0
  const total = Math.min(pt.toughness, pt.damage + incoming)
  const fill = pt.toughness > 0 ? Math.min(100, (total / pt.toughness) * 100) : 100

  return (
    <div className="mtgc__ptbar">
      {pt.printed !== null ? <span className="mtgc__printedPt">{pt.printed}</span> : null}
      <div className="mtgc__pt">
        {total > 0 ? <span className="mtgc__ptDamage" style={{ width: `${fill}%` }} /> : null}
        <span className="mtgc__ptValue">
          <span className={clsx('mtgc__ptNum', pt.powerChanged && 'mtgc__ptNum--mod')}>
            {pt.power}
          </span>
          <span className="mtgc__ptSlash">/</span>
          {damaged ? (
            <span className="mtgc__ptNum mtgc__ptNum--hurt">{Math.max(0, pt.remaining)}</span>
          ) : (
            <span className={clsx('mtgc__ptNum', pt.toughnessChanged && 'mtgc__ptNum--mod')}>
              {pt.toughness}
            </span>
          )}
        </span>
      </div>
      {incoming > 0 ? (
        <span className={clsx('mtgc__incoming', doomed && 'mtgc__incoming--fatal')}>
          −{incoming}
        </span>
      ) : null}
    </div>
  )
}

/**
 * Lealdade atual do planeswalker: o escudo oficial (`ms-loyalty-start`) com o
 * número escrito por cima pelo app, para qualquer valor (a fonte só escreve
 * de 0 a 20, 25 e X). A carta inteira já tem nome acessível; o escudo é mudo.
 */
function EscudoDeLealdade({ valor }: { valor: number }): ReactElement {
  return (
    <div className="mtgc__loyalty" aria-hidden="true">
      <i className="ms ms-loyalty-start mtgc__loyaltyShield" />
      <span className="mtgc__loyaltyValue">{valor}</span>
    </div>
  )
}

function RulesText({ text }: { text: string }): ReactElement {
  const lines = parseRulesText(text)
  return (
    <div className="mtgc__rules">
      {lines.map((runs, lineIndex) => (
        <p className="mtgc__rulesLine" key={lineIndex}>
          <TrechosComSimbolos runs={runs} classeDoLembrete="mtgc__reminder" />
        </p>
      ))}
    </div>
  )
}

function StateBadges({
  attacking,
  blocking,
  sick,
  commander,
}: {
  attacking: boolean
  blocking: boolean
  sick: boolean
  /** CR 903.3 — este objeto é o comandante do dono, em qualquer zona. */
  commander: boolean
}): ReactElement | null {
  if (!attacking && !blocking && !sick && !commander) return null
  return (
    <div className="mtgc__badges">
      {commander ? (
        <span className="mtgc__badge mtgc__badge--commander" title="Comandante">
          <i className="ms ms-commander" aria-hidden="true" />
        </span>
      ) : null}
      {attacking ? (
        <span className="mtgc__badge mtgc__badge--attack" title="Atacando">
          <SwordIcon />
        </span>
      ) : null}
      {blocking ? (
        <span className="mtgc__badge mtgc__badge--block" title="Bloqueando">
          <ShieldIcon />
        </span>
      ) : null}
      {sick ? (
        <span className="mtgc__badge mtgc__badge--sick" title="Enjoo de invocação">
          <HourglassIcon />
        </span>
      ) : null}
    </div>
  )
}

function SwordIcon(): ReactElement {
  return (
    <svg viewBox="0 0 24 24" fill="currentColor" aria-hidden="true" focusable="false">
      <path d="M21.6 2.4h-3.3l-8.2 8.2 3.3 3.3 8.2-8.2V2.4ZM8.9 12.1l-2.6 2.6 3.3 3.3 2.6-2.6-3.3-3.3ZM5.2 15.8 2 19l3 3 3.2-3.2-3-3Z" />
    </svg>
  )
}

function ShieldIcon(): ReactElement {
  return (
    <svg viewBox="0 0 24 24" fill="currentColor" aria-hidden="true" focusable="false">
      <path d="M12 2.2 4.2 5v6.4c0 4.7 3.2 8.6 7.8 10.4 4.6-1.8 7.8-5.7 7.8-10.4V5L12 2.2Zm0 2.3 5.6 2v4.9c0 3.5-2.2 6.5-5.6 8.1V4.5Z" />
    </svg>
  )
}

function SkullIcon(): ReactElement {
  return (
    <svg viewBox="0 0 24 24" fill="currentColor" aria-hidden="true" focusable="false">
      <path d="M12 1.8c-4.9 0-8.4 3.4-8.4 8 0 2.7 1.2 4.8 3.1 6.1v2.6c0 1 .8 1.8 1.8 1.8h.9v-2.4h1.7v2.4h1.8v-2.4h1.7v2.4h.9c1 0 1.8-.8 1.8-1.8v-2.6c1.9-1.3 3.1-3.4 3.1-6.1 0-4.6-3.5-8-8.4-8Zm-3.4 6.6a2 2 0 1 1 0 4 2 2 0 0 1 0-4Zm6.8 0a2 2 0 1 1 0 4 2 2 0 0 1 0-4Zm-3.4 4.9 1.4 2.6h-2.8l1.4-2.6Z" />
    </svg>
  )
}

function HourglassIcon(): ReactElement {
  return (
    <svg viewBox="0 0 24 24" fill="currentColor" aria-hidden="true" focusable="false">
      <path d="M6 2.4h12v2.1h-1.2c0 2.8-1.2 5-3.1 6.1v2.8c1.9 1.1 3.1 3.3 3.1 6.1H18v2.1H6v-2.1h1.2c0-2.8 1.2-5 3.1-6.1v-2.8C8.4 9.5 7.2 7.3 7.2 4.5H6V2.4Zm3.3 2.1c0 2.2 1.1 3.9 2.7 4.7 1.6-.8 2.7-2.5 2.7-4.7H9.3Zm2.7 10.3c-1.6.8-2.7 2.5-2.7 4.7h5.4c0-2.2-1.1-3.9-2.7-4.7Z" />
    </svg>
  )
}

/**
 * A carta impressa aperta a fonte do nome em vez de cortá-lo, e reticências no
 * lugar de metade do nome custam caro num tabuleiro que se lê de relance.
 */
function nameFit(
  name: string | null,
  manaCost: string | null,
  size: CardSize,
): { '--name-fit': string } {
  const symbols = (manaCost?.match(/\{/g) ?? []).length
  // A placa da mesa usa corpo 52% maior que o da mão (0.108 vs 0.071 de
  // `--cw`, em `card.css`), então cabe BEM menos nome ali antes de precisar
  // apertar — o "12" antigo vinha de olhômetro; medido ao vivo no próprio
  // slot (`.mtgc__name`, scrollWidth vs clientWidth), a placa só comporta
  // ~7-8 caracteres no corpo natural antes de estourar, não 12. É essa conta
  // errada, não o piso de `fit`, que fazia "Elite Vanguard" e "Healer's
  // Hawk" caírem no `text-overflow: ellipsis` do CSS mesmo já encolhendo.
  const base = size === 'board' ? 7 : 15
  // Cada pip de custo mede ~0.074cw de largura (ver `--sym` em `card.css`) e o
  // caractere do nome, em corpo natural, mede bem menos que isso — ~2
  // "caracteres" de espaço por pip, não 1. Contando 1 (versão anterior),
  // "Day of Judgment" ({2}{W}{W}, 3 pips) media 12 de orçamento pra 15
  // caracteres e ainda cortava em "…Judgm…" mesmo já encolhido: o desconto
  // era pequeno demais pro tanto de placa que o custo de fato consome.
  const budget = Math.max(size === 'board' ? 6 : 8, base - symbols * 2)
  const length = name?.length ?? 0
  // Piso baixo de propósito: nome inteiro em corpo pequeno se lê; nome cortado
  // em corpo grande não se lê, e "Wall of Blosso…" é assinatura de protótipo.
  const fit = length <= budget ? 1 : Math.max(0.5, budget / length)
  return { '--name-fit': fit.toFixed(3) }
}

/**
 * A faixa de tipo tinha o mesmo problema que o `nameFit` acima resolveu para
 * o nome: "Creature — Bird Soldier" batia no `text-overflow: ellipsis` do
 * CSS e virava "Creature — Bird Sol…". Reticência em rótulo é assinatura de
 * protótipo — mesma régua aplicada à barra de fases em `UI_BAR_SPEC.md`.
 */
function typeFit(typeLine: string | null, isToken: boolean): { '--type-fit': string } {
  const length = typeLine?.length ?? 0
  // Medido ao vivo em jogo: "Creature — Angel" (16) cabe inteiro, "Creature —
  // Bird Soldier" (23) cortava em "…Bird Sol…" — a faixa comporta ~19
  // caracteres no corpo natural antes de estourar. A etiqueta "FICHA" come o
  // espaço de mais uns 6.
  const budget = 19 - (isToken ? 6 : 0)
  const fit = length <= budget ? 1 : Math.max(0.6, budget / length)
  return { '--type-fit': fit.toFixed(3) }
}

function describe(card: CardView, pt: PtDisplay | null): string {
  const parts: string[] = [card.name ?? 'carta']
  if (card.isCommander) parts.push('comandante')
  if (card.manaCost) parts.push(card.manaCost)
  if (card.typeLine) parts.push(card.typeLine)
  if (pt !== null) {
    parts.push(`${pt.power}/${pt.toughness}`)
    if (pt.damage > 0) parts.push(`${pt.damage} de dano marcado`)
  } else if (card.loyalty !== null) {
    parts.push(`lealdade ${card.loyalty}`)
  }
  if (card.tapped) parts.push('virada')
  if (card.summoningSick) parts.push('com enjoo de invocação')
  if (card.attacking !== null) parts.push('atacando')
  if (card.blocking.length > 0) parts.push('bloqueando')
  return parts.join(', ')
}
