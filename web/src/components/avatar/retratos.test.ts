import assert from 'node:assert/strict'
import { test } from 'node:test'

import {
  ASPECTO_DO_ART_CROP,
  ENQUADRAMENTO_CENTRAL,
  arrastarEnquadramento,
  chaveDoAssento,
  comandantePedido,
  ehChaveDeRetrato,
  escolherRetrato,
  lerRetratosSalvos,
  limitarEnquadramento,
  mudarZoom,
  nomeDoComandante,
  ordenarPorNome,
  posicaoDaImagem,
  recorteEmPixels,
  rotuloDaChave,
} from './retratos.ts'
import type { RetratoVisivel } from './retratos.ts'

// Pedido do usuário em 12/10/2026: trocar a própria foto e a dos adversários,
// e que fique salvo. O seu retrato segue você; o do adversário é da cadeira.

const ARTE = 'https://cards.scryfall.io/art_crop/front/6/1/6139a45d-ebc7-4bca-8c13-73c85ea5fe0d.jpg'
/** `art_crop` do Scryfall: 626 x 457. */
const ASPECTO_ARTE = 626 / 457

test('o humano tem a chave voce em qualquer cadeira; o bot, a da cadeira', () => {
  assert.equal(chaveDoAssento(0, true), 'voce')
  assert.equal(chaveDoAssento(2, true), 'voce')
  assert.equal(chaveDoAssento(0, false), 'assento-1')
  assert.equal(chaveDoAssento(3, false), 'assento-4')
  assert.equal(rotuloDaChave('voce'), 'Você')
  assert.equal(rotuloDaChave('assento-3'), 'Jogador 3')
})

test('chave fora da mesa de 4 nao e chave', () => {
  assert.equal(ehChaveDeRetrato('assento-4'), true)
  assert.equal(ehChaveDeRetrato('assento-5'), false)
  assert.equal(ehChaveDeRetrato('assento-0'), false)
  assert.equal(ehChaveDeRetrato('__proto__'), false)
})

test('leitura do armazenamento descarta lixo sem jogar erro', () => {
  assert.deepEqual(lerRetratosSalvos(null), {})
  assert.deepEqual(lerRetratosSalvos('{nao e json'), {})
  assert.deepEqual(lerRetratosSalvos('[1,2]'), {})
  assert.deepEqual(lerRetratosSalvos('"texto"'), {})
})

test('leitura guarda foto e arte validas e recusa url de fora do Scryfall', () => {
  const bruto = JSON.stringify({
    voce: { tipo: 'foto', versao: 3 },
    'assento-2': { tipo: 'arte', url: ARTE, nome: 'Goblin', aspecto: ASPECTO_ARTE, enquadramento: { cx: 0.5, cy: 0.5, zoom: 1 } },
    'assento-3': { tipo: 'arte', url: 'https://evil.example/x.jpg', nome: 'x', aspecto: 1, enquadramento: ENQUADRAMENTO_CENTRAL },
    'assento-4': { tipo: 'arte', url: 'javascript:alert(1)', nome: 'x', aspecto: 1, enquadramento: ENQUADRAMENTO_CENTRAL },
    intruso: { tipo: 'foto', versao: 1 },
  })
  const lidos = lerRetratosSalvos(bruto)
  assert.deepEqual(Object.keys(lidos).sort(), ['assento-2', 'voce'])
  assert.deepEqual(lidos.voce, { tipo: 'foto', versao: 3 })
  assert.equal(lidos['assento-2']?.tipo, 'arte')
})

test('arte com enquadramento fora da imagem volta para dentro na leitura', () => {
  const bruto = JSON.stringify({
    'assento-2': { tipo: 'arte', url: ARTE, nome: 'G', aspecto: ASPECTO_ARTE, enquadramento: { cx: 0, cy: 0.5, zoom: 1 } },
  })
  const arte = lerRetratosSalvos(bruto)['assento-2']
  assert.ok(arte !== undefined && arte.tipo === 'arte')
  // Zoom 1 numa paisagem: o quadrado ocupa 457/626 da largura, então o centro
  // não pode ficar a menos de metade disso da borda.
  assert.ok(Math.abs(arte.enquadramento.cx - 457 / 626 / 2) < 1e-9)
})

test('zoom fica entre 1 e 4', () => {
  assert.equal(mudarZoom(ENQUADRAMENTO_CENTRAL, 1, 0.3).zoom, 1)
  assert.equal(mudarZoom(ENQUADRAMENTO_CENTRAL, 1, 9).zoom, 4)
})

test('foto quadrada em zoom 1 nao se move: nao ha sobra para arrastar', () => {
  const e = arrastarEnquadramento(ENQUADRAMENTO_CENTRAL, 1, 0.4, -0.4)
  assert.deepEqual(e, ENQUADRAMENTO_CENTRAL)
})

test('arrastar para a direita mostra o lado esquerdo da imagem', () => {
  const e = arrastarEnquadramento({ cx: 0.5, cy: 0.5, zoom: 2 }, 1, 0.1, 0)
  assert.ok(e.cx < 0.5)
  assert.equal(e.cy, 0.5)
})

test('imagem nunca estica: largura/altura mantem o aspecto', () => {
  for (const aspecto of [ASPECTO_ARTE, 0.75, 1]) {
    const p = posicaoDaImagem(aspecto, { cx: 0.5, cy: 0.5, zoom: 1.5 })
    const razao = parseFloat(p.width) / parseFloat(p.height)
    assert.ok(Math.abs(razao - aspecto) < 0.01, `aspecto ${aspecto} virou ${razao}`)
  }
})

