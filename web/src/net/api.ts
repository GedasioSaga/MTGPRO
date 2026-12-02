import type { CardDef, CardDefWire, ManaCost, Rarity, TypeLine } from '../types/protocol'

/**
 * Origem do `mtg-server`. Vazio significa **mesma origem da página** — o caso
 * quando o próprio servidor entrega o build (produção e app desktop) e quando o
 * Vite faz proxy de `/api` e `/ws` em desenvolvimento.
 *
 * Origem relativa não é preciosismo: o app desktop escolhe a porta em tempo de
 * execução, porque a preferida pode estar ocupada. Nenhuma porta fixa escrita no
 * cliente estaria certa sempre. Sobrescreva com `VITE_API_BASE` só ao servir o
 * frontend de um host diferente do motor.
 */
export const API_BASE: string = import.meta.env.VITE_API_BASE ?? ''

export const MATCH_SOCKET_URL: string = API_BASE
  ? API_BASE.replace(/^http/, 'ws') + '/ws/match'
  : `${window.location.protocol === 'https:' ? 'wss' : 'ws'}://${window.location.host}/ws/match`

export interface DeckInfo {
  id: string
  name: string
  /**
   * Identidade de cor em letras WUBRG. Opcional porque só o servidor a manda
   * (`DeckSummary.colors`) — as listas embutidas de fallback podem omitir.
   */
  colorIdentity?: readonly string[]
  /** Slug do formato para o qual a lista foi montada. */
  format?: string
  /** CR 903.3 — nome do comandante declarado pela lista. */
  commander?: string | null
  cardCount?: number
  /** Veredito por formato, indexado pelo slug. Vem de `GET /api/decks`. */
  legality?: Readonly<Record<string, DeckLegality>>
  /**
   * De onde este baralho veio — ausente (ou `'catalogo'`) para o que
   * `GET /api/decks` devolveu, `'editor'` para o que `hud/deckEmbutido.ts`
   * monta a partir do `localStorage` do Editor de Deck. O lobby usa isto só
   * para desenhar a etiqueta; a legalidade e a seleção não diferenciam.
   */
  origin?: 'catalogo' | 'editor'
}

export interface DeckLegality {
  legal: boolean
  /** Mensagens prontas para a tela, já em português. */
  violations: readonly string[]
}

/** Um formato jogável, como `GET /api/formats` o descreve. */
export interface FormatInfo {
  slug: string
  name: string
  minDeckSize: number
  exactDeckSize: number | null
  maxCopies: number | null
  requiresCommander: boolean
  minPlayers: number
  maxPlayers: number
  /** Quantos decks do servidor passam na validação deste formato. */
  deckCount: number
}

/** `Color` do motor chega por extenso; a UI trabalha com a letra. */
const COLOR_LETTER: Readonly<Record<string, string>> = {
  white: 'W',
  blue: 'U',
  black: 'B',
  red: 'R',
  green: 'G',
  w: 'W',
  u: 'U',
  b: 'B',
  r: 'R',
  g: 'G',
}

function normalizeColors(value: unknown): readonly string[] | undefined {
  const raw: unknown[] = typeof value === 'string' ? [...value] : Array.isArray(value) ? value : []
  const letters: string[] = []
  for (const item of raw) {
    if (typeof item !== 'string') continue
    const letter = COLOR_LETTER[item.toLowerCase()]
    if (letter !== undefined && !letters.includes(letter)) letters.push(letter)
  }
  return letters.length > 0 ? letters : undefined
}

const EMPTY_TYPE_LINE: TypeLine = { supertypes: [], types: [], subtypes: [] }

async function getJson(path: string, signal?: AbortSignal): Promise<unknown> {
  const res = await fetch(API_BASE + path, { signal })
  if (!res.ok) throw new Error(`${path} respondeu ${res.status}`)
  return (await res.json()) as unknown
}

/**
 * `GET /api/decks`. O contrato não fixa a forma do item, então aceitamos tanto
 * uma lista de ids quanto objetos `{id, name}` e normalizamos.
 */
