import assert from 'node:assert/strict'
import { test } from 'node:test'

import type { ChoiceOption } from '../../../types/protocol.ts'
import { gatilhoDaZona } from './gatilhoDaZona.ts'

function opcao(index: number, label: string, objects: number[]): ChoiceOption {
  return { index, label, objects }
}

const URTET = 41
const CONJURAR = opcao(3, 'Conjurar Urtet, Remnant of Memnarch', [URTET])
const CONJURAR_SEM_PAGAR = opcao(7, 'Conjurar Urtet, Remnant of Memnarch: sem pagar o custo de mana', [URTET])

test('carta sem opção na janela de zona: só leitura, o clique não faz nada', () => {
  assert.deepEqual(gatilhoDaZona([]), { tipo: 'nada' })
})

test('comandante com uma ação: a carta é o gatilho e responde com o índice dela', () => {
  assert.deepEqual(gatilhoDaZona([CONJURAR]), {
    tipo: 'responde',
    index: 3,
    rotulo: 'Conjurar Urtet, Remnant of Memnarch',
  })
})

test('duas ações da mesma carta: o clique abre o menu de desempate, na ordem da pergunta', () => {
  const gatilho = gatilhoDaZona([CONJURAR, CONJURAR_SEM_PAGAR])
  assert.equal(gatilho.tipo, 'menu')
  assert.ok(gatilho.tipo === 'menu')
  assert.deepEqual(
    gatilho.opcoes.map((o) => o.index),
    [3, 7],
  )
  // O rótulo do gatilho é o mesmo da mão (`Hand.tsx`, `pickTitle`): sem o
  // botão azul embaixo, é ele que diz o que o clique oferece.
  assert.equal(
    gatilho.rotulo,
    'Escolher: Conjurar Urtet, Remnant of Memnarch / Conjurar Urtet, Remnant of Memnarch: sem pagar o custo de mana',
  )
})

test('o cliente nunca escolhe sozinho: com duas ações, nenhuma é respondida direto', () => {
  const gatilho = gatilhoDaZona([CONJURAR_SEM_PAGAR, CONJURAR])
  assert.notEqual(gatilho.tipo, 'responde')
})
