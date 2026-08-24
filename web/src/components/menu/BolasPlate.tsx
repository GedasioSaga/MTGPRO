import { useEffect, useId, useRef, useState } from 'react'
import type { CSSProperties, ReactElement } from 'react'
import { MATERIAL_STONE } from '../../design/materials'
import { SLOT_MENU, resolverArteLocal, urlDaArteLocal } from '../../net/arteLocal'

/**
 * O herói da tela: Nicol Bolas COMPOSTO no quadro, não esticado sobre ele.
 *
 * Mesmo padrão de `card/CardArt.tsx`: o SVG procedural é desenhado SEMPRE e a
 * foto do Scryfall entra por cima quando (e se) chegar. Nenhuma falha de rede
 * produz caixa vazia — e aqui o fallback precisa ficar bom sozinho, não só "não
 * quebrado", porque ele é a tela inteira.
 *
 * A diferença que manda em tudo: a foto NÃO cobre 1920. O teto do CDN é 745px
 * de largura, e esticar 745 por 1920 é ampliar 2,6x — foi daí que veio a
 * maciez. Aqui a arte é elemento FOCAL perto do tamanho nativo, dissolvida nas
 * bordas, e quem carrega o resto da largura é o campo desenhado: céu, horizonte
 * de brasa que continua para fora da foto, estratos e feixes. É como Arena e
 * MTGO montam a tela inicial, e é a única saída que não depende de um arquivo
 * maior que não existe.
 *
 * Três diferenças deliberadas em relação à carta:
 *   - sem shimmer: uma varredura de 1920px rouba o olho e transforma "está
 *     carregando" em "está quebrado";
 *   - sem sorteio: existe UMA instância desta arte, então ela é composta, não
 *     gerada por semente;
 *   - o desenho e a foto são a MESMA figura em dois materiais, então só um dos
 *     dois está em cena: quando a foto chega, o desenho sai por crossfade.
 */

type ArtState = 'loading' | 'ready' | 'failed'

/**
 * A impressão, com as medidas dos bytes reais — não do que o Scryfall promete.
 *
 * PS19 207 (Adam Paquette) contra as outras quatro do Bolas:
 *   - é a MAIOR do catálogo em área útil: 745x465 contra os 633x397 da WAR 207
 *     que estava aqui antes, 18% a mais em cada aresta e 38% a mais em área;
 *   - é SILHUETA. WAR 207 é escama de armadura e filamento de plasma, detalhe
 *     de alta frequência que vira borrão ao ser ampliado; massa preta contra
 *     campo de brasa não tem frequência alta para perder. A mesma ampliação
 *     custa quase nada aqui e custava tudo lá;
 *   - a paleta É a da tela: índigo de corpo, âmbar de brasa, e os olhos acesos
 *     no lugar exato onde o bloom, o flash e o rastro já apontavam;
 *   - o terço esquerdo já está na sombra antes de a cunha encostar, que é o que
 *     a coluna do menu exige;
 *   - WAR 207 ainda trazia a moldura arredondada do escaneamento nas quinas —
 *     invisível sob `cover`, óbvia num elemento focal.
 *
 * SLD 1246 foi descartada por ser bico-de-pena monocromático: sem âmbar, a
 * escada de luminância da tela perde o degrau L4 inteiro.
 *
 * `eyeX`/`eyeY` são o centro do par de olhos MEDIDO nos bytes (dois blobs acima
 * de 225 de luma, em 344,67 e 402,66), não estimado de olho.
 */
type ArteDaPlaca = {
  print: string
  url: string
  width: number
  height: number
  eyeX: number
  eyeY: number
}

/**
 * A arte que sempre existe: o recorte que o Scryfall serve, de graça e sem
 * configuração nenhuma.
 *
 * É a pintura do Raymond Swanland (War of the Spark), e não a do Adam Paquette
 * da impressão PS19 — as duas são "Nicol Bolas, Dragon-God" e são quadros
 * DIFERENTES. A do Paquette é paisagem larga de cidade, e num quadro 16:9
 * ancorado pelo olho ela vira silhueta escura sem assunto. A do Swanland é
 * figura frontal e centrada, que é o que esta composição pede.
 */
const ART_REDE: ArteDaPlaca = {
  print: 'Nicol Bolas, Dragon-God',
  url: 'https://cards.scryfall.io/art_crop/front/9/8/98b68dea-a7be-4f99-8a50-4c8cf0e0f7a9.jpg',
  width: 633,
  height: 397,
  eyeX: 0.5,
  eyeY: 0.183,
}

