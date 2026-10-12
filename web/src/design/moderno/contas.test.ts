import assert from 'node:assert/strict'
import { test } from 'node:test'

import {
  ALTURA_NATIVA_CARTA,
  BRASAS_MAX,
  CASCATA_TETO,
  LARGURA_NATIVA_CARTA,
  alturaProporcional,
  atrasoCascataMs,
  calcularInclinacao,
  criarAleatorio,
  descreverCores,
  deslocamentoParallax,
  escalaSemAmpliar,
  estiloCascata,
  estiloDaBrasa,
  gerarBrasas,
  larguraSegura,
  limitar,
  normalizarCores,
  normalizarPonteiro,
  primeiroHabilitado,
  proximoHabilitado,
  recorteDoSeletor,
  ultimoHabilitado,
} from './contas.ts'

test('limitar prende no intervalo e joga NaN no minimo', () => {
  assert.equal(limitar(5, 0, 1), 1)
  assert.equal(limitar(-5, 0, 1), 0)
  assert.equal(limitar(0.4, 0, 1), 0.4)
  assert.equal(limitar(Number.NaN, -1, 1), -1)
  assert.equal(limitar(Number.POSITIVE_INFINITY, -1, 1), -1)
})

test('ponteiro no centro da janela e zero; nos cantos e -1 e 1', () => {
  assert.deepEqual(normalizarPonteiro(500, 300, 1000, 600), { x: 0, y: 0 })
  assert.deepEqual(normalizarPonteiro(0, 0, 1000, 600), { x: -1, y: -1 })
  assert.deepEqual(normalizarPonteiro(1000, 600, 1000, 600), { x: 1, y: 1 })
})

test('ponteiro fora da janela nao passa de 1', () => {
  assert.deepEqual(normalizarPonteiro(5000, -300, 1000, 600), { x: 1, y: -1 })
})

test('janela sem tamanho devolve o centro em vez de dividir por zero', () => {
  assert.deepEqual(normalizarPonteiro(10, 10, 0, 0), { x: 0, y: 0 })
})

test('deslocamento de parallax escala pela profundidade e respeita o sinal', () => {
  assert.equal(deslocamentoParallax(0.5, 20), 10)
  assert.equal(deslocamentoParallax(-1, -24), 24)
  assert.equal(deslocamentoParallax(3, 10), 10, 'valor fora de [-1,1] e preso')
})

test('inclinacao: o lado sob o ponteiro recua', () => {
  const direita = calcularInclinacao(200, 140, 200, 280, 10)
  assert.equal(direita.rotY, 10, 'ponteiro na borda direita: borda direita recua')
  assert.equal(direita.rotX, -0)

  const topo = calcularInclinacao(100, 0, 200, 280, 10)
  assert.equal(topo.rotX, 10, 'ponteiro no topo: topo recua')
  assert.equal(topo.rotY, 0)

  const centro = calcularInclinacao(100, 140, 200, 280, 10)
  assert.equal(Math.abs(centro.rotX), 0)
  assert.equal(Math.abs(centro.rotY), 0)
})

test('inclinacao nunca passa do teto, mesmo com evento fora da carta', () => {
  const fora = calcularInclinacao(-900, 9000, 200, 280, 8)
  assert.equal(fora.rotY, -8)
  assert.equal(fora.rotX, -8)
  assert.equal(fora.brilhoX, -1)
  assert.equal(fora.brilhoY, 1)
})

test('inclinacao de carta sem tamanho e neutra', () => {
  assert.deepEqual(calcularInclinacao(10, 10, 0, 0, 10), { rotX: 0, rotY: 0, brilhoX: 0, brilhoY: 0 })
})

