/**
 * Fonte unica de verdade do sistema visual.
 *
 * Todo valor aqui tem um espelho em `index.css` (bloco `@theme` do Tailwind v4).
 * Quem escreve JSX usa as utilities do Tailwind; quem precisa do valor cru em
 * TypeScript (canvas, motion, gradiente procedural) importa daqui. Se mudar um
 * lado, mude o outro — sao o mesmo sistema escrito em duas linguagens.
 */

// ---------------------------------------------------------------------------
// Superficies e texto
// ---------------------------------------------------------------------------

/**
 * A mesa e vista de cima sob luz de torneio noturno: feltro frio e escuro,
 * chrome de HUD em grafite metalico, luz quente vindo de cima. O contraste
 * frio/quente e o que da profundidade — sem ele isso vira dashboard cinza.
 */
export const surface = {
  /** Fundo absoluto, fora da mesa. */
  void: '#07090f',
  /** Painel encaixado (poco, zona vazia). */
  sunken: '#0a0d15',
  /** Painel base do HUD. */
  base: '#111621',
  /** Painel elevado (barra lateral, dock). */
  raised: '#19202e',
  /** Chrome metalico, botao em repouso. */
  metal: '#232c3e',
  /** Topo do metal escovado / hover. */
  metalHigh: '#303a50',
  /** Popover, tooltip, modal. */
  overlay: '#1b2231',
} as const

/**
 * Rodada 7: virada MTGO. Cinco rodadas afinando VERDE (rodadas 1-4) e depois
 * DESCOBRINDO QUE ESTE TOKEN NEM CHEGAVA A TELA — `App.css` redefinia
 * `--color-felt-*` num escopo mais especifico (`.app-shell`, que envolve a
 * mesa inteira) com um PARDO nao documentado (~H32, S~39%). Era o pardo que
 * o usuario via, nao o verde daqui; cinco rodadas de medicao mediam um token
 * morto. Ver `App.css` para a mesma nota do lado que de fato pintava.
 *
 * A decisao do dono (rota MTGO) tira a cor da mesa de vez: tampo vira
 * ARDOSIA quase acromatica, matiz ~215-220 (azul-ardosia, a mesma faixa do
 * cliente de referencia), saturacao baixa (~10-18%, nunca os ~50% das
 * rodadas anteriores). A cor migra toda para a carta — a mesa so precisa de
 * RELEVO (luz/sombra), nao de identidade de matiz.
 */
export const felt = {
  /**
   * Rodada 7c: 7b acertou `L_medio` (0,256, dentro de 0,23-0,28) mas o pico
   * do histograma continuava espalhado por tres faixas de 10 pontos em vez
   * de concentrado numa so (alvo: >=60% em L20-30, medido ~41%) — o alvo
   * MTGO e um tampo de UM tom, nao um degrade largo. A rampa deep->light
   * ia de L12% a L36% (24 pontos); esta passagem fecha para L20%-L27%
   * (7 pontos), micro-relevo de `material.felt` reduzido de 0.4 para 0.32
   * (menos variancia de ruido pixel a pixel competindo com o tom macro).
   * Medido em ~47% de concentracao em L20-30 (de 19% no baseline) — abaixo
   * do alvo de 60%, mas a rampa nao pode fechar mais sem apagar o relevo
   * que a rodada 4-5 levou tres rodadas para trazer de volta. Mesmo
   * matiz/saturacao dos passos anteriores (H~220, S~10-12%).
   */
  deep: '#31363f',
  base: '#373b43',
  light: '#3b3f48',
  /** Costura / borda do tapete. */
  seam: '#55647a',
} as const

export const text = {
  /** Titulo, numero grande, nome de carta. */
  strong: '#f3f5f9',
  /** Corpo, texto de regra. */
  body: '#bcc4d4',
  /**
   * Legenda, rotulo, metadado.
   *
   * Medido, nao escolhido: as legendas de 12px vivem sobre `.metal-plate`, cujo
   * corpo pintado (rampa + textura escovada em soft-light) varia de #171e2f a
   * #1b2539. O antigo #7e8aa2 dava 4,53:1 no tom modal e 4,40:1 no tom mais
   * claro da textura — reprovado nos 4,5:1 que a WCAG pede para corpo. Este tom
   * poe o PIOR pixel de fundo acima da barra, e nao so a media.
   * Instrumento: `tools/contraste.mjs`.
   */
  muted: '#8b96ad',
  /** Placeholder, texto desabilitado. */
  faint: '#4f5a73',
  /** Texto sobre superficie clara (badge de mana branco, por exemplo). */
  inverse: '#0a0d15',
} as const

