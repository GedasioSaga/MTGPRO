import assert from 'node:assert/strict'
import { test } from 'node:test'

import {
  atacantesElegiveis,
  autoPassDeveSegurar,
  encerraPerguntaNaTela,
  findConcedeOption,
  findOfferDrawOption,
  opcaoPeloIndice,
  opcoesDoPainel,
  opcoesSemCartaClicavel,
  orfasDuranteOModoDeAlvo,
  participantesDoBloqueio,
  passeAutomatico,
  temJogadaReal,
} from './cardapioDoPrompt.ts'
import type { ChoiceFrame, ChoiceOption, Step } from '../types/protocol.ts'

/** Uma opção como `human.rs::rotular` manda: rótulo fixo, `objects` vazio. */
function opcao(index: number, label: string, objects: number[] = []): ChoiceOption {
  return { index, label, objects, players: [] }
}

function pergunta(options: ChoiceOption[]): ChoiceFrame {
  return { type: 'choice', seq: 1, player: 0, prompt: 'Sua vez de agir', options, timeoutMs: 120_000 }
}

/**
 * A janela de prioridade exata que quebrou jogando em 30/08/2026: turno 1 de
 * um Commander, um terreno em jogo. Passar sai pelo botão da direita, ativar
 * o terreno sai pelo realce na carta, empate e concessão saem pelo dock —
 * então o painel não deve ter decisão nenhuma, e `okOption` cai em "passar".
 */
const JANELA_DO_TURNO_1 = [
  opcao(0, 'Passar'),
  opcao(1, 'Ativar Forest (mana)', [31]),
  opcao(2, 'Propor empate'),
  opcao(3, 'Conceder'),
]

test('conceder nao vira decisao do painel', () => {
  const c = pergunta(JANELA_DO_TURNO_1)
  const painel = opcoesDoPainel(c, opcao(0, 'Passar'))
  assert.deepEqual(painel, [], 'nenhuma opcao do turno 1 e decisao de verdade')
})

test('conceder nao sequestra o botao de seguir em frente', () => {
  const passar = opcao(0, 'Passar')
  const painel = opcoesDoPainel(pergunta(JANELA_DO_TURNO_1), passar)
  // `okOption` do PromptPanel é exatamente esta expressão.
  const ok = painel[0] ?? passar
  assert.equal(ok.label, 'Passar', 'o botao grande precisa AVANCAR, nunca desistir')
  assert.notEqual(ok.label, 'Conceder')
})

test('sem a oferta de empate a concessao continua fora', () => {
  // A oferta só existe com mais de um oponente vivo. Sem ela, "Conceder" é a
  // única sobrevivente do filtro antigo — foi assim que o defeito apareceu.
  const passar = opcao(0, 'Passar')
  const painel = opcoesDoPainel(pergunta([passar, opcao(1, 'Conceder')]), passar)
  // `length` e nao `deepEqual([])`: a assinatura de asserção do deepEqual
  // estreita `painel` para `never[]` e o acesso abaixo deixa de compilar.
  assert.equal(painel.length, 0)
  assert.equal((painel[0] ?? passar).label, 'Passar')
})

test('decisao de verdade continua chegando ao painel', () => {
  // A guarda não pode engolir decisão legítima: mulligan não tem "passar",
  // e as duas opções precisam sobreviver para virar os dois botões.
  const c = pergunta([opcao(0, 'Ficar com a mão'), opcao(1, 'Mulligan')])
  const painel = opcoesDoPainel(c, null)
  assert.deepEqual(
    painel.map((o) => o.label),
    ['Ficar com a mão', 'Mulligan'],
  )
})

test('modo de magica sobrevive ao filtro', () => {
  const passar = opcao(0, 'Passar')
  const c = pergunta([passar, opcao(1, 'Modo: compre um card'), opcao(2, 'Conceder')])
  const painel = opcoesDoPainel(c, passar)
  assert.deepEqual(
    painel.map((o) => o.label),
    ['Modo: compre um card'],
  )
})

test('so reconhece a concessao sem carta, pelo rotulo exato', () => {
  // Uma carta CHAMADA "Conceder" toca objeto, então não é a ação de desistir.
  // Ela sai do painel pelo filtro de `objects` (o realce mora na carta), mas
  // o que importa aqui é que `findConcedeOption` NÃO a reivindique: se
  // reivindicasse, uma carta homônima passaria a suprimir a concessão real.
  const c = pergunta([opcao(0, 'Conceder', [7])])
  assert.equal(findConcedeOption(c), null)
  assert.deepEqual(opcoesDoPainel(c, null), [])
})