test('largura da carta nunca passa da nativa', () => {
  assert.equal(larguraSegura(900, LARGURA_NATIVA_CARTA), 488)
  assert.equal(larguraSegura(300, LARGURA_NATIVA_CARTA), 300)
  assert.equal(larguraSegura(-20, LARGURA_NATIVA_CARTA), 0)
  assert.equal(larguraSegura(300.9, LARGURA_NATIVA_CARTA), 300, 'arredonda para baixo, nunca para cima')
  assert.equal(larguraSegura(300, Number.NaN), 0, 'nativa desconhecida nao autoriza ampliar')
})

test('altura segue a proporcao da nativa', () => {
  assert.equal(alturaProporcional(488, LARGURA_NATIVA_CARTA, ALTURA_NATIVA_CARTA), 680)
  assert.equal(alturaProporcional(244, LARGURA_NATIVA_CARTA, ALTURA_NATIVA_CARTA), 340)
  assert.equal(alturaProporcional(100, 0, 680), 0)
})

test('carta parada no tamanho nativo nao encolhe', () => {
  assert.equal(escalaSemAmpliar(488, 680, 0, 0, 1000, 1), 1)
})

test('carta inclinada no tamanho nativo encolhe o bastante para a quina nao ampliar', () => {
  const escala = escalaSemAmpliar(488, 680, 8, 8, 1000, 1)
  assert.ok(escala < 1)
  // Conferindo a promessa: a quina mais proxima, projetada, nao passa de 1x.
  const rad = Math.PI / 180
  const z = 244 * Math.sin(8 * rad) + 340 * Math.sin(8 * rad)
  const ampliacaoFinal = escala * (1000 / (1000 - z))
  assert.ok(ampliacaoFinal <= 1 + 1e-9, `ampliacao ${ampliacaoFinal}`)
})

test('carta bem menor que a nativa tem margem e nao precisa encolher', () => {
  assert.equal(escalaSemAmpliar(200, 279, 10, 10, 1000, 488 / 200), 1)
})

test('cascata cresce 50 ms por item e para no teto', () => {
  assert.equal(atrasoCascataMs(0), 0)
  assert.equal(atrasoCascataMs(3), 150)
  assert.equal(atrasoCascataMs(CASCATA_TETO + 30), CASCATA_TETO * 50)
  assert.equal(atrasoCascataMs(-4), 0)
  assert.equal(atrasoCascataMs(2, 30), 60)
})

test('estilo de cascata entrega --i como texto e preso ao teto', () => {
  assert.deepEqual(estiloCascata(2), { '--i': '2' })
  assert.deepEqual(estiloCascata(99), { '--i': String(CASCATA_TETO) })
})

test('seletor: setas pulam desabilitados e dao a volta', () => {
  const desab = [false, true, false, false]
  assert.equal(proximoHabilitado(0, 1, desab), 2)
  assert.equal(proximoHabilitado(3, 1, desab), 0, 'do ultimo volta ao primeiro')
  assert.equal(proximoHabilitado(0, -1, desab), 3, 'do primeiro volta ao ultimo')
  assert.equal(proximoHabilitado(2, -1, desab), 0)
})

test('seletor: sem valor marcado, a seta entra pela ponta certa', () => {
  assert.equal(proximoHabilitado(-1, 1, [false, false]), 0)
  assert.equal(proximoHabilitado(-1, -1, [false, false]), 1)
})

test('seletor: tudo desabilitado devolve -1', () => {
  assert.equal(proximoHabilitado(0, 1, [true, true]), -1)
  assert.equal(proximoHabilitado(0, 1, []), -1)
  assert.equal(primeiroHabilitado([true, true]), -1)
  assert.equal(ultimoHabilitado([true, true]), -1)
})

test('seletor: Home e End acham as pontas habilitadas', () => {
  assert.equal(primeiroHabilitado([true, false, false, true]), 1)
  assert.equal(ultimoHabilitado([true, false, false, true]), 2)
})

test('recorte do seletor deixa ver so a opcao ativa', () => {
  const recorte = recorteDoSeletor(300, 44, { esquerda: 104, topo: 4, largura: 92, altura: 36 }, 7)
  assert.equal(recorte, 'inset(4px 104px 4px 104px round 7px)')
})