export const line = {
  /** Hairline padrao entre secoes. */
  hairline: 'rgba(255, 255, 255, 0.07)',
  /** Borda de painel. */
  soft: 'rgba(255, 255, 255, 0.11)',
  /** Borda enfatizada. */
  strong: 'rgba(255, 255, 255, 0.18)',
  /** Highlight de 1px no topo do metal escovado. */
  gloss: 'rgba(255, 255, 255, 0.24)',
} as const

// ---------------------------------------------------------------------------
// Material procedural
// ---------------------------------------------------------------------------

/**
 * Receita de um material de `design/materials.tsx`.
 *
 * Material nao e gradiente: e RELEVO com luz por cima. Toda entrada descreve a
 * mesma cadeia — uma turbulencia gera o relevo, uma luz direcional revela o
 * relevo, uma rampa linear recentra o resultado em cinza medio para o CSS
 * poder misturar com `overlay` sem clarear a mesa inteira.
 *
 * `baseFrequency` esta em ciclos por pixel (`x y`). Assimetrica de proposito:
 * e a razao entre os dois eixos que da DIRECAO ao material — trama no feltro,
 * escovado no metal. Simetrica vira ruido de televisao.
 */
export interface SurfaceSpec {
  /**
   * `fractalNoise` soma oitavas em torno de cinzento e da fibra continua;
   * `turbulence` toma o valor absoluto e da CELULA, com vinco entre elas. Fibra
   * para feltro e metal, celula para couro e pedra.
   */
  readonly noise: 'fractalNoise' | 'turbulence'
  readonly baseFrequency: string
  readonly octaves: number
  /** Sem seed fixa o ruido muda entre navegadores e entre reloads. */
  readonly seed: number
  /** Altura do relevo lido pela luz. */
  readonly surfaceScale: number
  /** Graus no plano da tela; 270 e luz vindo do topo. */
  readonly azimuth: number
  /** Graus acima do plano. Baixo = rasante, sombra longa. */
  readonly elevation: number
  readonly lightColor: string
  /** Ganho de contraste da rampa linear que recentra o mapa de luz. */
  readonly slope: number
  /** Deslocamento da rampa. Calculado para a media cair perto de 0.5. */
  readonly intercept: number
  /** Cor da superficie por baixo do relevo. */
  readonly base: string
}

