import { useCallback, useRef, useState } from 'react'
import { fetchForgeDecks } from '../../net/api'
import { dependenciasDeResolucao } from './deckApi'
import { listarBaralhos } from './deckStorage'
import { gravarPlano, planejarImportacaoDoForge } from './planoDoForge'
import type { PlanoDoForge, ResultadoDoPlano } from './planoDoForge'

export type EstadoDaImportacaoDoForge =
  | { fase: 'parado' }
  | { fase: 'importando' }
  | { fase: 'feito'; plano: PlanoDoForge; gravacao: ResultadoDoPlano }
  | { fase: 'falhou'; erro: string }

/** A frase de falha para o jogador, não para quem lê log. */
function explicarFalha(causa: unknown): string {
  const mensagem = causa instanceof Error ? causa.message : 'falha desconhecida'
  if (/respondeu 404\b/.test(mensagem)) {
    return 'este servidor ainda não oferece os decks do Forge (rota /api/forge/decks ausente)'
  }
  return mensagem
}

/**
 * Busca os `.dck` do Forge, monta o plano (`planoDoForge.ts`) e grava. Um
 * clique de cada vez: o segundo, com o primeiro em curso, não faz nada.
 *
 * Mora fora de `ImportarDoForge.tsx` para aquele arquivo só exportar
 * componente (o fast refresh do Vite recarrega a página inteira quando não).
 *
 * @param aoGravar chamado depois de gravar algo, para a tela reler a lista.
 */
export function useImportacaoDoForge(aoGravar?: () => void): {
  estado: EstadoDaImportacaoDoForge
  importar: () => void
} {
  const [estado, setEstado] = useState<EstadoDaImportacaoDoForge>({ fase: 'parado' })
  const emCurso = useRef(false)

  const importar = useCallback(() => {
    if (emCurso.current) return
    emCurso.current = true
    setEstado({ fase: 'importando' })
    void (async () => {
      try {
        const corpo = await fetchForgeDecks()
        const plano = await planejarImportacaoDoForge(
          corpo,
          listarBaralhos(),
          dependenciasDeResolucao,
          new Date().toISOString(),
        )
        const gravacao = gravarPlano(plano)
        setEstado({ fase: 'feito', plano, gravacao })
        if (gravacao.gravados > 0) aoGravar?.()
      } catch (causa: unknown) {
        setEstado({ fase: 'falhou', erro: explicarFalha(causa) })
      } finally {
        emCurso.current = false
      }
    })()
  }, [aoGravar])

  return { estado, importar }
}