export async function fetchDecks(signal?: AbortSignal): Promise<DeckInfo[]> {
  const body = await getJson('/api/decks', signal)
  if (!Array.isArray(body)) return []
  const decks: DeckInfo[] = []
  for (const item of body) {
    if (typeof item === 'string') {
      decks.push({ id: item, name: prettifyDeckId(item) })
      continue
    }
    if (typeof item !== 'object' || item === null) continue
    const record = item as Record<string, unknown>
    const id = typeof record.id === 'string' ? record.id : null
    if (id === null) continue
    const name = typeof record.name === 'string' ? record.name : prettifyDeckId(id)
    decks.push({
      id,
      name,
      colorIdentity: normalizeColors(record.colors),
      format: typeof record.format === 'string' ? record.format : undefined,
      commander: typeof record.commander === 'string' ? record.commander : null,
      cardCount: typeof record.cardCount === 'number' ? record.cardCount : undefined,
      legality: normalizeLegality(record.legality),
    })
  }
  return decks
}

/** `DeckSummary.legality` é uma lista no fio; a tela consulta por slug. */
function normalizeLegality(value: unknown): Record<string, DeckLegality> | undefined {
  if (!Array.isArray(value)) return undefined
  const out: Record<string, DeckLegality> = {}
  for (const item of value) {
    if (typeof item !== 'object' || item === null) continue
    const r = item as Record<string, unknown>
    if (typeof r.format !== 'string') continue
    out[r.format] = {
      legal: r.legal === true,
      violations: Array.isArray(r.violations)
        ? r.violations.filter((v): v is string => typeof v === 'string')
        : [],
    }
  }
  return Object.keys(out).length > 0 ? out : undefined
}

/**
 * `GET /api/formats` — formatos suportados, tamanho de deck e quantos decks
 * servem a cada um. Lista vazia quando o servidor não responde: a tela cai nos
 * formatos embutidos e continua utilizável.
 */
export async function fetchFormats(signal?: AbortSignal): Promise<FormatInfo[]> {
  const body = await getJson('/api/formats', signal)
  if (!Array.isArray(body)) return []
  const out: FormatInfo[] = []
  for (const item of body) {
    if (typeof item !== 'object' || item === null) continue
    const r = item as Record<string, unknown>
    if (typeof r.slug !== 'string') continue
    out.push({
      slug: r.slug,
      name: asString(r.name, r.slug),
      minDeckSize: asNumber(r.minDeckSize, 60),
      exactDeckSize: asNullableNumber(r.exactDeckSize),
      maxCopies: asNullableNumber(r.maxCopies),
      requiresCommander: r.requiresCommander === true,
      minPlayers: asNumber(r.minPlayers, 2),
      maxPlayers: asNumber(r.maxPlayers, 2),
      deckCount: asNumber(r.deckCount, 0),
    })
  }
  return out
}

/** Se um motor de regras está disponível agora e, se não está, por quê. */
export interface EngineStatus {
  ok: boolean
  /** Pronto para a tela; só vem quando `ok` é falso. */
  motivo: string | null
  /** Commit do clone do Forge, quando o servidor consegue ler. */
  forgeCommit: string | null
}

/** `GET /api/engines` (`protocol.rs::EnginesResponse`). */
export interface EnginesInfo {
  mtgpro: EngineStatus
  forge: EngineStatus
}

/** Motor que o servidor não descreveu: tratado como fora do ar, com o porquê. */
const MOTOR_NAO_INFORMADO: EngineStatus = {
  ok: false,
  motivo: 'O servidor não informou o estado deste motor.',
  forgeCommit: null,
}

function normalizeEngineStatus(value: unknown): EngineStatus {
  if (typeof value !== 'object' || value === null) return MOTOR_NAO_INFORMADO
  const r = value as Record<string, unknown> // objeto não-nulo checado acima; cada campo lido segue `unknown`
  return {
    ok: r.ok === true,
    motivo: asNullableString(r.motivo),
    forgeCommit: asNullableString(r.forgeCommit),
  }
}

