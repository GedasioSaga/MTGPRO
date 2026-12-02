import { clsx } from 'clsx'
import { useEffect, useRef, useState } from 'react'
import type { ChangeEvent, DragEvent, KeyboardEvent as ReactKeyboardEvent, ReactElement } from 'react'
import { Botao } from '../../design/moderno'
import { CabecalhoDoModal, ModalVidro } from './ModalVidro'
import type { Baralho } from './deckModel'
import {
  analisarTexto,
  ehLinkDoMoxfield,
  exportarDck,
  exportarTexto,
  nomeDeArquivoDoBaralho,
  pareceDek,
} from './deckText'
import type { ErroDeLinha, LinhaDeDeck, TextoAnalisado } from './deckText'

export interface RelatorioDeImportacao {
  /**
   * Linhas que nenhuma busca achou no catálogo, na ordem do texto. Entraram no
   * baralho assim mesmo, pelo nome (`cartaForaDoCatalogo`).
   */
  naoAchadas: readonly LinhaDeDeck[]
  /** Linhas que não deram para ler. */
  erros: readonly ErroDeLinha[]
  /** Decisões que a importação tomou sozinha (formato, parceiro). */
  avisos: readonly string[]
  /** Quantas cópias entraram. */
  adicionadas: number
  /** Quantas cartas ficaram com a arte de `(SET) 123`. */
  artes: number
  /** Cartas de Maybeboard e afins, puladas de propósito. */
  ignoradas: number
}

export interface TextoDoDeckProps {
  baralho: Baralho
  /** Devolve o relatório para a tela mostrar sem sair da sobreposição. */
  onImportar: (analisado: TextoAnalisado) => Promise<RelatorioDeImportacao>
  onFechar: () => void
}

type Aba = 'importar' | 'exportar'

const ABAS: readonly { valor: Aba; rotulo: string }[] = [
  { valor: 'importar', rotulo: 'Importar' },
  { valor: 'exportar', rotulo: 'Exportar' },
]

/** Os arquivos que o Moxfield, o MTGO e o Forge baixam. */
const ACEITA = '.txt,.dek,.dck,text/plain,text/xml,application/xml'

/** Arquivo de deck tem poucos KB; acima disto é engano de arquivo. */
const MAIOR_ARQUIVO_BYTES = 2_000_000

/** Quanto o "copiado" fica à mostra. */
const DURACAO_DO_RECADO_MS = 2400

/**
 * Baixa o texto como arquivo, por `Blob` — sem servidor e sem `data:` URL
 * (que tem teto de tamanho em alguns navegadores). A URL é revogada depois
 * do clique: revogar na hora cancela o download no Firefox.
 */
function baixarArquivo(conteudo: string, nome: string): void {
  const url = URL.createObjectURL(new Blob([conteudo], { type: 'text/plain;charset=utf-8' }))
  const link = document.createElement('a')
  link.href = url
  link.download = nome
  link.rel = 'noopener'
  document.body.append(link)
  link.click()
  link.remove()
  window.setTimeout(() => URL.revokeObjectURL(url), 0)
}

/**
 * O `.dek` é XML: colar o XML na caixa funcionaria, mas o jogador não lê XML.
 * Vira a lista legível de seções, que é o que ele confere antes de importar.
 */
