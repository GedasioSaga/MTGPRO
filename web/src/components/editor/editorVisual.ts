/**
 * As contas da apresentação do editor, sem DOM e sem React.
 *
 * Tudo o que a tela redesenhada decide por número — o tamanho da carta em foco,
 * o preenchimento do medidor e da curva, para onde o Tab vai dentro de um
 * modal — mora aqui para ser testado com `node:test` sem navegador. Os
 * componentes só ligam estas contas a eventos.
 */

import type { CardSummary } from '../../net/api'
import type { CartaCatalogo, TipoContado } from './deckModel'
import { ALTURA_NATIVA_CARTA, LARGURA_NATIVA_CARTA, larguraSegura } from '../../design/moderno/contas.ts'

// ---------------------------------------------------------------------------
// Carta em foco
// ---------------------------------------------------------------------------

/**
 * O mínimo que a carta em foco precisa saber.
 *
 * Existe porque as duas listas do editor guardam formas diferentes da mesma
 * carta — a busca tem `CardSummary` (nomes em inglês, direto do fio) e o
 * baralho tem `CartaCatalogo` (com quantidade e arte escolhida). Fazer a
 * prévia depender de uma delas obrigaria a outra a converter para um formato
 * que ela não usa.
 */
export interface CartaDaPrevia {
  nome: string
  manaCost: string
  typeLine: string
  oracleText: string
  imageNormal: string | null
  playable: boolean
  unsupportedReason: string | null
}

export function deResumo(c: CardSummary): CartaDaPrevia {
  return {
    nome: c.name,
    manaCost: c.manaCost,
    typeLine: c.typeLine,
    oracleText: c.oracleText,
    imageNormal: c.imageNormal,
    playable: c.playable,
    unsupportedReason: c.unsupportedReason,
  }
}

export function deCatalogo(c: CartaCatalogo): CartaDaPrevia {
  return {
    nome: c.nome,
    manaCost: c.manaCost,
    typeLine: c.typeLine,
    oracleText: c.oracleText,
    imageNormal: c.imageNormal,
    playable: c.playable,
    unsupportedReason: c.unsupportedReason,
  }
}

/**
 * A carta em foco é PEGAJOSA: passar o ponteiro por uma linha a põe em foco, e
 * sair da linha não a tira de lá.
 *
 * Antes o slot voltava ao repouso no `mouseleave`, e isso tornava a carta
 * inalcançável: o caminho do ponteiro da lista até a prévia sempre passa por
 * fora da linha, então quem queria ler o texto ou inclinar a carta nunca a
 * encontrava ainda lá. A carta mais recente vence, venha da busca ou do
 * baralho — é ela que o jogador acabou de olhar.
 */
export function proximaCartaEmFoco(
  atual: CartaDaPrevia | null,
  chegou: CartaDaPrevia | null,
): CartaDaPrevia | null {
  return chegou ?? atual
}

/** Folga interna da caixa da carta em foco, em px, de cada lado. */
export const FOLGA_FOCO = 20
/**
 * Altura guardada embaixo da carta para o texto de regras. Fixa de propósito:
 * se dependesse de a carta ter texto, a imagem mudaria de tamanho a cada linha
 * atravessada.
 */
export const RESERVA_TEXTO_FOCO = 92
/** Abaixo disso a carta vira selo e deixa de ajudar a ler. */
export const PISO_CARTA_FOCO = 96

/**
 * Largura da carta em foco para a caixa dada: cabe na largura e na altura que
 * sobra depois do texto, e NUNCA passa do nativo do Scryfall `normal`.
 */
export function larguraDaCartaEmFoco(caixaLargura: number, caixaAltura: number): number {
  if (!Number.isFinite(caixaLargura) || !Number.isFinite(caixaAltura)) return PISO_CARTA_FOCO
  const porLargura = caixaLargura - FOLGA_FOCO * 2
  const alturaUtil = caixaAltura - FOLGA_FOCO * 2 - RESERVA_TEXTO_FOCO
  const porAltura = (alturaUtil * LARGURA_NATIVA_CARTA) / ALTURA_NATIVA_CARTA
  const pedida = Math.min(porLargura, porAltura)
  return Math.max(PISO_CARTA_FOCO, larguraSegura(pedida, LARGURA_NATIVA_CARTA))
}

// ---------------------------------------------------------------------------
// Baralho
// ---------------------------------------------------------------------------

const PLURAL: Readonly<Record<TipoContado, string>> = {
  Criatura: 'Criaturas',
  Instantâneo: 'Instantâneos',
  Feitiço: 'Feitiços',
  Encantamento: 'Encantamentos',
  Artefato: 'Artefatos',
  Planeswalker: 'Planeswalkers',
  Terreno: 'Terrenos',
  Outro: 'Outros',
}

/** Cabeçalho do grupo no baralho: o tipo no plural, como "Criaturas 20". */
export function rotuloDoGrupo(tipo: TipoContado): string {
  return PLURAL[tipo]
}

