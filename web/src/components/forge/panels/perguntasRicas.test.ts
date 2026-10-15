import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { test } from 'node:test'

import {
  ajustarDivisao,
  divisaoInicial,
  moverPara,
  moverUmaCasa,
  motivoDaDivisao,
  ondeEsta,
  opcoesDaListaDoPagamento,
  ordemInicial,
  ordemMudou,
  painelDePagamento,
  posicoes,
  respostaDaOrdem,
  restanteDaDivisao,
  trocarDeGrupo,
  tudoNoAlvo,
} from './perguntasRicas.ts'
import type { ChoiceFrame, PedidoDeDivisao, PedidoDeOrdem } from '../../../types/protocol.ts'

/**
 * As fixtures do contrato (`tools/forge-ponte/.../contrato/`), as mesmas que o
 * Java grava e o Rust confere: o painel lê exatamente o que a ponte manda.
 */
function fixture(nome: string): ChoiceFrame {
  const url = new URL(`../../../../../tools/forge-ponte/src/test/resources/contrato/${nome}`, import.meta.url)
  // `as`: JSON.parse devolve `any`; a forma é a da fixture do contrato, que o Rust
  // (`contrato_fase3`) confere campo a campo — se ela mudar, os asserts abaixo caem.
  const ask = JSON.parse(readFileSync(url, 'utf8')) as ChoiceFrame & { defaultIndex?: number }
  return { ...ask, type: 'choice' }
}

const ARC: PedidoDeDivisao = {
  total: 3,
  min: 1,
  unit: 'dano',
  source: 9,
  targets: [
    { label: 'Grizzly Bears', objects: [30], players: [], max: 3, suggested: 2 },
    { label: 'Forge IA', objects: [], players: [1], max: 3, suggested: 1 },
  ],
}

test('dividir: começa no padrão, que já fecha o total', () => {
  const q = divisaoInicial(ARC)
  assert.deepEqual(q, [2, 1])
  assert.equal(restanteDaDivisao(ARC, q), 0)
  assert.equal(motivoDaDivisao(ARC, q), null)
})

test('dividir: +/− respeitam mínimo, teto e o total', () => {
  let q = divisaoInicial(ARC)
  q = ajustarDivisao(ARC, q, 0, 1)
  assert.deepEqual(q, [2, 1], 'sem sobra, + não passa do total')
  q = ajustarDivisao(ARC, q, 0, -1)
  assert.deepEqual(q, [1, 1])
  assert.equal(motivoDaDivisao(ARC, q), 'falta distribuir 1')
  q = ajustarDivisao(ARC, q, 0, -1)
  assert.deepEqual(q, [1, 1], 'não desce do mínimo (dano dividido: 1 por alvo)')
  q = ajustarDivisao(ARC, q, 1, 1)
  assert.deepEqual(q, [1, 2])
  assert.equal(motivoDaDivisao(ARC, q), null)
  // Índice que não existe não quebra nem muda nada.
  assert.deepEqual(ajustarDivisao(ARC, q, 7, 1), [1, 2])
})

test('dividir: "tudo aqui" põe a sobra num alvo só, até o teto dele', () => {
  const mana: PedidoDeDivisao = {
    total: 3,
    min: 0,
    unit: 'mana',
    source: null,
    targets: [
      { label: '{R} Vermelho', objects: [], players: [], max: 1, suggested: 1 },
      { label: '{G} Verde', objects: [], players: [], max: 1, suggested: 1 },
      { label: '{U} Azul', objects: [], players: [], max: 1, suggested: 1 },
    ],
  }
  const zerada = [0, 0, 0]
  assert.equal(motivoDaDivisao(mana, zerada), 'falta distribuir 3')
  assert.deepEqual(tudoNoAlvo(mana, zerada, 1), [0, 1, 0], 'teto 1 por cor')
  assert.equal(motivoDaDivisao(mana, [2, 1, 0]), '{R} Vermelho recebe no máximo 1')
  assert.equal(motivoDaDivisao(mana, [1, 1, 1]), null)
})

test('dividir: bordas — total que passou, lista que não bate, padrão fora da faixa', () => {
  assert.equal(motivoDaDivisao(ARC, [3, 3]), 'passou 3 do total')
  assert.equal(motivoDaDivisao(ARC, [3]), 'a divisão não bate com os alvos')
  assert.equal(motivoDaDivisao(ARC, [0, 3]), 'cada alvo recebe pelo menos 1')
  // A ponte nunca manda, mas um suggested fora de [min, max] é preso na faixa.
  const torto: PedidoDeDivisao = { ...ARC, targets: ARC.targets.map((a) => ({ ...a, suggested: 99 })) }
  assert.deepEqual(divisaoInicial(torto), [3, 3])
})

test('dividir: lê a fixture do contrato', () => {
  const c = fixture('quadro-ask-dividir.json')
  assert.ok(c.divide)
  assert.equal(c.kind, 'divide')
  assert.deepEqual(divisaoInicial(c.divide), [2, 1])
})

// ---------------------------------------------------------------------------

const PONDER: PedidoDeOrdem = {
  mode: 'sequence',
  items: [
    { label: 'Grizzly Bears', objects: [41], card: null },
    { label: 'Island', objects: [42], card: null },
    { label: 'Ponder', objects: [43], card: null },
  ],
  firstLabel: 'Mais perto do topo',
  topLabel: null,
  bottomLabel: null,
  bottomOrdered: false,
}

