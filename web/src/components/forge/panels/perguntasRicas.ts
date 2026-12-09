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

import type {
  CardView,
  ChoiceFrame,
  ChoiceOption,
  ObjectId,
  PedidoDeDivisao,
  PedidoDeMana,
  PedidoDeOrdem,
} from '../../../types/protocol.ts'
import { opcaoPeloIndice } from '../../../state/cardapioDoPrompt.ts'

// ---------------------------------------------------------------------------
// Dividir
// ---------------------------------------------------------------------------

/** Mana em qualquer combinação de cores (o "{5}, {T}" do Cascading Cataracts): os alvos são as cores. */
export function ehDivisaoDeMana(p: PedidoDeDivisao): boolean {
  return p.unit === 'mana'
}

/**
 * As quantias com que o painel abre. Na divisão de dano, a padrão do motor,
 * presa a [min, max] de cada alvo. Na de MANA, vazia (cada cor no mínimo): a
 * sugestão da ponte põe tudo na primeira cor, e o painel abrindo com "5 em
 * Branco" parecia uma decisão já tomada — o jogador confirmava sem ver que
 * escolhia a cor (relato de 02/12/2026).
 */
export function divisaoInicial(p: PedidoDeDivisao): number[] {
  if (ehDivisaoDeMana(p)) return p.targets.map((a) => prender(p.min, p.min, a.max))
  return p.targets.map((a) => prender(a.suggested, p.min, a.max))
}

/** "{G} Verde" → o símbolo e o nome da cor; `null` quando o rótulo não começa por um símbolo. */
export function corDoAlvo(rotulo: string): { simbolo: string; nome: string } | null {
  const achado = /^\s*(\{[^}]+\})\s*(.*)$/.exec(rotulo)
  if (achado === null) return null
  return { simbolo: achado[1], nome: achado[2].trim() }
}

/**
 * A mana que a divisão monta, em símbolos ("{G}{G}{G}{U}{U}"), na ordem dos
 * alvos — a prévia do que vai para o pool. Vazio quando nada foi distribuído.
 */
export function manaDaDivisao(p: PedidoDeDivisao, quantias: readonly number[]): string {
  let out = ''
  p.targets.forEach((alvo, i) => {
    const simbolo = corDoAlvo(alvo.label)?.simbolo
    const q = quantias[i] ?? 0
    if (simbolo !== undefined && q > 0) out += simbolo.repeat(q)
  })
  return out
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

/** Fontes que não pagam agora, as de mesmo nome e motivo juntas ("Leaden Myr ×2"). */
export interface GrupoIndisponivel {
  nome: string
  motivo: string
  cartas: ObjectId[]
}

export interface PainelDePagamento {
  falta: string
  auto: ChoiceOption | null
  cancelar: ChoiceOption | null
  fontes: GrupoDeFontes[]
  pool: ChoiceOption[]
  vida: ChoiceOption | null
  /** Sem opção no cardápio: o painel só mostra, apagadas, com o motivo. */
  indisponiveis: GrupoIndisponivel[]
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
    indisponiveis: gruposIndisponiveis(mana),
  }
}

function gruposIndisponiveis(mana: PedidoDeMana): GrupoIndisponivel[] {
  const grupos: GrupoIndisponivel[] = []
  for (const f of mana.unavailable ?? []) {
    const grupo = grupos.find((g) => g.nome === f.label && g.motivo === f.reason)
    if (grupo !== undefined) grupo.cartas.push(...f.objects)
    else grupos.push({ nome: f.label, motivo: f.reason, cartas: [...f.objects] })
  }
  return grupos
}

/**
 * Por carta, o motivo de ela não pagar o pagamento em aberto — o que a mesa
 * usa para apagar a fonte no campo. Vazio fora do pagamento.
 */
export function motivosIndisponiveis(choice: ChoiceFrame | null): ReadonlyMap<ObjectId, string> {
  const motivos = new Map<ObjectId, string>()
  for (const f of choice?.mana?.unavailable ?? []) {
    for (const id of f.objects) if (!motivos.has(id)) motivos.set(id, f.reason)
  }
  return motivos
}

/**
 * O selo curto na carta do campo (a carta da mesa de 3-4 tem ~50 px: "Não
 * paga agora" virava "Não ..."). O motivo inteiro fica na dica e no painel.
 */
export function seloDaIndisponivel(motivo: string): string {
  return /enjoo/i.test(motivo) ? 'Enjoo' : 'Não paga'
}

/** O fim que a ponte cola no texto do pagamento: " (não paga: Leaden Myr entrou neste turno...)". */
// Guloso até o último ")": o motivo tem parêntese dentro ("(enjoo de invocação)").
const SUFIXO_NAO_PAGA = /\s*\(não paga:.*\)\s*$/s

/**
 * O texto do pagamento sem o motivo que a ponte repete nele: com `unavailable`
 * o painel já lista cada fonte e o motivo, e o texto dizia o mesmo de novo.
 * Sem `unavailable`, o texto fica como veio (é o único lugar com o motivo).
 */
export function textoDoPagamento(prompt: string, mana: PedidoDeMana): string {
  if ((mana.unavailable ?? []).length === 0) return prompt
  return prompt.replace(SUFIXO_NAO_PAGA, '')
}

