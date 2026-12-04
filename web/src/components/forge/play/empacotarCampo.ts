/**
 * Empacotador do campo de batalha — porte de `PlayArea.java` (Forge desktop,
 * `forge-gui-desktop/src/main/java/forge/view/arcane/PlayArea.java`).
 *
 * FUNÇÃO PURA: (PlayAreaInput) => PlayAreaResult. Sem React, sem DOM, sem
 * efeito colateral. Quem desenha (`PlayArea.tsx`) só aplica o resultado.
 *
 * O algoritmo do Forge em 4 passos, na ordem em que aparecem aqui, depois de
 * um passo 0 que é nosso:
 *  0. Tira da fila todo anexo (equipamento, aura, fortificação) cujo
 *     hospedeiro está neste mesmo campo e o pendura no hospedeiro: ele é
 *     desenhado atrás da carta, subindo em escada, sem vaga própria
 *     (`separarAnexos`). Relato jogando: "equipei e o equipamento não foi
 *     anexado visualmente" — ele aparecia solto, na ponta da linha.
 *  1. Classifica cada carta em Land / Token / Creature / Other
 *     (`PlayArea.java:592-604`, `RowType.isGoodFor` em `:1207-1223`).
 *  2. Empilha cartas compatíveis dentro de cada categoria
 *     (`collectAllLands`/`collectAllTokens`/`collectAllCreatures`/
 *     `collectAllOthers`, `:123-158` e `:366-379`).
 *  3. Busca binária da MAIOR largura de carta em que todas as pilhas ainda
 *     cabem na área visível (`doLayout`, `:470-497`), embrulhando pilhas em
 *     linhas (`planRow`/`planOthersRow`/`tryArrangePilesOfWidth`, `:585-700`).
 *  4. Posiciona cada carta dentro da própria pilha, com profundidade visível
 *     limitada por `maxStackDepth` (`positionAllCards`, `:522-583`).
 *
 * Duas simplificações deliberadas em relação ao Java — ambas documentadas no
 * ponto onde acontecem, porque mudam o resultado visível em casos de borda:
 *  - A profundidade visível é limitada por `maxStackDepth` da MESMA forma em
 *    toda pilha (terreno, ficha, criatura ou other), em vez da divisão do
 *    Java entre "capar durante a coleta" (quando a preferência de
 *    agrupamento está desligada) e "capar na exibição, com contagem de
 *    escondidas" (quando está ligada). O contrato deste pacote
 *    (`PlacedCard.hidden` em `types.ts`) já assume esse segundo modelo para
 *    toda pilha, então replicar a divisão do Java exigiria um campo que o
 *    tipo não tem.
 *  - `planRow` insere linhas extras SEMPRE na ordem de leitura, mesmo quando
 *    `insertIndex` é fixo e a categoria produz mais de uma linha por causa do
 *    quebra de linha. O Java usa `List.add(index, …)` com o MESMO índice a
 *    cada linha nova, o que inverte a ordem de linhas extras de uma mesma
 *    categoria — é um artefato de `ArrayList`, não uma escolha de design,
 *    e replicá-lo não é testável pelo critério de pronto.
 */

// Extensão `.ts` explícita nos dois imports de VALOR abaixo (não nos de tipo):
// `import type` é apagado inteiro pelo type-stripping do `node --test`
// (critério de pronto pede essa invocação), mas `isCreature`/`isLand`/`CARD`/
// `PLAY_AREA` são valores de verdade, e o resolvedor ESM nativo do Node não
// completa extensão sozinho — só o `moduleResolution: "bundler"` do Vite faz
// isso. Mesmo padrão de `tsconfig.app.json` (`allowImportingTsExtensions`).
import { isCreature, isLand, type CardView, type ObjectId } from '../../../types/protocol.ts'
import { CARD, PLAY_AREA } from '../skin.ts'
import type {
  CardGrouping,
  PlacedCard,
  PlayAreaInput,
  PlayAreaResult,
  Rect,
} from '../types'

// ---------------------------------------------------------------------------
// Geometria derivada da largura (`PlayArea.java:1309-1317`, `setCardWidth`)
// ---------------------------------------------------------------------------

interface Geometry {
  cardWidth: number
  cardHeight: number
  extraCardSpacingX: number
  /** Reserva a diferença entre altura e largura — o espaço que uma carta
   *  VIRADA (90°) precisa para não invadir a vizinha. Ver nota no topo do
   *  arquivo de especificação da tarefa; `PlayArea.java:1313`. */
  cardSpacingX: number
  cardSpacingY: number
  stackSpacingX: number
  stackSpacingY: number
  /** Degrau de cada anexo acima do hospedeiro (`PLAY_AREA.ANEXO_SPACING_Y`). */
  anexoSpacingY: number
}

