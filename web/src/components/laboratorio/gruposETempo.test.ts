import assert from 'node:assert/strict'
import { test } from 'node:test'

import type { PartidaResumida } from './estatisticas.ts'
import {
  LAB_VAZIO,
  gravarLab,
  grupoDaRodada,
  lerLab,
  mediaDeDuracaoMs,
  partidasDoGrupo,
  registrarInicio,
  rodadasDoGrupo,
  totaisDaVersao,
} from './historicoLab.ts'
import type { DadosDoLab, RodadaAtiva, RodadaGuardada, VersaoGuardada } from './historicoLab.ts'
import type { Vaga } from './rodadaNaTela.ts'
import { MINUTOS_DA_RODADA_SEM_MEDICAO, minutosDaRodada, minutosQueFaltam, msQueFaltam, textoDoTempoDaRodada } from './rodadaNaTela.ts'
import { oponentesDoGrupo, sortearMesas } from './sorteio.ts'

const MIN = 60_000

class Memoria {
  dados = new Map<string, string>()
  getItem(chave: string): string | null {
    return this.dados.get(chave) ?? null
  }
  setItem(chave: string, valor: string): void {
    this.dados.set(chave, valor)
  }
}

function partida(rodada: string, indice: number, extra: Partial<PartidaResumida> = {}): PartidaResumida {
  return {
    rodada,
    indice,
    substitutaDe: null,
    terminadaEm: '2026-12-02T12:00:00.000Z',
    duracaoMs: 6 * MIN,
    posicao: 0,
    oponentes: [],
    resultado: 'derrota',
    turnoFinal: 10,
    turnoDeSaida: 10,
    motivo: 'life',
    vencedor: 0,
    mulligans: 0,
    terrenosNaMao: 3,
    terrenosPorTurno: [],
    comandanteNoTurno: null,
    naMao: [],
    conjuradas: [],
    ...extra,
  }
}

function rodada(id: string, grupo?: RodadaGuardada['grupo']): RodadaGuardada {
  return {
    id,
    iniciadaEm: '2026-12-02T11:00:00.000Z',
    terminadaEm: null,
    estado: 'pronta',
    total: 20,
    falhas: [],
    erro: null,
    ...(grupo === undefined ? {} : { grupo }),
  }
}

function versao(extra: Partial<VersaoGuardada> = {}): VersaoGuardada {
  return {
    numero: 1,
    hash: 'h1',
    criadaEm: '2026-12-02T11:00:00.000Z',
    editadaEm: 'e1',
    lista: null,
    mudou: null,
    cartas: [],
    partidas: [],
    rodadas: [],
    podadas: null,
    ...extra,
  }
}

// ---------------------------------------------------------------------------
// Grupos de oponentes
// ---------------------------------------------------------------------------

test('grupos: "seus" tira precon- e medio-; cada grupo só os seus; misturado todos; o baralho em teste nunca', () => {
  const baralhos = [{ id: 'b1' }, { id: 'b2' }, { id: 'precon-krenko' }, { id: 'medio-atraxa' }, { id: 'precon-edgar' }]
  const ids = (g: Parameters<typeof oponentesDoGrupo>[1]): string[] => oponentesDoGrupo(baralhos, g, 'b1').map((b) => b.id)
  assert.deepEqual(ids('seus'), ['b2'])
  assert.deepEqual(ids('precon'), ['precon-krenko', 'precon-edgar'])
  assert.deepEqual(ids('medio'), ['medio-atraxa'])
  assert.deepEqual(ids('misturado'), ['b2', 'precon-krenko', 'medio-atraxa', 'precon-edgar'])
  // Sem baralho em teste e sem baralho nenhum: listas vazias, sem lançar.
  assert.deepEqual(oponentesDoGrupo([], 'misturado', null), [])
  assert.deepEqual(oponentesDoGrupo(baralhos, 'precon', 'precon-krenko').map((b) => b.id), ['precon-edgar'])
})