test('acha cada acao onipresente pelo rotulo do motor', () => {
  const c = pergunta(JANELA_DO_TURNO_1)
  assert.equal(findConcedeOption(c)?.index, 3)
  assert.equal(findOfferDrawOption(c)?.index, 2)
})

test('pergunta ausente nao quebra', () => {
  assert.equal(findConcedeOption(null), null)
  assert.deepEqual(opcoesDoPainel(null, null), [])
})

// ---------------------------------------------------------------------------
// Guarda do Auto-Pass. Achado JOGANDO em 30/08/2026: ligado para atravessar o
// turno do oponente, ele seguiu ligado e passou os turnos 3, 4 e 5 do proprio
// jogador — nenhum terreno jogado, 3 de dano levados.
// ---------------------------------------------------------------------------

const MEU_ASSENTO = 0
const OPONENTE = 1

/** A janela exata que custou os tres turnos: meu turno, main, terreno na mao. */
const MINHA_MAIN_COM_JOGADA = [
  opcao(0, 'Passar'),
  opcao(1, 'Jogar Forest', [23]),
  opcao(2, 'Propor empate'),
  opcao(3, 'Conceder'),
]

test('auto-pass segura na minha fase principal quando ha jogada real', () => {
  const passar = opcao(0, 'Passar')
  const segurou = autoPassDeveSegurar(
    pergunta(MINHA_MAIN_COM_JOGADA), passar, 'PrecombatMain', MEU_ASSENTO, MEU_ASSENTO,
  )
  assert.equal(segurou, true, 'passar aqui custa o terreno do turno')
})

test('auto-pass NAO segura no turno do oponente', () => {
  const passar = opcao(0, 'Passar')
  // Mesma pergunta, turno do outro: e exatamente para isto que o botao existe.
  const segurou = autoPassDeveSegurar(
    pergunta(MINHA_MAIN_COM_JOGADA), passar, 'PrecombatMain', OPONENTE, MEU_ASSENTO,
  )
  assert.equal(segurou, false)
})

test('auto-pass SEGURA em declare attackers', () => {
  // Achado jogando o turno 13: seis criaturas prontas, oponente em 4 de vida,
  // e a guarda antiga (so as mains) deixaria o Auto-Pass passar o combate.
  const naoAtacar = opcao(0, 'Nao atacar')
  const janelaDeAtaque = pergunta([naoAtacar, opcao(1, 'Atacar: seis criaturas', [15, 25, 47])])
  assert.equal(
    autoPassDeveSegurar(janelaDeAtaque, null, 'DeclareAttackers', MEU_ASSENTO, MEU_ASSENTO),
    true,
    'declarar atacantes e a jogada mais cara do turno',
  )
})

test('auto-pass NAO segura fora dos passos que custam jogada', () => {
  const passar = opcao(0, 'Passar')
  for (const passo of ['Upkeep', 'Draw', 'BeginCombat', 'EndCombat', 'End', 'Cleanup'] as const) {
    assert.equal(
      autoPassDeveSegurar(pergunta(MINHA_MAIN_COM_JOGADA), passar, passo, MEU_ASSENTO, MEU_ASSENTO),
      false,
      'passo ' + passo + ' nao constroi turno, o botao deve seguir passando',
    )
  }
})

test('auto-pass NAO segura na minha main sem jogada real', () => {
  // So passar, empate e conceder: nao ha o que fazer, entao segurar aqui seria
  // travar o jogador numa pergunta vazia — o oposto do que a guarda quer.
  const passar = opcao(0, 'Passar')
  const vazia = pergunta([passar, opcao(1, 'Propor empate'), opcao(2, 'Conceder')])
  assert.equal(
    autoPassDeveSegurar(vazia, passar, 'PrecombatMain', MEU_ASSENTO, MEU_ASSENTO),
    false,
  )
})

test('auto-pass segura na segunda fase principal tambem', () => {
  const passar = opcao(0, 'Passar')
  assert.equal(
    autoPassDeveSegurar(pergunta(MINHA_MAIN_COM_JOGADA), passar, 'PostcombatMain', MEU_ASSENTO, MEU_ASSENTO),
    true,
  )
})

test('jogada real ignora as tres acoes onipresentes', () => {
  const passar = opcao(0, 'Passar')
  const so_onipresentes = pergunta([passar, opcao(1, 'Propor empate'), opcao(2, 'Conceder')])
  assert.equal(temJogadaReal(so_onipresentes, passar), false)
  assert.equal(temJogadaReal(pergunta(MINHA_MAIN_COM_JOGADA), passar), true)
})