function geometry(cardWidth: number): Geometry {
  const cardHeight = Math.round(cardWidth * CARD.ASPECT_RATIO)
  const extraCardSpacingX = Math.round(cardWidth * PLAY_AREA.EXTRA_CARD_SPACING_X)
  const cardSpacingX = cardHeight - cardWidth + extraCardSpacingX
  const cardSpacingY = Math.round(cardHeight * PLAY_AREA.CARD_SPACING_Y)
  const stackSpacingX = Math.round(cardWidth * PLAY_AREA.STACK_SPACING_X)
  const stackSpacingY = Math.round(cardHeight * PLAY_AREA.STACK_SPACING_Y)
  const anexoSpacingY = Math.round(cardHeight * PLAY_AREA.ANEXO_SPACING_Y)
  return {
    cardWidth,
    cardHeight,
    extraCardSpacingX,
    cardSpacingX,
    cardSpacingY,
    stackSpacingX,
    stackSpacingY,
    anexoSpacingY,
  }
}

// ---------------------------------------------------------------------------
// Pilhas internas — não confundir com `PlacedCard`, que é o contrato público
// ---------------------------------------------------------------------------

interface Stack {
  /** Índice 0 é a carta da frente — mesmo sentido de `PlacedCard.stackIndex`. */
  cards: CardView[]
  /** Pilhas de "Other" ficam sempre coladas à borda direita da linha
   *  (`PlayArea.java:366-379`). */
  alignRight: boolean
  /** Anexos presos à carta da frente, o mais próximo dela primeiro. Só não
   *  vazio em pilha de UMA carta: hospedeiro nunca empilha (`buildStacks`). */
  anexos: CardView[]
}

function stackFootprint(stack: Stack, geom: Geometry, maxStackDepth: number): { width: number; height: number } {
  // O footprint usa a profundidade VISÍVEL, não o tamanho real da pilha: o
  // que passa de `maxStackDepth` fica escondido atrás da última carta e não
  // ocupa espaço extra na linha (`CardStack.getWidth/getHeight`, `:1291-1303`).
  const visualCount = Math.min(stack.cards.length, maxStackDepth)
  // Cada anexo soma um degrau na altura: a escada sobe acima do hospedeiro,
  // dentro da vaga dele, e a busca binária já enxerga esse espaço.
  return {
    width: geom.cardWidth + (visualCount - 1) * geom.stackSpacingX + geom.cardSpacingX,
    height:
      geom.cardHeight +
      (visualCount - 1) * geom.stackSpacingY +
      stack.anexos.length * geom.anexoSpacingY +
      geom.cardSpacingY,
  }
}

function rowWidth(row: Stack[], geom: Geometry, maxStackDepth: number): number {
  if (row.length === 0) return 0
  let width = 0
  for (const stack of row) width += stackFootprint(stack, geom, maxStackDepth).width
  return width + PLAY_AREA.GUTTER_X * 2 - geom.extraCardSpacingX
}

function rowHeight(row: Stack[], geom: Geometry, maxStackDepth: number): number {
  let height = 0
  for (const stack of row) height = Math.max(height, stackFootprint(stack, geom, maxStackDepth).height)
  return height
}

function rowsHeight(rows: Stack[][], geom: Geometry, maxStackDepth: number): number {
  let height = 0
  for (const row of rows) height += rowHeight(row, geom, maxStackDepth)
  return height - geom.cardSpacingY + PLAY_AREA.GUTTER_Y * 2
}

// ---------------------------------------------------------------------------
// Passo 0 — anexos: equipamento, aura, fortificação (nosso, não do Java)
// ---------------------------------------------------------------------------

export interface CampoSeparado {
  /** Cartas com vaga própria, na ordem de entrada. */
  soltas: CardView[]
  /** Hospedeiro → anexos desenhados presos a ele, o mais próximo primeiro. */
  anexosDe: Map<ObjectId, CardView[]>
}

/**
 * Tira da fila do campo toda carta presa a outra carta DESTE campo e a
 * pendura no hospedeiro.
 *
 * `attachedTo` é a verdade (vem de `Card.getAttachedTo()` na ponte); a lista
 * `attachments` do hospedeiro só decide a ORDEM da escada. Três regras:
 *  - Hospedeiro fora deste campo (criatura de outro jogador, carta que saiu
 *    do campo): o anexo fica solto, com vaga própria. Nunca some.
 *  - Corrente (aura num equipamento que está numa criatura): tudo vai para
 *    trás da raiz, a criatura, em profundidade — a criatura é o que tem vaga.
 *  - Ciclo de dado ruim (A preso em B, B preso em A): o primeiro dos dois,
 *    na ordem de entrada, vira raiz. De novo: nunca some carta.
 */
