import assert from 'node:assert/strict'
import { test } from 'node:test'
import type { CardView, ChoiceFrame, ChoiceOption } from '../../../types/protocol.ts'
import {
  contagemDaEscolha,
  gruposDaPergunta,
  marcasDaPergunta,
  opcoesDoRodape,
  perguntaTiraDaMao,
  rotuloDaAcaoNaMao,
  textoDaFaixa,
  textoDaContagem,
  totalDoTexto,
  type MesaDaEscolha,
} from './escolhaMultipla.ts'

function opcao(index: number, label: string, objects: number[] = []): ChoiceOption {
  return { index, label, objects }
}

function pergunta(kind: string | undefined, prompt: string, options: ChoiceOption[]): ChoiceFrame {
  return { type: 'choice', seq: 1, player: 0, prompt, options, timeoutMs: 60_000, kind }
}

function carta(id: number, extra: Partial<CardView> = {}): CardView {
  return {
    id, name: `C${id}`, manaCost: null, manaValue: 0, typeLine: 'Creature — Zombie', oracleText: null,
    flavorText: null, colors: 0, power: 2, toughness: 2, basePower: 2, baseToughness: 2, loyalty: null,
    damage: 0, tapped: false, faceDown: false, summoningSick: false, attacking: null, blocking: [],
    blockedBy: [], counters: [], keywords: [], attachedTo: null, attachments: [], isToken: false,
    controller: 0, owner: 0, zone: 'Graveyard', artKey: null, rarity: null, setCode: null,
    isLegalTarget: false, isActionable: false, isCommander: false, commanderTax: null, ...extra,
  }
}

test('pickMany: "Desmarcar X" marca com check, e o contador sai do texto', () => {
  const choice = pergunta('pickMany', 'Escolha até 3 cartas de criatura', [
    opcao(0, 'Desmarcar C1', [1]),
    opcao(1, 'Desmarcar C2', [2]),
    opcao(2, 'C3', [3]),
    opcao(3, 'Concluir (2 selecionados)'),
    opcao(4, 'Cancelar'),
  ])
  assert.deepEqual([...marcasDaPergunta(choice)], [[1, 0], [2, 0]])
  const contagem = contagemDaEscolha(choice)
  assert.deepEqual(contagem, { escolhidas: 2, total: 3 })
  assert.equal(textoDaContagem(contagem!), 'Escolhidas 2 de 3')
  assert.deepEqual(opcoesDoRodape(choice).map((o) => o.label), ['Concluir (2 selecionados)', 'Cancelar'])
})

test('alvos: "Remover alvo: X" marca com a ordem da escolha', () => {
  const choice = pergunta('targets', 'Choose targets', [
    opcao(0, 'Remover alvo: C7', [7]),
    opcao(1, 'Alvo: C8', [8]),
    opcao(2, 'Remover alvo: C9', [9]),
    opcao(3, 'Concluir'),
  ])
  assert.deepEqual([...marcasDaPergunta(choice)], [[7, 1], [9, 2]])
  // Sem número no texto: conta sem "de N".
  assert.equal(textoDaContagem(contagemDaEscolha(choice)!), '2 escolhidas')
})

test('pergunta de uma escolha so nao tem contador', () => {
  assert.equal(contagemDaEscolha(pergunta('pickOne', 'Escolha uma', [opcao(0, 'C1', [1])])), null)
  assert.equal(totalDoTexto(['Devolver C1 ao fundo (1 de 2)']), 2)
  assert.equal(totalDoTexto(['Descartar 2 carta(s)']), 2)
  assert.equal(totalDoTexto(['Choose target creature card in a graveyard']), null)
})

function mesa(): MesaDaEscolha {
  const cemiterioLocal = [10, 11, 12, 13].map((id) => carta(id, { owner: 0 }))
  const cemiterioOponente = [20, 21, 22, 23].map((id) => carta(id, { owner: 1, controller: 1 }))
  const byId: Record<number, CardView> = {}
  for (const c of [...cemiterioLocal, ...cemiterioOponente]) byId[c.id] = c
  byId[30] = carta(30, { zone: 'Battlefield' })
  byId[40] = carta(40, { zone: 'Library' })
  return {
    seats: [
      { id: 0, name: 'Você', hand: [] },
      { id: 1, name: 'Gosford', hand: [] },
    ],
    view: { graveyards: [[10, 11, 12, 13], [20, 21, 22, 23]], exiles: [[], []], command: [[], []] },
    byId,
    localSeat: 0,
  }
}

// Reanimate: "Choose target creature card in a graveyard" — 5 escolhíveis
// entre as 8 cartas dos dois cemitérios.
test('alvo em qualquer cemiterio: um grupo por dono, escolhiveis primeiro', () => {
  const choice = pergunta('targets', 'Choose target creature card in a graveyard', [
    opcao(0, 'Alvo: C11', [11]),
    opcao(1, 'Alvo: C13', [13]),
    opcao(2, 'Alvo: C20', [20]),
    opcao(3, 'Alvo: C21', [21]),
    opcao(4, 'Alvo: C23', [23]),
    opcao(5, 'Cancelar'),
  ])
  const grupos = gruposDaPergunta(choice, mesa())
  assert.deepEqual(grupos.map((g) => g.titulo), ['Cemitério de Você', 'Cemitério de Gosford'])
  assert.deepEqual(grupos[0].cartas.map((c) => c.id), [11, 13, 10, 12])
  assert.deepEqual([...grupos[1].escolhiveis], [20, 21, 23])
  assert.equal(grupos[1].cartas.length, 4, 'as não escolhíveis continuam, apagadas')
})

