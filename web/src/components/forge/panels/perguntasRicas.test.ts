import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { test } from 'node:test'

import {
  ajustarDivisao,
  corDoAlvo,
  divisaoInicial,
  ehDivisaoDeMana,
  manaDaDivisao,
  motivosIndisponiveis,
  seloDaIndisponivel,
  textoDoPagamento,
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
  pilhasDaPergunta,
  pedidoDeNumero,
  respostaDoNumero,
  cartaDaConfirmacao,
} from './perguntasRicas.ts'
import type { CardView, ChoiceFrame, PedidoDeDivisao, PedidoDeOrdem } from '../../../types/protocol.ts'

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
  // Sem `unavailable` no frame (o caso de sempre): nenhuma indisponível.
  assert.deepEqual(p.indisponiveis, [])
})

/** Uma pergunta do roteiro do Cascading Cataracts gravado pela ponte, pelo `seq`. */
function doRoteiroCataracts(seq: number): ChoiceFrame {
  const url = new URL('../../../../../tools/forge-ponte/src/test/resources/contrato/roteiro-cataracts-asks.jsonl', import.meta.url)
  for (const linha of readFileSync(url, 'utf8').split('\n')) {
    if (linha.trim() === '') continue
    // `as`: JSON.parse devolve `any`; a linha é um `ask` da ponte, que o
    // `ContratoCataractsTest.java` confere — se a forma mudar, os asserts caem.
    const ask = JSON.parse(linha) as ChoiceFrame
    if (ask.seq === seq) return { ...ask, type: 'choice' }
  }
  throw new Error(`seq ${seq} fora do roteiro`)
}

test('pagar: o Leaden Myr com enjoo vem apagado, com o motivo, e sai do texto', () => {
  const c = doRoteiroCataracts(4)
  assert.ok(c.mana)
  const p = painelDePagamento(c, c.mana)
  assert.deepEqual(p.indisponiveis, [
    { nome: 'Leaden Myr', motivo: 'entrou neste turno (enjoo de invocação) e ainda não pode virar', cartas: [102] },
  ])
  // A fonte indisponível não é linha clicável: a lista é só das que pagam.
  assert.ok(opcoesDaListaDoPagamento(p).every((o) => !o.objects.includes(102)))
  assert.deepEqual([...motivosIndisponiveis(c)], [[102, 'entrou neste turno (enjoo de invocação) e ainda não pode virar']])
  // O motivo tem parêntese dentro: o corte vai até o último.
  assert.equal(textoDoPagamento(c.prompt, c.mana), 'Pagar {4}{G}{G} para Colossal Dreadmaw')
})

test('pagar: indisponíveis de mesmo nome e motivo juntas; sem `unavailable` o texto fica', () => {
  const c = fixture('quadro-ask-pagar-manual.json')
  assert.ok(c.mana)
  const motivo = 'entrou neste turno (enjoo de invocação) e ainda não pode virar'
  const mana = {
    ...c.mana,
    unavailable: [
      { label: 'Leaden Myr', objects: [102], reason: motivo },
      { label: 'Leaden Myr', objects: [103], reason: motivo },
      { label: 'Llanowar Elves', objects: [104], reason: motivo },
    ],
  }
  assert.deepEqual(
    painelDePagamento(c, mana).indisponiveis.map((g) => [g.nome, g.cartas]),
    [
      ['Leaden Myr', [102, 103]],
      ['Llanowar Elves', [104]],
    ],
  )
  assert.equal(textoDoPagamento('Pagar {R} (não paga: X)', c.mana), 'Pagar {R} (não paga: X)')
  assert.equal(motivosIndisponiveis(null).size, 0)
  assert.equal(motivosIndisponiveis(c).size, 0)
  // O selo curto da carta no campo: cabe numa carta de ~50 px.
  assert.equal(seloDaIndisponivel(motivo), 'Enjoo')
  assert.equal(seloDaIndisponivel('está virada'), 'Não paga')
})

const CINCO_CORES: PedidoDeDivisao = {
  total: 5,
  min: 0,
  unit: 'mana',
  source: 95,
  targets: ['{W} Branco', '{U} Azul', '{B} Preto', '{R} Vermelho', '{G} Verde'].map((label, i) => ({
    label,
    objects: [],
    players: [],
    max: 5,
    // A sugestão da ponte: as 5 em Branco.
    suggested: i === 0 ? 5 : 0,
  })),
}

