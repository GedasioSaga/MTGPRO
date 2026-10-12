import assert from 'node:assert/strict'
import { test } from 'node:test'

import {
  abrir,
  alvosCandidatos,
  botoesDaPerguntaDeAlvo,
  cartasAcesas,
  escolher,
  estaAceso,
  modoAlvoDaPergunta,
  opcoesComoFonte,
} from './modoAlvo.ts'
import type { ModoAlvo } from './modoAlvo.ts'
import type { ChoiceFrame, ChoiceOption } from '../../../types/protocol.ts'

/** Uma opção como o servidor manda: fonte primeiro em `objects`, alvos depois. */
function opcao(
  index: number,
  label: string,
  objects: number[],
  players: number[] = [],
): ChoiceOption {
  return { index, label, objects, players }
}

const BOLT = 100

test('quatro alvos possiveis viram quatro alvos acesos, nao quatro linhas de texto', () => {
  // O caso exato do defeito 7: Lightning Bolt mirando duas criaturas e dois
  // jogadores. Antes, isso chegava como quatro botões de texto quase iguais.
  const opcoes = [
    opcao(1, 'Conjurar Lightning Bolt em Goblin Piker', [BOLT, 200]),
    opcao(2, 'Conjurar Lightning Bolt em Furnace Whelp', [BOLT, 201]),
    opcao(3, 'Conjurar Lightning Bolt em jogador 2', [BOLT], [1]),
    opcao(4, 'Conjurar Lightning Bolt em jogador 3', [BOLT], [2]),
  ]
  const efeito = abrir(BOLT, opcoes)
  assert.equal(efeito.tipo, 'segue')
  if (efeito.tipo !== 'segue') return

  const acesos = alvosCandidatos(efeito.modo)
  assert.deepEqual(
    [...acesos].sort((a, b) => a.tipo.localeCompare(b.tipo) || a.id - b.id),
    [
      { tipo: 'carta', id: 200 },
      { tipo: 'carta', id: 201 },
      { tipo: 'jogador', id: 1 },
      { tipo: 'jogador', id: 2 },
    ],
  )
  // A própria Bolt não é alvo de si mesma.
  assert.equal(estaAceso(efeito.modo, { tipo: 'carta', id: BOLT }), false)
})

test('clicar num alvo responde com o index daquela opcao', () => {
  const opcoes = [
    opcao(1, 'em Goblin Piker', [BOLT, 200]),
    opcao(2, 'em Furnace Whelp', [BOLT, 201]),
    opcao(3, 'em jogador 2', [BOLT], [1]),
  ]
  const aberto = abrir(BOLT, opcoes)
  assert.equal(aberto.tipo, 'segue')
  if (aberto.tipo !== 'segue') return

  const fim = escolher(aberto.modo, { tipo: 'carta', id: 201 })
  assert.deepEqual(fim, { tipo: 'responde', index: 2 })
})

test('alvo de JOGADOR responde igual — era o que nao existia no protocolo', () => {
  const opcoes = [
    opcao(1, 'em Goblin Piker', [BOLT, 200]),
    opcao(7, 'em jogador 3', [BOLT], [2]),
  ]
  const aberto = abrir(BOLT, opcoes)
  assert.equal(aberto.tipo, 'segue')
  if (aberto.tipo !== 'segue') return

  const fim = escolher(aberto.modo, { tipo: 'jogador', id: 2 })
  assert.deepEqual(fim, { tipo: 'responde', index: 7 })
})

test('clique em alvo ilegal e ignorado, nao quebra nem cancela', () => {
  const opcoes = [opcao(1, 'em A', [BOLT, 200]), opcao(2, 'em B', [BOLT, 201])]
  const aberto = abrir(BOLT, opcoes)
  assert.equal(aberto.tipo, 'segue')
  if (aberto.tipo !== 'segue') return

  // 999 não é alvo de opção nenhuma.
  const depois = escolher(aberto.modo, { tipo: 'carta', id: 999 })
  assert.equal(depois.tipo, 'segue')
  if (depois.tipo !== 'segue') return
  assert.deepEqual(depois.modo.escolhidos, [], 'nada foi escolhido')
})

test('opcao unica responde na hora, sem fazer o jogador clicar duas vezes', () => {
  const efeito = abrir(BOLT, [opcao(5, 'em A', [BOLT, 200])])
  assert.deepEqual(efeito, { tipo: 'responde', index: 5 })
})

