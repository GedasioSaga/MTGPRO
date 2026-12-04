import assert from 'node:assert/strict'
import { test } from 'node:test'

import {
  abrirAtaque,
  abrirBloqueio,
  acaoDeCliqueAtaque,
  acaoDeCliqueBloqueio,
  atacantesRelevantes,
  clicarAtaque,
  clicarAtaqueEmPilha,
  clicarBloqueio,
  defensoresEscolhidos,
  defensoresLegais,
  estadoDoDefensor,
  estaAcesoAtaque,
  estaAcesoBloqueio,
  paresAtaque,
  paresBloqueio,
} from './modoCombate.ts'
import type { Alvo } from './modoAlvo.ts'

const carta = (id: number): Alvo => ({ tipo: 'carta', id })
const jogador = (id: number): Alvo => ({ tipo: 'jogador', id })

// ---------------------------------------------------------------------------
// defensoresLegais / atacantesRelevantes — espelho de attack_targets /
// blockable_attackers
// ---------------------------------------------------------------------------

test('defensoresLegais exclui o proprio atacante e quem ja perdeu, inclui planeswalker alheio', () => {
  const jogadores = [
    { id: 0, hasLost: false }, // o atacante
    { id: 1, hasLost: false },
    { id: 2, hasLost: true }, // ja perdeu, nao e defensor
  ]
  const planeswalkers = [
    { id: 500, controller: 1 }, // alheio: entra
    { id: 501, controller: 0 }, // do proprio atacante: nao entra
  ]
  const defensores = defensoresLegais(0, jogadores, planeswalkers)
  assert.deepEqual(defensores, [{ Player: 1 }, { Planeswalker: 500 }])
})

test('atacantesRelevantes so devolve quem mira este jogador, direto ou via planeswalker dele', () => {
  const permanentes = [{ id: 900, controller: 2 }] // um planeswalker do jogador 2
  const atacantes = [
    { id: 10, atacando: { Player: 1 } }, // mira jogador 1
    { id: 11, atacando: { Player: 2 } }, // mira jogador 2 direto
    { id: 12, atacando: { Planeswalker: 900 } }, // mira planeswalker do jogador 2
  ]
  assert.deepEqual(atacantesRelevantes(2, atacantes, permanentes), [11, 12])
  assert.deepEqual(atacantesRelevantes(1, atacantes, permanentes), [10])
})

// ---------------------------------------------------------------------------
// Ataque
// ---------------------------------------------------------------------------

test('abrirAtaque comeca com o primeiro defensor ja corrente', () => {
  const modo = abrirAtaque(0, [100], [{ Player: 1 }, { Player: 2 }])
  assert.deepEqual(modo.defensorCorrente, { Player: 1 })
  assert.deepEqual(modo.plano, [])
})

test('duas criaturas atacando dois defensores DIFERENTES — o caso que a enumeracao do motor nao cobre', () => {
  // O defeito reportado: tres oponentes (aqui, dois bastam para provar o
  // ponto), cada criatura mirando um defensor diferente por escolha do
  // jogador — combinacao que attack_options normalmente nao amostra.
  let modo = abrirAtaque(0, [100, 101], [{ Player: 1 }, { Player: 2 }])
  assert.deepEqual(modo.defensorCorrente, { Player: 1 }, 'primeiro defensor ja e corrente')

  modo = clicarAtaque(modo, carta(100)) // ataca o defensor corrente (jogador 1)
  assert.deepEqual(modo.plano, [[100, { Player: 1 }]])

  modo = clicarAtaque(modo, jogador(2)) // troca o defensor corrente
  assert.deepEqual(modo.defensorCorrente, { Player: 2 })

  modo = clicarAtaque(modo, carta(101)) // ataca o novo defensor corrente
  assert.deepEqual(paresAtaque(modo), [
    [100, { Player: 1 }],
    [101, { Player: 2 }],
  ])
})

test('clicar de novo na mesma criatura, atacando o defensor corrente, desfaz', () => {
  let modo = abrirAtaque(0, [100], [{ Player: 1 }])
  modo = clicarAtaque(modo, carta(100))
  assert.equal(modo.plano.length, 1)

  modo = clicarAtaque(modo, carta(100))
  assert.deepEqual(modo.plano, [], 'segundo clique na mesma criatura desfez o ataque')
})

test('clicar numa criatura que ataca OUTRO defensor reatribui para o corrente, nao desfaz', () => {
  // CR 508.1a: uma criatura ataca um defensor por vez. Mudar de defensor
  // corrente e clicar de novo na mesma criatura reatribui, como
  // `InputAttack.declareAttacker` (removeFromCombat + addAttacker).
  let modo = abrirAtaque(0, [100], [{ Player: 1 }, { Player: 2 }])
  modo = clicarAtaque(modo, carta(100)) // ataca jogador 1
  modo = clicarAtaque(modo, jogador(2)) // troca o corrente para jogador 2
  modo = clicarAtaque(modo, carta(100)) // clique de novo, mas o corrente mudou

  assert.deepEqual(modo.plano, [[100, { Player: 2 }]], 'reatribuido, nao duplicado nem desfeito')
})

