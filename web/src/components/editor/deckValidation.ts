/**
 * Validação viva: o que impede este baralho de ser jogado neste formato.
 *
 * Espelha `crates/mtg-format/src/validate.rs` — as mesmas checagens, as mesmas
 * frases. Existe no cliente porque o editor precisa responder a cada clique, e
 * uma ida ao servidor por cópia adicionada seria lenta e inútil: o dado que a
 * decisão usa (`legalities`, `color_identity`, raridade) já veio junto com a
 * carta em `POST /api/cards/lookup`.
 *
 * **O servidor continua sendo a autoridade.** `GET /api/decks` valida com
 * `mtg-format` de verdade, banimento incluído, e é o veredito dele que decide
 * se a partida começa. Aqui é o aviso enquanto se monta.
 *
 * Regra da casa, herdada de `validate.rs`: devolver TODAS as violações de uma
 * vez. Quem monta deck quer a lista inteira, não um problema por rodada.
 */
import type { FormatInfo } from '../../net/api'
import type { Baralho, CartaCatalogo, EntradaDeck } from './deckModel.ts'
// Extensão explícita só no import de VALOR: é o que permite `node --test
// --experimental-strip-types` resolver o módulo sem passar pelo bundler
// (`import type` acima é apagado antes de precisar resolver arquivo nenhum).
// Sem isto, `deckEmbutido.test.ts` (que importa este arquivo por tabela)
// quebrava em `ERR_MODULE_NOT_FOUND` — o comando de teste do projeto nunca
// tinha exercitado esta cadeia de imports antes de existir teste aqui.
import {
  contarCopiasPorChave,
  ehTerrenoBasico,
  limiteDeCopiasDoTexto,
  podeSerComandante,
  tamanhoDoDeck,
} from './deckModel.ts'

/**
 * Que regra a violação quebrou. Existe para a tela poder tratar tamanho à
 * parte: enquanto faltar carta, esse é o único problema que impede jogar, e
 * misturá-lo na mesma lista de "esta carta é rara demais" fazia o bloqueio
 * parecer detalhe.
 */
export type CodigoDeViolacao =
  | 'tamanho'
  | 'comandante'
  | 'copias'
  | 'legalidade'
  | 'raridade'
  | 'identidade'

export interface Violacao {
  codigo: CodigoDeViolacao
  /** Chave da carta culpada; `null` quando o problema é do deck inteiro. */
  chave: string | null
  mensagem: string
}

/**
 * O que o formato exige, no recorte que a validação usa.
 *
 * `checaLegalidade`, `identidadeDeCor` e `somenteComuns` não vêm de
 * `GET /api/formats` — são derivados do slug, espelhando
 * `crates/mtg-format/src/format.rs`. Derivar aqui é a escolha errada se um dia
 * o servidor ganhar um formato novo com regras próprias; nesse dia o campo
 * passa a vir do servidor e este bloco morre.
 */
export interface RegrasDoFormato {
  slug: string
  nome: string
  minimo: number
  exato: number | null
  maxCopias: number | null
  exigeComandante: boolean
  checaLegalidade: boolean
  identidadeDeCor: boolean
  somenteComuns: boolean
}

export function regrasDoFormato(info: FormatInfo): RegrasDoFormato {
  const slug = info.slug.toLowerCase()
  return {
    slug,
    nome: info.name,
    minimo: info.minDeckSize,
    exato: info.exactDeckSize,
    maxCopias: info.maxCopies,
    exigeComandante: info.requiresCommander,
    // `Casual` não é formato sancionado: nada é ilegal nele.
    checaLegalidade: slug !== 'casual',
    identidadeDeCor: info.requiresCommander,
    somenteComuns: slug === 'pauper',
  }
}

/** Rótulo WUBRG de uma lista de cores, como as mensagens de `validate.rs`. */
function rotuloDeCor(cores: readonly string[]): string {
  return cores.length === 0 ? 'C' : cores.join('')
}

