/**
 * Importação e exportação em texto — "4 Lightning Bolt" por linha.
 *
 * É o formato universal: Moxfield, Archidekt, MTG Arena e Forge exportam
 * assim, e é como um jogador manda um deck para outro. Round-trip é requisito,
 * não bônus: exportar e reimportar tem de devolver o mesmo baralho.
 *
 * Arquivo colado é entrada hostil. Nada aqui é ignorado em silêncio — linha
 * que não faz sentido vira erro com o número da linha, e quantidade absurda é
 * recusada, não truncada (`docs/DECK_EDITOR.md`).
 */
import type { Baralho, EntradaDeck, Zona } from './deckModel'
import { MAX_COPIAS_ABSOLUTO } from './deckModel'

export interface LinhaDeDeck {
  numero: number
  nome: string
  quantidade: number
  zona: Zona
}

export interface ErroDeLinha {
  numero: number
  texto: string
  motivo: string
}

export interface TextoAnalisado {
  linhas: LinhaDeDeck[]
  erros: ErroDeLinha[]
}

/**
 * Cabeçalhos de seção aceitos, em inglês e em português.
 *
 * Inglês porque é o que os exportadores de fora escrevem; português porque é o
 * que este editor escreve, e ninguém deveria precisar traduzir a própria lista
 * para reimportá-la.
 */
const SECOES: readonly { chaves: readonly string[]; zona: Zona }[] = [
  { chaves: ['deck', 'main', 'maindeck', 'main deck', 'principal'], zona: 'principal' },
  { chaves: ['sideboard', 'side', 'reserva'], zona: 'reserva' },
  { chaves: ['commander', 'comandante'], zona: 'comandante' },
]

/** Rótulos que este editor escreve — os que todo importador de fora entende. */
const ROTULO: Readonly<Record<Zona, string>> = {
  principal: 'Deck',
  reserva: 'Sideboard',
  comandante: 'Commander',
}

/**
 * `4 Lightning Bolt`, `4x Lightning Bolt` ou só `Lightning Bolt`.
 *
 * A quantidade é opcional porque lista copiada de artigo costuma vir sem ela;
 * ausente vira 1, que é o que o autor quis dizer.
 */
const LINHA = /^(?:(\d{1,4})\s*[xX]?\s+)?(.+)$/

/** Sufixo de coleção e número do Arena: `(M10) 133`, `[LEA]`, `#42`. */
const SUFIXO_DE_IMPRESSAO = /\s*(?:\((?:[A-Za-z0-9_]{2,6})\)|\[[A-Za-z0-9_]{2,6}\])(?:\s+[A-Za-z0-9-★]+)?\s*$/

/** `*F*` (foil no Arena) e `#Categoria` (Moxfield) não são parte do nome. */
const ANOTACOES = /\s*(?:\*[^*]*\*|#[^\s#]+)\s*$/

export function analisarTexto(texto: string): TextoAnalisado {
  const linhas: LinhaDeDeck[] = []
  const erros: ErroDeLinha[] = []
  let zona: Zona = 'principal'

  const cruas = texto.split(/\r?\n/)
  for (let i = 0; i < cruas.length; i += 1) {
    const numero = i + 1
    const bruta = cruas[i]
    const linha = bruta.trim()
    if (linha.length === 0) continue
    // `//` é comentário em .dck do Forge; `#` é comentário em quase todo lugar.
    if (linha.startsWith('//') || linha.startsWith('#')) continue

    const secao = secaoDe(linha)
    if (secao !== null) {
      zona = secao
      continue
    }

    // `SB: 2 Duress` é como o MTGO marca reserva sem abrir seção.
    let corpo = linha
    let zonaDaLinha = zona
    if (/^sb:\s*/i.test(corpo)) {
      zonaDaLinha = 'reserva'
      corpo = corpo.replace(/^sb:\s*/i, '')
    }

    const casamento = LINHA.exec(corpo)
    if (casamento === null) {
      erros.push({ numero, texto: linha, motivo: 'linha não parece "4 Nome da Carta"' })
      continue
    }

    const quantidade = casamento[1] === undefined ? 1 : Number.parseInt(casamento[1], 10)
    if (!Number.isFinite(quantidade) || quantidade <= 0) {
      erros.push({ numero, texto: linha, motivo: 'quantidade inválida' })
      continue
    }
    if (quantidade > MAX_COPIAS_ABSOLUTO) {
      // Truncar em silêncio esconderia um erro de digitação que muda o deck.
      erros.push({
        numero,
        texto: linha,
        motivo: `${quantidade} cópias é demais (teto ${MAX_COPIAS_ABSOLUTO})`,
      })
      continue
    }

    const nome = limparNome(casamento[2])
    if (nome.length === 0) {
      erros.push({ numero, texto: linha, motivo: 'sem nome de carta' })
      continue
    }

    linhas.push({ numero, nome, quantidade, zona: zonaDaLinha })
  }

  return { linhas, erros }
}

function secaoDe(linha: string): Zona | null {
  const limpa = linha.replace(/[:：]\s*$/, '').trim().toLowerCase()
  for (const secao of SECOES) {
    if (secao.chaves.includes(limpa)) return secao.zona
  }
  return null
}

/**
 * Tira do nome o que é da impressão, não da carta. `Lightning Bolt (M10) 133`
 * e `Lightning Bolt` são a MESMA carta — se o sufixo ficasse, a busca por nome
 * exato não acharia nada e a lista inteira viraria erro.
 */
function limparNome(bruto: string): string {
  let nome = bruto.trim()
  let anterior = ''
  // Duas passadas resolvem "Nome (M10) 133 *F*", em que uma anotação esconde a
  // outra; o laço para quando nada mais muda.
  while (nome !== anterior) {
    anterior = nome
    nome = nome.replace(ANOTACOES, '').replace(SUFIXO_DE_IMPRESSAO, '').trim()
  }
  return nome
}

/**
 * O baralho em texto. As seções saem sempre na mesma ordem e as cartas em
 * ordem alfabética, para que exportar duas vezes o mesmo deck dê dois arquivos
 * idênticos — sem isso, versionar a lista num arquivo seria inútil.
 */
export function exportarTexto(baralho: Baralho): string {
  const partes: string[] = [`// ${baralho.nome} — ${baralho.formato}`]

  if (baralho.comandante !== null) {
    partes.push('', ROTULO.comandante, `1 ${baralho.comandante.carta.nome}`)
  }
  partes.push('', ROTULO.principal, ...linhasDe(baralho.principal))
  if (baralho.reserva.length > 0) {
    partes.push('', ROTULO.reserva, ...linhasDe(baralho.reserva))
  }
  return `${partes.join('\n')}\n`
}

function linhasDe(entradas: readonly EntradaDeck[]): string[] {
  return [...entradas]
    .sort((a, b) => a.carta.nome.localeCompare(b.carta.nome, 'en'))
    .map((e) => `${e.quantidade} ${e.carta.nome}`)
}
