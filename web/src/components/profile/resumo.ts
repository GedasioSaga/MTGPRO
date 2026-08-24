import type { PartidaRegistrada } from './historico'

/**
 * Agregação do histórico. Função pura de ponta a ponta: entra a lista lida do
 * depósito, sai o que a tela desenha. Nada aqui toca `localStorage`, `Date` ou
 * `window`, o que torna cada número conferível lendo só este arquivo.
 *
 * Uma regra atravessa tudo: aproveitamento se mede sobre partidas DECIDIDAS.
 * Empate e partida inconclusa contam como jogo, nunca como derrota — dividir
 * vitórias pelo total transformaria um empate em fracasso do baralho.
 */

export interface DesempenhoDeBaralho {
  /** Id do deck; é a chave de agrupamento, porque nome muda. */
  deck: string
  /** O nome mais recente com que este deck apareceu. */
  nome: string
  /** Assentos ocupados por este deck (a mesma lista pode sentar duas vezes). */
  jogos: number
  vitorias: number
  derrotas: number
  /** Jogos com vencedor declarado. Denominador do aproveitamento. */
  decididos: number
  /** 0..1 sobre `decididos`; `null` quando nenhum jogo foi decidido. */
  aproveitamento: number | null
  /** Formatos em que este deck sentou, na ordem em que apareceram. */
  formatos: string[]
}

export interface DesempenhoDeFormato {
  formato: string
  jogos: number
  decididos: number
  empates: number
  turnosMedios: number
  duracaoMediaMs: number
  /** Deck com mais vitórias aqui; `null` enquanto ninguém venceu. */
  campeao: string | null
  vitoriasDoCampeao: number
}

export interface ResumoDoPerfil {
  total: number
  decididos: number
  empates: number
  inconclusivos: number
  turnosMedios: number
  duracaoMediaMs: number
  /** Ordenado por vitórias, depois por aproveitamento. */
  baralhos: DesempenhoDeBaralho[]
  /** Ordenado por partidas jogadas. */
  formatos: DesempenhoDeFormato[]
  /** O melhor baralho da estante, ou `null` se nada foi decidido ainda. */
  destaque: DesempenhoDeBaralho | null
}

export function resumirHistorico(partidas: readonly PartidaRegistrada[]): ResumoDoPerfil {
  const baralhos = agruparBaralhos(partidas)
  const formatos = agruparFormatos(partidas)

  return {
    total: partidas.length,
    decididos: partidas.filter((p) => p.encerramento === 'vitoria').length,
    empates: partidas.filter((p) => p.encerramento === 'empate').length,
    inconclusivos: partidas.filter((p) => p.encerramento === 'inconcluso').length,
    turnosMedios: media(partidas.map((p) => p.turnos)),
    duracaoMediaMs: media(partidas.map((p) => p.duracaoMs)),
    baralhos,
    formatos,
    destaque: baralhos.find((b) => b.aproveitamento !== null) ?? null,
  }
}

function agruparBaralhos(partidas: readonly PartidaRegistrada[]): DesempenhoDeBaralho[] {
  const porDeck = new Map<string, DesempenhoDeBaralho>()

  for (const partida of partidas) {
    partida.assentos.forEach((assento, indice) => {
      const atual = porDeck.get(assento.deck) ?? baralhoVazio(assento.deck, assento.nome)
      // O nome mais recente ganha: o histórico é lido do mais antigo ao mais
      // novo, então a última passagem carrega o nome atual da lista.
      atual.nome = assento.nome
      atual.jogos += 1
      if (partida.encerramento === 'vitoria') {
        atual.decididos += 1
        if (partida.vencedor === indice) atual.vitorias += 1
        else atual.derrotas += 1
      }
      if (!atual.formatos.includes(partida.formato)) atual.formatos.push(partida.formato)
      porDeck.set(assento.deck, atual)
    })
  }

  const lista = [...porDeck.values()]
  for (const baralho of lista) {
    baralho.aproveitamento =
      baralho.decididos === 0 ? null : baralho.vitorias / baralho.decididos
  }
  lista.sort(porVitoriasEDepoisAproveitamento)
  return lista
}

function baralhoVazio(deck: string, nome: string): DesempenhoDeBaralho {
  return {
    deck,
    nome,
    jogos: 0,
    vitorias: 0,
    derrotas: 0,
    decididos: 0,
    aproveitamento: null,
    formatos: [],
  }
}

function porVitoriasEDepoisAproveitamento(
  a: DesempenhoDeBaralho,
  b: DesempenhoDeBaralho,
): number {
  if (b.vitorias !== a.vitorias) return b.vitorias - a.vitorias
  return (b.aproveitamento ?? -1) - (a.aproveitamento ?? -1)
}

function agruparFormatos(partidas: readonly PartidaRegistrada[]): DesempenhoDeFormato[] {
  const slugs: string[] = []
  for (const partida of partidas) {
    if (!slugs.includes(partida.formato)) slugs.push(partida.formato)
  }

  const lista = slugs.map((formato) => {
    const doFormato = partidas.filter((p) => p.formato === formato)
    const [campeao, vitoriasDoCampeao] = campeaoDo(doFormato)
    return {
      formato,
      jogos: doFormato.length,
      decididos: doFormato.filter((p) => p.encerramento === 'vitoria').length,
      empates: doFormato.filter((p) => p.encerramento === 'empate').length,
      turnosMedios: media(doFormato.map((p) => p.turnos)),
      duracaoMediaMs: media(doFormato.map((p) => p.duracaoMs)),
      campeao,
      vitoriasDoCampeao,
    }
  })

  lista.sort((a, b) => b.jogos - a.jogos)
  return lista
}

/** O deck com mais vitórias no recorte, e quantas foram. */
function campeaoDo(partidas: readonly PartidaRegistrada[]): [string | null, number] {
  const vitorias = new Map<string, number>()
  for (const partida of partidas) {
    if (partida.vencedor === null) continue
    const assento = partida.assentos[partida.vencedor]
    if (assento === undefined) continue
    vitorias.set(assento.nome, (vitorias.get(assento.nome) ?? 0) + 1)
  }

  let melhor: string | null = null
  let total = 0
  for (const [nome, contagem] of vitorias) {
    if (contagem > total) {
      melhor = nome
      total = contagem
    }
  }
  return [melhor, total]
}

function media(valores: readonly number[]): number {
  if (valores.length === 0) return 0
  return valores.reduce((soma, valor) => soma + valor, 0) / valores.length
}
