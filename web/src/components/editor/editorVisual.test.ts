import assert from 'node:assert/strict'
import { test } from 'node:test'

import {
  FOLGA_FOCO,
  GRAVACAO_EM_DIA,
  RESERVA_TEXTO_EMPILHADO,
  TEXTO_MIN_AO_LADO,
  VAO_FOCO,
  criarAnuncioDeAdicao,
  deCatalogo,
  deResumo,
  direcaoDaMudanca,
  fracaoDaBarra,
  fracaoDoMedidor,
  geometriaDaPrevia,
  gravacaoAposEditar,
  gravacaoAposSalvar,
  linhaDeApoioDaPrevia,
  pilulaDaBarra,
  poderEResistencia,
  proximaCartaEmFoco,
  proximoFocoPreso,
  resumoDaPrevia,
  rotuloDoGrupo,
  textoDoTotal,
  tintaDaLetraDeMana,
} from './editorVisual.ts'
import type { CartaDaPrevia } from './editorVisual.ts'

const BOLT: CartaDaPrevia = {
  oracleId: 'bolt-oracle',
  nome: 'Lightning Bolt',
  manaCost: '{R}',
  manaValue: 1,
  colors: ['R'],
  typeLine: 'Instant',
  rarity: 'common',
  setCode: 'm10',
  oracleText: 'Lightning Bolt deals 3 damage to any target.',
  power: null,
  toughness: null,
  imageArtCrop: 'https://cards.scryfall.io/art_crop/bolt.jpg',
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

// Painéis medidos no navegador (largura x altura do "Carta em foco").
const PAINEL_1280 = [358, 283] as const
const PAINEL_1600 = [454, 368] as const
const PAINEL_1920 = [550, 452] as const
const PAINEL_CELULAR = [348, 540] as const

test('carta em foco nunca passa do nativo, mesmo com caixa enorme', () => {
  const g = geometriaDaPrevia(3000, 2000)
  assert.equal(g.largura, 488)
  assert.equal(g.altura, 680)
})

test('painel do desktop e mais largo que alto: a carta vai ao lado do texto', () => {
  for (const [largura, altura] of [PAINEL_1280, PAINEL_1600, PAINEL_1920]) {
    const g = geometriaDaPrevia(largura, altura)
    assert.equal(g.arranjo, 'lado', `${largura}x${altura}`)
    assert.ok(
      g.largura + VAO_FOCO + TEXTO_MIN_AO_LADO + FOLGA_FOCO * 2 <= largura,
      `o texto ao lado fica com pelo menos ${TEXTO_MIN_AO_LADO}px em ${largura}x${altura}`,
    )
    assert.ok(g.altura <= altura - FOLGA_FOCO * 2, `a carta cabe na altura em ${largura}x${altura}`)
  }
})

test('ao lado, a carta ganha da prévia empilhada antiga em todo desktop', () => {
  // A conta antiga: reserva de 92px embaixo da carta para o texto.
  const antiga = (largura: number, altura: number): number =>
    Math.min(largura - 40, Math.floor(((altura - 40 - 92) * 488) / 680))
  for (const [largura, altura] of [PAINEL_1280, PAINEL_1600, PAINEL_1920]) {
    assert.ok(geometriaDaPrevia(largura, altura).largura > antiga(largura, altura), `${largura}x${altura}`)
  }
})

test('painel baixo e largo: a altura e que limita a carta, e ela toma a altura inteira', () => {
  const [largura, altura] = PAINEL_1920
  const g = geometriaDaPrevia(largura, altura)
  assert.equal(g.largura, Math.floor(((altura - FOLGA_FOCO * 2) * 488) / 680))
})

test('coluna estreita e alta do celular empilha, porque ao lado a carta viraria selo', () => {
  const [largura, altura] = PAINEL_CELULAR
  const g = geometriaDaPrevia(largura, altura)
  assert.equal(g.arranjo, 'pilha')
  const util = altura - FOLGA_FOCO * 2 - VAO_FOCO - RESERVA_TEXTO_EMPILHADO
  assert.equal(g.largura, Math.floor((util * 488) / 680))
})

test('a altura da carta segue a proporcao da imagem nativa', () => {
  for (const [largura, altura] of [PAINEL_1280, PAINEL_1600, PAINEL_1920, PAINEL_CELULAR]) {
    const g = geometriaDaPrevia(largura, altura)
    assert.equal(g.altura, Math.round((g.largura * 680) / 488))
  }
})

test('carta em foco tem piso, e caixa invalida cai no piso', () => {
  assert.equal(geometriaDaPrevia(10, 10).largura, 96)
  assert.equal(geometriaDaPrevia(Number.NaN, 500).largura, 96)
  assert.equal(geometriaDaPrevia(0, 0).largura, 96)
})

test('linha de apoio junta tipo e colecao, e some com o que estiver vazio', () => {
  assert.equal(linhaDeApoioDaPrevia({ typeLine: 'Creature — Goblin', setCode: 'm21' }), 'Creature — Goblin · M21')
  assert.equal(linhaDeApoioDaPrevia({ typeLine: 'Land', setCode: '' }), 'Land')
  assert.equal(linhaDeApoioDaPrevia({ typeLine: '', setCode: 'tdm' }), 'TDM')
  assert.equal(linhaDeApoioDaPrevia({ typeLine: '  ', setCode: '' }), '')
})

test('P/T so aparece com os dois numeros, e zero e numero', () => {
  assert.equal(poderEResistencia({ power: 2, toughness: 3 }), '2/3')
  assert.equal(poderEResistencia({ power: 0, toughness: 1 }), '0/1')
  assert.equal(poderEResistencia({ power: null, toughness: null }), null)
  assert.equal(poderEResistencia({ power: 3, toughness: null }), null)
})

test('a carta em foco volta para a forma do fio sem perder campo', () => {
  const resumo = resumoDaPrevia(BOLT)
  assert.deepEqual(deResumo(resumo), BOLT)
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
  const goblin = {
    oracleId: 'goblin-oracle',
    manaCost: '{R}',
    manaValue: 1,
    colors: ['R'],
    typeLine: 'Creature — Goblin',
    rarity: 'uncommon',
    setCode: 'zen',
    oracleText: 'Haste',
    power: 2,
    toughness: 2,
    imageArtCrop: null,
    imageNormal: 'x.jpg',
    playable: true,
    unsupportedReason: null,
  }
  const doResumo = deResumo({ ...goblin, name: 'Goblin Guide' })
  const doCatalogo = deCatalogo({
    ...goblin,
    chave: 'goblin-oracle',
    nome: 'Goblin Guide',
    colorIdentity: ['R'],
    legalities: {},
  })
  assert.deepEqual(doCatalogo, doResumo)
  assert.equal(doResumo.power, 2)
  assert.equal(doResumo.setCode, 'zen')
})

test('do baralho, a prévia leva a arte e o acabamento escolhidos', () => {
  const carta = {
    chave: 'bolt',
    oracleId: 'bolt',
    nome: 'Lightning Bolt',
    manaCost: '{R}',
    manaValue: 1,
    colors: ['R'],
    colorIdentity: ['R'],
    typeLine: 'Instant',
    rarity: 'common',
    setCode: 'm11',
    playable: true,
    unsupportedReason: null,
    imageArtCrop: null,
    imageNormal: 'https://cards.scryfall.io/normal/front/a/a/catalogo.jpg',
    oracleText: '',
    legalities: {},
  }
  const escolhida = 'https://cards.scryfall.io/normal/front/b/b/galaxy.jpg'
  const foco = deCatalogo(carta, { imagemEscolhida: escolhida, acabamento: 'galaxyfoil' })
  assert.equal(foco.imageNormal, escolhida)
  assert.equal(foco.acabamento, 'galaxyfoil')
  // Sem escolha, a do catálogo e nenhum brilho.
  const semEscolha = deCatalogo(carta, { imagemEscolhida: null, acabamento: null })
  assert.equal(semEscolha.imageNormal, carta.imageNormal)
  assert.equal(semEscolha.acabamento, null)
})

test('carta de baralho salvo antes do P/T existir chega sem P/T, nao com 0/0', () => {
  const antiga = deCatalogo({
    chave: 'x',
    oracleId: null,
    nome: 'Raio',
    manaCost: '{R}',
    manaValue: 1,
    colors: ['R'],
    colorIdentity: ['R'],
    typeLine: 'Creature — Elemental',
    rarity: 'common',
    setCode: 'm10',
    playable: true,
    unsupportedReason: null,
    imageArtCrop: null,
    imageNormal: null,
    oracleText: '',
    legalities: {},
  })
  assert.equal(antiga.power, null)
  assert.equal(antiga.toughness, null)
  assert.equal(poderEResistencia(antiga), null)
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
