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
import type { Baralho, CartaCatalogo, EntradaDeck, Zona } from './deckModel'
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
    chaves: [
      'maybeboard',
      'maybe',
      'considering',
      'tokens',
      'token',
      'about',
      'metadata',
      'avatar',
      'planes',
      'schemes',
      // Seções do `.dck` do Forge com cartas que não são do baralho.
      'attractions',
      'contraptions',
      'conspiracy',
      'dungeon',
    ],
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

/** O `+` de foil que o Forge cola no fim do nome (`Arcane Signet+|C21|[234]`). */
const MARCA_DE_FOIL_DO_FORGE = /\s*\+$/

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
  const entreColchetes = /^\[(.+)\]$/.exec(linha)?.[1]
  const limpa = (entreColchetes ?? linha).replace(/[:：]\s*$/, '').trim().toLowerCase()
  for (const secao of SECOES) {
    if (secao.chaves.includes(limpa)) return secao.destino
  }
  // `[Qualquer Coisa]` sozinho na linha é cabeçalho de seção do `.dck`, nunca
  // carta. Lido como carta, o cabeçalho desconhecido virava uma carta
  // "[Attractions]" e as cartas de baixo caíam na seção anterior — no
  // Mr. House do Forge, 12 comandantes (02/12/2026).
  return entreColchetes === undefined ? null : 'fora'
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
  // `Desperate Ritual+|MMA|[110]`: o `+` colado no fim do nome é a marca de
  // foil do `.dck` do Forge (9 dos 25 decks reais da pasta commander a usam).
  // Nenhuma carta tem nome terminado em `+`; deixá-lo fazia o nome não casar
  // com o catálogo e a carta sumir da importação.
  nome = nome.replace(MARCA_DE_FOIL_DO_FORGE, '').trim()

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

/**
 * O baralho no `.dck` do Forge: `[metadata]` com `Name=`, `[Main]`,
 * `[Sideboard]` e `[Commander]`, na ordem em que o próprio Forge grava. Sai
 * determinístico como `exportarTexto`, e `analisarTexto` o lê de volta igual.
 *
 * Carta de duas faces sai com o nome que o Forge usa (`nomeNoForge`): a
 * frente, menos a dividida (`Fire // Ice`), que sai inteira. Na volta,
 * `analisarTexto` lê a frente e a resolução (`resolverImportacao.ts`) acha o
 * `A // B` do catálogo por ela. Sem `|SET`: a arte escolhida aqui é do
 * Scryfall, e o código de coleção do Forge nem sempre é o mesmo.
 */
export function exportarDck(baralho: Baralho): string {
  const partes: string[] = [
    '[metadata]',
    `Name=${nomeEmUmaLinha(baralho.nome)}`,
    '[Main]',
    ...linhasDoForge(baralho.principal),
  ]
  if (baralho.reserva.length > 0) partes.push('[Sideboard]', ...linhasDoForge(baralho.reserva))
  if (baralho.comandante !== null) partes.push('[Commander]', `1 ${nomeNoForge(baralho.comandante.carta)}`)
  return `${partes.join('\n')}\n`
}

function linhasDoForge(entradas: readonly EntradaDeck[]): string[] {
  return entradas
    .map((e) => ({ nome: nomeNoForge(e.carta), quantidade: e.quantidade }))
    .sort((a, b) => a.nome.localeCompare(b.nome, 'en'))
    .map((e) => `${e.quantidade} ${e.nome}`)
}

/** Tipo de metade de carta dividida: instantâneo, feitiço (aftermath incluso) ou porta de Room. */
const METADE_DE_DIVIDIDA = /\b(?:instant|sorcery|room)\b/
/** Tipo que tira a face de dividida: aventura e presságio têm frente criatura; o resto é permanente de dupla face. */
const NAO_E_METADE = /\b(?:adventure|omen|creature|land|artifact|planeswalker|battle)\b/

