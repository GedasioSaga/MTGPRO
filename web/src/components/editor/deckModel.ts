/**
 * O baralho em construção e as contas que o jogador usa para decidir.
 *
 * Tudo aqui é função pura sobre dados — nenhuma leitura de rede, nenhum acesso
 * a `localStorage`, nenhum React. É o que permite conferir curva, cópias e
 * identidade de cor sem montar a tela.
 */
import type { Acabamento } from '../card/acabamento'

/**
 * Uma carta do catálogo, no recorte que o editor precisa.
 *
 * `chave` é a identidade de **regra**, e é o `oracle_id` do Scryfall quando ele
 * existe. Nunca a impressão: duas artes da mesma carta são a mesma carta na
 * regra de 4 cópias e no singleton do Commander. Ver `docs/DECK_EDITOR.md`.
 * Carta curada em Lua entra no catálogo sem `oracle_id`, e aí a chave cai no
 * nome — que é UNIQUE na tabela `cards`, então continua identificando uma só.
 */
export interface CartaCatalogo {
  chave: string
  oracleId: string | null
  nome: string
  manaCost: string
  manaValue: number
  /** Letras WUBRG do custo. */
  colors: readonly string[]
  /** Letras WUBRG da identidade — CR 903.4, inclui cor citada no texto. */
  colorIdentity: readonly string[]
  typeLine: string
  rarity: string
  setCode: string
  /** `false` quando o motor não sabe jogar a carta. */
  playable: boolean
  unsupportedReason: string | null
  imageArtCrop: string | null
  imageNormal: string | null
  /**
   * Texto de regras, para a previa mostrar o que a carta FAZ e nao so a arte.
   *
   * Vazio quando a carta veio de um baralho salvo antes deste campo existir —
   * a previa entao mostra so a imagem, que e degradacao honesta. Buscar o texto
   * no hover seria uma requisicao por linha atravessada.
   */
  oracleText: string
  /**
   * Poder e resistência impressos, para o rodapé da prévia. Opcionais porque
   * baralho salvo antes deste campo não os tem — a prévia então só não mostra.
   */
  power?: number | null
  toughness?: number | null
  /** Veredito do Scryfall por formato: `legal`, `not_legal`, `banned`… */
  legalities: Readonly<Record<string, string>>
  /**
   * A carta veio de uma lista (texto colado, `.dck` do Forge) e o catálogo
   * ainda não a conhece. Fica no baralho PELO NOME, sem imagem nem texto, e
   * conta no tamanho: carta nova sempre chega antes do catálogo, e descartá-la
   * em silêncio entregava deck de 99 (achado de 02/12/2026). O Forge a joga
   * pelo nome; o MTGPRO a recusa como carta sem regras (`playable: false`).
   * Ausente é "do catálogo". Ver `cartaForaDoCatalogo`.
   */
  foraDoCatalogo?: boolean
}

/** Prefixo da chave da carta fora do catálogo: não colide com `oracle_id` nem com nome de carta curada. */
const PREFIXO_FORA_DO_CATALOGO = 'fora-do-catalogo:'

/** O motivo no `title` do selo "fora do catálogo" da lista do deck. */
export const MOTIVO_FORA_DO_CATALOGO = 'fora do catálogo: o MTGPRO ainda não conhece esta carta'

/**
 * A carta que o catálogo não conhece, só com o nome. Sem custo, cor, tipo nem
 * legalidade — a validação lê isso como "não sei", nunca como "ilegal"
 * (`deckValidation.ts`).
 */
export function cartaForaDoCatalogo(nome: string): CartaCatalogo {
  return {
    chave: `${PREFIXO_FORA_DO_CATALOGO}${nome.toLowerCase()}`,
    oracleId: null,
    nome,
    manaCost: '',
    manaValue: 0,
    colors: [],
    colorIdentity: [],
    typeLine: '',
    rarity: '',
    setCode: '',
    playable: false,
    unsupportedReason: MOTIVO_FORA_DO_CATALOGO,
    imageArtCrop: null,
    imageNormal: null,
    oracleText: '',
    legalities: {},
    foraDoCatalogo: true,
  }
}

