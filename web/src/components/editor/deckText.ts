/**
 * Importação e exportação em texto — "4 Lightning Bolt" por linha.
 *
 * É o formato universal: Moxfield, Archidekt, MTG Arena, MTGO e Forge exportam
 * variações dele, e é como um jogador manda um deck para outro. Round-trip é
 * requisito, não bônus: exportar e reimportar tem de devolver o mesmo baralho.
 *
 * Os formatos aceitos, todos pela mesma porta (`analisarTexto`):
 * - **Moxfield** ("Copy for Moxfield"): `1 Urabrask / The Great Work (MOM) 169`;
 * - **Arena**: seções `Deck`/`Sideboard`/`Commander`/`Companion`, `(SET) 123`;
 * - **MTGO** e **texto puro**: `1 Name`, com uma linha em branco antes do sideboard;
 * - **.dek do MTGO** (XML, `<Cards Quantity Sideboard Name/>`);
 * - **.dck do Forge**: `[Main]`/`[Sideboard]`/`[Commander]`, `4 Bolt|M10|1`.
 *
 * Arquivo colado é entrada hostil. Nada aqui é ignorado em silêncio — linha
 * que não faz sentido vira erro com o número da linha, e quantidade absurda é
 * recusada, não truncada (`docs/DECK_EDITOR.md`).
 */
import type { Baralho, EntradaDeck, Zona } from './deckModel'
// Extensão explícita só no import de VALOR, para `node --test
// --experimental-strip-types` resolver sem o bundler.
import { MAX_COPIAS_ABSOLUTO } from './deckModel.ts'

export interface LinhaDeDeck {
  numero: number
  /** Nome normalizado: `A / B` já virou `A // B`, que é como o catálogo guarda. */
  nome: string
  quantidade: number
  zona: Zona
  /** Código da coleção pedida (`MOM`), quando a linha trouxe. */
  colecao: string | null
  /** Número de coleção (`169`, `MOM-169`, `12★`), quando a linha trouxe. */
  coletor: string | null
}

export interface ErroDeLinha {
  numero: number
  texto: string
  motivo: string
}

export interface TextoAnalisado {
  linhas: LinhaDeDeck[]
  erros: ErroDeLinha[]
  /** Cartas de seção que não é baralho (Maybeboard, Considering), puladas de propósito. */
  ignoradas: number
}

/** Para onde vai a carta de uma seção; `fora` é a seção que não entra no deck. */
type Destino = Zona | 'fora'

/**
 * Cabeçalhos de seção aceitos, em inglês e em português, com ou sem `:` e com
 * ou sem colchetes (`[Main]` é como o `.dck` do Forge escreve).
 *
 * Inglês porque é o que os exportadores de fora escrevem; português porque é o
 * que este editor escreve, e ninguém deveria precisar traduzir a própria lista
 * para reimportá-la. Companion vai para a reserva: é de lá que ele joga (CR
 * 702.139a).
 */