test('dividir mana: começa vazia (não tudo em Branco) e só fecha com as 5', () => {
  const q0 = divisaoInicial(CINCO_CORES)
  assert.deepEqual(q0, [0, 0, 0, 0, 0])
  assert.equal(motivoDaDivisao(CINCO_CORES, q0), 'falta distribuir 5')
  assert.equal(manaDaDivisao(CINCO_CORES, q0), '')
  let q = tudoNoAlvo(CINCO_CORES, q0, 4)
  q = ajustarDivisao(CINCO_CORES, q, 4, -2)
  q = ajustarDivisao(CINCO_CORES, q, 1, 1)
  assert.deepEqual(q, [0, 1, 0, 0, 3])
  assert.equal(motivoDaDivisao(CINCO_CORES, q), 'falta distribuir 1')
  q = tudoNoAlvo(CINCO_CORES, q, 1)
  assert.equal(motivoDaDivisao(CINCO_CORES, q), null)
  assert.equal(manaDaDivisao(CINCO_CORES, q), '{U}{U}{G}{G}{G}')
  // Passar do total não acontece pelo +.
  assert.deepEqual(ajustarDivisao(CINCO_CORES, q, 0, 1), q)
})

test('dividir mana: o rótulo vira símbolo e nome; dano continua no padrão do motor', () => {
  assert.ok(ehDivisaoDeMana(CINCO_CORES))
  assert.deepEqual(corDoAlvo('{G} Verde'), { simbolo: '{G}', nome: 'Verde' })
  assert.deepEqual(corDoAlvo('{C}'), { simbolo: '{C}', nome: '' })
  assert.equal(corDoAlvo('Goblin Guide'), null)
  assert.equal(ehDivisaoDeMana(ARC), false)
  assert.deepEqual(divisaoInicial(ARC), ARC.targets.map((a) => a.suggested))
})

// ---------------------------------------------------------------------------
// Pilhas (Fact or Fiction): `PerguntasRicas.pilhas` na ponte
// ---------------------------------------------------------------------------

function cartaDaPilha(id: number, name: string): CardView {
  return {
    id, name, manaCost: null, manaValue: 0, typeLine: 'Instant', oracleText: null,
    flavorText: null, colors: 0, power: null, toughness: null, basePower: null, baseToughness: null, loyalty: null,
    damage: 0, tapped: false, faceDown: false, summoningSick: false, attacking: null, blocking: [],
    blockedBy: [], counters: [], keywords: [], attachedTo: null, attachments: [], isToken: false,
    controller: 0, owner: 0, zone: 'Library', artKey: null, rarity: null, setCode: null,
    isLegalTarget: false, isActionable: false, isCommander: false, commanderTax: null,
  }
}

const PILHAS: ChoiceFrame = {
  type: 'choice',
  seq: 7,
  player: 0,
  prompt: 'Escolha uma pilha',
  kind: 'piles',
  timeoutMs: 30000,
  options: [
    { index: 0, label: 'Pilha 1 (2 cartas)', objects: [50, 51], players: [] },
    { index: 1, label: 'Pilha 2 (vazia)', objects: [], players: [] },
  ],
  cards: [cartaDaPilha(50, 'Counterspell'), cartaDaPilha(51, 'Brainstorm')],
}

test('pilhas: uma caixa por opção, com as cartas da pergunta e o título sem a contagem', () => {
  const pilhas = pilhasDaPergunta(PILHAS, () => null)
  assert.ok(pilhas !== null)
  assert.deepEqual(
    pilhas.map((p) => ({ titulo: p.titulo, total: p.total, nomes: p.cartas.map((c) => c.name), indice: p.opcao.index })),
    [
      { titulo: 'Pilha 1', total: 2, nomes: ['Counterspell', 'Brainstorm'], indice: 0 },
      { titulo: 'Pilha 2', total: 0, nomes: [], indice: 1 },
    ],
  )
})

test('pilhas: carta do campo (pilhas de permanentes) vem da mesa; virada para baixo conta pelo rótulo', () => {
  const choice: ChoiceFrame = {
    ...PILHAS,
    options: [
      { index: 0, label: 'Pilha 1 (1 carta)', objects: [60], players: [] },
      { index: 1, label: 'Pilha 2 (3 cartas)', objects: [], players: [] },
    ],
    cards: [],
  }
  const pilhas = pilhasDaPergunta(choice, (id) => (id === 60 ? cartaDaPilha(60, 'Sol Ring') : null))
  assert.deepEqual(pilhas?.map((p) => [p.cartas.map((c) => c.name), p.total]), [[['Sol Ring'], 1], [[], 3]])
})

test('pilhas: fora do kind piles não é pilha', () => {
  assert.equal(pilhasDaPergunta({ ...PILHAS, kind: 'pickOne' }, () => null), null)
  assert.equal(pilhasDaPergunta(null, () => null), null)
})

// ---------------------------------------------------------------------------
// Número (X): `PerguntasRicas.numero` na ponte
// ---------------------------------------------------------------------------

const X_LARGO: ChoiceFrame = {
  type: 'choice',
  seq: 9,
  player: 0,
  prompt: 'Escolha X',
  kind: 'number',
  timeoutMs: 30000,
  min: 2,
  max: 252,
  options: Array.from({ length: 21 }, (_, i) => ({ index: i, label: String(2 + i), objects: [], players: [] })),
}

