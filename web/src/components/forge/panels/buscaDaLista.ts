/**
 * A lista de opções do prompt quando ela é longa demais para rolar.
 *
 * Nomear carta (Pithing Needle, Meddling Mage, Cabal Therapy) chega da ponte
 * como um pickOne com TODOS os nomes que passam no filtro do Forge — milhares
 * (`GuiPonte.getChoices` → `escolherUm`). Escolher tipo de criatura (Cavern of
 * Souls) são ~290. A lista do prompt montava um botão por opção: milhares de
 * botões para o jogador rolar, e a mesa travando ao montá-los.
 *
 * Acima de `LIMIAR_DA_BUSCA` o painel ganha um campo que filtra, e só os
 * `LIMITE_DE_RESULTADOS` primeiros viram botão. Até o limiar a lista fica como
 * sempre foi. Funções puras, sem React, para terem teste.
 */

import type { ChoiceOption } from '../../../types/protocol.ts'

/** Acima disto a lista ganha o campo de busca. */
export const LIMIAR_DA_BUSCA = 20
/** Quantos resultados viram botão de cada vez. */
export const LIMITE_DE_RESULTADOS = 50

/**
 * Saídas da pergunta ("Nenhum" do pickOne opcional, `GuiPonte.escolherUm`).
 * Ficam sempre visíveis, no fim: com o limite, "Nenhum" (a última opção da
 * ponte) ficava a milhares de posições, fora do alcance sem digitar o nome dele.
 */
const SAIDA = /^(nenhum|nenhuma|none|cancelar|cancel)$/i

export interface ListaComBusca {
  /** A lista passou do limiar: o painel mostra o campo. */
  comBusca: boolean
  /** O que vira botão, nesta ordem: os resultados e, no fim, as saídas. */
  mostradas: ChoiceOption[]
  /** As que casam com o termo, na ordem de relevância, até o limite. O
   *  primeiro é o que o Enter escolhe. */
  resultados: ChoiceOption[]
  /** As saídas, fora da busca e da contagem: as da lista e, filtrando, o OK
   *  de sempre que mora fora dela (`okDeSempre` em `listaComBusca`). */
  fixas: ChoiceOption[]
  /** Quantas casam com o termo, sem o limite e sem as saídas. */
  casaram: number
  /** Quantas a lista tem, sem as saídas. */
  total: number
}

/** Chave de comparação: sem acento, sem maiúscula, apóstrofo reto, um espaço só. */
function dobrar(texto: string): string {
  return texto
    .normalize('NFD')
    .replace(/[̀-ͯ]/g, '')
    .replace(/[’‘]/g, "'")
    .toLowerCase()
    .replace(/\s+/g, ' ')
    .trim()
}

/**
 * A chave de cada opção, guardada pela própria opção. O painel recalcula a
 * lista a cada tique do relógio (250 ms) e a cada tecla, e dobrar o rótulo é
 * quase todo o custo: medido em 04/12/2026, 16 ms por chamada com 30 mil nomes
 * sem a memória (o Cabal Therapy nomeia qualquer carta que não é terreno).
 * As opções de uma pergunta são os mesmos objetos enquanto ela está aberta, e
 * a memória fraca solta tudo quando a pergunta vai embora.
 */
const chaves = new WeakMap<ChoiceOption, string>()

function chaveDe(opcao: ChoiceOption): string {
  const guardada = chaves.get(opcao)
  if (guardada !== undefined) return guardada
  const nova = dobrar(opcao.label)
  chaves.set(opcao, nova)
  return nova
}

/**
 * A relevância de um rótulo para o termo, ou `null` quando não casa. Casa
 * quando cada palavra do termo aparece no rótulo, em qualquer ordem ("needle
 * pith" acha "Pithing Needle"). Menor vem antes: o nome exato, quem começa com
 * o termo, quem tem uma palavra que começa com ele, e o resto.
 */
