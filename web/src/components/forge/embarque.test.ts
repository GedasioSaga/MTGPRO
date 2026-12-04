import assert from 'node:assert/strict'
import { test } from 'node:test'

import { embarque } from './embarque.ts'
import type { Embarque } from './embarque.ts'

// Achado CARREGANDO-FORGE: do clique em "Iniciar mesa de 4" à primeira
// pergunta passam ~17 s no app instalado (log de 03/12/2026: "motor do Forge
// pronto ... init_ms=14103" e "primeira pergunta ... ms=3039"). O servidor sobe
// uma JVM nova por mesa (`forge/mesa.rs::run_partida_com_config`) e só manda o
// `init` depois dela. Esse tempo todo a tela de embarque dizia "Distribuindo as
// mãos de abertura", sem explicar a espera: parecia travada.

function degrauDaVez(tela: Embarque): string | null {
  const agora = tela.degraus.find((degrau) => degrau.estado === 'agora')
  return agora === undefined ? null : agora.rotulo
}

test('Forge com o canal aberto: a vez é de carregar o Forge, não de distribuir as mãos', () => {
  const tela = embarque({ connection: 'live', motor: 'forge', offline: false })
  assert.equal(tela.titulo, 'Carregando o Forge…')
  assert.match(degrauDaVez(tela) ?? '', /Forge/)
  assert.doesNotMatch(degrauDaVez(tela) ?? '', /mãos/)
})

test('Forge: o aviso diz quanto a mesa demora e por quê', () => {
  const tela = embarque({ connection: 'live', motor: 'forge', offline: false })
  assert.notEqual(tela.aviso, null)
  assert.match(tela.aviso ?? '', /15 segundos/)
})

test('Forge ainda conectando: o canal é a vez, e o aviso já prepara a espera', () => {
  const tela = embarque({ connection: 'connecting', motor: 'forge', offline: false })
  assert.equal(degrauDaVez(tela), 'Abrindo canal com o motor')
  assert.notEqual(tela.aviso, null)
})

test('motor do MTGPRO: título, degraus e silêncio de antes', () => {
  const tela = embarque({ connection: 'live', motor: 'mtgpro', offline: false })
  assert.equal(tela.titulo, 'Preparando o duelo')
  assert.equal(degrauDaVez(tela), 'Distribuindo as mãos de abertura')
  assert.equal(tela.aviso, null)
})

test('servidor fora do ar com o Forge pedido: quem assume é a demo, não o Forge', () => {
  const tela = embarque({ connection: 'live', motor: 'forge', offline: true })
  assert.equal(tela.titulo, 'Preparando o duelo')
  assert.equal(tela.aviso, null)
})

test('sem mesa pedida (motor ausente): o texto genérico, sem aviso', () => {
  const tela = embarque({ connection: 'connecting', motor: null, offline: false })
  assert.equal(tela.titulo, 'Preparando o duelo')
  assert.equal(degrauDaVez(tela), 'Abrindo canal com o motor')
  assert.equal(tela.aviso, null)
})

test('cada degrau acende uma vez: um "agora" no máximo, nunca "feito" depois dele', () => {
  for (const motor of ['forge', 'mtgpro'] as const) {
    for (const connection of ['connecting', 'live'] as const) {
      const estados = embarque({ connection, motor, offline: false }).degraus.map((d) => d.estado)
      assert.equal(estados.filter((e) => e === 'agora').length, 1, `${motor}/${connection}`)
      assert.ok(estados.indexOf('feito') < 0 || estados.lastIndexOf('feito') < estados.indexOf('agora'), `${motor}/${connection}`)
    }
  }
})