test('recorte do seletor nunca fica negativo', () => {
  const recorte = recorteDoSeletor(100, 40, { esquerda: -10, topo: -2, largura: 200, altura: 90 }, -3)
  assert.equal(recorte, 'inset(0px 0px 0px 0px round 0px)')
})

test('cores de mana saem unicas e em ordem WUBRG', () => {
  assert.deepEqual(normalizarCores('GR'), ['R', 'G'])
  assert.deepEqual(normalizarCores(['g', 'U', 'U']), ['U', 'G'])
  assert.deepEqual(normalizarCores('wubrg'), ['W', 'U', 'B', 'R', 'G'])
})

test('incolor so sobra quando nao ha cor', () => {
  assert.deepEqual(normalizarCores('UC'), ['U'])
  assert.deepEqual(normalizarCores('C'), ['C'])
  assert.deepEqual(normalizarCores(''), [])
  assert.deepEqual(normalizarCores('xyz'), [], 'letra estranha e ignorada')
})

test('descricao das cores para leitor de tela', () => {
  assert.equal(descreverCores([]), 'Sem cor')
  assert.equal(descreverCores(['C']), 'Incolor')
  assert.equal(descreverCores(['R']), 'Cor: vermelho')
  assert.equal(descreverCores(['R', 'G']), 'Cores: vermelho e verde')
  assert.equal(descreverCores(['W', 'U', 'G']), 'Cores: branco, azul e verde')
})

test('aleatorio com a mesma semente repete a sequencia', () => {
  const a = criarAleatorio(42)
  const b = criarAleatorio(42)
  for (let i = 0; i < 20; i += 1) {
    const v = a()
    assert.equal(v, b())
    assert.ok(v >= 0 && v < 1)
  }
})

test('brasas: quantidade presa ao teto e mesma semente, mesmo ceu', () => {
  assert.equal(gerarBrasas(-3).length, 0)
  assert.equal(gerarBrasas(500).length, BRASAS_MAX)
  assert.deepEqual(gerarBrasas(10, 3), gerarBrasas(10, 3))
  assert.notDeepEqual(gerarBrasas(10, 3), gerarBrasas(10, 4))
})

test('brasas: cada campo fica na faixa prometida', () => {
  for (const b of gerarBrasas(BRASAS_MAX, 11)) {
    assert.ok(b.esquerda >= 2 && b.esquerda <= 98)
    assert.ok(b.tamanho >= 1.5 && b.tamanho <= 3.4)
    assert.ok(b.duracao >= 9 && b.duracao <= 18)
    assert.ok(b.atraso <= 0 && -b.atraso <= b.duracao, 'nasce no meio do voo, nunca depois do fim')
    assert.ok(b.alcance >= 0.35 && b.alcance <= 0.92)
    assert.ok(Math.abs(b.deriva) <= 18)
    assert.ok(b.brilho >= 0.45 && b.brilho <= 0.95)
    assert.match(b.cor, /^var\(--mod-brasa-(ouro|ambar|rubra)\)$/)
  }
})

test('estilo da brasa entrega cada variavel com a unidade que o CSS espera', () => {
  const estilo = estiloDaBrasa({
    esquerda: 40,
    tamanho: 2.5,
    duracao: 12,
    atraso: -3.5,
    alcance: 0.6,
    deriva: -9,
    balanco: 4,
    brilho: 0.8,
    cor: 'var(--mod-brasa-ouro)',
  })
  assert.deepEqual(estilo, {
    '--esq': '40%',
    '--tam': '2.5px',
    '--dur': '12s',
    '--atraso': '-3.5s',
    '--alcance': '0.6',
    '--deriva': '-9px',
    '--balanco': '4s',
    '--brilho': '0.8',
    '--cor': 'var(--mod-brasa-ouro)',
  })
})