test('ativar mana sozinha NAO conta como jogada real', () => {
  // Tapar terreno sem ter o que lancar nao avanca o turno. O motor ja trata
  // mana-pura como nao-pergunta; se a guarda contasse mana como jogada, ela
  // pararia em TODA fase principal so por existir terreno desvirado.
  const passar = opcao(0, 'Passar')
  const c = pergunta([passar, opcao(1, 'Ativar Forest (mana)', [17]), opcao(2, 'Conceder')])
  assert.equal(temJogadaReal(c, passar), false)
  assert.equal(
    autoPassDeveSegurar(c, passar, 'PrecombatMain', MEU_ASSENTO, MEU_ASSENTO),
    false,
    'so mana disponivel: o Auto-Pass deve seguir passando',
  )
})

test('mana COM cor declarada tambem nao conta', () => {
  const passar = opcao(0, 'Passar')
  const c = pergunta([passar, opcao(1, 'Ativar Birds of Paradise (mana: verde)', [31])])
  assert.equal(temJogadaReal(c, passar), false)
})

test('mana mais uma jogada de verdade CONTA', () => {
  // O terreno na mao e a jogada; a mana ao lado nao pode mascara-la.
  const passar = opcao(0, 'Passar')
  const c = pergunta([
    passar,
    opcao(1, 'Ativar Forest (mana)', [17]),
    opcao(2, 'Jogar Plains', [8]),
  ])
  assert.equal(temJogadaReal(c, passar), true)
  assert.equal(autoPassDeveSegurar(c, passar, 'PrecombatMain', MEU_ASSENTO, MEU_ASSENTO), true)
})

test('habilidade ativada que NAO e de mana conta como jogada', () => {
  // "Ativar Ezuri, Renegade Leader" (regenerar / pump) nao casa com o padrao
  // de mana e precisa segurar o Auto-Pass.
  const passar = opcao(0, 'Passar')
  const c = pergunta([passar, opcao(1, 'Ativar Ezuri, Renegade Leader', [99])])
  assert.equal(temJogadaReal(c, passar), true)
})

// ---------------------------------------------------------------------------
// Elegiveis para atacar. Achado JOGANDO em 30/08/2026, turno 15 de um
// Commander: seis criaturas prontas, o motor oferecendo sete PLANOS de ataque,
// e a tela deixando clicar em UMA — a unica que aparecia sozinha num plano.
// ---------------------------------------------------------------------------

/** Os planos exatos que o motor mandou naquela janela. */
const PLANOS_DO_MOTOR = [
  opcao(0, 'Não atacar'),
  opcao(1, 'Atacar: seis criaturas', [15, 25, 29, 47, 52, 198]),
  opcao(2, 'Atacar: Gilt-Leaf Archdruid', [52]),
  opcao(3, 'Atacar: Warrior + Archdruid', [15, 52]),
  opcao(4, 'Atacar: tres', [15, 25, 52]),
  opcao(5, 'Atacar: quatro', [15, 25, 29, 52]),
  opcao(6, 'Atacar: cinco', [15, 25, 29, 47, 52]),
]

test('elegiveis para atacar sao a UNIAO dos planos, nao os planos de tamanho 1', () => {
  const naoAtacar = opcao(0, 'Não atacar')
  const elegiveis = atacantesElegiveis(pergunta(PLANOS_DO_MOTOR), naoAtacar)
  assert.deepEqual(
    [...elegiveis].sort((a, b) => a - b),
    [15, 25, 29, 47, 52, 198],
    'as seis criaturas prontas precisam ser clicaveis',
  )
})

test('o filtro antigo deixaria so a criatura com plano solo', () => {
  // Prova de que o teste acima tem dente: esta e exatamente a conta velha.
  const naoAtacar = opcao(0, 'Não atacar')
  const antigo = PLANOS_DO_MOTOR.filter(
    (o) => o.objects.length === 1 && o.index !== naoAtacar.index,
  ).map((o) => o.objects[0])
  assert.deepEqual(antigo, [52], 'o filtro velho via uma criatura de seis')
})

test('sem duplicata quando a mesma criatura aparece em varios planos', () => {
  const naoAtacar = opcao(0, 'Não atacar')
  const elegiveis = atacantesElegiveis(pergunta(PLANOS_DO_MOTOR), naoAtacar)
  assert.equal(new Set(elegiveis).size, elegiveis.length, 'a 52 esta em seis planos')
})