/**
 * De onde o baralho foi importado e como ele era ao chegar. É o que deixa uma
 * nova importação substituir só o que o jogador não mexeu
 * (`planoDoForge.ts`).
 */
export interface OrigemDaImportacao {
  /** `.dck` do Forge, deck pronto de Commander ou deck médio do EDHREC. */
  origem: 'forge' | 'precon' | 'edhrec'
  /** O arquivo `.dck` (ou do deck pronto, ou o slug do EDHREC) de onde veio. */
  arquivo: string
  /** `assinaturaDoBaralho` do baralho como foi gravado na importação. */
  assinatura: string
  importadoEm: string
}

/** Onde a carta está no baralho. */
export type Zona = 'principal' | 'reserva' | 'comandante'

export interface EntradaDeck {
  carta: CartaCatalogo
  quantidade: number
  /**
   * Impressão escolhida para exibição. Fica FORA da identidade de propósito:
   * trocar a arte não pode trocar a carta.
   */
  printingId: string | null
  /** Imagem da impressão escolhida; `null` usa a padrão da carta. */
  imagemEscolhida: string | null
  /**
   * Acabamento escolhido entre os que a impressão tem (`foil`, `galaxyfoil`…).
   * `null` ou ausente é o normal — baralho salvo antes deste campo continua
   * abrindo, sem brilho. Fora da identidade como a impressão: o motor nunca o
   * vê. Vocabulário e regras em `card/acabamento.ts`.
   */
  acabamento?: Acabamento | null
}

export interface Baralho {
  id: string
  nome: string
  /** Slug do formato, como `GET /api/formats` o nomeia. */
  formato: string
  principal: readonly EntradaDeck[]
  reserva: readonly EntradaDeck[]
  /** CR 903.3 — zona própria, fora do deck principal. */
  comandante: EntradaDeck | null
  atualizadoEm: string
  /**
   * Estrela da grade de baralhos. Opcional porque baralho salvo antes deste
   * campo não o tem — ausente é "não favorito".
   */
  favorito?: boolean
  /**
   * Chave da carta escolhida para a capa da caixa. Ausente (ou carta que saiu
   * do baralho) cai na regra padrão de `capaDoBaralho.ts`.
   */
  capa?: string | null
  /** Ausente em baralho montado aqui; presente no que veio do Forge. */
  importacao?: OrigemDaImportacao
}

/** Teto de cópias que a interface aceita digitar; acima disso é engano. */
export const MAX_COPIAS_ABSOLUTO = 99

export function chaveDaCarta(oracleId: string | null, nome: string): string {
  return oracleId ?? nome.toLowerCase()
}

export function baralhoVazio(formato: string): Baralho {
  return {
    id: novoId(),
    nome: 'Novo baralho',
    formato,
    principal: [],
    reserva: [],
    comandante: null,
    atualizadoEm: new Date().toISOString(),
  }
}

/**
 * Identificador local do baralho. `crypto.randomUUID` existe em todo navegador
 * que roda esta aplicação; o sufixo de tempo é a queda para contexto sem
 * `crypto` (arquivo aberto por `file://` em navegador antigo).
 */
function novoId(): string {
  if (typeof crypto !== 'undefined' && typeof crypto.randomUUID === 'function') {
    return crypto.randomUUID()
  }
  return `deck-${Date.now().toString(36)}-${Math.floor(Math.random() * 1e6).toString(36)}`
}

function comCarimbo(baralho: Baralho, mudanca: Partial<Baralho>): Baralho {
  return { ...baralho, ...mudanca, atualizadoEm: new Date().toISOString() }
}

export function entradasDa(baralho: Baralho, zona: Zona): readonly EntradaDeck[] {
  if (zona === 'principal') return baralho.principal
  if (zona === 'reserva') return baralho.reserva
  return baralho.comandante === null ? [] : [baralho.comandante]
}

/**
 * Quantas cópias da carta o baralho INTEIRO tem — principal, reserva e
 * comandante somados.
 *
 * CR 100.4a: o sideboard conta para o limite de quatro. `mtg-format` não
 * enxerga sideboard nenhum (a `DeckList` do servidor não tem essa zona), então
 * quem precisa acertar essa conta é o editor. Contar a menos deixaria montar um
 * deck que nenhuma mesa aceitaria.
 */
