import assert from 'node:assert/strict'
import { test } from 'node:test'

import {
  GRAVACAO_EM_DIA,
  RESERVA_TEXTO_FOCO,
  criarAnuncioDeAdicao,
  deCatalogo,
  deResumo,
  direcaoDaMudanca,
  fracaoDaBarra,
  fracaoDoMedidor,
  gravacaoAposEditar,
  gravacaoAposSalvar,
  larguraDaCartaEmFoco,
  pilulaDaBarra,
  proximaCartaEmFoco,
  proximoFocoPreso,
  rotuloDoGrupo,
  textoDoTotal,
  tintaDaLetraDeMana,
} from './editorVisual.ts'
import type { CartaDaPrevia } from './editorVisual.ts'

const BOLT: CartaDaPrevia = {
  nome: 'Lightning Bolt',
  manaCost: '{R}',
  typeLine: 'Instant',
  oracleText: 'Lightning Bolt deals 3 damage to any target.',
  imageNormal: 'https://cards.scryfall.io/normal/bolt.jpg',
  playable: true,
  unsupportedReason: null,
}

test('rotulo do grupo vai para o plural na ordem de TIPOS_CONTADOS', () => {
  assert.equal(rotuloDoGrupo('Criatura'), 'Criaturas')
  assert.equal(rotuloDoGrupo('Instantâneo'), 'Instantâneos')
  assert.equal(rotuloDoGrupo('Feitiço'), 'Feitiços')
  assert.equal(rotuloDoGrupo('Encantamento'), 'Encantamentos')
  assert.equal(rotuloDoGrupo('Artefato'), 'Artefatos')
  assert.equal(rotuloDoGrupo('Planeswalker'), 'Planeswalkers')
  assert.equal(rotuloDoGrupo('Terreno'), 'Terrenos')
  assert.equal(rotuloDoGrupo('Outro'), 'Outros')
})

test('carta em foco nunca passa do nativo, mesmo com caixa enorme', () => {
  assert.equal(larguraDaCartaEmFoco(2000, 3000), 488)
})

test('carta em foco cabe na altura, descontando a reserva do texto', () => {
  // Caixa de 400 x 460: altura util = 460 - 2*20 - reserva.
  const util = 460 - 40 - RESERVA_TEXTO_FOCO
  const esperada = Math.floor((util * 488) / 680)
  assert.equal(larguraDaCartaEmFoco(400, 460), esperada)
  assert.ok(esperada < 400 - 40, 'a altura e que limita neste caso')
})

test('carta em foco cabe na largura quando a coluna e estreita', () => {
  assert.equal(larguraDaCartaEmFoco(240, 2000), 240 - 40)
})

test('carta em foco tem piso, e caixa invalida cai no piso', () => {
  assert.equal(larguraDaCartaEmFoco(10, 10), 96)
  assert.equal(larguraDaCartaEmFoco(Number.NaN, 500), 96)
  assert.equal(larguraDaCartaEmFoco(0, 0), 96)
})

test('foco preso: Tab no ultimo volta ao primeiro, Shift+Tab no primeiro vai ao ultimo', () => {
  assert.equal(proximoFocoPreso(4, 5, false), 0)
  assert.equal(proximoFocoPreso(0, 5, true), 4)
})

test('foco preso: no meio deixa o navegador andar', () => {
  assert.equal(proximoFocoPreso(2, 5, false), null)
  assert.equal(proximoFocoPreso(2, 5, true), null)
})

test('foco preso: foco fora da lista entra pela ponta certa', () => {
  assert.equal(proximoFocoPreso(-1, 3, false), 0)
  assert.equal(proximoFocoPreso(-1, 3, true), 2)
})

test('foco preso: sem nada focavel nao ha para onde ir', () => {
  assert.equal(proximoFocoPreso(-1, 0, false), null)
})

test('medidor e fracao entre 0 e 1, presa no alvo', () => {
  assert.equal(fracaoDoMedidor(30, 60), 0.5)
  assert.equal(fracaoDoMedidor(0, 60), 0)
  assert.equal(fracaoDoMedidor(75, 60), 1)
  assert.equal(fracaoDoMedidor(10, 0), 1, 'alvo zero conta como um')
})

test('barra da curva e proporcional ao maior total', () => {
  assert.equal(fracaoDaBarra(4, 8), 0.5)
  assert.equal(fracaoDaBarra(0, 8), 0)
  assert.equal(fracaoDaBarra(8, 8), 1)
  assert.equal(fracaoDaBarra(3, 0), 1, 'maior zero nao divide por zero')
})

