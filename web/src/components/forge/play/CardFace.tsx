/**
 * A carta em jogo, de verdade: a imagem impressa do Scryfall (`card/cardImage.ts`)
 * com as camadas de jogo — virada, P/T quando modificado, dano marcado,
 * contadores, enjoo de invocação, realce de "jogável" — desenhadas por cima,
 * como o Forge desktop faz (`CardPanel.java`).
 *
 * Compartilhado por CAMPO (`CardPanel.tsx`) e MÃO (`Hand.tsx`, import
 * cruzado de propósito — as duas telas precisam da MESMA lógica de imagem +
 * camadas, e duplicá-la seria a mesma regra escrita duas vezes) e pelos
 * painéis que mostram carta (`CardPicturePanel`, `StackPanel`, `LogPanel`).
 * Mora em `forge/play/` porque `CardPanel` é o consumidor mais completo
 * (todas as camadas fazem sentido ali); os demais usam um subconjunto que já
 * é `null`/vazio nos campos que não se aplicam à zona deles.
 *
 * Enquanto a URL não resolve (`useCardImageUrl`, ainda em lote), OU a imagem
 * ainda não baixou, OU a URL não tem a forma de CDN de carta do Scryfall
 * (arte local, ou o último recurso por nome exato — ver `cardImage.ts`), o
 * fallback é a carta MONTADA de sempre (`card/Card.tsx`, que também decide o
 * verso quando a carta está oculta) — nunca há buraco. Assim que a imagem
 * termina de baixar, ela assume e o fallback desmonta.
 *
 * O hover-zoom (`CardDetail`, o popup que `Card.tsx` abre sozinho) migra pra
 * cá: o fallback interno recebe `detailOnHover={false}` sempre, porque dois
 * gatilhos de popup no mesmo ponteiro (o de `Card` por dentro e um daqui por
 * fora) abririam dois popups ao mesmo tempo. Este componente é o único dono
 * do hover-zoom agora, em qualquer dos dois estados (fallback ou imagem).
 */
import { memo, useEffect, useRef, useState } from 'react'
import type { CSSProperties, KeyboardEvent, PointerEvent, ReactElement } from 'react'
import clsx from 'clsx'
import type { CardView } from '../../../types/protocol'
import { Card } from '../../card/Card'
import { CardDetail } from '../../card/CardDetail'
import { useCardImageUrl } from '../../card/cardImage'
import { counterBadges, ptDisplay } from '../../card/cardVisuals'
import type { CardSize, PtDisplay } from '../../card/cardVisuals'
import './play.css'

type ImgState = 'loading' | 'ready' | 'failed'

/**
 * Sobrevive à desmontagem: uma carta que sai e volta pra tela (reflow do
 * empacotador, troca de aba) não deve recomeçar o carregamento do zero.
 * Cache próprio, não o de `card/CardArt.tsx` — aquele é privado ao módulo
 * dele e guarda outra URL (a arte recortada, não a carta inteira).
 */
const RESOLVED = new Map<string, ImgState>()

function initialState(url: string | null): ImgState {
  if (url === null) return 'failed'
  return RESOLVED.get(url) ?? 'loading'
}

export interface CardFaceProps {
  card: CardView
  size: CardSize
  /** Preenche o contêiner do pai em vez da largura nominal do tamanho — mesmo contrato de `Card`. */
  fill?: boolean
  /** Painel de zoom ao passar o mouse (`CardDetail`). Mesmo contrato de
   *  `Card`; desligue em telas que já têm outro hover cuidando disso (a mão
   *  alimenta os painéis do dock via `onFocus`, não este popup). */
  detailOnHover?: boolean
  className?: string
  style?: CSSProperties
  interactive?: boolean
  onSelect?: () => void
}

/**
 * `React.memo` com o comparador PADRÃO (raso), de propósito — é o caso
 * crítico do defeito medido (uma instância por carta, custo de estilo alto,
 * até dezenas na mesa ao mesmo tempo). Um comparador próprio faria igualdade
 * PROFUNDA de `card` para compensar props instáveis, e isso é a armadilha:
 * comparar campo a campo custa tanto quanto o hover que se quer evitar —
 * escala com o tamanho de `CardView`, por carta, a cada quadro.
 *
 * O que faz a comparação rasa bastar é a REFERÊNCIA de `card` já vir estável:
 * `matchState.ts::stableCard` devolve o mesmo objeto de quadro em quadro
 * enquanto o conteúdo da carta não muda, então "carta igual" e "mesma
 * referência" já são a mesma pergunta antes de chegar aqui. O único prop de
 * objeto além de `card` é `style`; `CardPanel.tsx` memoiza esse valor por
 * `rect.w`, então também chega estável. O resto (`size`, `fill`,
 * `detailOnHover`, `className`, `interactive`) são primitivos — comparação
 * por valor já é o que `Object.is` faz.
 */