function textoLegivel(analisado: TextoAnalisado): string {
  const secoes: { titulo: string; zona: LinhaDeDeck['zona'] }[] = [
    { titulo: 'Commander', zona: 'comandante' },
    { titulo: 'Deck', zona: 'principal' },
    { titulo: 'Sideboard', zona: 'reserva' },
  ]
  const partes: string[] = []
  for (const secao of secoes) {
    const linhas = analisado.linhas.filter((l) => l.zona === secao.zona)
    if (linhas.length === 0) continue
    if (partes.length > 0) partes.push('')
    partes.push(secao.titulo, ...linhas.map((l) => `${l.quantidade} ${l.nome}`))
  }
  return partes.join('\n')
}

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
  /** Nome do arquivo que encheu a caixa — some quando o texto é editado à mão. */
  const [arquivo, setArquivo] = useState<string | null>(null)
  /** Arquivo sendo arrastado por cima da caixa. */
  const [alvoDeArquivo, setAlvoDeArquivo] = useState(false)
  const areaRef = useRef<HTMLTextAreaElement | null>(null)
  const seletorRef = useRef<HTMLInputElement | null>(null)
  /** O retorno de Copiar/Baixar na aba Exportar; some sozinho. */
  const [recado, setRecado] = useState<string | null>(null)

  useEffect(() => {
    areaRef.current?.focus()
    setRecado(null)
  }, [aba])

  useEffect(() => {
    if (recado === null) return
    const relogio = window.setTimeout(() => setRecado(null), DURACAO_DO_RECADO_MS)
    return () => window.clearTimeout(relogio)
  }, [recado])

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
  const link = ehLinkDoMoxfield(texto)

  async function importar(): Promise<void> {
    setImportando(true)
    setFalha(null)
    try {
      setRelatorio(await onImportar(analisarTexto(texto)))
    } catch (causa: unknown) {
      // Resolver nome depende do servidor. Sem ele, importar não faz NADA — e
      // uma lista colada que some sem explicação é pior que um erro na cara.
      setRelatorio(null)
      setFalha(causa instanceof Error ? causa.message : 'falha ao consultar o catálogo')
    } finally {
      setImportando(false)
    }
  }

  async function carregarArquivo(escolhido: File): Promise<void> {
    setRelatorio(null)
    if (escolhido.size > MAIOR_ARQUIVO_BYTES) {
      setFalha(`${escolhido.name} tem ${Math.round(escolhido.size / 1024)} KB, grande demais para uma lista de deck`)
      return
    }
    try {
      const conteudo = await escolhido.text()
      setTexto(pareceDek(conteudo) ? textoLegivel(analisarTexto(conteudo)) : conteudo)
      setArquivo(escolhido.name)
      setFalha(null)
      areaRef.current?.focus()
    } catch {
      setFalha(`não deu para ler ${escolhido.name}`)
    }
  }

  function aoEscolherArquivo(evento: ChangeEvent<HTMLInputElement>): void {
    const escolhido = evento.target.files?.[0]
    // Limpar o valor deixa escolher o MESMO arquivo de novo depois de editá-lo.
    evento.target.value = ''
    if (escolhido !== undefined) void carregarArquivo(escolhido)
  }

  function temArquivo(evento: DragEvent<HTMLElement>): boolean {
    return Array.from(evento.dataTransfer.types).includes('Files')
  }

  function aoArrastarPorCima(evento: DragEvent<HTMLElement>): void {
    if (!temArquivo(evento)) return
    // Sem o preventDefault o navegador abre o arquivo na aba e larga o editor.
    evento.preventDefault()
    evento.dataTransfer.dropEffect = 'copy'
    setAlvoDeArquivo(true)
  }

  function aoSoltar(evento: DragEvent<HTMLElement>): void {
    if (!temArquivo(evento)) return
    evento.preventDefault()
    setAlvoDeArquivo(false)
    const solto = evento.dataTransfer.files[0]
    if (solto !== undefined) void carregarArquivo(solto)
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

  const problemas = relatorio === null ? 0 : relatorio.erros.length
  const foraDoCatalogo = relatorio === null ? 0 : relatorio.naoAchadas.length

  async function copiar(): Promise<void> {
    try {
      await navigator.clipboard.writeText(saida)
      setRecado('copiado')
    } catch {
      // Sem permissão de área de transferência (página fora de contexto
      // seguro, navegador que recusa): o texto fica selecionado na caixa.
      areaRef.current?.select()
      setRecado('selecionado — use Ctrl+C')
    }
  }

  function baixar(extensao: 'txt' | 'dck'): void {
    baixarArquivo(extensao === 'txt' ? saida : exportarDck(baralho), nomeDeArquivoDoBaralho(baralho.nome, extensao))
    setRecado(`${nomeDeArquivoDoBaralho(baralho.nome, extensao)} baixado`)
  }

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
          onDragOver={aoArrastarPorCima}
          onDragLeave={(evento) => {
            if (!evento.currentTarget.contains(evento.relatedTarget as Node | null)) setAlvoDeArquivo(false)
          }}
          onDrop={aoSoltar}
        >
          <p className="editor-modal__texto">
            Cole o export do <strong>Moxfield</strong> (Copy for Moxfield, Arena, MTGO ou Plain
            Text), uma lista <code>4 Lightning Bolt</code> ou solte aqui o arquivo{' '}
            <code>.dek</code>, <code>.dck</code> ou <code>.txt</code>. Carta de duas faces vale com{' '}
            <code>/</code>, <code>//</code> ou só a frente; com <code>(MOM) 169</code> a importação
            escolhe aquela arte. As cartas <strong>entram no baralho aberto</strong> — para começar
            do zero, use <strong>Novo</strong> antes.
          </p>
          <div className={clsx('editor-texto-soltar', alvoDeArquivo && 'editor-texto-soltar--ativo')}>
            <textarea
              ref={areaRef}
              value={texto}
              onChange={(evento) => {
                setTexto(evento.target.value)
                setArquivo(null)
              }}
              spellCheck={false}
              aria-label="Lista para importar"
              className="mod-campo editor-texto-area"
              placeholder={'1 Urabrask / The Great Work (MOM) 169\n4 Lightning Bolt\n20 Mountain\n\nSideboard\n2 Duress'}
            />
            <span className="editor-texto-soltar__dica" aria-hidden="true">
              Solte o arquivo para ler a lista
            </span>
          </div>
          <div className="editor-texto-acoes">
            <Botao
              variante="primario"
              onClick={() => void importar()}
              disabled={importando || link || texto.trim().length === 0}
            >
              {importando ? 'importando…' : 'Importar'}
            </Botao>
            <Botao onClick={() => seletorRef.current?.click()} disabled={importando}>
              Abrir arquivo…
            </Botao>
            <input
              ref={seletorRef}
              type="file"
              accept={ACEITA}
              onChange={aoEscolherArquivo}
              className="sr-only"
              tabIndex={-1}
              aria-hidden="true"
            />
            {link ? (
              <span className="editor-texto-falha" role="alert">
                Link do Moxfield não abre daqui: o Moxfield bloqueia leitura automática. No deck, use{' '}
                <strong>Export › Copy for Moxfield</strong> e cole o texto.
              </span>
            ) : falha !== null ? (
              <span className="editor-texto-falha" data-testid="editor-falha-importacao" role="alert">
                Nada foi importado: {falha}.
              </span>
            ) : relatorio !== null ? (
              <span className="editor-texto-relatorio" data-testid="editor-relatorio" role="status">
                {relatorio.adicionadas} carta(s) adicionada(s)
                {relatorio.artes > 0 ? ` · ${relatorio.artes} com a arte pedida` : ''}
                {foraDoCatalogo > 0 ? ` · ${foraDoCatalogo} fora do catálogo` : ''}
                {problemas > 0 ? ` · ${problemas} problema(s)` : ''}
              </span>
            ) : arquivo !== null ? (
              <span className="editor-texto-relatorio" role="status">
                {arquivo} carregado — confira e importe.
              </span>
            ) : texto.trim().length === 0 ? (
              <span className="editor-texto-relatorio">Cole a lista ou abra um arquivo.</span>
            ) : null}
          </div>

          {relatorio !== null && (relatorio.avisos.length > 0 || relatorio.ignoradas > 0) ? (
            <ul className="editor-texto-avisos" data-testid="editor-avisos-importacao">
              {relatorio.avisos.map((aviso) => (
                <li key={aviso}>{aviso}</li>
              ))}
              {relatorio.ignoradas > 0 ? (
                <li>{relatorio.ignoradas} carta(s) do Maybeboard ficaram de fora, de propósito.</li>
              ) : null}
            </ul>
          ) : null}

          {relatorio !== null && foraDoCatalogo > 0 ? (
            <div className="editor-texto-erros" data-testid="editor-nao-achadas">
              <p className="editor-texto-erros__titulo">
                Fora do catálogo ({foraDoCatalogo}) — entraram pelo nome, sem imagem nem texto. O Forge
                joga essas cartas; o MTGPRO não:
              </p>
              <ul className="editor-texto-avisos">
                {relatorio.naoAchadas.map((linha) => (
                  <li key={`ausente-${linha.numero}`}>
                    linha {linha.numero}: {linha.quantidade}× <code>{linha.nome}</code>
                  </li>
                ))}
              </ul>
            </div>
          ) : null}

          {relatorio !== null && problemas > 0 ? (
            <div className="editor-caixa-erro editor-texto-erros">
              {relatorio.erros.length > 0 ? (
                <>
                  <p className="editor-texto-erros__titulo">Linhas que não deram para ler:</p>
                  <ul className="editor-lista-erro">
                    {relatorio.erros.map((erro) => (
                      <li key={`linha-${erro.numero}`}>
                        linha {erro.numero}: {erro.motivo} — <code>{erro.texto}</code>
                      </li>
                    ))}
                  </ul>
                </>
              ) : null}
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
            Cole isto em qualquer editor de deck, ou baixe o arquivo: <code>.txt</code> para o
            Moxfield, o Arena e o MTGO, <code>.dck</code> para o Forge. Exportar duas vezes o mesmo
            baralho dá dois arquivos idênticos.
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
          <div className="editor-texto-acoes">
            <Botao variante="primario" onClick={() => void copiar()}>
              Copiar
            </Botao>
            <Botao onClick={() => baixar('txt')}>Baixar .txt</Botao>
            <Botao onClick={() => baixar('dck')}>Baixar .dck</Botao>
            {recado !== null ? (
              <span className="editor-texto-relatorio" role="status">
                {recado}
              </span>
            ) : null}
          </div>
        </div>
      )}
    </ModalVidro>
  )
}
