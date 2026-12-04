import { useEffect, useRef, useState } from 'react'
import type { ReactElement } from 'react'
import { Botao } from '../../design/moderno'

export interface AvisoDoEditor {
  texto: string
  /** Cresce a cada aviso: o mesmo texto de novo reinicia o tempo. */
  marca: number
  /** Presente: o aviso oferece Desfazer (botão e Ctrl+Z enquanto ele está aberto). */
  desfazer?: () => void
}

/** Com Desfazer o aviso espera mais: é tempo de ler E decidir. */
const DURACAO_COM_DESFAZER_MS = 5000
const DURACAO_MS = 3200
/** Depois de o mouse sair de cima, o resto do tempo. */
const DEPOIS_DO_PONTEIRO_MS = 2000

export interface AvisoComDesfazerProps {
  aviso: AvisoDoEditor | null
  onFechar: () => void
}

function digitando(alvo: EventTarget | null): boolean {
  return alvo instanceof HTMLElement && (alvo.isContentEditable || alvo.matches('input, textarea, select'))
}

/**
 * O aviso do pé da tela, com Desfazer. Hoje só o "+" do EDHREC o usa: é a
 * adição que acontece longe do baralho, e o jogador merece ver o que entrou e
 * poder voltar atrás sem caçar a carta no mosaico.
 *
 * Sobe de baixo e desce por baixo (transição, não keyframe: dois "+" seguidos
 * só retomam o movimento). O tempo para enquanto o mouse ou o foco estão nele.
 * Ctrl+Z desfaz só enquanto ele está aberto — fora disso o atalho não promete
 * nada que o editor não faz.
 */
export function AvisoComDesfazer({ aviso, onFechar }: AvisoComDesfazerProps): ReactElement {
  // O último aviso fica desenhado enquanto ele desce, para o texto não sumir antes.
  const [mostrado, setMostrado] = useState<AvisoDoEditor | null>(aviso)
  if (aviso !== null && aviso !== mostrado) setMostrado(aviso)
  const timerRef = useRef(0)
  const fecharRef = useRef(onFechar)
  useEffect(() => {
    fecharRef.current = onFechar
  }, [onFechar])

  const aberto = aviso !== null

  useEffect(() => {
    if (aviso === null) return
    window.clearTimeout(timerRef.current)
    timerRef.current = window.setTimeout(
      () => fecharRef.current(),
      aviso.desfazer === undefined ? DURACAO_MS : DURACAO_COM_DESFAZER_MS,
    )
    return () => window.clearTimeout(timerRef.current)
  }, [aviso])

  useEffect(() => {
    const desfazer = aviso?.desfazer
    if (desfazer === undefined) return
    const aoTeclar = (evento: KeyboardEvent): void => {
      if (!(evento.ctrlKey || evento.metaKey) || evento.key.toLowerCase() !== 'z' || digitando(evento.target)) return
      evento.preventDefault()
      desfazer()
    }
    window.addEventListener('keydown', aoTeclar)
    return () => window.removeEventListener('keydown', aoTeclar)
  }, [aviso])

  const pausar = (): void => window.clearTimeout(timerRef.current)
  const retomar = (): void => {
    window.clearTimeout(timerRef.current)
    if (aberto) timerRef.current = window.setTimeout(() => fecharRef.current(), DEPOIS_DO_PONTEIRO_MS)
  }

  return (
    <div
      className="editor-aviso"
      data-aberto={aberto || undefined}
      role="status"
      aria-live="polite"
      onPointerEnter={pausar}
      onPointerLeave={retomar}
      onFocus={pausar}
      onBlur={retomar}
    >
      {mostrado === null ? null : (
        <>
          <span className="editor-aviso__texto">{mostrado.texto}</span>
          {mostrado.desfazer === undefined ? null : (
            <Botao
              variante="fantasma"
              tamanho="compacto"
              tabIndex={aberto ? 0 : -1}
              onClick={() => mostrado.desfazer?.()}
              aria-keyshortcuts="Control+Z"
            >
              Desfazer <kbd className="editor-aviso__atalho">Ctrl+Z</kbd>
            </Botao>
          )}
        </>
      )}
    </div>
  )
}