test('a opcao de nao atacar nao entra nos elegiveis', () => {
  const naoAtacar = opcao(0, 'Não atacar')
  const elegiveis = atacantesElegiveis(pergunta(PLANOS_DO_MOTOR), naoAtacar)
  assert.ok(!elegiveis.includes(0), 'indice da opcao nao e ObjectId')
})

test('pergunta ausente devolve lista vazia', () => {
  assert.deepEqual(atacantesElegiveis(null, null), [])
})

// ---------------------------------------------------------------------------
// Opcao orfa: toca carta que o jogador nao consegue clicar em lugar nenhum.
// Achado JOGANDO em 30/08/2026, mesa de 4, turno 9: o motor oferecia
// "Conjurar Ezuri, Renegade Leader" (comandante, na zona de comando), o painel
// escondia a opcao porque ela toca carta, e a zona de comando nao desenha
// carta clicavel. O comandante ficava INJOGAVEL pela interface.
// ---------------------------------------------------------------------------

/** Uma tabela de zona por id, como a view entrega. */
function zonas(mapa: Record<number, string>) {
  return (id: number) => mapa[id]
}

test('opcao que toca carta na zona de comando volta para o painel', () => {
  const passar = opcao(0, 'Passar')
  const c = pergunta([passar, opcao(1, 'Conjurar Ezuri, Renegade Leader', [396])])
  const orfas = opcoesSemCartaClicavel(c, passar, zonas({ 396: 'Command' }))
  assert.deepEqual(
    orfas.map((o) => o.label),
    ['Conjurar Ezuri, Renegade Leader'],
    'sem isto o comandante nao tem gesto nenhum na tela',
  )
})

// Jogando contra o Forge (12/10/2026): o modo de bloqueio so acendia o que o
// view marcava com isLegalTarget, que o Forge nao marca — bloquear era
// impossivel pela mesa. Os pares [bloqueador, atacante] das opcoes dizem quem.
test('participantes do bloqueio saem dos pares das opcoes, nos dois motores', () => {
  const naoBloquear = opcao(0, 'Não bloquear')
  const forge = pergunta([
    naoBloquear,
    opcao(1, 'Bloquear Centaur Courser com Goblin Brigand', [78, 60]),
    opcao(2, 'Bloquear Centaur Courser com Gray Ogre', [48, 60]),
    opcao(3, 'Bloquear Llanowar Elves com Gray Ogre', [48, 81]),
  ])
  const p = participantesDoBloqueio(forge, null)
  assert.deepEqual([...p.bloqueadores].sort(), [48, 78])
  assert.deepEqual([...p.atacantes].sort(), [60, 81])
  // MTGPRO: plano com dois pares numa opcao so (flat_map de (b, a)).
  const mtgpro = pergunta([naoBloquear, opcao(1, 'X bloqueia A; Y bloqueia B', [10, 20, 11, 21])])
  assert.deepEqual(participantesDoBloqueio(mtgpro, null), { bloqueadores: [10, 11], atacantes: [20, 21] })
  // Bordas: sem pergunta, e so "Nao bloquear".
  assert.deepEqual(participantesDoBloqueio(null, null), { bloqueadores: [], atacantes: [] })
  assert.deepEqual(participantesDoBloqueio(pergunta([naoBloquear]), null), { bloqueadores: [], atacantes: [] })
})

// Jogando contra o Forge (12/10/2026): a magica sai da mao ao ser conjurada,
// e o alvo de jogador virava orfa — botao repetido ao lado do retrato aceso.
test('no modo de alvo, alvo de jogador nao vira botao; alvo de carta inalcancavel continua', () => {
  const SHOCK = 53
  const c: ChoiceFrame = {
    ...pergunta([
      { index: 0, label: 'Alvo: Goblins do Teste', objects: [SHOCK], players: [0] },
      { index: 1, label: 'Alvo: Selesnya Valor', objects: [SHOCK], players: [1] },
      { index: 2, label: 'Alvo: carta no cemiterio', objects: [SHOCK, 90], players: [] },
      opcao(3, 'Cancelar'),
    ]),
    kind: 'targets',
  }
  const orfas = opcoesSemCartaClicavel(c, null, zonas({ 90: 'Graveyard' }))
  assert.deepEqual(orfas.map((o) => o.index), [0, 1, 2], 'a magica sumiu do view: as tres sao orfas')
  assert.deepEqual(orfasDuranteOModoDeAlvo(orfas).map((o) => o.index), [2])
  // Borda: lista vazia e opcao sem o campo players (cliente antigo).
  assert.deepEqual(orfasDuranteOModoDeAlvo([]), [])
  assert.deepEqual(orfasDuranteOModoDeAlvo([{ index: 4, label: 'X', objects: [1] }]).length, 1)
})

