import assert from 'node:assert/strict'
import { test } from 'node:test'

import {
  CARTAS_DA_VITRINE,
  CENTRAL_MAX_PX,
  CENTRAL_MIN_PX,
  LATERAL_MAX_PX,
  ROTACAO_LATERAL_GRAUS,
  creditoDaArte,
  idDaImagemScryfall,
  indicesDoLeque,
  opacidadeDoLeque,
  poseDoLeque,
  proximoIndice,
  tamanhosDaVitrine,
  trioPronto,
} from './vitrine.ts'
import type { EstadoImagem } from './vitrine.ts'

const BOLAS = CARTAS_DA_VITRINE[0]
const URL_BOLAS =
  'https://cards.scryfall.io/normal/front/c/5/c5408607-af8f-48fe-bc40-32828d1976de.jpg?1783913282'

test('o leque de abertura e o do desenho: Ezuri, Nicol Bolas e Ayara', () => {
  const { esquerda, centro, direita } = indicesDoLeque(0, CARTAS_DA_VITRINE.length)
  assert.equal(CARTAS_DA_VITRINE[esquerda].nome, 'Ezuri, Renegade Leader')
  assert.equal(CARTAS_DA_VITRINE[centro].nome, 'Nicol Bolas, Dragon-God')
  assert.equal(CARTAS_DA_VITRINE[direita].nome, 'Ayara, First of Locthwain')
})

test('as cinco cartas sao distintas e cada uma tem impressao e artista', () => {
  const nomes = new Set(CARTAS_DA_VITRINE.map((c) => c.nome))
  assert.equal(nomes.size, CARTAS_DA_VITRINE.length)
  for (const carta of CARTAS_DA_VITRINE) {
    assert.match(carta.impressao, /^[0-9a-f-]{36}$/)
    assert.ok(carta.artista.length > 0)
  }
})

test('indices do leque dao a volta nas duas pontas', () => {
  assert.deepEqual(indicesDoLeque(4, 5), { esquerda: 3, centro: 4, direita: 0 })
  assert.deepEqual(indicesDoLeque(-1, 5), { esquerda: 3, centro: 4, direita: 0 })
  assert.deepEqual(indicesDoLeque(7, 5), { esquerda: 1, centro: 2, direita: 3 })
  assert.deepEqual(indicesDoLeque(0, 0), { esquerda: 0, centro: 0, direita: 0 })
  assert.deepEqual(indicesDoLeque(Number.NaN, 5), { esquerda: 4, centro: 0, direita: 1 })
})

test('proximo indice avanca e volta ao comeco', () => {
  assert.equal(proximoIndice(0, 5), 1)
  assert.equal(proximoIndice(4, 5), 0)
  assert.equal(proximoIndice(0, 0), 0)
})

test('trio pronto espera so as tres imagens do leque pedido', () => {
  const estados: EstadoImagem[] = ['pronta', 'pronta', 'carregando', 'carregando', 'pronta']
  // Centro 0: vagas 4, 0 e 1 — todas prontas.
  assert.equal(trioPronto(0, estados), true)
  // Centro 1: vagas 0, 1 e 2 — a 2 ainda carrega.
  assert.equal(trioPronto(1, estados), false)
})

test('imagem que falhou ou sem URL nao segura a troca', () => {
  const estados: EstadoImagem[] = ['falhou', 'sem-url', 'pronta', 'pronta', 'pronta']
  assert.equal(trioPronto(1, estados), true)
  assert.equal(trioPronto(0, []), false)
})

test('id da impressao sai da URL do CDN com ou sem marca de versao', () => {
  assert.equal(idDaImagemScryfall(URL_BOLAS), BOLAS.impressao)
  assert.equal(
    idDaImagemScryfall(
      'https://cards.scryfall.io/art_crop/front/c/5/c5408607-af8f-48fe-bc40-32828d1976de.jpg',
    ),
    BOLAS.impressao,
  )
  assert.equal(idDaImagemScryfall(null), null)
  assert.equal(idDaImagemScryfall('/api/art/menu-bolas'), null)
  assert.equal(
    idDaImagemScryfall('https://api.scryfall.com/cards/named?exact=x&format=image'),
    null,
  )
})