/**
 * O veredito do Scryfall para a carta neste formato. `legal` e `restricted`
 * passam; `banned` e `not_legal` não. Carta sem mapa de legalidade nenhum —
 * as curadas em Lua — passa: recusá-las tiraria do jogo justamente as cartas
 * escritas à mão que o motor sabe jogar melhor.
 */
function legalNoFormato(carta: CartaCatalogo, slug: string): boolean {
  const veredito = carta.legalities[slug]
  if (veredito === undefined) return true
  return veredito === 'legal' || veredito === 'restricted'
}

/**
 * Quantas cópias desta carta o formato aceita; `Infinity` é sem limite.
 *
 * CR 100.2a / CR 903.5b: terreno básico não tem limite, e o texto da própria
 * carta troca o limite do formato — para mais (Relentless Rats, Nazgûl) ou
 * para menos (Once More with Feeling). Formato sem limite (`Casual`) continua
 * sem limite: nada é ilegal nele.
 */
export function limiteDeCopias(carta: CartaCatalogo, maxDoFormato: number | null): number {
  if (maxDoFormato === null || ehTerrenoBasico(carta)) return Number.POSITIVE_INFINITY
  return limiteDeCopiasDoTexto(carta.oracleText) ?? maxDoFormato
}

function dentroDaIdentidade(carta: CartaCatalogo, identidade: readonly string[]): boolean {
  return carta.colorIdentity.every((cor) => identidade.includes(cor))
}

export function validarBaralho(baralho: Baralho, regras: RegrasDoFormato): Violacao[] {
  const saida: Violacao[] = []

  // ---- comandante (CR 903.3) ----------------------------------------------
  // Primeiro, porque é ele que define a identidade contra a qual o resto é
  // medido.
  let identidade: readonly string[] | null = null
  if (regras.exigeComandante) {
    const comandante = baralho.comandante
    if (comandante === null) {
      saida.push({
        codigo: 'comandante',
        chave: null,
        mensagem: 'formato exige comandante e a lista não declara nenhum',
      })
    } else if (comandante.carta.foraDoCatalogo === true) {
      // Comandante que o catálogo não conhece: tipo, identidade e legalidade
      // são desconhecidos, não errados. Medir o resto contra uma identidade
      // vazia acusaria toda carta colorida — fica sem conferência de cor, e o
      // aviso sai por `cartasForaDoCatalogo`.
      identidade = null
    } else {
      if (!podeSerComandante(comandante.carta)) {
        saida.push({
          codigo: 'comandante',
          chave: comandante.carta.chave,
          mensagem: `${comandante.carta.nome} não pode ser comandante: precisa ser criatura lendária ou dizer "can be your commander"`,
        })
      }
      identidade = comandante.carta.colorIdentity
      if (regras.checaLegalidade && !legalNoFormato(comandante.carta, regras.slug)) {
        saida.push({
          codigo: 'legalidade',
          chave: comandante.carta.chave,
          mensagem: `${comandante.carta.nome} não é legal em ${regras.nome}`,
        })
      }
    }
  }

  // ---- tamanho (CR 100.2a / CR 903.5a) ------------------------------------
  const tamanho = tamanhoDoDeck(baralho)
  if (regras.exato !== null) {
    if (tamanho < regras.exato) {
      saida.push({
        codigo: 'tamanho',
        chave: null,
        mensagem: `deck tem ${tamanho} cartas, mínimo do formato é ${regras.exato}`,
      })
    } else if (tamanho > regras.exato) {
      saida.push({
        codigo: 'tamanho',
        chave: null,
        mensagem: `deck tem ${tamanho} cartas, máximo do formato é ${regras.exato}`,
      })
    }
  } else if (tamanho < regras.minimo) {
    saida.push({
      codigo: 'tamanho',
      chave: null,
      mensagem: `deck tem ${tamanho} cartas, mínimo do formato é ${regras.minimo}`,
    })
  }

  // ---- carta a carta -------------------------------------------------------
  const examinadas: EntradaDeck[] =
    baralho.comandante === null
      ? [...baralho.principal]
      : [baralho.comandante, ...baralho.principal]

  // A conta usa o baralho inteiro (reserva incluída, CR 100.4a), feita numa
  // passada só antes do laço.
  const copiasPorChave = contarCopiasPorChave(baralho)
  const jaContadas = new Set<string>()
  for (const entrada of examinadas) {
    const carta = entrada.carta

    // Uma vez por carta: repetir por entrada duplicaria a mesma mensagem.
    if (!jaContadas.has(carta.chave)) {
      jaContadas.add(carta.chave)
      // `?? 0` nunca dispara: a contagem vem das mesmas zonas que `examinadas`.
      const copias = copiasPorChave.get(carta.chave) ?? 0
      // Uma cópia não passa de limite nenhum (o menor que existe é 1), então
      // tipo e texto da carta só são lidos a partir da segunda — no Commander,
      // quase nunca.
      const limite = copias > 1 ? limiteDeCopias(carta, regras.maxCopias) : copias
      if (copias > limite) {
        saida.push({
          codigo: 'copias',
          chave: carta.chave,
          // "singleton" só quando o limite é o do formato; Once More with
          // Feeling num formato de 4 cópias diz o número.
          mensagem:
            limite === 1 && regras.maxCopias === 1
              ? `${carta.nome}: ${copias} cópias num formato singleton`
              : `${carta.nome}: ${copias} cópias, máximo é ${limite}`,
        })
      }
    }

    // Fora do catálogo: cópias contam (o número é sabido), o resto é
    // "legalidade desconhecida" — aviso de `cartasForaDoCatalogo`, nunca
    // reprovação. Sem isto o Pauper a recusaria por raridade vazia.
    if (carta.foraDoCatalogo === true) continue

    if (regras.checaLegalidade && !legalNoFormato(carta, regras.slug)) {
      const veredito = carta.legalities[regras.slug]
      saida.push({
        codigo: 'legalidade',
        chave: carta.chave,
        mensagem:
          veredito === 'banned'
            ? `${carta.nome} está banida em ${regras.nome}`
            : `${carta.nome} não é legal em ${regras.nome}`,
      })
    }

    if (regras.somenteComuns && carta.rarity.toLowerCase() !== 'common') {
      saida.push({
        codigo: 'raridade',
        chave: carta.chave,
        mensagem: `${carta.nome} é ${carta.rarity}, e o formato só aceita comum`,
      })
    }

    // CR 903.5c — inclusive terreno básico: um Plains não entra num deck cuja
    // identidade não tem branco.
    if (regras.identidadeDeCor && identidade !== null && !dentroDaIdentidade(carta, identidade)) {
      saida.push({
        codigo: 'identidade',
        chave: carta.chave,
        mensagem: `${carta.nome} é ${rotuloDeCor(carta.colorIdentity)} e o comandante é ${rotuloDeCor(identidade)}`,
      })
    }
  }

  return saida
}

