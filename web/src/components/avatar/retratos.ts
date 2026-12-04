/**
 * Retrato do jogador: quem é dono de qual imagem, como ela se enquadra e como
 * o que está guardado no navegador é lido de volta.
 *
 * Lógica pura, sem DOM, para ter teste. Quem guarda é `state/retratosStore.ts`;
 * quem desenha é `Retrato.tsx`; quem troca é `TrocaDeRetrato.tsx`.
 *
 * DE QUEM É O RETRATO. O seu retrato tem uma chave só, `voce`, e segue você
 * para qualquer cadeira em que você sentar. O dos adversários é da CADEIRA
 * (`assento-2` é o "Jogador 2" do lobby), não do nome nem do baralho, porque:
 *
 * - na mesa o nome do jogador é o nome do baralho (`routes.rs::build_table`),
 *   e ele muda toda vez que se troca o baralho — o retrato sumiria junto;
 * - o mesmo baralho em duas cadeiras ganha sufixo ("Goblins (2)"), e duas
 *   cadeiras com o mesmo baralho não podem dividir um retrato;
 * - o lobby inteiro é organizado por cadeira ("Jogador 1", "Jogador 2"), então
 *   é ali que a pessoa reconhece quem é quem antes de começar.
 */

/** `voce`, ou `assento-N` com N contado a partir de 1, como no lobby. */
export type ChaveDeRetrato = 'voce' | `assento-${number}`

/** Mesa de no máximo quatro (`routes.rs::seat_range`). */
export const ASSENTOS_MAXIMOS = 4

/** Lado, em px, da foto reduzida antes de ir para o IndexedDB. */
export const LADO_DA_FOTO = 256

/** Quanto o enquadramento deixa aproximar. Mais que isto, 256 px viram borrão. */
export const ZOOM_MAXIMO = 4

/**
 * Onde, dentro da imagem, está o quadrado que vira retrato.
 *
 * `cx`/`cy` são o centro do quadrado em fração da imagem (0 a 1). `zoom` 1 é o
 * maior quadrado que cabe na imagem; 2 é metade do lado dele, e assim por diante.
 */
export interface Enquadramento {
  cx: number
  cy: number
  zoom: number
}

export const ENQUADRAMENTO_CENTRAL: Enquadramento = { cx: 0.5, cy: 0.5, zoom: 1 }

/**
 * O que fica guardado por chave.
 *
 * Foto: só a marca de que ela existe. A imagem (já recortada e reduzida) mora
 * no IndexedDB sob a mesma chave, porque o `localStorage` não aguenta imagem.
 *
 * Arte: só a URL do `art_crop` do Scryfall e o enquadramento — nunca a imagem
 * (arte da Wizards não é copiada para lugar nenhum).
 */
export type RetratoSalvo =
  | { tipo: 'foto'; versao: number }
  | { tipo: 'arte'; url: string; nome: string; aspecto: number; enquadramento: Enquadramento }

export type RetratosSalvos = Partial<Record<ChaveDeRetrato, RetratoSalvo>>

/** O que a tela precisa para desenhar um retrato. */
export interface RetratoVisivel {
  src: string
  /** Largura ÷ altura da imagem de origem. */
  aspecto: number
  enquadramento: Enquadramento
}

// ---------------------------------------------------------------------------
// Chaves
// ---------------------------------------------------------------------------

/** `indice` conta a partir de 0, como o `PlayerId` e a lista de assentos. */
export function chaveDoAssento(indice: number, humano: boolean): ChaveDeRetrato {
  return humano ? 'voce' : `assento-${indice + 1}`
}

export function ehChaveDeRetrato(valor: string): valor is ChaveDeRetrato {
  if (valor === 'voce') return true
  const m = /^assento-([1-9])$/.exec(valor)
  return m !== null && Number(m[1]) <= ASSENTOS_MAXIMOS
}

/** "Você" ou "Jogador N" — o mesmo nome que o lobby dá à cadeira. */
export function rotuloDaChave(chave: ChaveDeRetrato): string {
  return chave === 'voce' ? 'Você' : `Jogador ${chave.slice('assento-'.length)}`
}

// ---------------------------------------------------------------------------
// Leitura do que está guardado
// ---------------------------------------------------------------------------

/**
 * Só arte do CDN do Scryfall vira `src`. O `localStorage` é entrada hostil
 * (outro script da mesma origem pode ter escrito ali), e uma URL qualquer num
 * `<img>` é pedido de rede para onde quem escreveu quiser.
 */
const PREFIXO_DA_ARTE = 'https://cards.scryfall.io/'