export function copiasNoBaralho(baralho: Baralho, chave: string): number {
  const soma = (entradas: readonly EntradaDeck[]): number =>
    entradas.reduce((total, e) => (e.carta.chave === chave ? total + e.quantidade : total), 0)
  return (
    soma(baralho.principal) +
    soma(baralho.reserva) +
    (baralho.comandante?.carta.chave === chave ? baralho.comandante.quantidade : 0)
  )
}

/**
 * Cópias de TODAS as cartas do baralho numa passada só — mesma conta de
 * `copiasNoBaralho` (principal, reserva e comandante), indexada pela chave.
 *
 * Existe para a validação: chamar `copiasNoBaralho` uma vez por carta distinta
 * relia o baralho inteiro a cada carta, e o lobby valida todo baralho salvo em
 * todo formato ao abrir.
 */
export function contarCopiasPorChave(baralho: Baralho): Map<string, number> {
  const contagem = new Map<string, number>()
  const somar = (entrada: EntradaDeck): void => {
    const chave = entrada.carta.chave
    contagem.set(chave, (contagem.get(chave) ?? 0) + entrada.quantidade)
  }
  for (const entrada of baralho.principal) somar(entrada)
  for (const entrada of baralho.reserva) somar(entrada)
  if (baralho.comandante !== null) somar(baralho.comandante)
  return contagem
}

/**
 * Soma da zona. O comandante conta como uma carta do deck (CR 903.5a: são 100
 * com ele dentro), então `tamanhoDoDeck` o inclui e a reserva fica de fora.
 */
export function totalDaZona(entradas: readonly EntradaDeck[]): number {
  return entradas.reduce((total, e) => total + e.quantidade, 0)
}

export function tamanhoDoDeck(baralho: Baralho): number {
  return totalDaZona(baralho.principal) + (baralho.comandante === null ? 0 : 1)
}

/**
 * Acrescenta cópias. O limite duro é o do formato, aplicado por quem chama —
 * aqui só o teto absoluto impede um número que não é deck, é engano de digitação.
 */
export function adicionar(
  baralho: Baralho,
  zona: Zona,
  carta: CartaCatalogo,
  quantidade = 1,
): Baralho {
  if (quantidade <= 0) return baralho
  if (zona === 'comandante') return definirComandante(baralho, carta)

  const atual = entradasDa(baralho, zona)
  const indice = atual.findIndex((e) => e.carta.chave === carta.chave)
  let proximo: EntradaDeck[]
  if (indice >= 0) {
    proximo = atual.map((e, i) =>
      i === indice
        ? { ...e, quantidade: Math.min(MAX_COPIAS_ABSOLUTO, e.quantidade + quantidade) }
        : e,
    )
  } else {
    proximo = [
      ...atual,
      {
        carta,
        quantidade: Math.min(MAX_COPIAS_ABSOLUTO, quantidade),
        printingId: null,
        imagemEscolhida: null,
      },
    ]
  }
  return comCarimbo(baralho, zona === 'principal' ? { principal: proximo } : { reserva: proximo })
}

export function remover(baralho: Baralho, zona: Zona, chave: string, quantidade = 1): Baralho {
  if (zona === 'comandante') return comCarimbo(baralho, { comandante: null })

  const proximo = entradasDa(baralho, zona)
    .map((e) => (e.carta.chave === chave ? { ...e, quantidade: e.quantidade - quantidade } : e))
    .filter((e) => e.quantidade > 0)
  return comCarimbo(baralho, zona === 'principal' ? { principal: proximo } : { reserva: proximo })
}

/** Move uma cópia entre principal e reserva sem passar pelo zero. */
export function mover(baralho: Baralho, de: Zona, para: Zona, chave: string): Baralho {
  const entrada = entradasDa(baralho, de).find((e) => e.carta.chave === chave)
  if (entrada === undefined) return baralho
  return adicionar(remover(baralho, de, chave, 1), para, entrada.carta, 1)
}

/**
 * CR 903.3 — o comandante ocupa uma zona só dele, e é sempre uma cópia. Trocar
 * de comandante devolve o anterior ao deck principal seria adivinhação; ele
 * simplesmente sai, e quem trocou decide se o quer na lista.
 */
