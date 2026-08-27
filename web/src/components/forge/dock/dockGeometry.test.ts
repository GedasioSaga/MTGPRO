/**
 * Prova em nível de dados do critério 1 do defeito 5: depois de arrastar uma
 * aba para fora de uma célula, o usuário consegue arrastar de volta e a tela
 * volta a um layout equivalente — mesmas abas, mesma geometria onde ela não
 * precisou mudar, `layoutIsSound` continua verdadeiro.
 *
 * `dropTab` é a única função daqui que orquestra um solte inteiro (funde ou
 * divide no alvo, esvazia a origem, fecha o buraco com `fillGap`), então é
 * ela que estes testes chamam duas vezes: ida e volta.
 */

import assert from 'node:assert/strict'
import { test } from 'node:test'
import type { DockLayout, DocId } from '../layout.ts'
import { DEFAULT_MATCH_LAYOUT, layoutIsSound } from '../layout.ts'
import { dropTab } from './dockGeometry.ts'

/** Área grande o bastante para nenhum `W_MIN`/`H_MIN` entrar em jogo. */
const AREA = { w: 1200, h: 1000 }

function cellDocs(layout: DockLayout, cellId: string): ReadonlySet<DocId> {
  const cell = layout.find((c) => c.id === cellId)
  assert.ok(cell, `célula ${cellId} deveria existir no layout`)
  return new Set(cell.docs)
}

function allDocsSorted(layout: DockLayout): DocId[] {
  return layout.flatMap((c) => c.docs).sort()
}

const ORIGINAL_DOC_SET = allDocsSorted(DEFAULT_MATCH_LAYOUT)

test('aba solta no CORPO de outra célula: arrastar de volta devolve exatamente as mesmas abas nas mesmas duas células', () => {
  // Ida: tira REPORT_LOG de c-reports (5 abas, sobra 4 — não esvazia) e
  // funde em c-message (ponto bem no meio do corpo, longe de qualquer
  // borda, para cair em zona 'body' e não 'top'/'bottom'/'left'/'right').
  const ida = dropTab(DEFAULT_MATCH_LAYOUT, {
    originCellId: 'c-reports',
    docs: ['REPORT_LOG'],
    targetCellId: 'c-message',
    point: { x: 120, y: 850 },
    area: AREA,
    newCellId: 'c-test-ida',
  })
  assert.ok(ida, 'a ida deveria ter tido sucesso')

  assert.deepEqual(cellDocs(ida, 'c-reports'), new Set(['REPORT_STACK', 'REPORT_COMBAT', 'REPORT_DEPENDENCIES', 'REPORT_STATS']))
  assert.deepEqual(cellDocs(ida, 'c-message'), new Set(['REPORT_MESSAGE', 'DEV_MODE', 'REPORT_LOG']))

  // Volta: a mesma aba, da célula onde ela caiu, de volta para c-reports.
  const volta = dropTab(ida, {
    originCellId: 'c-message',
    docs: ['REPORT_LOG'],
    targetCellId: 'c-reports',
    point: { x: 120, y: 300 },
    area: AREA,
    newCellId: 'c-test-volta',
  })
  assert.ok(volta, 'a volta deveria ter tido sucesso')

  assert.deepEqual(cellDocs(volta, 'c-reports'), new Set(['REPORT_STACK', 'REPORT_COMBAT', 'REPORT_DEPENDENCIES', 'REPORT_STATS', 'REPORT_LOG']))
  assert.deepEqual(cellDocs(volta, 'c-message'), new Set(['REPORT_MESSAGE', 'DEV_MODE']))

  // Nada de geometria mudou — só as duas células trocaram uma aba de dono.
  const original = DEFAULT_MATCH_LAYOUT.find((c) => c.id === 'c-reports')
  const depois = volta.find((c) => c.id === 'c-reports')
  assert.deepEqual(depois?.rect, original?.rect)
  assert.equal(layoutIsSound(volta), true)
})