test('opcao que toca carta na mao NAO volta: o realce mora na carta', () => {
  const passar = opcao(0, 'Passar')
  const c = pergunta([passar, opcao(1, 'Jogar Forest', [23])])
  assert.deepEqual(opcoesSemCartaClicavel(c, passar, zonas({ 23: 'Hand' })), [])
})

test('opcao que toca carta no campo NAO volta', () => {
  const passar = opcao(0, 'Passar')
  const c = pergunta([passar, opcao(1, 'Ativar Forest (mana)', [17])])
  assert.deepEqual(opcoesSemCartaClicavel(c, passar, zonas({ 17: 'Battlefield' })), [])
})

test('basta UM objeto alcancavel para a opcao nao ser orfa', () => {
  // Ezuri no campo mirando um elfo no campo: o realce funciona pelos dois.
  const passar = opcao(0, 'Passar')
  const c = pergunta([passar, opcao(1, 'Ativar Ezuri em Elvish Warrior', [198, 15])])
  assert.deepEqual(
    opcoesSemCartaClicavel(c, passar, zonas({ 198: 'Battlefield', 15: 'Battlefield' })),
    [],
  )
})

test('cemiterio e exilio tambem nao tem carta clicavel', () => {
  const passar = opcao(0, 'Passar')
  const c = pergunta([
    passar,
    opcao(1, 'Lancar do cemiterio', [40]),
    opcao(2, 'Lancar do exilio', [41]),
  ])
  const orfas = opcoesSemCartaClicavel(c, passar, zonas({ 40: 'Graveyard', 41: 'Exile' }))
  assert.equal(orfas.length, 2, 'nenhuma das duas zonas desenha carta clicavel')
})

test('passar, empate e conceder nunca entram como orfas', () => {
  const passar = opcao(0, 'Passar')
  const c = pergunta([passar, opcao(1, 'Propor empate'), opcao(2, 'Conceder')])
  assert.deepEqual(opcoesSemCartaClicavel(c, passar, zonas({})), [])
})

test('id que a view NAO conhece vira orfa: e o caso da biblioteca', () => {
  // Corrige uma escolha errada minha. Eu havia escrito o oposto ("nao inventar
  // botao"), e jogando o turno 7 apareceu o caso real: District Guide manda
  // "procure um terreno basico", a opcao chega com 33 ids de cartas da
  // BIBLIOTECA — nenhum deles em view.cards, porque a biblioteca e oculta — e
  // sem botao a busca fica impossivel. Tutor inteiro fica injogavel.
  const passar = opcao(0, 'Passar')
  const c = pergunta([passar, opcao(1, 'Forest', [93, 74, 84])])
  const orfas = opcoesSemCartaClicavel(c, passar, zonas({}))
  assert.deepEqual(orfas.map((o) => o.label), ['Forest'])
})

test('busca com opcao de falhar: as duas precisam de botao', () => {
  // "Nenhuma" nao toca carta (sai pelo painel comum); "Forest" toca carta da
  // biblioteca (sai como orfa). Juntas, o jogador ve as duas.
  const nenhuma = opcao(0, 'Nenhuma')
  const c = pergunta([nenhuma, opcao(1, 'Forest', [93, 74])])
  const doPainel = opcoesDoPainel(c, null)
  const orfas = opcoesSemCartaClicavel(c, null, zonas({}))
  assert.deepEqual(doPainel.map((o) => o.label), ['Nenhuma'])
  assert.deepEqual(orfas.map((o) => o.label), ['Forest'])
})

test('a orfa NAO pode virar o botao de seguir em frente', () => {
  // A orfa entra na LISTA, nunca em okOption. Deixa-la virar o botao grande
  // repetiria o defeito de "Propor empate" e "Conceder": o jogador aperta
  // Enter esperando avancar e lanca o comandante sem querer.
  const passar = opcao(0, 'Passar')
  const c = pergunta([passar, opcao(1, 'Conjurar Ezuri, Renegade Leader', [396])])
  const doPainel = opcoesDoPainel(c, passar)
  const orfas = opcoesSemCartaClicavel(c, passar, zonas({ 396: 'Command' }))

  // Esta e a expressao de `okOption` no PromptPanel: so `panelOptions`, sem as
  // orfas. Se alguem juntar as duas listas de novo, este teste cai.
  const ok = doPainel[0] ?? passar
  assert.equal(ok.label, 'Passar', 'o botao grande precisa continuar avancando')
  assert.equal(orfas.length, 1, 'mas a orfa nao pode sumir: ela vai para a lista')
  assert.equal(orfas[0].label, 'Conjurar Ezuri, Renegade Leader')
})

