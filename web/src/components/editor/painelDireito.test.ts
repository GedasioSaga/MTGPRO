import assert from 'node:assert/strict'
import { test } from 'node:test'

import { PAINEL_INICIAL, abaMostrada, escRecolheOPainel, opcoesDasAbas, reduzirPainel } from './painelDireito.ts'

/** Uma tecla na janela, com o alvo descrito só pelo que a regra lê (o Node não tem DOM). */
function tecla(alvo: object | null, { key = 'Escape', jaTratada = false } = {}) {
  return { key, defaultPrevented: jaTratada, target: alvo as EventTarget | null }
}

test('painel comeca na Analise, recolhido', () => {
  assert.deepEqual(PAINEL_INICIAL, { aba: 'analise', expandido: false })
})

test('Esc num campo de texto e do campo: limpar a busca nao recolhe o painel', () => {
  assert.equal(escRecolheOPainel(tecla({ tagName: 'INPUT', type: 'search' })), false)
  assert.equal(escRecolheOPainel(tecla({ tagName: 'INPUT', type: 'text' })), false)
  assert.equal(escRecolheOPainel(tecla({ tagName: 'TEXTAREA' })), false)
  assert.equal(escRecolheOPainel(tecla({ tagName: 'SELECT' })), false)
  assert.equal(escRecolheOPainel(tecla({ tagName: 'DIV', isContentEditable: true })), false)
})

test('Esc com lista de sugestoes aberta fecha a lista, nao o painel', () => {
  const lista = (aberta: boolean) => ({ tagName: 'BUTTON', role: 'combobox', ariaExpanded: aberta ? 'true' : 'false' })
  assert.equal(escRecolheOPainel(tecla(lista(true))), false)
  assert.equal(escRecolheOPainel(tecla(lista(false))), true)
})

test('Esc fora de campo de texto recolhe; outra tecla ou Esc ja tratado, nao', () => {
  assert.equal(escRecolheOPainel(tecla({ tagName: 'BUTTON' })), true)
  assert.equal(escRecolheOPainel(tecla({ tagName: 'INPUT', type: 'checkbox' })), true)
  assert.equal(escRecolheOPainel(tecla({ tagName: 'BODY', isContentEditable: false })), true)
  assert.equal(escRecolheOPainel(tecla(null)), true)
  assert.equal(escRecolheOPainel(tecla({ tagName: 'BUTTON' }, { jaTratada: true })), false)
  assert.equal(escRecolheOPainel(tecla({ tagName: 'BUTTON' }, { key: 'Enter' })), false)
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