/**
 * A arte larga, quando o usuário largou a pintura em `data/art/`.
 *
 * **960x540, que é 16:9 exato** — a mesma proporção da placa. É a diferença que
 * mais rende aqui, e não é sobre resolução: o `art_crop` do card tem 1,60:1, e
 * cobrir 16:9 com ele obriga a ampliar até a largura fechar, jogando fora topo
 * e base. Com a arte já em 16:9 nada é jogado fora, e a mesma ampliação cobre
 * mais tela com o mesmo pixel.
 *
 * A banda sai da pintura de 960x1200 em `y=144..684`, centrada no mesmo ponto
 * que a janela do card ocupava (`y=176..652`, achada por correlação cruzada
 * normalizada contra o `art_crop` da WAR, casamento 1,009). É por isso que ela
 * mostra a envergadura inteira, que o recorte do card cortava nas duas bordas.
 *
 * `eyeY` sobe de 0,183 para 0,228 porque a banda começa mais abaixo na pintura:
 * a mesma cabeça cai mais para o meio de um quadro mais curto. Medido em 34
 * pixels acima de 241 de luma na faixa da cabeça — não estimado.
 */
const ART_LOCAL: ArteDaPlaca = {
  ...ART_REDE,
  url: urlDaArteLocal(SLOT_MENU),
  width: 960,
  height: 540,
  eyeX: 0.496,
  eyeY: 0.228,
}

/**
 * Teto de ampliação da foto.
 *
 * 1,73x contra os 2,58x que `cover` a 1920 exigia — e contra os 3,03x que a
 * impressão anterior, menor, exigia. É o número que separa "pintura" de
 * "borrão": acima de ~1,8x a pincelada do Scryfall vira papa mesmo em silhueta.
 * Em 1920x1080 a arte fica com 1281px de largura e sobra um terço do quadro
 * para o campo desenhado, que é a proporção que Arena usa.
 */
const MAX_UPSCALE = 1.73

/**
 * Onde a cabeça do dragão cai na VIEWPORT, em fração.
 *
 * Agora é escolha de composição, não conta derivada de `cover` — e é por isso
 * que o valor antigo podia estar errado sem ninguém notar: o comentário
 * afirmava `art_crop` de 626x457 e derivava daí, quando a impressão em uso
 * media 633x397. A foto passou a ser ANCORADA pelo olho dela (`ART.eyeX/Y`)
 * neste ponto, então nenhuma dimensão de arquivo entra na conta e trocar de
 * impressão não desalinha nada.
 *
 * 0,22 na vertical põe o topo da arte em ~11% e a base em ~85% da altura:
 * sobra céu desenhado em cima e chão desenhado embaixo, e nada encosta no
 * rodapé. Na horizontal 0,5 preserva a simetria da própria pintura, que é
 * frontal e centrada.
 *
 * Uma coordenada só alimenta cinco coisas: o bloom que respira, os olhos do
 * fallback, a origem do push-in, o centro do flash e o alvo do rastro. É o que
 * faz a luz-chave do desenho cair exatamente onde a luz-chave da foto cai — e
 * por isso a cena não muda de assunto quando a rede volta.
 *
 * O CSS NÃO repete estes números: `MenuScreen` os escreve em `--menu-eye-fx` /
 * `--menu-eye-fy` e `menu.css` deriva o resto. Fonte única, sem espelho.
 */
export const EYE_FOCUS_X = 0.5
export const EYE_FOCUS_Y = 0.22

/** O desfecho por URL sobrevive à desmontagem; os bytes ficam com o browser. */
const RESOLVED = new Map<string, ArtState>()

function initialState(url: string | null): ArtState {
  if (url === null) return 'failed'
  return RESOLVED.get(url) ?? 'loading'
}

/** O quadro do desenho. `slice` casa 1:1 com o plano em 16:9. */
const VIEW_W = 192
const VIEW_H = 108

/*
 * A FIGURA, em segmentos retos.
 *
 * Reta, e não curva de Bézier, por medida: num viewBox de 192 unidades esticado
 * para 1920px cada unidade vale dez pixels, e curva macia nessa escala não vira
 * dragão — vira balão. Aresta reta lê como coisa TALHADA em qualquer tamanho, e
 * é o mesmo vocabulário da pedra dos estratos e do metal da chapa.
 *
 * A massa é crânio, mandíbula e ombros; os chifres saem em caminho próprio e
 * SANGRAM para fora do quadro, que é o que diz "maior que a tela" — e é também
 * o que a PS19 faz com os dela, então desenho e foto contam a mesma história.
 */
