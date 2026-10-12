import { useEffect, useId, useRef } from 'react'
import type { KeyboardEvent, PointerEvent, ReactElement } from 'react'
import { ImagemDoRetrato } from './ImagemDoRetrato'
import { ZOOM_MAXIMO, arrastarEnquadramento, mudarZoom, posicaoDaImagem } from './retratos'
import type { Enquadramento } from './retratos'

/** Uma seta do teclado anda 4% da janela; com Shift, 16%. */
const PASSO_TECLADO = 0.04
/** Sensibilidade da roda: 100 px de rolagem aproximam ~16%. */
const ROLAGEM_POR_ZOOM = 0.0015
const PASSO_ZOOM_TECLADO = 0.1

export interface EnquadradorProps {
  /** `null` enquanto nada foi escolhido: a janela vazia segura o lugar. */
  src: string | null
  /** O que a janela vazia diz. */
  vazio: string
  /** `null` até a imagem carregar e dizer o próprio tamanho. */
  aspecto: number | null
  enquadramento: Enquadramento
  onEnquadrar: (e: Enquadramento) => void
  onCarregar: (aspecto: number) => void
  onFalhar: () => void
}

/**
 * Janela quadrada onde a imagem se arrasta (ponteiro ou dedo) e aproxima (roda,
 * controle deslizante, `+`/`-`). O círculo marca o recorte que o lobby e o
 * perfil mostram; a mesa usa o quadrado.
 *
 * Arrastar segue o ponteiro sem atraso nem easing, porque é a mão que move.
 */