export const CardFace = memo(function CardFace({
  card,
  size,
  fill = false,
  detailOnHover = true,
  className,
  style,
  interactive = false,
  onSelect,
}: CardFaceProps): ReactElement {
  const imageUrl = useCardImageUrl(card)
  const [state, setState] = useState<ImgState>(() => initialState(imageUrl))
  const imgRef = useRef<HTMLImageElement | null>(null)
  const rootRef = useRef<HTMLDivElement | null>(null)
  const [anchor, setAnchor] = useState<DOMRect | null>(null)

  useEffect(() => {
    setState(initialState(imageUrl))
  }, [imageUrl])

  // Imagem servida do cache do browser termina antes de o React ligar o
  // `onLoad` — mesma checagem de `card/CardArt.tsx`; sem ela a carta ficaria
  // presa no fallback pra sempre mesmo já tendo a imagem pronta.
  useEffect(() => {
    if (imageUrl === null) return
    const img = imgRef.current
    if (img !== null && img.complete && img.naturalWidth > 0) {
      RESOLVED.set(imageUrl, 'ready')
      setState('ready')
    }
  }, [imageUrl])

  // Carta oculta: `Card` já resolve pra `CardBack` sozinha (`card/Card.tsx`,
  // `hidden = !revealed || card.faceDown || card.name === null`) e não liga
  // nenhum dos dois hovers (zoom nem clique) nesse caminho. Delegar 100% a
  // ela aqui, ANTES de qualquer camada de imagem/overlay, é o que preserva
  // esse comportamento sem reescrevê-lo — `artKey`/`name` já chegam `null`
  // do motor pra objeto oculto (`artLookup.ts`), então `imageUrl` acima já
  // teria vindo `null` mesmo sem este atalho; o atalho existe pelo hover, não
  // pela imagem.
  if (card.faceDown || card.name === null) {
    return (
      <Card
        card={card}
        size={size}
        fill={fill}
        detailOnHover={detailOnHover}
        className={className}
        style={style}
        interactive={interactive}
        onSelect={onSelect}
      />
    )
  }

  const ready = state === 'ready'
  const pt = ptDisplay(card)
  const counters = counterBadges(card)
  // A imagem já mostra o P/T impresso — repetir o que ela já diz é ruído.
  // Só aparece distintivo quando o valor atual difere do impresso, ou há
  // dano marcado (que a imagem nunca mostra, impressa ou não).
  const showPt = pt !== null && (pt.powerChanged || pt.toughnessChanged || pt.damage > 0)
  const clickable = interactive || onSelect !== undefined
  const showDetail = detailOnHover && size !== 'large'

  function handleKeyDown(event: KeyboardEvent<HTMLDivElement>): void {
    if (onSelect === undefined) return
    if (event.key !== 'Enter' && event.key !== ' ') return
    event.preventDefault()
    onSelect()
  }

  function openDetail(event: PointerEvent<HTMLDivElement>): void {
    if (!showDetail || event.pointerType === 'touch') return
    setAnchor(rootRef.current?.getBoundingClientRect() ?? null)
  }

  function closeDetail(): void {
    setAnchor(null)
  }

  return (
    <div
      ref={rootRef}
      className={clsx(
        'forgeCardFace',
        fill && 'forgeCardFace--fill',
        card.tapped && 'forgeCardFace--tapped',
        clickable && 'forgeCardFace--interactive',
        className,
      )}
      style={style}
      role={clickable ? 'button' : 'img'}
      tabIndex={clickable ? 0 : undefined}
      aria-label={describeCardFace(card, pt)}
      onClick={onSelect}
      onKeyDown={handleKeyDown}
      onPointerEnter={openDetail}
      onPointerLeave={closeDetail}
    >
      {!ready ? (
        <div className="forgeCardFace__fallback" aria-hidden="true">
          <Card card={card} size={size} fill detailOnHover={false} />
        </div>
      ) : null}

      {imageUrl !== null ? (
        <div className="forgeCardFace__tilt">
          <img
            ref={imgRef}
            className={clsx('forgeCardFace__img', ready && 'forgeCardFace__img--ready')}
            src={imageUrl}
            alt=""
            aria-hidden="true"
            loading="lazy"
            decoding="async"
            draggable={false}
            onLoad={() => {
              RESOLVED.set(imageUrl, 'ready')
              setState('ready')
            }}
            onError={() => {
              RESOLVED.set(imageUrl, 'failed')
              setState('failed')
            }}
          />
        </div>
      ) : null}

      {ready && card.summoningSick ? (
        <span className="forgeCardFace__sickWash" aria-hidden="true" />
      ) : null}

      {ready && counters.length > 0 ? (
        <div className="forgeCardFace__counters" aria-hidden="true">
          {counters.map((badge) => (
            <span
              key={`${badge.label}-${badge.tone}`}
              className={`forgeCardFace__counter forgeCardFace__counter--${badge.tone}`}
            >
              {badge.label} {badge.count}
            </span>
          ))}
        </div>
      ) : null}

      {ready && showPt && pt !== null ? (
        <div className="forgeCardFace__pt" aria-hidden="true">
          <span className={clsx(pt.powerChanged && 'forgeCardFace__pt--mod')}>{pt.power}</span>
          <span>/</span>
          {pt.damage > 0 ? (
            <span className="forgeCardFace__pt--hurt">{Math.max(0, pt.remaining)}</span>
          ) : (
            <span className={clsx(pt.toughnessChanged && 'forgeCardFace__pt--mod')}>{pt.toughness}</span>
          )}
        </div>
      ) : null}

      {anchor !== null ? <CardDetail card={card} anchor={anchor} /> : null}
    </div>
  )
})

/**
 * Rótulo acessível da carta. Réplica compacta de `describe()` em
 * `card/Card.tsx` (não exportada de lá, e este componente não pode editar
 * aquele arquivo) — mesmo conteúdo, texto próprio.
 */
function describeCardFace(card: CardView, pt: PtDisplay | null): string {
  const parts: string[] = [card.name ?? 'carta']
  if (card.isCommander) parts.push('comandante')
  if (card.manaCost) parts.push(card.manaCost)
  if (card.typeLine) parts.push(card.typeLine)
  if (pt !== null) {
    parts.push(`${pt.power}/${pt.toughness}`)
    if (pt.damage > 0) parts.push(`${pt.damage} de dano marcado`)
  }
  if (card.tapped) parts.push('virada')
  if (card.summoningSick) parts.push('com enjoo de invocação')
  if (card.attacking !== null) parts.push('atacando')
  if (card.blocking.length > 0) parts.push('bloqueando')
  return parts.join(', ')
}
