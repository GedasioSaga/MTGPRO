/**
 * Resolve nome de carta -> URL de arte, em LOTE, contra `POST /api/cards/lookup`.
 *
 * Existe porque `CardView.artKey` (o que o motor manda por WS) é o NOME da
 * carta, não a URL — `art_key` no catálogo curado em Lua é validado como
 * igual ao nome (`crates/mtg-cards/src/lib.rs`), e o motor não enxerga o
 * catálogo amplo do Scryfall (`data/catalog.db`, coluna `image_art_crop`),
 * que é onde a URL realmente mora. Pedir a URL carta a carta ao Scryfall
 * bateria no limite de taxa dele numa mesa de Commander de quatro; o servidor
 * já expõe `/api/cards/lookup` para o editor de decks resolver nomes em lote
 * contra o catálogo local, e é a mesma rota que este módulo reaproveita aqui.
 *
 * Carta oculta nunca chega aqui: `CardView.artKey` já vem `null` do motor
 * para objeto que o observador não pode ver (mão do oponente, biblioteca) —
 * ver `viewgen.rs`. Este módulo só resolve nome que a UI já tinha permissão
 * de mostrar.
 */
import { useEffect, useSyncExternalStore } from 'react'
import { API_BASE } from '../../net/api'
import type { CardView } from '../../types/protocol'
import { scryfallArtUrl } from './cardVisuals'
import { buscaDeFicha, nomeBaseDaFicha, nomeDeFicha } from './buscaDeFicha'
import { artesDoLookup, chaveDoNome, type ArteDoLookup } from './artesDoLookup'

type Estado =
  | { tipo: 'url'; url: string }
  /** Face de trás de aventura ou split ("Petty Theft"), ou de carta sem
   *  `layout` no lote, com a arte da FRENTE, a única que o catálogo guarda.
   *  Serve de arte recortada, mas não de carta inteira
   *  (`arteEmprestadaDaFrente`). O verso de transform e modal ganha a imagem
   *  do verso e vira `url` (`artesDoLookup.ts`). */
  | { tipo: 'outraFace'; url: string }
  /** Nome ausente do catálogo local — cai no Scryfall carta a carta, como
   *  último recurso. É raro (cobertura do catálogo é ~99%), então não reabre
   *  o problema de limite de taxa que o lote existe para evitar. */
  | { tipo: 'fallback'; url: string | null }
  /** Ficha sem arte (ainda buscando, ou o Scryfall não tem): a carta usa o
   *  visual de ficha sem arte. Nunca o `fallback` acima — sem o filtro de
   *  tipo ele devolve carta de outro nome. */
  | { tipo: 'semArte' }

/**
 * Arte curada para as fichas de `cards/tokens.lua` (Soldier, Drake, Goblin,
 * Beast, Treasure, Food) — o conjunto inteiro de fichas do jogo, fechado e
 * pequeno. Ficha não é carta impressa: não tem entrada em `data/catalog.db`
 * (`/api/cards/lookup` sempre devolve `missing` pra esses nomes), então SEMPRE
 * caía no último recurso de `urlEmCache` — uma chamada a
 * `cards/named?exact=` por ficha, carta a carta, contra o Scryfall.
 *
 * Isso é o motivo real da arte ausente que o comparador externo apontou, não
 * falta de arte no Scryfall: (1) numa mesa com várias fichas em jogo essas
 * chamadas OUTRAS sofrem o mesmo limite de taxa que o lote existe pra evitar,
 * e uma falha vira o gradiente procedural; e (2) `exact=Goblin` (sem "Token"
 * no nome) não bate em NENHUMA carta chamada literalmente "Goblin" — o
 * Scryfall cai pra correspondência aproximada e devolve `_____ Goblin`, uma
 * carta de piada do Unfinity, arte nenhuma a ver com a ficha.
 *
 * As URLs abaixo apontam pro art_crop real das fichas de fato impressas
 * (`type:token`, buscado uma vez em `cards/search`), fixas e sem parâmetro de
 * cache-bust — o CDN do Scryfall serve pelo UUID do path, não precisa da
 * query string de versão.
 */
