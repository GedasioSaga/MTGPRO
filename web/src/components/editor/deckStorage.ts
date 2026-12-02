/**
 * Onde os baralhos montados aqui ficam guardados.
 *
 * `localStorage`, e não o servidor, porque a lista de decks do `mtg-server` é
 * carregada dos `.lua` na subida e não tem rota de escrita: gravar no servidor
 * exigiria uma rota de escrita e uma decisão sobre de quem é o deck.
 *
 * A consequência, que é honesta dizer em voz alta: `localStorage` é POR
 * ORIGEM. Um baralho salvo em `localhost:5173` não existe em
 * `127.0.0.1:5173`, na 8787 do servidor nem no app desktop (que cai numa
 * porta livre qualquer quando a 8787 está ocupada). O lobby (`MatchSetup`) lê
 * daqui, então ele só enxerga o que foi salvo no MESMO endereço.
 *
 * Falha de escrita não derruba a tela: `localStorage` estoura cota, é bloqueado
 * em janela anônima de alguns navegadores e some quando o usuário limpa dados.
 * Todo caminho aqui devolve resultado, nunca lança.
 *
 * Escrita é cirúrgica: cada operação lê o objeto CRU, troca só a chave do
 * baralho em questão e grava de volta. Baralho que a leitura não entende (versão
 * futura, campo estragado) fica intocado no armazenamento em vez de sumir na
 * próxima gravação; JSON ilegível é copiado para `CHAVE_DE_RESGATE` antes de
 * ser substituído.
 */
import type { Baralho, EntradaDeck, OrigemDaImportacao } from './deckModel'
// Extensão explícita: import de VALOR, e `node --test --experimental-strip-types`
// resolve arquivo sem bundler (mesmo padrão de `hud/deckEmbutido.ts`).
import { normalizarAcabamento } from '../card/acabamento.ts'

const CHAVE = 'mtgpro.baralhos.v1'
/** Cópia do conteúdo ilegível, feita uma vez, antes de qualquer sobrescrita. */
export const CHAVE_DE_RESGATE = `${CHAVE}.ilegivel`

/** O pedaço de `Storage` que o módulo usa — o teste passa um falso. */
export interface Armazenamento {
  getItem(chave: string): string | null
  setItem(chave: string, valor: string): void
}

/** `localStorage`, ou `null` onde ele não existe ou o acesso lança. */
function navegador(): Armazenamento | null {
  try {
    return typeof window === 'undefined' ? null : window.localStorage
  } catch {
    return null
  }
}

export interface ResultadoDeGravacao {
  ok: boolean
  erro: string | null
}

/** Favoritos primeiro; dentro de cada grupo, do mais recente para o mais antigo. */
export function listarBaralhos(armazenamento: Armazenamento | null = navegador()): Baralho[] {
  const { dados } = lerCru(armazenamento)
  const saida: Baralho[] = []
  for (const [id, valor] of Object.entries(dados)) {
    const baralho = normalizarBaralho(id, valor)
    if (baralho !== null) saida.push(baralho)
  }
  return saida.sort((a, b) => {
    const favorito = Number(b.favorito === true) - Number(a.favorito === true)
    return favorito !== 0 ? favorito : b.atualizadoEm.localeCompare(a.atualizadoEm)
  })
}

/**
 * Grava o baralho. A estrela é da grade, não do editor: o favorito já gravado
 * vence o que veio no objeto, senão salvar um deck aberto antes de estrelá-lo
 * apagaria a estrela.
 */
export function salvarBaralho(
  baralho: Baralho,
  armazenamento: Armazenamento | null = navegador(),
): ResultadoDeGravacao {
  return alterarCru(armazenamento, (dados) => {
    const anterior = dados[baralho.id]
    const favoritoGravado =
      typeof anterior === 'object' && anterior !== null
        ? (anterior as Record<string, unknown>).favorito
        : undefined
    dados[baralho.id] = {
      ...baralho,
      favorito: typeof favoritoGravado === 'boolean' ? favoritoGravado : baralho.favorito === true,
    }
  })
}