test('ordenar: a padrão é a do motor; subir e descer trocam vizinhos', () => {
  let o = ordemInicial(PONDER)
  assert.deepEqual(respostaDaOrdem(o), { top: [0, 1, 2], bottom: [] })
  assert.equal(ordemMudou(PONDER, o), false)
  o = moverUmaCasa(o, { grupo: 'topo', pos: 2 }, -1, false)
  assert.deepEqual(o.topo, [0, 2, 1])
  o = moverUmaCasa(o, { grupo: 'topo', pos: 1 }, -1, false)
  assert.deepEqual(o.topo, [2, 0, 1])
  assert.equal(ordemMudou(PONDER, o), true)
  // Nas pontas, sem fundo, fica onde está.
  assert.deepEqual(moverUmaCasa(o, { grupo: 'topo', pos: 0 }, -1, false), o)
  assert.deepEqual(moverUmaCasa(o, { grupo: 'topo', pos: 2 }, 1, false), o)
  assert.deepEqual(ondeEsta(o, 2), { grupo: 'topo', pos: 0 })
})

test('ordenar: arrastar e soltar põe na posição de destino', () => {
  const o = ordemInicial(PONDER)
  assert.deepEqual(moverPara(o, { grupo: 'topo', pos: 0 }, { grupo: 'topo', pos: 2 }, false).topo, [1, 2, 0])
  assert.deepEqual(moverPara(o, { grupo: 'topo', pos: 2 }, { grupo: 'topo', pos: 0 }, false).topo, [2, 0, 1])
  // Sem fundo, soltar "no fundo" fica em cima; posição fora da faixa encosta no fim.
  assert.deepEqual(moverPara(o, { grupo: 'topo', pos: 0 }, { grupo: 'fundo', pos: 0 }, false), { topo: [1, 2, 0], fundo: [] })
  assert.deepEqual(moverPara(o, { grupo: 'topo', pos: 0 }, { grupo: 'topo', pos: 99 }, false).topo, [1, 2, 0])
  // Posição de origem que não existe: nada muda.
  assert.deepEqual(moverPara(o, { grupo: 'fundo', pos: 0 }, { grupo: 'topo', pos: 0 }, false), o)
})

test('vidência: topo/fundo por carta, e a borda entre os grupos troca de grupo', () => {
  const c = fixture('quadro-ask-videncia.json')
  assert.ok(c.order)
  assert.equal(c.order.mode, 'topBottom')
  let o = ordemInicial(c.order)
  o = trocarDeGrupo(o, { grupo: 'topo', pos: 0 })
  assert.deepEqual(respostaDaOrdem(o), { top: [1], bottom: [0] })
  assert.deepEqual(posicoes(o), [
    { grupo: 'topo', pos: 0 },
    { grupo: 'fundo', pos: 0 },
  ])
  // Subir do primeiro do fundo volta ao fim do topo; descer do último do topo vai ao fundo.
  const devolta = moverUmaCasa(o, { grupo: 'fundo', pos: 0 }, -1, true)
  assert.deepEqual(respostaDaOrdem(devolta), { top: [1, 0], bottom: [] })
  const desceu = moverUmaCasa(devolta, { grupo: 'topo', pos: 1 }, 1, true)
  assert.deepEqual(respostaDaOrdem(desceu), { top: [1], bottom: [0] })
  assert.deepEqual(trocarDeGrupo(desceu, { grupo: 'fundo', pos: 0 }), { topo: [1, 0], fundo: [] })
  // A carta do item vem inteira, com a arte.
  assert.equal(c.order.items[1].card?.artKey, 'Ponder')
})

// ---------------------------------------------------------------------------

test('pagar: os índices do detalhe viram os botões certos, fontes de mesmo nome juntas', () => {
  const c = fixture('quadro-ask-pagar-manual.json')
  assert.ok(c.mana)
  const p = painelDePagamento(c, c.mana)
  assert.equal(p.falta, '{2}{R}')
  assert.equal(p.auto?.label, 'Pagar automaticamente')
  assert.equal(p.cancelar?.label, 'Cancelar')
  assert.deepEqual(
    p.fontes.map((g) => [g.nome, g.opcoes.map((o) => o.objects[0])]),
    [
      ['Mountain', [11, 12]],
      ['Island', [13]],
    ],
  )
  assert.deepEqual(p.pool.map((o) => o.label), ['Usar {R} do pool'])
  assert.equal(p.vida, null)
  // Lista: uma linha por nome de fonte (paga com a primeira), depois a mana flutuando.
  assert.deepEqual(opcoesDaListaDoPagamento(p).map((o) => o.index), [1, 3, 4])
})

test('pagar: índice que não existe nas opções some, sem quebrar', () => {
  const c = fixture('quadro-ask-pagar-manual.json')
  const p = painelDePagamento(c, { remaining: '{R}', auto: 40, cancel: null, sources: [1, 99], pool: [98], life: 97 })
  assert.equal(p.auto, null)
  assert.equal(p.cancelar, null)
  assert.equal(p.fontes.length, 1)
  assert.deepEqual(p.pool, [])
  assert.equal(p.vida, null)
})
