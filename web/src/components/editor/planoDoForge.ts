/**
 * Importar os decks do Forge (`GET /api/forge/decks`) para os baralhos deste
 * navegador, sem apagar nem atropelar o que é do jogador.
 *
 * Tudo aqui é puro: a rede chega por `DependenciasDeResolucao` (o mesmo
 * contrato da importação por texto) e a gravação por um `Armazenamento`, então
 * o plano inteiro roda no `node --test` com um catálogo falso.
 *
 * As regras, na ordem em que valem:
 * - o id do baralho é `forge-<slug do arquivo>` — o mesmo que a página
 *   improvisada `web/dist/importar-decks.html` gravava, para reconhecer o que
 *   ela já trouxe;
 * - deck que não existe aqui entra (**novo**);
 * - deck que existe e o jogador NÃO mexeu desde a última importação é
 *   substituído quando o Forge mudou (**atualizado**) e deixado quieto quando
 *   não mudou (**igual**);
 * - deck que o jogador mexeu nunca é sobrescrito: se o Forge tem versão nova,
 *   ele aparece como **editado** no resumo, com o aviso;
 * - "mexeu" é a `assinaturaDoBaralho` diferente do carimbo gravado na
 *   importação (`Baralho.importacao`).
 *
 * Carta que o catálogo não conhece entra pelo nome (`cartaForaDoCatalogo`) e
 * conta no deck: a página improvisada as descartava, e cinco decks ficaram com
 * 97-99 cartas.
 */
import type { Baralho, EntradaDeck, Zona } from './deckModel'
import type { ErroDeLinha } from './deckText'
import type { Armazenamento, ResultadoDeGravacao } from './deckStorage'
import type { DependenciasDeResolucao, LinhaResolvida } from './resolverImportacao'
import type { ArquivoIgnorado, DeckDoForge } from '../../net/forgeDecks'
// Extensão explícita só nos imports de VALOR, para o `node --test`.
import { lerRespostaDosDecksDoForge } from '../../net/forgeDecks.ts'
import { tamanhoDoDeck } from './deckModel.ts'
import { salvarBaralho } from './deckStorage.ts'
import { analisarTexto, nomeDoDck } from './deckText.ts'
import { aplicarImportacao, linhasComCartas, resolverLinhas } from './resolverImportacao.ts'

/** Prefixo dos ids de baralho que vieram do Forge. */
export const PREFIXO_DO_FORGE = 'forge-'

/** Slug do formato do deck com comandante, como `GET /api/formats` o nomeia. */
const FORMATO_COM_COMANDANTE = 'commander'
/**
 * Deck do Forge sem comandante: a pasta (`constructed`, `draft`…) não diz o
 * formato, e `casual` é o único que não reprova o que não sabemos julgar.
 */
const FORMATO_SEM_COMANDANTE = 'casual'

export type SituacaoDoDeck = 'novo' | 'atualizado' | 'igual' | 'editado'

export interface DeckPlanejado {
  id: string
  arquivo: string
  nome: string
  situacao: SituacaoDoDeck
  /** O baralho a gravar; `null` quando o armazenamento fica como está. */
  gravar: Baralho | null
  /** Nomes que o catálogo não conhece, que entraram pelo nome, sem repetir. */
  foraDoCatalogo: string[]
  /** Linhas do `.dck` que não deram para ler. */
  erros: ErroDeLinha[]
  /** O que a importação decidiu sozinha (parceiro no deck principal…). */
  avisos: string[]
  /** Cartas do deck importado, comandante incluído. */
  tamanho: number
}

export interface PlanoDoForge {
  /** A pasta que o servidor leu, para o resumo dizer de onde veio. */
  pasta: string
  decks: DeckPlanejado[]
  /** Recado do servidor; `null` sem recado. */
  aviso: string | null
  /** Arquivos que não viraram deck, e por quê. */
  ignorados: ArquivoIgnorado[]
}

/**
 * `Krenko, Mob Boss.dck` → `forge-krenko-mob-boss`. Sem acento, minúsculo,
 * qualquer outra coisa vira hífen — exatamente o que a página improvisada
 * fazia (`Be'lakor.dck` → `forge-be-lakor`).
 */
