/**
 * O baralho de Commander contra a página do comandante no EDHREC: o que a
 * maioria dos decks dele usa e falta aqui, e o que está aqui e quase ninguém
 * usa. Puro: a resposta chega pronta (`edhrecDados.ts`).
 *
 * Nomes casam dobrados (`dobrarNome`: sem acento, sem caixa) e pela face da
 * frente, porque o EDHREC e o catálogo nem sempre escrevem a carta de dupla
 * face do mesmo jeito.
 */
import type { Baralho, CartaCatalogo, EntradaDeck } from './deckModel'
import type { CartaDoEdhrec, RespostaDoComandante } from './edhrecDados'
// Extensão explícita só no import de VALOR, para o `node --test`.
import { dobrarNome, frenteDoNome } from './deckText.ts'

/** A partir daqui a carta é "popular": está em ao menos 30% dos decks do comandante. */
export const INCLUSAO_POPULAR = 0.3
/** Abaixo daqui a carta do deck é "pouco usada": menos de 5% dos decks. */
export const INCLUSAO_RARA = 0.05

export interface GrupoQueFalta {
  categoria: string
  /** Da mais incluída para a menos. */
  cartas: CartaDoEdhrec[]
}

export interface CartaPoucoUsada {
  nome: string
  quantidade: number
  /** `null` quando o EDHREC nem lista a carta para este comandante. */
  inclusao: number | null
}

export interface ComparacaoComEdhrec {
  faltam: GrupoQueFalta[]
  totalQueFalta: number
  poucoUsadas: CartaPoucoUsada[]
  /** Tamanho da amostra do EDHREC; `null` quando ele não diz. */
  decks: number | null
}

export interface ComandanteDaConsulta {
  /** O comandante da zona de comando. */
  nome: string
  /** O comandante tem parceiro (Partner, Friends forever, Background…). */
  temParceiro: boolean
  /** O parceiro achado no deck principal, quando dá para achar. */
  parceiro: string | null
  /**
   * O que vai em `?nome=`: a dupla `A + B` quando o parceiro foi achado (o
   * servidor ordena e monta o slug da dupla); senão, só o primeiro. Nunca
   * `&`, que é parte de nome de carta (`Minsc & Boo`).
   */
  consulta: string
}

const BASICOS = new Set(
  ['plains', 'island', 'swamp', 'mountain', 'forest', 'wastes'].flatMap((b) => [b, `snow-covered ${b}`]),
)

/** Terreno básico não entra em nenhuma das duas listas: todo deck tem, em qualquer número. */
export function ehTerrenoBasico(carta: Pick<CartaCatalogo, 'nome' | 'typeLine'>): boolean {
  if (/\bBasic\b/.test(carta.typeLine) && /\bLand\b/.test(carta.typeLine)) return true
  return BASICOS.has(dobrarNome(carta.nome))
}

const PARCERIA = /\bPartner\b|Friends forever|Choose a Background|Doctor's companion/i

/**
 * Quem consultar no EDHREC. O MTGPRO tem uma zona de comando só, então o
 * segundo comandante de uma dupla mora no deck principal (`aplicarImportacao`).
 * Achado o parceiro, a consulta é da dupla; sem achar, vai o primeiro, e a
 * tela diz isso.
 */
export function comandanteDaConsulta(baralho: Baralho): ComandanteDaConsulta | null {
  const comandante = baralho.comandante?.carta ?? null
  if (comandante === null) return null
  const temParceiro = PARCERIA.test(comandante.oracleText)
  if (!temParceiro) return { nome: comandante.nome, temParceiro: false, parceiro: null, consulta: comandante.nome }
  const achado = baralho.principal.find(
    (e) =>
      /\bLegendary\b/.test(e.carta.typeLine) &&
      (PARCERIA.test(e.carta.oracleText) || /\bBackground\b/.test(e.carta.typeLine)),
  )
  const parceiro = achado?.carta.nome ?? null
  return {
    nome: comandante.nome,
    temParceiro: true,
    parceiro,
    consulta: parceiro === null ? comandante.nome : `${comandante.nome} + ${parceiro}`,
  }
}

