/**
 * Decks prontos de Commander e decks médios do EDHREC como baralhos deste
 * navegador — os oponentes "de fora" do Laboratório.
 *
 * O mesmo caminho da importação do Forge (`planoDoForge.ts`): os nomes viram
 * linhas, as linhas são resolvidas no catálogo numa leva só
 * (`resolverLinhas`), carta que o catálogo não conhece entra pelo nome
 * (`linhasComCartas`) e a regra de novo/atualizado/igual/editado é a mesma
 * (`decidir`): deck que o jogador mexeu depois de importar nunca é
 * sobrescrito.
 *
 * Os ids são `precon-<arquivo>` e `medio-<slug do comandante>`, em slug (sem
 * acento, minúsculo, hífen no resto), para o id ser estável entre importações
 * e servir de chave no `localStorage`.
 */
import type { Baralho } from './deckModel'
import type { LinhaDeDeck } from './deckText'
import type { CartaComQuantidade, DeckMedio, Precon } from './edhrecDados'
import type { DeckPlanejado, PlanoDoForge } from './planoDoForge'
import type { DependenciasDeResolucao, LinhaResolvida } from './resolverImportacao'
// Extensão explícita só nos imports de VALOR, para o `node --test`.
import { tamanhoDoDeck } from './deckModel.ts'
import { dobrarNome } from './deckText.ts'
import { PREFIXO_DO_MEDIO, PREFIXO_DO_PRECON } from './origemDoBaralho.ts'
import { assinaturaDoBaralho, decidir } from './planoDoForge.ts'
import { aplicarImportacao, linhasComCartas, resolverLinhas } from './resolverImportacao.ts'

const FORMATO = 'commander'

/** Uma lista pronta para virar baralho: de um deck pronto ou de um deck médio. */
export interface ListaDeOponente {
  id: string
  nome: string
  origem: 'precon' | 'edhrec'
  /** O arquivo do deck pronto, ou o slug do comandante no EDHREC. */
  referencia: string
  comandantes: readonly string[]
  cartas: readonly CartaComQuantidade[]
}

/**
 * `Krenko, Mob Boss` → `krenko-mob-boss`. O apóstrofo some sem virar hífen
 * (`Be'lakor` → `belakor`), como o EDHREC escreve os slugs dele.
 */
