/**
 * Acabamento da carta: normal, foil, etched e os foils especiais.
 *
 * Só apresentação. Como a impressão (`printingId`), o acabamento fica FORA da
 * identidade da carta e o motor nunca o vê — um Lightning Bolt galaxy foil joga
 * igual a um comum. Ver `docs/DECK_EDITOR.md`.
 *
 * # De onde vem
 *
 * O Scryfall separa duas coisas, e as duas vêm do catálogo
 * (`printings.finishes` e `printings.promo_types`):
 *
 * - `finishes`: em que acabamento a impressão existe no papel — `nonfoil`,
 *   `foil`, `etched`. Só isso.
 * - `promo_types`: entre muitas outras coisas (`prerelease`, `boosterfun`…), QUAL
 *   foil é o `foil` daquela impressão: `galaxyfoil`, `surgefoil`, `textured`…
 *
 * Uma impressão `galaxyfoil` com `finishes: ["foil"]` não tem um foil comum E um
 * galaxy: o foil dela É o galaxy. É por isso que a opção oferecida sai do par, e
 * não de `finishes` sozinho. Os nomes conferidos estão no `default_cards` de
 * 12/10/2026 (116.749 impressões).
 *
 * # O que é gravado
 *
 * O id gravado no deck é o próprio vocabulário do Scryfall (`foil`, `etched`,
 * `galaxyfoil`…) e `null` para o normal: o normal é a ausência de acabamento, e
 * baralho salvo antes desta feature já está nesse estado sem migrar nada.
 */

/** `foil`, `etched` ou um foil especial do Scryfall (`galaxyfoil`, …). */
export type Acabamento = string

/**
 * O desenho da camada de brilho (`foil.css`). Vários tipos do Scryfall
 * compartilham um desenho quando são o mesmo efeito no papel; os que não têm
 * desenho próprio caem no `tradicional`.
 */
export type EstiloDeFoil =
  | 'tradicional'
  | 'etched'
  | 'galaxy'
  | 'surge'
  | 'textured'
  | 'halo'
  | 'confetti'
  | 'doublerainbow'
  | 'oilslick'
  | 'gilded'
  | 'ripple'
  | 'fracture'
  | 'neon'

export type CategoriaDeAcabamento = 'normal' | 'foil' | 'etched'

export interface OpcaoDeAcabamento {
  /** O que vai para o deck; `null` é o normal. */
  id: Acabamento | null
  categoria: CategoriaDeAcabamento
  /** Nome curto para o chip e para a lista: "Galaxy foil". */
  rotulo: string
  /** `null` = sem brilho nenhum. */
  estilo: EstiloDeFoil | null
}

interface FoilEspecial {
  tipo: string
  rotulo: string
  estilo: EstiloDeFoil
}

/**
 * Os `promo_types` que dizem qual é o foil da impressão, na ordem em que
 * desempatam: impressão com dois (raro) fica com o primeiro desta lista.
 *
 * Quem não tem desenho próprio usa o do efeito mais parecido no papel, e o que
 * não se parece com nada cai no `tradicional`. Promo de evento (`prerelease`,
 * `stamped`, `serialized`…) não é acabamento e fica de fora: o foil dela é o
 * comum, e o nome continua "Foil".
 */
const FOILS_ESPECIAIS: readonly FoilEspecial[] = [
  { tipo: 'galaxyfoil', rotulo: 'Galaxy foil', estilo: 'galaxy' },
  { tipo: 'cosmicfoil', rotulo: 'Cosmic foil', estilo: 'galaxy' },
  { tipo: 'singularityfoil', rotulo: 'Singularity foil', estilo: 'galaxy' },
  { tipo: 'surgefoil', rotulo: 'Surge foil', estilo: 'surge' },
  { tipo: 'doublerainbow', rotulo: 'Double rainbow', estilo: 'doublerainbow' },
  { tipo: 'oilslick', rotulo: 'Oil slick', estilo: 'oilslick' },
  { tipo: 'halofoil', rotulo: 'Halo foil', estilo: 'halo' },
  { tipo: 'confettifoil', rotulo: 'Confetti foil', estilo: 'confetti' },
  { tipo: 'dazzlefoil', rotulo: 'Dazzle foil', estilo: 'confetti' },
  { tipo: 'textured', rotulo: 'Textured foil', estilo: 'textured' },
  { tipo: 'raisedfoil', rotulo: 'Raised foil', estilo: 'textured' },
  { tipo: 'embossed', rotulo: 'Embossed foil', estilo: 'textured' },
  { tipo: 'dragonscalefoil', rotulo: 'Dragonscale foil', estilo: 'textured' },
  { tipo: 'stepandcompleat', rotulo: 'Step-and-compleat', estilo: 'textured' },
  { tipo: 'gilded', rotulo: 'Gilded foil', estilo: 'gilded' },
  { tipo: 'gleaminggold', rotulo: 'Gleaming gold', estilo: 'gilded' },
  { tipo: 'ripplefoil', rotulo: 'Ripple foil', estilo: 'ripple' },
  { tipo: 'fracturefoil', rotulo: 'Fracture foil', estilo: 'fracture' },
  { tipo: 'facetfoil', rotulo: 'Facet foil', estilo: 'fracture' },
  { tipo: 'neonink', rotulo: 'Neon ink', estilo: 'neon' },
  { tipo: 'invisibleink', rotulo: 'Invisible ink', estilo: 'neon' },
  { tipo: 'silverfoil', rotulo: 'Silver foil', estilo: 'etched' },
  { tipo: 'rainbowfoil', rotulo: 'Rainbow foil', estilo: 'tradicional' },
  { tipo: 'manafoil', rotulo: 'Mana foil', estilo: 'tradicional' },
  { tipo: 'firstplacefoil', rotulo: 'First place foil', estilo: 'tradicional' },
  { tipo: 'chocobotrackfoil', rotulo: 'Chocobo track foil', estilo: 'tradicional' },
]

