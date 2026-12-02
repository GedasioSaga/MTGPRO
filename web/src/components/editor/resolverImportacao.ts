/**
 * Das linhas lidas (`deckText.ts`) às cartas do catálogo, e às artes pedidas.
 *
 * Três passadas, da mais barata para a mais cara:
 * 1. **nome exato em lote** (`POST /api/cards/lookup`) — resolve quase tudo;
 * 2. **busca pela frente** (`GET /api/cards?q=`) — para o que o exato não
 *    acha: só a face da frente (`Urabrask`, como o Arena exporta) e nome sem
 *    acento (`Lim-Dul's Vault`), comparados sem caixa e sem acento;
 * 3. **impressão** (`GET /api/cards/:id/printings?set=`) — só para linha que
 *    trouxe `(SET) 123`, e só depois de a carta estar resolvida.
 *
 * As chamadas de rede chegam por injeção (`DependenciasDeResolucao`): é o que
 * deixa o teste rodar com um catálogo falso, sem servidor.
 */
import type { Baralho, CartaCatalogo } from './deckModel'
import type { LinhaDeDeck } from './deckText'
// Extensão explícita só no import de VALOR, para o `node --test`.
import { adicionar, cartaForaDoCatalogo, escolherImpressao, trocarFormato } from './deckModel.ts'
import { dobrarNome, frenteDoNome } from './deckText.ts'

export interface ImpressaoEscolhida {
  printingId: string
  imagem: string | null
}

export interface DependenciasDeResolucao {
  buscarPorNomes(nomes: readonly string[]): Promise<{ cartas: CartaCatalogo[]; ausentes: string[] }>
  /** Nomes de carta que a busca larga devolve para o texto. */
  buscarPorTexto(texto: string): Promise<readonly string[]>
  buscarImpressao(carta: CartaCatalogo, colecao: string, coletor: string | null): Promise<ImpressaoEscolhida | null>
}

export interface LinhaResolvida {
  linha: LinhaDeDeck
  carta: CartaCatalogo
  impressao: ImpressaoEscolhida | null
}

export interface ResultadoDaResolucao {
  resolvidas: LinhaResolvida[]
  /** Linhas que nenhuma passada achou, na ordem do texto. */
  naoAchadas: LinhaDeDeck[]
}

/** Requisições simultâneas na 2ª e 3ª passadas — o servidor é local, mas é um só. */
const EM_PARALELO = 6

/** Palavra curta demais casa com metade do catálogo e não ajuda a achar nada. */
const MENOR_PALAVRA_UTIL = 4

/** Índice do catálogo por nome inteiro e pela face da frente, os dois dobrados. */
class Indice {
  private readonly porNome = new Map<string, CartaCatalogo>()
  private readonly porFrente = new Map<string, CartaCatalogo>()

  guardar(carta: CartaCatalogo): void {
    this.porNome.set(dobrarNome(carta.nome), carta)
    const frente = dobrarNome(frenteDoNome(carta.nome))
    // A frente é atalho, não identidade: se duas cartas dividirem a frente,
    // fica a primeira, e o nome inteiro continua desambiguando.
    if (!this.porFrente.has(frente)) this.porFrente.set(frente, carta)
  }

  achar(nome: string): CartaCatalogo | null {
    const inteiro = dobrarNome(nome)
    const frente = dobrarNome(frenteDoNome(nome))
    return (
      this.porNome.get(inteiro) ??
      this.porFrente.get(inteiro) ??
      this.porNome.get(frente) ??
      this.porFrente.get(frente) ??
      null
    )
  }
}

export interface OpcoesDeResolucao {
  /**
   * Faz a 3ª passada (a arte de `(SET) 123`). Desligada na importação em lote
   * do Forge: todo `.dck` traz coleção em toda linha, e 25 decks viravam
   * ~2.500 consultas de impressão para uma arte que o Forge escolheu, não o
   * jogador.
   */
  impressoes?: boolean
}

