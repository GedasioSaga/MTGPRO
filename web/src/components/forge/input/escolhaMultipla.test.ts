import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { test } from 'node:test'
import type { CardView, ChoiceFrame, ChoiceOption } from '../../../types/protocol.ts'
import {
  botoesDaEscolha,
  contagemDaEscolha,
  gruposDaPergunta,
  marcasDaPergunta,
  opcoesDoRodape,
  perguntaDeVarias,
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
  assert.deepEqual(contagem, { escolhidas: 2, total: 3, minimo: null })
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

function comFaixa(choice: ChoiceFrame, min: number | undefined, max: number | undefined): ChoiceFrame {
  return { ...choice, ...(min === undefined ? {} : { min }), ...(max === undefined ? {} : { max }) }
}

test('faixa do frame: o max vence o texto, e vale sem número nenhum no texto', () => {
  // O texto diz 3, o frame diz 2: quem sabe a faixa é a ponte.
  const choice = comFaixa(
    pergunta('pickMany', 'Escolha até 3 criaturas', [opcao(0, 'Desmarcar C1', [1]), opcao(1, 'C2', [2]), opcao(2, 'Concluir (1 selecionados)')]),
    1,
    2,
  )
  assert.deepEqual(contagemDaEscolha(choice), { escolhidas: 1, total: 2, minimo: 1 })
  assert.equal(textoDaContagem(contagemDaEscolha(choice)!), 'Escolhidas 1 de 2')
  // Sem número no texto e nada marcado ainda: antes não havia contador.
  const semNumero = comFaixa(pergunta('pickMany', 'Choose cards to exile', [opcao(0, 'C1', [1]), opcao(1, 'C2', [2])]), 1, 2)
  assert.equal(textoDaContagem(contagemDaEscolha(semNumero)!), 'Escolhidas 0 de 2 · mínimo 1')
  // Só o mínimo: sem "de N", mas é pergunta de várias.
  const soMin = comFaixa(pergunta('pickMany', 'Choose cards', [opcao(0, 'C1', [1])]), 2, undefined)
  assert.equal(textoDaContagem(contagemDaEscolha(soMin)!), '0 escolhidas · mínimo 2')
  // Faixa exata (N..N): o mínimo não se repete.
  const exata = comFaixa(pergunta('pickMany', 'Mão nova', [opcao(0, 'C1', [1])]), 2, 2)
  assert.equal(textoDaContagem(contagemDaEscolha(exata)!), 'Escolhidas 0 de 2')
})

test('faixa do frame: o quadro do contrato (pickMany de 1 a 2)', () => {
  const url = new URL(
    '../../../../../tools/forge-ponte/src/test/resources/contrato/quadro-ask-escolher-varios-faixa.json',
    import.meta.url,
  )
  // `as`: JSON.parse devolve `any`; a forma é a do quadro do contrato, que o Rust
  // confere campo a campo — se ela mudar, os asserts caem.
  const choice = { ...(JSON.parse(readFileSync(url, 'utf8')) as ChoiceFrame), type: 'choice' as const }
  assert.deepEqual(contagemDaEscolha(choice), { escolhidas: 1, total: 2, minimo: 1 })
  assert.equal(textoDaContagem(contagemDaEscolha(choice)!), 'Escolhidas 1 de 2')
  assert.equal(botoesDaEscolha(choice, opcoesDoRodape(choice))!.ok?.label, 'Concluir (1 selecionados)')
})

test('faixa do frame: 0 é valor válido, e lixo cai no recuo do texto', () => {
  const zero = comFaixa(pergunta('pickMany', 'Escolha até 3', [opcao(0, 'C1', [1]), opcao(1, 'Concluir (0 selecionados)')]), 0, 0)
  assert.deepEqual(contagemDaEscolha(zero), { escolhidas: 0, total: 0, minimo: 0 })
  const lixo = comFaixa(pergunta('pickMany', 'Escolha até 3', [opcao(0, 'Desmarcar C1', [1])]), -1, 1.5)
  assert.deepEqual(contagemDaEscolha(lixo), { escolhidas: 1, total: 3, minimo: null })
})

test('escolhidas: o número do "Concluir" vence as opções dobradas por rótulo', () => {
  // Duas Forests marcadas viram UMA opção "Manter Forest na mão" na ponte.
  const choice = comFaixa(
    pergunta('pickMany', 'Mão nova: devolva 2 cartas', [
      opcao(0, 'Manter Forest na mão', [5]),
      opcao(1, 'Concluir (2 selecionados)'),
      opcao(2, 'Escolher automaticamente'),
    ]),
    2,
    2,
  )
  assert.equal(contagemDaEscolha(choice)!.escolhidas, 2)
})

test('botões da escolha: confirmar só acende com o mínimo, Cancelar vai à direita', () => {
  const abaixo = comFaixa(
    pergunta('pickMany', 'Choose cards', [opcao(0, 'C1', [1]), opcao(1, 'C2', [2]), opcao(2, 'Escolher automaticamente'), opcao(3, 'Cancelar')]),
    1,
    2,
  )
  const semCartaAbaixo = opcoesDoRodape(abaixo)
  const b1 = botoesDaEscolha(abaixo, semCartaAbaixo)!
  assert.equal(b1.ok, null)
  assert.equal(b1.rotulo, 'Escolha mais 1')
  assert.equal(b1.motivo, 'Escolha pelo menos 1')
  assert.equal(b1.cancelar?.label, 'Cancelar')
  assert.deepEqual(b1.lista.map((o) => o.label), ['Escolher automaticamente'])

  const pronta = comFaixa(
    pergunta('pickMany', 'Choose cards', [opcao(0, 'Desmarcar C1', [1]), opcao(1, 'C2', [2]), opcao(2, 'Concluir (1 selecionados)')]),
    1,
    2,
  )
  const b2 = botoesDaEscolha(pronta, opcoesDoRodape(pronta))!
  assert.equal(b2.ok?.index, 2)
  assert.equal(b2.rotulo, 'Concluir (1 selecionados)')
  assert.equal(b2.motivo, null)
  assert.deepEqual(b2.lista, [])

  // Mesmo com "Concluir" na lista, abaixo do mínimo o botão não confirma.
  const incoerente = comFaixa(pergunta('pickMany', 'x', [opcao(0, 'C1', [1]), opcao(1, 'Concluir (0 selecionados)')]), 1, 1)
  assert.equal(botoesDaEscolha(incoerente, opcoesDoRodape(incoerente))!.ok, null)
})

test('botões da escolha: sem faixa e sem "Concluir", o Prompt segue como antes', () => {
  // Itens de texto marcados, sem Concluir nem faixa: nada a confirmar.
  const choice = pergunta('pickMany', 'Escolha', [opcao(0, 'Desmarcar Branco'), opcao(1, 'Azul')])
  assert.equal(botoesDaEscolha(choice, opcoesDoRodape(choice)), null)
  assert.equal(botoesDaEscolha(pergunta('pickOne', 'Escolha', [opcao(0, 'A'), opcao(1, 'B')]), []), null)
  // Faixa sem mínimo, com Concluir: confirma direto.
  const semMin = comFaixa(pergunta('pickMany', 'x', [opcao(0, 'C1', [1]), opcao(1, 'Concluir (0 selecionados)')]), undefined, 2)
  assert.equal(botoesDaEscolha(semMin, opcoesDoRodape(semMin))!.ok?.index, 1)
})

test('tirar da mão: o max do frame diz quantas, sem precisar do texto', () => {
  const choice = comFaixa(
    pergunta('pickMany', 'Discard cards', [opcao(0, 'C1', [1]), opcao(1, 'C2', [2]), opcao(2, 'C3', [3])]),
    2,
    2,
  )
  const p = perguntaTiraDaMao(choice, [1, 2, 3])!
  assert.equal(p.total, 2)
  assert.equal(textoDaFaixa(p), 'Escolha 2 cartas para DESCARTAR')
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

// EF-CARTAS-FORA-DA-MESA: a carta do grimório não está no `view`; a ponte a
// manda inteira em `choice.cards`. Sem ela o Demonic Tutor era uma lista de
// ~60 nomes no Prompt.
test('tutor: carta do grimorio que so vem em choice.cards abre a janela com a carta', () => {
  const choice: ChoiceFrame = {
    ...pergunta('pickOne', 'Procure uma carta', [opcao(0, 'Sol Ring', [500]), opcao(1, 'Island', [501]), opcao(2, 'Nenhum')]),
    cards: [carta(500, { zone: 'Library', name: 'Sol Ring' }), carta(501, { zone: 'Library', name: 'Island' })],
  }
  const grupos = gruposDaPergunta(choice, mesa())
  assert.deepEqual(grupos.map((g) => [g.titulo, g.zona]), [['Grimório de Você', 'outra']])
  assert.deepEqual(grupos[0].cartas.map((c) => c.name), ['Sol Ring', 'Island'])
  assert.deepEqual([...grupos[0].escolhiveis], [500, 501])
})

test('revelacao adiada: as olhadas que nao sao opcao aparecem apagadas no mesmo grupo', () => {
  // Commune with Nature: cinco olhadas, só a criatura é escolhível.
  const choice: ChoiceFrame = {
    ...pergunta('pickOne', 'Escolha uma criatura', [opcao(0, 'Bear', [600]), opcao(1, 'Nenhum')]),
    cards: [600, 601, 602].map((id) => carta(id, { zone: 'Library' })),
  }
  const grupos = gruposDaPergunta(choice, mesa())
  assert.equal(grupos.length, 1)
  assert.deepEqual(grupos[0].cartas.map((c) => c.id), [600, 601, 602])
  assert.deepEqual([...grupos[0].escolhiveis], [600])
})

test('mao do oponente mostrada: a carta de choice.cards vale mais que a redigida do view', () => {
  const m = mesa()
  const oculta = carta(70, { zone: 'Hand', owner: 1, controller: 1, name: null, faceDown: true })
  const comMao: MesaDaEscolha = { ...m, seats: [m.seats[0], { ...m.seats[1], hand: [oculta] }], byId: { ...m.byId, 70: oculta } }
  const choice: ChoiceFrame = {
    ...pergunta('pickOne', 'Escolha uma carta nao terreno', [opcao(0, 'Bolt', [70])]),
    cards: [carta(70, { zone: 'Hand', owner: 1, controller: 1, name: 'Lightning Bolt' })],
  }
  const grupos = gruposDaPergunta(choice, comMao)
  assert.deepEqual(grupos.map((g) => g.titulo), ['Mão de Gosford'])
  assert.equal(grupos[0].cartas[0].name, 'Lightning Bolt')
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

test('número com faixa (X de Stroke of Genius) não é pergunta de várias escolhas', () => {
  const x = { ...pergunta('number', 'Escolha X', [{ index: 0, label: '0', objects: [] }]), min: 0, max: 999 }
  assert.equal(perguntaDeVarias(x), false)
  assert.equal(contagemDaEscolha(x), null)
})