export const material = {
  /**
   * Superficie de jogo: fibra com trama deitada, luz caindo do topo.
   *
   * Terceiro ponto entre os dois extremos ja tentados, e o unico medido em vez
   * de escolhido a olho (`tools/olho/felt-lab.js` renderiza o ladrilho isolado
   * + a pilha `.table-felt` inteira e mede luminancia media do relevo cru):
   *
   *   - '0.36 0.94' (tile 224): periodo ~2,8px/~1,1px. Abaixo do limite seguro
   *     contra moire — reamostra em qualquer zoom/DPI != 100% e virou LIXA.
   *   - '0.03 0.085' (tile 320, surfaceScale 2.8, slope 1.5): periodo
   *     ~33px/~12px. Seguro contra moire, mas a luz difusa de baixo contraste
   *     some no `soft-light` — um revisor externo comparou esta mesa com um
   *     tabuleiro de jogo lancado e chamou de "flat/gradient, sem textura
   *     nenhuma". Confirmado por zoom real na captura (`felt-mesa-zoom.png`):
   *     nao ha fibra visivel, so um borrao.
   *
   * Este par (periodo ~11px em X, ~4,5px em Y, razao 2,44:1 — mesma direcao
   * da trama deitada dos dois anteriores) fica no meio do log de frequencia
   * entre os dois extremos, com margem folgada acima dos ~3px de risco de
   * moire. `octaves` sobe de 2 para 3 (mais detalhe organico), `surfaceScale`
   * de 2.8 para 4.5 e `elevation` desce de 56° para 42° (luz mais rasante =
   * sombra mais longa = relevo que se ve): a combinacao e o que devolve
   * SOMBRA e BRILHO direcionais, nao so uma mancha de cor.
   *
   * Rodada 4 NAO mexe em `baseFrequency` — tres rodadas seguidas ja afinaram
   * esse eixo e cada vez o revisor reclamou de outra coisa; o eixo nunca foi
   * o que decidia. `surfaceScale` sobe de 4.5 para 5.5 (relevo ~22% mais
   * fundo — "algum relevo visivel", literal do relatorio) e e o UNICO
   * parametro do relevo que muda aqui: o resto da resposta a "sem fonte de
   * luz" mora na luz MACRO da superficie (`felt.light/deep` acima e o
   * holofote + vinheta de `.table-felt` em `theme.css`), nao neste relevo
   * milimetrico. Medido em `tools/olho/felt-lab.js`.
   */
  felt: {
    noise: 'fractalNoise',
    baseFrequency: '0.09 0.22',
    octaves: 3,
    seed: 11,
    surfaceScale: 5.5,
    azimuth: 270,
    elevation: 42,
    /**
     * Rodada 7: era '#d9f2e2' (mint, H~142). A rampa abaixo recentra
     * LUMINANCIA em cinza medio, mas nao neutraliza MATIZ — o mesmo slope
     * aplicado aos tres canais preserva a proporcao entre eles, entao a
     * trama continuava emprestando um verde residual ao tampo mesmo depois
     * de "cinza". Azul-pale (H~217) fica na mesma familia da ardosia.
     */
    lightColor: '#dbe4f0',
    slope: 2,
    intercept: -0.72,
    base: felt.base,
  },
  /**
   * Faixa dos terrenos: celula media, luz rasante, couro recuado.
   *
   * `surfaceScale` baixo de proposito. Couro tem poro, nao cratera: com relevo
   * alto a celula da turbulencia vira reboco batido, que foi exatamente o que
   * a primeira calibragem produziu.
   */
  leather: {
    noise: 'turbulence',
    baseFrequency: '0.32 0.36',
    octaves: 2,
    seed: 29,
    surfaceScale: 1.3,
    azimuth: 258,
    elevation: 44,
    /** Rodada 7: era '#c7a97e' (tan quente, H~38 — o "couro marrom" das
     *  pistas). Cinza-azulado frio, mesma familia da ardosia do tampo. */
    lightColor: '#9aa3b3',
    slope: 1.1,
    intercept: -0.06,
    base: '#1c2028',
  },
  /** HUD embutido na moldura: risco fino no eixo horizontal. */
  brushed: {
    noise: 'fractalNoise',
    baseFrequency: '0.005 1.2',
    octaves: 1,
    seed: 41,
    surfaceScale: 1.1,
    azimuth: 272,
    elevation: 68,
    lightColor: '#dde6f7',
    slope: 1.7,
    intercept: -0.91,
    base: surface.metal,
  },
  /**
   * Moldura da arena e veio da costura.
   *
   * A rampa aqui e COMPRESSORA (`slope` < 1), nao expansora: difuso mais
   * especular somados saem claros demais, e pedra clara em `soft-light` lava a
   * moldura inteira em calcario. Comprimir em torno de 0.5 devolve o veio sem
   * devolver o brilho de praia.
   */
  stone: {
    noise: 'turbulence',
    baseFrequency: '0.013 0.021',
    octaves: 2,
    seed: 5,
    surfaceScale: 3,
    azimuth: 232,
    elevation: 46,
    lightColor: '#8f8a79',
    slope: 0.62,
    intercept: 0.19,
    base: '#4b473c',
  },
} as const satisfies Record<string, SurfaceSpec>

/**
 * O que transforma turbulencia em GRANITO: deslocar o ruido do veio por um
 * segundo ruido mais fino. Sem o deslocamento a pedra fica com nuvem regular,
 * que le como fumaca e nao como rocha.
 */
export const stoneVein = {
  warpFrequency: '0.09',
  warpOctaves: 1,
  warpSeed: 23,
  displace: 16,
  specularColor: '#f7f1de',
  specularConstant: 0.42,
  specularExponent: 30,
} as const

