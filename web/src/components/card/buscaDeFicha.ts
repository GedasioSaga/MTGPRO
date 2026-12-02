/**
 * Arte de ficha (token) direto do Scryfall, para a ficha que o catálogo local
 * não tem.
 *
 * Ficha não é carta impressa: `data/catalog.db` não tem nenhuma, então
 * `/api/cards/lookup` sempre a devolve como ausente. O mapa fixo de
 * `artLookup.ts` (`ART_DE_FICHA`) cobre as seis fichas do motor MTGPRO; o
 * motor do Forge cria qualquer ficha de qualquer carta (Orc Army do Amass,
 * Clue, Blood...) e chega com o nome com sufixo: "Orc Army Token". Relato
 * jogando (01/12/2026): "Orc Army Token aparece meio bugada e sem foto".
 *
 * Por que busca EXATA de ficha e não `cards/named?exact=`: sem o filtro de
 * tipo o Scryfall cai na correspondência aproximada e devolve carta de outro
 * nome (`exact=Goblin` devolvia "_____ Goblin", do Unfinity). Aqui a busca é
 * `!"<nome>" t:token`: nome idêntico E tipo ficha, ou nada.
 *
 * Função pura de fábrica (`criarBuscaDeFicha`), sem React, para o teste
 * passar `fetch` falso, relógio e armazenamento próprios.
 */

/** Tira o " Token" do fim do nome que o Forge dá à ficha. */
export function nomeBaseDaFicha(nome: string): string {
  return nome.trim().replace(/\s+token$/i, '').trim()
}

/** O nome termina em " Token": é como o Forge batiza ficha. */
export function nomeDeFicha(nome: string): boolean {
  return /\stoken$/i.test(nome.trim())
}

/** A busca exata: mesmo nome e tipo ficha. Aspas do nome saem — fechariam a frase. */
export function urlDeBuscaDaFicha(nomeBase: string): string {
  const consulta = `!"${nomeBase.replace(/"/g, '')}" t:token`
  return `https://api.scryfall.com/cards/search?q=${encodeURIComponent(consulta)}`
}

/** `art_crop` do primeiro resultado; ficha de duas faces guarda a imagem na face. */
export function artCropDaResposta(corpo: unknown): string | null {
  if (typeof corpo !== 'object' || corpo === null) return null
  const dados = (corpo as { data?: unknown }).data
  if (!Array.isArray(dados) || dados.length === 0) return null
  const primeira: unknown = dados[0]
  if (typeof primeira !== 'object' || primeira === null) return null
  const direta = artCropDe((primeira as { image_uris?: unknown }).image_uris)
  if (direta !== null) return direta
  const faces = (primeira as { card_faces?: unknown }).card_faces
  if (!Array.isArray(faces) || faces.length === 0) return null
  const face: unknown = faces[0]
  if (typeof face !== 'object' || face === null) return null
  return artCropDe((face as { image_uris?: unknown }).image_uris)
}

function artCropDe(imagens: unknown): string | null {
  if (typeof imagens !== 'object' || imagens === null) return null
  const url = (imagens as { art_crop?: unknown }).art_crop
  return typeof url === 'string' && url.startsWith('https://') ? url : null
}

/** O pedaço de `Storage` que este módulo usa. */
export interface Armazenamento {
  getItem(chave: string): string | null
  setItem(chave: string, valor: string): void
}

/** O pedaço de `Response` que este módulo usa. */
export interface RespostaDaBusca {
  ok: boolean
  status: number
  json(): Promise<unknown>
}

export interface OpcoesDaBuscaDeFicha {
  buscar: (url: string) => Promise<RespostaDaBusca>
  /** `null`: sem cache persistente (modo privado, armazenamento bloqueado). */
  armazenamento?: Armazenamento | null
  intervaloMs?: number
  agora?: () => number
  dormir?: (ms: number) => Promise<void>
}

export interface BuscaDeFicha {
  /** `undefined`: nunca perguntado nesta sessão nem no cache salvo;
   *  `null`: perguntado e sem arte; texto: a URL do `art_crop`. */
  emCache(nomeBase: string): string | null | undefined
  /** Resolve uma vez por nome; pedidos repetidos dividem a mesma promessa. */
  resolver(nomeBase: string): Promise<string | null>
}

/** O Scryfall pede 50-100 ms entre requisições; a fila respeita o teto. */
export const INTERVALO_SCRYFALL_MS = 100