test('criatura inelegivel para atacar e ignorada', () => {
  const modo = abrirAtaque(0, [100], [{ Player: 1 }])
  const depois = clicarAtaque(modo, carta(999)) // 999 nao esta em criaturasElegiveis
  assert.deepEqual(depois.plano, [])
  assert.equal(depois, modo, 'clique ignorado nao produz novo estado')
})

test('sem defensor corrente, clique em criatura elegivel nao faz nada', () => {
  const modo = abrirAtaque(0, [100], []) // nenhum defensor legal
  assert.equal(modo.defensorCorrente, null)
  const depois = clicarAtaque(modo, carta(100))
  assert.deepEqual(depois.plano, [])
})

test('acaoDeCliqueAtaque e estaAcesoAtaque concordam com o que clicarAtaque faz', () => {
  let modo = abrirAtaque(0, [100, 101], [{ Player: 1 }, { Player: 2 }])

  assert.deepEqual(acaoDeCliqueAtaque(modo, jogador(2)), { tipo: 'escolheDefensor' })
  assert.deepEqual(acaoDeCliqueAtaque(modo, carta(100)), { tipo: 'atribui' })
  assert.deepEqual(acaoDeCliqueAtaque(modo, carta(999)), { tipo: 'nenhuma' })
  assert.equal(estaAcesoAtaque(modo, carta(999)), false)
  assert.equal(estaAcesoAtaque(modo, carta(100)), true)
  assert.equal(estaAcesoAtaque(null, carta(100)), false, 'modo nulo nunca acende')

  modo = clicarAtaque(modo, carta(100))
  assert.deepEqual(acaoDeCliqueAtaque(modo, carta(100)), { tipo: 'desfaz' })
})

// ---------------------------------------------------------------------------
// estadoDoDefensor — o que o retrato (ou o planeswalker) mostra no ataque
// ---------------------------------------------------------------------------

test('o defensor que recebe o atacante sai do verde de atacavel', () => {
  // O relato (04/12/2026): dois retratos com o MESMO contorno verde de "pode
  // atacar", e o escolhido nao se distinguia — so a seta laranja dizia quem.
  let modo = abrirAtaque(0, [100, 101], [{ Player: 1 }, { Player: 2 }])
  modo = clicarAtaque(modo, jogador(2))
  modo = clicarAtaque(modo, carta(100))

  assert.deepEqual(estadoDoDefensor(modo, jogador(2)), { tipo: 'escolhido', atacantes: 1, corrente: true })
  assert.deepEqual(estadoDoDefensor(modo, jogador(1)), { tipo: 'atacavel' })
})

test('clicar no retrato ja o destaca, antes de qualquer criatura ir nele', () => {
  // "Quando eu seleciono alguem para atacar deveria ficar de outra cor": o
  // clique no retrato troca o defensor corrente, e isso precisa aparecer na
  // hora, nao so depois da primeira criatura.
  let modo = abrirAtaque(0, [100], [{ Player: 1 }, { Player: 2 }])
  assert.deepEqual(estadoDoDefensor(modo, jogador(1)), { tipo: 'escolhido', atacantes: 0, corrente: true }, 'o primeiro ja nasce corrente')
  assert.deepEqual(estadoDoDefensor(modo, jogador(2)), { tipo: 'atacavel' })

  modo = clicarAtaque(modo, jogador(2))
  assert.deepEqual(estadoDoDefensor(modo, jogador(2)), { tipo: 'escolhido', atacantes: 0, corrente: true })
  assert.deepEqual(estadoDoDefensor(modo, jogador(1)), { tipo: 'atacavel' }, 'o anterior, sem atacante, volta ao verde')
})

test('defensor com atacantes continua escolhido quando o corrente muda, com a contagem certa', () => {
  let modo = abrirAtaque(0, [100, 101, 102], [{ Player: 1 }, { Player: 2 }])
  modo = clicarAtaque(modo, carta(100))
  modo = clicarAtaque(modo, carta(101))
  modo = clicarAtaque(modo, jogador(2))

  assert.deepEqual(estadoDoDefensor(modo, jogador(1)), { tipo: 'escolhido', atacantes: 2, corrente: false })
  assert.deepEqual(estadoDoDefensor(modo, jogador(2)), { tipo: 'escolhido', atacantes: 0, corrente: true })

  // Reatribuir uma criatura tira a contagem de um e poe no outro.
  modo = clicarAtaque(modo, carta(101))
  assert.deepEqual(estadoDoDefensor(modo, jogador(1)), { tipo: 'escolhido', atacantes: 1, corrente: false })
  assert.deepEqual(estadoDoDefensor(modo, jogador(2)), { tipo: 'escolhido', atacantes: 1, corrente: true })

  // Desfazer a ultima criatura de um defensor que nao e o corrente devolve ele ao verde.
  modo = clicarAtaque(modo, jogador(1))
  modo = clicarAtaque(modo, carta(100))
  modo = clicarAtaque(modo, jogador(2))
  assert.deepEqual(estadoDoDefensor(modo, jogador(1)), { tipo: 'atacavel' })
})