/**
 * `GET /api/engines` — quais motores o lobby pode oferecer agora. Lança se o
 * servidor não responder (inclusive um servidor anterior a esta rota, que
 * devolve 404): quem chama decide o que mostrar no lugar.
 */
export async function fetchEngines(signal?: AbortSignal): Promise<EnginesInfo> {
  const body = await getJson('/api/engines', signal)
  const r: Record<string, unknown> = typeof body === 'object' && body !== null ? (body as Record<string, unknown>) : {} // objeto não-nulo checado na própria condição; campos seguem `unknown`
  return { mtgpro: normalizeEngineStatus(r.mtgpro), forge: normalizeEngineStatus(r.forge) }
}

/**
 * `GET /api/forge/decks` — os `.dck` da pasta de decks do Forge, crus. Devolve
 * o corpo sem ler: quem importa (`editor/planoDoForge.ts`) o passa por
 * `lerRespostaDosDecksDoForge` (`forgeDecks.ts`), que é testável sem
 * navegador. Lança em resposta não-2xx, inclusive o 404 de servidor anterior
 * à rota.
 */
export async function fetchForgeDecks(signal?: AbortSignal): Promise<unknown> {
  return getJson('/api/forge/decks', signal)
}

/**
 * `GET /api/catalog` — o catálogo curado, como array de `CardDef`.
 *
 * Não é `/api/cards`: aquela rota virou busca paginada quando o catálogo do
 * Scryfall entrou (32 mil cartas), e responde um objeto de página, não um
 * array. Quem monta partida quer as cartas jogáveis inteiras, que é o que
 * `/api/catalog` entrega.
 *
 * Aceita snake_case (forma atual do `CardDef`) e camelCase.
 */
export async function fetchCardCatalog(signal?: AbortSignal): Promise<CardDef[]> {
  const body = await getJson('/api/catalog', signal)
  if (!Array.isArray(body)) return []
  return body
    .filter((item): item is CardDefWire => isCardDefWire(item))
    .map(normalizeCardDef)
}

function isCardDefWire(value: unknown): boolean {
  if (typeof value !== 'object' || value === null) return false
  const record = value as Record<string, unknown>
  return typeof record.id === 'number' && typeof record.name === 'string'
}

export function normalizeCardDef(wire: CardDefWire): CardDef {
  return {
    id: wire.id,
    name: wire.name,
    manaCost: (wire.mana_cost ?? wire.manaCost ?? []) as ManaCost,
    typeLine: wire.type_line ?? wire.typeLine ?? EMPTY_TYPE_LINE,
    colorOverride: wire.color_override ?? wire.colorOverride ?? null,
    power: wire.power ?? null,
    toughness: wire.toughness ?? null,
    loyalty: wire.loyalty ?? null,
    oracleText: wire.oracle_text ?? wire.oracleText ?? '',
    flavorText: wire.flavor_text ?? wire.flavorText ?? null,
    rarity: (wire.rarity ?? 'Common') as Rarity,
    setCode: wire.set_code ?? wire.setCode ?? '',
    collectorNumber: wire.collector_number ?? wire.collectorNumber ?? '',
    artist: wire.artist ?? null,
    artKey: wire.art_key ?? wire.artKey ?? null,
  }
}

function prettifyDeckId(id: string): string {
  return id
    .split(/[-_\s]+/)
    .filter((part) => part.length > 0)
    .map((part) => part[0].toUpperCase() + part.slice(1))
    .join(' ')
}

// ---------------------------------------------------------------------------
// Catálogo amplo (Scryfall) — `GET /api/cards`
// ---------------------------------------------------------------------------

/**
 * Um item de `GET /api/cards`. É o `CardSummary` de `mtg-db`: metadado para
 * busca e navegação, NÃO a IR que o motor executa (essa só vem em
 * `/api/cards/:oracle_id`). Campos em snake_case porque é o que o serde manda.
 */
