import { clsx } from 'clsx'
import { useEffect, useId, useRef, useState } from 'react'
import type { DragEvent, KeyboardEvent, ReactElement, SyntheticEvent } from 'react'
import { createPortal } from 'react-dom'
import { Botao, Seletor } from '../../design/moderno'
import type { OpcaoSeletor } from '../../design/moderno'
import { useRetratosStore } from '../../state/retratosStore'
import { proximoFocoPreso } from '../editor/editorVisual'
import { BuscaDeArte } from './BuscaDeArte'
import type { ArteDeCarta } from './BuscaDeArte'
import { Enquadrador } from './Enquadrador'
import { reduzirFoto } from './reduzirFoto'
import { ENQUADRAMENTO_CENTRAL, limitarEnquadramento, rotuloDaChave } from './retratos'
import type { ChaveDeRetrato, Enquadramento, RetratoSalvo } from './retratos'

/** Acima disto a foto nem é aberta: decodificar 100 MB trava a aba. */
const TAMANHO_MAXIMO_MB = 40

type Origem = 'foto' | 'arte'

const ORIGENS: readonly OpcaoSeletor<Origem>[] = [
  { valor: 'foto', rotulo: 'Foto do computador' },
  { valor: 'arte', rotulo: 'Arte de uma carta' },
]

/** O que está no enquadrador agora — ainda não salvo. */
interface Rascunho {
  origem: Origem
  src: string
  nome: string
  /** `null` até a imagem carregar. */
  aspecto: number | null
}

const FOCAVEIS =
  'a[href], button:not([disabled]), input:not([disabled]), select:not([disabled]), ' +
  'textarea:not([disabled]), [tabindex]:not([tabindex="-1"])'

export interface TrocaDeRetratoProps {
  chave: ChaveDeRetrato
  /** Onde foi aberto: muda só o texto de apoio. */
  contexto: 'lobby' | 'perfil' | 'mesa'
  onFechar: () => void
}

/**
 * Diálogo de troca do retrato: foto do computador (recortada e reduzida antes
 * de salvar) ou arte de qualquer carta do catálogo, com enquadramento.
 *
 * Contrato de diálogo modal: o foco entra no painel e dá a volta dentro dele,
 * Esc e o fundo fecham sem salvar, o foco volta a quem abriu. As teclas não
 * vazam para a tela de trás — o Enter do lobby iniciaria a partida, o Esc do
 * perfil voltaria ao menu. `aria-modal` também é o que faz o teclado da mesa
 * (`panels/tecladoDoPrompt.ts`) largar as teclas enquanto ele está aberto.
 */
