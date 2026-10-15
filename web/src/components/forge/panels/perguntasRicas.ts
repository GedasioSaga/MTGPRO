/**
 * As contas dos três painéis de pergunta rica do motor do Forge (Fase 3 da
 * ponte): dividir, reordenar e pagar com o modo manual. Puro — sem React, sem
 * socket —, para dar para testar no `node --test`, e o `PromptPanel` só
 * desenha o que sai daqui.
 *
 * Quem decide se a jogada vale é o motor: as regras de `motivoDaDivisao` e de
 * `respostaDaOrdem` repetem as da ponte (`Arranjos.java`) só para o botão
 * saber quando acender; uma divisão que escapar daqui volta `rejected` com o
 * motivo de lá.
 */

import type { ChoiceFrame, ChoiceOption, PedidoDeDivisao, PedidoDeMana, PedidoDeOrdem } from '../../../types/protocol.ts'
import { opcaoPeloIndice } from '../../../state/cardapioDoPrompt.ts'

// ---------------------------------------------------------------------------
// Dividir
// ---------------------------------------------------------------------------

/** As quantias da divisão padrão, presas a [min, max] de cada alvo. */
export function divisaoInicial(p: PedidoDeDivisao): number[] {
  return p.targets.map((a) => prender(a.suggested, p.min, a.max))
}

/** Quanto falta distribuir (negativo = passou do total). */
export function restanteDaDivisao(p: PedidoDeDivisao, quantias: readonly number[]): number {
  return p.total - quantias.reduce((s, q) => s + q, 0)
}

/**
 * Soma `delta` ao alvo `i`, sem passar do teto dele, sem ficar abaixo do
 * mínimo e sem distribuir mais que o total. Fora da faixa, devolve igual.
 */
export function ajustarDivisao(
  p: PedidoDeDivisao,
  quantias: readonly number[],
  i: number,
  delta: number,
): number[] {
  const alvo = p.targets[i]
  const atual = quantias[i]
  if (alvo === undefined || atual === undefined) return [...quantias]
  const sobra = Math.max(restanteDaDivisao(p, quantias), 0)
  const teto = Math.min(alvo.max, atual + sobra)
  const novo = prender(atual + delta, p.min, Math.max(teto, p.min))
  const out = [...quantias]
  out[i] = novo
  return out
}

/** Tudo o que sobra no alvo `i` (até o teto dele). */
export function tudoNoAlvo(p: PedidoDeDivisao, quantias: readonly number[], i: number): number[] {
  return ajustarDivisao(p, quantias, i, Math.max(restanteDaDivisao(p, quantias), 0))
}

/**
 * `null` quando a divisão fecha; senão o que falta, em português, para a tela.
 * Mesma regra de `Arranjos.validarDivisao` (a ponte confere de novo).
 */
export function motivoDaDivisao(p: PedidoDeDivisao, quantias: readonly number[]): string | null {
  if (quantias.length !== p.targets.length) return 'a divisão não bate com os alvos'
  for (let i = 0; i < quantias.length; i++) {
    const q = quantias[i]
    const a = p.targets[i]
    if (q < p.min) return `cada alvo recebe pelo menos ${p.min}`
    if (q > a.max) return `${a.label} recebe no máximo ${a.max}`
  }
  const resta = restanteDaDivisao(p, quantias)
  if (resta > 0) return `falta distribuir ${resta}`
  if (resta < 0) return `passou ${-resta} do total`
  return null
}

function prender(v: number, min: number, max: number): number {
  return Math.min(Math.max(v, min), max)
}

// ---------------------------------------------------------------------------
// Reordenar
// ---------------------------------------------------------------------------

/**
 * A ordem montada na mesa: índices de `order.items` no grupo de cima e no de
 * baixo, cada um de cima para baixo. Em `sequence` o de baixo fica vazio.
 */
export interface Ordem {
  topo: number[]
  fundo: number[]
}

export type Grupo = 'topo' | 'fundo'

/** Uma posição na tela: o grupo e o lugar dentro dele. */
export interface Posicao {
  grupo: Grupo
  pos: number
}

/** A ordem padrão: os itens como o motor mandou, todos em cima. */
export function ordemInicial(p: PedidoDeOrdem): Ordem {
  return { topo: p.items.map((_, i) => i), fundo: [] }
}

/** As posições na ordem em que aparecem na tela (o grupo de cima primeiro). */
export function posicoes(o: Ordem): Posicao[] {
  return [
    ...o.topo.map((_, pos): Posicao => ({ grupo: 'topo', pos })),
    ...o.fundo.map((_, pos): Posicao => ({ grupo: 'fundo', pos })),
  ]
}

export function itemEm(o: Ordem, p: Posicao): number | undefined {
  return (p.grupo === 'topo' ? o.topo : o.fundo)[p.pos]
}

/**
 * Tira o item de `de` e põe em `para` (a posição DEPOIS de tirar — o mesmo
 * que um arrastar e soltar). `para.pos` fora da faixa encosta no fim do grupo.
 * Sem fundo (`sequence`), tudo fica em cima: soltar "no fundo" vai ao fim da
 * lista, que é o que fica embaixo na tela.
 */
