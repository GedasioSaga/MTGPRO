/**
 * As contas da apresentação do editor, sem DOM e sem React.
 *
 * Tudo o que a tela redesenhada decide por número — o tamanho da carta em foco,
 * o preenchimento do medidor e da curva, para onde o Tab vai dentro de um
 * modal — mora aqui para ser testado com `node:test` sem navegador. Os
 * componentes só ligam estas contas a eventos.
 */

import type { CardSummary } from '../../net/api'
import type { Acabamento } from '../card/acabamento'
import type { CartaCatalogo, EntradaDeck, TipoContado } from './deckModel'
import {
  ALTURA_NATIVA_CARTA,
  LARGURA_NATIVA_CARTA,
  alturaProporcional,
  larguraSegura,
} from '../../design/moderno/contas.ts'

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
  oracleId: string | null
  nome: string
  manaCost: string
  manaValue: number
  /** Letras WUBRG do custo: pintam a moldura da carta desenhada. */
  colors: readonly string[]
  typeLine: string
  rarity: string
  setCode: string
  oracleText: string
  /** `null` quando a carta não tem (não é criatura) ou quando a fonte não sabe. */
  power: number | null
  toughness: number | null
  imageArtCrop: string | null
  imageNormal: string | null
  playable: boolean
  unsupportedReason: string | null
  /** Acabamento escolhido no baralho; ausente para carta da busca (catálogo). */
  acabamento?: Acabamento | null
}

export function deResumo(c: CardSummary): CartaDaPrevia {
  return {
    oracleId: c.oracleId,
    nome: c.name,
    manaCost: c.manaCost,
    manaValue: c.manaValue,
    colors: c.colors,
    typeLine: c.typeLine,
    rarity: c.rarity,
    setCode: c.setCode,
    oracleText: c.oracleText,
    power: c.power,
    toughness: c.toughness,
    imageArtCrop: c.imageArtCrop,
    imageNormal: c.imageNormal,
    playable: c.playable,
    unsupportedReason: c.unsupportedReason,
  }
}

/**
 * A carta do baralho na prévia. Com a `entrada`, a arte escolhida vence a do
 * catálogo e o acabamento vem junto: quem trocou a arte quer VER a arte que
 * escolheu, e a prévia é o único lugar grande o bastante para ver o brilho.
 */
export function deCatalogo(c: CartaCatalogo, entrada?: Pick<EntradaDeck, 'imagemEscolhida' | 'acabamento'>): CartaDaPrevia {
  return {
    oracleId: c.oracleId,
    nome: c.nome,
    manaCost: c.manaCost,
    manaValue: c.manaValue,
    colors: c.colors,
    typeLine: c.typeLine,
    rarity: c.rarity,
    setCode: c.setCode,
    oracleText: c.oracleText,
    // Baralho salvo antes de o P/T ser guardado não tem o campo: some do
    // rodapé, que é melhor do que mostrar um 0/0 inventado.
    power: c.power ?? null,
    toughness: c.toughness ?? null,
    imageArtCrop: c.imageArtCrop,
    imageNormal: entrada?.imagemEscolhida ?? c.imageNormal,
    playable: c.playable,
    unsupportedReason: c.unsupportedReason,
    // Sem a entrada o campo nem existe: ausente já é "sem acabamento", e a
    // carta do baralho fica igual à da busca campo a campo.
    ...(entrada === undefined ? {} : { acabamento: entrada.acabamento ?? null }),
  }
}

/**
 * A carta em foco na forma do fio, para o motor de render desenhá-la quando
 * não há imagem (carta curada em Lua). É a mesma conversão da grade do
 * catálogo, então as duas desenham a carta igual.
 */
export function resumoDaPrevia(c: CartaDaPrevia): CardSummary {
  return {
    oracleId: c.oracleId,
    name: c.nome,
    manaCost: c.manaCost,
    manaValue: c.manaValue,
    colors: c.colors,
    typeLine: c.typeLine,
    power: c.power,
    toughness: c.toughness,
    rarity: c.rarity,
    setCode: c.setCode,
    oracleText: c.oracleText,
    playable: c.playable,
    unsupportedReason: c.unsupportedReason,
    imageArtCrop: c.imageArtCrop,
    imageNormal: c.imageNormal,
  }
}

