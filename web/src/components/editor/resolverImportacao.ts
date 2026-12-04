/**
 * Das linhas lidas (`deckText.ts`) às cartas do catálogo, e às artes pedidas.
 *
 * Duas passadas:
 * 1. **nome em lote** (`POST /api/cards/lookup`) — o nome inteiro e, quando
 *    ele não casa, a face da frente (`Urabrask`, `Agadeem's Awakening`, como o
 *    Arena e o `.dck` do Forge escrevem): o servidor devolve a carta inteira
 *    `A // B`, e o índice daqui liga o nome pedido a ela pela frente;
 * 2. **impressão** (`GET /api/cards/:id/printings?set=`) — só para linha que
 *    trouxe `(SET) 123`, e só depois de a carta estar resolvida.
 *
 * Não há mais busca por texto (`GET /api/cards?q=`) para o que o lookup não
 * acha: custava ~1,2 s por nome, e 64 frentes de dupla face levavam a
 * importação dos 25 decks do Forge a ~50 s (medido em 02/12/2026). Nome que o
 * lookup não acha vira carta fora do catálogo (`linhasComCartas`) — inclusive
 * nome escrito sem o acento do catálogo (`Lim-Dul's Vault`), que só a busca
 * por texto achava.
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
  /**
   * O lookup em lote. Para o nome que não casa inteiro, devolve a carta cuja
   * face da frente casa (`Urabrask` → `Urabrask // The Great Work`), como
   * `POST /api/cards/lookup` faz.
   */
  buscarPorNomes(nomes: readonly string[]): Promise<{ cartas: CartaCatalogo[]; ausentes: string[] }>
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

/** Requisições simultâneas na passada de impressão — o servidor é local, mas é um só. */
const EM_PARALELO = 6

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

  // 1ª passada — nome inteiro ou face da frente, em lote. A carta de dupla
  // face volta como `A // B`; o índice a acha pela frente do nome pedido.
  const lote = await deps.buscarPorNomes(nomes)
  for (const carta of lote.cartas) indice.guardar(carta)

  const resolvidas: LinhaResolvida[] = []
  const naoAchadas: LinhaDeDeck[] = []
  for (const linha of linhas) {
    const carta = indice.achar(linha.nome)
    if (carta === null) naoAchadas.push(linha)
    else resolvidas.push({ linha, carta, impressao: null })
  }

  if (opcoes.impressoes === false) return { resolvidas, naoAchadas }

  // 2ª passada — a arte pedida por `(SET) 123`. Uma consulta por combinação.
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

export interface ImportacaoPreparada {
  /** O que o catálogo achou e o que não achou — para o cache e o relatório. */
  resultado: ResultadoDaResolucao
  /** Toda linha com a sua carta, a entrada de `aplicarImportacao`. */
  todas: LinhaResolvida[]
  /** A aplicação sobre o baralho aberto, para o relatório. */
  previa: ImportacaoAplicada
}

/**
 * Resolve as linhas e prepara a aplicação no baralho em que a importação
 * COMEÇOU. `baralhoAberto` é lido antes e depois do `await`: a resolução leva
 * segundos, o Esc fecha a janela do texto sem esperar, e o jogador pode abrir
 * outro baralho nesse meio-tempo.
 *
 * `null` quando o baralho aberto já é outro: aplicar no de agora misturava a
 * lista no deck errado, que ainda ficava "editado" e podia ser salvo assim.
 */
export async function prepararImportacao(
  linhas: readonly LinhaDeDeck[],
  deps: DependenciasDeResolucao,
  baralhoAberto: () => Baralho,
  opcoes: OpcoesDeAplicacao,
): Promise<ImportacaoPreparada | null> {
  const origem = baralhoAberto().id
  const resultado = await resolverLinhas(linhas, deps)
  const atual = baralhoAberto()
  if (atual.id !== origem) return null
  const todas = linhasComCartas(linhas, resultado)
  return { resultado, todas, previa: aplicarImportacao(atual, todas, opcoes) }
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