test('grupos: séries separadas — rodadas de grupos diferentes não somam; podadas antigas contam como "seus"', () => {
  const v = versao({
    rodadas: [rodada('r1'), rodada('r2', 'precon'), rodada('r3', 'seus')],
    partidas: [
      partida('r1', 0, { resultado: 'vitoria', vencedor: null }),
      partida('r2', 0, { resultado: 'vitoria', vencedor: null }),
      partida('r2', 1),
      partida('r3', 0),
      // Partida de rodada que sumiu do histórico: conta como "seus".
      partida('r-sumida', 0),
    ],
    podadas: { jogos: 10, vitorias: 4, somaTurnoVitoria: 80 },
  })
  assert.deepEqual(partidasDoGrupo(v, 'precon').map((p) => p.rodada), ['r2', 'r2'])
  assert.deepEqual(partidasDoGrupo(v, 'seus').map((p) => p.rodada), ['r1', 'r3', 'r-sumida'])
  assert.deepEqual(partidasDoGrupo(v, 'medio'), [])
  assert.deepEqual(rodadasDoGrupo(v, 'seus').map((r) => r.id), ['r1', 'r3'])

  // As podadas sem `podadasPorGrupo` são de antes dos grupos: só "seus" as leva.
  assert.deepEqual(totaisDaVersao(v, 'seus'), { jogos: 13, vitorias: 5, somaTurnoVitoria: 90 })
  assert.deepEqual(totaisDaVersao(v, 'precon'), { jogos: 2, vitorias: 1, somaTurnoVitoria: 10 })
  // Sem grupo: tudo junto (o total da versão, como antes).
  assert.equal(totaisDaVersao(v).jogos, 15)

  const comPorGrupo = { ...v, podadasPorGrupo: { precon: { jogos: 5, vitorias: 5, somaTurnoVitoria: 40 } } }
  assert.deepEqual(totaisDaVersao(comPorGrupo, 'precon'), { jogos: 7, vitorias: 6, somaTurnoVitoria: 50 })
  assert.deepEqual(totaisDaVersao(comPorGrupo, 'seus'), { jogos: 3, vitorias: 1, somaTurnoVitoria: 10 })

  // Todas do mesmo grupo: devolve a mesma lista (o memo da tela não recalcula à toa).
  const soSeus = versao({ rodadas: [rodada('r1')], partidas: [partida('r1', 0)] })
  assert.equal(partidasDoGrupo(soSeus, 'seus'), soSeus.partidas)
})

test('grupos: a rodada guarda o grupo, e o grupo escolhido sobrevive ao armazenamento', () => {
  const ativa: RodadaAtiva = {
    id: 'r1',
    deckId: 'k',
    hash: 'h1',
    iniciadaEm: '2026-12-02T12:00:00Z',
    mesas: sortearMesas(1, ['precon-a', 'precon-b', 'precon-c']),
    nomes: {},
    grupo: 'precon',
  }
  const dados: DadosDoLab = { ...registrarInicio(LAB_VAZIO, { ativa, linhas: ['C|Krenko'], editadaEm: 'e1', total: 20 }), grupoDeOponentes: 'precon' }
  assert.equal(dados.baralhos.k[0].rodadas[0].grupo, 'precon')

  const m = new Memoria()
  assert.equal(gravarLab(dados, m).ok, true)
  assert.deepEqual(lerLab(m), dados)

  // Rodada sem grupo (de antes dos grupos) não ganha o campo.
  const antiga = registrarInicio(LAB_VAZIO, { ativa: { ...ativa, id: 'r0', grupo: undefined }, linhas: ['C|Krenko'], editadaEm: 'e1', total: 20 })
  assert.equal('grupo' in antiga.baralhos.k[0].rodadas[0], false)

  // Grupo estragado no armazenamento: some na leitura, e a rodada ativa cai em "seus".
  m.setItem('mtgpro.laboratorio.v1', JSON.stringify({ ...dados, grupoDeOponentes: 'xyz', ativa: { ...ativa, grupo: 'xyz' } }))
  const lido = lerLab(m)
  assert.equal(lido.grupoDeOponentes, undefined)
  assert.ok(lido.ativa !== null)
  assert.equal(grupoDaRodada(lido.ativa), 'seus')
})

// ---------------------------------------------------------------------------
// Tempo
// ---------------------------------------------------------------------------

test('média de duração: só as medidas, as mais recentes primeiro; nada medido é null', () => {
  assert.equal(mediaDeDuracaoMs(LAB_VAZIO), null)
  const v = versao({
    partidas: [
      partida('r1', 0, { duracaoMs: 4 * MIN, terminadaEm: '2026-12-01T10:00:00Z' }),
      partida('r1', 1, { duracaoMs: 8 * MIN, terminadaEm: '2026-12-02T10:00:00Z' }),
      partida('r1', 2, { duracaoMs: null }),
      partida('r1', 3, { duracaoMs: 0 }),
    ],
  })
  const dados: DadosDoLab = { ...LAB_VAZIO, baralhos: { k: [v] } }
  assert.equal(mediaDeDuracaoMs(dados), 6 * MIN)
  // Só a última: a de 8 min.
  assert.equal(mediaDeDuracaoMs(dados, 1), 8 * MIN)

  // Guardado por versão antiga, sem `terminadaEm`: não quebra, vai para o fim da fila.
  const semData: PartidaResumida = { ...partida('r1', 4, { duracaoMs: 2 * MIN }) }
  Reflect.deleteProperty(semData, 'terminadaEm')
  const comVelha: DadosDoLab = { ...LAB_VAZIO, baralhos: { k: [versao({ partidas: [...v.partidas, semData] })] } }
  assert.equal(mediaDeDuracaoMs(comVelha, 2), 6 * MIN)
  assert.equal(mediaDeDuracaoMs(comVelha), (4 + 8 + 2) * MIN / 3)
})

