/**
 * O skin `default` do Forge desktop, em valores MEDIDOS — e, no fim do
 * arquivo, a geometria da pele moderna (`MESA`) que a mesa usa desde o
 * redesign de 11/10/2026.
 *
 * A mesa NÃO pinta mais com `SKIN`: as cores dela vêm dos tokens `--mod-*`
 * (`design/moderno/moderno.css`) e das variáveis `--mesa-*` de `forge.css`.
 * `SKIN` continua aqui, intacto, porque três leitores ainda dependem dele: o
 * portão `tools/gauntlet/medirTela.cjs` (via `dev/applyFixture.ts`, confere
 * que a paleta medida não derivou), o lobby (`hud/MatchSetup.tsx`, tom dos
 * assentos) e a seta de alvo (`TARGETING_ARROW_FALLBACK`). É a referência do
 * original, não a tinta da tela.
 *
 * Nada no bloco medido abaixo foi escolhido por gosto. O Forge não guarda a paleta num arquivo de
 * cor: ele lê pixels de coordenadas fixas de `forge-gui/res/skins/default/
 * sprite_icons.png` (`FSkin.Colors.updateColor` chama `bimPreferredSprite
 * .getRGB(x0, y0)` — `forge/toolbox/FSkin.java:472`), e as coordenadas vivem no
 * bloco `//colors` de `FSkinProp.java:54-69`, todas na coluna x=70 com y de 20
 * em 20.
 *
 * Cada valor abaixo foi lido duas vezes, por caminhos independentes, e os dois
 * bateram:
 *   1. Pillow lendo o pixel indicado de `sprite_icons.png` (680x1920).
 *   2. Amostragem do screenshot oficial da tela de partida
 *      (`docs/ref/forge/interface-overview.png`, 1716x1183).
 * Onde os dois discordassem eu escreveria os dois; não discordaram em nenhum.
 *
 * ALFA IMPORTA. Três destas cores não são opacas no sprite, e tratar como opaco
 * muda a tela inteira: `CLR_THEME` a 224/255 deixa a textura do fundo passar por
 * baixo de todo painel, e `CLR_BORDERS` a 99/255 é o que faz a borda de célula
 * ser um fio de luz em vez de uma linha branca.
 */

/** Cor do skin com o alfa que ela realmente tem no sprite. */
export interface SkinColor {
  readonly hex: string
  /** 0..255, como o sprite guarda. */
  readonly alpha: number
  /** `rgb()` ou `rgba()` pronto para CSS. */
  readonly css: string
}

function skinColor(hex: string, alpha = 255): SkinColor {
  const r = parseInt(hex.slice(1, 3), 16)
  const g = parseInt(hex.slice(3, 5), 16)
  const b = parseInt(hex.slice(5, 7), 16)
  const css =
    alpha >= 255
      ? `rgb(${r} ${g} ${b})`
      : `rgb(${r} ${g} ${b} / ${(alpha / 255).toFixed(3)})`
  return { hex, alpha, css }
}

/**
 * As 16 cores do enum `FSkin.Colors`, na ordem de `FSkinProp.java:54-69`.
 *
 * As três de seta de alvo (`COMBAT`/`NORMAL`/`PWATTK_TARGETING_ARROW`) têm
 * alfa 0 no sprite deste skin — o pixel existe e é transparente, então o Forge
 * cai num padrão de código para elas. Ficam registradas com alpha 0 para que
 * ninguém as leia como cor utilizável por engano; quem desenha seta usa
 * `TARGETING_ARROW_FALLBACK` abaixo.
 */
export const SKIN = {
  /** Fundo de painel. NÃO é opaco — 224/255 deixa a textura aparecer. */
  THEME: skinColor('#1A1A1A', 224),
  /** Borda de célula. 99/255: é um fio de luz, não uma linha branca. */
  BORDERS: skinColor('#FFFFFF', 99),
  /** Linha alternada — log, painel de detalhes do jogador. */
  ZEBRA: skinColor('#213D49'),
  HOVER: skinColor('#4E626A'),
  /** Aba ativa. */
  ACTIVE: skinColor('#437991'),
  /** Aba inativa. */
  INACTIVE: skinColor('#383838'),
  TEXT: skinColor('#FFFFFF'),
  /** Fase que não é a atual, mas com parada armada pelo jogador. */
  PHASE_INACTIVE_ENABLED: skinColor('#3CABC7'),
  /** Fase que não é a atual e sem parada — o estado comum. */
  PHASE_INACTIVE_DISABLED: skinColor('#504C49'),
  /** A FASE ATUAL, com parada armada. É o amarelo que salta na tela. */
  PHASE_ACTIVE_ENABLED: skinColor('#FFDD4A'),
  /** A fase atual, sem parada armada. */
  PHASE_ACTIVE_DISABLED: skinColor('#FFDC97'),
  THEME2: skinColor('#000000'),
  /** Véu de modal. 172/255. */
  OVERLAY: skinColor('#000000', 172),
  COMBAT_TARGETING_ARROW: skinColor('#000000', 0),
  NORMAL_TARGETING_ARROW: skinColor('#000000', 0),
  PWATTK_TARGETING_ARROW: skinColor('#FFFFFF', 0),
} as const

