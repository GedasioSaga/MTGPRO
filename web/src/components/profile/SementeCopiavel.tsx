import { useEffect, useRef, useState } from 'react'
import type { ReactElement } from 'react'

/**
 * A semente da partida, clicável.
 *
 * É o campo mais valioso do registro: o motor é determinístico, então a mesma
 * semente com os mesmos assentos e o mesmo formato roda a MESMA partida, lance
 * a lance. Clicar copia o número para a área de transferência, que é o formato
 * em que a tela de abertura o aceita — cole no campo "semente" e o duelo
 * inteiro se repete.
 *
 * Copiar pode falhar: `navigator.clipboard` não existe em contexto inseguro e
 * pode ser negado por permissão. Em vez de fingir sucesso, o botão SELECIONA o
 * próprio número e diz que o Ctrl+C é com o usuário.
 */

const AVISO_MS = 1800

type Estado = 'ocioso' | 'copiada' | 'selecionada'

const LEGENDA: Readonly<Record<Estado, string>> = {
  ocioso: 'copiar',
  copiada: 'copiada',
  selecionada: 'Ctrl+C',
}

const AVISO_FALADO: Readonly<Record<Estado, string>> = {
  ocioso: '',
  copiada: 'Semente copiada',
  selecionada: 'Semente selecionada; use Ctrl+C para copiar',
}

export interface SementeCopiavelProps {
  semente: number
  /** A mesa inteira em uma linha, para o `title` e para leitores de tela. */
  receita: string
}

export function SementeCopiavel({ semente, receita }: SementeCopiavelProps): ReactElement {
  const [estado, setEstado] = useState<Estado>('ocioso')
  const botaoRef = useRef<HTMLButtonElement | null>(null)

  useEffect(() => {
    if (estado === 'ocioso') return
    const timer = window.setTimeout(() => setEstado('ocioso'), AVISO_MS)
    return () => window.clearTimeout(timer)
  }, [estado])

  async function copiar(): Promise<void> {
    const texto = String(semente)
    try {
      await navigator.clipboard.writeText(texto)
      setEstado('copiada')
    } catch {
      setEstado(selecionarProprioTexto(botaoRef.current) ? 'selecionada' : 'ocioso')
    }
  }

  return (
    <>
      <button
        ref={botaoRef}
        type="button"
        className="perfil-semente mod-pressionavel"
        data-estado={estado}
        title={`Semente ${semente} — ${receita}`}
        aria-label={`Copiar a semente ${semente} desta partida`}
        onClick={() => void copiar()}
      >
        <span aria-hidden="true">semente</span>
        <span className="perfil-semente__numero">{semente}</span>
        <span className="perfil-semente__acao" aria-hidden="true">
          {LEGENDA[estado]}
        </span>
      </button>
      {/* O aviso visível fica dentro do botão, cujo nome não muda; quem usa
          leitor de tela ouve o resultado por esta região. */}
      <span className="sr-only" role="status">
        {AVISO_FALADO[estado]}
      </span>
    </>
  )
}

/** Devolve `true` quando conseguiu deixar o número selecionado na tela. */
function selecionarProprioTexto(alvo: HTMLElement | null): boolean {
  const numero = alvo?.querySelector('.perfil-semente__numero')
  const selecao = window.getSelection()
  if (numero === null || numero === undefined || selecao === null) return false
  const faixa = document.createRange()
  faixa.selectNodeContents(numero)
  selecao.removeAllRanges()
  selecao.addRange(faixa)
  return true
}
