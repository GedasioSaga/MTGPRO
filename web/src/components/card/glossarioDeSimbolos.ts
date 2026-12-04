/**
 * O que cada símbolo e cada palavra-chave da carta quer dizer, em português
 * simples. É o conteúdo do item "Símbolos e palavras-chave" do menu do clique
 * direito na mesa (`forge/play/MenuDeInformacao.tsx`).
 *
 * `simbolos.ts` só sabe o nome curto de cada símbolo, o que o leitor de tela
 * diz no lugar do desenho ("vire"). Quem está aprendendo precisa da frase
 * inteira: {T} = vire esta permanente para usar a habilidade (pedido de
 * 04/12/2026).
 *
 * FUNÇÃO PURA, sem React e sem DOM: o teste roda em `node --test`.
 */
import type { CardView } from '../../types/protocol'
import type { LoyaltyRun, ManaColor, ManaToken, TextRun } from './cardVisuals'
import { explainKeywords, humanizeIdentifier, parseManaCost, parseRulesText } from './cardVisuals.ts'
import { lerPalavraChave } from './palavrasChave.ts'

/** Nome da cor no masculino, como "mana" é nas cartas em português, e o básico que a gera. */
const CORES: Readonly<Record<ManaColor, { nome: string; terreno: string }>> = {
  W: { nome: 'branco', terreno: 'Planície' },
  U: { nome: 'azul', terreno: 'Ilha' },
  B: { nome: 'preto', terreno: 'Pântano' },
  R: { nome: 'vermelho', terreno: 'Montanha' },
  G: { nome: 'verde', terreno: 'Floresta' },
}

function cor(c: ManaColor): string {
  return CORES[c].nome
}

/** O título do símbolo na lista: "Mana branco", "Virar", "Híbrido branco ou azul". */
export function nomeDoSimbolo(token: ManaToken): string {
  switch (token.kind) {
    case 'generic':
      return 'Mana genérico'
    case 'color':
      return `Mana ${cor(token.color)}`
    case 'hybrid':
      return `Híbrido ${cor(token.a)} ou ${cor(token.b)}`
    case 'monoHybrid':
      return `Híbrido ${token.generic} ou ${cor(token.color)}`
    case 'phyrexian':
      return `Phyrexiano ${cor(token.color)}`
    case 'phyrexianHybrid':
      return `Phyrexiano ${cor(token.a)} ou ${cor(token.b)}`
    case 'phyrexianGeneric':
      return 'Phyrexiano'
    case 'colorless':
      return 'Mana incolor'
    case 'snow':
      return 'Mana da neve'
    case 'variable':
      return token.letter
    case 'tap':
      return 'Virar'
    case 'untap':
      return 'Desvirar'
    case 'energy':
      return 'Energia'
    case 'chaos':
      return 'Caos'
    case 'text':
      return token.text
  }
}

/** A frase que explica o símbolo para quem nunca jogou. */
export function explicacaoDoSimbolo(token: ManaToken): string {
  switch (token.kind) {
    case 'generic':
      // Um só para todos os números: a carta com {1} e {3} não precisa de
      // duas linhas dizendo a mesma coisa (`simbolosDaCarta` junta os dois).
      return 'O número diz quanto mana pagar, de qualquer cor ou incolor: um {2} pede 2 de mana, qualquer mana.'
    case 'color':
      return `Pague 1 mana ${cor(token.color)}, o que uma ${CORES[token.color].terreno} gera.`
    case 'hybrid':
      return `Pague 1 mana ${cor(token.a)} ou 1 mana ${cor(token.b)}, o que preferir.`
    case 'monoHybrid':
      return `Pague 1 mana ${cor(token.color)} ou ${token.generic} de mana de qualquer tipo.`
    case 'phyrexian':
      return `Pague 1 mana ${cor(token.color)} ou 2 pontos de vida.`
    case 'phyrexianHybrid':
      return `Pague 1 mana ${cor(token.a)}, 1 mana ${cor(token.b)} ou 2 pontos de vida.`
    case 'phyrexianGeneric':
      return 'Símbolo phyrexiano: o custo que tem ele pode ser pago com o mana da cor ou com 2 pontos de vida.'
    case 'colorless':
      return 'Pague 1 mana incolor, o mana sem cor de artefatos e de terrenos como o Ermo. Mana colorido não serve.'
    case 'snow':
      return 'Pague 1 mana que veio de uma permanente da neve, como um terreno básico da neve.'
    case 'variable':
      return `Um número que você escolhe ao conjurar ou ativar: paga essa quantidade de mana, e todo ${token.letter} do texto vale esse número.`
    case 'tap':
      return 'Vire esta permanente (deite-a de lado) para usar a habilidade. Só dá com ela desvirada, e criatura precisa estar com você desde o começo do seu turno.'
    case 'untap':
      return 'Desvire esta permanente para usar a habilidade. Só dá com ela virada.'
    case 'energy':
      return 'Marcador de energia, que fica com você, o jogador: a carta dá energia, e pagar este símbolo é gastar 1 energia.'
    case 'chaos':
      return 'Símbolo do dado planar (Planechase): o efeito acontece quando o dado cai no caos.'
    case 'text':
      return 'Símbolo que a mesa ainda não conhece: o texto de regras da carta diz o que ele faz.'
  }
}