// ---------------------------------------------------------------------------
// Varias opcoes da MESMA carta numa pergunta de dialogo do Forge: escolher o
// modo de um gatilho modal, votar, escolher a magica de um efeito. A ponte poe
// a carta-fonte em objects de cada opcao (GuiPonte.opcaoDe), e o painel as
// tirava esperando o clique na carta. Com a carta no campo nem orfa elas eram:
// o gatilho do Felidar Retreat chegava sem botao nenhum no painel.
// ---------------------------------------------------------------------------

function dialogo(kind: string, options: ChoiceOption[]): ChoiceFrame {
  return { ...pergunta(options), kind }
}

test('tres modos da mesma carta no campo viram tres botoes do painel', () => {
  const CONNECTIONS = 51
  const c = dialogo('pickOne', [
    opcao(0, 'Sell Contraband: crie um Treasure e perca 1 de vida', [CONNECTIONS]),
    opcao(1, 'Buy Information: compre um card e perca 2 de vida', [CONNECTIONS]),
    opcao(2, 'Hire a Mercenary: crie um Shapeshifter 3/2 e perca 3 de vida', [CONNECTIONS]),
  ])
  const painel = opcoesDoPainel(c, null)
  assert.deepEqual(painel.map((o) => o.index), [0, 1, 2], 'o clique na carta nao pode ser o unico gesto')
  // Ja estao no painel: voltar tambem como orfa repetiria os tres botoes.
  assert.deepEqual(opcoesSemCartaClicavel(c, null, zonas({ [CONNECTIONS]: 'Battlefield' })), [])
})

test('modos de carta fora de alcance aparecem uma vez so', () => {
  // Magica modal na pilha: a carta nao e clicavel, e antes os modos voltavam
  // como orfas. Agora vem pelo painel, e a lista de orfas nao os repete.
  const FELIDAR = 52
  const c = dialogo('pickOne', [
    opcao(0, 'Crie uma ficha de Gato 2/2', [FELIDAR]),
    opcao(1, 'Um marcador +1/+1 em cada criatura sua', [FELIDAR]),
    opcao(2, 'Nenhum'),
  ])
  assert.deepEqual(opcoesDoPainel(c, null).map((o) => o.index), [0, 1, 2])
  assert.deepEqual(opcoesSemCartaClicavel(c, null, zonas({ [FELIDAR]: 'Stack' })), [])
})

test('sim e nao sobre a mesma carta viram os dois botoes', () => {
  const c = dialogo('confirm', [opcao(0, 'Sim', [60]), opcao(1, 'Não', [60])])
  assert.deepEqual(opcoesDoPainel(c, null).map((o) => o.label), ['Sim', 'Não'])
})

test('mesma carta fora de pergunta de dialogo continua no clique da carta', () => {
  const CATARACTS = 7
  // Prioridade: as duas "Gerar mana" do Cataracts sao o menuzinho da carta.
  // Virar botao faria a primeira delas tomar o lugar do OK (okOption).
  const passar = opcao(0, 'Passar')
  const prioridade = dialogo('priority', [
    passar,
    opcao(1, 'Gerar mana com Cascading Cataracts: {T}: Add {C}.', [CATARACTS]),
    opcao(2, 'Gerar mana com Cascading Cataracts: {5}, {T}: Add five mana.', [CATARACTS]),
  ])
  assert.deepEqual(opcoesDoPainel(prioridade, passar), [])
  // Ataque a dois planeswalkers do Forge, e o do motor MTGPRO (sem kind) a dois
  // jogadores: o mesmo atacante em duas opcoes, e o gesto e o modo de combate.
  const forge = dialogo('attack', [
    opcao(0, 'Não atacar'),
    opcao(1, 'Atacar Chandra com Goblin Guide', [30]),
    opcao(2, 'Atacar Jace com Goblin Guide', [30]),
  ])
  assert.deepEqual(opcoesDoPainel(forge, null).map((o) => o.index), [0])
  const mtgpro = pergunta([opcao(0, 'Não atacar'), opcao(1, 'Goblin Guide ataca P2', [30]), opcao(2, 'Goblin Guide ataca P3', [30])])
  assert.deepEqual(opcoesDoPainel(mtgpro, null).map((o) => o.index), [0])
})

