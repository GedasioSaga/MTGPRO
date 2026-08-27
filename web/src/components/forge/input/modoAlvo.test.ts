import assert from 'node:assert/strict'
import { test } from 'node:test'

import { abrir, alvosCandidatos, escolher, estaAceso, opcoesComoFonte } from './modoAlvo.ts'
import type { ModoAlvo } from './modoAlvo.ts'
import type { ChoiceOption } from '../../../types/protocol.ts'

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