export function separarAnexos(cards: readonly CardView[]): CampoSeparado {
  const porId = new Map<ObjectId, CardView>()
  for (const card of cards) porId.set(card.id, card)

  const hospedeiroDe = (card: CardView): CardView | null => {
    if (card.attachedTo === null || card.attachedTo === card.id) return null
    return porId.get(card.attachedTo) ?? null
  }

  const filhosDe = new Map<ObjectId, CardView[]>()
  for (const card of cards) {
    const hospedeiro = hospedeiroDe(card)
    if (hospedeiro === null) continue
    const filhos = filhosDe.get(hospedeiro.id)
    if (filhos) filhos.push(card)
    else filhosDe.set(hospedeiro.id, [card])
  }
  // A ordem em que o motor prendeu (`attachments`); quem não está lá vai para
  // o fim, na ordem de entrada (`sort` é estável).
  for (const [hostId, filhos] of filhosDe) {
    const ordem = porId.get(hostId)?.attachments ?? []
    const posicao = (card: CardView): number => {
      const indice = ordem.indexOf(card.id)
      return indice === -1 ? ordem.length : indice
    }
    filhos.sort((a, b) => posicao(a) - posicao(b))
  }

  const soltas: CardView[] = []
  const anexosDe = new Map<ObjectId, CardView[]>()
  const visitadas = new Set<ObjectId>()

  const descer = (card: CardView, destino: CardView[]): void => {
    for (const filho of filhosDe.get(card.id) ?? []) {
      if (visitadas.has(filho.id)) continue
      visitadas.add(filho.id)
      destino.push(filho)
      descer(filho, destino)
    }
  }

  const pendurar = (raiz: CardView): void => {
    visitadas.add(raiz.id)
    soltas.push(raiz)
    const anexos: CardView[] = []
    descer(raiz, anexos)
    if (anexos.length > 0) anexosDe.set(raiz.id, anexos)
  }

  for (const card of cards) {
    if (hospedeiroDe(card) === null) pendurar(card)
  }
  // Só sobra quem está num ciclo: nenhum deles é raiz, então a volta de cima
  // não os alcançou.
  for (const card of cards) {
    if (!visitadas.has(card.id)) pendurar(card)
  }
  return { soltas, anexosDe }
}

// ---------------------------------------------------------------------------
// Passo 1 — classificação em faixas (`PlayArea.java:592-604`, `RowType`
// em `:1207-1223`). Sem "Contraption": este jogo não tem esse tipo de carta.
// ---------------------------------------------------------------------------

interface Classified {
  lands: CardView[]
  tokens: CardView[]
  creatures: CardView[]
  others: CardView[]
}

function classify(cards: CardView[]): Classified {
  const lands: CardView[] = []
  const tokens: CardView[] = []
  const creatures: CardView[] = []
  const others: CardView[] = []
  for (const card of cards) {
    if (isLand(card) && !isCreature(card)) lands.push(card)
    else if (card.isToken) tokens.push(card)
    else if (isCreature(card)) creatures.push(card)
    else others.push(card)
  }
  return { lands, tokens, creatures, others }
}

// ---------------------------------------------------------------------------
// Passo 2 — empilhamento (`PlayArea.java:123-158`, `:366-379`)
// ---------------------------------------------------------------------------

/** Compara contadores ignorando ordem — `CardView.hasSameCounters`. */
function countersKey(card: CardView): string {
  return [...card.counters]
    .sort((a, b) => (a[0] < b[0] ? -1 : a[0] > b[0] ? 1 : 0))
    .map(([kind, count]) => `${kind}:${count}`)
    .join(',')
}

/**
 * Nome, marcadores e a escolha feita ao entrar: a base de toda chave de pilha.
 * A escolha entra porque só a carta da frente desenha o selo dela
 * (`selosDaCarta.ts::desenhaSelos`); dois Metallic Mimic, um Myr e um Elf, ou
 * duas Cavern of Souls de tipos diferentes, numa pilha só, mostrariam uma
 * escolha e esconderiam a outra.
 */
function baseDaChave(card: CardView): string {
  const escolha = [
    card.chosenType ?? '',
    (card.chosenColors ?? []).join(','),
    (card.namedCards ?? []).join(','),
    card.chosenPlayer ?? '',
  ].join('/')
  return `${card.name ?? `#${card.id}`}|${countersKey(card)}|${escolha}`
}

/** Terreno empilha sempre por nome, ignorando virada e dano — replica o caso
 *  comum do Forge (`collectAllLands`, `groupAll=false`): sem isso um terreno
 *  virado formaria pilha separada do resto, fragmentando a fileira. */
function landStackKey(card: CardView): string {
  return baseDaChave(card)
}

/** Ficha exige mesmo P/T e mesmo enjoo (`collectAllTokens`, `:133-138`) —
 *  sem isso uma ficha 1/1 e uma 2/2 do mesmo nome juntariam numa pilha só,
 *  escondendo a diferença de poder atrás do distintivo de contagem. */