export async function resolverLinhas(
  linhas: readonly LinhaDeDeck[],
  deps: DependenciasDeResolucao,
  opcoes: OpcoesDeResolucao = {},
): Promise<ResultadoDaResolucao> {
  const indice = new Indice()
  const nomes = [...new Set(linhas.map((l) => l.nome))]
  if (nomes.length === 0) return { resolvidas: [], naoAchadas: [] }

  // 1ª passada — nome exato, em lote.
  const exato = await deps.buscarPorNomes(nomes)
  for (const carta of exato.cartas) indice.guardar(carta)

  // 2ª passada — o que sobrou, pela busca larga.
  const pendentes = nomes.filter((nome) => indice.achar(nome) === null)
  const achadosNaBusca = await emLotes(pendentes, (nome) => nomeNaBusca(nome, deps))
  const novos = [...new Set(achadosNaBusca.filter((n): n is string => n !== null))]
  if (novos.length > 0) {
    const completos = await deps.buscarPorNomes(novos)
    for (const carta of completos.cartas) indice.guardar(carta)
  }
  // O nome achado na busca responde pelo nome pedido, que não casa sozinho
  // (é o caso de `Urabrask` ou de `Lim-Dul's Vault`).
  const apelidos = new Map<string, CartaCatalogo>()
  pendentes.forEach((pedido, i) => {
    const achado = achadosNaBusca[i]
    const carta = achado === null ? null : indice.achar(achado)
    if (carta !== null) apelidos.set(pedido, carta)
  })

  const resolvidas: LinhaResolvida[] = []
  const naoAchadas: LinhaDeDeck[] = []
  for (const linha of linhas) {
    const carta = indice.achar(linha.nome) ?? apelidos.get(linha.nome) ?? null
    if (carta === null) naoAchadas.push(linha)
    else resolvidas.push({ linha, carta, impressao: null })
  }

  if (opcoes.impressoes === false) return { resolvidas, naoAchadas }

  // 3ª passada — a arte pedida por `(SET) 123`. Uma consulta por combinação.
  const pedidos = new Map<string, LinhaResolvida[]>()
  for (const r of resolvidas) {
    if (r.linha.colecao === null) continue
    const chave = `${r.carta.chave}|${r.linha.colecao}|${r.linha.coletor ?? ''}`
    pedidos.set(chave, [...(pedidos.get(chave) ?? []), r])
  }
  const grupos = [...pedidos.values()]
  const impressoes = await emLotes(grupos, (grupo) => {
    const { carta, linha } = grupo[0]
    return deps.buscarImpressao(carta, linha.colecao ?? '', linha.coletor).catch(() => null)
  })
  grupos.forEach((grupo, i) => {
    for (const r of grupo) r.impressao = impressoes[i]
  })

  return { resolvidas, naoAchadas }
}

/**
 * O nome do catálogo que a busca larga devolve para o nome pedido, ou `null`.
 *
 * Tenta a frente inteira primeiro e, se nada casar, a maior palavra só de
 * letras simples — é ela que acha `Lim-Dûl's Vault` a partir de `Vault`, já
 * que o `LIKE` do banco não ignora acento.
 */
async function nomeNaBusca(nome: string, deps: DependenciasDeResolucao): Promise<string | null> {
  const alvoInteiro = dobrarNome(nome)
  const alvoFrente = dobrarNome(frenteDoNome(nome))
  for (const consulta of consultasPara(nome)) {
    let candidatos: readonly string[]
    try {
      candidatos = await deps.buscarPorTexto(consulta)
    } catch {
      continue
    }
    const achado = candidatos.find((candidato) => {
      const inteiro = dobrarNome(candidato)
      return inteiro === alvoInteiro || dobrarNome(frenteDoNome(candidato)) === alvoFrente
    })
    if (achado !== undefined) return achado
  }
  return null
}

/**
 * Toda linha lida com a sua carta, na ordem do texto: a do catálogo quando a
 * resolução achou, e uma carta fora do catálogo (`cartaForaDoCatalogo`, só o
 * nome) quando não achou.
 *
 * É o que impede a carta nova de sumir: antes, linha não achada ficava fora do
 * baralho e só aparecia no relatório — um `.dck` de 100 virava deck de 99.
 */
export function linhasComCartas(
  linhas: readonly LinhaDeDeck[],
  resultado: ResultadoDaResolucao,
): LinhaResolvida[] {
  const porLinha = new Map<LinhaDeDeck, LinhaResolvida>()
  for (const r of resultado.resolvidas) porLinha.set(r.linha, r)
  return linhas.map(
    (linha) => porLinha.get(linha) ?? { linha, carta: cartaForaDoCatalogo(linha.nome), impressao: null },
  )
}