const ART_DE_FICHA: Readonly<Record<string, string>> = {
  soldier: 'https://cards.scryfall.io/art_crop/front/3/7/37da5b54-ec55-46e3-9f0b-565cbbe1ac7a.jpg',
  drake: 'https://cards.scryfall.io/art_crop/front/1/6/1659d2ee-1831-4ba1-a08d-03af31c9a043.jpg',
  goblin: 'https://cards.scryfall.io/art_crop/front/6/1/6139a45d-ebc7-4bca-8c13-73c85ea5fe0d.jpg',
  beast: 'https://cards.scryfall.io/art_crop/front/f/c/fc48bf5f-5fe1-41ef-a63d-85daacd941f7.jpg',
  treasure: 'https://cards.scryfall.io/art_crop/front/c/6/c6e096bb-ad9e-4a8b-8b42-26852fa32c1d.jpg',
  food: 'https://cards.scryfall.io/art_crop/front/e/2/e2b62092-57df-4d95-b2b9-961794e7c20b.jpg',
}

const cache = new Map<string, Estado>()
const pendentes = new Set<string>()
/** Nomes que chegaram de carta com `isToken` (o motor MTGPRO não põe sufixo). */
const fichasMarcadas = new Set<string>()
let fila: string[] = []
let temporizador: ReturnType<typeof setTimeout> | null = null
const ouvintes = new Set<() => void>()

/** Nomes por requisição de lote. Bem abaixo do teto do servidor (300): uma
 *  mesa de Commander de 4 nunca tem tantos nomes novos de uma vez. */
const LOTE_MAX = 80
/** Junta pedidos que cheguem juntos (várias cartas montando na mesma
 *  renderização) numa só requisição, sem atrasar a primeira carta visível. */
const ESPERA_MS = 30

function notificar(): void {
  for (const fn of ouvintes) fn()
}

/**
 * Nome ausente do catálogo. Três caminhos:
 *  - ficha do mapa fixo (com ou sem o " Token" do Forge): `url` direto;
 *  - outra ficha: busca exata de ficha no Scryfall (`buscaDeFicha.ts`), em
 *    fila e com cache; até voltar, e se não achar, fica sem arte;
 *  - carta comum: o `fallback` de sempre (Scryfall carta a carta).
 *
 * O catálogo é consultado ANTES mesmo para ficha, de propósito: ficha que
 * copia uma carta (Clone, Embalm) tem o nome da carta, e a arte certa é a dela.
 */
function estadoDeAusencia(chave: string): Estado {
  const base = nomeBaseDaFicha(chave)
  const arte = ART_DE_FICHA[base]
  if (arte !== undefined) return { tipo: 'url', url: arte }
  if (!nomeDeFicha(chave) && !fichasMarcadas.has(chave)) return { tipo: 'fallback', url: null }

  const conhecida = buscaDeFicha.emCache(base)
  if (conhecida !== undefined) return conhecida !== null ? { tipo: 'url', url: conhecida } : { tipo: 'semArte' }
  void buscaDeFicha.resolver(base).then((url) => {
    cache.set(chave, url !== null ? { tipo: 'url', url } : { tipo: 'semArte' })
    notificar()
  })
  return { tipo: 'semArte' }
}

async function despachar(nomes: string[]): Promise<void> {
  if (nomes.length === 0) return
  try {
    const res = await fetch(`${API_BASE}/api/cards/lookup`, {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ names: nomes }),
    })
    if (!res.ok) throw new Error(`lookup respondeu ${res.status}`)
    const corpo: unknown = await res.json()
    const pedidas = new Set(nomes.map(chaveDoNome))
    for (const [chave, arte] of artesDoLookup(corpo)) {
      // O item também resolve chaves que ninguém pediu neste lote (o nome
      // inteiro, a outra face): grava já, para a face de trás de uma carta que
      // transforma achar a arte sem novo lote. Mas só em vaga vazia ou no
      // último recurso — outro lote pode ter respondido antes, e melhor.
      const atual = cache.get(chave)
      if (!pedidas.has(chave) && atual !== undefined && atual.tipo !== 'fallback') continue
      cache.set(chave, estadoDaArte(chave, arte))
    }
    for (const nome of nomes) {
      const chave = chaveDoNome(nome)
      if (!cache.has(chave)) cache.set(chave, estadoDeAusencia(chave))
      pendentes.delete(chave)
    }
  } catch {
    // Rede caiu: não grava nada no cache, então a próxima carta que pedir
    // este nome tenta de novo em vez de ficar presa em falha permanente.
    for (const nome of nomes) pendentes.delete(chaveDoNome(nome))
  }
  notificar()
}