function vaga(indice: number, estado: Vaga['estado'], extra: Partial<Vaga> = {}): Vaga {
  return {
    indice,
    numero: indice + 1,
    estado,
    substitutaDe: null,
    turno: null,
    duracaoMs: null,
    oponentes: [],
    erro: null,
    partida: null,
    ...extra,
  }
}

const INICIO = Date.parse('2026-12-02T12:00:00.000Z')

/** 20 vagas: `terminadas` já acabaram (cada uma `duracao` depois do começo da sua cadeira), 3 em jogo, o resto na fila. */
function rodadaEm(terminadas: number, duracaoMs = 6 * MIN): Vaga[] {
  return Array.from({ length: 20 }, (_, i) => {
    if (i < terminadas) {
      const leva = Math.floor(i / 3) + 1
      const fim = new Date(INICIO + leva * duracaoMs).toISOString()
      return vaga(i, 'd', { duracaoMs, partida: partida('r1', i, { duracaoMs, terminadaEm: fim }) })
    }
    if (i < terminadas + 3) return vaga(i, 'j')
    return vaga(i, 'q')
  })
}

test('faltam: diminui com o relógio, sem esperar partida terminar (o "uns 32 min" parado)', () => {
  const vagas = rodadaEm(0)
  const andamento = (minutos: number) => ({ agoraMs: INICIO + minutos * MIN, iniciadaEm: '2026-12-02T12:00:00.000Z', mediaGuardadaMs: null })
  // Sem medição: 6 min por partida, 7 levas de 3 = 42 min.
  assert.equal(minutosQueFaltam(vagas, andamento(0)), 42)
  assert.equal(minutosQueFaltam(vagas, andamento(2)), 40)
  assert.equal(minutosQueFaltam(vagas, andamento(5)), 37)
  // Passou da média e ninguém terminou: as em jogo valem 0, a fila continua.
  assert.equal(msQueFaltam(vagas, andamento(9)), 36 * MIN)

  // Com média guardada de 8 min: 7 levas de 8 = 56.
  assert.equal(minutosQueFaltam(vagas, { ...andamento(0), mediaGuardadaMs: 8 * MIN }), 56)
})

test('faltam: as partidas terminadas desta rodada mandam na média, e as em jogo contam o que já jogaram', () => {
  // 6 terminadas de 5 min (duas levas), 3 em jogo desde os 10 min, 11 na fila.
  const vagas = rodadaEm(6, 5 * MIN)
  const andamento = { agoraMs: INICIO + 12 * MIN, iniciadaEm: '2026-12-02T12:00:00.000Z', mediaGuardadaMs: 9 * MIN }
  // Em jogo: 5 − 2 = 3 min cada. Fila de 11 em 3 cadeiras: 4 levas a mais (3 + 20 = 23).
  assert.equal(minutosQueFaltam(vagas, andamento), 23)
})

test('faltam: nada faltando é 0; falha sem substituta ainda conta; com substituta, não', () => {
  const todas = rodadaEm(20)
  const andamento = { agoraMs: INICIO + 50 * MIN, iniciadaEm: '2026-12-02T12:00:00.000Z', mediaGuardadaMs: null }
  assert.equal(minutosQueFaltam(todas, andamento), 0)

  // A última falhou e o servidor ainda vai refazê-la: uma partida de ~6 min.
  const comFalha = rodadaEm(19)
  comFalha[19] = vaga(19, 'f')
  assert.equal(minutosQueFaltam(comFalha, andamento), 6)

  const refeita = [...comFalha, vaga(20, 'v', { substitutaDe: 19, duracaoMs: 6 * MIN, partida: partida('r1', 20) })]
  assert.equal(minutosQueFaltam(refeita, andamento), 0)

  // Data de início ilegível: conta a partir de agora, sem NaN.
  assert.equal(minutosQueFaltam(rodadaEm(0), { ...andamento, iniciadaEm: 'lixo' }), 42)
})

test('tempo da rodada: sem medição "uns 40 min"; com medição, a média desta máquina', () => {
  assert.equal(minutosDaRodada(null), MINUTOS_DA_RODADA_SEM_MEDICAO)
  assert.equal(minutosDaRodada(0), 40)
  // 6 min: 7 levas = 42, de 5 em 5 = 40.
  assert.equal(minutosDaRodada(6 * MIN), 40)
  assert.equal(minutosDaRodada(9 * MIN), 65)
  // Curta: abaixo de 15, sem arredondar de 5 em 5.
  assert.equal(minutosDaRodada(MIN), 7)
  assert.equal(textoDoTempoDaRodada(null), 'uns 40 min: 3 partidas por vez, de 5 a 9 min cada')
  assert.equal(textoDoTempoDaRodada(7.4 * MIN), 'uns 50 min: 3 partidas por vez, uns 7 min cada nesta máquina')
})