export function apagarBaralho(id: string, armazenamento: Armazenamento | null = navegador()): ResultadoDeGravacao {
  return alterarCru(armazenamento, (dados) => {
    delete dados[id]
  })
}

/** Liga ou desliga a estrela sem mexer em `atualizadoEm`: favoritar não é editar. */
export function marcarFavorito(
  id: string,
  favorito: boolean,
  armazenamento: Armazenamento | null = navegador(),
): ResultadoDeGravacao {
  return alterarCru(armazenamento, (dados) => {
    const atual = dados[id]
    if (typeof atual !== 'object' || atual === null) return
    dados[id] = { ...(atual as Record<string, unknown>), favorito }
  })
}

interface LeituraCrua {
  dados: Record<string, unknown>
  /** O texto guardado quando ele não é um objeto JSON; `null` quando está bom. */
  ilegivel: string | null
}

function lerCru(armazenamento: Armazenamento | null): LeituraCrua {
  if (armazenamento === null) return { dados: {}, ilegivel: null }
  let bruto: string | null
  try {
    bruto = armazenamento.getItem(CHAVE)
  } catch {
    return { dados: {}, ilegivel: null }
  }
  if (bruto === null) return { dados: {}, ilegivel: null }
  try {
    const dados: unknown = JSON.parse(bruto)
    if (typeof dados !== 'object' || dados === null || Array.isArray(dados)) return { dados: {}, ilegivel: bruto }
    return { dados: { ...(dados as Record<string, unknown>) }, ilegivel: null }
  } catch {
    // JSON corrompido por versão antiga ou edição manual: a tela começa do
    // zero, e o texto vai para o resgate antes da primeira gravação.
    return { dados: {}, ilegivel: bruto }
  }
}

function alterarCru(
  armazenamento: Armazenamento | null,
  mudar: (dados: Record<string, unknown>) => void,
): ResultadoDeGravacao {
  if (armazenamento === null) return { ok: false, erro: 'o navegador não deixa gravar aqui' }
  try {
    const { dados, ilegivel } = lerCru(armazenamento)
    if (ilegivel !== null && armazenamento.getItem(CHAVE_DE_RESGATE) === null) {
      armazenamento.setItem(CHAVE_DE_RESGATE, ilegivel)
    }
    mudar(dados)
    armazenamento.setItem(CHAVE, JSON.stringify(dados))
    return { ok: true, erro: null }
  } catch (causa: unknown) {
    const detalhe = causa instanceof Error ? causa.message : 'motivo desconhecido'
    return { ok: false, erro: `não deu para gravar no navegador: ${detalhe}` }
  }
}

/**
 * O que veio do `localStorage` é entrada externa como qualquer outra — pode
 * ter sido escrito por uma versão anterior do editor. Campo faltando derruba o
 * baralho inteiro em vez de virar `undefined` no meio da tela.
 */
function normalizarBaralho(id: string, valor: unknown): Baralho | null {
  if (typeof valor !== 'object' || valor === null) return null
  const r = valor as Record<string, unknown>
  if (typeof r.nome !== 'string' || typeof r.formato !== 'string') return null
  const principal = normalizarEntradas(r.principal)
  const reserva = normalizarEntradas(r.reserva)
  const comandante = normalizarEntradas(r.comandante === null ? [] : [r.comandante])
  return {
    id: typeof r.id === 'string' ? r.id : id,
    nome: r.nome,
    formato: r.formato,
    principal,
    reserva,
    comandante: comandante[0] ?? null,
    atualizadoEm: typeof r.atualizadoEm === 'string' ? r.atualizadoEm : new Date(0).toISOString(),
    favorito: r.favorito === true,
    capa: typeof r.capa === 'string' ? r.capa : null,
    ...origemDaImportacao(r.importacao),
  }
}