const SILHOUETTE =
  'M 40,112 L 52,76 L 64,64 L 70,46 L 60,38 L 72,32 L 69,22 ' +
  'L 82,16 L 96,12 L 112,15 L 119,25 L 114,34 L 125,42 ' +
  'L 137,60 L 153,74 L 169,88 L 186,112 Z'

/*
 * Chifres a ~4% de valor acima do céu ao redor. Quase iguais ao fundo, eles leem
 * como ARESTA da mesma massa; um tom acima e viriam à frente como forma barata
 * colada na cabeça.
 *
 * O tom subiu junto com o rebaixamento do céu: contra o #101528 antigo, #171a35
 * era a tal margem de 4%; contra o céu novo virou empate e os chifres sumiram.
 * A regra é a distância, não o valor.
 */
const HORN_LEFT = 'M 82,16 L 58,-6 L 74,9 L 90,13 Z'
const HORN_RIGHT = 'M 110,15 L 138,-8 L 124,9 L 106,13 Z'
const HORN_FILL = '#1d2142'

/** Filete de luz na aresta superior-esquerda: é ele que faz a massa preta ler
 *  como sólido, e não como buraco recortado no céu. */
const RIM = 'M 52,76 L 64,64 L 70,46 L 60,38 L 72,32 L 69,22 L 82,16 L 96,12'

/**
 * Meia-distância entre os olhos e a diferença de altura entre eles.
 *
 * Raio e altura DIFERENTES de propósito: dois pontos idênticos leem como
 * máquina; dois levemente diferentes leem como rosto de três-quartos. O par
 * nasce de `EYE_FOCUS`, então o desenho não pode desalinhar da foto.
 */
const EYE_SPREAD = 6
const EYE_TILT = 0.6
const EYES: readonly { cx: number; cy: number; r: number }[] = [
  { cx: EYE_FOCUS_X * VIEW_W - EYE_SPREAD, cy: EYE_FOCUS_Y * VIEW_H + EYE_TILT, r: 1.05 },
  { cx: EYE_FOCUS_X * VIEW_W + EYE_SPREAD, cy: EYE_FOCUS_Y * VIEW_H - EYE_TILT, r: 0.85 },
]

/**
 * Raio do halo de cada olho, em unidades do viewBox.
 *
 * 3,2 e não 4,5: a 4,5 os dois halos se sobrepunham no meio e o par virava UMA
 * mancha oval acesa — rosto de lanterna, não dragão. Separados, voltam a ler
 * como dois olhos. Só o fallback vê isto; sob a foto a figura desenhada está em
 * opacidade zero.
 */
const EYE_HALO = 3.2

/**
 * Altura do horizonte de brasa, em unidades do viewBox.
 *
 * Não é gosto: com a arte ancorada em `EYE_FOCUS_Y`, a faixa em chamas da PS19
 * (72% da altura da pintura) cai em 64% da viewport. 68 de 108 são 63%. O
 * horizonte desenhado CONTINUA o horizonte pintado em vez de cruzá-lo, e é
 * essa continuidade que faz a foto parar de ler como retângulo colado.
 */
const HORIZON_Y = 68

/**
 * Estratos de pedra, desenhados em espaço de 1920x1080 e reduzidos por 10.
 *
 * `baseFrequency` de `mat-stone` está em ciclos por unidade de usuário. No
 * viewBox de 192 unidades o veio renderia dois ciclos e meio na tela inteira —
 * uma mancha clara, não pedra. Só neste espaço a frequência assada em
 * `tokens.ts` volta a valer o que foi calibrada para valer.
 *
 * Os três valores desceram junto com o céu. Enquanto a foto esticada cobria o
 * quadro inteiro, ninguém via a crista do primeiro estrato; agora ela nasce logo
 * abaixo da base da arte, e nos tons antigos aparecia como uma prateleira
 * ILUMINADA cruzando a tela — chão só recua se for mais escuro que o ar.
 */
const STRATA_SCALE = 0.1
const STRATA: readonly { d: string; fill: string }[] = [
  {
    d: 'M -40,880 C 300,846 700,868 1080,832 C 1440,800 1720,824 1960,800 L 1960,1120 L -40,1120 Z',
    fill: '#0b0e15',
  },
  {
    d: 'M -40,948 C 260,922 620,946 1000,916 C 1400,884 1700,908 1960,884 L 1960,1120 L -40,1120 Z',
    fill: '#080a10',
  },
  {
    d: 'M -40,1012 C 340,992 760,1014 1180,988 C 1520,966 1760,982 1960,968 L 1960,1120 L -40,1120 Z',
    fill: '#05060a',
  },
]

