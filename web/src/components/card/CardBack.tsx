import { useId } from 'react'
import clsx from 'clsx'
import type { CSSProperties, ReactElement } from 'react'
import type { CardSize } from './cardVisuals'
import { hashString } from '../../design/color'
import { DECK_INK } from '../board/deckInk'
import { CARD_SIZES } from './cardVisuals'
import './cardBack.css'

export interface CardBackProps {
  size?: CardSize
  /** Preenche o contêiner do pai em vez de usar a largura nominal do tamanho. */
  fill?: boolean
  /** Muda de leve o miolo do padrão, para a pilha não parecer fotocópia. */
  seed?: string
  className?: string
  style?: CSSProperties
}

/**
 * Verso da carta: campo marrom-quase-preto, óvalo central em ocre-alaranjado
 * com o wordmark do app, cinco pips de mana em losango e uma placa gravada na
 * base — o mesmo idioma visual do verso clássico de Magic (sem reproduzir o
 * logotipo da Wizards nem a palavra "Deckmaster").
 *
 * É o ÚNICO desenho de verso do app: `board/CardBack.tsx` renderiza a mesma
 * `CardBackFace` daqui dentro do próprio container do slot de mesa, em vez de
 * manter um segundo desenho — dois versos diferentes na mesma tela é o que o
 * dono do projeto rejeitou (26/08/2026).
 *
 * Tudo em SVG inline: o verso é o que aparece quando a rede falha, então ele
 * mesmo não pode depender de imagem externa.
 */
export function CardBack({
  size = 'medium',
  fill = false,
  seed = 'back',
  className,
  style,
}: CardBackProps): ReactElement {
  const vars: CSSProperties & { '--cw-nominal'?: string } = {
    '--cw-nominal': `${CARD_SIZES[size].width}px`,
    ...style,
  }

  return (
    <div
      className={clsx('mtg-back', fill && 'mtg-back--fill', className)}
      style={vars}
      aria-label="Carta virada para baixo"
      role="img"
    >
      <div className="mtg-back__box">
        <CardBackFace seed={seed} />
      </div>
    </div>
  )
}

const CORNERS: ReadonlyArray<readonly [number, number]> = [
  [9, 9],
  [91, 9],
  [9, 131],
  [91, 131],
]

/**
 * Pips na ordem em que o losango os lê: topo, laterais, base. Diamante
 * inteiro subiu (era y 80/93/109.5) pra abrir 1.4 unidade de folga acima da
 * placa da base — com o óvalo maior a placa desceu (ver abaixo) e sem esse
 * ajuste os pips R/G ficavam com a metade de baixo cortada por trás dela.
 */
const PIPS: ReadonlyArray<{ x: number; y: number; color: string; key: string }> = [
  { key: 'W', x: 50, y: 76, color: DECK_INK.White },
  { key: 'U', x: 32, y: 89, color: DECK_INK.Blue },
  { key: 'K', x: 68, y: 89, color: DECK_INK.Black },
  { key: 'R', x: 41, y: 102, color: DECK_INK.Red },
  { key: 'G', x: 59, y: 102, color: DECK_INK.Green },
]

/**
 * O desenho puro, sem o container de dimensionamento — para que
 * `board/CardBack.tsx` possa colocá-lo dentro do próprio slot de mesa, que
 * dimensiona por outro caminho (encaixe no quadro do tapete ou no slot da
 * mão), sem duplicar uma única linha do desenho.
 */