function estadoDaArte(chave: string, arte: ArteDoLookup): Estado {
  if (arte.url === null) return estadoDeAusencia(chave)
  return arte.outraFace ? { tipo: 'outraFace', url: arte.url } : { tipo: 'url', url: arte.url }
}

function agendarDespacho(): void {
  if (temporizador !== null) return
  temporizador = setTimeout(() => {
    temporizador = null
    const lote = fila
    fila = []
    void despachar(lote)
  }, ESPERA_MS)
}

/** Enfileira um nome para resolução em lote. Sem efeito se já em cache ou
 *  já pendente — cada nome entra na fila uma única vez por sessão. */
export function pedirArtePorNome(nome: string, ficha = false): void {
  const chave = chaveDoNome(nome)
  if (ficha && chave.length > 0) fichasMarcadas.add(chave)
  if (chave.length === 0 || cache.has(chave) || pendentes.has(chave)) return
  pendentes.add(chave)
  fila.push(nome)
  if (fila.length >= LOTE_MAX) {
    if (temporizador !== null) {
      clearTimeout(temporizador)
      temporizador = null
    }
    const lote = fila
    fila = []
    void despachar(lote)
    return
  }
  agendarDespacho()
}

/** O nome está num lote que ainda não voltou. Falso para nome nunca pedido e
 *  para lote que falhou (aí a próxima carta que pedir tenta de novo). */
export function arteEmEspera(nome: string): boolean {
  return pendentes.has(chaveDoNome(nome))
}

/** Leitura síncrona do cache, para o hook de `useSyncExternalStore`. */
export function urlEmCache(nome: string): string | null {
  const entrada = cache.get(chaveDoNome(nome))
  if (entrada === undefined) return null
  if (entrada.tipo === 'url' || entrada.tipo === 'outraFace') return entrada.url
  if (entrada.tipo === 'semArte') return null
  // Nome confirmadamente ausente do catálogo local: último recurso é o
  // Scryfall direto, que resolve pelo nome exato sem gastar lote nenhum.
  return scryfallArtUrl({ artKey: nome, name: null })
}

/**
 * A arte em cache do nome é a da frente de outra face (ver `Estado`). Quem
 * mostra a carta INTEIRA impressa (`cardImage.ts`) cai na carta montada nesse
 * caso: sem saber o layout, a imagem da frente poderia ser outra carta (nome
 * e P/T da frente de uma que transforma).
 */
export function arteEmprestadaDaFrente(nome: string): boolean {
  return cache.get(chaveDoNome(nome))?.tipo === 'outraFace'
}

export function assinarArte(ouvinte: () => void): () => void {
  ouvintes.add(ouvinte)
  return () => {
    ouvintes.delete(ouvinte)
  }
}

const SEM_URL = (): string | null => null

/**
 * URL de arte para uma carta da mesa. `artKey` (ou, na falta, `name`) já vem
 * do motor só quando a carta é visível ao observador — hook nunca pede nem
 * mostra arte de carta oculta. Passthrough imediato quando a chave já é uma
 * URL (é o caso do editor de deck e do seletor de tapete, cujo `artKey` já
 * chega pronto do catálogo); nome vira lote contra `/api/cards/lookup`.
 */
export function useCardArtUrl(
  card: Pick<CardView, 'artKey' | 'name'> & { isToken?: boolean },
): string | null {
  const chave = card.artKey ?? card.name ?? null
  const ehUrlDireta = chave !== null && chave.startsWith('https://')
  const nome = chave !== null && !ehUrlDireta ? chave : null
  const ficha = card.isToken === true

  useEffect(() => {
    if (nome !== null) pedirArtePorNome(nome, ficha)
  }, [nome, ficha])

  const urlPorNome = useSyncExternalStore(
    assinarArte,
    () => (nome !== null ? urlEmCache(nome) : null),
    SEM_URL,
  )

  if (ehUrlDireta) return chave
  return urlPorNome
}

/** Só para teste: zera cache e fila entre casos. */
export function limparCacheDeArteParaTeste(): void {
  cache.clear()
  pendentes.clear()
  fichasMarcadas.clear()
  fila = []
  if (temporizador !== null) {
    clearTimeout(temporizador)
    temporizador = null
  }
}