export function slugDoNome(nome: string): string {
  const s = nome
    .normalize('NFD')
    .replace(/[̀-ͯ]/g, '')
    .replace(/['‘’]/g, '')
    .toLowerCase()
    .replace(/[^a-z0-9]+/g, '-')
    .replace(/^-+|-+$/g, '')
  return s.length > 0 ? s : 'deck'
}

export function idDoPrecon(arquivo: string): string {
  const semPasta = arquivo.split(/[\\/]/).pop() ?? arquivo
  return `${PREFIXO_DO_PRECON}${slugDoNome(semPasta.replace(/\.[a-z0-9]{2,4}$/i, ''))}`
}

export function idDoMedio(comandante: string): string {
  return `${PREFIXO_DO_MEDIO}${slugDoNome(comandante)}`
}

export function listaDoPrecon(arquivo: string, precon: Precon): ListaDeOponente {
  return {
    id: idDoPrecon(arquivo),
    nome: precon.nome.length > 0 ? precon.nome : arquivo,
    origem: 'precon',
    referencia: arquivo,
    comandantes: precon.comandantes,
    cartas: precon.cartas,
  }
}

/** `comandante` é o nome pedido: o slug sai dele, para o id não depender da grafia da resposta. */
export function listaDoMedio(comandante: string, medio: DeckMedio): ListaDeOponente {
  const nome = medio.comandante.length > 0 ? medio.comandante : comandante
  return {
    id: idDoMedio(comandante),
    nome: `${nome} (médio do EDHREC)`,
    origem: 'edhrec',
    referencia: slugDoNome(comandante),
    comandantes: [nome],
    cartas: medio.cartas,
  }
}

/**
 * As linhas da lista: os comandantes na zona de comando e o resto no deck
 * principal. Se a lista de cartas também traz o comandante, uma cópia dele
 * sai dali — senão o deck teria o comandante duas vezes.
 */
export function linhasDaLista(lista: ListaDeOponente): LinhaDeDeck[] {
  const linhas: LinhaDeDeck[] = []
  let numero = 1
  const tirar = new Map<string, number>()
  for (const nome of lista.comandantes) {
    linhas.push({ numero: numero++, nome, quantidade: 1, zona: 'comandante', colecao: null, coletor: null })
    tirar.set(dobrarNome(nome), (tirar.get(dobrarNome(nome)) ?? 0) + 1)
  }
  for (const carta of lista.cartas) {
    const chave = dobrarNome(carta.nome)
    const desconto = Math.min(carta.quantidade, tirar.get(chave) ?? 0)
    if (desconto > 0) tirar.set(chave, (tirar.get(chave) ?? 0) - desconto)
    const quantidade = carta.quantidade - desconto
    if (quantidade > 0) {
      linhas.push({ numero: numero++, nome: carta.nome, quantidade, zona: 'principal', colecao: null, coletor: null })
    }
  }
  return linhas
}

function montar(lista: ListaDeOponente, linhas: readonly LinhaResolvida[], agora: string): { baralho: Baralho; avisos: string[]; assinatura: string } {
  const base: Baralho = { id: lista.id, nome: lista.nome, formato: FORMATO, principal: [], reserva: [], comandante: null, atualizadoEm: agora }
  const aplicada = aplicarImportacao(base, linhas, { exigeComandante: true, formatoComComandante: null })
  const montado: Baralho = { ...aplicada.baralho, atualizadoEm: agora }
  const assinatura = assinaturaDoBaralho(montado)
  return {
    baralho: { ...montado, importacao: { origem: lista.origem, arquivo: lista.referencia, assinatura, importadoEm: agora } },
    avisos: aplicada.avisos,
    assinatura,
  }
}

/**
 * O plano da importação das listas escolhidas, no formato do plano do Forge
 * (`gravarPlano`, `resumirPlano` e `fraseDoResumo` servem iguais). Não grava.
 *
 * @param atuais os baralhos já gravados neste navegador.
 * @param agora carimbo de hora (ISO) da importação inteira.
 */
export async function planejarOponentes(
  listas: readonly ListaDeOponente[],
  atuais: readonly Baralho[],
  deps: DependenciasDeResolucao,
  agora: string,
): Promise<PlanoDoForge> {
  const lidas = listas.map((lista) => ({ lista, linhas: linhasDaLista(lista) }))
  const resultado = await resolverLinhas(
    lidas.flatMap(({ linhas }) => linhas),
    deps,
    { impressoes: false },
  )
  const porId = new Map(atuais.map((b) => [b.id, b]))
  const ignorados: PlanoDoForge['ignorados'] = []
  const decks: DeckPlanejado[] = []
  for (const { lista, linhas } of lidas) {
    if (linhas.length === 0) {
      ignorados.push({ arquivo: lista.referencia, motivo: 'a lista veio sem carta nenhuma' })
      continue
    }
    const comCartas = linhasComCartas(linhas, resultado)
    const { baralho, avisos, assinatura } = montar(lista, comCartas, agora)
    const { situacao, gravar } = decidir(porId.get(lista.id), baralho, assinatura)
    const fora = comCartas.filter((r) => r.carta.foraDoCatalogo === true).map((r) => r.carta.nome)
    decks.push({
      id: lista.id,
      arquivo: lista.referencia,
      nome: baralho.nome,
      situacao,
      gravar: gravar ? baralho : null,
      foraDoCatalogo: [...new Set(fora)],
      erros: [],
      avisos,
      tamanho: tamanhoDoDeck(baralho),
    })
  }
  return { pasta: '', decks, aviso: null, ignorados }
}
