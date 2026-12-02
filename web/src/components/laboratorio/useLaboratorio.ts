/**
 * O estado da tela do Laboratório: o baralho em teste, o que está guardado,
 * a rodada em andamento e a conversa com o servidor.
 *
 * A rodada em andamento mora no `localStorage` (`dados.ativa`), então fechar
 * a tela e abrir de novo retoma a consulta pelo id. A consulta é a cada 2 s
 * e para enquanto a aba não está visível — voltar à aba consulta na hora.
 *
 * Todo dado novo passa por `atualizar`, que grava junto: a rodada pode durar
 * meia hora, e o que terminou não pode depender de a tela ficar aberta.
 */
import { useCallback, useEffect, useMemo, useRef, useState } from 'react'
import type { Armazenamento } from '../editor/deckStorage'
import type { Baralho } from '../editor/deckModel'
import { assentoDoEditor, problemasEstruturais } from '../hud/deckEmbutido'
import type { ClienteDoLab } from './labApi'
import { ErroDoLab } from './labApi'
import type { AssentoDoLab, PedidoDeRodada, RodadaApi } from './labTipos'
import type { DadosDoLab, RodadaAtiva } from './historicoLab'
import { encerrarAtiva, gravarLab, grupoDaRodada, incorporarResposta, lerLab, registrarInicio } from './historicoLab'
import type { GrupoDeOponentes } from './sorteio'
import { PARTIDAS_POR_RODADA, PARTIDAS_SIMULTANEAS, oponentesDoGrupo, podeSortear, sortearMesas } from './sorteio'
import { origemDoBaralho } from '../editor/origemDoBaralho'
import { linhasDaVersao, hashDaVersao } from './versaoDoBaralho'

/** Intervalo da consulta, decidido com o servidor (contrato de 02/12/2026). */
export const CONSULTA_MS = 2000
/** Falhas seguidas de consulta antes de a tela dizer que perdeu o contato. */
const FALHAS_ATE_AVISAR = 3
/** O nível de bot do lobby; a IA do Forge tem um perfil só e o ignora. */
const BOT_DO_LAB = 'heuristic'
const AVISO_MS = 4000

export interface FonteDoLab {
  cliente: ClienteDoLab
  armazenamento: Armazenamento | null
  /** Os baralhos do Editor (lidos uma vez ao abrir a tela). */
  lerBaralhos: () => Baralho[]
  /** Semente do sorteio; o padrão é `crypto`. */
  semente?: () => number
}

export interface ErroDaTela {
  titulo: string
  texto: string
}

/** Só Commander com comandante e sem problema de forma entra no Laboratório. */
export function serveNoLab(b: Baralho): boolean {
  return b.formato === 'commander' && b.comandante !== null && problemasEstruturais(b).length === 0
}

function assentoDoLab(b: Baralho): AssentoDoLab {
  return assentoDoEditor(b, BOT_DO_LAB, false, '')
}

function sementeDoNavegador(): number {
  try {
    return crypto.getRandomValues(new Uint32Array(1))[0]
  } catch {
    return Math.floor(Math.random() * 0xffff_ffff)
  }
}

function mensagemDe(erro: unknown): string {
  if (erro instanceof ErroDoLab) return erro.message
  if (erro instanceof Error) return erro.message
  return 'Erro desconhecido.'
}