test('credito so aparece quando a imagem e a impressao conferida', () => {
  assert.equal(creditoDaArte(URL_BOLAS, BOLAS), 'Raymond Swanland')
  const outraImpressao =
    'https://cards.scryfall.io/normal/front/a/b/ab000000-0000-0000-0000-000000000000.jpg'
  assert.equal(creditoDaArte(outraImpressao, BOLAS), null)
  assert.equal(creditoDaArte(null, BOLAS), null)
})

test('caixa grande fica no tamanho do desenho, nunca acima', () => {
  assert.deepEqual(tamanhosDaVitrine(1400, 1000), {
    central: CENTRAL_MAX_PX,
    lateral: LATERAL_MAX_PX,
  })
  assert.deepEqual(tamanhosDaVitrine(10_000, 10_000), {
    central: CENTRAL_MAX_PX,
    lateral: LATERAL_MAX_PX,
  })
})

test('caixa estreita ou baixa encolhe as cartas na proporcao do desenho', () => {
  const estreita = tamanhosDaVitrine(650, 1000)
  assert.ok(estreita !== null)
  assert.equal(estreita.central, 250)
  assert.equal(estreita.lateral, Math.round((250 * LATERAL_MAX_PX) / CENTRAL_MAX_PX))

  const baixa = tamanhosDaVitrine(2000, 500)
  assert.ok(baixa !== null)
  assert.ok(baixa.central < CENTRAL_MAX_PX)
  // Carta + legenda cabem na altura dada.
  assert.ok(baixa.central * (680 / 488) * 1.08 + 112 <= 500)
})

test('sem espaco para carta legivel a vitrine sai de cena', () => {
  assert.equal(tamanhosDaVitrine(CENTRAL_MIN_PX * 2, 1000), null)
  assert.equal(tamanhosDaVitrine(1000, 200), null)
  assert.equal(tamanhosDaVitrine(0, 800), null)
  assert.equal(tamanhosDaVitrine(Number.NaN, 800), null)
})

test('leque fechado e um monte centrado, menor e um pouco abaixo', () => {
  assert.equal(poseDoLeque('centro', 0), 'translate3d(0%, 5%, 0) scale(0.94)')
  assert.equal(
    poseDoLeque('esquerda', 0),
    'translate3d(0%, 5%, 0) rotate(0deg) scale(0.94)',
  )
})

test('leque aberto gira as laterais 9 graus em sentidos opostos', () => {
  assert.equal(poseDoLeque('centro', 1), 'translate3d(0%, 0%, 0) scale(1)')
  assert.equal(
    poseDoLeque('esquerda', 1),
    `translate3d(-92%, -3%, 0) rotate(-${ROTACAO_LATERAL_GRAUS}deg) scale(1)`,
  )
  assert.equal(
    poseDoLeque('direita', 1),
    `translate3d(92%, -3%, 0) rotate(${ROTACAO_LATERAL_GRAUS}deg) scale(1)`,
  )
})

test('a mola passa do ponto sem disparar nem ampliar a carta', () => {
  const passou = poseDoLeque('direita', 1.1)
  assert.match(passou, /rotate\(9\.9deg\) scale\(1\)$/)
  const disparou = poseDoLeque('direita', 50)
  assert.match(disparou, /rotate\(10\.35deg\) scale\(1\)$/)
  assert.equal(poseDoLeque('centro', Number.NaN), poseDoLeque('centro', 0))
})

test('a central acende antes das laterais', () => {
  assert.equal(opacidadeDoLeque('centro', 0), 0)
  assert.equal(opacidadeDoLeque('esquerda', 0.15), 0)
  assert.ok(opacidadeDoLeque('centro', 0.3) > opacidadeDoLeque('direita', 0.3))
  assert.equal(opacidadeDoLeque('centro', 1), 1)
  assert.equal(opacidadeDoLeque('direita', 1.1), 1)
})
