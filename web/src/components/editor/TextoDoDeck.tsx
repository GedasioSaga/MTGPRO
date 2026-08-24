import { clsx } from 'clsx'
import { useEffect, useRef, useState } from 'react'
import type { ReactElement } from 'react'
import type { Baralho } from './deckModel'
import { analisarTexto, exportarTexto } from './deckText'
import type { ErroDeLinha, LinhaDeDeck } from './deckText'

export interface RelatorioDeImportacao {
  /** Nomes que o catálogo não conhece. */
  ausentes: readonly string[]
  /** Linhas que não deram para ler. */
  erros: readonly ErroDeLinha[]
  /** Quantas cartas entraram. */
  adicionadas: number
}

export interface TextoDoDeckProps {
  baralho: Baralho
  /** Devolve o relatório para a tela mostrar sem sair da sobreposição. */
  onImportar: (linhas: readonly LinhaDeDeck[]) => Promise<RelatorioDeImportacao>
  onFechar: () => void
}

type Aba = 'importar' | 'exportar'

/**
 * A porta de entrada e de saída do baralho em texto.
 *
 * Um deck só é útil se puder sair daqui e voltar: é assim que um jogador manda
 * a lista para outro e é assim que uma lista de fora entra. O relatório de erro
 * é a parte que não pode faltar — importar em silêncio uma lista com três nomes
 * errados entrega um deck de 57 cartas sem explicar por quê.
 */
export function TextoDoDeck({ baralho, onImportar, onFechar }: TextoDoDeckProps): ReactElement {
  const [aba, setAba] = useState<Aba>('importar')
  const [texto, setTexto] = useState('')
  const [relatorio, setRelatorio] = useState<RelatorioDeImportacao | null>(null)
  const [importando, setImportando] = useState(false)
  const [falha, setFalha] = useState<string | null>(null)
  const areaRef = useRef<HTMLTextAreaElement | null>(null)

  useEffect(() => {
    areaRef.current?.focus()
  }, [aba])

  useEffect(() => {
    function aoTeclar(evento: KeyboardEvent): void {
      if (evento.key !== 'Escape') return
      evento.preventDefault()
      evento.stopPropagation()
      onFechar()
    }
    window.addEventListener('keydown', aoTeclar, true)
    return () => window.removeEventListener('keydown', aoTeclar, true)
  }, [onFechar])

  const saida = exportarTexto(baralho)

  async function importar(): Promise<void> {
    setImportando(true)
    setFalha(null)
    const analisado = analisarTexto(texto)
    try {
      const resultado = await onImportar(analisado.linhas)
      setRelatorio({ ...resultado, erros: [...analisado.erros, ...resultado.erros] })
    } catch (causa: unknown) {
      // Resolver nome depende do servidor. Sem ele, importar não faz NADA — e
      // uma lista colada que some sem explicação é pior que um erro na cara.
      setRelatorio(null)
      setFalha(causa instanceof Error ? causa.message : 'falha ao consultar o catálogo')
    } finally {
      setImportando(false)
    }
  }

  return (
    <div
      className="editor-sobreposicao"
      role="dialog"
      aria-modal="true"
      aria-label="Importar e exportar em texto"
    >
      <div className="editor-painel">
        <header className="flex items-center gap-3 border-b border-edge-hair px-5 py-3">
          <div className="metal-well flex gap-1 rounded-md p-0.5" role="tablist">
            {(['importar', 'exportar'] as const).map((valor) => (
              <button
                key={valor}
                type="button"
                role="tab"
                aria-selected={aba === valor}
                onClick={() => setAba(valor)}
                className={clsx(
                  'caps cursor-pointer rounded-sm px-3 py-1.5 text-[11px] tracking-wide-caps',
                  aba === valor ? 'bg-accent text-ink-inverse' : 'text-ink-muted hover:text-ink-strong',
                )}
              >
                {valor}
              </button>
            ))}
          </div>
          <button
            type="button"
            onClick={onFechar}
            className="metal-plate caps ml-auto cursor-pointer rounded-md px-4 py-2 text-[11px] text-ink hover:brightness-125"
          >
            Fechar
          </button>
        </header>

        {aba === 'importar' ? (
          <div className="flex min-h-0 flex-1 flex-col gap-3 px-5 py-4">
            <p className="text-[12px] text-ink-muted">
              Uma carta por linha: <code>4 Lightning Bolt</code>. Seções <code>Deck</code>,{' '}
              <code>Sideboard</code> e <code>Commander</code> são reconhecidas; o sufixo de coleção
              (<code>(M10) 133</code>) é ignorado, porque arte não muda a carta. As cartas
              <strong> entram no baralho aberto</strong> — para começar do zero, use{' '}
              <strong>Novo</strong> antes.
            </p>
            <textarea
              ref={areaRef}
              value={texto}
              onChange={(evento) => setTexto(evento.target.value)}
              spellCheck={false}
              aria-label="Lista para importar"
              className="metal-well min-h-0 flex-1 resize-none rounded-md px-3 py-2 font-mono text-[12.5px] text-ink-strong outline-none focus:ring-1 focus:ring-accent/60"
              placeholder={'Deck\n4 Lightning Bolt\n20 Mountain\n\nSideboard\n2 Duress'}
            />
            <div className="flex items-center gap-3">
              <button
                type="button"
                onClick={() => void importar()}
                disabled={importando || texto.trim().length === 0}
                className="editor-acao editor-acao-primaria"
              >
                {importando ? 'importando…' : 'Importar'}
              </button>
              {falha !== null ? (
                <span className="text-[12px] text-danger" data-testid="editor-falha-importacao">
                  Nada foi importado: {falha}. O <code>mtg-server</code> está no ar?
                </span>
              ) : relatorio !== null ? (
                <span className="text-[12px] text-ink-muted" data-testid="editor-relatorio">
                  {relatorio.adicionadas} carta(s) adicionada(s)
                  {relatorio.ausentes.length > 0 || relatorio.erros.length > 0
                    ? ` · ${relatorio.ausentes.length + relatorio.erros.length} problema(s)`
                    : ''}
                </span>
              ) : null}
            </div>

            {relatorio !== null && (relatorio.ausentes.length > 0 || relatorio.erros.length > 0) ? (
              <div className="max-h-40 overflow-y-auto">
                <ul className="editor-lista-erro">
                  {relatorio.erros.map((erro) => (
                    <li key={`linha-${erro.numero}`}>
                      linha {erro.numero}: {erro.motivo} — <code>{erro.texto}</code>
                    </li>
                  ))}
                  {relatorio.ausentes.map((nome) => (
                    <li key={`ausente-${nome}`}>
                      <code>{nome}</code> não existe no catálogo
                    </li>
                  ))}
                </ul>
              </div>
            ) : null}
          </div>
        ) : (
          <div className="flex min-h-0 flex-1 flex-col gap-3 px-5 py-4">
            <p className="text-[12px] text-ink-muted">
              Cole isto em qualquer editor de deck. Exportar duas vezes o mesmo baralho dá dois
              textos idênticos.
            </p>
            <textarea
              ref={areaRef}
              value={saida}
              readOnly
              spellCheck={false}
              aria-label="Lista para copiar"
              onFocus={(evento) => evento.currentTarget.select()}
              className="metal-well min-h-0 flex-1 resize-none rounded-md px-3 py-2 font-mono text-[12.5px] text-ink-strong outline-none"
            />
          </div>
        )}
      </div>
    </div>
  )
}