export function moverPara(o: Ordem, de: Posicao, para: Posicao, temFundo: boolean): Ordem {
  const item = itemEm(o, de)
  if (item === undefined) return o
  const topo = o.topo.filter((_, i) => !(de.grupo === 'topo' && i === de.pos))
  const fundo = o.fundo.filter((_, i) => !(de.grupo === 'fundo' && i === de.pos))
  const noFundo = para.grupo === 'fundo'
  const destino = temFundo && noFundo ? fundo : topo
  const pedida = !temFundo && noFundo ? destino.length : para.pos
  const pos = Math.min(Math.max(pedida, 0), destino.length)
  destino.splice(pos, 0, item)
  return { topo, fundo }
}

/**
 * Sobe (`-1`) ou desce (`+1`) uma casa na tela. Na borda entre os grupos o
 * item troca de grupo: descer do último do topo vai para o primeiro do fundo,
 * subir do primeiro do fundo vai para o último do topo. Nas pontas, fica.
 */
export function moverUmaCasa(o: Ordem, de: Posicao, delta: -1 | 1, temFundo: boolean): Ordem {
  const tamanho = de.grupo === 'topo' ? o.topo.length : o.fundo.length
  const alvo = de.pos + delta
  if (alvo >= 0 && alvo < tamanho) return moverPara(o, de, { grupo: de.grupo, pos: alvo }, temFundo)
  if (!temFundo) return o
  if (de.grupo === 'topo' && delta === 1) return moverPara(o, de, { grupo: 'fundo', pos: 0 }, true)
  if (de.grupo === 'fundo' && delta === -1) return moverPara(o, de, { grupo: 'topo', pos: o.topo.length }, true)
  return o
}

/** Manda o item para o outro grupo, no fim dele (o mais perto de onde estava). */
export function trocarDeGrupo(o: Ordem, de: Posicao): Ordem {
  if (de.grupo === 'topo') return moverPara(o, de, { grupo: 'fundo', pos: o.fundo.length }, true)
  return moverPara(o, de, { grupo: 'topo', pos: o.topo.length }, true)
}

/** Onde foi parar o item `item` (para o foco do teclado seguir a carta). */
export function ondeEsta(o: Ordem, item: number): Posicao | null {
  const t = o.topo.indexOf(item)
  if (t >= 0) return { grupo: 'topo', pos: t }
  const f = o.fundo.indexOf(item)
  return f >= 0 ? { grupo: 'fundo', pos: f } : null
}

/** A resposta para o servidor (`OrderFrame`). */
export function respostaDaOrdem(o: Ordem): { top: number[]; bottom: number[] } {
  return { top: [...o.topo], bottom: [...o.fundo] }
}

/** A ordem mudou em relação à padrão? (o botão "Ordem original" só acende se sim) */
export function ordemMudou(p: PedidoDeOrdem, o: Ordem): boolean {
  const ini = ordemInicial(p)
  return o.fundo.length > 0 || o.topo.some((item, i) => item !== ini.topo[i])
}

// ---------------------------------------------------------------------------
// Pagar com o modo manual
// ---------------------------------------------------------------------------

/** Fontes de mesmo nome juntas: "Island ×3" é um botão, que paga com a primeira. */
export interface GrupoDeFontes {
  nome: string
  opcoes: ChoiceOption[]
}

export interface PainelDePagamento {
  falta: string
  auto: ChoiceOption | null
  cancelar: ChoiceOption | null
  fontes: GrupoDeFontes[]
  pool: ChoiceOption[]
  vida: ChoiceOption | null
}

/**
 * O pagamento lido pelos índices de `mana` (nunca por rótulo). Índice que não
 * existe em `options` some — frame truncado não derruba o painel.
 */
export function painelDePagamento(choice: ChoiceFrame, mana: PedidoDeMana): PainelDePagamento {
  const pega = (i: number | null): ChoiceOption | null => (i === null ? null : opcaoPeloIndice(choice, i))
  const fontes: GrupoDeFontes[] = []
  for (const i of mana.sources) {
    const o = opcaoPeloIndice(choice, i)
    if (o === null) continue
    const nome = o.label.replace(/^Pagar com /, '')
    const grupo = fontes.find((g) => g.nome === nome)
    if (grupo !== undefined) grupo.opcoes.push(o)
    else fontes.push({ nome, opcoes: [o] })
  }
  return {
    falta: mana.remaining,
    auto: pega(mana.auto),
    cancelar: pega(mana.cancel),
    fontes,
    pool: mana.pool.map((i) => opcaoPeloIndice(choice, i)).filter((o): o is ChoiceOption => o !== null),
    vida: pega(mana.life),
  }
}

/** As opções do pagamento que viram linha da lista (com número de atalho): fontes, mana flutuando e vida. */
export function opcoesDaListaDoPagamento(p: PainelDePagamento): ChoiceOption[] {
  return [...p.fontes.map((g) => g.opcoes[0]), ...p.pool, ...(p.vida === null ? [] : [p.vida])]
}