export interface CardSummary {
  oracleId: string | null
  name: string
  manaCost: string
  manaValue: number
  /** Letras WUBRG, como o servidor serializa `Color`. */
  colors: readonly string[]
  typeLine: string
  power: number | null
  toughness: number | null
  rarity: string
  setCode: string
  oracleText: string
  /** `false` quando o compilador não traduziu o texto — a carta existe no
   *  catálogo, mas sem habilidade nenhuma e fora de qualquer deck. */
  playable: boolean
  unsupportedReason: string | null
  /** URL direta do CDN do Scryfall; `null` para carta curada em Lua. */
  imageArtCrop: string | null
  /** A carta inteira, com moldura e texto impressos. `art_crop` é só a arte —
   *  serve para a miniatura, não para quem quer ler a carta de perto. */
  imageNormal: string | null
}

/** Uma página de resultado. `total` é o tamanho do resultado inteiro. */
export interface CardPage {
  total: number
  limit: number
  offset: number
  items: CardSummary[]
}

/** Filtros de `GET /api/cards`. Campo ausente é filtro não aplicado. */
/**
 * Como o servidor compara as cores pedidas com a cor impressa da carta.
 * São os quatro modos do Scryfall.
 */
export type ColorMode = 'intersects' | 'exactly' | 'including' | 'atmost'

export interface CardSearch {
  text?: string
  /**
   * Só o texto de regras, sem o nome — o `o:` do Scryfall.
   *
   * Separado de `text` porque procurar "flying" na busca larga traz *Flying
   * Men* pelo nome, que não é o que quem procura habilidade quer.
   */
  oracle?: string
  /** Letras WUBRG. Vazio não filtra, exceto com `colorMode: 'exactly'`. */
  colors?: readonly string[]
  /** Ausente é `intersects`, o comportamento de antes de os modos existirem. */
  colorMode?: ColorMode
  playable?: boolean
  /**
   * Tipos de carta em minúsculas: `creature`, `instant`, `sorcery`, `artifact`,
   * `enchantment`, `planeswalker`, `land`, `battle`, `kindred`. Vazio não filtra.
   *
   * A rota casa por **algum** dos tipos, não por todos — `creature,land` traz
   * criaturas e terrenos, e não só o terreno-criatura.
   */
  types?: readonly string[]
  /** Custo de mana convertido exato. */
  manaValue?: number
  /** Custo de mana convertido máximo. Combina com `manaValue` se ambos vierem. */
  manaValueMax?: number
  /** Custo impresso, por substring: `{W}{W}` acha `{2}{W}{W}`. */
  manaCost?: string
  /** Substring da linha de tipo — é o que alcança subtipo ("Dragon"). */
  typeText?: string
  /** `common`, `uncommon`, `rare`, `mythic`. */
  rarity?: string
  /** Código de coleção, sem diferenciar caixa. */
  setCode?: string
  limit: number
  offset: number
}

const EMPTY_PAGE: CardPage = { total: 0, limit: 0, offset: 0, items: [] }

function asString(value: unknown, fallback = ''): string {
  return typeof value === 'string' ? value : fallback
}

function asNullableString(value: unknown): string | null {
  return typeof value === 'string' && value.length > 0 ? value : null
}

function asNumber(value: unknown, fallback = 0): number {
  return typeof value === 'number' && Number.isFinite(value) ? value : fallback
}

function asNullableNumber(value: unknown): number | null {
  return typeof value === 'number' && Number.isFinite(value) ? value : null
}

function normalizeCardSummary(value: unknown): CardSummary | null {
  if (typeof value !== 'object' || value === null) return null
  const r = value as Record<string, unknown>
  // Sem nome a carta não é renderizável nem identificável — descartar é melhor
  // que exibir um buraco na grade.
  if (typeof r.name !== 'string' || r.name.length === 0) return null
  return {
    oracleId: asNullableString(r.oracle_id),
    name: r.name,
    manaCost: asString(r.mana_cost),
    manaValue: asNumber(r.mana_value),
    colors: Array.isArray(r.colors) ? r.colors.filter((c): c is string => typeof c === 'string') : [],
    typeLine: asString(r.type_line),
    power: asNullableNumber(r.power),
    toughness: asNullableNumber(r.toughness),
    rarity: asString(r.rarity, 'common'),
    setCode: asString(r.set_code),
    oracleText: asString(r.oracle_text),
    playable: r.playable === true,
    unsupportedReason: asNullableString(r.unsupported_reason),
    imageArtCrop: asNullableString(r.image_art_crop),
    imageNormal: asNullableString(r.image_normal),
  }
}