export default function TrocaDeRetrato({ chave, contexto, onFechar }: TrocaDeRetratoProps): ReactElement {
  const salvo = useRetratosStore((s) => s.salvos[chave])
  const fotoSalva = useRetratosStore((s) => s.fotos[chave])
  const salvarFoto = useRetratosStore((s) => s.salvarFoto)
  const salvarArte = useRetratosStore((s) => s.salvarArte)
  const remover = useRetratosStore((s) => s.remover)

  const [origem, setOrigem] = useState<Origem>(salvo?.tipo ?? 'foto')
  const [rascunho, setRascunho] = useState<Rascunho | null>(() => rascunhoInicial(salvo, fotoSalva))
  const [enquadramento, setEnquadramento] = useState<Enquadramento>(() =>
    salvo?.tipo === 'arte' ? salvo.enquadramento : ENQUADRAMENTO_CENTRAL,
  )
  const [mudou, setMudou] = useState(false)
  const [salvando, setSalvando] = useState(false)
  const [erro, setErro] = useState<string | null>(null)
  const [arrastandoArquivo, setArrastandoArquivo] = useState(false)

  const tituloId = useId()
  const apoioId = useId()
  const painelRef = useRef<HTMLDivElement | null>(null)
  const arquivoRef = useRef<HTMLInputElement | null>(null)
  const apertouNoFundo = useRef(false)
  const urlPropria = useRef<string | null>(null)

  // Foco: entra no painel; ao fechar, volta a quem abriu.
  useEffect(() => {
    const origemDoFoco = document.activeElement instanceof HTMLElement ? document.activeElement : null
    painelRef.current?.focus({ preventScroll: true })
    return () => {
      if (origemDoFoco !== null && origemDoFoco.isConnected) origemDoFoco.focus({ preventScroll: true })
    }
  }, [])

  // Object URL da foto escolhida aqui morre com o diálogo (ou com a próxima escolha).
  useEffect(() => () => liberarUrlPropria(), [])

  function liberarUrlPropria(): void {
    if (urlPropria.current !== null) URL.revokeObjectURL(urlPropria.current)
    urlPropria.current = null
  }

  function usarArquivo(arquivo: File | undefined): void {
    setErro(null)
    if (arquivo === undefined) return
    if (!arquivo.type.startsWith('image/')) {
      setErro(`“${arquivo.name}” não é uma imagem. Use JPG, PNG, WebP ou GIF.`)
      return
    }
    if (arquivo.size > TAMANHO_MAXIMO_MB * 1024 * 1024) {
      setErro(`Foto grande demais (${Math.round(arquivo.size / 1024 / 1024)} MB). O limite é ${TAMANHO_MAXIMO_MB} MB.`)
      return
    }
    liberarUrlPropria()
    const url = URL.createObjectURL(arquivo)
    urlPropria.current = url
    setRascunho({ origem: 'foto', src: url, nome: arquivo.name, aspecto: null })
    setEnquadramento(ENQUADRAMENTO_CENTRAL)
    setMudou(true)
  }

  function usarArte(arte: ArteDeCarta): void {
    setErro(null)
    if (rascunho?.src === arte.url) return
    setRascunho({ origem: 'arte', src: arte.url, nome: arte.nome, aspecto: null })
    setEnquadramento(ENQUADRAMENTO_CENTRAL)
    setMudou(true)
  }

  async function salvar(): Promise<void> {
    if (rascunho === null || rascunho.aspecto === null || salvando) return
    if (!mudou) {
      onFechar()
      return
    }
    setErro(null)
    setSalvando(true)
    try {
      if (rascunho.origem === 'arte') {
        salvarArte(chave, { url: rascunho.src, nome: rascunho.nome, aspecto: rascunho.aspecto, enquadramento })
      } else {
        await salvarFoto(chave, await reduzirFoto(rascunho.src, enquadramento))
      }
      onFechar()
    } catch (falha) {
      setErro(falha instanceof Error ? falha.message : 'Não deu para salvar o retrato.')
      setSalvando(false)
    }
  }

  async function voltarAsIniciais(): Promise<void> {
    setErro(null)
    try {
      await remover(chave)
      onFechar()
    } catch (falha) {
      setErro(falha instanceof Error ? falha.message : 'Não deu para apagar o retrato.')
    }
  }

  function aoTeclar(evento: KeyboardEvent<HTMLDivElement>): void {
    // Nenhuma tecla daqui de dentro é da tela de trás.
    evento.stopPropagation()
    if (evento.key === 'Escape') {
      evento.preventDefault()
      onFechar()
      return
    }
    if (evento.key !== 'Tab') return
    const painel = painelRef.current
    if (painel === null) return
    const focaveis = [...painel.querySelectorAll<HTMLElement>(FOCAVEIS)].filter((el) => el.getClientRects().length > 0)
    if (focaveis.length === 0) {
      evento.preventDefault()
      return
    }
    const destino = proximoFocoPreso(focaveis.indexOf(document.activeElement as HTMLElement), focaveis.length, evento.shiftKey)
    if (destino === null) return
    evento.preventDefault()
    focaveis[destino]?.focus()
  }

  /** O portal sobe pela árvore do React: clique e toque aqui não são do lobby nem da mesa. */
  function conter(evento: SyntheticEvent): void {
    evento.stopPropagation()
  }

  function aoSoltarArquivo(evento: DragEvent<HTMLDivElement>): void {
    evento.preventDefault()
    setArrastandoArquivo(false)
    usarArquivo(evento.dataTransfer.files[0])
  }

  const podeSalvar = rascunho !== null && rascunho.aspecto !== null && !salvando
  /** Nome do arquivo escolhido NESTE diálogo (a foto já salva não tem nome). */
  const fotoEscolhida = rascunho?.origem === 'foto' && mudou && rascunho.nome !== '' ? rascunho.nome : null
  const apoio =
    contexto === 'mesa'
      ? 'Fica salvo neste computador. A partida continua enquanto você escolhe.'
      : 'Fica salvo neste computador e vale em todas as partidas.'

  return createPortal(
    <div
      className="retratoTroca"
      role="presentation"
      onPointerDown={(e) => {
        conter(e)
        apertouNoFundo.current = e.target === e.currentTarget
      }}
      onClick={(e) => {
        conter(e)
        // Fecha só se o clique começou E terminou no fundo: soltar um arrasto
        // do enquadrador fora do painel não pode descartar a escolha.
        if (e.target === e.currentTarget && apertouNoFundo.current) onFechar()
        apertouNoFundo.current = false
      }}
      onDoubleClick={conter}
      onContextMenu={conter}
      onKeyDown={aoTeclar}
    >
      <div
        ref={painelRef}
        className="retratoTroca__painel mod-vidro mod-vidro--forte"
        role="dialog"
        aria-modal="true"
        aria-labelledby={tituloId}
        aria-describedby={apoioId}
        tabIndex={-1}
      >
        <header className="retratoTroca__topo">
          <div className="retratoTroca__titulos">
            <h2 id={tituloId} className="retratoTroca__titulo">
              Retrato · {rotuloDaChave(chave)}
            </h2>
            <p id={apoioId} className="retratoTroca__apoio">
              {apoio}
            </p>
          </div>
        </header>

        <div className="retratoTroca__corpo">
          <section className="retratoTroca__origem" aria-label="De onde vem a imagem">
            <Seletor rotulo="De onde vem a imagem" opcoes={ORIGENS} valor={origem} onEscolher={setOrigem} cheio />

            {origem === 'foto' ? (
              <div
                className={clsx('retratoTroca__soltar', arrastandoArquivo && 'retratoTroca__soltar--sobre')}
                onDragEnter={(e) => {
                  e.preventDefault()
                  setArrastandoArquivo(true)
                }}
                onDragOver={(e) => {
                  e.preventDefault()
                  e.dataTransfer.dropEffect = 'copy'
                }}
                onDragLeave={(e) => {
                  if (!e.currentTarget.contains(e.relatedTarget as Node | null)) setArrastandoArquivo(false)
                }}
                onDrop={aoSoltarArquivo}
              >
                <IconeImagem />
                <p className="retratoTroca__soltarTexto">
                  {arrastandoArquivo
                    ? 'Solte para usar esta foto'
                    : fotoEscolhida !== null
                      ? <>Enquadrando <strong>{fotoEscolhida}</strong>. Arraste outra para cá, ou</>
                      : 'Arraste uma foto para cá, ou'}
                </p>
                <Botao variante="secundario" onClick={() => arquivoRef.current?.click()}>
                  {fotoEscolhida !== null ? 'Escolher outra foto…' : 'Escolher foto…'}
                </Botao>
                <input
                  ref={arquivoRef}
                  type="file"
                  accept="image/*"
                  className="retratoTroca__arquivo"
                  tabIndex={-1}
                  aria-hidden="true"
                  onChange={(e) => {
                    usarArquivo(e.currentTarget.files?.[0])
                    // Escolher o mesmo arquivo de novo tem de disparar `change`.
                    e.currentTarget.value = ''
                  }}
                />
                <p className="retratoTroca__nota">
                  JPG, PNG, WebP ou GIF. Antes de salvar, o recorte é reduzido para 256 px; o arquivo original não é
                  guardado.
                </p>
              </div>
            ) : (
              <BuscaDeArte escolhida={rascunho?.origem === 'arte' ? rascunho.src : null} onEscolher={usarArte} />
            )}
          </section>

          {/* Sempre montado, mesmo vazio: o diálogo não muda de altura (nem
              pula) quando a primeira imagem chega. */}
          <section className="retratoTroca__ajuste" aria-label="Enquadramento">
            <Enquadrador
              src={rascunho?.src ?? null}
              vazio={origem === 'foto' ? 'Escolha uma foto para enquadrar aqui.' : 'Escolha a arte de uma carta.'}
              aspecto={rascunho?.aspecto ?? null}
              enquadramento={enquadramento}
              onEnquadrar={(e) => {
                setEnquadramento(e)
                setMudou(true)
              }}
              onCarregar={(aspecto) => {
                setRascunho((r) => (r === null ? r : { ...r, aspecto }))
                setEnquadramento((e) => limitarEnquadramento(e, aspecto))
              }}
              onFalhar={() => {
                setErro(
                  rascunho?.origem === 'foto'
                    ? 'Não deu para abrir esta imagem. Tente outro arquivo.'
                    : 'Não deu para carregar esta arte. Sem internet, a arte das cartas não chega.',
                )
                setRascunho(null)
              }}
            />
          </section>
        </div>

        <footer className="retratoTroca__rodape">
          {erro !== null ? (
            <p className="retratoTroca__erro" role="alert">
              {erro}
            </p>
          ) : null}
          <div className="retratoTroca__acoes">
            {salvo !== undefined ? (
              <Botao variante="fantasma" className="retratoTroca__iniciais" onClick={() => void voltarAsIniciais()}>
                Voltar às iniciais
              </Botao>
            ) : null}
            <Botao onClick={onFechar}>Cancelar</Botao>
            <Botao variante="primario" disabled={!podeSalvar} aria-busy={salvando} onClick={() => void salvar()}>
              {salvando ? 'Salvando…' : 'Salvar retrato'}
            </Botao>
          </div>
        </footer>
      </div>
    </div>,
    document.body,
  )
}

function rascunhoInicial(
  salvo: RetratoSalvo | undefined,
  foto: string | undefined,
): Rascunho | null {
  if (salvo?.tipo === 'arte') {
    return { origem: 'arte', src: salvo.url, nome: salvo.nome, aspecto: salvo.aspecto }
  }
  if (salvo?.tipo === 'foto' && foto !== undefined) {
    return { origem: 'foto', src: foto, nome: '', aspecto: 1 }
  }
  return null
}

function IconeImagem(): ReactElement {
  return (
    <svg viewBox="0 0 24 24" fill="none" aria-hidden="true" className="retratoTroca__icone">
      <rect x="3" y="4.5" width="18" height="15" rx="2.5" stroke="currentColor" strokeWidth="1.5" />
      <circle cx="9" cy="10" r="1.8" stroke="currentColor" strokeWidth="1.5" />
      <path d="m4 17.5 5-4.5 3.5 3 3-2.5 4.5 4" stroke="currentColor" strokeWidth="1.5" strokeLinejoin="round" />
    </svg>
  )
}
