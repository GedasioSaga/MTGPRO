/**
 * As contas novas da Análise (pedido de 04/12/2026): cores e regras do
 * formato em forma de painel.
 *
 * # Cores
 *
 * Duas perguntas que o jogador de Commander faz olhando a mana: "quanto do meu
 * custo é de cada cor?" e "quantos terrenos me dão essa cor?". A resposta da
 * segunda é estimada pelo TEXTO do terreno, porque o catálogo não guarda a
 * mana que cada carta gera: o tipo básico (Swamp, `Land — Swamp Mountain`),
 * as cores citadas depois de "Add", o "qualquer cor" e o tipo que um fetch
 * busca. Terreno sem texto (baralho salvo antes do campo existir) não entra
 * na conta e é contado à parte, para a tela dizer que a barra está incompleta.
 *
 * # Regras
 *
 * A lista de conferência sai das violações que `deckValidation.ts` já calcula
 * — nenhuma regra é reimplementada aqui. Cada regra que o formato tem vira uma
 * linha, conferida ou não; a regra que o formato não tem não aparece.
 *
 * Puro: nada de rede, nada de React.
 */
import type { Baralho, CartaCatalogo, EntradaDeck } from './deckModel'
import type { CodigoDeViolacao, RegrasDoFormato, Violacao } from './deckValidation'
// Extensão explícita só no import de VALOR, para o `node --test`.
import { ORDEM_WUBRG, TOPO_DA_CURVA, ehTerreno, identidadeDoBaralho } from './deckModel.ts'

export type Cor = (typeof ORDEM_WUBRG)[number]
export type PorCor = Record<Cor, number>

function zerado(): PorCor {
  return { W: 0, U: 0, B: 0, R: 0, G: 0 }
}

function ehCor(letra: string): letra is Cor {
  return (ORDEM_WUBRG as readonly string[]).includes(letra)
}

// ---------------------------------------------------------------------------
// Símbolos nos custos
// ---------------------------------------------------------------------------

/**
 * Quantos símbolos de cada cor o custo pede. Híbrido conta para as duas cores
 * (`{B/R}` pesa nas duas na hora de escolher terreno), phyrexiano e `{2/B}`
 * para a sua. Carta de duas faces conta só a da frente: é a que se conjura
 * quase sempre, e somar as duas inflaria a cor de quem tem verso.
 */
export function simbolosDoCusto(manaCost: string): PorCor {
  const saida = zerado()
  const frente = manaCost.split('//')[0] ?? ''
  for (const [, simbolo] of frente.matchAll(/\{([^}]+)\}/g)) {
    for (const letra of new Set((simbolo ?? '').toUpperCase().split('/'))) {
      if (ehCor(letra)) saida[letra] += 1
    }
  }
  return saida
}

// ---------------------------------------------------------------------------
// Que cor o terreno gera
// ---------------------------------------------------------------------------

const COR_DO_TIPO_BASICO: Readonly<Record<string, Cor>> = {
  plains: 'W',
  island: 'U',
  swamp: 'B',
  mountain: 'R',
  forest: 'G',
}

/** Os tipos básicos citados num trecho de texto ("a Swamp or Mountain card"). */
function coresDosTiposCitados(trecho: string): Cor[] {
  const palavras = new Set(trecho.toLowerCase().match(/[a-z]+/g) ?? [])
  return Object.entries(COR_DO_TIPO_BASICO)
    .filter(([tipo]) => palavras.has(tipo))
    .map(([, cor]) => cor)
}

/** O terreno tem algo de onde ler a cor: texto, ou um tipo básico na linha de tipo. */
function temDadosDeCor(carta: CartaCatalogo): boolean {
  return carta.oracleText.trim().length > 0 || coresDosTiposCitados(subtipos(carta.typeLine)).length > 0
}

/** O que vem depois do travessão: `Land — Swamp Mountain` dá `Swamp Mountain`. */
function subtipos(typeLine: string): string {
  const frente = typeLine.split('//')[0] ?? ''
  const travessao = frente.search(/[—-]/)
  return travessao < 0 ? '' : frente.slice(travessao + 1)
}

const QUALQUER_COR = /any (?:one )?(?:color|type)/i

/**
 * As cores da identidade (`cores`) que este terreno gera, estimadas pelo texto.
 * A estimativa erra para menos (terreno de efeito raro), nunca inventa cor.
 */