function tokenStackKey(card: CardView): string {
  return `${baseDaChave(card)}|${card.summoningSick}|${card.power}|${card.toughness}`
}

/** Criatura: mesma base de ficha, mais virada/dano quando `grouping` é o
 *  modo mais estrito (`group_all`) — espelha `collectAllCreatures`,
 *  `:148-154`, onde esse par só é exigido sob `groupTokensAndCreatures`. */
function creatureStackKey(card: CardView, strict: boolean): string {
  const base = `${baseDaChave(card)}|${card.summoningSick}|${card.power}|${card.toughness}`
  return strict ? `${base}|${card.tapped}|${card.damage}` : base
}

/** Other só empilha em `group_all` (`collectAllOthers`, `:367-371`), e nesse
 *  modo o Java já exige virada e dano iguais. */
function otherStackKey(card: CardView): string {
  return `${baseDaChave(card)}|${card.summoningSick}|${card.tapped}|${card.damage}`
}

function shouldStackCreatures(grouping: CardGrouping): boolean {
  return grouping === 'stack' || grouping === 'group_creatures' || grouping === 'group_all'
}

/** `keyOf === null` significa "não empilha": cada carta vira sua própria
 *  pilha de 1, como `collectUnstacked` (`:351-364`).
 *
 *  Hospedeiro (carta com anexos em `anexosDe`) também nunca empilha, em
 *  nenhuma faixa: a pilha mostra UMA carta na frente, e a escada de anexos
 *  ficaria sem dono — uma Forest com Utopia Sprawl não pode sumir dentro da
 *  pilha das outras Forests. */
function buildStacks(
  cards: CardView[],
  keyOf: ((card: CardView) => string) | null,
  alignRight: boolean,
  anexosDe: ReadonlyMap<ObjectId, CardView[]>,
): Stack[] {
  const stacks: Stack[] = []
  const byKey = new Map<string, Stack>()
  for (const card of cards) {
    const anexos = anexosDe.get(card.id)
    if (anexos !== undefined || keyOf === null) {
      stacks.push({ cards: [card], alignRight, anexos: anexos ?? [] })
      continue
    }
    const key = keyOf(card)
    const found = byKey.get(key)
    if (found) {
      found.cards.push(card)
    } else {
      const stack: Stack = { cards: [card], alignRight, anexos: [] }
      byKey.set(key, stack)
      stacks.push(stack)
    }
  }
  return stacks
}

// ---------------------------------------------------------------------------
// Passo 3 — empacotamento em linhas (`PlayArea.java:585-700`)
// ---------------------------------------------------------------------------

interface PackContext {
  geom: Geometry
  maxStackDepth: number
  playAreaWidth: number
  playAreaHeight: number
  /** Na largura MÍNIMA o Java aceita transbordo em vez de falhar
   *  (`isMinimalSize`, `:641,653,670`) — é o que garante que a busca binária
   *  sempre converge para um layout válido, mesmo quando nem a carta mínima
   *  cabe (o campo rola na vertical nesse caso). */
  isMinimalSize: boolean
  /** Onde a primeira linha começa: `GUTTER_Y`, mais a altura do canto quando
   *  ele vira faixa no alto (`arranjosDoCanto`). */
  yInicial: number
  /** O canto que só a linha ao lado dele precisa evitar, ou `null`. */
  canto: CantoNaArea | null
}

/** O canto reservado em coordenadas da área: de `x` até a borda direita. */
interface CantoNaArea {
  x: number
  yInicio: number
  yFim: number
}

/** O topo da linha `indice` do template, do jeito que `positionAllCards` a põe. */
function topoDaLinha(template: Stack[][], indice: number, ctx: PackContext): number {
  let y = ctx.yInicial
  for (let i = 0; i < indice; i += 1) y += rowHeight(template[i], ctx.geom, ctx.maxStackDepth)
  return y
}

/**
 * Até onde uma linha pode ir, na conta de `rowWidth`: a borda da área ou, se a
 * linha passa ao lado do canto, a borda dele. `altura` é a do footprint, que
 * termina com o `cardSpacingY` de baixo (espaço vazio, não carta).
 */
function limiteDaLinha(topo: number, altura: number, ctx: PackContext): number {
  const { canto } = ctx
  if (canto === null) return ctx.playAreaWidth
  const base = topo + altura - ctx.geom.cardSpacingY
  return topo < canto.yFim && base > canto.yInicio ? canto.x : ctx.playAreaWidth
}

/**
 * Toda linha, na posição final, cabe ao lado do canto. `planRow` já usa o
 * limite de cada linha, mas uma linha inserida depois empurra as de baixo, e
 * no campo espelhado (canto embaixo) isso pode levar uma delas até ele.
 */