/** A regra de toda habilidade de lealdade, dita depois do que o custo faz. */
const REGRA_DA_LEALDADE = 'Uma habilidade de lealdade por turno, na sua fase principal, com a pilha vazia.'

/** O custo de lealdade do planeswalker ("+1", "−2", "0"). */
export function explicacaoDaLealdade(run: LoyaltyRun): string {
  switch (run.sign) {
    case 'up':
      return `Põe ${run.amount} marcadores de lealdade no planeswalker e usa a habilidade. ${REGRA_DA_LEALDADE}`
    case 'down':
      return `Tira ${run.amount} marcadores de lealdade do planeswalker para usar a habilidade; não dá para tirar mais do que ele tem. ${REGRA_DA_LEALDADE}`
    case 'zero':
      return `Usa a habilidade sem mudar a lealdade. ${REGRA_DA_LEALDADE}`
  }
}

function nomeDaLealdade(run: LoyaltyRun): string {
  switch (run.sign) {
    case 'up':
      return 'Lealdade para cima'
    case 'down':
      return 'Lealdade para baixo'
    case 'zero':
      return 'Lealdade zero'
  }
}

export interface SimboloExplicado {
  /** Identidade na lista: dois `{G}` da carta são uma linha só. */
  chave: string
  /** O símbolo como aparece na carta, para desenhar com `TrechosComSimbolos`. */
  trecho: TextRun
  nome: string
  explicacao: string
}

function chaveDoToken(token: ManaToken): string {
  switch (token.kind) {
    case 'generic':
      return 'generico'
    case 'color':
      return `mana:${token.color}`
    case 'hybrid':
    case 'phyrexianHybrid':
      return `${token.kind}:${token.a}/${token.b}`
    case 'monoHybrid':
      return `monoHybrid:${token.generic}/${token.color}`
    case 'phyrexian':
      return `phyrexian:${token.color}`
    case 'variable':
      return `variavel:${token.letter}`
    case 'text':
      return `texto:${token.text}`
    default:
      return token.kind
  }
}

/** Os símbolos de uma linha de regras, na ordem, inclusive os do lembrete. */
function simbolosDaLinha(linha: readonly TextRun[]): (ManaToken | LoyaltyRun)[] {
  const achados: (ManaToken | LoyaltyRun)[] = []
  for (const run of linha) {
    if (run.kind === 'loyalty') achados.push(run)
    else if (run.kind === 'symbol') achados.push(run.token)
    else if (run.kind === 'reminder') {
      for (const interno of run.runs) if (interno.kind === 'symbol') achados.push(interno.token)
    }
  }
  return achados
}

/**
 * Cada símbolo do custo e do texto de regras, uma vez só, na ordem em que
 * aparece. Texto solto do custo (o "//" de carta dividida) não é símbolo e
 * fica de fora.
 */
export function simbolosDaCarta(carta: Pick<CardView, 'manaCost' | 'oracleText'>): SimboloExplicado[] {
  const doTexto = parseRulesText(carta.oracleText ?? '').flatMap(simbolosDaLinha)
  const todos = [...parseManaCost(carta.manaCost), ...doTexto]
  const vistos = new Map<string, SimboloExplicado>()
  for (const achado of todos) {
    if (achado.kind === 'text') continue
    if (achado.kind === 'loyalty') {
      const chave = `lealdade:${achado.sign}`
      if (!vistos.has(chave)) {
        vistos.set(chave, { chave, trecho: achado, nome: nomeDaLealdade(achado), explicacao: explicacaoDaLealdade(achado) })
      }
      continue
    }
    const chave = chaveDoToken(achado)
    if (vistos.has(chave)) continue
    vistos.set(chave, {
      chave,
      trecho: { kind: 'symbol', token: achado },
      nome: nomeDoSimbolo(achado),
      explicacao: explicacaoDoSimbolo(achado),
    })
  }
  return [...vistos.values()]
}

export interface PalavraChaveExplicada {
  /** O termo das cartas em português com o parâmetro ("Ward {2}", "Proteção contra vermelho"), ou o do motor. */
  nome: string
  /** `null` quando a mesa não sabe explicar: melhor não dizer nada que inventar. */
  explicacao: string | null
}

/** Cada palavra-chave da carta com o que ela faz; as repetidas viram uma. */
export function palavrasChaveExplicadas(keywords: readonly string[]): PalavraChaveExplicada[] {
  const vistas = new Map<string, PalavraChaveExplicada>()
  for (const bruta of keywords) {
    const nome = lerPalavraChave(bruta)?.titulo ?? humanizeIdentifier(bruta.trim())
    if (nome === '' || vistas.has(nome)) continue
    // Uma entrada pedida, uma devolvida: `explainKeywords` é um `map`.
    vistas.set(nome, { nome, explicacao: explainKeywords([bruta])[0].explanation })
  }
  return [...vistas.values()]
}