export function consultasPara(nome: string): string[] {
  const frente = frenteDoNome(nome)
  const consultas = [frente]
  const palavras = frente
    .split(/[^A-Za-z]+/)
    .filter((p) => p.length >= MENOR_PALAVRA_UTIL)
    .sort((a, b) => b.length - a.length)
  if (palavras.length > 0 && palavras[0] !== frente) consultas.push(palavras[0])
  return consultas
}

export interface OpcoesDeAplicacao {
  /** O formato aberto já tem zona de comando. */
  exigeComandante: boolean
  /** Slug do formato de Commander, se o servidor oferece um; `null` não troca. */
  formatoComComandante: string | null
}

export interface ImportacaoAplicada {
  baralho: Baralho
  /** Cópias que entraram, comandante incluído. */
  adicionadas: number
  /** Cartas que receberam a arte de `(SET) 123`. */
  artes: number
  /** O que a importação decidiu por conta própria, em frase de tela. */
  avisos: string[]
}

/**
 * Põe as linhas resolvidas no baralho — sem rede, sem React, para poder ser
 * testada e rodada duas vezes (o modo estrito do React roda o atualizador de
 * estado duas vezes, e o relatório tem de sair igual).
 *
 * Duas decisões ficam visíveis em `avisos` em vez de acontecerem caladas:
 * - lista com seção Commander num formato sem comandante troca o formato para
 *   Commander — senão o comandante ficaria numa zona que a tela nem desenha;
 * - um segundo comandante (parceiros, CR 702.124) entra no deck principal: o
 *   baralho daqui tem uma zona de comando só, e trocar o primeiro pelo segundo
 *   em silêncio era o defeito de antes.
 */
export function aplicarImportacao(
  inicial: Baralho,
  resolvidas: readonly LinhaResolvida[],
  opcoes: OpcoesDeAplicacao,
): ImportacaoAplicada {
  let baralho = inicial
  const avisos: string[] = []
  let adicionadas = 0
  const artes = new Set<string>()

  const comandantes = resolvidas.filter((r) => r.linha.zona === 'comandante')
  if (comandantes.length > 0 && !opcoes.exigeComandante && opcoes.formatoComComandante !== null) {
    baralho = trocarFormato(baralho, opcoes.formatoComComandante)
    avisos.push('A lista declara comandante: o formato do baralho passou para Commander.')
  }
  const comandante = comandantes[0]?.carta ?? null
  const anterior = inicial.comandante?.carta ?? null
  if (comandante !== null && anterior !== null && anterior.chave !== comandante.chave) {
    avisos.push(`${comandante.nome} assumiu a zona de comando no lugar de ${anterior.nome}.`)
  }

  for (const r of resolvidas) {
    let zona = r.linha.zona
    let quantidade = r.linha.quantidade
    if (zona === 'comandante') {
      if (comandante !== null && r.carta.chave !== comandante.chave) {
        zona = 'principal'
        avisos.push(
          `${r.carta.nome} veio como segundo comandante (parceiro). O MTGPRO ainda joga com um comandante só, então ela entrou no deck principal.`,
        )
      } else {
        quantidade = 1
      }
    }
    baralho = adicionar(baralho, zona, r.carta, quantidade)
    adicionadas += quantidade
    if (r.impressao !== null) {
      baralho = escolherImpressao(baralho, zona, r.carta.chave, r.impressao.printingId, r.impressao.imagem)
      artes.add(`${zona}|${r.carta.chave}`)
    }
  }
  return { baralho, adicionadas, artes: artes.size, avisos }
}

/** `Promise.all` com teto de simultâneas, mantendo a ordem da entrada. */
async function emLotes<T, R>(itens: readonly T[], tarefa: (item: T) => Promise<R>): Promise<R[]> {
  const saida: R[] = new Array<R>(itens.length)
  let proximo = 0
  async function trabalhador(): Promise<void> {
    while (proximo < itens.length) {
      const i = proximo
      proximo += 1
      saida[i] = await tarefa(itens[i])
    }
  }
  const quantos = Math.min(EM_PARALELO, itens.length)
  await Promise.all(Array.from({ length: quantos }, () => trabalhador()))
  return saida
}
