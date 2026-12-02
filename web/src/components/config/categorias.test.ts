import assert from 'node:assert/strict'
import { test } from 'node:test'

import {
  CATEGORIAS,
  direcaoDaTroca,
  duracaoCssEmMs,
  indiceAoTeclar,
  legendaDaPrevia,
  opcoesDaCategoria,
  rotuloQuantidade,
  rotuloVelocidade,
  tempoDoLequeAberto,
} from './categorias.ts'

test('as nove opcoes de hoje continuam todas, cada uma numa categoria so', () => {
  const todas = CATEGORIAS.flatMap((c) => opcoesDaCategoria(c.id, true))
  assert.deepEqual(todas, [
    'particulas',
    'texturas',
    'vinheta',
    'telaCheia',
    'movimento',
    'ritmo',
    'motor',
    'velocidade',
    'decksDeExemplo',
  ])
  assert.equal(new Set(todas).size, todas.length)
})

test('categorias na ordem do mock: Imagem, Movimento, Simulacao', () => {
  assert.deepEqual(
    CATEGORIAS.map((c) => c.titulo),
    ['Imagem', 'Movimento', 'Simulação'],
  )
})

test('contagem bate com o mock quando o navegador permite tela cheia', () => {
  assert.equal(opcoesDaCategoria('imagem', true).length, 4)
  assert.equal(opcoesDaCategoria('movimento', true).length, 2)
  assert.equal(opcoesDaCategoria('simulacao', true).length, 3)
})

test('sem tela cheia a linha some e a contagem de Imagem cai para 3', () => {
  const imagem = opcoesDaCategoria('imagem', false)
  assert.deepEqual(imagem, ['particulas', 'texturas', 'vinheta'])
  assert.equal(rotuloQuantidade(imagem.length), '3 opções')
  // As outras categorias nao dependem de tela cheia.
  assert.equal(opcoesDaCategoria('movimento', false).length, 2)
  assert.equal(opcoesDaCategoria('simulacao', false).length, 3)
})

test('rotulo de quantidade concorda em numero', () => {
  assert.equal(rotuloQuantidade(1), '1 opção')
  assert.equal(rotuloQuantidade(2), '2 opções')
  assert.equal(rotuloQuantidade(4), '4 opções')
  assert.equal(rotuloQuantidade(0), '0 opções')
  assert.equal(rotuloQuantidade(-3), '0 opções')
})

test('setas andam e dao a volta nas duas pontas', () => {
  assert.equal(indiceAoTeclar(0, 'ArrowDown', 3), 1)
  assert.equal(indiceAoTeclar(2, 'ArrowDown', 3), 0)
  assert.equal(indiceAoTeclar(0, 'ArrowUp', 3), 2)
  assert.equal(indiceAoTeclar(1, 'ArrowUp', 3), 0)
  // Em fileira (janela estreita) as setas laterais fazem o mesmo.
  assert.equal(indiceAoTeclar(1, 'ArrowRight', 3), 2)
  assert.equal(indiceAoTeclar(0, 'ArrowLeft', 3), 2)
})

test('Home e End vao as pontas; outra tecla nao navega', () => {
  assert.equal(indiceAoTeclar(1, 'Home', 3), 0)
  assert.equal(indiceAoTeclar(1, 'End', 3), 2)
  assert.equal(indiceAoTeclar(1, 'Enter', 3), null)
  assert.equal(indiceAoTeclar(1, 'Escape', 3), null)
  assert.equal(indiceAoTeclar(1, 'a', 3), null)
})

test('indice fora da lista conta como o primeiro; lista vazia nao navega', () => {
  assert.equal(indiceAoTeclar(-1, 'ArrowDown', 3), 1)
  assert.equal(indiceAoTeclar(9, 'ArrowUp', 3), 2)
  assert.equal(indiceAoTeclar(0, 'ArrowDown', 0), null)
})

test('o conteudo novo entra pelo lado para onde a lista andou', () => {
  assert.equal(direcaoDaTroca(0, 2), 1)
  assert.equal(direcaoDaTroca(2, 1), -1)
  assert.equal(direcaoDaTroca(1, 1), 0)
})

test('velocidade usa o mesmo rotulo da tela de abertura', () => {
  assert.equal(rotuloVelocidade(0.5), '0.5×')
  assert.equal(rotuloVelocidade(1), '1×')
  assert.equal(rotuloVelocidade(4), '4×')
})

test('duracao CSS vira milissegundos', () => {
  assert.equal(duracaoCssEmMs('260ms'), 260)
  assert.equal(duracaoCssEmMs(' 377ms '), 377)
  assert.equal(duracaoCssEmMs('0.4s'), 400)
  assert.equal(duracaoCssEmMs('.25s'), 250)
  assert.equal(duracaoCssEmMs('156.5ms'), 156.5)
})

test('duracao CSS invalida ou ausente devolve null', () => {
  assert.equal(duracaoCssEmMs(''), null)
  assert.equal(duracaoCssEmMs('rapido'), null)
  assert.equal(duracaoCssEmMs('260'), null)
  assert.equal(duracaoCssEmMs('-10ms'), null)
  assert.equal(duracaoCssEmMs('var(--duration-base)'), null)
})

test('leque fica aberto o tempo de abrir mais uma pausa, no ritmo da raiz', () => {
  // Padrao (260), calmo (377) e agil (156) do preferenciasStore.
  assert.equal(tempoDoLequeAberto('260ms'), 416)
  assert.equal(tempoDoLequeAberto('377ms'), 603)
  assert.equal(tempoDoLequeAberto('156ms'), 250)
  // Sem a variavel (folha ainda nao carregada), cai no ritmo padrao.
  assert.equal(tempoDoLequeAberto(''), 416)
})

test('legenda da previa diz o que olhar em cada categoria', () => {
  assert.match(legendaDaPrevia('imagem', 1), /brasas, relevo e vinheta/)
  assert.match(legendaDaPrevia('movimento', 1), /ritmo escolhido/)
  assert.match(legendaDaPrevia('simulacao', 2), /abre em 2×/)
  assert.match(legendaDaPrevia('simulacao', 0.5), /abre em 0\.5×/)
})