test('escolher entre cartas diferentes continua no clique da carta', () => {
  // Uma opcao por carta (sacrificar, descartar): a carta acesa e o gesto.
  const c = dialogo('pickOne', [opcao(0, 'Goblin Guide', [30]), opcao(1, 'Mogg Fanatic', [31])])
  assert.deepEqual(opcoesDoPainel(c, null), [])
  // Uma opcao so da carta tambem: "varias da mesma carta" pede pelo menos duas.
  const umaSo = dialogo('pickOne', [opcao(0, 'Crie uma ficha de Gato 2/2', [52]), opcao(1, 'Nenhum')])
  assert.deepEqual(opcoesDoPainel(umaSo, null).map((o) => o.index), [1])
})

// ---------------------------------------------------------------------------
// Criterio estreitado: so DESENVOLVER segura o Auto-Pass. Achado jogando o
// turno 11 — com Arbor Elf e Ezuri no campo, a guarda travava em toda main e
// o botao virava inutil.
// ---------------------------------------------------------------------------

test('habilidade de permanente no campo NAO segura o auto-pass', () => {
  const passar = opcao(0, 'Passar')
  const c = pergunta([
    passar,
    opcao(1, 'Ativar Arbor Elf (habilidade 1) em Forest', [3, 84]),
    opcao(2, 'Ativar Ezuri, Renegade Leader (habilidade 1) em Arbor Elf', [198, 3]),
  ])
  const zona = zonas({ 3: 'Battlefield', 84: 'Battlefield', 198: 'Battlefield' })
  assert.equal(temJogadaReal(c, passar, zona), false, 'essas seguem disponiveis na proxima janela')
  assert.equal(
    autoPassDeveSegurar(c, passar, 'PrecombatMain', MEU_ASSENTO, MEU_ASSENTO, zona),
    false,
    'travar aqui todo turno faz o botao perder a serventia',
  )
})

test('carta da mao SEGURA: terreno e um por turno', () => {
  const passar = opcao(0, 'Passar')
  const c = pergunta([passar, opcao(1, 'Jogar Forest', [23])])
  const zona = zonas({ 23: 'Hand' })
  assert.equal(temJogadaReal(c, passar, zona), true)
  assert.equal(autoPassDeveSegurar(c, passar, 'PrecombatMain', MEU_ASSENTO, MEU_ASSENTO, zona), true)
})

test('comandante na zona de comando SEGURA', () => {
  const passar = opcao(0, 'Passar')
  const c = pergunta([passar, opcao(1, 'Conjurar Ezuri, Renegade Leader', [396])])
  const zona = zonas({ 396: 'Command' })
  assert.equal(temJogadaReal(c, passar, zona), true, 'lancar o comandante desenvolve o jogo')
})

test('mao mais campo juntos: a carta da mao manda', () => {
  const passar = opcao(0, 'Passar')
  const c = pergunta([
    passar,
    opcao(1, 'Ativar Arbor Elf (habilidade 1) em Forest', [3, 84]),
    opcao(2, 'Conjurar Imperious Perfect', [7]),
  ])
  const zona = zonas({ 3: 'Battlefield', 84: 'Battlefield', 7: 'Hand' })
  assert.equal(temJogadaReal(c, passar, zona), true, 'ha uma criatura para descer')
})

test('sem tabela de zonas cai no criterio antigo', () => {
  // Os testes de unidade antigos passam sem a tabela e continuam valendo.
  const passar = opcao(0, 'Passar')
  const c = pergunta([passar, opcao(1, 'Ativar Arbor Elf (habilidade 1)', [3])])
  assert.equal(temJogadaReal(c, passar), true)
})

// ---------------------------------------------------------------------------
// Pergunta nova sem evento no meio. Achado JOGANDO em 11/10/2026: "Nao atacar"
// era aceito pelo servidor (seq 42), mas declarar zero atacantes nao gera
// evento nenhum, entao o servidor nao manda quadro `events` e a pergunta 43
// chega direto. Era o `events` que destravava a fila; sem ele a 43 ficava
// guardada e a tela seguia na 42 ate o prazo de 600s estourar.
// ---------------------------------------------------------------------------

function perguntaDeSeq(seq: number, prompt: string): ChoiceFrame {
  return { type: 'choice', seq, player: 0, prompt, options: [opcao(0, 'Passar')], timeoutMs: 600_000 }
}

test('pergunta de seq nova encerra a que esta na tela', () => {
  const naTela = perguntaDeSeq(42, 'Declarar atacantes')
  const chegou = perguntaDeSeq(43, 'Sua vez de agir')
  assert.equal(encerraPerguntaNaTela(naTela, chegou), true, 'a 42 ja foi respondida, a tela precisa ir para a 43')
})