export const CHAVE_DO_CACHE_DE_FICHA = 'mtgpro:arteDeFicha:v1'

function dormirDeVerdade(ms: number): Promise<void> {
  return new Promise((resolve) => setTimeout(resolve, ms))
}

export function criarBuscaDeFicha(opcoes: OpcoesDaBuscaDeFicha): BuscaDeFicha {
  const intervalo = opcoes.intervaloMs ?? INTERVALO_SCRYFALL_MS
  const agora = opcoes.agora ?? (() => Date.now())
  const dormir = opcoes.dormir ?? dormirDeVerdade
  const armazenamento = opcoes.armazenamento ?? null

  const memoria = new Map<string, string | null>()
  const emAndamento = new Map<string, Promise<string | null>>()
  // Só o achado vai para o disco: "sem arte" pode mudar quando o Scryfall
  // ganhar a ficha, e fica só na memória desta sessão.
  const salvo = lerSalvo(armazenamento)

  let cauda: Promise<unknown> = Promise.resolve()
  let ultimaChamada = Number.NEGATIVE_INFINITY

  function naFila<T>(tarefa: () => Promise<T>): Promise<T> {
    const vez = cauda.then(async () => {
      const espera = ultimaChamada + intervalo - agora()
      if (espera > 0) await dormir(espera)
      ultimaChamada = agora()
      return tarefa()
    })
    cauda = vez.catch(() => undefined)
    return vez
  }

  function emCache(nomeBase: string): string | null | undefined {
    const chave = nomeBase.trim().toLowerCase()
    if (memoria.has(chave)) return memoria.get(chave)
    return salvo[chave]
  }

  function guardar(chave: string, url: string | null): void {
    memoria.set(chave, url)
    if (url === null || armazenamento === null) return
    salvo[chave] = url
    try {
      armazenamento.setItem(CHAVE_DO_CACHE_DE_FICHA, JSON.stringify(salvo))
    } catch {
      // Armazenamento cheio ou bloqueado: a memória da sessão já basta.
    }
  }

  function resolver(nomeBase: string): Promise<string | null> {
    const chave = nomeBase.trim().toLowerCase()
    const conhecido = emCache(chave)
    if (conhecido !== undefined) return Promise.resolve(conhecido)
    const andando = emAndamento.get(chave)
    if (andando !== undefined) return andando

    const promessa = naFila(async () => {
      const resposta = await opcoes.buscar(urlDeBuscaDaFicha(chave))
      // 404 é a resposta do Scryfall para "nenhuma carta": sem arte, e é final.
      if (resposta.status === 404) return null
      if (!resposta.ok) throw new Error(`Scryfall respondeu ${resposta.status}`)
      return artCropDaResposta(await resposta.json())
    }).then(
      (url) => {
        guardar(chave, url)
        return url
      },
      // Rede caiu ou limite de taxa: sem arte nesta sessão, sem martelar o
      // Scryfall a cada carta que montar. Não vai para o disco.
      () => {
        memoria.set(chave, null)
        return null
      },
    )
    emAndamento.set(chave, promessa)
    void promessa.finally(() => emAndamento.delete(chave))
    return promessa
  }

  return { emCache, resolver }
}

function lerSalvo(armazenamento: Armazenamento | null): Record<string, string> {
  if (armazenamento === null) return {}
  try {
    const texto = armazenamento.getItem(CHAVE_DO_CACHE_DE_FICHA)
    if (texto === null) return {}
    const dado: unknown = JSON.parse(texto)
    if (typeof dado !== 'object' || dado === null) return {}
    const limpo: Record<string, string> = {}
    for (const [nome, url] of Object.entries(dado)) {
      if (typeof url === 'string' && url.startsWith('https://')) limpo[nome] = url
    }
    return limpo
  } catch {
    return {}
  }
}

function armazenamentoDoNavegador(): Armazenamento | null {
  try {
    return typeof localStorage === 'undefined' ? null : localStorage
  } catch {
    return null
  }
}

/** A instância da aplicação: `fetch` e `localStorage` do navegador. */
export const buscaDeFicha: BuscaDeFicha = criarBuscaDeFicha({
  buscar: (url) => fetch(url, { headers: { Accept: 'application/json' } }),
  armazenamento: armazenamentoDoNavegador(),
})