export function Enquadrador({
  src,
  vazio,
  aspecto,
  enquadramento,
  onEnquadrar,
  onCarregar,
  onFalhar,
}: EnquadradorProps): ReactElement {
  const janelaRef = useRef<HTMLDivElement | null>(null)
  const arrasto = useRef<{ id: number; x: number; y: number; inicio: Enquadramento } | null>(null)
  const ajudaId = useId()
  const zoomId = useId()
  const pronto = src !== null && aspecto !== null

  // A roda precisa de `preventDefault` (senão rola o diálogo), e o React
  // registra `wheel` como passivo — por isso o ouvinte é nativo.
  const estado = useRef({ aspecto, enquadramento, onEnquadrar })
  useEffect(() => {
    estado.current = { aspecto, enquadramento, onEnquadrar }
  })
  useEffect(() => {
    const janela = janelaRef.current
    if (janela === null) return
    function aoRolar(evento: WheelEvent): void {
      const { aspecto: a, enquadramento: e, onEnquadrar: enquadrar } = estado.current
      if (a === null) return
      evento.preventDefault()
      enquadrar(mudarZoom(e, a, e.zoom * Math.exp(-evento.deltaY * ROLAGEM_POR_ZOOM)))
    }
    janela.addEventListener('wheel', aoRolar, { passive: false })
    return () => janela.removeEventListener('wheel', aoRolar)
  }, [])

  function aoApertar(evento: PointerEvent<HTMLDivElement>): void {
    // Segundo dedo não rouba o arrasto do primeiro (a imagem pularia).
    if (!pronto || arrasto.current !== null || evento.button !== 0) return
    evento.currentTarget.setPointerCapture(evento.pointerId)
    arrasto.current = { id: evento.pointerId, x: evento.clientX, y: evento.clientY, inicio: enquadramento }
  }

  function aoMover(evento: PointerEvent<HTMLDivElement>): void {
    const a = arrasto.current
    if (a === null || a.id !== evento.pointerId || aspecto === null) return
    const lado = evento.currentTarget.clientWidth || 1
    onEnquadrar(arrastarEnquadramento(a.inicio, aspecto, (evento.clientX - a.x) / lado, (evento.clientY - a.y) / lado))
  }

  function aoSoltar(evento: PointerEvent<HTMLDivElement>): void {
    if (arrasto.current?.id === evento.pointerId) arrasto.current = null
  }

  function aoTeclar(evento: KeyboardEvent<HTMLDivElement>): void {
    if (aspecto === null) return
    const passo = evento.shiftKey ? PASSO_TECLADO * 4 : PASSO_TECLADO
    const mover: Record<string, [number, number]> = {
      ArrowLeft: [passo, 0],
      ArrowRight: [-passo, 0],
      ArrowUp: [0, passo],
      ArrowDown: [0, -passo],
    }
    const delta = mover[evento.key]
    if (delta !== undefined) {
      evento.preventDefault()
      // A seta anda a JANELA, não a foto: seta para a direita mostra mais da direita.
      onEnquadrar(arrastarEnquadramento(enquadramento, aspecto, delta[0], delta[1]))
      return
    }
    if (evento.key === '+' || evento.key === '=') {
      evento.preventDefault()
      onEnquadrar(mudarZoom(enquadramento, aspecto, enquadramento.zoom + PASSO_ZOOM_TECLADO))
    } else if (evento.key === '-' || evento.key === '_') {
      evento.preventDefault()
      onEnquadrar(mudarZoom(enquadramento, aspecto, enquadramento.zoom - PASSO_ZOOM_TECLADO))
    }
  }

  const previa = src !== null && aspecto !== null ? { src, aspecto, enquadramento } : null

  return (
    <div className="enquadrador">
      <div
        ref={janelaRef}
        className="enquadrador__janela"
        // Vazia, não há o que enquadrar: fora da ordem do Tab.
        tabIndex={src === null ? -1 : 0}
        data-vazia={src === null ? '' : undefined}
        aria-roledescription="área de enquadramento"
        aria-label="Enquadramento do retrato"
        aria-describedby={ajudaId}
        data-pronto={pronto ? '' : undefined}
        onPointerDown={aoApertar}
        onPointerMove={aoMover}
        onPointerUp={aoSoltar}
        onPointerCancel={aoSoltar}
        onKeyDown={aoTeclar}
      >
        {src !== null ? (
          // A chave remonta a `<img>` a cada imagem nova: sem isso o `onLoad`
          // da anterior ainda podia chegar com o tamanho errado.
          <img
            key={src}
            className="enquadrador__img"
            src={src}
            alt=""
            draggable={false}
            style={aspecto !== null ? posicaoDaImagem(aspecto, enquadramento) : undefined}
            onLoad={(e) => {
              const { naturalWidth: w, naturalHeight: h } = e.currentTarget
              if (w > 0 && h > 0) onCarregar(w / h)
              else onFalhar()
            }}
            onError={onFalhar}
          />
        ) : null}
        <span className="enquadrador__circulo" aria-hidden="true" />
        {src === null ? (
          <span className="enquadrador__aviso">{vazio}</span>
        ) : aspecto === null ? (
          <span className="enquadrador__aviso">Abrindo a imagem…</span>
        ) : null}
      </div>

      <p id={ajudaId} className="enquadrador__ajuda">
        Arraste para enquadrar · setas também movem · roda do mouse, + e − aproximam
      </p>

      <div className="enquadrador__zoom">
        <label htmlFor={zoomId} className="enquadrador__rotulo">
          Aproximar
        </label>
        <input
          id={zoomId}
          type="range"
          min={1}
          max={ZOOM_MAXIMO}
          step={0.01}
          value={enquadramento.zoom}
          disabled={!pronto}
          aria-valuetext={`${Math.round(enquadramento.zoom * 100)}%`}
          onChange={(e) => {
            if (aspecto !== null) onEnquadrar(mudarZoom(enquadramento, aspecto, Number(e.currentTarget.value)))
          }}
          className="enquadrador__deslizante"
        />
        <span className="enquadrador__valor mod-numero">{Math.round(enquadramento.zoom * 100)}%</span>
      </div>

      <div className="enquadrador__previas" aria-hidden="true">
        <figure className="enquadrador__previa">
          <span className="enquadrador__mini enquadrador__mini--circulo">
            <ImagemDoRetrato retrato={previa} />
          </span>
          <figcaption>Lobby e perfil</figcaption>
        </figure>
        <figure className="enquadrador__previa">
          <span className="enquadrador__mini enquadrador__mini--mesa">
            <ImagemDoRetrato retrato={previa} />
          </span>
          <figcaption>Mesa</figcaption>
        </figure>
      </div>
    </div>
  )
}