function respeitaOCanto(template: Stack[][], ctx: PackContext): boolean {
  if (ctx.canto === null || ctx.isMinimalSize) return true
  let topo = ctx.yInicial
  for (const row of template) {
    const altura = rowHeight(row, ctx.geom, ctx.maxStackDepth)
    if (rowWidth(row, ctx.geom, ctx.maxStackDepth) > limiteDaLinha(topo, altura, ctx)) return false
    topo += altura
  }
  return true
}

/** Embrulha `sourceRow` (todas as pilhas de UMA categoria) em uma ou mais
 *  linhas de `template`, inseridas em `insertIndex` (-1 = anexar ao fim).
 *  Retorna `false` quando nem com quebra de linha cabe (fora do modo
 *  mínimo). Porte de `planRow`, `:636-679`. */
function planRow(sourceRow: Stack[], template: Stack[][], insertIndex: number, ctx: PackContext): boolean {
  if (sourceRow.length === 0) return true

  const sourceHeight = rowHeight(sourceRow, ctx.geom, ctx.maxStackDepth)
  let cursor = insertIndex
  const commit = (row: Stack[]): void => {
    if (insertIndex === -1) {
      template.push(row)
    } else {
      template.splice(cursor, 0, row)
      cursor += 1
    }
  }

  // A largura da linha em montagem depende de onde ela vai entrar: ao lado do
  // canto reservado ela perde a largura dele. Sem canto é `playAreaWidth`.
  const limiteDaProxima = (): number =>
    limiteDaLinha(topoDaLinha(template, insertIndex === -1 ? template.length : cursor, ctx), sourceHeight, ctx)
  let limite = limiteDaProxima()

  let currentRow: Stack[] = []
  for (const stack of sourceRow) {
    const widthSoFar = rowWidth(currentRow, ctx.geom, ctx.maxStackDepth)
    const stackWidth = stackFootprint(stack, ctx.geom, ctx.maxStackDepth).width
    if (widthSoFar + stackWidth > limite && currentRow.length > 0) {
      const overflows =
        widthSoFar > limite ||
        rowsHeight(template, ctx.geom, ctx.maxStackDepth) + sourceHeight > ctx.playAreaHeight
      if (overflows && !ctx.isMinimalSize) return false
      commit(currentRow)
      currentRow = []
      limite = limiteDaProxima()
    }
    currentRow.push(stack)
  }

  if (currentRow.length > 0) {
    const widthSoFar = rowWidth(currentRow, ctx.geom, ctx.maxStackDepth)
    const fits =
      ctx.isMinimalSize ||
      (widthSoFar <= limite &&
        rowsHeight(template, ctx.geom, ctx.maxStackDepth) + sourceHeight <= ctx.playAreaHeight)
    if (!fits) return false
    commit(currentRow)
  }
  return true
}

/** Tenta encaixar pilhas de "Other" no FIM de uma linha já montada, a partir
 *  do índice `firstPile`. Devolve o próximo índice não colocado (== o
 *  tamanho de `source` quando tudo coube). Porte de `planOthersRow`,
 *  `:681-700`. */
function planOthersRow(
  source: Stack[],
  firstPile: number,
  template: Stack[][],
  indiceDaLinha: number,
  ctx: PackContext,
): number {
  const rowToFill = template[indiceDaLinha]
  const topo = topoDaLinha(template, indiceDaLinha, ctx)
  let width = rowWidth(rowToFill, ctx.geom, ctx.maxStackDepth)
  for (let i = firstPile; i < source.length; i += 1) {
    const stack = source[i]
    const footprint = stackFootprint(stack, ctx.geom, ctx.maxStackDepth)
    width += footprint.width
    const currentHeight = rowHeight(rowToFill, ctx.geom, ctx.maxStackDepth)
    // "Other" vai colado à direita: é a pilha que mais cai no canto reservado.
    if (width > limiteDaLinha(topo, Math.max(currentHeight, footprint.height), ctx)) return i

    if (footprint.height > currentHeight) {
      const newTotal = rowsHeight(template, ctx.geom, ctx.maxStackDepth) - currentHeight + footprint.height
      if (newTotal > ctx.playAreaHeight) return i
    }
    rowToFill.push(stack)
  }
  return source.length
}

/** Uma tentativa completa de arrumação numa dada largura de carta. `null`
 *  quando não cabe. Porte de `tryArrangePilesOfWidth`, `:585-633`. */
