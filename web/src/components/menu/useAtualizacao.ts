import { useCallback, useEffect, useRef, useState } from 'react'
import {
  MENSAGEM_EM_PARTIDA,
  MENSAGEM_FALHA_NA_INSTALACAO,
  MENSAGEM_FALHA_NO_DOWNLOAD,
  decidirDepoisDaProcura,
  decidirDepoisDoDownload,
  faseInicial,
  novaMemoriaDaAbertura,
  percentualBaixado,
  type FaseDaAtualizacao,
  type MemoriaDaAbertura,
  type OrigemDaProcura,
  type PortaDoAtualizador,
  type RespostaDaProcura,
} from '../../atualizacao/logica'
import { portaDoTauri } from '../../atualizacao/portaDoTauri'

/** Uma por processo: nasce zerada a cada abertura do app. */
const memoriaDaAbertura: MemoriaDaAbertura = novaMemoriaDaAbertura()

export interface AtualizacaoDoApp {
  /** `false` fora do exe: o menu não mostra nada de atualização. */
  disponivel: boolean
  fase: FaseDaAtualizacao
  procurar: (origem: OrigemDaProcura) => Promise<void>
  atualizarAgora: () => Promise<void>
  depois: () => void
}

/**
 * Estado da atualização no menu. A procura da ABERTURA roda uma vez por
 * processo e em silêncio; só uma versão nova vira aviso.
 *
 * `emPartida` diz se uma partida está começando (a ignição do Duelo, com o
 * menu ainda montado). Fora do menu não há este hook: o menu só existe sem
 * partida, porque sair de um duelo destrói a simulação (`VoltarAoMenu`).
 */
export function useAtualizacao(
  emPartida: boolean,
  porta: PortaDoAtualizador = portaDoTauri,
  memoria: MemoriaDaAbertura = memoriaDaAbertura,
): AtualizacaoDoApp {
  const disponivel = porta.disponivel()
  const [fase, setFase] = useState<FaseDaAtualizacao>(() => faseInicial(memoria))
  const montadoRef = useRef(true)
  const emPartidaRef = useRef(emPartida)
  useEffect(() => {
    emPartidaRef.current = emPartida
  }, [emPartida])

  useEffect(() => {
    montadoRef.current = true
    return () => {
      montadoRef.current = false
    }
  }, [])

  const mudar = useCallback((proxima: FaseDaAtualizacao) => {
    if (montadoRef.current) setFase(proxima)
  }, [])

  const procurar = useCallback(
    async (origem: OrigemDaProcura) => {
      if (!disponivel) return
      if (origem === 'botao') mudar({ tipo: 'procurando' })
      let resposta: RespostaDaProcura | null = null
      try {
        resposta = await porta.procurar()
      } catch (erro) {
        // Sem internet ou release sem `latest.json`: na abertura, só o console sabe.
        console.warn('atualização: a procura falhou', erro)
      }
      mudar(
        decidirDepoisDaProcura({
          origem,
          emPartida: emPartidaRef.current,
          adiadaNestaAbertura: memoria.adiada,
          achada: resposta?.achada ?? null,
          versaoAtual: resposta?.versaoAtual ?? null,
          falhou: resposta === null,
        }),
      )
    },
    [disponivel, porta, memoria, mudar],
  )

  useEffect(() => {
    if (!disponivel || memoria.jaProcurou) return
    memoria.jaProcurou = true
    void procurar('abertura')
  }, [disponivel, memoria, procurar])

  const instalar = useCallback(
    async (versao: string) => {
      mudar({ tipo: 'instalando', versao })
      try {
        // No Windows o app fecha aqui dentro; o instalador o reabre no fim.
        await porta.instalar()
      } catch (erro) {
        console.warn('atualização: a instalação falhou', erro)
        mudar({ tipo: 'aviso', mensagem: MENSAGEM_FALHA_NA_INSTALACAO })
      }
    },
    [porta, mudar],
  )

  const atualizarAgora = useCallback(async () => {
    if (emPartidaRef.current) {
      mudar({ tipo: 'aviso', mensagem: MENSAGEM_EM_PARTIDA })
      return
    }
    if (fase.tipo === 'baixada') {
      memoria.baixada = null
      await instalar(fase.versao)
      return
    }
    if (fase.tipo !== 'disponivel') return
    const { versao, notas } = fase
    mudar({ tipo: 'baixando', versao, notas, percentual: null })
    try {
      await porta.baixar(({ baixado, total }) => {
        mudar({ tipo: 'baixando', versao, notas, percentual: percentualBaixado(baixado, total) })
      })
    } catch (erro) {
      console.warn('atualização: o download falhou', erro)
      mudar({ tipo: 'aviso', mensagem: MENSAGEM_FALHA_NO_DOWNLOAD })
      return
    }
    // Pode ter virado partida enquanto baixava: aí a versão espera o menu.
    const menuNaTela = montadoRef.current && !emPartidaRef.current
    const proxima = decidirDepoisDoDownload({ versao, notas }, menuNaTela)
    if (proxima.tipo === 'baixada') {
      memoria.baixada = { versao, notas }
      mudar(proxima)
      return
    }
    await instalar(versao)
  }, [fase, porta, memoria, mudar, instalar])

  const depois = useCallback(() => {
    memoria.adiada = true
    mudar({ tipo: 'parado' })
  }, [memoria, mudar])

  return { disponivel, fase, procurar, atualizarAgora, depois }
}