export function ehUrlDeArte(url: string): boolean {
  return url.startsWith(PREFIXO_DA_ARTE) && !/[\s"'<>\\]/.test(url)
}

function numeroEntre(valor: unknown, min: number, max: number): number | null {
  return typeof valor === 'number' && Number.isFinite(valor) && valor >= min && valor <= max ? valor : null
}

function lerEnquadramento(valor: unknown): Enquadramento | null {
  if (typeof valor !== 'object' || valor === null) return null
  const r = valor as Record<string, unknown>
  const cx = numeroEntre(r.cx, 0, 1)
  const cy = numeroEntre(r.cy, 0, 1)
  const zoom = numeroEntre(r.zoom, 1, ZOOM_MAXIMO)
  return cx === null || cy === null || zoom === null ? null : { cx, cy, zoom }
}

function lerRetrato(valor: unknown): RetratoSalvo | null {
  if (typeof valor !== 'object' || valor === null) return null
  const r = valor as Record<string, unknown>
  if (r.tipo === 'foto') {
    const versao = numeroEntre(r.versao, 0, Number.MAX_SAFE_INTEGER)
    return versao === null ? null : { tipo: 'foto', versao }
  }
  if (r.tipo === 'arte') {
    if (typeof r.url !== 'string' || !ehUrlDeArte(r.url)) return null
    // Aspecto absurdo (uma tira de 1 px) é dado estragado, não arte de carta.
    const aspecto = numeroEntre(r.aspecto, 0.2, 5)
    const enquadramento = lerEnquadramento(r.enquadramento)
    if (aspecto === null || enquadramento === null) return null
    const nome = typeof r.nome === 'string' ? r.nome.slice(0, 200) : ''
    return { tipo: 'arte', url: r.url, nome, aspecto, enquadramento: limitarEnquadramento(enquadramento, aspecto) }
  }
  return null
}

/** JSON do `localStorage` → mapa validado. Lixo, chave estranha e campo torto caem fora. */
export function lerRetratosSalvos(bruto: string | null): RetratosSalvos {
  if (bruto === null) return {}
  let analisado: unknown
  try {
    analisado = JSON.parse(bruto)
  } catch {
    return {}
  }
  if (typeof analisado !== 'object' || analisado === null || Array.isArray(analisado)) return {}
  const saida: RetratosSalvos = {}
  for (const [chave, valor] of Object.entries(analisado as Record<string, unknown>)) {
    if (!ehChaveDeRetrato(chave)) continue
    const retrato = lerRetrato(valor)
    if (retrato !== null) saida[chave] = retrato
  }
  return saida
}

// ---------------------------------------------------------------------------
// Enquadramento
// ---------------------------------------------------------------------------

/**
 * Meia largura e meia altura do quadrado visível, em fração da imagem.
 *
 * Com aspecto `a` = largura ÷ altura, o quadrado de zoom 1 tem o lado do menor
 * dos dois lados da imagem. Paisagem (a ≥ 1): ocupa 1/a da largura e a altura
 * inteira; retrato (a < 1): a largura inteira e `a` da altura.
 */
function meiaJanela(aspecto: number, zoom: number): { hx: number; hy: number } {
  return { hx: Math.min(1, 1 / aspecto) / (2 * zoom), hy: Math.min(1, aspecto) / (2 * zoom) }
}

function limitar(valor: number, min: number, max: number): number {
  return Math.min(max, Math.max(min, valor))
}

/** Zoom entre 1 e o máximo; centro preso de modo que o quadrado nunca saia da imagem. */
export function limitarEnquadramento(e: Enquadramento, aspecto: number): Enquadramento {
  const zoom = limitar(Number.isFinite(e.zoom) ? e.zoom : 1, 1, ZOOM_MAXIMO)
  const { hx, hy } = meiaJanela(aspecto, zoom)
  return {
    cx: limitar(Number.isFinite(e.cx) ? e.cx : 0.5, hx, 1 - hx),
    cy: limitar(Number.isFinite(e.cy) ? e.cy : 0.5, hy, 1 - hy),
    zoom,
  }
}

/** Tamanho da imagem medido em lados do quadrado visível. */
function tamanhoRelativo(aspecto: number, zoom: number): { w: number; h: number } {
  return { w: zoom * Math.max(1, aspecto), h: zoom * Math.max(1, 1 / aspecto) }
}

/**
 * Arrastar a imagem `dx`/`dy` (em fração do lado da janela) move o centro no
 * sentido contrário: puxar a foto para a direita mostra mais do lado esquerdo.
 */
export function arrastarEnquadramento(e: Enquadramento, aspecto: number, dx: number, dy: number): Enquadramento {
  const { w, h } = tamanhoRelativo(aspecto, e.zoom)
  return limitarEnquadramento({ cx: e.cx - dx / w, cy: e.cy - dy / h, zoom: e.zoom }, aspecto)
}

export function mudarZoom(e: Enquadramento, aspecto: number, zoom: number): Enquadramento {
  return limitarEnquadramento({ ...e, zoom }, aspecto)
}

/**
 * Posição e tamanho da `<img>` dentro de um QUADRADO, em porcentagem do lado.
 *
 * Porcentagem e não pixel: o mesmo retrato serve o círculo de 40 px do lobby,
 * o de 56 do perfil e o painel da mesa, sem medir nada. Largura e altura
 * mantêm o aspecto da imagem, então ela nunca estica.
 */
export function posicaoDaImagem(aspecto: number, e: Enquadramento): {
  left: string
  top: string
  width: string
  height: string
} {
  const { w, h } = tamanhoRelativo(aspecto, e.zoom)
  const pct = (n: number) => `${Math.round(n * 10000) / 100}%`
  return { left: pct(0.5 - e.cx * w), top: pct(0.5 - e.cy * h), width: pct(w), height: pct(h) }
}

// ---------------------------------------------------------------------------
// Retrato padrão: a arte do comandante
// ---------------------------------------------------------------------------

/** `art_crop` do Scryfall: 626 x 457. A arte do comandante chega sem medida, e é sempre deste corte. */
export const ASPECTO_DO_ART_CROP = 626 / 457

/** De onde veio o que o retrato desenha. `iniciais` = nada por cima do gradiente. */
export type RetratoEscolhido =
  | { origem: 'salvo'; retrato: RetratoVisivel | null }
  | { origem: 'comandante'; retrato: RetratoVisivel }
  | { origem: 'iniciais'; retrato: null }

export interface FontesDoRetrato {
  /** A chave tem retrato guardado, mesmo que a foto ainda não tenha chegado do IndexedDB. */
  temSalvo: boolean
  /** O retrato guardado pronto para desenhar, ou `null` enquanto a foto chega. */
  salvo: RetratoVisivel | null
  /** URL do `art_crop` do comandante do jogador; `null` sem comandante ou com a arte ainda a caminho. */
  arteDoComandante: string | null
}

/**
 * Salvo > comandante > iniciais (pedido de 04/12/2026).
 *
 * Quem escolheu retrato sempre o vê, inclusive nos milissegundos em que a foto
 * ainda vem do IndexedDB: ali ficam as iniciais, e não a arte do comandante
 * piscando antes da foto certa.
 */
export function escolherRetrato({ temSalvo, salvo, arteDoComandante }: FontesDoRetrato): RetratoEscolhido {
  if (temSalvo) return { origem: 'salvo', retrato: salvo }
  if (arteDoComandante !== null) {
    return {
      origem: 'comandante',
      retrato: { src: arteDoComandante, aspecto: ASPECTO_DO_ART_CROP, enquadramento: ENQUADRAMENTO_CENTRAL },
    }
  }
  return { origem: 'iniciais', retrato: null }
}

/**
 * O comandante que o pedido de partida declarou para o assento. Só vale em
 * Commander: um nome que sobrou no assento depois de trocar o formato não
 * faz do Duelo uma partida com comandante.
 */
export function comandantePedido(formato: string | null, pedido: string | undefined): string | null {
  return formato === 'commander' && pedido !== undefined ? pedido : null
}

/**
 * O pedido do assento vence; sem ele (modo deck, em que o pedido não diz o
 * comandante), vale a reserva — o da lista do baralho ou o que a mesa já viu.
 */
export function nomeDoComandante(pedido: string | null | undefined, reserva: string | null): string | null {
  const limpo = pedido?.trim() ?? ''
  if (limpo.length > 0) return limpo
  return reserva !== null && reserva.trim().length > 0 ? reserva : null
}

// ---------------------------------------------------------------------------
// Busca de arte
// ---------------------------------------------------------------------------

function normalizar(texto: string): string {
  return texto.normalize('NFD').replace(/[̀-ͯ]/g, '').toLowerCase().trim()
}

/**
 * Ordem da grade de arte: o nome exato primeiro, depois quem começa com o que
 * foi digitado, depois quem contém, e por fim o resto (o servidor também casa
 * pelo texto de regras). Sem isso "Shivan Dragon" punha Garth One-Eye na
 * frente — e o Enter, que escolhe a primeira, escolhia a carta errada.
 * Estável: empate mantém a ordem do servidor.
 */
export function ordenarPorNome<T extends { nome: string }>(itens: readonly T[], termo: string): T[] {
  const alvo = normalizar(termo)
  const peso = (nome: string): number => {
    const n = normalizar(nome)
    if (n === alvo) return 0
    if (n.startsWith(alvo)) return 1
    if (n.includes(alvo)) return 2
    return 3
  }
  return itens
    .map((item, indice) => ({ item, indice, peso: peso(item.nome) }))
    .sort((a, b) => a.peso - b.peso || a.indice - b.indice)
    .map((x) => x.item)
}

/** O quadrado visível em pixels da imagem de origem — o `drawImage` da redução. */
export function recorteEmPixels(
  largura: number,
  altura: number,
  e: Enquadramento,
): { sx: number; sy: number; lado: number } {
  const lado = Math.min(largura, altura) / e.zoom
  return {
    sx: limitar(e.cx * largura - lado / 2, 0, largura - lado),
    sy: limitar(e.cy * altura - lado / 2, 0, altura - lado),
    lado,
  }
}