function tryArrangePilesOfWidth(
  lands: Stack[],
  tokens: Stack[],
  creatures: Stack[],
  others: Stack[],
  mirror: boolean,
  ctx: PackContext,
): Stack[][] | null {
  const template: Stack[][] = []
  let ok: boolean
  let afterFirstRow: number

  // Espelhado (campo do oponente, no topo): terreno, ficha, criatura.
  // Não espelhado (campo local, embaixo): criatura, ficha, terreno. O efeito
  // é as criaturas dos dois lados ficarem de frente uma para a outra, no
  // meio da tela — onde o combate acontece (`PlayAreaInput.mirror` em
  // `types.ts`). NÃO inverter esta ordem.
  if (mirror) {
    ok = planRow(lands, template, -1, ctx)
    afterFirstRow = template.length
    ok = planRow(tokens, template, afterFirstRow, ctx) && ok
    ok = planRow(creatures, template, template.length, ctx) && ok
  } else {
    ok = planRow(creatures, template, -1, ctx)
    afterFirstRow = template.length
    ok = planRow(tokens, template, afterFirstRow, ctx) && ok
    ok = planRow(lands, template, template.length, ctx) && ok
  }
  if (!ok) return null

  // "Other" tenta primeiro caber no fim das linhas já montadas.
  const cntOthers = others.length
  const templateCopy = template.map((row) => [...row])

  let nextOther = 0
  for (let indice = 0; indice < template.length; indice += 1) {
    nextOther = planOthersRow(others, nextOther, template, indice, ctx)
    if (nextOther === cntOthers) {
      if (respeitaOCanto(template, ctx)) return template
      break
    }
  }

  // Não coube tudo nas pontas: "Other" vira linha(s) própria(s), a partir da
  // arrumação SEM others (a cópia tirada antes da tentativa acima).
  if (planRow(others, templateCopy, afterFirstRow, ctx) && respeitaOCanto(templateCopy, ctx)) {
    return templateCopy
  }
  return null
}

// ---------------------------------------------------------------------------
// Passo 4 — posicionamento final (`PlayArea.java:522-583`)
// ---------------------------------------------------------------------------

function toRect(x: number, y: number, w: number, h: number): Rect {
  return { x, y, w, h }
}

function positionAllCards(
  template: Stack[][],
  ctx: PackContext,
): { placed: PlacedCard[]; contentHeight: number } {
  const placed: PlacedCard[] = []
  // `GUTTER_Y`, ou abaixo do canto quando ele virou faixa (`arranjosDoCanto`).
  let y = ctx.yInicial

  for (const row of template) {
    let rowBottom = 0
    // Anotação explícita: `PLAY_AREA.GUTTER_X` vem de um objeto `as const`, então
    // sua leitura tem tipo literal (`5`), não `number` — sem o `: number` aqui o
    // `let` herdaria o literal e qualquer atribuição de uma soma vira erro TS2322.
    let x: number = PLAY_AREA.GUTTER_X
    // A borda direita desta linha: a da área, ou a do canto ao lado dela.
    const limite = limiteDaLinha(y, rowHeight(row, ctx.geom, ctx.maxStackDepth), ctx)
    for (let index = 0; index < row.length; index += 1) {
      const stack = row[index]
      let stackX = x
      if (stack.alignRight) {
        // Pilha alinhada à direita: soma o footprint desta e de todas as
        // pilhas seguintes na linha, partindo da borda direita da área
        // (`PlayArea.java:534-539`).
        stackX = limite - PLAY_AREA.GUTTER_X + ctx.geom.extraCardSpacingX
        for (let i = index; i < row.length; i += 1) {
          stackX -= stackFootprint(row[i], ctx.geom, ctx.maxStackDepth).width
        }
      }

      const visible = Math.min(stack.cards.length, ctx.maxStackDepth)
      // Um array só por pilha, dividido por todas as cartas dela.
      const stackIds = stack.cards.map((c) => c.id)
      // A escada de anexos mora no topo do footprint; a carta desce o mesmo
      // tanto. Zero em pilha sem anexo — o caminho de sempre.
      const alturaDosAnexos = stack.anexos.length * ctx.geom.anexoSpacingY
      for (let stackIndex = 0; stackIndex < stack.cards.length; stackIndex += 1) {
        const hidden = stackIndex >= visible
        // stackIndex 0 é a carta da frente (contrato de `PlacedCard` em
        // `types.ts`): ela recebe o MAIOR deslocamento visível, ficando no
        // canto mais afastado do topo-esquerdo da pilha — a última carta
        // visível fica no ponto de ancoragem (deslocamento 0), e o que
        // passa de `maxStackDepth` fica escondido nesse mesmo ponto, atrás
        // dela (`PlayArea.java:549-566`).
        const visualOffset = hidden ? 0 : visible - 1 - stackIndex
        placed.push({
          card: stack.cards[stackIndex],
          rect: toRect(
            stackX + visualOffset * ctx.geom.stackSpacingX,
            y + alturaDosAnexos + visualOffset * ctx.geom.stackSpacingY,
            ctx.geom.cardWidth,
            ctx.geom.cardHeight,
          ),
          stackIndex,
          stackSize: stack.cards.length,
          stackIds,
          hidden,
          camada: stack.cards.length - stackIndex + stack.anexos.length,
          hospedeiro: null,
        })
      }

      // Anexos DEPOIS do hospedeiro na lista, que é a ordem do DOM e do Tab:
      // a criatura, e então o que está preso nela. O degrau i sobe (i + 1)
      // faixas e pinta abaixo do degrau i - 1, então cada um mostra só a
      // moldura do topo (nome e custo) e o hospedeiro cobre o resto.
      const hospedeiro = stack.cards[0]
      stack.anexos.forEach((anexo, degrau) => {
        placed.push({
          card: anexo,
          rect: toRect(
            stackX,
            y + alturaDosAnexos - (degrau + 1) * ctx.geom.anexoSpacingY,
            ctx.geom.cardWidth,
            ctx.geom.cardHeight,
          ),
          stackIndex: 0,
          stackSize: 1,
          stackIds: [anexo.id],
          hidden: false,
          camada: stack.anexos.length - degrau,
          hospedeiro,
        })
      })

      const footprint = stackFootprint(stack, ctx.geom, ctx.maxStackDepth)
      rowBottom = Math.max(rowBottom, y + footprint.height)
      x += footprint.width
    }
    y = rowBottom
  }

  const contentHeight = placed.length > 0 ? Math.max(0, y - ctx.geom.cardSpacingY) : 0
  return { placed, contentHeight }
}