test('carta que nao participa de opcao nenhuma cancela', () => {
  assert.deepEqual(abrir(BOLT, []), { tipo: 'cancela' })
})

test('magica de dois alvos acumula: o primeiro clique filtra, o segundo responde', () => {
  // Uma mágica que mira DOIS alvos distintos. O motor enumera as combinações.
  const FORK = 300
  const opcoes = [
    opcao(1, 'em A e B', [FORK, 200, 201]),
    opcao(2, 'em A e C', [FORK, 200, 202]),
    opcao(3, 'em B e C', [FORK, 201, 202]),
  ]
  const aberto = abrir(FORK, opcoes)
  assert.equal(aberto.tipo, 'segue')
  if (aberto.tipo !== 'segue') return
  assert.equal(alvosCandidatos(aberto.modo).length, 3, 'A, B e C acesos')

  // Escolhe A: sobram as opções 1 e 2, e os alvos B e C.
  const meio = escolher(aberto.modo, { tipo: 'carta', id: 200 })
  assert.equal(meio.tipo, 'segue')
  if (meio.tipo !== 'segue') return
  assert.deepEqual(
    [...alvosCandidatos(meio.modo)].map((a) => a.id).sort(),
    [201, 202],
    'A saiu da lista por já estar escolhido',
  )

  // Escolhe C: só a opção 2 contém A e C.
  const fim = escolher(meio.modo, { tipo: 'carta', id: 202 })
  assert.deepEqual(fim, { tipo: 'responde', index: 2 })
})

test('opcoesComoFonte ignora as opcoes em que a carta e ALVO de outra coisa', () => {
  const PIKER = 200
  const opcoes = [
    // A Bolt mirando o Piker: aqui o Piker é ALVO, não fonte.
    opcao(1, 'Bolt em Piker', [BOLT, PIKER]),
    // O Piker ativando uma habilidade dele: aqui ele é fonte.
    opcao(2, 'Ativar Piker', [PIKER]),
  ]
  const doPiker = opcoesComoFonte(PIKER, opcoes)
  assert.deepEqual(doPiker.map((o) => o.index), [2])

  const daBolt = opcoesComoFonte(BOLT, opcoes)
  assert.deepEqual(daBolt.map((o) => o.index), [1])
})

test('varias opcoes sem alvo distinguivel entram em modo sem candidato', () => {
  // Dois caminhos de conjurar a mesma carta (normal e flashback), sem alvo.
  // O modo de alvo não resolve isto — quem resolve é o menuzinho de desempate,
  // e o teste tranca que a máquina não finge ter alvo para acender.
  const opcoes = [opcao(1, 'Conjurar X', [BOLT]), opcao(2, 'Conjurar X por flashback', [BOLT])]
  const efeito = abrir(BOLT, opcoes)
  assert.equal(efeito.tipo, 'segue')
  if (efeito.tipo !== 'segue') return
  assert.deepEqual(alvosCandidatos(efeito.modo), [])
})

test('estaAceso com modo nulo e falso, e nao explode', () => {
  const nada: ModoAlvo | null = null
  assert.equal(estaAceso(nada, { tipo: 'carta', id: 1 }), false)
})

/**
 * Habilidade sem alvo, numa carta que TAMBEM tem habilidade com alvo.
 *
 * Achado JOGANDO em 30/08/2026, turno 13 de um Commander: Ezuri com
 * "{G}: regenera outro Elfo" (pede alvo) e "{2}{G}{G}{G}: Elfos ganham +3/+3 e
 * atropelar" (nao pede). O clique na carta abria o modo de alvo, e o modo so
 * aceita clique em candidato — a opcao sem alvo nao produz candidato nenhum,
 * porque `alvosDaOpcao` filtra a fonte fora. O overrun ficava injogavel.
 */
test('clique na fonte escolhe a habilidade que nao pede alvo', () => {
  const EZURI = 198
  const regeneraA = opcao(25, 'Ativar Ezuri (habilidade 1) em Fyndhorn', [EZURI, 4])
  const regeneraB = opcao(26, 'Ativar Ezuri (habilidade 1) em Elder Druid', [EZURI, 48])
  const overrun = opcao(27, 'Ativar Ezuri (habilidade 2)', [EZURI])

  const inicio = abrir(EZURI, [regeneraA, regeneraB, overrun])
  assert.equal(inicio.tipo, 'segue', 'ha escolha a fazer: o modo abre')
  if (inicio.tipo !== 'segue') return

  const efeito = escolher(inicio.modo, { tipo: 'carta', id: EZURI })
  assert.equal(efeito.tipo, 'responde', 'clicar na propria fonte resolve')
  if (efeito.tipo !== 'responde') return
  assert.equal(efeito.index, 27, 'e resolve na habilidade SEM alvo')
})