export function definirComandante(baralho: Baralho, carta: CartaCatalogo | null): Baralho {
  if (carta === null) return comCarimbo(baralho, { comandante: null })
  return comCarimbo(baralho, {
    comandante: { carta, quantidade: 1, printingId: null, imagemEscolhida: null },
    // A mesma carta no deck e na zona de comando seriam duas cópias num
    // formato singleton — tirar do principal é o que o jogador quis dizer.
    principal: baralho.principal.filter((e) => e.carta.chave !== carta.chave),
  })
}

/**
 * Registra a arte escolhida sem tocar em quantidade nem em identidade.
 *
 * O acabamento vai junto porque pertence à impressão: o foil de uma impressão
 * não existe na outra. Quem chama decide qual (`acabamentoAoTrocarDeImpressao`);
 * sem dizer, a carta volta ao normal em vez de herdar um foil que a nova arte
 * talvez nunca teve.
 */
export function escolherImpressao(
  baralho: Baralho,
  zona: Zona,
  chave: string,
  printingId: string | null,
  imagem: string | null,
  acabamento: Acabamento | null = null,
): Baralho {
  return trocarNaZona(baralho, zona, chave, (e) => ({
    ...e,
    printingId,
    imagemEscolhida: imagem,
    acabamento,
  }))
}

/** Troca só o acabamento, mantendo a impressão. */
export function escolherAcabamento(
  baralho: Baralho,
  zona: Zona,
  chave: string,
  acabamento: Acabamento | null,
): Baralho {
  return trocarNaZona(baralho, zona, chave, (e) => ({ ...e, acabamento }))
}

function trocarNaZona(
  baralho: Baralho,
  zona: Zona,
  chave: string,
  mudar: (e: EntradaDeck) => EntradaDeck,
): Baralho {
  const trocar = (e: EntradaDeck): EntradaDeck => (e.carta.chave === chave ? mudar(e) : e)
  if (zona === 'comandante') {
    if (baralho.comandante === null) return baralho
    return comCarimbo(baralho, { comandante: trocar(baralho.comandante) })
  }
  const proximo = entradasDa(baralho, zona).map(trocar)
  return comCarimbo(baralho, zona === 'principal' ? { principal: proximo } : { reserva: proximo })
}

/**
 * Troca os dados da carta em todas as zonas, mantendo quantidade e arte.
 *
 * É como a versão completa (com `legalities` e `color_identity`) alcança uma
 * carta que entrou pelo resumo da busca: adicionar espera a resposta do
 * servidor seria um clique que não responde, então a carta entra com o que a
 * grade já sabia e melhora quando o `lookup` volta.
 */
export function atualizarCarta(baralho: Baralho, carta: CartaCatalogo): Baralho {
  const trocar = (e: EntradaDeck): EntradaDeck =>
    e.carta.chave === carta.chave ? { ...e, carta } : e
  return {
    ...baralho,
    principal: baralho.principal.map(trocar),
    reserva: baralho.reserva.map(trocar),
    comandante: baralho.comandante === null ? null : trocar(baralho.comandante),
  }
}

export function renomear(baralho: Baralho, nome: string): Baralho {
  return comCarimbo(baralho, { nome })
}

export function trocarFormato(baralho: Baralho, formato: string): Baralho {
  return comCarimbo(baralho, { formato })
}

/** Escolhe a carta da capa; `null` volta para a regra padrão. */
export function usarComoCapa(baralho: Baralho, chave: string | null): Baralho {
  return comCarimbo(baralho, { capa: chave })
}

// ---------------------------------------------------------------------------
// As três contas que decidem um deck: curva, tipos e identidade
// ---------------------------------------------------------------------------

/** Última coluna da curva; tudo daí para cima entra junto. */
export const TOPO_DA_CURVA = 7

export interface ColunaCurva {
  /** Custo convertido. `TOPO_DA_CURVA` acumula "7 ou mais". */
  manaValue: number
  total: number
}

/**
 * Curva de mana do deck principal, terrenos fora.
 *
 * Terreno não tem custo e entraria inteiro na coluna zero, achatando o desenho
 * da curva justamente onde ele deveria informar — 24 terrenos viram uma barra
 * que esmaga todas as outras.
 */