// ---------------------------------------------------------------------------
// API pública
// ---------------------------------------------------------------------------

/**
 * Empacota o campo de batalha: recebe as cartas e a área visível, devolve a
 * posição de cada carta e a largura de carta escolhida.
 *
 * A largura é a variável livre — busca binária entre `CARD.WIDTH_MIN` e
 * `CARD.WIDTH_MAX` pela MAIOR largura em que tudo ainda cabe
 * (`PlayArea.java:470-497`, `doLayout`). O laço abaixo é porte literal:
 * começa no teto, tenta, e a cada rodada divide a distância até a última
 * largura boa pela metade — reduzindo mais devagar se coube, mais rápido se
 * não coube. Termina com `delta === 0`.
 *
 * Com `canto` (nosso, não do Forge), a busca roda uma vez por jeito de deixar
 * o canto livre (`arranjosDoCanto`) e fica a maior largura.
 */
export function packPlayArea(input: PlayAreaInput): PlayAreaResult {
  // A altura entra por `arranjosDoCanto`, já descontado o canto quando ele vira faixa.
  const { cards, width, mirror, maxStackDepth: rawMaxStackDepth, grouping } = input
  const maxStackDepth = Math.min(
    PLAY_AREA.MAX_STACK_DEPTH,
    Math.max(PLAY_AREA.MIN_STACK_DEPTH, rawMaxStackDepth),
  )

  const { soltas, anexosDe } = separarAnexos(cards)
  const { lands, tokens, creatures, others } = classify(soltas)
  const landStacks = buildStacks(lands, landStackKey, false, anexosDe)
  const creatureStacks = buildStacks(
    creatures,
    shouldStackCreatures(grouping) ? (card) => creatureStackKey(card, grouping === 'group_all') : null,
    false,
    anexosDe,
  )
  const otherStacks = buildStacks(others, grouping === 'group_all' ? otherStackKey : null, true, anexosDe)

  // Ficha NUNCA ganha faixa própria. `UI_TOKENS_IN_SEPARATE_ROW` tem padrão
  // "false" (`ForgePreferences.java:95`); com a preferência desligada,
  // `PlayArea.java:443-457` redistribui cada pilha de ficha já montada para a
  // faixa de criatura (se a ficha for criatura) ou para "outros", alinhada à
  // direita — a pilha nunca é desfeita, só muda de faixa. Este porte não tem
  // sistema de preferência equivalente, então replica sempre o padrão: sem
  // isso a área de jogo gastava uma quarta faixa inteira só para fichas,
  // forçando a busca binária a escolher uma largura de carta bem menor do
  // que cabia (`larguraCarta` medido em ~76-81px numa célula com espaço para
  // o dobro).
  const tokenStacks = buildStacks(tokens, tokenStackKey, false, anexosDe)
  for (const stack of tokenStacks) {
    if (isCreature(stack.cards[0])) {
      creatureStacks.push(stack)
    } else {
      stack.alignRight = true
      otherStacks.push(stack)
    }
  }

  const buscarLargura = (arranjo: ArranjoDoCanto): { template: Stack[][]; ctx: PackContext } => {
    const contexto = (cardWidth: number): PackContext => ({
      geom: geometry(cardWidth),
      maxStackDepth,
      playAreaWidth: width,
      playAreaHeight: arranjo.altura,
      isMinimalSize: cardWidth === CARD.WIDTH_MIN,
      yInicial: arranjo.yInicial,
      canto: arranjo.canto,
    })
    const arrange = (cardWidth: number): Stack[][] | null =>
      // Segundo parâmetro é sempre `[]`: a faixa de fichas em si nunca existe
      // mais (redistribuída acima), mas `tryArrangePilesOfWidth` continua
      // recebendo os 4 parâmetros de `PlayArea.java:585` para preservar o
      // cálculo de `afterFirstRow`, usado pelo fallback de "outros" em linha
      // própria (`:629`).
      tryArrangePilesOfWidth(landStacks, [], creatureStacks, otherStacks, mirror, contexto(cardWidth))

    // Mesmo motivo do `x` em `positionAllCards`: `CARD.WIDTH_MAX`/`WIDTH_MIN`
    // são literais (`300`/`50`) por vir de `as const`; sem a anotação o `let`
    // fica preso naquele literal e a busca binária (que soma `delta`) não compila.
    let cardWidth: number = CARD.WIDTH_MAX
    let lastGoodWidth: number = CARD.WIDTH_MIN
    let delta = Math.floor((CARD.WIDTH_MAX - CARD.WIDTH_MIN) / 2)
    let lastTemplate: Stack[][] | null = null

    while (delta > 0) {
      const template = arrange(cardWidth)
      delta = Math.floor((cardWidth - lastGoodWidth) / 2)
      if (template !== null) {
        lastTemplate = template
        lastGoodWidth = cardWidth
        cardWidth += delta
        if (lastGoodWidth === CARD.WIDTH_MAX) break
      } else {
        cardWidth -= delta
      }
    }

    // Se a busca nunca pousou exatamente na largura mínima, este recálculo
    // final garante um layout válido de qualquer forma: em `WIDTH_MIN`,
    // `isMinimalSize` aceita transbordo, então SEMPRE há um resultado aqui.
    const finalCtx = contexto(lastGoodWidth)
    // `[]` no lugar das fichas, como em `arrange`: elas já foram redistribuídas
    // para criatura/"outros" lá em cima. Passar `tokenStacks` aqui as arrumava
    // DUAS vezes — este recurso só roda quando nada coube (faixa baixa demais),
    // e foi justamente a faixa de oponente da mesa de quatro que o expôs.
    const finalTemplate =
      lastTemplate ?? tryArrangePilesOfWidth(landStacks, [], creatureStacks, otherStacks, mirror, finalCtx) ?? []
    return { template: finalTemplate, ctx: finalCtx }
  }

  // Com canto, fica a forma de evitá-lo que dá a carta maior. No empate vence
  // a primeira ("ao lado"), que deixa as cartas no alto como sempre.
  const [primeiro, ...outros] = arranjosDoCanto(input)
  let melhor = buscarLargura(primeiro)
  for (const arranjo of outros) {
    const tentativa = buscarLargura(arranjo)
    if (tentativa.ctx.geom.cardWidth > melhor.ctx.geom.cardWidth) melhor = tentativa
  }

  const { placed, contentHeight } = positionAllCards(melhor.template, melhor.ctx)
  return { placed, cardWidth: melhor.ctx.geom.cardWidth, contentHeight }
}