export function idDoDeckDoForge(arquivo: string): string {
  const semPasta = arquivo.split(/[\\/]/).pop() ?? arquivo
  return `${PREFIXO_DO_FORGE}${slug(semPasta.replace(/\.dck$/i, ''))}`
}

function slug(texto: string): string {
  const s = texto
    .normalize('NFD')
    .replace(/[̀-ͯ]/g, '')
    .toLowerCase()
    .replace(/[^a-z0-9]+/g, '-')
    .replace(/^-+|-+$/g, '')
  return s.length > 0 ? s : 'deck'
}

/**
 * Um id por deck da resposta. O mesmo arquivo em duas pastas
 * (`commander/Krenko.dck` e `constructed/Krenko.dck`) não pode virar o mesmo
 * baralho: o segundo leva a pasta no id.
 */
function idsUnicos(decks: readonly DeckDoForge[]): string[] {
  const usados = new Set<string>()
  return decks.map((deck) => {
    let id = idDoDeckDoForge(deck.arquivo)
    if (usados.has(id)) id = `${PREFIXO_DO_FORGE}${slug(deck.grupo)}-${id.slice(PREFIXO_DO_FORGE.length)}`
    const base = id
    for (let n = 2; usados.has(id); n += 1) id = `${base}-${n}`
    usados.add(id)
    return id
  })
}

/**
 * Impressão digital do que o jogador vê e edita no baralho: nome, formato,
 * capa e cada carta (zona, identidade, nome, quantidade, arte, acabamento).
 * Fica de fora o que não é edição — data, estrela de favorito e o próprio
 * carimbo. A ordem das cartas não conta.
 */
export function assinaturaDoBaralho(baralho: Baralho): string {
  const linha = (zona: Zona, e: EntradaDeck): string =>
    [zona, e.carta.chave, e.carta.nome, e.quantidade, e.printingId ?? '', e.acabamento ?? ''].join('|')
  const linhas = [
    ...baralho.principal.map((e) => linha('principal', e)),
    ...baralho.reserva.map((e) => linha('reserva', e)),
    ...(baralho.comandante === null ? [] : [linha('comandante', baralho.comandante)]),
  ].sort()
  return cyrb53([baralho.nome, baralho.formato, baralho.capa ?? '', ...linhas].join('\n'))
}

/**
 * cyrb53 (domínio público, bryc): hash de 53 bits, síncrono, igual no
 * navegador e no Node. Não é criptografia — só precisa dizer "mudou" sem
 * guardar a lista inteira no carimbo. As constantes são as do algoritmo.
 */
function cyrb53(texto: string): string {
  let h1 = 0xdeadbeef
  let h2 = 0x41c6ce57
  for (let i = 0; i < texto.length; i += 1) {
    const c = texto.charCodeAt(i)
    h1 = Math.imul(h1 ^ c, 2654435761)
    h2 = Math.imul(h2 ^ c, 1597334677)
  }
  h1 = Math.imul(h1 ^ (h1 >>> 16), 2246822507) ^ Math.imul(h2 ^ (h2 >>> 13), 3266489909)
  h2 = Math.imul(h2 ^ (h2 >>> 16), 2246822507) ^ Math.imul(h1 ^ (h1 >>> 13), 3266489909)
  return (4294967296 * (2097151 & h2) + (h1 >>> 0)).toString(36)
}

/**
 * Baralho `forge-` sem carimbo — gravado pela página improvisada. Conta como
 * intocado só quando é o deck novo MENOS cartas: era exatamente o defeito
 * dela (carta fora do catálogo descartada). Qualquer outra diferença — nome,
 * formato, carta que o Forge não tem, quantidade, arte, capa — é edição do
 * jogador, e edição não se sobrescreve.
 */