export function coresDoTerreno(carta: CartaCatalogo, cores: readonly Cor[]): Set<Cor> {
  const achadas = new Set<Cor>(coresDosTiposCitados(subtipos(carta.typeLine)))
  const texto = carta.oracleText
  for (const [, trecho] of texto.matchAll(/\badd\b([^.\n]*)/gi)) {
    if (QUALQUER_COR.test(trecho ?? '')) cores.forEach((cor) => achadas.add(cor))
    for (const [, letra] of (trecho ?? '').matchAll(/\{([WUBRG])\}/g)) {
      if (letra !== undefined && ehCor(letra)) achadas.add(letra)
    }
  }
  // Fetch: a cor vem do terreno que ele traz. "Basic land card" traz qualquer um.
  for (const [, trecho] of texto.matchAll(/search your library for ([^.\n]*)/gi)) {
    const citadas = coresDosTiposCitados(trecho ?? '')
    if (citadas.length > 0) citadas.forEach((cor) => achadas.add(cor))
    else if (/basic land/i.test(trecho ?? '')) cores.forEach((cor) => achadas.add(cor))
  }
  return new Set(ORDEM_WUBRG.filter((cor) => cores.includes(cor) && achadas.has(cor)))
}

// ---------------------------------------------------------------------------
// Métrica de cores do baralho
// ---------------------------------------------------------------------------

export interface MetricaDeCores {
  /** As cores avaliadas, em WUBRG: a identidade do comandante, ou a do baralho. */
  cores: Cor[]
  daIdentidadeDoComandante: boolean
  /** Símbolos nos custos do que não é terreno, comandante incluído, reserva fora. */
  simbolos: PorCor
  /** Soma dos símbolos das `cores`: a base da porcentagem. */
  totalDeSimbolos: number
  /** Cópias de terreno que geram cada cor (um terreno de duas cores conta nas duas). */
  fontes: PorCor
  terrenos: number
  /** Terrenos sem texto nem tipo básico: ficaram fora de `fontes`. */
  terrenosSemDados: number
  /** Cor que a identidade permite e o baralho não usa nem gera. */
  semUso: Cor[]
}

export function metricaDeCores(baralho: Baralho): MetricaDeCores {
  const comandante = baralho.comandante
  const cores =
    comandante === null
      ? identidadeDoBaralho(baralho).filter(ehCor)
      : ORDEM_WUBRG.filter((cor) => comandante.carta.colorIdentity.includes(cor))

  const simbolos = zerado()
  const fontes = zerado()
  let terrenos = 0
  let terrenosSemDados = 0
  const entradas: readonly EntradaDeck[] = comandante === null ? baralho.principal : [comandante, ...baralho.principal]

  for (const { carta, quantidade } of entradas) {
    if (!ehTerreno(carta)) {
      const custo = simbolosDoCusto(carta.manaCost)
      for (const cor of ORDEM_WUBRG) simbolos[cor] += custo[cor] * quantidade
      continue
    }
    terrenos += quantidade
    if (!temDadosDeCor(carta)) {
      terrenosSemDados += quantidade
      continue
    }
    for (const cor of coresDoTerreno(carta, cores)) fontes[cor] += quantidade
  }

  return {
    cores,
    daIdentidadeDoComandante: comandante !== null,
    simbolos,
    totalDeSimbolos: cores.reduce((soma, cor) => soma + simbolos[cor], 0),
    fontes,
    terrenos,
    terrenosSemDados,
    semUso: cores.filter((cor) => simbolos[cor] === 0 && fontes[cor] === 0),
  }
}

// ---------------------------------------------------------------------------
// Curva: quem está em cada coluna
// ---------------------------------------------------------------------------

/**
 * Os nomes de cada coluna da curva, com a MESMA conta de `curvaDeMana` (custo
 * arredondado, 7 ou mais juntos, terreno fora). A legenda da curva lista as
 * cartas da coluna sob o ponteiro, para "tenho 13 de custo 2" virar quais.
 */
export function cartasDaCurva(entradas: readonly EntradaDeck[]): string[][] {
  const colunas: string[][] = Array.from({ length: TOPO_DA_CURVA + 1 }, () => [])
  for (const { carta } of entradas) {
    if (ehTerreno(carta)) continue
    const indice = Math.min(TOPO_DA_CURVA, Math.max(0, Math.round(carta.manaValue)))
    colunas[indice]?.push(carta.nome)
  }
  for (const coluna of colunas) coluna.sort((a, b) => a.localeCompare(b, 'en'))
  return colunas
}