/**
 * Cor de seta quando o skin não define (alfa 0 acima).
 *
 * Medida no próprio screenshot de referência, onde a seta de combate aparece
 * desenhada por cima do campo: laranja saturado com miolo claro.
 */
export const TARGETING_ARROW_FALLBACK = {
  combat: skinColor('#E2761B'),
  normal: skinColor('#3CABC7'),
  planeswalker: skinColor('#C74EDB'),
} as const

/**
 * Tipografia.
 *
 * O Forge embute `font1.ttf`, que a tabela `name` identifica como **Samsung
 * Sharp Sans Medium** — fonte proprietária da Samsung. Ela não entra aqui: não
 * é do Forge para redistribuir, e a licença dela não acompanha a GPL do
 * repositório de origem.
 *
 * A substituta é **Jost** (SIL OFL, Google Fonts): geométrica de mesma família
 * de desenho — terminações retas, `a` de andar único, `t` sem cauda — que é o
 * que faz o texto do Forge parecer o que parece. Onde o Jost não carregar, a
 * pilha cai em geométricas do sistema antes de qualquer sans genérica.
 */
export const FORGE_FONT_STACK =
  "'Jost', 'Century Gothic', 'URW Gothic', 'Questrial', system-ui, sans-serif"

/**
 * Tamanhos de fonte, em px, como o Forge os fixa.
 *
 * O Forge escala tudo por `FSkin.getRelativeFont(n)`, então estes são os `n`
 * literais do código, não o resultado renderizado.
 */
export const FONT_SIZE = {
  /** `FSkin.java:1134` — o padrão de que o resto herda. */
  default: 12,
  /** `CMatchUI.java:1590,1683` — a mensagem do prompt é bem maior que o resto. */
  prompt: 21,
  /** `CardPanel.java:206` — nome da carta, negrito. */
  cardName: 13,
  /** `CardPanel.java:216` — poder/resistência, negrito. */
  cardPT: 13,
  /** `CardPanel.java:223` — dano marcado, negrito. */
  cardDamage: 15,
  /** `CardPanel.java:231` — identificador da carta. */
  cardId: 11,
  /** `PlayerDetailsPanel.java:190` — contagem de zona e de mana. */
  detailLabel: 14,
} as const

/**
 * Geometria do dock, em px.
 *
 * `BORDER_T` não é margem ENTRE células: as células do `match.xml` são
 * contíguas (`x+w` de uma é o `x` da vizinha), e esta faixa é consumida DENTRO
 * de cada célula como alça de redimensionamento
 * (`SLayoutConstants.java:13`, aplicada em `DragCell.java:96-105`).
 */
export const DOCK = {
  /** `SLayoutConstants.java:10` — altura da barra de abas. */
  HEAD_H: 20,
  /** `SLayoutConstants.java:13` — faixa de redimensionamento interna. */
  BORDER_T: 5,
  /** `DragCell.java:48` */
  TAB_PADDING: 2,
  /** `DragCell.java:49` */
  TAB_MARGIN: 4,
  /** `DragTab.java:93-101` — raio do canto da aba. */
  TAB_RADIUS: 6,
  /** `DragTab.java:35` — `EmptyBorder(2,5,2,5)`. */
  TAB_INSET_Y: 2,
  TAB_INSET_X: 5,
  /** `DragCell.java:84` — largura do rótulo "+N" de abas escondidas. */
  OVERFLOW_W: 20,
  /** `SResizingUtil.java:49,51` — a célula não encolhe além disto. */
  W_MIN: 100,
  H_MIN: 50,
  /** `SRearrangingUtil.java:124` — distância da borda que dispara divisão. */
  NESTING_MARGIN: 30,
} as const

/**
 * Geometria da carta e do campo, em unidades relativas — as constantes de
 * `PlayArea.java:61-71` e `CardPanel.java:89-96`.
 *
 * A largura da carta é a variável livre; TUDO o mais deriva dela. É por isso
 * que o campo do Forge nunca fica com carta de tamanho estranho: ele resolve a
 * largura por busca binária entre `WIDTH_MIN` e `WIDTH_MAX` procurando a maior
 * que ainda encaixa todas as linhas na área visível.
 */
