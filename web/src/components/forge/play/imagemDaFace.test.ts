import assert from 'node:assert/strict'
import { test } from 'node:test'
import { carregamentoDaImpressa, cartaDoReserva, estadoDaImagem, reservaDaFace } from './imagemDaFace.ts'
import type { EstadoDaImagem } from './imagemDaFace.ts'
import type { CardView } from '../../../types/protocol.ts'

const RECORTE = 'https://cards.scryfall.io/art_crop/front/b/7/b7c1.jpg?1785981659'
const IMPRESSA = 'https://cards.scryfall.io/normal/front/b/7/b7c1.jpg?1785981659'
const NADA_RESOLVIDO: ReadonlyMap<string, EstadoDaImagem> = new Map()

/**
 * As imagens que uma `CardFace` pede ao CDN: a impressa sempre que há URL
 * (a `<img>` da face), e o recorte de arte só quando o reserva (a carta
 * montada) monta a foto.
 */
function pedidos(impressa: string | null, estado: EstadoDaImagem): string[] {
  const urls: string[] = []
  if (impressa !== null) urls.push(impressa)
  if (reservaDaFace(impressa, estado) === 'comFoto') urls.push(RECORTE)
  return urls
}

// Achado IMG-DOBRADA: com a impressa a caminho, o reserva buscava o art_crop
// junto, e as duas disputavam a banda (20 imagens para 10 cartas).
test('impressa a caminho: a carta pede uma imagem so, nao duas', () => {
  assert.deepEqual(pedidos(IMPRESSA, 'loading'), [IMPRESSA])
  assert.equal(reservaDaFace(IMPRESSA, 'loading'), 'semFoto')
})

// O lote de `artLookup.ts` volta e a URL passa de null para a impressa. O
// estado guardado ainda e o da URL nula ('failed'): sem ler o estado pela URL
// atual, esse render montaria a foto do reserva, e o pedido ja teria saido.
test('URL acabou de resolver: o reserva nao monta a foto nem por um render', () => {
  const estado = estadoDaImagem({ url: null, estado: 'failed' }, IMPRESSA, NADA_RESOLVIDO)
  assert.equal(estado, 'loading')
  assert.deepEqual(pedidos(IMPRESSA, estado), [IMPRESSA])
})

test('estado de outra URL nao vale para a atual; o desfecho ja conhecido vale', () => {
  const outra = 'https://cards.scryfall.io/normal/front/a/1/a1.jpg'
  assert.equal(estadoDaImagem({ url: outra, estado: 'ready' }, IMPRESSA, NADA_RESOLVIDO), 'loading')
  assert.equal(estadoDaImagem({ url: null, estado: 'failed' }, IMPRESSA, new Map([[IMPRESSA, 'ready']])), 'ready')
  assert.equal(estadoDaImagem({ url: IMPRESSA, estado: 'failed' }, IMPRESSA, NADA_RESOLVIDO), 'failed')
  assert.equal(estadoDaImagem({ url: IMPRESSA, estado: 'loading' }, null, NADA_RESOLVIDO), 'failed')
})

// Sem impressa (arte local, face de tras com a arte da frente, nome fora do
// catalogo) ou com ela quebrada, o recorte e a unica foto que a carta tem.
test('sem impressa, ou com ela quebrada, o reserva volta a buscar o recorte', () => {
  assert.deepEqual(pedidos(null, 'failed'), [RECORTE])
  assert.equal(reservaDaFace(IMPRESSA, 'failed'), 'comFoto')
})

test('impressa pronta: o reserva sai de cena', () => {
  assert.equal(reservaDaFace(IMPRESSA, 'ready'), 'nenhum')
  assert.deepEqual(pedidos(IMPRESSA, 'ready'), [IMPRESSA])
})

// `loading="lazy"` no Chromium so pede depois do layout, e com prioridade
// baixa. Mao e campo estao sempre a vista; listas e paineis continuam lazy.
test('mao e campo baixam ja, com prioridade alta; o resto continua lazy', () => {
  assert.deepEqual(carregamentoDaImpressa(true), { loading: 'eager', fetchPriority: 'high' })
  assert.deepEqual(carregamentoDaImpressa(false), { loading: 'lazy', fetchPriority: 'auto' })
})

function carta(parcial: Partial<CardView>): CardView {
  return {
    id: 7, name: 'Burnwillow Clearing',
    manaCost: null, manaValue: 0, typeLine: 'Land', oracleText: null, flavorText: null, colors: 0,
    power: null, toughness: null, basePower: null, baseToughness: null, loyalty: null,
    damage: 0, tapped: false, faceDown: false, summoningSick: false,
    attacking: null, blocking: [], blockedBy: [], counters: [], keywords: [],
    attachedTo: null, attachments: [], isToken: false, controller: 0, owner: 0,
    zone: 'Battlefield', artKey: 'Burnwillow Clearing', rarity: null, setCode: null,
    isLegalTarget: false, isActionable: false, isCommander: false, commanderTax: null,
    ...parcial,
  }
}

// Pedido P7-VERSO: virada, a carta sem impressa (o reserva) girava por conta
// propria e, em `fill`, caia na regra da mesa de Commander (`card.css`,
// `.mtgc--fill.mtgc--tapped`: vaga 7:5, carta a 5/7 do tamanho), um padrao
// diferente da impressa ao lado. Quem gira e a camada da `CardFace`, com o
// pivo e o tamanho da impressa; o reserva vai sempre de pe dentro dela.
test('carta virada: o reserva vai de pe, quem gira e a camada da face', () => {
  const virada = carta({ tapped: true, damage: 1, counters: [['P1P1', 2]] })
  const reserva = cartaDoReserva(virada)
  assert.equal(reserva.tapped, false)
  assert.deepEqual({ ...reserva, tapped: true }, virada)
  // A virada que chega nao e alterada: e a mesma referencia do quadro.
  assert.equal(virada.tapped, true)
})

test('carta de pe: o reserva usa a mesma referencia, sem objeto novo', () => {
  const dePe = carta({})
  assert.equal(cartaDoReserva(dePe), dePe)
})
