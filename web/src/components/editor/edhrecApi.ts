/**
 * Cliente das rotas do EDHREC e dos decks prontos (`edhrecDados.ts` tem o
 * contrato e a leitura). Com `?fixture=edhrec…` na URL, nada vai à rede: as
 * respostas são as falsas de `dev/fixtureEdhrec.ts`.
 */
import { API_BASE, fetchCardPage } from '../../net/api'
import { DEPENDENCIAS_DA_FIXTURE, FIXTURE_EDHREC, comandantesDaFixture, respostaDaFixture } from '../../dev/fixtureEdhrec'
import { dependenciasDeResolucao } from './deckApi'
import type { DeckMedio, ListaDePrecons, Precon, RespostaDoComandante } from './edhrecDados'
import { lerDeckMedio, lerListaDePrecons, lerPrecon, lerRespostaDoComandante } from './edhrecDados'
import type { DependenciasDeResolucao } from './resolverImportacao'

/** Sugestões do autocompletar de comandante. */
const SUGESTOES = 8
/** Resposta de erro maior que isso é página HTML de proxy, não frase para o jogador. */
const MAX_MENSAGEM = 300

function ehRegistro(v: unknown): v is Record<string, unknown> {
  return typeof v === 'object' && v !== null
}

/** A frase do servidor (JSON `{erro}`/`{mensagem}` ou texto puro), ou uma nossa pelo status. */
async function erroDaResposta(res: Response, rota: string): Promise<Error> {
  let mensagem = ''
  try {
    const bruto = (await res.text()).trim()
    try {
      const corpo: unknown = JSON.parse(bruto)
      if (ehRegistro(corpo)) {
        const achada = [corpo.erro, corpo.mensagem, corpo.message, corpo.error].find((v): v is string => typeof v === 'string')
        mensagem = achada ?? ''
      } else if (typeof corpo === 'string') {
        mensagem = corpo
      }
    } catch {
      mensagem = bruto
    }
  } catch {
    mensagem = ''
  }
  if (mensagem.length > 0 && mensagem.length <= MAX_MENSAGEM && !mensagem.startsWith('<')) return new Error(mensagem)
  if (res.status === 404) return new Error(`este servidor ainda não oferece ${rota}`)
  if (res.status === 503) return new Error('sem internet e sem cópia guardada; tente de novo quando a rede voltar')
  return new Error(`${rota} respondeu ${res.status}`)
}

async function pedir(caminho: string, rota: string, signal?: AbortSignal): Promise<unknown> {
  let res: Response
  try {
    res = await fetch(`${API_BASE}${caminho}`, { signal })
  } catch (causa: unknown) {
    if (causa instanceof DOMException && causa.name === 'AbortError') throw causa
    throw new Error('não deu para falar com o servidor do MTGPRO')
  }
  if (!res.ok) throw await erroDaResposta(res, rota)
  try {
    const corpo: unknown = await res.json()
    return corpo
  } catch {
    // 200 com HTML (proxy, página de fallback): frase de tela, não "Unexpected token '<'".
    throw new Error(`${rota} respondeu num formato que o MTGPRO não conhece`)
  }
}

export async function buscarComandanteNoEdhrec(nome: string, signal?: AbortSignal): Promise<RespostaDoComandante> {
  const corpo = FIXTURE_EDHREC !== null
    ? await respostaDaFixture('comandante', nome)
    : await pedir(`/api/edhrec/comandante?nome=${encodeURIComponent(nome)}`, '/api/edhrec/comandante', signal)
  return lerRespostaDoComandante(corpo)
}

export async function buscarDeckMedio(nome: string, signal?: AbortSignal): Promise<DeckMedio> {
  const corpo = FIXTURE_EDHREC !== null
    ? await respostaDaFixture('deck-medio', nome)
    : await pedir(`/api/edhrec/deck-medio?nome=${encodeURIComponent(nome)}`, '/api/edhrec/deck-medio', signal)
  return lerDeckMedio(corpo)
}

export async function buscarListaDePrecons(signal?: AbortSignal): Promise<ListaDePrecons> {
  const corpo = FIXTURE_EDHREC !== null ? await respostaDaFixture('precons', '') : await pedir('/api/precons', '/api/precons', signal)
  return lerListaDePrecons(corpo)
}

export async function buscarPrecon(arquivo: string, signal?: AbortSignal): Promise<Precon> {
  const corpo = FIXTURE_EDHREC !== null
    ? await respostaDaFixture('precon', arquivo)
    : await pedir(`/api/precons/${encodeURIComponent(arquivo)}`, '/api/precons', signal)
  return lerPrecon(corpo)
}

/** Nomes de comandante para o autocompletar: criaturas e planeswalkers lendários do catálogo. */
export async function sugerirComandantes(texto: string, signal?: AbortSignal): Promise<string[]> {
  const pagina = FIXTURE_EDHREC !== null
    ? { items: await comandantesDaFixture(texto) }
    : await fetchCardPage({ text: texto, typeText: 'Legendary', types: ['creature', 'planeswalker'], limit: SUGESTOES, offset: 0 }, signal)
  return [...new Set(pagina.items.map((c) => c.name))]
}

/** A resolução de nomes no catálogo — a falsa quando a fixture está ligada. */
export function dependenciasDaImportacao(): DependenciasDeResolucao {
  return FIXTURE_EDHREC !== null ? DEPENDENCIAS_DA_FIXTURE : dependenciasDeResolucao
}