test('letra sobre mana escura so no preto; nas outras, tinta escura', () => {
  assert.equal(tintaDaLetraDeMana('B'), 'clara')
  for (const letra of ['W', 'U', 'R', 'G']) assert.equal(tintaDaLetraDeMana(letra), 'escura')
  assert.equal(tintaDaLetraDeMana('b'), 'clara', 'aceita minuscula')
})

test('direcao da mudanca diz se subiu, desceu ou ficou', () => {
  assert.equal(direcaoDaMudanca(2, 3), 1)
  assert.equal(direcaoDaMudanca(3, 2), -1)
  assert.equal(direcaoDaMudanca(3, 3), 0)
  assert.equal(direcaoDaMudanca(undefined, 3), 0, 'primeiro valor nao tem direcao')
})

test('total do baralho diz o alvo e a reserva quando existe', () => {
  assert.equal(textoDoTotal(36, 60, 0), '36 de 60 cartas')
  assert.equal(textoDoTotal(60, 60, 15), '60 de 60 cartas · reserva 15')
  assert.equal(textoDoTotal(1, 100, 0), '1 de 100 cartas')
})

test('carta em foco e pegajosa: sair da linha nao apaga, outra carta substitui', () => {
  assert.equal(proximaCartaEmFoco(null, null), null)
  assert.equal(proximaCartaEmFoco(null, BOLT), BOLT)
  assert.equal(proximaCartaEmFoco(BOLT, null), BOLT)
  const outra = { ...BOLT, nome: 'Shock' }
  assert.equal(proximaCartaEmFoco(BOLT, outra), outra)
})

test('deResumo e deCatalogo levam os mesmos campos para a carta em foco', () => {
  const doResumo = deResumo({
    name: 'Lightning Bolt',
    manaCost: '{R}',
    typeLine: 'Instant',
    oracleText: 'texto',
    imageNormal: null,
    playable: false,
    unsupportedReason: 'sem script',
  } as Parameters<typeof deResumo>[0])
  assert.deepEqual(doResumo, {
    nome: 'Lightning Bolt',
    manaCost: '{R}',
    typeLine: 'Instant',
    oracleText: 'texto',
    imageNormal: null,
    playable: false,
    unsupportedReason: 'sem script',
  })
  const doCatalogo = deCatalogo({
    nome: 'Raio',
    manaCost: '{R}',
    typeLine: 'Instant',
    oracleText: '',
    imageNormal: 'x.jpg',
    playable: true,
    unsupportedReason: null,
  } as Parameters<typeof deCatalogo>[0])
  assert.equal(doCatalogo.nome, 'Raio')
  assert.equal(doCatalogo.imageNormal, 'x.jpg')
})

test('a adição se anuncia uma vez só, mesmo com a linha remontando', () => {
  const anunciar = criarAnuncioDeAdicao()
  assert.equal(anunciar(1), true, 'adição nova')
  assert.equal(anunciar(1), false, 'mesma marca: Lista -> Grade -> Lista')
  assert.equal(anunciar(3), true, 'adição seguinte')
  assert.equal(anunciar(2), false, 'marca antiga voltando (carta movida e devolvida)')
  assert.equal(criarAnuncioDeAdicao()(1), true, 'cada lista tem a própria memória')
})

test('editar depois de salvar troca o recado de salvo por "alterações não salvas"', () => {
  const salvo = gravacaoAposSalvar({ ok: true, erro: null }, 'Goblins', 1)
  assert.equal(salvo.salvo, true)
  const antes = pilulaDaBarra(salvo)
  assert.equal(antes.tipo, 'aviso')
  assert.equal(antes.tipo === 'aviso' && antes.aviso.tom, 'sucesso')

  assert.deepEqual(pilulaDaBarra(gravacaoAposEditar()), { tipo: 'nao-salvo' })
})

test('salvar com erro mostra o erro inteiro e o baralho continua não salvo', () => {
  const erro = 'não deu para gravar no navegador: QuotaExceededError: o armazenamento local encheu'
  const falhou = gravacaoAposSalvar({ ok: false, erro }, 'Goblins', 2)
  assert.equal(falhou.salvo, false)
  assert.deepEqual(pilulaDaBarra(falhou), {
    tipo: 'aviso',
    aviso: { texto: erro, tom: 'derrota', marca: 2 },
  })
  const semTexto = gravacaoAposSalvar({ ok: false, erro: null }, 'Goblins', 3)
  assert.equal(semTexto.aviso?.texto, 'não deu para gravar no navegador')
})

test('baralho em dia (aberto, novo) não mostra pílula', () => {
  assert.deepEqual(pilulaDaBarra(GRAVACAO_EM_DIA), { tipo: 'nada' })
})