const SECOES: readonly { chaves: readonly string[]; destino: Destino }[] = [
  { chaves: ['deck', 'main', 'maindeck', 'main deck', 'mainboard', 'principal'], destino: 'principal' },
  { chaves: ['sideboard', 'side', 'reserva'], destino: 'reserva' },
  { chaves: ['companion', 'companheiro'], destino: 'reserva' },
  { chaves: ['commander', 'commanders', 'comandante'], destino: 'comandante' },
  {
    chaves: ['maybeboard', 'maybe', 'considering', 'tokens', 'token', 'about', 'metadata', 'avatar', 'planes', 'schemes'],
    destino: 'fora',
  },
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

/** Coleção e número no fim: `(M10) 133`, `(PLST) MOM-169`, `[LEA]`, `(SLD) 12★`. */
const SUFIXO_DE_IMPRESSAO = /\s*(?:\(([A-Za-z0-9_]{2,6})\)|\[([A-Za-z0-9_]{2,6})\])(?:\s+([A-Za-z0-9★-]+))?\s*$/

/** `*F*` (foil), `*E*` (etched) e `#Categoria` / `#!Tag` (Moxfield) não são parte do nome. */
const ANOTACOES = /\s*(?:\*[^*]*\*|#!?[^\s#]+)\s*$/

/** Código de coleção do `.dck` do Forge, depois da barra vertical. */
const CODIGO_DE_COLECAO = /^[A-Za-z0-9_]{2,6}$/

/** Teto de sideboard construído (CR 100.4a): bloco maior que isso não é reserva. */
const MAX_RESERVA = 15

/** `Name=Meu deck`, `Deck Type=constructed`: metadado do `.dck`, não carta. */
const METADADO = /^[A-Za-z][A-Za-z ]*=/

/** Linha de trabalho do analisador: a linha final mais de onde ela veio. */
interface LinhaBruta extends LinhaDeDeck {
  /** A zona veio de cabeçalho ou de `SB:` — a heurística do MTGO não mexe. */
  explicita: boolean
  /** Bloco de linhas separado por linha em branco, a partir de 0. */
  bloco: number
}

export function analisarTexto(texto: string): TextoAnalisado {
  const limpo = texto.replace(/^﻿/, '')
  if (pareceDek(limpo)) return analisarDek(limpo)

  const brutas: LinhaBruta[] = []
  const erros: ErroDeLinha[] = []
  let ignoradas = 0
  let destino: Destino = 'principal'
  let viuCabecalho = false
  let bloco = 0
  let cartasNoBloco = 0

  const cruas = limpo.split(/\r?\n/)
  for (let i = 0; i < cruas.length; i += 1) {
    const numero = i + 1
    const linha = cruas[i].trim()
    if (linha.length === 0) {
      // Só conta bloco novo depois de carta: duas linhas em branco seguidas,
      // ou uma antes da primeira carta, não abrem sideboard nenhum.
      if (cartasNoBloco > 0) {
        bloco += 1
        cartasNoBloco = 0
      }
      continue
    }
    // `//` é comentário em .dck do Forge; `#` é comentário em quase todo lugar.
    if (linha.startsWith('//') || linha.startsWith('#')) continue

    const secao = secaoDe(linha)
    if (secao !== null) {
      destino = secao
      viuCabecalho = true
      continue
    }
    // Seção que não é baralho: o "Name Meu Deck" do Arena, o `Name=` do Forge
    // e as cartas do Maybeboard ficam todas de fora.
    if (destino === 'fora') {
      if (LINHA.exec(linha)?.[1] !== undefined) ignoradas += 1
      continue
    }
    if (METADADO.test(linha)) continue

    // `SB: 2 Duress` é como o MTGO marca reserva sem abrir seção.
    let corpo = linha
    let zonaDaLinha: Zona = destino
    let explicita = viuCabecalho
    if (/^sb:\s*/i.test(corpo)) {
      zonaDaLinha = 'reserva'
      explicita = true
      corpo = corpo.replace(/^sb:\s*/i, '')
    }

    const lida = lerLinhaDeCarta(numero, linha, corpo)
    if ('motivo' in lida) {
      erros.push(lida)
      continue
    }
    brutas.push({ ...lida, numero, zona: zonaDaLinha, explicita, bloco })
    cartasNoBloco += 1
  }

  const linhas = viuCabecalho ? brutas : separarBlocosDoMtgo(brutas)
  return { linhas: linhas.map(semMarcas), erros, ignoradas }
}

/** O que sobra de uma linha de carta depois de tirar a quantidade. */
type CartaLida = Pick<LinhaDeDeck, 'nome' | 'quantidade' | 'colecao' | 'coletor'>

function lerLinhaDeCarta(numero: number, linha: string, corpo: string): CartaLida | ErroDeLinha {
  const casamento = LINHA.exec(corpo)
  if (casamento === null) {
    return { numero, texto: linha, motivo: 'linha não parece "4 Nome da Carta"' }
  }
  const quantidade = casamento[1] === undefined ? 1 : Number.parseInt(casamento[1], 10)
  if (!Number.isFinite(quantidade) || quantidade <= 0) {
    return { numero, texto: linha, motivo: 'quantidade inválida' }
  }
  if (quantidade > MAX_COPIAS_ABSOLUTO) {
    // Truncar em silêncio esconderia um erro de digitação que muda o deck.
    return { numero, texto: linha, motivo: `${quantidade} cópias é demais (teto ${MAX_COPIAS_ABSOLUTO})` }
  }
  const { nome, colecao, coletor } = separarImpressao(casamento[2])
  if (nome.length === 0) return { numero, texto: linha, motivo: 'sem nome de carta' }
  return { nome, quantidade, colecao, coletor }
}

function secaoDe(linha: string): Destino | null {
  const semColchete = /^\[(.+)\]$/.exec(linha)?.[1] ?? linha
  const limpa = semColchete.replace(/[:：]\s*$/, '').trim().toLowerCase()
  for (const secao of SECOES) {
    if (secao.chaves.includes(limpa)) return secao.destino
  }
  return null
}

/**
 * Tira do nome o que é da impressão, não da carta, e GUARDA o que tirou.
 *
 * `Lightning Bolt (M10) 133` e `Lightning Bolt` são a MESMA carta — se o
 * sufixo ficasse no nome, a busca por nome exato não acharia nada. Mas coleção
 * e número dizem qual ARTE o jogador tem, e é ela que a importação escolhe.
 */
export function separarImpressao(bruto: string): { nome: string; colecao: string | null; coletor: string | null } {
  let nome = bruto.trim()
  let colecao: string | null = null
  let coletor: string | null = null

  // `.dck` do Forge: `Lightning Bolt|M10|1` — o terceiro campo é o índice da
  // arte no Forge, não número de coleção, então só a coleção vale.
  const barra = nome.indexOf('|')
  if (barra >= 0) {
    const campos = nome.split('|').map((c) => c.trim())
    nome = campos[0]
    if (campos[1] !== undefined && CODIGO_DE_COLECAO.test(campos[1])) colecao = campos[1].toUpperCase()
  }

  let anterior = ''
  // Duas passadas resolvem "Nome (M10) 133 *F*", em que uma anotação esconde a
  // outra; o laço para quando nada mais muda.
  while (nome !== anterior) {
    anterior = nome
    nome = nome.replace(ANOTACOES, '').trim()
    const sufixo = SUFIXO_DE_IMPRESSAO.exec(nome)
    if (sufixo !== null) {
      colecao = (sufixo[1] ?? sufixo[2]).toUpperCase()
      coletor = sufixo[3] ?? null
      nome = nome.slice(0, sufixo.index).trim()
    }
  }
  return { nome: normalizarNomeDeCarta(nome), colecao, coletor }
}

/**
 * O catálogo guarda carta de duas faces, aventura e split como `A // B`. O
 * Moxfield escreve `A / B`, o MTGO escreve `Fire/Ice`; as três formas viram a
 * do catálogo aqui, antes de qualquer busca.
 */
export function normalizarNomeDeCarta(nome: string): string {
  return nome
    .replace(/\s+/g, ' ')
    .replace(/\s*\/{1,2}\s*/g, ' // ')
    .trim()
}

/**
 * Chave de comparação: sem caixa, sem acento, sem espaço sobrando. É o que faz
 * `Lim-Dul's Vault` casar com `Lim-Dûl's Vault` e `jotun grunt` com `Jötun Grunt`.
 */
export function dobrarNome(nome: string): string {
  return normalizarNomeDeCarta(nome)
    .normalize('NFD')
    .replace(/[̀-ͯ]/g, '')
    .replace(/[’‘]/g, "'")
    .toLowerCase()
}

/** A face da frente: `Urabrask // The Great Work` → `Urabrask`. */
export function frenteDoNome(nome: string): string {
  const normal = normalizarNomeDeCarta(nome)
  const corte = normal.indexOf(' // ')
  return corte < 0 ? normal : normal.slice(0, corte)
}

/**
 * Lista sem cabeçalho (MTGO, texto puro): o MTGO separa o sideboard com UMA
 * linha em branco. Só vale com exatamente dois blocos e o segundo pequeno —
 * lista colada com linhas em branco no meio, por gosto, não perde carta para
 * a reserva. Um bloco final de 1–2 cartas fechando 100 é o comandante, que é
 * como o MTGO exporta Commander.
 */
function separarBlocosDoMtgo(linhas: LinhaBruta[]): LinhaBruta[] {
  const implicitas = linhas.filter((l) => !l.explicita)
  const blocos = [...new Set(implicitas.map((l) => l.bloco))].sort((a, b) => a - b)
  if (blocos.length !== 2) return linhas
  const ultimo = blocos[1]
  const somaDo = (fim: boolean): number =>
    implicitas.filter((l) => (l.bloco === ultimo) === fim).reduce((t, l) => t + l.quantidade, 0)
  const cauda = somaDo(true)
  const corpo = somaDo(false)
  let destino: Zona | null = null
  if (cauda <= 2 && corpo + cauda === 100) destino = 'comandante'
  else if (cauda <= MAX_RESERVA) destino = 'reserva'
  if (destino === null) return linhas
  const zona = destino
  return linhas.map((l) => (!l.explicita && l.bloco === ultimo ? { ...l, zona } : l))
}

function semMarcas(linha: LinhaBruta): LinhaDeDeck {
  return {
    numero: linha.numero,
    nome: linha.nome,
    quantidade: linha.quantidade,
    zona: linha.zona,
    colecao: linha.colecao,
    coletor: linha.coletor,
  }
}

// ---------------------------------------------------------------------------
// .dek do MTGO
// ---------------------------------------------------------------------------

/** XML com `<Cards …>` — o "Download for MTGO" do Moxfield. */
export function pareceDek(texto: string): boolean {
  return /<\s*Cards\b/i.test(texto) && /<\s*(?:\?xml|Deck)\b/i.test(texto)
}

const ENTIDADES: Readonly<Record<string, string>> = {
  '&amp;': '&',
  '&apos;': "'",
  '&quot;': '"',
  '&lt;': '<',
  '&gt;': '>',
}

function decodificar(valor: string): string {
  return valor
    .replace(/&(?:amp|apos|quot|lt|gt);/g, (e) => ENTIDADES[e] ?? e)
    .replace(/&#(\d+);/g, (_, n: string) => String.fromCodePoint(Number.parseInt(n, 10)))
}

/**
 * `<Cards CatID="…" Quantity="4" Sideboard="false" Name="Lightning Bolt" />`.
 * Lido por expressão, não por `DOMParser`: o arquivo é pequeno, a forma é fixa
 * e assim o mesmo código roda no teste sem navegador.
 */
function analisarDek(xml: string): TextoAnalisado {
  const brutas: LinhaBruta[] = []
  const erros: ErroDeLinha[] = []
  const elementos = xml.match(/<\s*Cards\b[^>]*>/gi) ?? []
  elementos.forEach((elemento, i) => {
    const numero = i + 1
    const atributos: Record<string, string> = {}
    for (const [, chave, valor] of elemento.matchAll(/([A-Za-z_][\w-]*)\s*=\s*"([^"]*)"/g)) {
      atributos[chave.toLowerCase()] = decodificar(valor)
    }
    const nome = normalizarNomeDeCarta(atributos.name ?? '')
    const quantidade = Number.parseInt(atributos.quantity ?? '1', 10)
    if (nome.length === 0) {
      erros.push({ numero, texto: elemento, motivo: 'carta sem Name' })
      return
    }
    if (!Number.isFinite(quantidade) || quantidade <= 0 || quantidade > MAX_COPIAS_ABSOLUTO) {
      erros.push({ numero, texto: elemento, motivo: 'quantidade inválida' })
      return
    }
    const reserva = (atributos.sideboard ?? 'false').toLowerCase() === 'true'
    brutas.push({
      numero,
      nome,
      quantidade,
      zona: reserva ? 'reserva' : 'principal',
      colecao: null,
      coletor: null,
      explicita: false,
      bloco: reserva ? 1 : 0,
    })
  })
  return { linhas: separarBlocosDoMtgo(brutas).map(semMarcas), erros, ignoradas: 0 }
}

/** Link de deck do Moxfield colado no lugar da lista. */
export function ehLinkDoMoxfield(texto: string): boolean {
  return /^\s*(?:https?:\/\/)?(?:www\.)?moxfield\.com\/decks\//i.test(texto)
}

// ---------------------------------------------------------------------------
// Exportação
// ---------------------------------------------------------------------------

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