test('planeswalker e batalha escolhidos tambem saem do verde', () => {
  let modo = abrirAtaque(0, [100, 101], [{ Player: 1 }, { Planeswalker: 500 }, { Battle: 600 }])
  modo = clicarAtaque(modo, carta(500))
  modo = clicarAtaque(modo, carta(100))
  modo = clicarAtaque(modo, carta(600))
  modo = clicarAtaque(modo, carta(101))

  assert.deepEqual(estadoDoDefensor(modo, carta(500)), { tipo: 'escolhido', atacantes: 1, corrente: false })
  assert.deepEqual(estadoDoDefensor(modo, carta(600)), { tipo: 'escolhido', atacantes: 1, corrente: true })
  assert.deepEqual(estadoDoDefensor(modo, jogador(1)), { tipo: 'atacavel' })
})

test('quem nao e defensor nao acende, e sem modo de ataque nada acende', () => {
  const modo = abrirAtaque(0, [100], [{ Player: 1 }, { Planeswalker: 500 }])
  assert.deepEqual(estadoDoDefensor(modo, jogador(0)), { tipo: 'nenhum' }, 'o proprio atacante')
  assert.deepEqual(estadoDoDefensor(modo, carta(100)), { tipo: 'nenhum' }, 'a criatura atacante')
  assert.deepEqual(estadoDoDefensor(modo, carta(999)), { tipo: 'nenhum' })
  assert.deepEqual(estadoDoDefensor(null, jogador(1)), { tipo: 'nenhum' })
  // Mesmo numero, tipo diferente: o jogador 500 nao e o planeswalker 500.
  assert.deepEqual(estadoDoDefensor(modo, jogador(500)), { tipo: 'nenhum' })
})

test('defensoresEscolhidos separa jogadores de cartas e deixa de fora os so atacaveis', () => {
  let modo = abrirAtaque(0, [100], [{ Player: 1 }, { Player: 2 }, { Planeswalker: 500 }])
  modo = clicarAtaque(modo, carta(500))
  modo = clicarAtaque(modo, carta(100))
  modo = clicarAtaque(modo, jogador(2))

  const { jogadores, cartas } = defensoresEscolhidos(modo)
  assert.deepEqual([...jogadores], [[2, { tipo: 'escolhido', atacantes: 0, corrente: true }]])
  assert.deepEqual([...cartas], [[500, { tipo: 'escolhido', atacantes: 1, corrente: false }]])

  const vazio = defensoresEscolhidos(null)
  assert.equal(vazio.jogadores.size, 0)
  assert.equal(vazio.cartas.size, 0)
})

// ---------------------------------------------------------------------------
// Bloqueio
// ---------------------------------------------------------------------------

test('abrirBloqueio comeca com o primeiro atacante ja corrente', () => {
  const modo = abrirBloqueio(1, [10, 11], [200, 201])
  assert.equal(modo.atacanteCorrente, 10)
  assert.deepEqual(modo.plano, [])
})

test('espalhamento de bloqueio com tres atacantes — o buraco de block_options (K>=3)', () => {
  // Tres atacantes, tres bloqueadores, cada bloqueador num atacante
  // DIFERENTE. `block_options` (combat.rs:695-721) documenta que isto nunca
  // e enumerado a partir de tres atacantes — montar par a par e o unico
  // jeito de o jogador espalhar de verdade.
  let modo = abrirBloqueio(1, [10, 11, 12], [200, 201, 202])
  assert.equal(modo.atacanteCorrente, 10)

  modo = clicarBloqueio(modo, carta(200)) // bloqueia o atacante 10 (corrente)
  modo = clicarBloqueio(modo, carta(11)) // troca o atacante corrente
  modo = clicarBloqueio(modo, carta(201)) // bloqueia o atacante 11
  modo = clicarBloqueio(modo, carta(12)) // troca de novo
  modo = clicarBloqueio(modo, carta(202)) // bloqueia o atacante 12

  assert.deepEqual(paresBloqueio(modo), [
    [200, 10],
    [201, 11],
    [202, 12],
  ])
})