const ESPECIAL_POR_TIPO: ReadonlyMap<string, FoilEspecial> = new Map(
  FOILS_ESPECIAIS.map((f) => [f.tipo, f]),
)

const NORMAL: OpcaoDeAcabamento = { id: null, categoria: 'normal', rotulo: 'Normal', estilo: null }
const FOIL: OpcaoDeAcabamento = { id: 'foil', categoria: 'foil', rotulo: 'Foil', estilo: 'tradicional' }
const ETCHED: OpcaoDeAcabamento = { id: 'etched', categoria: 'etched', rotulo: 'Etched', estilo: 'etched' }

function opcaoEspecial(f: FoilEspecial): OpcaoDeAcabamento {
  return { id: f.tipo, categoria: 'foil', rotulo: f.rotulo, estilo: f.estilo }
}

/**
 * Os acabamentos em que esta impressão existe, na ordem do Scryfall (normal,
 * foil, etched), ou `null` quando o catálogo não sabe.
 *
 * `null` e lista vazia são coisas diferentes para quem desenha: `null` é banco
 * carregado antes da coluna existir, e a interface diz "o catálogo não sabe",
 * nunca "esta impressão não tem foil" — seria afirmar o que ninguém conferiu.
 */
export function opcoesDeAcabamento(
  finishes: readonly string[] | null,
  promoTypes: readonly string[],
): readonly OpcaoDeAcabamento[] | null {
  if (finishes === null || finishes.length === 0) return null
  const especial = FOILS_ESPECIAIS.find((f) => promoTypes.includes(f.tipo))
  const saida: OpcaoDeAcabamento[] = []
  if (finishes.includes('nonfoil')) saida.push(NORMAL)
  if (finishes.includes('foil')) saida.push(especial === undefined ? FOIL : opcaoEspecial(especial))
  if (finishes.includes('etched')) saida.push(ETCHED)
  return saida.length === 0 ? null : saida
}

/**
 * O acabamento que distingue a impressão numa grade de artes: um foil especial
 * ou o etched. Foil comum não conta — quase toda carta moderna tem, e marcar
 * todas seria marcar nenhuma.
 */
export function acabamentoQueDestaca(
  opcoes: readonly OpcaoDeAcabamento[] | null,
): OpcaoDeAcabamento | null {
  if (opcoes === null) return null
  return opcoes.find((o) => o.id !== null && o.id !== 'foil') ?? null
}

/**
 * A opção de um acabamento JÁ gravado, sem precisar da impressão — é o que a
 * lista do deck e a mesa usam. `null` é o normal; id desconhecido também vira
 * normal, porque brilho inventado é pior do que brilho nenhum.
 */
export function opcaoDoAcabamento(id: Acabamento | null): OpcaoDeAcabamento {
  if (id === null) return NORMAL
  if (id === 'foil') return FOIL
  if (id === 'etched') return ETCHED
  const especial = ESPECIAL_POR_TIPO.get(id)
  return especial === undefined ? NORMAL : opcaoEspecial(especial)
}

/** O desenho da camada de brilho; `null` quando a carta não brilha. */
export function estiloDoAcabamento(id: Acabamento | null): EstiloDeFoil | null {
  return opcaoDoAcabamento(id).estilo
}

/**
 * O que veio do `localStorage` é entrada hostil como qualquer outra: só um id
 * que este módulo conhece passa. `nonfoil` vira `null` (o normal é a ausência).
 */
export function normalizarAcabamento(valor: unknown): Acabamento | null {
  if (typeof valor !== 'string') return null
  if (valor === 'foil' || valor === 'etched') return valor
  return ESPECIAL_POR_TIPO.has(valor) ? valor : null
}

/**
 * O acabamento depois de trocar de impressão.
 *
 * Quem escolheu foil e troca de arte quer continuar com foil, se a nova
 * impressão tiver foil — mesmo que o foil dela seja outro (o "foil" de uma
 * impressão surge É o surge foil). Se a nova não tem aquela categoria, fica a
 * primeira que ela tem: impressão que só saiu em foil não pode virar normal,
 * porque essa carta nunca existiu. Sem dado do catálogo, normal.
 */
export function acabamentoAoTrocarDeImpressao(
  atual: Acabamento | null,
  opcoes: readonly OpcaoDeAcabamento[] | null,
): Acabamento | null {
  if (opcoes === null || opcoes.length === 0) return null
  const categoria = opcaoDoAcabamento(atual).categoria
  const mesma = opcoes.find((o) => o.categoria === categoria)
  return (mesma ?? opcoes[0]).id
}