/** "36 de 60 cartas", e a reserva quando ela existe. */
export function textoDoTotal(tamanho: number, alvo: number, reserva: number): string {
  const base = `${tamanho} de ${alvo} cartas`
  return reserva > 0 ? `${base} · reserva ${reserva}` : base
}

/**
 * Para onde o número andou: `1` subiu, `-1` desceu, `0` ficou ou é o primeiro
 * valor. O contador de cópias rola na direção da mudança.
 */
export function direcaoDaMudanca(anterior: number | undefined, atual: number): -1 | 0 | 1 {
  if (anterior === undefined || anterior === atual) return 0
  return atual > anterior ? 1 : -1
}

/**
 * Quem decide se uma adição ainda tem de se anunciar (a lista rola até a linha
 * e ela brilha). Responde `true` UMA vez por marca: as marcas só crescem, então
 * a mesma adição vista de novo — a linha remontando ao voltar da Grade para a
 * Lista, ou a carta que vai à reserva e volta — fica quieta. Uma instância por
 * lista, que vive mais que as linhas.
 */
export function criarAnuncioDeAdicao(): (marca: number) => boolean {
  let ultimaAnunciada = Number.NEGATIVE_INFINITY
  return (marca) => {
    if (!(marca > ultimaAnunciada)) return false
    ultimaAnunciada = marca
    return true
  }
}

// ---------------------------------------------------------------------------
// Gravação
// ---------------------------------------------------------------------------

/** Recado da barra depois de salvar: o texto e se deu certo. */
export interface AvisoDeGravacao {
  texto: string
  tom: 'sucesso' | 'derrota'
  /** Cada salvamento é um recado novo, mesmo com o mesmo texto: a pílula reentra. */
  marca: number
}

/** O baralho na tela contra o que está gravado no navegador. */
export interface EstadoDeGravacao {
  /** Nada mudou desde o último salvamento (ou desde abrir/criar). */
  salvo: boolean
  aviso: AvisoDeGravacao | null
}

export const GRAVACAO_EM_DIA: EstadoDeGravacao = { salvo: true, aviso: null }

/**
 * Qualquer edição do baralho. O recado do último salvamento caduca junto:
 * "salvo neste navegador" depois de mexer seria mentira, e o erro de antes já
 * não fala deste baralho.
 */
export function gravacaoAposEditar(): EstadoDeGravacao {
  return { salvo: false, aviso: null }
}

export function gravacaoAposSalvar(
  resultado: { ok: boolean; erro: string | null },
  nome: string,
  marca: number,
): EstadoDeGravacao {
  return resultado.ok
    ? { salvo: true, aviso: { texto: `"${nome}" salvo neste navegador.`, tom: 'sucesso', marca } }
    : {
        salvo: false,
        aviso: { texto: resultado.erro ?? 'não deu para gravar no navegador', tom: 'derrota', marca },
      }
}

/** O que a pílula de estado da barra mostra. */
export type PilulaDaBarra =
  | { tipo: 'aviso'; aviso: AvisoDeGravacao }
  | { tipo: 'nao-salvo' }
  | { tipo: 'nada' }

export function pilulaDaBarra(estado: EstadoDeGravacao): PilulaDaBarra {
  if (estado.aviso !== null) return { tipo: 'aviso', aviso: estado.aviso }
  return estado.salvo ? { tipo: 'nada' } : { tipo: 'nao-salvo' }
}

// ---------------------------------------------------------------------------
// Análise
// ---------------------------------------------------------------------------

function fracao(parte: number, todo: number): number {
  const base = Math.max(1, todo)
  return Math.min(1, Math.max(0, parte / base))
}

/** Preenchimento do medidor de tamanho, em `[0, 1]`. */
export function fracaoDoMedidor(tamanho: number, alvo: number): number {
  return fracao(tamanho, alvo)
}

/** Altura de uma barra da curva relativa à maior, em `[0, 1]`. */
export function fracaoDaBarra(total: number, maior: number): number {
  return fracao(total, maior)
}

/**
 * Cor da letra sobre o disco cheio da mana. Medido com os tokens `--mod-mana-*`:
 * o preto (#7b5ea7) dá 5,3:1 com branco e 3,8:1 com tinta escura; nas outras
 * quatro a tinta escura passa de 5,5:1 e o branco não chega a 3,5:1.
 */
export function tintaDaLetraDeMana(letra: string): 'clara' | 'escura' {
  return letra.toUpperCase() === 'B' ? 'clara' : 'escura'
}

// ---------------------------------------------------------------------------
// Modal
// ---------------------------------------------------------------------------

/**
 * Para onde o Tab leva o foco dentro de um modal.
 *
 * `atual` é o índice do elemento focado entre os focáveis (`-1` quando o foco
 * está no próprio painel ou fora). Nas pontas o foco dá a volta; no meio a
 * resposta é `null` e o navegador anda sozinho, que é o que ele já faz certo.
 */
export function proximoFocoPreso(atual: number, total: number, voltar: boolean): number | null {
  if (total <= 0) return null
  if (atual < 0 || atual >= total) return voltar ? total - 1 : 0
  if (!voltar && atual === total - 1) return 0
  if (voltar && atual === 0) return total - 1
  return null
}
