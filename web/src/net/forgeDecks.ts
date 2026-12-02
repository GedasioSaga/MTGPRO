/**
 * A resposta de `GET /api/forge/decks`: os `.dck` da pasta de decks do Forge
 * desta máquina, crus, para o Editor importar (`editor/planoDoForge.ts`).
 *
 * Contrato (servidor, `crates/mtg-server`):
 *
 *     200 {"pasta": "<caminho>",
 *          "decks": [{"arquivo": "Krenko.dck", "grupo": "commander", "texto": "<.dck>"}],
 *          "aviso"?: "<texto>",
 *          "ignorados"?: [{"arquivo": "...", "motivo": "..."}]}
 *
 * Este módulo não importa nada de valor de propósito: é o que deixa o
 * `node --test` ler a resposta sem navegador. A chamada de rede mora em
 * `api.ts` (`fetchForgeDecks`), que precisa de `window`.
 */

export interface DeckDoForge {
  /** Nome do arquivo, como `Krenko, Mob Boss.dck`. */
  arquivo: string
  /** Subpasta de `decks/` de onde veio: `commander`, `constructed`… */
  grupo: string
  /** O conteúdo do `.dck`, inteiro. */
  texto: string
}

export interface ArquivoIgnorado {
  arquivo: string
  motivo: string
}

export interface RespostaDosDecksDoForge {
  pasta: string
  decks: DeckDoForge[]
  /** Recado do servidor (pasta não achada, leitura parcial…); `null` sem recado. */
  aviso: string | null
  /** O que o servidor e esta leitura deixaram de fora, e por quê. */
  ignorados: ArquivoIgnorado[]
}

/** Um `.dck` tem poucos KB; acima disto é engano, não deck (mesmo teto do "Abrir arquivo…"). */
const MAIOR_TEXTO = 2_000_000

/**
 * Lê o corpo da rota sem confiar nele. Forma errada no TOPO lança (não há o
 * que importar); um deck malformado vai para `ignorados` com o motivo e os
 * outros seguem — um arquivo estragado não pode barrar os 24 bons.
 */
export function lerRespostaDosDecksDoForge(corpo: unknown): RespostaDosDecksDoForge {
  if (typeof corpo !== 'object' || corpo === null || Array.isArray(corpo)) {
    throw new Error('a resposta dos decks do Forge não é um objeto')
  }
  const r = corpo as Record<string, unknown> // estreitado acima: objeto, não nulo, não lista
  if (!Array.isArray(r.decks)) throw new Error('a resposta dos decks do Forge não traz a lista "decks"')

  const ignorados: ArquivoIgnorado[] = []
  if (Array.isArray(r.ignorados)) {
    for (const item of r.ignorados) {
      const lido = arquivoIgnorado(item)
      if (lido !== null) ignorados.push(lido)
    }
  }

  const decks: DeckDoForge[] = []
  r.decks.forEach((item: unknown, indice: number) => {
    const lido = deckDoForge(item)
    if (typeof lido === 'string') {
      ignorados.push({ arquivo: nomeDoItem(item, indice), motivo: lido })
    } else {
      decks.push(lido)
    }
  })

  return {
    pasta: typeof r.pasta === 'string' ? r.pasta : '',
    decks,
    aviso: typeof r.aviso === 'string' && r.aviso.trim().length > 0 ? r.aviso : null,
    ignorados,
  }
}

/** O deck, ou o motivo de recusá-lo. */
function deckDoForge(item: unknown): DeckDoForge | string {
  if (typeof item !== 'object' || item === null) return 'entrada da resposta não é um objeto'
  const d = item as Record<string, unknown> // estreitado acima
  if (typeof d.arquivo !== 'string' || d.arquivo.trim().length === 0) return 'entrada sem nome de arquivo'
  if (typeof d.texto !== 'string') return 'entrada sem o texto do .dck'
  if (d.texto.length > MAIOR_TEXTO) return `texto com ${Math.round(d.texto.length / 1024)} KB, grande demais para um deck`
  return { arquivo: d.arquivo, grupo: typeof d.grupo === 'string' ? d.grupo : '', texto: d.texto }
}

function arquivoIgnorado(item: unknown): ArquivoIgnorado | null {
  if (typeof item !== 'object' || item === null) return null
  const d = item as Record<string, unknown> // estreitado acima
  if (typeof d.arquivo !== 'string') return null
  return { arquivo: d.arquivo, motivo: typeof d.motivo === 'string' ? d.motivo : 'sem motivo informado' }
}

function nomeDoItem(item: unknown, indice: number): string {
  if (typeof item === 'object' && item !== null) {
    const arquivo = (item as Record<string, unknown>).arquivo // estreitado na condição
    if (typeof arquivo === 'string' && arquivo.trim().length > 0) return arquivo
  }
  return `deck nº ${indice + 1}`
}