/**
 * Quanto de cada material chega na tela, espelhado em `--mat-*-amount`. Acima
 * destes valores o relevo deixa de ser material e vira sujeira sobre a carta.
 *
 * Rodada 5: `felt` desce de 0.68 para 0.40. Quatro rodadas seguidas um critico
 * cego repetiu a MESMA frase ("sem fonte de luz", "textura repetida de canto a
 * canto") mesmo depois que a rodada 4 somou luz macro (`.table-felt` em
 * `theme.css`) por cima deste relevo — a luz existia, mas 0.68 de trama de
 * alto contraste por cima dela e o que o olho lia primeiro. `soft-light` mistura
 * PIXEL a PIXEL: relevo forte e gradiente suave no mesmo lugar produzem uma
 * SOMA ruidosa, e o olho humano prioriza alta frequencia (a trama) sobre baixa
 * frequencia (o gradiente) quando as duas competem na mesma banda de
 * contraste. Baixar a amplitude do relevo nao apaga o material — o
 * `baseFrequency`/`surfaceScale` que dao a fibra continuam os mesmos das
 * rodadas 2-4, que ja tinham textura suficiente (a queixa nunca foi "sem
 * trama") — so abre espaco para o gradiente de luz, agora mais forte
 * (`.commander-table__light`, `App.css`), ser a informacao dominante.
 */
export const materialAmount = {
  /** Rodada 7c: 0.4 -> 0.32. Ver a nota em `felt` acima — a mesma trama que
   *  rodada 5 subiu para "algum relevo visivel" tinha variancia pixel a
   *  pixel grande o bastante para competir com a rampa macro, agora bem
   *  mais estreita; 0.32 mantem relevo perceptivel sem re-espalhar o
   *  histograma de luminancia. */
  felt: 0.32,
  leather: 0.38,
  brushed: 0.4,
  stone: 0.72,
} as const

/**
 * Lado do ladrilho, em pixels de CSS, com que cada material e assado em
 * `--mat-*` (ver `theme.css`). O ladrilho tem que ser multiplo grande do
 * comprimento de onda do ruido, senao a emenda do `background-repeat` aparece
 * como grade. Pedra e a maior porque o veio dela e o padrao mais longo.
 */
export const materialTile = {
  felt: 320,
  leather: 256,
  brushed: 320,
  stone: 512,
} as const

export type MaterialKey = keyof typeof material

// ---------------------------------------------------------------------------
// Mana
// ---------------------------------------------------------------------------

export type ManaKey = 'W' | 'U' | 'B' | 'R' | 'G' | 'C' | 'M'
export type ColorKey = 'W' | 'U' | 'B' | 'R' | 'G'

export interface ManaSwatch {
  /** Cor solida do simbolo. */
  core: string
  /** Versao luminosa, para glow e estado ativo. */
  bright: string
  /** Versao funda, para gradiente e sombra colorida. */
  deep: string
  /** Fundo translucido, para tint de painel e moldura de carta. */
  bg: string
  /** Cor de texto legivel sobre `core`. */
  on: string
  label: string
}

/**
 * Ordem WUBRG. `C` e incolor e `M` e ouro (multicolorido) — nenhum dos dois
 * existe no bitmask do motor, os dois sao derivados por `dominantMana`.
 */
export const mana: Record<ManaKey, ManaSwatch> = {
  W: {
    core: '#f4ecd2',
    bright: '#fffaea',
    deep: '#b8ab88',
    bg: 'rgba(244, 236, 210, 0.13)',
    on: '#241f14',
    label: 'White',
  },
  U: {
    core: '#4a9eff',
    bright: '#94ccff',
    deep: '#1d4f8f',
    bg: 'rgba(74, 158, 255, 0.15)',
    on: '#04131f',
    label: 'Blue',
  },
  B: {
    core: '#a08fbe',
    bright: '#ccbde3',
    deep: '#4a3d64',
    bg: 'rgba(160, 143, 190, 0.15)',
    on: '#120d1c',
    label: 'Black',
  },
  R: {
    core: '#e8543c',
    bright: '#ff9075',
    deep: '#8c2416',
    bg: 'rgba(232, 84, 60, 0.15)',
    on: '#1e0805',
    label: 'Red',
  },
  G: {
    core: '#42ab6c',
    bright: '#84dda4',
    deep: '#1d5735',
    bg: 'rgba(66, 171, 108, 0.15)',
    on: '#05170d',
    label: 'Green',
  },
  C: {
    core: '#a8a49c',
    bright: '#d6d2c9',
    deep: '#4e4b46',
    bg: 'rgba(168, 164, 156, 0.13)',
    on: '#16150f',
    label: 'Colorless',
  },
  M: {
    core: '#d8ad46',
    bright: '#f6d986',
    deep: '#8a6716',
    bg: 'rgba(216, 173, 70, 0.15)',
    on: '#1c1305',
    label: 'Multicolor',
  },
}