// ---------------------------------------------------------------------------
// Regras do formato no painel
// ---------------------------------------------------------------------------

/** `aviso` é progresso (falta carta); `erro` é escolha errada. */
export type TomDaRegra = 'ok' | 'aviso' | 'erro'

export interface RegraNoPainel {
  id: CodigoDeViolacao
  tom: TomDaRegra
  titulo: string
  /** As frases da validação quando há problema; uma frase de apoio quando não há. */
  detalhes: string[]
}

function plural(n: number, um: string, varios: string): string {
  return n === 1 ? `${n} ${um}` : `${n} ${varios}`
}

/** A distância até o tamanho do formato: "Faltam 4 cartas", "Sobra 1 carta". */
export function rotuloDaDiferenca(tamanho: number, alvo: number): string {
  const n = Math.abs(alvo - tamanho)
  const verbo = tamanho < alvo ? (n === 1 ? 'Falta' : 'Faltam') : n === 1 ? 'Sobra' : 'Sobram'
  return `${verbo} ${plural(n, 'carta', 'cartas')}`
}

/**
 * Cada regra que o formato confere, na ordem em que o jogador resolve: o
 * tamanho (que some sozinho conforme monta), o comandante, e só depois as
 * escolhas de carta.
 */
export function regrasNoPainel(
  violacoes: readonly Violacao[],
  regras: RegrasDoFormato,
  tamanho: number,
): RegraNoPainel[] {
  const alvo = Math.max(1, regras.exato ?? regras.minimo)
  const doCodigo = (codigo: CodigoDeViolacao): string[] =>
    violacoes.filter((v) => v.codigo === codigo).map((v) => v.mensagem)
  const saida: RegraNoPainel[] = []

  const tamanhoErrado = doCodigo('tamanho')
  if (tamanhoErrado.length === 0) {
    saida.push({
      id: 'tamanho',
      tom: 'ok',
      titulo: `${tamanho} cartas`,
      detalhes: [
        regras.exato === null
          ? `Mínimo de ${alvo} em ${regras.nome}.`
          : `Exatamente ${alvo}${regras.exigeComandante ? ', com o comandante' : ''}.`,
      ],
    })
  } else {
    saida.push({
      id: 'tamanho',
      tom: tamanho < alvo ? 'aviso' : 'erro',
      titulo: rotuloDaDiferenca(tamanho, alvo),
      detalhes: tamanhoErrado,
    })
  }

  const regra = (
    id: CodigoDeViolacao,
    aplica: boolean,
    ok: { titulo: string; detalhe: string },
    tituloDoErro: (n: number) => string,
  ): void => {
    const mensagens = doCodigo(id)
    if (!aplica && mensagens.length === 0) return
    saida.push(
      mensagens.length === 0
        ? { id, tom: 'ok', titulo: ok.titulo, detalhes: [ok.detalhe] }
        : { id, tom: 'erro', titulo: tituloDoErro(mensagens.length), detalhes: mensagens },
    )
  }

  regra(
    'comandante',
    regras.exigeComandante,
    { titulo: 'Comandante válido', detalhe: 'Declarado na zona de comando.' },
    () => 'Comandante com problema',
  )
  regra(
    'legalidade',
    regras.checaLegalidade,
    { titulo: `Nenhuma carta proibida em ${regras.nome}`, detalhe: 'Conferido contra a lista do formato.' },
    (n) => `${plural(n, 'carta proibida', 'cartas proibidas')} em ${regras.nome}`,
  )
  regra(
    'identidade',
    regras.identidadeDeCor,
    { titulo: 'Dentro da identidade do comandante', detalhe: 'Nenhuma carta usa cor que ele não tem.' },
    (n) => `${n} fora da identidade de cor`,
  )
  regra(
    'copias',
    regras.maxCopias !== null,
    {
      titulo: regras.maxCopias === 1 ? 'Uma cópia de cada' : `Até ${regras.maxCopias ?? 0} cópias de cada`,
      detalhe: 'Terrenos básicos podem repetir.',
    },
    () => 'Cópias demais',
  )
  regra(
    'raridade',
    regras.somenteComuns,
    { titulo: 'Só comuns', detalhe: `${regras.nome} aceita apenas cartas comuns.` },
    (n) => `${plural(n, 'carta acima', 'cartas acima')} de comum`,
  )
  return saida
}