test('com alvo escolhido, a fonte nao rouba a decisao', () => {
  // Clicar num alvo legal continua escolhendo a opcao COM alvo.
  const EZURI = 198
  const regenera = opcao(25, 'Ativar Ezuri (habilidade 1) em Fyndhorn', [EZURI, 4])
  const overrun = opcao(27, 'Ativar Ezuri (habilidade 2)', [EZURI])

  const inicio = abrir(EZURI, [regenera, overrun])
  if (inicio.tipo !== 'segue') throw new Error('o modo tinha que abrir')

  const efeito = escolher(inicio.modo, { tipo: 'carta', id: 4 })
  assert.equal(efeito.tipo, 'responde')
  if (efeito.tipo !== 'responde') return
  assert.equal(efeito.index, 25, 'clicar no alvo escolhe a habilidade com alvo')
})

/**
 * O gesto de clicar na fonte existia (`escolher`), mas a carta-fonte não
 * acendia nem ficava clicável: a mesa só acende o que está no mapa de cartas,
 * e o mapa tinha só os alvos. Achado da revisão R2 (`ForgeMatch.tsx:921`).
 */
test('a fonte acende no modo de alvo quando tem habilidade sem alvo', () => {
  const EZURI = 198
  const regenera = opcao(25, 'Ativar Ezuri (habilidade 1) em Fyndhorn', [EZURI, 4])
  const overrun = opcao(27, 'Ativar Ezuri (habilidade 2)', [EZURI])
  const inicio = abrir(EZURI, [regenera, overrun])
  if (inicio.tipo !== 'segue') throw new Error('o modo tinha que abrir')

  const acesas = cartasAcesas(inicio.modo)
  assert.deepEqual([...acesas.keys()].sort((a, b) => a - b), [4, EZURI])
  // Na fonte, a opção é a SEM alvo: é o rótulo dela que a dica de hover mostra.
  assert.deepEqual(acesas.get(EZURI)?.map((o) => o.index), [27])
})

test('sem habilidade sem alvo, a fonte continua apagada no modo', () => {
  const RAIO = 11
  const inicio = abrir(RAIO, [opcao(1, 'Raio em A', [RAIO, 4]), opcao(2, 'Raio em B', [RAIO, 48])])
  if (inicio.tipo !== 'segue') throw new Error('o modo tinha que abrir')
  assert.deepEqual([...cartasAcesas(inicio.modo).keys()].sort((a, b) => a - b), [4, 48])
})

test('alvo jogador nao entra no mapa de cartas (o avatar tem o dele)', () => {
  const inicio = abrir(BOLT, [opcao(1, 'em A', [BOLT, 200]), opcao(2, 'em jogador 2', [BOLT], [1])])
  if (inicio.tipo !== 'segue') throw new Error('o modo tinha que abrir')
  assert.deepEqual([...cartasAcesas(inicio.modo).keys()], [200])
})

test('sem opcao sem alvo, clicar na fonte continua sendo ignorado', () => {
  // A fonte nao e alvo legal de si mesma aqui — o clique nao pode responder.
  const RAIO = 11
  const a = opcao(1, 'Raio em Fyndhorn', [RAIO, 4])
  const b = opcao(2, 'Raio em Elder Druid', [RAIO, 48])

  const inicio = abrir(RAIO, [a, b])
  if (inicio.tipo !== 'segue') throw new Error('o modo tinha que abrir')

  const efeito = escolher(inicio.modo, { tipo: 'carta', id: RAIO })
  assert.equal(efeito.tipo, 'segue', 'clique em carta que nao e alvo e ignorado')
})

// ---------------------------------------------------------------------------
// Pergunta de alvo do motor do Forge (defeito 2, jogando em 12/10/2026): o
// alvo e uma pergunta propria, depois de conjurar. Antes, "Alvo: voce" virava
// o botao grande e o Enter causava dano em voce.
// ---------------------------------------------------------------------------