/**
 * `GET /api/cards/:oracle_id` — uma carta com tudo que o banco sabe dela.
 *
 * O servidor devolve `CardSummary` achatado (`#[serde(flatten)]`) mais as
 * colunas que a listagem não paga: legalidade por formato, identidade de cor,
 * palavras-chave, layout e a **IR compilada** que o motor executa.
 */
export interface CardDetail extends CardSummary {
  /** Veredito do Scryfall por formato: `standard`, `modern`, `pauper`… O valor
   *  é o do Scryfall (`legal`, `not_legal`, `banned`, `restricted`). */
  legalities: Readonly<Record<string, string>>
  /** Letras WUBRG da identidade de cor — é ela, não `colors`, que manda no
   *  Commander (CR 903.4). Vazio para carta incolor. */
  colorIdentity: readonly string[]
  keywords: readonly string[]
  /** `normal`, `split`, `transform`, `adventure`… Ver `docs/ORACLE_COVERAGE.md`:
   *  layout multiface é a maior lacuna de IR aberta (882 cartas). */
  layout: string | null
}

/** Colunas TEXT que guardam JSON do Scryfall. Coluna ausente, malformada ou de
 *  carta curada em Lua vira o vazio — nunca derruba o painel. */
function parseJsonColumn(value: unknown): unknown {
  if (typeof value !== 'string' || value.length === 0) return null
  try {
    return JSON.parse(value) as unknown
  } catch {
    return null
  }
}

function asStringRecord(value: unknown): Record<string, string> {
  const parsed = parseJsonColumn(value)
  if (typeof parsed !== 'object' || parsed === null || Array.isArray(parsed)) return {}
  const out: Record<string, string> = {}
  for (const [key, entry] of Object.entries(parsed)) {
    if (typeof entry === 'string') out[key] = entry
  }
  return out
}

function asStringList(value: unknown): string[] {
  const parsed = parseJsonColumn(value)
  if (Array.isArray(parsed)) return parsed.filter((e): e is string => typeof e === 'string')
  // `color_identity` chega como "WU" em alguns registros e como ["W","U"] em
  // outros, porque a coluna guarda o que o Scryfall mandou na importação.
  if (typeof value === 'string' && /^[WUBRG]*$/.test(value)) return value.split('')
  return []
}

/**
 * Uma impressão: a mesma carta numa edição e arte específicas.
 *
 * `oracleId` é a REGRA e `printingId` é a ARTE. Trocar de impressão nunca troca
 * de carta — é por isso que duas artes do mesmo Lightning Bolt continuam
 * contando como a mesma carta na regra de 4 cópias. Ver `docs/DECK_EDITOR.md`.
 */
export interface Printing {
  printingId: string
  oracleId: string | null
  name: string
  setCode: string
  setName: string
  collectorNum: string
  releasedAt: string | null
  /** `showcase`, `extendedart`, `borderless`… separados por vírgula. */
  frameEffects: string | null
  promo: boolean
  imageArtCrop: string | null
  imageNormal: string | null
  artist: string | null
  /**
   * `nonfoil`, `foil`, `etched`: os acabamentos em que esta impressão existe.
   * `null` quando o catálogo foi carregado antes da coluna — "não sei", que a
   * interface não pode confundir com "não tem". Ver `card/acabamento.ts`.
   */
  finishes: readonly string[] | null
  /** `promo_types` do Scryfall; é aqui que mora o foil especial (`galaxyfoil`…). */
  promoTypes: readonly string[]
}