test('célula inteira arrastada pelo grip esvazia a origem e fillGap absorve — mesmo assim as abas continuam alcançáveis por um segundo arraste', () => {
  // Ida: arrasta a CÉLULA c-message inteira (as duas abas de uma vez, como o
  // grip faz) para o corpo de c-hand. c-message fica sem aba nenhuma —
  // fillGap remove a célula do array e um vizinho de aresta cheia absorve a
  // área (aqui, c-hand: mesmo y/h, encosta na aresta direita do buraco).
  const ida = dropTab(DEFAULT_MATCH_LAYOUT, {
    originCellId: 'c-message',
    docs: ['REPORT_MESSAGE', 'DEV_MODE'],
    targetCellId: 'c-hand',
    point: { x: 600, y: 850 },
    area: AREA,
    newCellId: 'c-test-grip',
  })
  assert.ok(ida, 'a ida deveria ter tido sucesso')

  // A célula de origem realmente sumiu do array — é a causa medida do
  // defeito 5, e é exatamente o que este teste documenta antes de provar
  // que ainda dá para recuperar as abas dela.
  assert.equal(ida.find((c) => c.id === 'c-message'), undefined)
  assert.deepEqual(cellDocs(ida, 'c-hand'), new Set(['HAND_0', 'REPORT_MESSAGE', 'DEV_MODE']))
  assert.deepEqual(ida.find((c) => c.id === 'c-hand')?.rect, { x: 0, y: 0.732, w: 0.8, h: 0.268 })
  assert.equal(layoutIsSound(ida), true, 'sem buraco nem sobreposição depois do fillGap')
  assert.deepEqual(allDocsSorted(ida), ORIGINAL_DOC_SET, 'nenhuma aba se perdeu nem duplicou')

  // Volta: mesmo com a célula original extinta, as duas abas que caíram em
  // c-hand continuam sendo um alvo de arraste válido — a camada de dados
  // nunca exclui célula nenhuma como origem OU destino por causa da
  // contagem de abas. (É por isso que a correção real do defeito 5 é o
  // cabeçalho sempre visível em `Dock.tsx`, não algo aqui: a geometria
  // nunca foi o que travava a aba.)
  const volta = dropTab(ida, {
    originCellId: 'c-hand',
    docs: ['REPORT_MESSAGE', 'DEV_MODE'],
    targetCellId: 'c-detail',
    point: { x: 1080, y: 200 },
    area: AREA,
    newCellId: 'c-test-grip-volta',
  })
  assert.ok(volta, 'a volta deveria ter tido sucesso mesmo com a célula original extinta')

  assert.deepEqual(cellDocs(volta, 'c-detail'), new Set(['CARD_DETAIL', 'REPORT_MESSAGE', 'DEV_MODE']))
  assert.deepEqual(cellDocs(volta, 'c-hand'), new Set(['HAND_0']))
  assert.equal(layoutIsSound(volta), true)
  assert.deepEqual(allDocsSorted(volta), ORIGINAL_DOC_SET, 'ainda nenhuma aba perdida depois da segunda viagem')
})

test('célula que virou solo por uma divisão continua sendo alvo válido de solte (a trava do defeito 5 é de UI, não de geometria)', () => {
  // Divide REPORT_LOG para fora de c-reports pela borda esquerda de
  // c-field-top — nasce uma célula nova com UMA aba só.
  const targetPx = { left: 0.2 * AREA.w, top: 0, width: 0.6 * AREA.w, height: 0.364 * AREA.h }
  const pontoNaBorda = { x: targetPx.left + 5, y: targetPx.top + targetPx.height / 2 }

  const dividido = dropTab(DEFAULT_MATCH_LAYOUT, {
    originCellId: 'c-reports',
    docs: ['REPORT_LOG'],
    targetCellId: 'c-field-top',
    point: pontoNaBorda,
    area: AREA,
    newCellId: 'c-log-solo',
  })
  assert.ok(dividido, 'a divisão deveria ter tido sucesso')
  assert.deepEqual(cellDocs(dividido, 'c-log-solo'), new Set(['REPORT_LOG']))

  // Uma aba QUALQUER solta no MEIO do corpo da célula solo (longe de toda
  // borda, para cair em zona 'body' e fundir em vez de dividir de novo) tem
  // que ser aceita — a função não trata célula de uma aba só como alvo
  // inválido. `c-log-solo` nasceu com `rect {x:0.2,y:0,w:0.3,h:0.364}`; em
  // pixel isso é `left:240,top:0,width:360,height:364` — o centro fica a
  // 180px de toda aresta, bem acima da margem de 30px que dispara divisão.
  const logSoloRect = dividido.find((c) => c.id === 'c-log-solo')?.rect
  assert.ok(logSoloRect)
  const centroLogSolo = {
    x: (logSoloRect.x + logSoloRect.w / 2) * AREA.w,
    y: (logSoloRect.y + logSoloRect.h / 2) * AREA.h,
  }
  const recebeOutra = dropTab(dividido, {
    originCellId: 'c-message',
    docs: ['DEV_MODE'],
    targetCellId: 'c-log-solo',
    point: centroLogSolo,
    area: AREA,
    newCellId: 'c-nunca-usado',
  })
  assert.ok(recebeOutra, 'célula solo deveria continuar aceitando solte')
  assert.deepEqual(cellDocs(recebeOutra, 'c-log-solo'), new Set(['REPORT_LOG', 'DEV_MODE']))
  assert.equal(layoutIsSound(recebeOutra), true)
})