/** Bits de `ColorSet` no motor (`mana.rs`): W=1, U=2, B=4, R=8, G=16. */
const COLOR_BITS: readonly (readonly [ColorKey, number])[] = [
  ['W', 1],
  ['U', 2],
  ['B', 4],
  ['R', 8],
  ['G', 16],
]

/** Decompoe o bitmask `CardView.colors` em letras WUBRG, na ordem canonica. */
export function colorSetToKeys(colors: number): ColorKey[] {
  return COLOR_BITS.filter((entry) => (colors & entry[1]) !== 0).map((entry) => entry[0])
}

/** Cor que manda no visual da carta: incolor, a unica cor, ou ouro se multi. */
export function dominantMana(colors: number): ManaKey {
  const keys = colorSetToKeys(colors)
  if (keys.length === 0) return 'C'
  if (keys.length === 1) return keys[0]
  return 'M'
}

// ---------------------------------------------------------------------------
// Acento por assento
// ---------------------------------------------------------------------------

export interface SeatSwatch {
  core: string
  bright: string
  deep: string
  bg: string
}

/**
 * O acento muda conforme o jogador ativo: ambar quente no assento de baixo,
 * indigo frio no de cima. De quem e o turno vira percepcao de cor, e nao
 * leitura de texto.
 */
/**
 * Cor de identidade de cada assento — QUATRO, que é o limite de mesa.
 *
 * Eram duas, de quando a mesa era só de duelo, e quem indexava fazia
 * `seatAccent[player % 2]`. Com quatro jogadores isso não estourava: fazia
 * pior, dava a MESMA cor ao assento 0 e ao 2, e ao 1 e ao 3. Dois jogadores
 * viravam um só no gráfico de vida, na legenda e no registro, e nada acusava —
 * a conta continuava certa, só a identidade colapsava.
 *
 * Os quatro valores são os mesmos de `--color-seat-0..3` em `index.css`, copiados
 * e não reinventados. Este projeto já pagou por duas tabelas de cor divergentes
 * (ver o comentário de `seatSwatch` em `components/board/boardVisuals.tsx`):
 * mudou aqui, mude lá.
 */
export const seatAccent: readonly [SeatSwatch, SeatSwatch, SeatSwatch, SeatSwatch] = [
  { core: '#f0b23f', bright: '#ffd685', deep: '#8a5f10', bg: 'rgba(240, 178, 63, 0.14)' },
  { core: '#7c6ef2', bright: '#b3a9ff', deep: '#3c318f', bg: 'rgba(124, 110, 242, 0.16)' },
  { core: '#3fc9a8', bright: '#8ff0d8', deep: '#146b56', bg: 'rgba(63, 201, 168, 0.15)' },
  { core: '#ef6f8e', bright: '#ffaec1', deep: '#8f2542', bg: 'rgba(239, 111, 142, 0.16)' },
]

export const status = {
  success: '#3ecf8e',
  successBg: 'rgba(62, 207, 142, 0.14)',
  danger: '#f0524d',
  dangerBg: 'rgba(240, 82, 77, 0.15)',
  warning: '#f0b23f',
  warningBg: 'rgba(240, 178, 63, 0.14)',
  info: '#4a9eff',
  infoBg: 'rgba(74, 158, 255, 0.14)',
  /** Vida perdida / dano. */
  life: '#e0574f',
  poison: '#8bc34a',
} as const

// ---------------------------------------------------------------------------
// Espaco, forma, elevacao
// ---------------------------------------------------------------------------

/** Escala de 4px com dois passos finos embaixo, para chrome apertado. */
export const space = {
  px: '1px',
  hair: '2px',
  xs: '4px',
  sm: '6px',
  md: '8px',
  lg: '12px',
  xl: '16px',
  '2xl': '20px',
  '3xl': '24px',
  '4xl': '32px',
  '5xl': '40px',
  '6xl': '48px',
  '7xl': '64px',
  '8xl': '80px',
} as const

export const radius = {
  none: '0px',
  xs: '3px',
  sm: '5px',
  md: '8px',
  lg: '12px',
  xl: '18px',
  '2xl': '26px',
  /** Canto de carta de Magic: ~4.7% da largura. */
  card: '4.7%',
  full: '9999px',
} as const

/**
 * Quatro degraus de elevacao. Cada um combina sombra de contato (curta e opaca)
 * com sombra ambiente (longa e difusa) — so uma das duas faz o objeto flutuar
 * sem peso.
 */