test('sem pergunta na tela nao ha o que encerrar', () => {
  assert.equal(encerraPerguntaNaTela(null, perguntaDeSeq(43, 'Sua vez de agir')), false)
})

test('a mesma seq de novo nao encerra a pergunta', () => {
  const naTela = perguntaDeSeq(42, 'Declarar atacantes')
  assert.equal(encerraPerguntaNaTela(naTela, perguntaDeSeq(42, 'Declarar atacantes')), false)
})

test('o indice da resposta e o da acao, nao a posicao na lista dobrada', () => {
  // Três Mountains na mão dobram num botão só (`human.rs::dobrar_opcoes`):
  // as ações 1 e 2 somem da lista, e o Bolt, ação 3, fica na POSIÇÃO 2.
  const c = pergunta([
    opcao(0, 'Passar'),
    opcao(1, 'Jogar Mountain', [10, 11, 12]),
    opcao(3, 'Conjurar Lightning Bolt', [20]),
  ])
  assert.equal(opcaoPeloIndice(c, 3)?.label, 'Conjurar Lightning Bolt')
  assert.equal(opcaoPeloIndice(c, 2), null, 'a ação 2 foi dobrada: não existe botão para ela')
  assert.equal(opcaoPeloIndice(null, 0), null)
})

// ---------------------------------------------------------------------------
// Auto Yields respeita a mesma guarda do Auto-Pass (achado V4). Sem ela, Auto
// Yields passava a main com terreno na mao, e com os dois ligados anulava a
// guarda: o Auto-Pass segurava e o Auto Yields respondia "Passar" logo depois.
// ---------------------------------------------------------------------------

/** O pedaço de `GameView` que a guarda lê: passo atual e jogador ativo. */
type Mesa = { step: Step; activePlayer: number }

const MINHA_MAIN: Mesa = { step: 'PrecombatMain', activePlayer: MEU_ASSENTO }

test('auto yields sozinho SEGURA na minha main com terreno na mao', () => {
  const c = pergunta(MINHA_MAIN_COM_JOGADA)
  const zona = zonas({ 23: 'Hand' })
  assert.equal(
    passeAutomatico(c, { autoPass: false, autoYields: true }, MINHA_MAIN, MEU_ASSENTO, zona),
    null,
    'passar aqui custa o terreno do turno, igual ao Auto-Pass',
  )
})

test('auto-pass e auto yields juntos nao anulam a guarda', () => {
  const c = pergunta(MINHA_MAIN_COM_JOGADA)
  const zona = zonas({ 23: 'Hand' })
  assert.equal(
    passeAutomatico(c, { autoPass: true, autoYields: true }, MINHA_MAIN, MEU_ASSENTO, zona),
    null,
    'o Auto-Pass segurou; o Auto Yields nao pode passar por cima',
  )
})

test('auto yields segue passando no turno do oponente', () => {
  const c = pergunta(MINHA_MAIN_COM_JOGADA)
  const turnoDoOutro: Mesa = { step: 'PrecombatMain', activePlayer: OPONENTE }
  assert.equal(
    passeAutomatico(c, { autoPass: false, autoYields: true }, turnoDoOutro, MEU_ASSENTO)?.label,
    'Passar',
  )
})

test('auto yields nunca responde pergunta sem opcao de passar', () => {
  // `ConfirmOptional` ("Sim"/"Nao") e a decisao em si, nao uma janela.
  const c = pergunta([opcao(0, 'Sim'), opcao(1, 'Não')])
  const fimDoTurno: Mesa = { step: 'End', activePlayer: OPONENTE }
  assert.equal(passeAutomatico(c, { autoPass: true, autoYields: true }, fimDoTurno, MEU_ASSENTO), null)
})

test('nenhum modo ligado nao responde nada', () => {
  const vazia = pergunta([opcao(0, 'Passar'), opcao(1, 'Conceder')])
  assert.equal(passeAutomatico(vazia, { autoPass: false, autoYields: false }, MINHA_MAIN, MEU_ASSENTO), null)
})

test('sem mesa e sem pergunta nao quebra', () => {
  // `view` ainda nao chegou: sem passo nem jogador ativo nao ha como segurar,
  // entao a janela com "Passar" segue sendo passada, como antes.
  const vazia = pergunta([opcao(0, 'Passar')])
  assert.equal(passeAutomatico(vazia, { autoPass: false, autoYields: true }, null, MEU_ASSENTO)?.index, 0)
  assert.equal(passeAutomatico(null, { autoPass: true, autoYields: true }, null, MEU_ASSENTO), null)
})