/**
 * O carimbo da importação do Forge. Estragado conta como ausente: o baralho
 * abre normal, e a próxima importação o trata como "não sei se você mexeu".
 */
function origemDaImportacao(valor: unknown): { importacao?: OrigemDaImportacao } {
  if (typeof valor !== 'object' || valor === null) return {}
  const r = valor as Record<string, unknown>
  const origem = r.origem === 'forge' || r.origem === 'precon' || r.origem === 'edhrec' ? r.origem : null
  if (
    origem === null ||
    typeof r.arquivo !== 'string' ||
    typeof r.assinatura !== 'string' ||
    typeof r.importadoEm !== 'string'
  ) {
    return {}
  }
  return { importacao: { origem, arquivo: r.arquivo, assinatura: r.assinatura, importadoEm: r.importadoEm } }
}

function normalizarEntradas(valor: unknown): EntradaDeck[] {
  if (!Array.isArray(valor)) return []
  const saida: EntradaDeck[] = []
  for (const item of valor) {
    if (typeof item !== 'object' || item === null) continue
    const r = item as Record<string, unknown>
    const carta = r.carta
    if (typeof carta !== 'object' || carta === null) continue
    const c = carta as Record<string, unknown>
    if (typeof c.nome !== 'string' || typeof c.chave !== 'string') continue
    const quantidade = typeof r.quantidade === 'number' ? Math.floor(r.quantidade) : 0
    if (quantidade <= 0) continue
    saida.push({
      carta: {
        chave: c.chave,
        oracleId: typeof c.oracleId === 'string' ? c.oracleId : null,
        nome: c.nome,
        manaCost: texto(c.manaCost),
        manaValue: typeof c.manaValue === 'number' ? c.manaValue : 0,
        colors: letras(c.colors),
        colorIdentity: letras(c.colorIdentity),
        typeLine: texto(c.typeLine),
        rarity: texto(c.rarity, 'common'),
        setCode: texto(c.setCode),
        playable: c.playable === true,
        unsupportedReason: typeof c.unsupportedReason === 'string' ? c.unsupportedReason : null,
        imageArtCrop: typeof c.imageArtCrop === 'string' ? c.imageArtCrop : null,
        imageNormal: typeof c.imageNormal === 'string' ? c.imageNormal : null,
        oracleText: typeof c.oracleText === 'string' ? c.oracleText : '',
        power: inteiroOuNulo(c.power),
        toughness: inteiroOuNulo(c.toughness),
        legalities: mapaDeTexto(c.legalities),
        // Só presente quando verdadeiro: baralho do catálogo continua com a
        // mesma forma de antes, campo a campo.
        ...(c.foraDoCatalogo === true ? { foraDoCatalogo: true } : {}),
      },
      quantidade,
      printingId: typeof r.printingId === 'string' ? r.printingId : null,
      imagemEscolhida: typeof r.imagemEscolhida === 'string' ? r.imagemEscolhida : null,
      // Ausente em baralho de antes do acabamento: vira o normal, sem migrar.
      acabamento: normalizarAcabamento(r.acabamento),
    })
  }
  return saida
}

function texto(valor: unknown, padrao = ''): string {
  return typeof valor === 'string' ? valor : padrao
}

function inteiroOuNulo(valor: unknown): number | null {
  return typeof valor === 'number' && Number.isInteger(valor) ? valor : null
}

function letras(valor: unknown): string[] {
  return Array.isArray(valor) ? valor.filter((v): v is string => typeof v === 'string') : []
}

function mapaDeTexto(valor: unknown): Record<string, string> {
  if (typeof valor !== 'object' || valor === null || Array.isArray(valor)) return {}
  const saida: Record<string, string> = {}
  for (const [chave, item] of Object.entries(valor as Record<string, unknown>)) {
    if (typeof item === 'string') saida[chave] = item
  }
  return saida
}
