import { useEffect, useRef, useState } from 'react'
import type { KeyboardEvent as ReactKeyboardEvent, ReactElement } from 'react'
import { Botao } from '../../design/moderno'
import { CabecalhoDoModal, ModalVidro } from './ModalVidro'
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

const ABAS: readonly { valor: Aba; rotulo: string }[] = [
  { valor: 'importar', rotulo: 'Importar' },
  { valor: 'exportar', rotulo: 'Exportar' },
]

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

  /**
   * Setas trocam de aba, como em qualquer lista de abas, e a troca é
   * instantânea. O foco segue para a caixa de texto, como no clique: é lá que
   * o jogador vai colar ou copiar.
   */
  function aoTeclarNasAbas(evento: ReactKeyboardEvent<HTMLDivElement>): void {
    const indice = ABAS.findIndex((a) => a.valor === aba)
    let destino: number
    if (evento.key === 'ArrowRight') destino = (indice + 1) % ABAS.length
    else if (evento.key === 'ArrowLeft') destino = (indice - 1 + ABAS.length) % ABAS.length
    else if (evento.key === 'Home') destino = 0
    else if (evento.key === 'End') destino = ABAS.length - 1
    else return
    evento.preventDefault()
    setAba(ABAS[destino].valor)
  }

  const temProblema =
    relatorio !== null && (relatorio.ausentes.length > 0 || relatorio.erros.length > 0)

  return (
    <ModalVidro rotulo="Importar e exportar em texto">
      <CabecalhoDoModal
        titulo="Texto do deck"
        meio={
          <div
            className="editor-abas"
            role="tablist"
            aria-label="Importar ou exportar"
            onKeyDown={aoTeclarNasAbas}
          >
            {ABAS.map((item) => (
              <button
                key={item.valor}
                type="button"
                role="tab"
                id={`editor-aba-${item.valor}`}
                aria-selected={aba === item.valor}
                aria-controls="editor-texto-painel"
                tabIndex={aba === item.valor ? 0 : -1}
                onClick={() => setAba(item.valor)}
                className="editor-aba"
              >
                {item.rotulo}
              </button>
            ))}
          </div>
        }
        onFechar={onFechar}
      />

      {aba === 'importar' ? (
        <div
          id="editor-texto-painel"
          role="tabpanel"
          aria-labelledby="editor-aba-importar"
          className="editor-modal__corpo"
        >
          <p className="editor-modal__texto">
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
            className="mod-campo editor-texto-area"
            placeholder={'Deck\n4 Lightning Bolt\n20 Mountain\n\nSideboard\n2 Duress'}
          />
          <div className="editor-texto-acoes">
            <Botao
              variante="primario"
              onClick={() => void importar()}
              disabled={importando || texto.trim().length === 0}
            >
              {importando ? 'importando…' : 'Importar'}
            </Botao>
            {falha !== null ? (
              <span className="editor-texto-falha" data-testid="editor-falha-importacao" role="alert">
                Nada foi importado: {falha}. O <code>mtg-server</code> está no ar?
              </span>
            ) : relatorio !== null ? (
              <span className="editor-texto-relatorio" data-testid="editor-relatorio" role="status">
                {relatorio.adicionadas} carta(s) adicionada(s)
                {temProblema
                  ? ` · ${relatorio.ausentes.length + relatorio.erros.length} problema(s)`
                  : ''}
              </span>
            ) : texto.trim().length === 0 ? (
              <span className="editor-texto-relatorio">Cole a lista para habilitar.</span>
            ) : null}
          </div>

          {relatorio !== null && temProblema ? (
            <div className="editor-caixa-erro editor-texto-erros">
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
        <div
          id="editor-texto-painel"
          role="tabpanel"
          aria-labelledby="editor-aba-exportar"
          className="editor-modal__corpo"
        >
          <p className="editor-modal__texto">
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
            className="mod-campo editor-texto-area"
          />
        </div>
      )}
    </ModalVidro>
  )
}