/** A lista separada por vírgula que `printings` guarda; vazia ou ausente é `null`. */
function listaPorVirgula(value: unknown): string[] | null {
  if (typeof value !== 'string') return null
  const itens = value
    .split(',')
    .map((item) => item.trim())
    .filter((item) => item.length > 0)
  return itens.length === 0 ? null : itens
}

function normalizePrinting(value: unknown): Printing | null {
  if (typeof value !== 'object' || value === null) return null
  const r = value as Record<string, unknown>
  if (typeof r.printing_id !== 'string') return null
  return {
    printingId: r.printing_id,
    oracleId: asNullableString(r.oracle_id),
    name: asString(r.name),
    setCode: asString(r.set_code),
    setName: asString(r.set_name),
    collectorNum: asString(r.collector_num),
    releasedAt: asNullableString(r.released_at),
    frameEffects: asNullableString(r.frame_effects),
    promo: r.promo === true,
    imageArtCrop: asNullableString(r.image_art_crop),
    imageNormal: asNullableString(r.image_normal),
    artist: asNullableString(r.artist),
    finishes: listaPorVirgula(r.finishes),
    promoTypes: listaPorVirgula(r.promo_types) ?? [],
  }
}

/**
 * Uma coleção onde a carta saiu, e quantas impressões ela tem lá.
 *
 * É o índice de navegação da galeria. Rolar 948 miniaturas de Forest para achar
 * a arte de uma coleção não é navegação; escolher a coleção é.
 */
export interface PrintingSet {
  setCode: string
  setName: string
  /** Lançamento da coleção — a data da impressão mais antiga dela. */
  releasedAt: string | null
  count: number
}

/**
 * As impressões devolvidas, quantas existem no recorte pedido e o índice de
 * coleções da carta inteira.
 *
 * `total` conta o **recorte** (com coleção escolhida, só aquela coleção); o
 * total geral é a soma de `sets`, que nunca é recortado. É o que permite a
 * galeria dizer "60 de 948" em vez de fingir que mostrou tudo.
 */
export interface PrintingPage {
  total: number
  items: readonly Printing[]
  sets: readonly PrintingSet[]
}

const PAGINA_VAZIA: PrintingPage = { total: 0, items: [], sets: [] }

function normalizePrintingSet(value: unknown): PrintingSet | null {
  if (typeof value !== 'object' || value === null) return null
  const r = value as Record<string, unknown>
  if (typeof r.set_code !== 'string' || r.set_code.length === 0) return null
  return {
    setCode: r.set_code,
    setName: asString(r.set_name),
    releasedAt: asNullableString(r.released_at),
    count: asNumber(r.count, 0),
  }
}

/**
 * O que se pergunta ao endpoint de impressões.
 *
 * Objeto e não lista de argumentos, e `setCode` **obrigatório**, porque a forma
 * anterior — um `setCode?` opcional depois do `signal` — já custou um bug mudo:
 * o seletor de arte do editor chamava com três argumentos, o TypeScript não
 * reclamava (o quarto era opcional) e a galeria ficava sem recorte por coleção
 * sem nunca falhar. Exigir `null` explícito para "todas as coleções" transforma
 * o esquecimento em erro de compilação.
 */
export interface ConsultaDeImpressoes {
  oracleId: string | null
  name: string
  /** Recorta numa coleção; `null` traz todas. */
  setCode: string | null
  signal?: AbortSignal
}

/**
 * `GET /api/cards/:oracle_id/printings` — as outras artes da mesma carta.
 *
 * `oracleId` nulo vira o coringa `-` no caminho e o nome vai por query: carta
 * curada em Lua entra no catálogo sem `oracle_id`, e sem essa queda ela nunca
 * mostraria arte alternativa nenhuma.
 */
