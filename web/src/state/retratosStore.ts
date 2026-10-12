import { useMemo } from 'react'
import { create } from 'zustand'
import { apagarFoto, gravarFoto, lerFoto } from '../components/avatar/armazemDeFotos.ts'
import { ENQUADRAMENTO_CENTRAL, lerRetratosSalvos } from '../components/avatar/retratos.ts'
import type {
  ChaveDeRetrato,
  Enquadramento,
  RetratoSalvo,
  RetratoVisivel,
  RetratosSalvos,
} from '../components/avatar/retratos.ts'

/**
 * Os retratos escolhidos neste computador — o seu e o de cada cadeira.
 *
 * Duas camadas, de propósito:
 * - `localStorage` (`mtgpro.retratos.v1`): o que cada chave usa. Pequeno e
 *   síncrono, então retrato de arte aparece já no primeiro quadro.
 * - IndexedDB (`armazemDeFotos.ts`): a foto enviada, já recortada e reduzida.
 *   Chega alguns milissegundos depois da abertura; até lá, as iniciais.
 *
 * Nada aqui joga erro para a tela sem querer: armazenamento indisponível na
 * leitura vira "sem retrato" (iniciais). Na GRAVAÇÃO o erro sobe, porque quem
 * acabou de escolher uma foto precisa saber que ela não ficou salva.
 */

/** Chave versionada: forma nova, chave nova, conteúdo velho ignorado. */
const CHAVE_LOCAL = 'mtgpro.retratos.v1'

export interface ArteEscolhida {
  url: string
  nome: string
  aspecto: number
  enquadramento: Enquadramento
}

export interface RetratosStore {
  salvos: RetratosSalvos
  /** Object URL de cada foto já lida do IndexedDB. */
  fotos: Partial<Record<ChaveDeRetrato, string>>
  /** Grava a foto (já reduzida) e passa a usá-la. Rejeita se não deu para guardar. */
  salvarFoto: (chave: ChaveDeRetrato, foto: Blob) => Promise<void>
  /** Passa a usar a arte de uma carta. Joga erro se não deu para guardar. */
  salvarArte: (chave: ChaveDeRetrato, arte: ArteEscolhida) => void
  /** Volta às iniciais. */
  remover: (chave: ChaveDeRetrato) => Promise<void>
}

const SEM_ESPACO =
  'Este navegador não deixou guardar o retrato (armazenamento bloqueado, aba privada ou disco cheio).'

function lerLocal(): RetratosSalvos {
  try {
    return lerRetratosSalvos(window.localStorage.getItem(CHAVE_LOCAL))
  } catch {
    return {}
  }
}

/** Grava ou joga `SEM_ESPACO` — quem chama decide se desfaz algo. */
function gravarLocal(salvos: RetratosSalvos): void {
  try {
    window.localStorage.setItem(CHAVE_LOCAL, JSON.stringify(salvos))
  } catch {
    throw new Error(SEM_ESPACO)
  }
}

function semChave(salvos: RetratosSalvos, chave: ChaveDeRetrato): RetratosSalvos {
  const copia = { ...salvos }
  delete copia[chave]
  return copia
}

function revogar(url: string | undefined): void {
  if (url !== undefined) URL.revokeObjectURL(url)
}

export const useRetratosStore = create<RetratosStore>((set, get) => ({
  salvos: lerLocal(),
  fotos: {},

  salvarFoto: async (chave, foto) => {
    try {
      await gravarFoto(chave, foto)
    } catch {
      throw new Error(SEM_ESPACO)
    }
    const salvos: RetratosSalvos = { ...get().salvos, [chave]: { tipo: 'foto', versao: Date.now() } }
    try {
      gravarLocal(salvos)
    } catch (erro) {
      // Sem a marca no localStorage a foto nunca seria lida de volta: some com
      // ela também, em vez de deixar lixo no IndexedDB.
      apagarFoto(chave).catch(() => {})
      throw erro
    }
    revogar(get().fotos[chave])
    set({ salvos, fotos: { ...get().fotos, [chave]: URL.createObjectURL(foto) } })
  },

  salvarArte: (chave, arte) => {
    const anterior = get().salvos[chave]
    const salvos: RetratosSalvos = { ...get().salvos, [chave]: { tipo: 'arte', ...arte } }
    gravarLocal(salvos)
    if (anterior?.tipo === 'foto') apagarFoto(chave).catch(() => {})
    revogar(get().fotos[chave])
    const fotos = { ...get().fotos }
    delete fotos[chave]
    set({ salvos, fotos })
  },

  remover: async (chave) => {
    const anterior = get().salvos[chave]
    const salvos = semChave(get().salvos, chave)
    gravarLocal(salvos)
    revogar(get().fotos[chave])
    const fotos = { ...get().fotos }
    delete fotos[chave]
    set({ salvos, fotos })
    if (anterior?.tipo === 'foto') await apagarFoto(chave).catch(() => {})
  },
}))

/**
 * As fotos vêm do IndexedDB uma vez, na importação deste módulo. Foto que
 * sumiu do banco (limpeza do navegador) deixa a chave sem `src`: iniciais.
 */
function carregarFotos(): void {
  const { salvos } = useRetratosStore.getState()
  for (const [chave, retrato] of Object.entries(salvos) as [ChaveDeRetrato, RetratoSalvo][]) {
    if (retrato.tipo !== 'foto') continue
    lerFoto(chave)
      .then((blob) => {
        if (blob === null) return
        const atual = useRetratosStore.getState()
        // Trocada enquanto carregava: a nova vence.
        if (atual.salvos[chave] !== retrato || atual.fotos[chave] !== undefined) return
        useRetratosStore.setState({ fotos: { ...atual.fotos, [chave]: URL.createObjectURL(blob) } })
      })
      .catch(() => {})
  }
}

if (typeof window !== 'undefined') carregarFotos()

/** O que desenhar para a chave, ou `null` (as iniciais ficam). */
export function useRetrato(chave: ChaveDeRetrato): RetratoVisivel | null {
  const salvo = useRetratosStore((s) => s.salvos[chave])
  const foto = useRetratosStore((s) => s.fotos[chave])
  return useMemo(() => retratoVisivel(salvo, foto), [salvo, foto])
}

export function retratoVisivel(salvo: RetratoSalvo | undefined, foto: string | undefined): RetratoVisivel | null {
  if (salvo === undefined) return null
  if (salvo.tipo === 'arte') return { src: salvo.url, aspecto: salvo.aspecto, enquadramento: salvo.enquadramento }
  // A foto já foi salva recortada no quadrado: centro, zoom 1.
  return foto === undefined ? null : { src: foto, aspecto: 1, enquadramento: ENQUADRAMENTO_CENTRAL }
}