export const CARD = {
  /** `CardPanel.java:90` — altura = largura * 1.4. */
  ASPECT_RATIO: 3.5 / 2.5,
  /** `CardPanel.java:89` — 90 graus. */
  TAPPED_ANGLE_DEG: 90,
  /** `CardPanel.java:94` — raio = 10% da largura, nunca menos que 4px. */
  ROUNDED_CORNER: 0.1,
  ROUNDED_CORNER_MIN_PX: 4,
  /** `CardPanel.java:95-96` */
  SELECTED_BORDER: 0.01,
  BLACK_BORDER: 0.03,
  /** `CardPanelContainer.java:53-54` */
  WIDTH_MIN: 50,
  WIDTH_MAX: 300,
  /** `CardPanel.java:140-141` — abaixo desta largura o atalho não cabe. */
  HOTKEY_BADGE_MIN_WIDTH: 80,
} as const

/** `PlayArea.java:61-72` — o empacotamento do campo de batalha. */
export const PLAY_AREA = {
  GUTTER_X: 5,
  GUTTER_Y: 5,
  /** Folga extra entre colunas, como fração da LARGURA da carta. */
  EXTRA_CARD_SPACING_X: 0.04,
  /** Folga entre linhas, como fração da ALTURA da carta. */
  CARD_SPACING_Y: 0.06,
  /** Deslocamento por carta dentro de uma pilha — 12% em cada eixo. */
  STACK_SPACING_X: 0.12,
  STACK_SPACING_Y: 0.12,
  MIN_STACK_DEPTH: 1,
  MAX_STACK_DEPTH: 10,
  /** `PlayArea.java:72` — o padrão de `FPref.UI_MAX_STACK_DEPTH`. */
  DEFAULT_STACK_DEPTH: 4,
} as const

/** `CardArea.java:51-58` — a mão. */
export const HAND_AREA = {
  GUTTER_X: 5,
  GUTTER_Y: 5,
  /** Folga abaixo de cada carta, como fração da largura. */
  VERT_CARD_SPACING_Y: 0.1,
  /** Teto de sobreposição: nunca mais que metade da carta fica coberta. */
  MAX_COVERAGE: 0.5,
} as const

/** `VField.java:60-61` — abaixo/igual a isto o número vira vermelho. */
export const CRITICAL = {
  LIFE: 5,
  POISON: 8,
} as const

/**
 * As proporções internas do painel de campo, de `VField.java:168-171`.
 *
 * Vêm de restrições MigLayout com `!` (tamanho travado), então são exatas e não
 * sugestões: `w 10%!`, `w 5%!`, `w 85%!`.
 */
export const FIELD = {
  /** Coluna do avatar e do painel de detalhes. */
  SIDE_W: 0.1,
  /** Faixa do indicador de fase, entre o avatar e a mesa. */
  PHASE_W: 0.05,
  /** O campo de batalha em si. */
  TABLE_W: 0.85,
  /** Altura do avatar dentro da coluna lateral. */
  AVATAR_H: 0.35,
  /** Altura do painel de detalhes dentro da coluna lateral. */
  DETAILS_H: 0.64,
  /** `VField.java:131` — a vida ocupa uma faixa fixa sob o retrato. */
  LIFE_BAR_H: 20,
  /** `PlayerDetailsPanel.java:117-124` — 7 linhas de altura igual. */
  DETAIL_ROWS: 7,
} as const

/**
 * Geometria da pele moderna — a ÚNICA parte deste arquivo que não veio do
 * Forge (redesign aprovado em 11/10/2026, `docs/design/redesign-moderno.md`).
 *
 * As células do `match.xml` continuam contíguas e do mesmo tamanho: o
 * `[data-cell-id]` que o portão mede não muda um pixel. O que muda é o que se
 * desenha DENTRO de cada uma: o painel recua `FRESTA` de cada lado (dois
 * vizinhos ficam a `2 * FRESTA` de distância, a fresta escura entre cartões do
 * mock) e a fileira de abas ganha `CABECA_RESPIRO` em cima e embaixo para a
 * aba virar pílula sem encostar na borda do painel. A aba em si continua com
 * `DOCK.HEAD_H` de altura.
 */
export const MESA = {
  /** Recuo do painel em cada lado da célula, em px. */
  FRESTA: 4,
  /** Respiro acima e abaixo da fileira de abas, em px. */
  CABECA_RESPIRO: 4,
} as const

/** Altura total da cabeça de uma célula: a aba do Forge mais o respiro. */
export const CABECA_H = DOCK.HEAD_H + 2 * MESA.CABECA_RESPIRO
