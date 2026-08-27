import { MATERIAL_FELT, MATERIAL_LEATHER, MATERIAL_METAL } from '../../design/materials'

/*
 * A MESA — o móvel em que os playmats estão apoiados.
 *
 * Nesta rodada o protagonista passou a ser o mat, então a arena parou de ser
 * arquitetura e voltou a ser o que é numa partida de verdade: um tampo escuro
 * com um friso de metal na borda. Piso esculpido, patamares e nichos
 * saíram — eles disputavam a leitura com a serigrafia do mat, e dois objetos
 * com relevo próprio na mesma tela viram ruído.
 *
 * O que sobrou tem uma função só: dar CHÃO ao mat. Sem um tampo mais escuro por
 * baixo, o mat não é um objeto pousado — é o fundo da tela, e volta o vazio.
 *
 * Luz: uma só, vinda do topo. A aresta virada para cima acende, a virada para
 * baixo escurece, nos dois lados da mesa.
 *
 * DOIS ACABAMENTOS, um componente. `variant="leather"` (padrão, duelo) é o
 * couro escuro de sempre. `variant="felt"` (Commander, `TableLayout.tsx`) é
 * NOVO na rodada 8: a mesa de 3-4 jogadores tinha o couro pintando o vão
 * ENTRE os quatro `.seat-mat`, e couro (`base` ~L4-8%) é escuro demais
 * contra a ardosia do feltro (`--color-felt-*`, ~L20-27%) — o vão lia como
 * corte preto, não como mesa. `felt` pinta esse mesmo tampo com a família
 * de cor da ardosia: agora é a MESMA superfície que `.seat-mat` deixou de
 * repintar por conta própria (ver a nota RODADA 8 em `App.css`), computada
 * UMA vez atrás do grid inteiro — um único material, uma única luz,
 * atravessando os quatro assentos sem costura.
 */

const TABLE_RADIUS = 18

export type ArenaVariant = 'leather' | 'felt'

const FACE_STOPS: Record<ArenaVariant, readonly [string, string, string]> = {
  /* Rodada 7: era couro marrom (#221a12/#150f0a/#0a0705, H~30°) — a mesa de
     baixo do mat, ainda que so aparecendo na costura entre assentos,
     empurrava a media de matiz da tela para o quente. Vira ardosia escura,
     mesma familia do tapete. */
  leather: ['#20242c', '#14171d', '#0a0b0f'],
  /* Mesma rampa de `--color-felt-light`/`--color-felt`/`--color-felt-deep`
     (`App.css`, escopo `.app-shell`) — os valores que de fato pintam a tela
     hoje, copiados aqui porque um `<stop>` de SVG não lê `var()` de CSS
     custom property definida num seletor de classe fora do próprio SVG. */
  felt: ['#3b3f48', '#373b43', '#31363f'],
}

const MATERIAL_BY_VARIANT: Record<ArenaVariant, string> = {
  leather: MATERIAL_LEATHER,
  felt: MATERIAL_FELT,
}

/** Textura procedural como VÉU sobre a base pintada: se o filtro falhar, some
 *  só a textura e o tampo continua lá. */
function MaterialVeil({ filter, opacity }: { filter: string; opacity: number }) {
  return (
    <rect
      x="0"
      y="0"
      width="1000"
      height="1000"
      fill="#888e99"
      opacity={opacity}
      filter={`url(#${filter})`}
      style={{ mixBlendMode: 'soft-light' }}
    />
  )
}

export function ArenaFrame({ variant = 'leather' }: { variant?: ArenaVariant }) {
  // Ids sufixados por variante: as duas nunca montam ao mesmo tempo (duelo
  // XOR Commander), mas um id de gradiente duplicado no mesmo documento SVG
  // resolve pelo PRIMEIRO montado — sufixo evita depender dessa ordem.
  const faceId = `arena-table-face-${variant}`
  const rimId = `arena-table-rim-${variant}`
  const [top, mid, deep] = FACE_STOPS[variant]

  return (
    <div className="arena-layer arena-layer--table" aria-hidden="true">
      <svg
        className="arena-layer__svg"
        viewBox="0 0 1000 1000"
        preserveAspectRatio="none"
        focusable="false"
      >
        <defs>
          <linearGradient id={faceId} x1="0" y1="0" x2="0" y2="1">
            <stop offset="0" stopColor={top} />
            <stop offset="0.42" stopColor={mid} />
            <stop offset="1" stopColor={deep} />
          </linearGradient>

          {/* Friso: metal claro na aresta de cima, apagado na de baixo. É o
              único traço da moldura que continua desenhado.
              Rodada 7: creme (238,226,198) e tan (150,136,112) viraram
              prata fria — mesma funcao de luz, sem tingir de quente. */}
          <linearGradient id={rimId} x1="0" y1="0" x2="0" y2="1">
            <stop offset="0" stopColor="rgba(214,222,236,0.5)" />
            <stop offset="0.4" stopColor="rgba(140,148,164,0.2)" />
            <stop offset="1" stopColor="rgba(0,0,0,0.6)" />
          </linearGradient>
        </defs>

        <g style={{ isolation: 'isolate' }}>
          <rect
            x="0"
            y="0"
            width="1000"
            height="1000"
            rx={TABLE_RADIUS}
            ry={TABLE_RADIUS}
            fill={`url(#${faceId})`}
          />
          <MaterialVeil filter={MATERIAL_BY_VARIANT[variant]} opacity={0.22} />
          <MaterialVeil filter={MATERIAL_METAL} opacity={0.06} />
        </g>

        <rect
          x="1"
          y="1"
          width="998"
          height="998"
          rx={TABLE_RADIUS}
          ry={TABLE_RADIUS}
          fill="none"
          stroke={`url(#${rimId})`}
          strokeWidth="2"
          vectorEffect="non-scaling-stroke"
        />
      </svg>
    </div>
  )
}