test('bloqueador pode dobrar no mesmo atacante — CR 509.1b nao limita o lado do bloqueio', () => {
  let modo = abrirBloqueio(1, [10], [200, 201])
  modo = clicarBloqueio(modo, carta(200))
  modo = clicarBloqueio(modo, carta(201))
  assert.deepEqual(paresBloqueio(modo), [
    [200, 10],
    [201, 10],
  ])
})

test('clicar de novo no mesmo bloqueador, no atacante corrente, desfaz', () => {
  let modo = abrirBloqueio(1, [10], [200])
  modo = clicarBloqueio(modo, carta(200))
  assert.equal(modo.plano.length, 1)

  modo = clicarBloqueio(modo, carta(200))
  assert.deepEqual(modo.plano, [])
})

test('bloqueador que ja bloqueava OUTRO atacante e reatribuido ao corrente', () => {
  let modo = abrirBloqueio(1, [10, 11], [200])
  modo = clicarBloqueio(modo, carta(200)) // bloqueia 10
  modo = clicarBloqueio(modo, carta(11)) // troca o corrente para 11
  modo = clicarBloqueio(modo, carta(200)) // reatribui

  assert.deepEqual(paresBloqueio(modo), [[200, 11]])
})

test('atacante fora da lista relevante e bloqueador inelegivel sao ignorados', () => {
  const modo = abrirBloqueio(1, [10], [200])
  const depoisAtacante = clicarBloqueio(modo, carta(999))
  assert.equal(depoisAtacante, modo)
  const depoisBloqueador = clicarBloqueio(modo, carta(888))
  assert.equal(depoisBloqueador, modo)
})

test('acaoDeCliqueBloqueio e estaAcesoBloqueio concordam com o que clicarBloqueio faz', () => {
  let modo = abrirBloqueio(1, [10], [200])
  assert.deepEqual(acaoDeCliqueBloqueio(modo, carta(10)), { tipo: 'escolheDefensor' })
  assert.deepEqual(acaoDeCliqueBloqueio(modo, carta(200)), { tipo: 'atribui' })
  assert.deepEqual(acaoDeCliqueBloqueio(modo, carta(999)), { tipo: 'nenhuma' })
  assert.equal(estaAcesoBloqueio(null, carta(200)), false)

  modo = clicarBloqueio(modo, carta(200))
  assert.deepEqual(acaoDeCliqueBloqueio(modo, carta(200)), { tipo: 'desfaz' })
})

test('clique de jogador durante o bloqueio nunca faz nada — so cartas participam', () => {
  const modo = abrirBloqueio(1, [10], [200])
  const depois = clicarBloqueio(modo, jogador(3))
  assert.equal(depois, modo)
})

// ---------------------------------------------------------------------------
// Shift+clique numa pilha de criaturas iguais (pedido do jogador, 11/10/2026):
// tres fichas Goblin empilhadas com "x3" e o clique so alcancava a da frente.
// ---------------------------------------------------------------------------

test('shift na pilha declara todas as criaturas dela contra o defensor corrente', () => {
  const modo = abrirAtaque(0, [100, 101, 102, 200], [{ Player: 1 }])
  const depois = clicarAtaqueEmPilha(modo, 100, [100, 101, 102])
  assert.deepEqual(paresAtaque(depois), [[100, { Player: 1 }], [101, { Player: 1 }], [102, { Player: 1 }]])
})

test('shift na pilha ignora quem nao pode atacar (virada ou enjoada na mesma pilha)', () => {
  const modo = abrirAtaque(0, [100, 102], [{ Player: 1 }])
  const depois = clicarAtaqueEmPilha(modo, 100, [100, 101, 102])
  assert.deepEqual(paresAtaque(depois), [[100, { Player: 1 }], [102, { Player: 1 }]])
})

test('shift de novo na mesma pilha tira todas do ataque', () => {
  let modo = abrirAtaque(0, [100, 101, 102, 200], [{ Player: 1 }])
  modo = clicarAtaque(modo, carta(200))
  modo = clicarAtaqueEmPilha(modo, 100, [100, 101, 102])
  modo = clicarAtaqueEmPilha(modo, 101, [100, 101, 102])
  assert.deepEqual(paresAtaque(modo), [[200, { Player: 1 }]], 'a criatura de fora da pilha continua atacando')
})

test('shift com parte da pilha ja atacando completa a pilha quando a clicada nao ataca', () => {
  let modo = abrirAtaque(0, [100, 101, 102], [{ Player: 1 }])
  modo = clicarAtaque(modo, carta(101))
  modo = clicarAtaqueEmPilha(modo, 100, [100, 101, 102])
  assert.equal(paresAtaque(modo).length, 3)
})

test('shift numa pilha que nao ataca nao faz nada', () => {
  const modo = abrirAtaque(0, [100], [{ Player: 1 }])
  assert.deepEqual(clicarAtaqueEmPilha(modo, 300, [300, 301]), modo)
})