/** As opções do pagamento que viram linha da lista (com número de atalho): fontes, mana flutuando e vida. */
export function opcoesDaListaDoPagamento(p: PainelDePagamento): ChoiceOption[] {
  return [...p.fontes.map((g) => g.opcoes[0]), ...p.pool, ...(p.vida === null ? [] : [p.vida])]
}

// ---------------------------------------------------------------------------
// Pilhas (Fact or Fiction)
// ---------------------------------------------------------------------------

/** Uma pilha da pergunta `piles`: a opção que a escolhe e as cartas dela. */
export interface Pilha {
  opcao: ChoiceOption
  /** "Pilha 1" — a contagem sai do rótulo e vai para `total`. */
  titulo: string
  cartas: CardView[]
  /** Quantas cartas a pilha tem, também quando ela vem virada para baixo (sem `objects`). */
  total: number
}

const CONTAGEM_DA_PILHA = /\s*\((\d+)\s+cartas?\)\s*$|\s*\(vazia\)\s*$/

/**
 * As pilhas da pergunta `piles` (`PerguntasRicas.pilhas` na ponte), ou `null`
 * fora dela. A carta vem de `choice.cards` (grimório, fora do `view`) ou da
 * mesa (pilhas de permanentes); a que não aparece em nenhum dos dois some.
 */
export function pilhasDaPergunta(
  choice: ChoiceFrame | null,
  cartaDaMesa: (id: ObjectId) => CardView | null,
): Pilha[] | null {
  if (choice === null || choice.kind !== 'piles' || choice.options.length !== 2) return null
  const daPergunta = new Map((choice.cards ?? []).map((c) => [c.id, c]))
  return choice.options.map((opcao) => {
    const cartas = opcao.objects
      .map((id) => daPergunta.get(id) ?? cartaDaMesa(id))
      .filter((c): c is CardView => c !== null && c !== undefined)
    const contagem = CONTAGEM_DA_PILHA.exec(opcao.label)
    const doRotulo = contagem === null ? null : contagem[1] === undefined ? 0 : Number(contagem[1])
    return {
      opcao,
      titulo: opcao.label.replace(CONTAGEM_DA_PILHA, ''),
      cartas,
      total: opcao.objects.length > 0 ? opcao.objects.length : (doRotulo ?? 0),
    }
  })
}

// ---------------------------------------------------------------------------
// Confirmação sobre uma carta
// ---------------------------------------------------------------------------

/**
 * A carta de que fala a pergunta de sim/não (`kind: 'confirm'`) — "Colocar An
 * Offer You Can't Refuse no topo do grimório ou no cemitério?" —, para o painel
 * mostrar a imagem embaixo do texto. A ponte manda a carta em `choice.cards`
 * (exatamente uma, de qualquer zona: a da vidência está no grimório, fora do
 * `view`); o caminho antigo, do diálogo direto, repete o id dela em todas as
 * opções. Sem uma das duas formas, `null`: duas cartas não viram palpite.
 */
export function cartaDaConfirmacao(
  choice: ChoiceFrame | null,
  cartaDaMesa: (id: ObjectId) => CardView | null,
): CardView | null {
  if (choice === null || choice.kind !== 'confirm') return null
  const cartas = choice.cards ?? []
  if (cartas.length === 1) return cartas[0]
  const { options } = choice
  if (options.length === 0) return null
  const id = options[0].objects[0]
  const todasNaMesma = options.every((o) => o.objects.length === 1 && o.objects[0] === id)
  if (id === undefined || !todasNaMesma) return null
  return cartas.find((c) => c.id === id) ?? cartaDaMesa(id)
}

// ---------------------------------------------------------------------------
// Número (X)
// ---------------------------------------------------------------------------

/** A faixa do campo numérico da pergunta `number`. */
export interface PedidoDeNumero {
  min: number
  max: number
}

/**
 * A pergunta `number` com faixa maior que os botões (`PerguntasRicas.numero`
 * na ponte): o X vira um campo. `null` quando os botões bastam, ou sem faixa.
 */
export function pedidoDeNumero(choice: ChoiceFrame | null): PedidoDeNumero | null {
  if (choice === null || choice.kind !== 'number') return null
  const { min, max } = choice
  if (min === undefined || max === undefined || !Number.isInteger(min) || !Number.isInteger(max) || max < min) return null
  return max - min + 1 > choice.options.length ? { min, max } : null
}

/**
 * O índice que responde o número digitado: na pergunta `number` com faixa o
 * índice vale `min + índice`, também além dos botões. `indice` nulo com o
 * motivo quando o texto não é um inteiro da faixa.
 */
export function respostaDoNumero(choice: ChoiceFrame, texto: string): { indice: number | null; motivo: string | null } {
  const p = pedidoDeNumero(choice)
  if (p === null) return { indice: null, motivo: 'Pergunta sem faixa' }
  const limpo = texto.trim()
  if (!/^\d+$/.test(limpo)) return { indice: null, motivo: `Digite um número de ${p.min} a ${p.max}` }
  const valor = Number(limpo)
  if (valor < p.min || valor > p.max) return { indice: null, motivo: `O número vai de ${p.min} a ${p.max}` }
  return { indice: valor - p.min, motivo: null }
}