function ehImportacaoAntigaIntocada(salvo: Baralho, novo: Baralho): boolean {
  if (salvo.nome !== novo.nome || salvo.formato !== novo.formato) return false
  if (salvo.capa !== undefined && salvo.capa !== null) return false
  const chave = (zona: Zona, e: EntradaDeck): string => `${zona}|${e.carta.nome.toLowerCase()}`
  const noNovo = new Map<string, number>()
  for (const [zona, entradas] of zonas(novo)) for (const e of entradas) noNovo.set(chave(zona, e), e.quantidade)
  for (const [zona, entradas] of zonas(salvo)) {
    for (const e of entradas) {
      if (e.printingId !== null || (e.acabamento ?? null) !== null) return false
      if (noNovo.get(chave(zona, e)) !== e.quantidade) return false
    }
  }
  return true
}

function zonas(baralho: Baralho): [Zona, readonly EntradaDeck[]][] {
  return [
    ['principal', baralho.principal],
    ['reserva', baralho.reserva],
    ['comandante', baralho.comandante === null ? [] : [baralho.comandante]],
  ]
}

export interface Decisao {
  situacao: SituacaoDoDeck
  gravar: boolean
}

/**
 * Novo, atualizado, igual ou editado — a regra da importação, também usada
 * pelos decks prontos e médios (`planoDeOponentes.ts`).
 */
export function decidir(salvo: Baralho | undefined, novo: Baralho, assinaturaNova: string): Decisao {
  if (salvo === undefined) return { situacao: 'novo', gravar: true }
  if (salvo.importacao !== undefined) {
    const carimbo = salvo.importacao.assinatura
    // O Forge não mudou: nada a trazer, mexido ou não.
    if (assinaturaNova === carimbo) return { situacao: 'igual', gravar: false }
    const intocado = assinaturaDoBaralho(salvo) === carimbo
    return intocado ? { situacao: 'atualizado', gravar: true } : { situacao: 'editado', gravar: false }
  }
  if (!ehImportacaoAntigaIntocada(salvo, novo)) return { situacao: 'editado', gravar: false }
  // Sem carimbo e igual ao novo: grava assim mesmo, para ganhar o carimbo.
  const igual = assinaturaDoBaralho(salvo) === assinaturaNova
  return { situacao: igual ? 'igual' : 'atualizado', gravar: true }
}

/** O baralho de um `.dck`, já com as cartas resolvidas, e o que a montagem decidiu. */
function montarBaralho(
  id: string,
  deck: DeckDoForge,
  linhas: readonly LinhaResolvida[],
  agora: string,
): { baralho: Baralho; avisos: string[]; assinatura: string } {
  const temComandante = linhas.some((r) => r.linha.zona === 'comandante')
  const formato =
    temComandante || deck.grupo.toLowerCase() === FORMATO_COM_COMANDANTE ? FORMATO_COM_COMANDANTE : FORMATO_SEM_COMANDANTE
  const nome = nomeDoDck(deck.texto) ?? deck.arquivo.replace(/\.dck$/i, '')
  const base: Baralho = { id, nome, formato, principal: [], reserva: [], comandante: null, atualizadoEm: agora }
  const aplicada = aplicarImportacao(base, linhas, {
    exigeComandante: formato === FORMATO_COM_COMANDANTE,
    formatoComComandante: null,
  })
  // `aplicarImportacao` carimba a hora a cada carta; o plano usa uma só.
  const montado: Baralho = { ...aplicada.baralho, atualizadoEm: agora }
  const assinatura = assinaturaDoBaralho(montado)
  return {
    baralho: { ...montado, importacao: { origem: 'forge', arquivo: deck.arquivo, assinatura, importadoEm: agora } },
    avisos: aplicada.avisos,
    assinatura,
  }
}

/**
 * O plano da importação: o que entra, o que é substituído e o que fica, deck
 * a deck. Não grava nada (`gravarPlano` grava).
 *
 * Os nomes de TODOS os decks são resolvidos numa leva só — 25 decks de
 * Commander têm ~1.500 nomes distintos, que viram ~5 lotes de lookup em vez
 * de 25 rodadas.
 *
 * @param corpo o JSON de `GET /api/forge/decks`, como veio.
 * @param atuais os baralhos já gravados neste navegador.
 * @param agora carimbo de hora (ISO) de toda a importação.
 */