export async function fetchPrintings({
  oracleId,
  name,
  setCode,
  signal,
}: ConsultaDeImpressoes): Promise<PrintingPage> {
  const caminho = `/api/cards/${encodeURIComponent(oracleId ?? '-')}/printings`
  let busca = `?name=${encodeURIComponent(name)}`
  if (setCode !== null) busca += `&set=${encodeURIComponent(setCode)}`
  const body = await getJson(caminho + busca, signal)
  if (typeof body !== 'object' || body === null) return PAGINA_VAZIA
  const r = body as Record<string, unknown>
  const items = Array.isArray(r.items)
    ? r.items.map(normalizePrinting).filter((p): p is Printing => p !== null)
    : []
  const sets = Array.isArray(r.sets)
    ? r.sets.map(normalizePrintingSet).filter((s): s is PrintingSet => s !== null)
    : []
  return { total: asNumber(r.total, items.length), items, sets }
}

export async function fetchCardDetail(oracleId: string, signal?: AbortSignal): Promise<CardDetail> {
  const body = await getJson(`/api/cards/${encodeURIComponent(oracleId)}`, signal)
  const summary = normalizeCardSummary(body)
  if (summary === null) throw new Error(`carta sem nome utilizável: ${oracleId}`)
  const r = body as Record<string, unknown>
  return {
    ...summary,
    legalities: asStringRecord(r.legalities),
    colorIdentity: asStringList(r.color_identity),
    keywords: asStringList(r.keywords),
    layout: asNullableString(r.layout),
  }
}

/**
 * `GET /api/cards` — busca paginada no catálogo inteiro (~32 mil cartas).
 *
 * O servidor limita `limit` a 200 e responde 400 em parâmetro malformado, então
 * o erro sobe para quem chamou em vez de virar página vazia silenciosa.
 */
export async function fetchCardPage(search: CardSearch, signal?: AbortSignal): Promise<CardPage> {
  const params = new URLSearchParams()
  const text = search.text?.trim() ?? ''
  if (text.length > 0) params.set('q', text)
  if (search.colors !== undefined && search.colors.length > 0) params.set('colors', search.colors.join(','))
  if (search.playable !== undefined) params.set('playable', String(search.playable))
  if (search.types !== undefined && search.types.length > 0) params.set('type', search.types.join(','))
  if (search.manaValue !== undefined) params.set('mv', String(search.manaValue))
  if (search.manaValueMax !== undefined) params.set('mvmax', String(search.manaValueMax))
  const oracle = search.oracle?.trim() ?? ''
  if (oracle.length > 0) params.set('o', oracle)
  if (search.colorMode !== undefined && search.colorMode !== 'intersects') {
    params.set('cmode', search.colorMode)
  }
  const custo = search.manaCost?.trim() ?? ''
  if (custo.length > 0) params.set('cost', custo)
  const linha = search.typeText?.trim() ?? ''
  if (linha.length > 0) params.set('tl', linha)
  const rar = search.rarity?.trim() ?? ''
  if (rar.length > 0) params.set('rarity', rar)
  const set = search.setCode?.trim() ?? ''
  if (set.length > 0) params.set('set', set)
  params.set('limit', String(search.limit))
  params.set('offset', String(search.offset))

  const body = await getJson(`/api/cards?${params.toString()}`, signal)
  if (typeof body !== 'object' || body === null) return EMPTY_PAGE
  const r = body as Record<string, unknown>
  const items = Array.isArray(r.items)
    ? r.items.map(normalizeCardSummary).filter((c): c is CardSummary => c !== null)
    : []
  return {
    total: asNumber(r.total),
    limit: asNumber(r.limit, search.limit),
    offset: asNumber(r.offset, search.offset),
    items,
  }
}

/** `GET /api/stats` — os números do catálogo inteiro, curadas incluídas. */
export interface CatalogStats {
  total: number
  playable: number
  unsupported: number
}

export async function fetchCatalogStats(signal?: AbortSignal): Promise<CatalogStats> {
  const body = await getJson('/api/stats', signal)
  if (typeof body !== 'object' || body === null) return { total: 0, playable: 0, unsupported: 0 }
  const r = body as Record<string, unknown>
  return {
    total: asNumber(r.total),
    playable: asNumber(r.playable),
    unsupported: asNumber(r.unsupported),
  }
}