test('número: faixa maior que os botões vira campo, e o índice é valor − mínimo', () => {
  const p = pedidoDeNumero(X_LARGO)
  assert.deepEqual(p, { min: 2, max: 252 })
  assert.deepEqual(respostaDoNumero(X_LARGO, '150'), { indice: 148, motivo: null })
  assert.deepEqual(respostaDoNumero(X_LARGO, '2'), { indice: 0, motivo: null })
})

test('número: fora da faixa, vazio ou quebrado não manda nada e diz por quê', () => {
  assert.equal(respostaDoNumero(X_LARGO, '253').indice, null)
  assert.match(respostaDoNumero(X_LARGO, '253').motivo ?? '', /252/)
  assert.equal(respostaDoNumero(X_LARGO, '1').indice, null)
  assert.equal(respostaDoNumero(X_LARGO, '').indice, null)
  assert.equal(respostaDoNumero(X_LARGO, '3.5').indice, null)
})

test('número: faixa que cabe nos botões, sem faixa ou outro kind não é campo', () => {
  const curta: ChoiceFrame = { ...X_LARGO, max: 22 }
  assert.equal(pedidoDeNumero(curta), null)
  assert.equal(pedidoDeNumero({ ...X_LARGO, min: undefined, max: undefined }), null)
  assert.equal(pedidoDeNumero({ ...X_LARGO, kind: 'pickMany' }), null)
})

// ---------------------------------------------------------------------------
// Confirmação sobre uma carta ("Colocar X no topo do grimório ou no cemitério?")
// ---------------------------------------------------------------------------

const OFERTA = cartaDaPilha(70, "An Offer You Can't Refuse")

const CONFIRMA: ChoiceFrame = {
  type: 'choice',
  seq: 11,
  player: 0,
  prompt: "Colocar An Offer You Can't Refuse no topo do grimório ou no cemitério?",
  kind: 'confirm',
  timeoutMs: 30000,
  options: [
    { index: 0, label: 'Grimório', objects: [], players: [] },
    { index: 1, label: 'Cemitério', objects: [], players: [] },
  ],
  cards: [OFERTA],
}

test('confirmação: a carta única de `cards` é a da pergunta, em qualquer zona', () => {
  assert.equal(cartaDaConfirmacao(CONFIRMA, () => null)?.name, "An Offer You Can't Refuse")
})

test('confirmação: sem `cards`, o mesmo id em todas as opções vem da mesa', () => {
  const choice: ChoiceFrame = {
    ...CONFIRMA,
    cards: undefined,
    options: [
      { index: 0, label: 'Sim', objects: [80], players: [] },
      { index: 1, label: 'Não', objects: [80], players: [] },
    ],
  }
  const sol = cartaDaPilha(80, 'Sol Ring')
  assert.equal(cartaDaConfirmacao(choice, (id) => (id === 80 ? sol : null)), sol)
  // O id que a mesa não conhece não vira carta inventada.
  assert.equal(cartaDaConfirmacao(choice, () => null), null)
})

test('confirmação: sem carta, com ids diferentes ou opção sem objeto não mostra carta', () => {
  assert.equal(cartaDaConfirmacao({ ...CONFIRMA, cards: undefined }, () => OFERTA), null)
  assert.equal(cartaDaConfirmacao({ ...CONFIRMA, cards: [] }, () => OFERTA), null)
  const ids = (a: number[], b: number[]): ChoiceFrame => ({
    ...CONFIRMA,
    cards: undefined,
    options: [
      { index: 0, label: 'Sim', objects: a, players: [] },
      { index: 1, label: 'Não', objects: b, players: [] },
    ],
  })
  assert.equal(cartaDaConfirmacao(ids([80], [81]), () => OFERTA), null)
  assert.equal(cartaDaConfirmacao(ids([80], []), () => OFERTA), null)
  assert.equal(cartaDaConfirmacao(ids([80, 81], [80, 81]), () => OFERTA), null)
  assert.equal(cartaDaConfirmacao({ ...CONFIRMA, cards: undefined, options: [] }, () => OFERTA), null)
})

test('confirmação: fora do kind confirm não mostra carta, mesmo com `cards`', () => {
  assert.equal(cartaDaConfirmacao({ ...CONFIRMA, kind: 'pickOne' }, () => null), null)
  assert.equal(cartaDaConfirmacao({ ...CONFIRMA, kind: undefined }, () => null), null)
  assert.equal(cartaDaConfirmacao(null, () => null), null)
})

test('confirmação: duas cartas em `cards` não vira palpite', () => {
  const duas: ChoiceFrame = { ...CONFIRMA, cards: [OFERTA, cartaDaPilha(71, 'Brainstorm')] }
  assert.equal(cartaDaConfirmacao(duas, () => null), null)
})