export function curvaDeMana(entradas: readonly EntradaDeck[]): ColunaCurva[] {
  const colunas: ColunaCurva[] = []
  for (let mv = 0; mv <= TOPO_DA_CURVA; mv += 1) colunas.push({ manaValue: mv, total: 0 })
  for (const entrada of entradas) {
    if (ehTerreno(entrada.carta)) continue
    const indice = Math.min(TOPO_DA_CURVA, Math.max(0, Math.round(entrada.carta.manaValue)))
    colunas[indice].total += entrada.quantidade
  }
  return colunas
}

/** Ordem em que os tipos aparecem no painel — a mesma de todo deck builder. */
export const TIPOS_CONTADOS = [
  'Criatura',
  'Instantâneo',
  'Feitiço',
  'Encantamento',
  'Artefato',
  'Planeswalker',
  'Terreno',
  'Outro',
] as const

export type TipoContado = (typeof TIPOS_CONTADOS)[number]

/**
 * A linha de tipo vem em inglês do Scryfall (`Legendary Creature — Elf Druid`).
 * A ordem do teste importa: um artefato-criatura conta como criatura, que é
 * onde o jogador espera vê-lo.
 */
export function tipoPrincipal(carta: CartaCatalogo): TipoContado {
  const linha = carta.typeLine.toLowerCase()
  if (linha.includes('creature')) return 'Criatura'
  if (linha.includes('land')) return 'Terreno'
  if (linha.includes('instant')) return 'Instantâneo'
  if (linha.includes('sorcery')) return 'Feitiço'
  if (linha.includes('planeswalker')) return 'Planeswalker'
  if (linha.includes('enchantment')) return 'Encantamento'
  if (linha.includes('artifact')) return 'Artefato'
  return 'Outro'
}

export function ehTerreno(carta: CartaCatalogo): boolean {
  return carta.typeLine.toLowerCase().includes('land')
}

export function ehTerrenoBasico(carta: CartaCatalogo): boolean {
  const linha = carta.typeLine.toLowerCase()
  return linha.includes('basic') && linha.includes('land')
}

/** Os números que o texto de regras escreve por extenso no limite de cópias. */
const NUMERO_POR_EXTENSO: ReadonlyMap<string, number> = new Map([
  ['one', 1],
  ['two', 2],
  ['three', 3],
  ['four', 4],
  ['five', 5],
  ['six', 6],
  ['seven', 7],
  ['eight', 8],
  ['nine', 9],
  ['ten', 10],
])

const FRASE_DE_LIMITE = 'A deck can have '
const LIMITE_QUALQUER_NUMERO = /A deck can have any number of cards named /
const LIMITE_SO_UMA = /A deck can have only one card named /
const LIMITE_ATE = /A deck can have up to ([a-z]+) cards named /

/**
 * O limite de cópias que o PRÓPRIO texto da carta impõe, trocando o do formato
 * (CR 100.2a: "…unless a card's rules text says otherwise").
 *
 * - `Infinity` — "any number of cards named X" (Relentless Rats, Shadowborn
 *   Apostle, Persistent Petitioners, Dragon's Approach, Rat Colony…);
 * - o número — "up to nine cards named X" (Nazgûl), "up to seven…" (Seven
 *   Dwarves), "only one card named X" (Once More with Feeling);
 * - `null` — o texto não fala de limite, ou fala num número que esta tabela
 *   não lê. Aí vale o limite do formato: errar para o lado de avisar é melhor
 *   que liberar cópias que a mesa recusaria.
 *
 * Texto vazio (carta salva antes de `oracleText` existir) também dá `null`.
 */
export function limiteDeCopiasDoTexto(oracleText: string): number | null {
  // Filtro barato antes das regex: quase nenhuma carta tem a frase, e a
  // validação do lobby roda isto para todo baralho em todo formato.
  if (!oracleText.includes(FRASE_DE_LIMITE)) return null
  if (LIMITE_QUALQUER_NUMERO.test(oracleText)) return Number.POSITIVE_INFINITY
  if (LIMITE_SO_UMA.test(oracleText)) return 1
  const ate = LIMITE_ATE.exec(oracleText)
  if (ate === null) return null
  // `?? null`: número por extenso fora da tabela é "não sei ler", não erro.
  return NUMERO_POR_EXTENSO.get(ate[1]) ?? null
}