export function CardBackFace({ seed }: { seed: string }): ReactElement {
  const gradientId = useId()
  const hash = hashString(seed)
  // Variação mínima de carta pra carta — a pilha não pode parecer fotocópia,
  // mas também não pode parecer torta: por isso o jitter é de poucos graus.
  const jitter = (hash % 7) - 3
  const shimmer = 0.75 + ((hash >> 5) % 20) / 100

  const fieldId = `${gradientId}-field`
  const ovalId = `${gradientId}-oval`
  const rimId = `${gradientId}-rim`
  const plateId = `${gradientId}-plate`
  const shineId = `${gradientId}-shine`

  return (
    <svg viewBox="0 0 100 140" preserveAspectRatio="xMidYMid meet" aria-hidden="true" focusable="false">
      <defs>
        <radialGradient id={fieldId} cx="0.5" cy="0.24" r="0.95">
          <stop offset="0%" stopColor="#3c2a1c" />
          <stop offset="48%" stopColor="#1c130d" />
          <stop offset="100%" stopColor="#040302" />
        </radialGradient>
        <radialGradient id={ovalId} cx="0.4" cy="0.28" r="0.9">
          <stop offset="0%" stopColor="#f3bb68" />
          <stop offset="38%" stopColor="#cb7f28" />
          <stop offset="72%" stopColor="#8a4c14" />
          <stop offset="100%" stopColor="#48230a" />
        </radialGradient>
        <linearGradient id={rimId} x1="0" y1="0" x2="0.25" y2="1">
          <stop offset="0%" stopColor="#ffe7ac" />
          <stop offset="45%" stopColor="#c88a3d" />
          <stop offset="100%" stopColor="#5c3510" />
        </linearGradient>
        <linearGradient id={plateId} x1="0" y1="0" x2="0" y2="1">
          <stop offset="0%" stopColor="#2a2018" />
          <stop offset="100%" stopColor="#0d0906" />
        </linearGradient>
        <radialGradient id={shineId} cx="0.5" cy="0.5" r="0.5">
          <stop offset="0%" stopColor="#fff3d6" stopOpacity={shimmer} />
          <stop offset="60%" stopColor="#c99a4e" stopOpacity="0.28" />
          <stop offset="100%" stopColor="#5c3510" stopOpacity="0" />
        </radialGradient>
        {PIPS.map((pip) => (
          <radialGradient key={pip.key} id={`${gradientId}-pip-${pip.key}`} cx="0.35" cy="0.3" r="0.85">
            <stop offset="0%" stopColor={`color-mix(in srgb, ${pip.color} 55%, #fff)`} />
            <stop offset="55%" stopColor={pip.color} />
            <stop offset="100%" stopColor={`color-mix(in srgb, ${pip.color} 75%, #000)`} />
          </radialGradient>
        ))}
      </defs>

      {/* Campo: cantos arredondados, marrom quase preto. */}
      <rect x="0" y="0" width="100" height="140" rx="7" fill={`url(#${fieldId})`} />
      <rect
        x="1.4"
        y="1.4"
        width="97.2"
        height="137.2"
        rx="6"
        fill="none"
        stroke="rgba(255, 235, 200, 0.14)"
        strokeWidth="0.7"
      />

      {/* Rebites nos quatro cantos do campo. */}
      {CORNERS.map(([cx, cy]) => (
        <g key={`${cx}-${cy}`}>
          <circle cx={cx} cy={cy} r="2.1" fill={`url(#${rimId})`} />
          <circle cx={cx} cy={cy} r="2.1" fill="none" stroke="rgba(0,0,0,0.5)" strokeWidth="0.4" />
          <circle cx={cx - 0.5} cy={cy - 0.5} r="0.6" fill="rgba(255,244,220,0.65)" />
        </g>
      ))}

      {/*
        Óvalo central: aro claro por fora, miolo ocre-alaranjado por dentro.
        Medido contra referência real (Arena, `docs/bar/arena-*-board.png`):
        o óvalo de um verso de Magic ocupa ~88% da largura da carta e é bem
        mais REDONDO que a carta em si (razão altura/largura do óvalo ~1.14,
        contra ~1.4 da carta inteira) — a versão anterior (rx 32.6, ry 44.4,
        razão 1.36) tinha a MESMA proporção alongada da carta, o que lia como
        um ovo espremido dentro de uma moldura escura grande demais. O aro
        também encolheu de proporção (~8% do raio pra ~4%): mais fino, menos
        "moldura grossa" disputando atenção com as cartas de verdade na mesa.

        Tudo dentro de `.mtg-back__ornament` (aro, miolo, brilho, wordmark,
        pips, placa) é UM grupo com `transform-origin` no centro do óvalo —
        `cardBack.css` encolhe esse grupo inteiro quando o container (o
        `.mtg-back-slot` de fora) é estreito o bastante pra ser leque de mão
        (~40-60px), sem duplicar gradiente nem desenhar um segundo verso. O
        óvalo quase encosta na borda da carta de propósito: numa mão em leque
        cada carta mostra só uma fatia, e fatiar uma elipse enorme sempre dá
        crescente — sem contorno de carta nenhum, só curva. Encolher o óvalo
        ali sobra MARGEM ESCURA com moldura em volta (ver `--rim` abaixo), que
        é reto e lê como aresta de carta mesmo num recorte fino.
      */}
      <g className="mtg-back__ornament" style={{ transformOrigin: '50px 76px' }}>
        <ellipse cx="50" cy="76" rx="43" ry="52" fill={`url(#${rimId})`} />
        <ellipse
          cx="50"
          cy="76"
          rx="41.2"
          ry="50.1"
          fill={`url(#${ovalId})`}
          stroke="rgba(0,0,0,0.4)"
          strokeWidth="0.6"
        />
        <ellipse
          cx="50"
          cy="76"
          rx="41.2"
          ry="50.1"
          fill="none"
          stroke="rgba(255,236,200,0.4)"
          strokeWidth="0.5"
        />
        <ellipse
          className="mtg-back__shine"
          cx="40"
          cy="44"
          rx="22"
          ry="15"
          fill={`url(#${shineId})`}
        />

        {/* Wordmark do app, duas linhas — identidade própria, não a da Wizards.
            Some no recorte de leque (ver `.mtg-back__crest` abaixo): serifa
            fina de 10-15 unidades de SVG vira mancha cinza bem antes de virar
            letra legível numa carta de 40-50px inteira. */}
        <g className="mtg-back__wordmark">
          <text
            x="50"
            y="44"
            textAnchor="middle"
            fontFamily="Georgia, 'Palatino Linotype', 'Iowan Old Style', serif"
            fontWeight="700"
            fontSize="15"
            letterSpacing="0.6"
            fill="#2c1608"
          >
            MTG
          </text>
          <text
            x="50"
            y="55.5"
            textAnchor="middle"
            fontFamily="Georgia, 'Palatino Linotype', 'Iowan Old Style', serif"
            fontWeight="700"
            fontSize="10.5"
            letterSpacing="3.8"
            fill="#3a2410"
          >
            PRO
          </text>
          <line
            x1="30"
            y1="60.5"
            x2="70"
            y2="60.5"
            stroke="rgba(44, 22, 8, 0.55)"
            strokeWidth="0.6"
          />
        </g>

        {/*
          Medalhão central — losango com contorno grosso, atrás dos cinco
          pips. Sempre desenhado na carta GRANDE (dimensionado pra envolver a
          silhueta em diamante que os próprios cinco pips já formam —
          bounding box medida: x 24-76, y 68-110 — e lê como plaqueta gravada
          por trás do losango de mana, quase coberta pelos pips e pela
          placa). No recorte de leque (`cardBack.css`, `@container
          max-width: 90px`) ele SOME — decisão trocada em 27/08/2026, ver
          `.mtg-back__pips` logo abaixo pro motivo. */}
        <g className="mtg-back__medallion">
          <rect
            x="31"
            y="70"
            width="38"
            height="38"
            transform="rotate(45 50 89)"
            fill="#1a0f07"
            stroke="#f7d294"
            strokeWidth="2.8"
          />
          <circle cx="40" cy="76" r="2.6" fill="rgba(255, 244, 220, 0.6)" />
        </g>

        {/*
          Cinco pips de mana em losango, por cima do medalhão.

          Até 27/08/2026 este grupo inteiro SUMIA no recorte de leque, e um
          juiz cego comparou o verso do leque contra o verso da pilha do DECK
          e leu DOIS objetos: a pilha mostrava as cinco bolinhas coloridas, o
          leque mostrava só o losango escuro por baixo — nenhuma forma em
          comum, porque a ÚNICA coisa colorida e reconhecível do verso
          (os pips) nunca sobrevivia à miniatura.

          Trocado: agora é o losango que some no leque (`.mtg-back__medallion`
          via `display: none`, `cardBack.css`), e os pips ficam — ampliados
          por um `transform: scale()` que `cardBack.css` aplica só a este
          grupo dentro do container estreito, maior que o encolhimento geral
          de `.mtg-back__ornament`. Por isso o `rotate` do jitter (cosmético,
          não precisa sobreviver ao recorte) foi pro `<g>` INTERNO: a
          propriedade CSS `transform` substitui por inteiro o atributo de
          apresentação `transform` do MESMO elemento (não compõe com ele), e
          se os dois tivessem coincidido no `.mtg-back__pips` o `scale()` do
          leque teria apagado o `rotate()` da carta grande. Com o rotate no
          filho, o `scale()` do pai e o `rotate()` do filho compõem sem
          conflito nas duas escalas. */}
        <g className="mtg-back__pips">
          <g transform={`rotate(${jitter} 50 90)`}>
            {PIPS.map((pip) => (
              <g key={pip.key}>
                <circle cx={pip.x} cy={pip.y} r="7.6" fill="rgba(10, 6, 3, 0.55)" />
                <circle cx={pip.x} cy={pip.y} r="6.9" fill={`url(#${gradientId}-pip-${pip.key})`} />
                <circle
                  cx={pip.x}
                  cy={pip.y}
                  r="6.9"
                  fill="none"
                  stroke="rgba(0,0,0,0.5)"
                  strokeWidth="0.5"
                />
                <circle cx={pip.x - 1.8} cy={pip.y - 2} r="1.6" fill="rgba(255,255,255,0.55)" />
              </g>
            ))}
          </g>
        </g>

        {/* Placa gravada na base do óvalo. Some no recorte de leque — texto
            de 6 unidades de fonte é ilegível bem antes disso. */}
        <g className="mtg-back__plate">
          <rect x="20" y="111" width="60" height="12" rx="2.3" fill={`url(#${plateId})`} />
          <rect
            x="20"
            y="111"
            width="60"
            height="12"
            rx="2.3"
            fill="none"
            stroke="rgba(255,230,180,0.22)"
            strokeWidth="0.5"
          />
          <text
            x="50"
            y="119.4"
            textAnchor="middle"
            fontFamily="Georgia, 'Palatino Linotype', serif"
            fontWeight="600"
            fontSize="6"
            letterSpacing="1.5"
            fill="#c9a869"
          >
            MTGPRO
          </text>
        </g>
      </g>
    </svg>
  )
}