/** Linha de apoio do cabeçalho: "Creature — Goblin · M21". Partes vazias somem. */
export function linhaDeApoioDaPrevia(c: Pick<CartaDaPrevia, 'typeLine' | 'setCode'>): string {
  return [c.typeLine.trim(), c.setCode.trim().toUpperCase()].filter((parte) => parte.length > 0).join(' · ')
}

/** "2/3" para o rodapé, ou `null` quando a carta não tem os dois números. */
export function poderEResistencia(c: Pick<CartaDaPrevia, 'power' | 'toughness'>): string | null {
  if (c.power === null || c.toughness === null) return null
  return `${c.power}/${c.toughness}`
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

/** Folga interna da caixa da carta em foco, em px, de cada lado (o `padding`). */
export const FOLGA_FOCO = 20
/** Vão entre a carta e o texto, nos dois arranjos (o `gap`). */
export const VAO_FOCO = 16
/**
 * Largura mínima do texto ao lado da carta. Abaixo disso o texto de regras de
 * 14 px quebra a cada três palavras e deixa de ser lido como frase.
 */
export const TEXTO_MIN_AO_LADO = 170
/**
 * Altura guardada embaixo da carta para o texto quando a prévia empilha. Fixa
 * de propósito: se dependesse de a carta ter texto, a imagem mudaria de
 * tamanho a cada linha atravessada.
 */
export const RESERVA_TEXTO_EMPILHADO = 128
/** Abaixo disso a carta vira selo e deixa de ajudar a ler. */
export const PISO_CARTA_FOCO = 96

/** `lado`: carta à esquerda com a altura do painel. `pilha`: carta em cima. */
export type ArranjoDaPrevia = 'lado' | 'pilha'

export interface GeometriaDaPrevia {
  arranjo: ArranjoDaPrevia
  /** Largura da carta em px, nunca acima do nativo do Scryfall `normal`. */
  largura: number
  /** Altura na proporção da imagem nativa. */
  altura: number
}

function larguraPelaAltura(altura: number): number {
  return (altura * LARGURA_NATIVA_CARTA) / ALTURA_NATIVA_CARTA
}

/**
 * Arranjo e tamanho da carta em foco para a caixa dada.
 *
 * O arranjo é o que der a carta MAIOR, não um limiar de largura: o painel mede
 * 435x373 em 1280x720, 552x485 em 1600x900 e 669x596 em 1920x1080 (medido em
 * 12/10/2026, carta de 207, 317 e 397 px) e é sempre mais largo que alto,
 * então lado a lado ganha quase sempre — só perde na coluna estreita e alta do
 * celular, onde a carta ao lado viraria selo e empilhar a deixa grande.
 *
 * Lado a lado, a carta toma a altura inteira e cede largura até o texto ficar
 * com `TEXTO_MIN_AO_LADO`. Empilhada, toma a largura e a altura que sobra da
 * reserva do texto. Nas duas, nunca passa do nativo de 488 px.
 */
export function geometriaDaPrevia(caixaLargura: number, caixaAltura: number): GeometriaDaPrevia {
  const piso: GeometriaDaPrevia = {
    arranjo: 'pilha',
    largura: PISO_CARTA_FOCO,
    altura: alturaProporcional(PISO_CARTA_FOCO, LARGURA_NATIVA_CARTA, ALTURA_NATIVA_CARTA),
  }
  if (!Number.isFinite(caixaLargura) || !Number.isFinite(caixaAltura)) return piso
  const larguraUtil = caixaLargura - FOLGA_FOCO * 2
  const alturaUtil = caixaAltura - FOLGA_FOCO * 2
  const aoLado = Math.min(larguraUtil - VAO_FOCO - TEXTO_MIN_AO_LADO, larguraPelaAltura(alturaUtil))
  const empilhada = Math.min(
    larguraUtil,
    larguraPelaAltura(alturaUtil - VAO_FOCO - RESERVA_TEXTO_EMPILHADO),
  )
  const arranjo: ArranjoDaPrevia = aoLado >= empilhada ? 'lado' : 'pilha'
  const pedida = arranjo === 'lado' ? aoLado : empilhada
  const largura = Math.max(PISO_CARTA_FOCO, larguraSegura(pedida, LARGURA_NATIVA_CARTA))
  return {
    arranjo,
    largura,
    altura: alturaProporcional(largura, LARGURA_NATIVA_CARTA, ALTURA_NATIVA_CARTA),
  }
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