export function useLaboratorio(fonte: FonteDoLab) {
  const { cliente, armazenamento, semente } = fonte
  const [todos, setTodos] = useState<Baralho[]>(() => fonte.lerBaralhos())
  const { lerBaralhos } = fonte
  // Depois de "Adicionar oponentes" gravar decks prontos ou médios.
  const relerBaralhos = useCallback(() => setTodos(lerBaralhos()), [lerBaralhos])
  const elegiveis = useMemo(() => todos.filter(serveNoLab), [todos])
  const [dados, setDados] = useState<DadosDoLab>(() => lerLab(armazenamento))
  const dadosRef = useRef(dados)
  const [resposta, setResposta] = useState<RodadaApi | null>(null)
  const [erro, setErro] = useState<ErroDaTela | null>(null)
  const [enviando, setEnviando] = useState(false)
  const [cancelando, setCancelando] = useState(false)
  const [semContato, setSemContato] = useState(false)
  const [aviso, setAviso] = useState<string | null>(null)
  const [anuncio, setAnuncio] = useState('')
  const timerDoAviso = useRef(0)

  const atualizar = useCallback(
    (mudar: (d: DadosDoLab) => DadosDoLab): void => {
      const novo = mudar(dadosRef.current)
      if (novo === dadosRef.current) return
      dadosRef.current = novo
      setDados(novo)
      const gravado = gravarLab(novo, armazenamento)
      if (!gravado.ok && gravado.erro !== null) setErro({ titulo: 'Não deu para guardar', texto: gravado.erro })
    },
    [armazenamento],
  )

  const avisar = useCallback((texto: string) => {
    setAviso(texto)
    window.clearTimeout(timerDoAviso.current)
    timerDoAviso.current = window.setTimeout(() => setAviso(null), AVISO_MS)
  }, [])
  const segurarAviso = useCallback(() => window.clearTimeout(timerDoAviso.current), [])
  const soltarAviso = useCallback(() => {
    window.clearTimeout(timerDoAviso.current)
    timerDoAviso.current = window.setTimeout(() => setAviso(null), AVISO_MS)
  }, [])
  useEffect(() => () => window.clearTimeout(timerDoAviso.current), [])

  // O baralho em teste: o da rodada em andamento, o último escolhido, ou o
  // primeiro que serve (favoritos primeiro, como o Editor ordena) — dos do
  // jogador antes dos decks prontos e médios, que entram como os mais recentes.
  const ativa = dados.ativa
  const idEmTeste = ativa?.deckId ?? dados.baralhoEmTeste
  const baralho =
    elegiveis.find((b) => b.id === idEmTeste) ??
    elegiveis.find((b) => origemDoBaralho(b.id) === 'seu') ??
    elegiveis[0] ??
    null
  // O grupo da rodada em andamento manda (rodada de antes dos grupos era
  // contra os do jogador); parado, o último escolhido. `grupoDaRodada` confere
  // o valor: a rodada ativa sai do armazenamento sem validação de campo
  // (`lerLab`), e um grupo estragado deixaria `oponentesPorGrupo[grupo]` undefined.
  const grupo: GrupoDeOponentes = ativa !== null ? grupoDaRodada(ativa) : dados.grupoDeOponentes ?? 'seus'
  const idDoTeste = baralho?.id ?? null
  const oponentesPorGrupo = useMemo(
    (): Record<GrupoDeOponentes, Baralho[]> => ({
      seus: oponentesDoGrupo(elegiveis, 'seus', idDoTeste),
      precon: oponentesDoGrupo(elegiveis, 'precon', idDoTeste),
      medio: oponentesDoGrupo(elegiveis, 'medio', idDoTeste),
      misturado: oponentesDoGrupo(elegiveis, 'misturado', idDoTeste),
    }),
    [elegiveis, idDoTeste],
  )
  const oponentesPossiveis = baralho === null ? [] : oponentesPorGrupo[grupo]

  const escolherGrupo = useCallback(
    (g: GrupoDeOponentes) => {
      if (dadosRef.current.ativa !== null) return
      atualizar((d) => ({ ...d, grupoDeOponentes: g }))
    },
    [atualizar],
  )
  const linhas = useMemo(() => (baralho === null ? [] : linhasDaVersao(baralho)), [baralho])
  const hashAtual = useMemo(() => (baralho === null ? '' : hashDaVersao(baralho)), [baralho])

  const escolherBaralho = useCallback(
    (id: string) => {
      if (dadosRef.current.ativa !== null) return
      setErro(null)
      atualizar((d) => ({ ...d, baralhoEmTeste: id }))
    },
    [atualizar],
  )

  const aplicarResposta = useCallback(
    (r: RodadaApi) => {
      const agora = new Date().toISOString()
      const antes = dadosRef.current
      const inc = incorporarResposta(antes, r, agora)
      if (inc.dados !== antes) atualizar(() => inc.dados)
      const ultima = inc.novas[inc.novas.length - 1]
      if (ultima !== undefined) {
        const como = ultima.resultado === 'vitoria' ? 'venceu' : ultima.resultado === 'empate' ? 'empatou' : 'perdeu'
        const turno = ultima.resultado === 'derrota' ? ultima.turnoDeSaida : ultima.turnoFinal
        setAnuncio(`Partida ${ultima.indice + 1} terminou: ${como} no turno ${turno}.`)
      }
      for (const f of inc.falhasNovas) setAnuncio(`Partida ${f.indice + 1} falhou.`)
      if (!inc.encerrou) {
        setResposta(r)
        return
      }
      setResposta(null)
      if (r.estado === 'pronta') avisar('Rodada concluída. As estatísticas estão completas.')
      if (r.estado === 'cancelada') avisar('Rodada cancelada. As partidas que terminaram ficaram guardadas.')
      if (r.estado === 'erro') {
        setErro({
          titulo: 'A rodada parou no servidor',
          texto: `${r.erro ?? 'O servidor marcou a rodada como erro sem dizer o motivo.'} As partidas que já tinham terminado ficaram guardadas.`,
        })
      }
    },
    [atualizar, avisar],
  )

  // A consulta da rodada em andamento.
  const idAtivo = ativa?.id ?? null
  useEffect(() => {
    if (idAtivo === null) return
    let vivo = true
    let controlador: AbortController | null = null
    let falhasSeguidas = 0

    async function consultar(): Promise<void> {
      if (idAtivo === null || document.visibilityState !== 'visible') return
      controlador?.abort()
      const meu = new AbortController()
      controlador = meu
      try {
        const r = await cliente.consultar(idAtivo, meu.signal)
        if (!vivo || meu.signal.aborted) return
        falhasSeguidas = 0
        setSemContato(false)
        if (r === null) {
          const guardadas = dadosRef.current.baralhos[dadosRef.current.ativa?.deckId ?? '']
            ?.flatMap((v) => v.partidas)
            .filter((p) => p.rodada === idAtivo).length ?? 0
          atualizar((d) => encerrarAtiva(d, 'perdida', 'o servidor não conhece mais esta rodada', new Date().toISOString()))
          setResposta(null)
          setErro({
            titulo: 'A rodada se perdeu',
            texto: `O servidor não conhece mais esta rodada (ele foi reiniciado?). ${
              guardadas === 0
                ? 'Nenhuma partida tinha terminado ainda.'
                : guardadas === 1
                  ? 'A partida que já tinha terminado ficou guardada.'
                  : `As ${guardadas} partidas que já tinham terminado ficaram guardadas.`
            }`,
          })
          return
        }
        aplicarResposta(r)
      } catch (e) {
        if (!vivo || meu.signal.aborted) return
        if (e instanceof DOMException && e.name === 'AbortError') return
        falhasSeguidas += 1
        if (falhasSeguidas >= FALHAS_ATE_AVISAR) setSemContato(true)
      }
    }

    void consultar()
    const timer = window.setInterval(() => void consultar(), CONSULTA_MS)
    const aoMudarVisibilidade = (): void => {
      if (document.visibilityState === 'visible') void consultar()
    }
    document.addEventListener('visibilitychange', aoMudarVisibilidade)
    return () => {
      vivo = false
      window.clearInterval(timer)
      controlador?.abort()
      document.removeEventListener('visibilitychange', aoMudarVisibilidade)
    }
  }, [idAtivo, cliente, atualizar, aplicarResposta])

  const iniciar = useCallback(async () => {
    if (baralho === null || dadosRef.current.ativa !== null || enviando) return
    if (!podeSortear(oponentesPossiveis.map((b) => b.id))) return
    const mesas = sortearMesas((semente ?? sementeDoNavegador)(), oponentesPossiveis.map((b) => b.id))
    const porId = new Map(oponentesPossiveis.map((b) => [b.id, b]))
    const nomes: Record<string, string> = {}
    for (const b of oponentesPossiveis) nomes[b.id] = b.nome
    const pedido: PedidoDeRodada = {
      deck: assentoDoLab(baralho),
      mesas: mesas.map((m) => ({
        oponentes: m.oponentes.map((id) => assentoDoLab(porId.get(id) as Baralho)),
        posicao: m.posicao,
        semente: m.semente,
      })),
      paralelas: PARTIDAS_SIMULTANEAS,
    }
    setEnviando(true)
    setErro(null)
    let id: string
    try {
      id = await cliente.criar(pedido)
    } catch (e) {
      setErro({ titulo: 'A rodada não começou', texto: mensagemDe(e) })
      setEnviando(false)
      return
    }
    const nova: RodadaAtiva = { id, deckId: baralho.id, hash: hashAtual, iniciadaEm: new Date().toISOString(), mesas, nomes, grupo }
    atualizar((d) => registrarInicio(d, { ativa: nova, linhas, editadaEm: baralho.atualizadoEm, total: PARTIDAS_POR_RODADA }))
    setResposta(null)
    setEnviando(false)
    setAnuncio(`Rodada começou: ${PARTIDAS_SIMULTANEAS} partidas jogando.`)
  }, [baralho, oponentesPossiveis, semente, cliente, hashAtual, linhas, atualizar, enviando, grupo])

  const cancelar = useCallback(async () => {
    const atual = dadosRef.current.ativa
    if (atual === null || cancelando) return
    setCancelando(true)
    try {
      await cliente.cancelar(atual.id)
    } catch (e) {
      setErro({ titulo: 'A rodada não foi cancelada', texto: `${mensagemDe(e)} Ela continua rodando.` })
      setCancelando(false)
      return
    }
    try {
      const r = await cliente.consultar(atual.id)
      if (r === null) atualizar((d) => encerrarAtiva(d, 'cancelada', null, new Date().toISOString()))
      // O servidor pode levar um instante para fechar: aqui a rodada já acabou.
      else aplicarResposta(r.estado === 'rodando' ? { ...r, estado: 'cancelada' } : r)
    } catch {
      atualizar((d) => encerrarAtiva(d, 'cancelada', null, new Date().toISOString()))
    }
    setResposta(null)
    setCancelando(false)
    avisar('Rodada cancelada. As partidas que terminaram ficaram guardadas.')
  }, [cliente, cancelando, atualizar, aplicarResposta, avisar])

  return {
    elegiveis,
    totalDeBaralhos: todos.length,
    baralho,
    oponentesPossiveis,
    oponentesPorGrupo,
    grupo,
    escolherGrupo,
    relerBaralhos,
    linhas,
    hashAtual,
    dados,
    ativa,
    resposta,
    erro,
    dispensarErro: () => setErro(null),
    enviando,
    cancelando,
    semContato,
    aviso,
    segurarAviso,
    soltarAviso,
    anuncio,
    escolherBaralho,
    iniciar,
    cancelar,
  }
}

export type Laboratorio = ReturnType<typeof useLaboratorio>