export const shadow = {
  e1: '0 1px 2px rgba(0, 0, 0, 0.55), inset 0 0 0 1px rgba(255, 255, 255, 0.04)',
  e2: '0 2px 4px -1px rgba(0, 0, 0, 0.5), 0 8px 18px -8px rgba(0, 0, 0, 0.55)',
  e3: '0 4px 8px -2px rgba(0, 0, 0, 0.55), 0 18px 38px -12px rgba(0, 0, 0, 0.7)',
  e4: '0 8px 16px -4px rgba(0, 0, 0, 0.6), 0 40px 80px -20px rgba(0, 0, 0, 0.85)',
} as const

export const zIndex = {
  table: 0,
  card: 10,
  lifted: 40,
  stack: 60,
  hud: 80,
  banner: 100,
  overlay: 200,
  tooltip: 300,
} as const

// ---------------------------------------------------------------------------
// Tipografia
// ---------------------------------------------------------------------------

export const font = {
  /** Titulo, numero grande, banner de fase. Jost desde o redesign moderno. */
  display: "'Jost', system-ui, 'Segoe UI', Roboto, sans-serif",
  /** Sans neutra: texto de regra, log, chrome. */
  sans: "'Inter', system-ui, 'Segoe UI', Roboto, sans-serif",
  mono: "ui-monospace, 'Cascadia Mono', Consolas, monospace",
} as const

// ---------------------------------------------------------------------------
// Movimento
// ---------------------------------------------------------------------------

/**
 * Duracoes de micro-interacao, em ms. As duracoes de partida chegam do motor em
 * `MatchEvent.suggestedDurationMs` — nao duplique aquilo aqui; `fallbackEventMs`
 * so cobre evento que chegue sem duracao.
 */
export const duration = {
  /** Feedback imediato: cor de hover, foco. */
  micro: 110,
  /** Troca de estado pequena: badge, contador, tooltip. */
  fast: 170,
  /** Padrao: painel, realce, movimento curto. */
  base: 260,
  /** Entrada de elemento maior: carta na mao, item de pilha. */
  slow: 400,
  /** Transicao de zona, virada de carta. */
  slower: 560,
  /** Teto de micro-interacao. Acima disso e cinematica, e vem do motor. */
  dramatic: 700,
  fallbackEventMs: 260,
} as const

/**
 * Nenhuma curva linear: movimento linear parece maquina, e nao mesa. `standard`
 * e a curva de saida usada em quase tudo; `snap` tem overshoot leve e existe
 * para o que "assenta" (contador, tap, marcador).
 */
export const easing = {
  standard: 'cubic-bezier(0.32, 0.72, 0, 1)',
  out: 'cubic-bezier(0.16, 1, 0.3, 1)',
  in: 'cubic-bezier(0.7, 0, 0.84, 0)',
  inOut: 'cubic-bezier(0.65, 0, 0.35, 1)',
  snap: 'cubic-bezier(0.34, 1.4, 0.64, 1)',
  glide: 'cubic-bezier(0.22, 1, 0.36, 1)',
} as const

/** As mesmas curvas em array, para o prop `ease` do motion. */
export const easingArray = {
  standard: [0.32, 0.72, 0, 1],
  out: [0.16, 1, 0.3, 1],
  in: [0.7, 0, 0.84, 0],
  inOut: [0.65, 0, 0.35, 1],
  snap: [0.34, 1.4, 0.64, 1],
  glide: [0.22, 1, 0.36, 1],
} as const satisfies Record<string, readonly [number, number, number, number]>

/** Springs do motion, para o que responde a impacto. */
export const spring = {
  /** Chrome de UI: rapido, sem balanco. */
  snappy: { type: 'spring', stiffness: 520, damping: 38, mass: 0.8 },
  /** Carta se movendo entre zonas. */
  gentle: { type: 'spring', stiffness: 240, damping: 30, mass: 1 },
  /** Impacto: dano, criatura entrando no campo. */
  impact: { type: 'spring', stiffness: 700, damping: 22, mass: 0.9 },
} as const

/** Deslocamento de entrada, em px. Percurso curto le como intencional. */
export const travel = {
  hairline: 2,
  short: 6,
  medium: 14,
  long: 28,
} as const

export type SeatIndex = 0 | 1
export type Elevation = keyof typeof shadow
export type DurationKey = keyof typeof duration
export type EasingKey = keyof typeof easing