/**
 * Aviso, não violação: o deck é legal e mesmo assim não roda aqui.
 *
 * Fica separado das violações de propósito — misturar "está banida em Modern"
 * com "o motor não compilou esta carta" faria o jogador tratar as duas como o
 * mesmo tipo de problema, e só uma delas ele consegue resolver trocando carta.
 */
export function cartasSemRegras(baralho: Baralho): EntradaDeck[] {
  const examinadas =
    baralho.comandante === null
      ? [...baralho.principal]
      : [baralho.comandante, ...baralho.principal]
  return examinadas.filter((e) => !e.carta.playable)
}

/**
 * Aviso, não violação: cartas que o catálogo não conhece, uma vez cada, na
 * ordem do baralho (comandante primeiro). A legalidade delas é desconhecida —
 * o formato não as reprova, e quem joga sabe que ali há o que conferir.
 */
export function cartasForaDoCatalogo(baralho: Baralho): EntradaDeck[] {
  const examinadas =
    baralho.comandante === null
      ? [...baralho.principal, ...baralho.reserva]
      : [baralho.comandante, ...baralho.principal, ...baralho.reserva]
  const vistas = new Set<string>()
  return examinadas.filter((e) => {
    if (e.carta.foraDoCatalogo !== true || vistas.has(e.carta.chave)) return false
    vistas.add(e.carta.chave)
    return true
  })
}