/**
 * O nome com que o Forge guarda a carta: o espelho de `Partida.nomeNoForge`
 * (`tools/forge-ponte`). O Forge só guarda inteira (`A // B`) a carta que o
 * script dele marca `AlternateMode:Split` (Fire // Ice, Commit // Memory, as
 * Rooms); dupla face, modal, aventura e flip ficam pela FRENTE ("Agadeem's
 * Awakening", como nos `.dck` reais).
 *
 * A ponte pergunta ao banco do Forge; aqui não há banco nem `layout` no
 * catálogo, então a dividida é reconhecida pelo texto de regras, que guarda
 * cada face como `Nome {custo}\nTipo\n…` separada por `\n//\n`: dividida é
 * quando TODA face é metade de dividida. Sem texto (carta salva antes de
 * `oracleText`, ou fora do catálogo) vale a frente, que é o caso comum.
 */
export function nomeNoForge(carta: CartaCatalogo): string {
  const corte = carta.nome.indexOf(' // ')
  if (corte < 0) return carta.nome
  return ehCartaDividida(carta.oracleText) ? carta.nome : carta.nome.slice(0, corte)
}

function ehCartaDividida(oracleText: string): boolean {
  const faces = oracleText.split(/\r?\n\/\/\r?\n/)
  if (faces.length < 2) return false
  return faces.every((face) => {
    // Segunda linha da face é a de tipo: `Instant`, `Enchantment — Room`.
    const tipo = (face.split(/\r?\n/)[1] ?? '').toLowerCase()
    return METADE_DE_DIVIDIDA.test(tipo) && !NAO_E_METADE.test(tipo)
  })
}

/** O `Name=` do `[metadata]` de um `.dck`; `null` quando não há. */
export function nomeDoDck(texto: string): string | null {
  const achado = /^\s*Name\s*=(.*)$/m.exec(texto)
  const nome = achado === null ? '' : achado[1].trim()
  return nome.length > 0 ? nome : null
}

/** Quebra de linha no nome do baralho abriria uma linha nova no `.dck`. */
function nomeEmUmaLinha(nome: string): string {
  const limpo = nome.replace(/[\r\n]+/g, ' ').trim()
  return limpo.length > 0 ? limpo : NOME_DE_ARQUIVO_PADRAO
}

const NOME_DE_ARQUIVO_PADRAO = 'baralho'
/** Folga abaixo do limite de 255 do Windows, que conta o caminho em alguns lugares. */
const MAIOR_NOME_DE_ARQUIVO = 80
/** Nomes que o Windows reserva para dispositivo, com ou sem extensão. */
const RESERVADO_NO_WINDOWS = /^(?:con|prn|aux|nul|com\d|lpt\d)$/i

/**
 * Nome de arquivo para baixar o baralho: o nome dele, sem o que o Windows ou o
 * macOS recusam (`<>:"/\|?*`, controle, ponto ou espaço no fim) e sem nome
 * reservado (`CON`, `NUL`…). Vazio vira `baralho`.
 */
export function nomeDeArquivoDoBaralho(nome: string, extensao: 'txt' | 'dck'): string {
  let base = nome
    .replace(/[<>:"/\\|?*\p{Cc}]/gu, ' ')
    .replace(/\s+/g, ' ')
    .trim()
    .slice(0, MAIOR_NOME_DE_ARQUIVO)
    .replace(/[. ]+$/, '')
  if (base.length === 0) base = NOME_DE_ARQUIVO_PADRAO
  if (RESERVADO_NO_WINDOWS.test(base)) base = `${base}_`
  return `${base}.${extensao}`
}

function linhasDe(entradas: readonly EntradaDeck[]): string[] {
  return [...entradas]
    .sort((a, b) => a.carta.nome.localeCompare(b.carta.nome, 'en'))
    .map((e) => `${e.quantidade} ${e.carta.nome}`)
}