/**
 * CR 903.3: quem pode ser comandante. Espelha o `CardRules.canBeCommander` do
 * Forge, que é quem joga a mesa, para o editor não recusar o que o motor aceita
 * (Jace, Multiverse Architect) nem oferecer o que ele recusa (Jace, Reality
 * Sculptor). Vale a face da frente, como o `mainPart` do Forge: a carta com a
 * frase "can be your commander", o Background (o par dele o Forge confere na
 * mesa), e a lendária que é criatura, veículo ou nave com P/T impresso.
 */
export function podeSerComandante(carta: Pick<CartaCatalogo, 'typeLine' | 'oracleText' | 'power'>): boolean {
  if (carta.oracleText.toLowerCase().includes('can be your commander')) return true
  const frente = carta.typeLine.split(' // ')[0].toLowerCase()
  const [tipos, subtipos = ''] = frente.split('—')
  if (/\bbackground\b/.test(subtipos)) return true
  if (!/\blegendary\b/.test(tipos)) return false
  if (/\bcreature\b/.test(tipos)) return true
  if (/\bvehicle\b/.test(subtipos)) return true
  return /\bspacecraft\b/.test(subtipos) && carta.power != null
}

export function contagemPorTipo(entradas: readonly EntradaDeck[]): Record<TipoContado, number> {
  const saida = Object.fromEntries(TIPOS_CONTADOS.map((t) => [t, 0])) as Record<TipoContado, number>
  for (const entrada of entradas) saida[tipoPrincipal(entrada.carta)] += entrada.quantidade
  return saida
}

/** Ordem WUBRG — é como toda a interface (e o Scryfall) apresenta cor. */
export const ORDEM_WUBRG = ['W', 'U', 'B', 'R', 'G'] as const

/**
 * Identidade de cor do baralho inteiro, comandante incluído.
 *
 * Usa `colorIdentity`, não `colors`: um Lightning Helix custa {R}{W} e um
 * Kozilek's Return não custa branco nenhum mas tem branco na identidade se o
 * texto citar. Só a identidade responde a pergunta do Commander (CR 903.4).
 */
export function identidadeDoBaralho(baralho: Baralho): string[] {
  const letras = new Set<string>()
  const acumular = (entradas: readonly EntradaDeck[]): void => {
    for (const entrada of entradas) for (const cor of entrada.carta.colorIdentity) letras.add(cor)
  }
  acumular(baralho.principal)
  if (baralho.comandante !== null) acumular([baralho.comandante])
  return ORDEM_WUBRG.filter((letra) => letras.has(letra))
}

/** Custo médio das cartas que não são terreno — o número que a curva resume. */
export function custoMedio(entradas: readonly EntradaDeck[]): number {
  let soma = 0
  let total = 0
  for (const entrada of entradas) {
    if (ehTerreno(entrada.carta)) continue
    soma += entrada.carta.manaValue * entrada.quantidade
    total += entrada.quantidade
  }
  return total === 0 ? 0 : soma / total
}

/** Agrupa para exibição, na ordem de `TIPOS_CONTADOS`. */
export function agruparPorTipo(
  entradas: readonly EntradaDeck[],
): { tipo: TipoContado; entradas: EntradaDeck[] }[] {
  const grupos = new Map<TipoContado, EntradaDeck[]>()
  for (const entrada of entradas) {
    const tipo = tipoPrincipal(entrada.carta)
    const lista = grupos.get(tipo)
    if (lista === undefined) grupos.set(tipo, [entrada])
    else lista.push(entrada)
  }
  return TIPOS_CONTADOS.filter((tipo) => grupos.has(tipo)).map((tipo) => ({
    tipo,
    entradas: [...(grupos.get(tipo) ?? [])].sort((a, b) => {
      if (a.carta.manaValue !== b.carta.manaValue) return a.carta.manaValue - b.carta.manaValue
      return a.carta.nome.localeCompare(b.carta.nome, 'en')
    }),
  }))
}