const SHOCK = 24

/** A pergunta de alvo como a ponte manda (`quadro-ask-alvos.json`). */
function perguntaDeAlvo(kind: string | null = 'targets'): ChoiceFrame {
  return {
    type: 'choice',
    seq: 7,
    player: 0,
    prompt: 'Escolha qualquer alvo para Shock',
    // `null` = sem o campo, como o motor MTGPRO manda.
    ...(kind === null ? {} : { kind }),
    timeoutMs: 600_000,
    options: [
      opcao(0, 'Alvo: Você', [SHOCK], [0]),
      opcao(1, 'Alvo: Forge IA', [SHOCK], [1]),
      opcao(2, 'Alvo: Llanowar Elves', [SHOCK, 81]),
      opcao(3, 'Cancelar', []),
    ],
  }
}

test('pergunta de alvo do Forge abre o modo sozinha, com os alvos acesos', () => {
  const modo = modoAlvoDaPergunta(perguntaDeAlvo())
  assert.ok(modo !== null, 'o modo abre sem clique na magica')
  assert.equal(modo.fonte, SHOCK)
  assert.equal(modo.opcoes.length, 3, 'o Cancelar nao e alvo')
  assert.deepEqual(
    [...alvosCandidatos(modo)].sort((a, b) => a.tipo.localeCompare(b.tipo) || a.id - b.id),
    [
      { tipo: 'carta', id: 81 },
      { tipo: 'jogador', id: 0 },
      { tipo: 'jogador', id: 1 },
    ],
  )
  // O clique no oponente responde o indice dele — nunca o da primeira opcao.
  const efeito = escolher(modo, { tipo: 'jogador', id: 1 })
  assert.deepEqual(efeito, { tipo: 'responde', index: 1 })
})

test('sem o kind de alvo, ou sem alvo para acender, nada abre sozinho', () => {
  // Motor MTGPRO: o alvo vem dentro de "Conjurar X em Y" e o modo abre no clique.
  assert.equal(modoAlvoDaPergunta(perguntaDeAlvo(null)), null)
  assert.equal(modoAlvoDaPergunta(perguntaDeAlvo('priority')), null)
  assert.equal(modoAlvoDaPergunta(null), null)
  // Borda: pergunta de alvo so com botoes (nenhuma opcao toca carta).
  const soBotoes: ChoiceFrame = { ...perguntaDeAlvo(), options: [opcao(0, 'Cancelar', [])] }
  assert.equal(modoAlvoDaPergunta(soBotoes), null)
  // Formato antigo da ponte (alvo sem a fonte): medido jogando com o jar antigo,
  // o primeiro alvo virava "fonte" e o modo abria errado. Agora nao abre.
  const antigo: ChoiceFrame = {
    ...perguntaDeAlvo(),
    options: [opcao(0, 'Alvo: Raging Goblin', [41]), opcao(1, 'Alvo: Gray Ogre', [48]), opcao(2, 'Alvo: Voce', [], [0]), opcao(3, 'Cancelar', [])],
  }
  assert.equal(modoAlvoDaPergunta(antigo), null)
})

test('botoes da pergunta de alvo: o Cancelar sai, o Concluir confirma', () => {
  assert.deepEqual(botoesDaPerguntaDeAlvo(perguntaDeAlvo()), { confirmar: null, cancelar: opcao(3, 'Cancelar', []) })
  const comConcluir: ChoiceFrame = {
    ...perguntaDeAlvo(),
    options: [opcao(0, 'Remover alvo: Llanowar Elves', [SHOCK, 81]), opcao(1, 'Concluir', []), opcao(2, 'Cancelar', [])],
  }
  const b = botoesDaPerguntaDeAlvo(comConcluir)
  assert.equal(b.confirmar?.index, 1)
  assert.equal(b.cancelar?.index, 2)
  // Borda: so o Concluir, e pergunta que nao e de alvo.
  const soConcluir: ChoiceFrame = { ...perguntaDeAlvo(), options: [opcao(0, 'Alvo: X', [SHOCK, 5]), opcao(1, 'Concluir', [])] }
  assert.deepEqual(botoesDaPerguntaDeAlvo(soConcluir), { confirmar: opcao(1, 'Concluir', []), cancelar: null })
  assert.deepEqual(botoesDaPerguntaDeAlvo(perguntaDeAlvo('priority')), { confirmar: null, cancelar: null })
})