function relevancia(rotulo: string, termo: string, palavras: readonly string[]): number | null {
  if (!palavras.every((p) => rotulo.includes(p))) return null
  if (rotulo === termo) return 0
  if (rotulo.startsWith(termo)) return 1
  if (rotulo.includes(` ${termo}`)) return 2
  return 3
}

/**
 * `okDeSempre`: o que o OK responde com o campo vazio, quando a pergunta deixa
 * a busca trocá-lo pelo primeiro resultado. Com termo no campo, se ele não está
 * na lista, entra nas saídas fixas. É o "Nenhum" do tutor opcional: as cartas
 * da biblioteca chegam como órfãs e ele, sem carta, fica fora da lista, só no
 * OK. Sem isto, bastava uma letra no campo para não sobrar gesto de recusar.
 */
export function listaComBusca(
  opcoes: readonly ChoiceOption[],
  termo: string,
  okDeSempre: ChoiceOption | null = null,
): ListaComBusca {
  if (opcoes.length <= LIMIAR_DA_BUSCA) {
    return {
      comBusca: false,
      mostradas: [...opcoes],
      resultados: [...opcoes],
      fixas: [],
      casaram: opcoes.length,
      total: opcoes.length,
    }
  }
  const fixas = opcoes.filter((o) => SAIDA.test(o.label.trim()))
  const itens = opcoes.filter((o) => !SAIDA.test(o.label.trim()))
  // Mesmo critério do `filtrando` do painel, que é quando o OK deixa de ser ele.
  if (okDeSempre !== null && termo.trim() !== '' && !opcoes.some((o) => o.index === okDeSempre.index)) {
    fixas.push(okDeSempre)
  }
  const chave = dobrar(termo)
  // Sem termo tudo casa, na ordem do servidor.
  let casadas = itens
  if (chave !== '') {
    const palavras = chave.split(' ')
    // Quatro baldes, um por relevância: a ordem do servidor vale dentro de cada um.
    const baldes: ChoiceOption[][] = [[], [], [], []]
    for (const opcao of itens) {
      const nivel = relevancia(chaveDe(opcao), chave, palavras)
      if (nivel !== null) baldes[nivel].push(opcao)
    }
    casadas = baldes.flat()
  }
  const resultados = casadas.slice(0, LIMITE_DE_RESULTADOS)
  return {
    comBusca: true,
    mostradas: [...resultados, ...fixas],
    resultados,
    fixas,
    casaram: casadas.length,
    total: itens.length,
  }
}

const numero = new Intl.NumberFormat('pt-BR')

/**
 * Quantas a lista mostra, de quantas: a nota no fim dela e o anúncio do leitor
 * de tela. `null` quando não há o que dizer: lista que cabe inteira, ou nenhum
 * resultado (aí quem diz é `textoSemResultado`). Curta de propósito: a célula
 * do prompt tem ~260 px de largura.
 */
export function resumoDaBusca(lista: ListaComBusca, termo: string): string | null {
  if (!lista.comBusca) return null
  const mostradas = lista.resultados.length
  if (dobrar(termo) === '') {
    return lista.total > mostradas ? `Mostrando ${numero.format(mostradas)} de ${numero.format(lista.total)}` : null
  }
  if (lista.casaram === 0) return null
  if (lista.casaram > mostradas) {
    return `Mostrando ${numero.format(mostradas)} de ${numero.format(lista.casaram)} encontradas`
  }
  return lista.casaram === 1 ? '1 encontrada' : `${numero.format(lista.casaram)} encontradas`
}

/** O que o campo vazio diz: o que ele faz e com quantas. */
export function textoDoCampo(total: number): string {
  return `Filtrar ${numero.format(total)} opções…`
}

/** O aviso dentro da lista quando nada casa — nunca uma caixa vazia. */
export function textoSemResultado(termo: string): string {
  return `Nenhuma opção com “${termo.trim()}”`
}
