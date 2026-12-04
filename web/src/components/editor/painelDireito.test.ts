import assert from 'node:assert/strict'
import { test } from 'node:test'

import { PAINEL_INICIAL, abaMostrada, opcoesDasAbas, reduzirPainel } from './painelDireito.ts'

test('painel comeca na Analise, recolhido', () => {
  assert.deepEqual(PAINEL_INICIAL, { aba: 'analise', expandido: false })
})

test('escolher aba troca so a aba; expandido continua como estava', () => {
  const expandido = reduzirPainel(PAINEL_INICIAL, { tipo: 'expandir' })
  const naCarta = reduzirPainel(expandido, { tipo: 'aba', aba: 'carta' })
  assert.deepEqual(naCarta, { aba: 'carta', expandido: true })
})

test('expandir alterna; recolher (o Esc) so recolhe', () => {
  const aberto = reduzirPainel(PAINEL_INICIAL, { tipo: 'expandir' })
  assert.equal(aberto.expandido, true)
  assert.equal(reduzirPainel(aberto, { tipo: 'expandir' }).expandido, false)
  assert.equal(reduzirPainel(aberto, { tipo: 'recolher' }).expandido, false)
  // Recolher o que já está recolhido devolve o MESMO estado: o React não re-renderiza.
  assert.equal(reduzirPainel(PAINEL_INICIAL, { tipo: 'recolher' }), PAINEL_INICIAL)
})

test('escolher a aba que ja esta aberta devolve o mesmo estado', () => {
  assert.equal(reduzirPainel(PAINEL_INICIAL, { tipo: 'aba', aba: 'analise' }), PAINEL_INICIAL)
})

test('sem EDHREC disponivel, a aba EDHREC mostra a Analise sem esquecer a escolha', () => {
  const noEdhrec = reduzirPainel(PAINEL_INICIAL, { tipo: 'aba', aba: 'edhrec' })
  assert.equal(abaMostrada(noEdhrec, false), 'analise')
  // Volta o comandante: a aba escolhida volta junto.
  assert.equal(abaMostrada(noEdhrec, true), 'edhrec')
  assert.equal(abaMostrada({ aba: 'carta', expandido: false }, false), 'carta')
})

test('opcoes das abas: EDHREC desabilitado diz o motivo; a Analise leva o numero de problemas', () => {
  const sem = opcoesDasAbas({ podeEdhrec: false, problemas: 0 })
  assert.deepEqual(
    sem.map((o) => [o.valor, o.rotulo, o.desabilitada === true]),
    [
      ['analise', 'Análise', false],
      ['edhrec', 'EDHREC', true],
      ['carta', 'Carta', false],
    ],
  )
  assert.match(sem[1]?.dica ?? '', /comandante/)

  const com = opcoesDasAbas({ podeEdhrec: true, problemas: 2 })
  assert.equal(com[0]?.selo, '2')
  assert.equal(com[0]?.rotuloDoSelo, '2 problemas')
  assert.equal(com[1]?.desabilitada, false)
  assert.equal(opcoesDasAbas({ podeEdhrec: true, problemas: 1 })[0]?.rotuloDoSelo, '1 problema')
  assert.equal(opcoesDasAbas({ podeEdhrec: true, problemas: 0 })[0]?.selo, undefined)
})