export async function planejarImportacaoDoForge(
  corpo: unknown,
  atuais: readonly Baralho[],
  deps: DependenciasDeResolucao,
  agora: string,
): Promise<PlanoDoForge> {
  const resposta = lerRespostaDosDecksDoForge(corpo)
  const ignorados = [...resposta.ignorados]
  const lidos = resposta.decks
    .map((deck) => ({ deck, analisado: analisarTexto(deck.texto) }))
    .filter(({ deck, analisado }) => {
      if (analisado.linhas.length > 0) return true
      ignorados.push({ arquivo: deck.arquivo, motivo: 'nenhuma carta lida no arquivo' })
      return false
    })

  const resultado = await resolverLinhas(
    lidos.flatMap(({ analisado }) => analisado.linhas),
    deps,
    { impressoes: false },
  )
  const ids = idsUnicos(lidos.map(({ deck }) => deck))
  const porId = new Map(atuais.map((b) => [b.id, b]))

  const decks = lidos.map(({ deck, analisado }, i): DeckPlanejado => {
    const id = ids[i]
    const linhas = linhasComCartas(analisado.linhas, resultado)
    const { baralho, avisos, assinatura } = montarBaralho(id, deck, linhas, agora)
    const { situacao, gravar } = decidir(porId.get(id), baralho, assinatura)
    const fora = linhas.filter((r) => r.carta.foraDoCatalogo === true).map((r) => r.carta.nome)
    return {
      id,
      arquivo: deck.arquivo,
      nome: baralho.nome,
      situacao,
      gravar: gravar ? baralho : null,
      foraDoCatalogo: [...new Set(fora)],
      erros: analisado.erros,
      avisos,
      tamanho: tamanhoDoDeck(baralho),
    }
  })

  return { pasta: resposta.pasta, decks, aviso: resposta.aviso, ignorados }
}

export interface ResultadoDoPlano {
  gravados: number
  /** A primeira falha de gravação; `null` quando tudo foi gravado. */
  falha: string | null
}

/**
 * Grava o que o plano manda gravar. Para na primeira falha: `localStorage`
 * cheio não vai melhorar no deck seguinte, e o resumo diz quantos entraram.
 * `salvarBaralho` preserva a estrela de favorito já gravada.
 */
export function gravarPlano(plano: PlanoDoForge, armazenamento?: Armazenamento | null): ResultadoDoPlano {
  let gravados = 0
  for (const deck of plano.decks) {
    if (deck.gravar === null) continue
    const resultado: ResultadoDeGravacao = salvarBaralho(deck.gravar, armazenamento)
    if (!resultado.ok) return { gravados, falha: resultado.erro ?? 'não deu para gravar' }
    gravados += 1
  }
  return { gravados, falha: null }
}

export interface ResumoDoForge {
  novos: number
  atualizados: number
  /** Iguais e editados: os que ficaram como estavam. */
  mantidos: number
  /** Mantidos porque o jogador mexeu, com versão nova no Forge. */
  editados: readonly DeckPlanejado[]
  /** Decks com carta fora do catálogo. */
  comCartasFora: readonly DeckPlanejado[]
}

export function resumirPlano(plano: PlanoDoForge): ResumoDoForge {
  const contar = (situacao: SituacaoDoDeck): number => plano.decks.filter((d) => d.situacao === situacao).length
  const editados = plano.decks.filter((d) => d.situacao === 'editado')
  return {
    novos: contar('novo'),
    atualizados: contar('atualizado'),
    mantidos: contar('igual') + editados.length,
    editados,
    comCartasFora: plano.decks.filter((d) => d.foraDoCatalogo.length > 0),
  }
}

/** `3 novos · 2 atualizados · 20 mantidos`, ou a frase de quando não veio deck nenhum. */
export function fraseDoResumo(resumo: ResumoDoForge): string {
  const total = resumo.novos + resumo.atualizados + resumo.mantidos
  if (total === 0) return 'Nenhum deck do Forge para importar.'
  return [
    `${resumo.novos} ${resumo.novos === 1 ? 'novo' : 'novos'}`,
    `${resumo.atualizados} ${resumo.atualizados === 1 ? 'atualizado' : 'atualizados'}`,
    `${resumo.mantidos} ${resumo.mantidos === 1 ? 'mantido' : 'mantidos'}`,
  ].join(' · ')
}