/**
 * Feixes volumétricos nascendo NO horizonte de brasa e descendo para a
 * esquerda. Antes partiam de 54, meio quadro acima da luz que deveria estar
 * emitindo-os.
 *
 * Deitados mais para a esquerda também: a figura ocupa de 40 para a direita na
 * base do quadro, então feixe que terminava em x=74 era barra chapada pintada
 * no peito do dragão. Aqui eles atravessam o ar aberto — que é onde raio de luz
 * volumétrica é visível de verdade, porque é lá que existe poeira e não massa
 * sólida.
 */
const BEAMS: readonly string[] = [
  'M 80,64 L 87,64 L 16,112 L -4,112 Z',
  'M 92,67 L 97,67 L 44,112 L 26,112 Z',
  'M 72,62 L 76,62 L -18,112 L -36,112 Z',
]

export function BolasPlate(): ReactElement {
  // Começa pela arte da rede, que sempre existe, e troca pela local só depois
  // de confirmar que ela está lá. O contrário — começar pela local — daria um
  // quadro vazio na primeira pintura em toda máquina que não tem o arquivo,
  // que é o caso padrão.
  const [art, setArt] = useState<ArteDaPlaca>(ART_REDE)
  const url = art.url
  const [state, setState] = useState<ArtState>(() => initialState(url))
  const imgRef = useRef<HTMLImageElement | null>(null)
  const ids = useId()

  useEffect(() => {
    const ctrl = new AbortController()
    void resolverArteLocal(SLOT_MENU, null, ctrl.signal).then((local) => {
      if (local === null) return
      setArt(ART_LOCAL)
      setState(initialState(ART_LOCAL.url))
    })
    return () => ctrl.abort()
  }, [])

  // Imagem servida do cache termina antes de o React ligar o `onLoad`; sem esta
  // conferência a foto ficaria presa em opacidade zero para sempre.
  useEffect(() => {
    if (url === null) return
    const img = imgRef.current
    if (img !== null && img.complete && img.naturalWidth > 0) {
      RESOLVED.set(url, 'ready')
      setState('ready')
    }
  }, [url])

  const skyId = `${ids}-sky`
  const emberId = `${ids}-ember`
  const strataId = `${ids}-strata`
  const beamId = `${ids}-beam`
  const haloId = `${ids}-halo`

  const ready = state === 'ready'

  /*
   * A geometria da foto vem da IMPRESSÃO, não do CSS: proporção, teto de
   * ampliação e o ponto interno pelo qual ela é pendurada no foco. Trocar de
   * impressão é trocar `ART` — a composição se refaz sozinha.
   */
  const photoVars = {
    '--art-ratio': String(art.width / art.height),
    '--art-cap': `${Math.round(art.width * MAX_UPSCALE)}px`,
    '--art-eye-x': String(art.eyeX),
    '--art-eye-y': String(art.eyeY),
  } as CSSProperties

  return (
    <div className="menu-art" aria-hidden="true">
      {/* FUNDO — céu, horizonte de brasa e estratos. É ele que carrega a
          largura que a foto não cobre mais. */}
      <div className="menu-plane menu-plane--far">
        <svg
          className="menu-plate"
          viewBox={`0 0 ${VIEW_W} ${VIEW_H}`}
          preserveAspectRatio="xMidYMid slice"
          aria-hidden="true"
          focusable="false"
        >
          <defs>
            {/* As paradas seguem a MÉDIA de linha da própria pintura, medida
                nos bytes — #272f46 no topo, #151119 no miolo, #251520 na base —
                um degrau abaixo dela. Abaixo, e não igual: a foto se apaga por
                completo antes de encostar nas bordas, então o campo não precisa
                casar cor com nada, precisa RECUAR para que a arte seja a coisa
                mais clara do quadro. Igualada, a tela lia como neblina. */}
            <linearGradient id={skyId} x1="0" y1="0" x2="0" y2="1">
              <stop offset="0%" stopColor="#0e1226" />
              <stop offset="14%" stopColor="#161c30" />
              <stop offset="44%" stopColor="#110f18" />
              <stop offset="70%" stopColor="#170d14" />
              <stop offset="100%" stopColor="#07050a" />
            </linearGradient>
            {/* Mais forte do que era, e o motivo é o fallback: atrás da foto
                esta brasa quase não aparece, mas sem a foto ela é a ÚNICA luz
                de cena. Com o céu e os estratos rebaixados, 0,55 deixava o
                desenho sem horizonte — um vulto preto sem lugar nenhum. */}
            <radialGradient id={emberId}>
              <stop offset="0%" stopColor="#f0b23f" stopOpacity="0.62" />
              <stop offset="42%" stopColor="#f0b23f" stopOpacity="0.2" />
              <stop offset="100%" stopColor="#f0b23f" stopOpacity="0" />
            </radialGradient>
            <g id={strataId}>
              {STRATA.map((stratum) => (
                <path key={stratum.d} d={stratum.d} fill={stratum.fill} />
              ))}
            </g>
          </defs>

          <rect x="0" y="0" width={VIEW_W} height={VIEW_H} fill={`url(#${skyId})`} />
          {/* Núcleo do horizonte, sob o rosto. */}
          <ellipse cx="96" cy={HORIZON_Y} rx="70" ry="24" fill={`url(#${emberId})`} />
          {/* A faixa larga sangra 32 unidades para fora dos dois lados: é o
              gesto que leva a cidade em chamas até as bordas do quadro, onde a
              foto já se dissolveu. */}
          <ellipse
            cx="96"
            cy={HORIZON_Y + 1}
            rx="128"
            ry="14"
            fill={`url(#${emberId})`}
            opacity="0.72"
          />

          <g transform={`scale(${STRATA_SCALE})`}>
            <use href={`#${strataId}`} />
            <use
              className="menu-strata__relief"
              href={`#${strataId}`}
              filter={`url(#${MATERIAL_STONE})`}
            />
          </g>
        </svg>
      </div>

      {/* FOCAL — a figura, os olhos e a foto. */}
      <div className="menu-plane menu-plane--focal">
        <svg
          className="menu-plate menu-figure"
          data-ready={ready}
          viewBox={`0 0 ${VIEW_W} ${VIEW_H}`}
          preserveAspectRatio="xMidYMid slice"
          aria-hidden="true"
          focusable="false"
        >
          <defs>
            <radialGradient id={haloId}>
              <stop offset="0%" stopColor="#ffd685" stopOpacity="0.5" />
              <stop offset="38%" stopColor="#f0b23f" stopOpacity="0.16" />
              <stop offset="100%" stopColor="#f0b23f" stopOpacity="0" />
            </radialGradient>
          </defs>

          <path d={HORN_LEFT} fill={HORN_FILL} />
          <path d={HORN_RIGHT} fill={HORN_FILL} />
          <path d={SILHOUETTE} fill="#05070c" />
          <path d={RIM} fill="none" stroke="#7c6ef2" strokeOpacity="0.45" strokeWidth="0.5" />
          {EYES.map((eye) => (
            <circle key={eye.cx} cx={eye.cx} cy={eye.cy} r={EYE_HALO} fill={`url(#${haloId})`} />
          ))}
          {EYES.map((eye) => (
            <circle key={eye.cx} cx={eye.cx} cy={eye.cy} r={eye.r} fill="#ffd685" />
          ))}
        </svg>

        {url !== null && state !== 'failed' ? (
          <span className="menu-photo" data-ready={ready} style={photoVars}>
            <img
              ref={imgRef}
              className="menu-photo__img"
              src={url}
              alt=""
              aria-hidden="true"
              decoding="async"
              fetchPriority="high"
              draggable={false}
              onLoad={() => {
                RESOLVED.set(url, 'ready')
                setState('ready')
              }}
              onError={() => {
                RESOLVED.set(url, 'failed')
                setState('failed')
              }}
            />
          </span>
        ) : null}

        {/* O bloom fica ACIMA da foto: com ou sem rede, é o mesmo olho aceso. */}
        <span className="menu-bloom" />
      </div>

      {/* DIANTEIRA — feixes volumétricos. */}
      <div className="menu-plane menu-plane--near">
        <svg
          className="menu-plate menu-beams"
          viewBox={`0 0 ${VIEW_W} ${VIEW_H}`}
          preserveAspectRatio="xMidYMid slice"
          aria-hidden="true"
          focusable="false"
        >
          <defs>
            {/* O feixe apaga descendo. Chapado, ele lia como risco no vidro.
                0,07 e não 0,11: agora que a foto não cobre mais o quadro
                inteiro, o feixe atravessa arte visível, e a aresta reta de um
                triângulo sobre pintura lê como forma, não como luz. */}
            <linearGradient id={beamId} x1="0" y1="0" x2="0" y2="1">
              <stop offset="0%" stopColor="#f0b23f" stopOpacity="0.07" />
              <stop offset="100%" stopColor="#f0b23f" stopOpacity="0" />
            </linearGradient>
          </defs>
          {BEAMS.map((path) => (
            <path key={path} d={path} fill={`url(#${beamId})`} />
          ))}
        </svg>
      </div>
    </div>
  )
}