test('foto ja recortada ocupa o quadrado inteiro', () => {
  assert.deepEqual(posicaoDaImagem(1, ENQUADRAMENTO_CENTRAL), { left: '0%', top: '0%', width: '100%', height: '100%' })
})

test('posicao da imagem cobre sempre o quadrado, mesmo na borda', () => {
  const e = limitarEnquadramento({ cx: 1, cy: 1, zoom: 2 }, ASPECTO_ARTE)
  const p = posicaoDaImagem(ASPECTO_ARTE, e)
  const left = parseFloat(p.left)
  const top = parseFloat(p.top)
  assert.ok(left <= 0 && left + parseFloat(p.width) >= 99.99)
  assert.ok(top <= 0 && top + parseFloat(p.height) >= 99.99)
})

test('busca de arte poe o nome exato na frente, mesmo que o servidor nao ponha', () => {
  // Ordem real que o catálogo devolveu para "Shivan Dragon" em 12/10/2026.
  const servidor = [{ nome: 'Garth One-Eye' }, { nome: 'Kyscu Drake' }, { nome: 'Shivan Dragon' }, { nome: 'Viashivan Dragon' }]
  assert.deepEqual(
    ordenarPorNome(servidor, 'shivan dragon').map((c) => c.nome),
    ['Shivan Dragon', 'Viashivan Dragon', 'Garth One-Eye', 'Kyscu Drake'],
  )
  assert.deepEqual(
    ordenarPorNome([{ nome: 'Lightning Bolt' }, { nome: 'Bolt Bend' }], 'bolt').map((c) => c.nome),
    ['Bolt Bend', 'Lightning Bolt'],
  )
  assert.deepEqual(ordenarPorNome([{ nome: 'Éowyn' }], 'eowyn').map((c) => c.nome), ['Éowyn'])
})

test('recorte em pixels e o quadrado visivel da origem', () => {
  assert.deepEqual(recorteEmPixels(800, 600, ENQUADRAMENTO_CENTRAL), { sx: 100, sy: 0, lado: 600 })
  assert.deepEqual(recorteEmPixels(800, 600, { cx: 0.5, cy: 0.5, zoom: 2 }), { sx: 250, sy: 150, lado: 300 })
})

// Pedido do usuário em 04/12/2026: no Commander, quem não escolheu retrato
// aparece com a arte do próprio comandante. Ordem: salvo > comandante > iniciais.

const ARTE_DO_COMANDANTE = 'https://cards.scryfall.io/art_crop/front/9/b/9b8a6d4b-0a8e-4d3f-9d4f-1f6b1a0f6c11.jpg'
const SALVO: RetratoVisivel = { src: ARTE, aspecto: ASPECTO_ARTE, enquadramento: { cx: 0.4, cy: 0.5, zoom: 1.5 } }

test('retrato salvo sempre ganha da arte do comandante', () => {
  const escolhido = escolherRetrato({ temSalvo: true, salvo: SALVO, arteDoComandante: ARTE_DO_COMANDANTE })
  assert.equal(escolhido.origem, 'salvo')
  assert.equal(escolhido.retrato, SALVO)
})

test('foto salva ainda chegando do IndexedDB nao abre espaco para o comandante', () => {
  // A chave tem foto guardada, mas o object URL ainda não existe: as iniciais
  // ficam alguns milissegundos e a foto entra. A arte do comandante piscando
  // antes dela seria o retrato errado.
  const escolhido = escolherRetrato({ temSalvo: true, salvo: null, arteDoComandante: ARTE_DO_COMANDANTE })
  assert.equal(escolhido.origem, 'salvo')
  assert.equal(escolhido.retrato, null)
})

test('sem retrato salvo, a arte do comandante vira o retrato, no enquadramento central do art_crop', () => {
  const escolhido = escolherRetrato({ temSalvo: false, salvo: null, arteDoComandante: ARTE_DO_COMANDANTE })
  assert.equal(escolhido.origem, 'comandante')
  assert.deepEqual(escolhido.retrato, {
    src: ARTE_DO_COMANDANTE,
    aspecto: ASPECTO_DO_ART_CROP,
    enquadramento: ENQUADRAMENTO_CENTRAL,
  })
  assert.ok(Math.abs(ASPECTO_DO_ART_CROP - ASPECTO_ARTE) < 1e-9)
})

test('sem retrato salvo e sem comandante (Duelo), ficam as iniciais', () => {
  const escolhido = escolherRetrato({ temSalvo: false, salvo: null, arteDoComandante: null })
  assert.deepEqual(escolhido, { origem: 'iniciais', retrato: null })
})

test('comandante do assento: o pedido no lobby, senao o que a mesa viu, senao nenhum', () => {
  assert.equal(nomeDoComandante('Krenko, Mob Boss', 'Ghalta, Primal Hunger'), 'Krenko, Mob Boss')
  // Modo deck: o pedido não diz o comandante, a lista do baralho diz.
  assert.equal(nomeDoComandante(undefined, 'Ghalta, Primal Hunger'), 'Ghalta, Primal Hunger')
  assert.equal(nomeDoComandante('  ', 'Ghalta, Primal Hunger'), 'Ghalta, Primal Hunger')
  assert.equal(nomeDoComandante('', null), null)
  assert.equal(nomeDoComandante(null, '  '), null)
})

test('comandante pedido so vale em Commander: no Duelo, nome que sobrou no assento nao conta', () => {
  assert.equal(comandantePedido('commander', 'Krenko, Mob Boss'), 'Krenko, Mob Boss')
  assert.equal(comandantePedido('casual', 'Krenko, Mob Boss'), null)
  assert.equal(comandantePedido(null, 'Krenko, Mob Boss'), null)
  assert.equal(comandantePedido('commander', undefined), null)
})