/**
 * Um jeito de arrumar o campo em volta do canto reservado
 * (`PlayAreaInput.canto`): onde a primeira linha começa, quanta altura sobra e
 * qual canto as linhas evitam pelo lado.
 */
interface ArranjoDoCanto {
  yInicial: number
  altura: number
  canto: CantoNaArea | null
}

/**
 * Sem canto, só o arranjo de sempre. Com canto, dois, e `packPlayArea` fica
 * com o que dá a carta maior:
 *  - ao lado: só a linha que passa pelo canto perde a largura dele. É o caso
 *    comum, um comandante e um selo ou dois, e não custa nada quando a linha
 *    nem chega lá;
 *  - faixa: a área inteira perde a altura do canto. Ganha quando o canto é
 *    largo demais para caber carta ao lado dele (muitos selos numa mesa
 *    estreita), em que o primeiro encolheria tudo até a largura mínima.
 */
function arranjosDoCanto({ width, height, mirror, canto = null }: PlayAreaInput): [ArranjoDoCanto, ...ArranjoDoCanto[]] {
  const deSempre: ArranjoDoCanto = { yInicial: PLAY_AREA.GUTTER_Y, altura: height, canto: null }
  if (canto === null || canto.largura <= 0 || canto.altura <= 0) return [deSempre]
  // Espelhado, o canto fica embaixo, perto do meio da mesa (`danoDeComandante.css`).
  const yInicio = mirror ? height - canto.altura : 0
  return [
    { ...deSempre, canto: { x: width - canto.largura, yInicio, yFim: yInicio + canto.altura } },
    { yInicial: PLAY_AREA.GUTTER_Y + (mirror ? 0 : canto.altura), altura: height - canto.altura, canto: null },
  ]
}