test('carta no campo nao abre janela; grimorio abre grupo proprio; prioridade nunca abre', () => {
  assert.deepEqual(gruposDaPergunta(pergunta('targets', 'Alvo', [opcao(0, 'Alvo: C30', [30])]), mesa()), [])
  const busca = gruposDaPergunta(pergunta('pickOne', 'Search', [opcao(0, 'C40', [40])]), mesa())
  assert.deepEqual(busca.map((g) => [g.titulo, g.zona]), [['Grimório de Você', 'outra']])
  // Flashback no cemitério numa pergunta de prioridade: a janela não pula.
  assert.deepEqual(gruposDaPergunta(pergunta('priority', 'Prioridade', [opcao(0, 'Flashback C10', [10])]), mesa()), [])
})

// ---------------------------------------------------------------------------
// Pergunta que tira carta da mão (relato de 01/12/2026: clicou nas Boots
// achando que conjurava, e descartou)
// ---------------------------------------------------------------------------

const MAO = [11, 12, 13, 14, 15, 16, 17, 18]

test('descarte de limpeza (pickOne): verbo, total 1, uma só, uma opção por carta da mão', () => {
  const choice = pergunta(
    'pickOne',
    'Descarte 1 carta(s) para ficar com no máximo 7 na mão',
    MAO.map((id, i) => opcao(i, id === 18 ? 'Swiftfoot Boots' : `C${id}`, [id])),
  )
  const p = perguntaTiraDaMao(choice, MAO)
  assert.ok(p !== null)
  assert.equal(p.verbo, 'descartar')
  assert.equal(p.total, 1)
  assert.equal(p.umaSo, true)
  assert.deepEqual([...p.opcoes.keys()], MAO)
  assert.equal(p.opcoes.get(18)?.index, 7)
  assert.equal(textoDaFaixa(p), 'Escolha 1 carta para DESCARTAR')
  assert.equal(rotuloDaAcaoNaMao(p, 'Swiftfoot Boots'), 'Descartar Swiftfoot Boots')
})

test('descarte de várias (pickMany): total do texto, não é "uma só", e a já marcada continua na lista', () => {
  const choice = pergunta('pickMany', 'Descartar 2 carta(s)', [
    opcao(0, 'Desmarcar C11', [11]),
    opcao(1, 'C12', [12]),
    opcao(2, 'C13', [13]),
    opcao(3, 'Concluir (1 selecionados)'),
  ])
  const p = perguntaTiraDaMao(choice, MAO)
  assert.ok(p !== null)
  assert.equal(p.total, 2)
  assert.equal(p.umaSo, false)
  assert.deepEqual([...p.opcoes.keys()], [11, 12, 13])
  assert.equal(textoDaFaixa(p), 'Escolha 2 cartas para DESCARTAR')
})

test('em inglês, exilar da mão e devolver ao fundo também tiram carta da mão', () => {
  const exilar = perguntaTiraDaMao(pergunta('pickOne', 'Exile a card from your hand', [opcao(0, 'C11', [11])]), MAO)
  assert.equal(exilar?.verbo, 'exilar')
  assert.equal(textoDaFaixa(exilar!), 'Escolha 1 carta para EXILAR')
  assert.equal(rotuloDaAcaoNaMao(exilar!, 'C11'), 'Exilar C11')

  const londres = perguntaTiraDaMao(
    pergunta('pickMany', 'Mão nova: devolva 1 carta ao fundo do deck para ficar com ela', [
      opcao(0, 'Devolver C11 ao fundo (1 de 1)', [11]),
      opcao(1, 'Devolver C12 ao fundo (1 de 1)', [12]),
      opcao(2, 'Escolher automaticamente'),
    ]),
    MAO,
  )
  assert.equal(londres?.verbo, 'devolver')
  assert.equal(londres?.total, 1)
  assert.equal(londres?.umaSo, true)
  assert.equal(textoDaFaixa(londres!), 'Escolha 1 carta para DEVOLVER AO FUNDO DO GRIMÓRIO')
  assert.equal(rotuloDaAcaoNaMao(londres!, 'C11'), 'Devolver C11 ao fundo do grimório')

  const grimorio = perguntaTiraDaMao(pergunta('pickOne', 'Put a card from your hand on top of your library', [opcao(0, 'C11', [11])]), MAO)
  assert.equal(textoDaFaixa(grimorio!), 'Escolha 1 carta para DEVOLVER AO GRIMÓRIO')
})

test('não é pergunta da mão: carta fora da mão, texto que não tira, ou prioridade', () => {
  // Thoughtseize: descartar da mão do OPONENTE — as cartas não são da sua mão.
  assert.equal(perguntaTiraDaMao(pergunta('pickOne', 'Choose a card to discard', [opcao(0, 'X', [99])]), MAO), null)
  // Uma carta da mão e uma do campo: não é "tirar da mão".
  assert.equal(
    perguntaTiraDaMao(pergunta('pickOne', 'Descarte 1 carta(s)', [opcao(0, 'C11', [11]), opcao(1, 'X', [99])]), MAO),
    null,
  )
  // Escolher da mão para revelar não tira nada dela.
  assert.equal(perguntaTiraDaMao(pergunta('pickMany', 'Escolha até 3 carta(s) da sua mão', [opcao(0, 'C11', [11])]), MAO), null)
  // Prioridade aponta para a mão (conjurar) e não é descarte.
  assert.equal(perguntaTiraDaMao(pergunta('priority', 'Descarte: Fiery Temper', [opcao(0, 'Conjurar C11', [11])]), MAO), null)
  // Sem opção de carta nenhuma.
  assert.equal(perguntaTiraDaMao(pergunta('pickOne', 'Descarte 1 carta(s)', [opcao(0, 'OK')]), MAO), null)
  assert.equal(perguntaTiraDaMao(null, MAO), null)
})