/** Categorias do EDHREC fora de "faltam": "New Cards" é novidade com inclusão baixa, não recomendação. */
const CATEGORIAS_FORA_DE_FALTAM = new Set(['new cards'])

/** Índice das cartas do EDHREC pelo nome inteiro e pela frente, os dois dobrados. */
function indexar(cartas: readonly CartaDoEdhrec[]): Map<string, CartaDoEdhrec> {
  const indice = new Map<string, CartaDoEdhrec>()
  for (const carta of cartas) {
    for (const chave of [dobrarNome(carta.nome), dobrarNome(frenteDoNome(carta.nome))]) {
      // A mesma carta pode vir em duas categorias: fica a de maior inclusão.
      const ja = indice.get(chave)
      if (ja === undefined || ja.inclusao < carta.inclusao) indice.set(chave, carta)
    }
  }
  return indice
}

function achar(indice: ReadonlyMap<string, CartaDoEdhrec>, nome: string): CartaDoEdhrec | null {
  return indice.get(dobrarNome(nome)) ?? indice.get(dobrarNome(frenteDoNome(nome))) ?? null
}

function chavesDoNome(nome: string): string[] {
  return [dobrarNome(nome), dobrarNome(frenteDoNome(nome))]
}

export function compararComEdhrec(baralho: Baralho, resposta: RespostaDoComandante): ComparacaoComEdhrec {
  const consulta = comandanteDaConsulta(baralho)
  const doDeck: readonly EntradaDeck[] = baralho.comandante === null ? baralho.principal : [baralho.comandante, ...baralho.principal]
  const noDeck = new Set(doDeck.flatMap((e) => chavesDoNome(e.carta.nome)))

  // Faltam: populares que não estão no deck, uma vez cada, na categoria em que
  // apareceram primeiro (a ordem das categorias é a do EDHREC).
  const vistas = new Set<string>()
  const porCategoria = new Map<string, CartaDoEdhrec[]>()
  for (const carta of resposta.cartas) {
    if (carta.inclusao < INCLUSAO_POPULAR) continue
    if (CATEGORIAS_FORA_DE_FALTAM.has(carta.categoria.trim().toLowerCase())) continue
    const chave = dobrarNome(carta.nome)
    if (vistas.has(chave)) continue
    vistas.add(chave)
    if (chavesDoNome(carta.nome).some((c) => noDeck.has(c))) continue
    if (ehTerrenoBasico({ nome: carta.nome, typeLine: '' })) continue
    const lista = porCategoria.get(carta.categoria) ?? []
    lista.push(carta)
    porCategoria.set(carta.categoria, lista)
  }
  const faltam: GrupoQueFalta[] = [...porCategoria].map(([categoria, cartas]) => ({
    categoria,
    cartas: cartas.slice().sort((a, b) => b.inclusao - a.inclusao || a.nome.localeCompare(b.nome)),
  }))

  // Pouco usadas: cartas do deck principal (sem básico e sem o parceiro, que
  // é comandante) abaixo de 5% ou fora da lista do EDHREC.
  const indice = indexar(resposta.cartas)
  const parceiro = consulta !== null && consulta.parceiro !== null ? dobrarNome(consulta.parceiro) : null
  const poucoUsadas: CartaPoucoUsada[] = []
  for (const entrada of baralho.principal) {
    if (ehTerrenoBasico(entrada.carta)) continue
    if (parceiro !== null && dobrarNome(entrada.carta.nome) === parceiro) continue
    const doEdhrec = achar(indice, entrada.carta.nome)
    if (doEdhrec !== null && doEdhrec.inclusao >= INCLUSAO_RARA) continue
    poucoUsadas.push({ nome: entrada.carta.nome, quantidade: entrada.quantidade, inclusao: doEdhrec?.inclusao ?? null })
  }
  poucoUsadas.sort((a, b) => (a.inclusao ?? -1) - (b.inclusao ?? -1) || a.nome.localeCompare(b.nome))

  return {
    faltam,
    totalQueFalta: faltam.reduce((t, g) => t + g.cartas.length, 0),
    poucoUsadas,
    decks: resposta.decks,
  }
}
