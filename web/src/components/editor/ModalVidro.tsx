import { clsx } from 'clsx'
import { motion, useIsPresent } from 'motion/react'
import { useEffect, useRef } from 'react'
import type { KeyboardEvent, ReactElement, ReactNode } from 'react'
import type { Transition } from 'motion/react'
import { Botao, useMovimentoReduzido } from '../../design/moderno'
import { proximoFocoPreso } from './editorVisual'

/** Curva de entrada e saída da base (`--mod-ease-out`). */
const EASE_OUT = [0.23, 1, 0.32, 1] as const
/** Entra em 220 ms; sai mais rápido do que entra, porque fechar é resposta. */
const ENTRADA: Transition = { duration: 0.22, ease: EASE_OUT }
const SAIDA: Transition = { duration: 0.15, ease: EASE_OUT }
/** Movimento reduzido: só opacidade, curta. */
const FADE: Transition = { duration: 0.16, ease: 'easeOut' }

const FOCAVEIS =
  'a[href], button:not([disabled]), input:not([disabled]), select:not([disabled]), ' +
  'textarea:not([disabled]), [tabindex]:not([tabindex="-1"])'

export interface ModalVidroProps {
  /** Nome do diálogo para leitor de tela. */
  rotulo: string
  /** `larga` para grade de baralhos; o padrão serve texto e galeria. */
  largura?: 'normal' | 'larga'
  children: ReactNode
  className?: string
}

/**
 * Casca dos três modais do editor (Meus baralhos, Texto do deck, Troca de
 * arte): fundo escurecido e painel de vidro forte.
 *
 * O painel entra com opacidade e `scale(0.96 → 1)` a partir do centro — modal
 * não nasce de um gatilho, então não tem origem para respeitar — e sai mais
 * rápido. Quem decide se ele está na tela é o `AnimatePresence` do editor; o
 * `Escape` continua com cada modal, que é quem sabe o que a tecla fecha.
 *
 * Foco: entra no painel ao abrir (a não ser que o conteúdo já tenha puxado
 * para um campo), o Tab dá a volta dentro dele e, ao fechar, volta ao botão
 * que abriu — o mesmo contrato de qualquer diálogo modal.
 */
export function ModalVidro({
  rotulo,
  largura = 'normal',
  children,
  className,
}: ModalVidroProps): ReactElement {
  const reduzido = useMovimentoReduzido()
  const presente = useIsPresent()
  const painelRef = useRef<HTMLDivElement | null>(null)
  const origemRef = useRef<HTMLElement | null>(null)

  useEffect(() => {
    // Efeito do filho roda antes do efeito de quem monta o modal: aqui o foco
    // ainda está no botão que o abriu.
    const ativo = document.activeElement
    origemRef.current = ativo instanceof HTMLElement ? ativo : null
    const painel = painelRef.current
    if (painel !== null && !painel.contains(document.activeElement)) {
      painel.focus({ preventScroll: true })
    }
    return devolverFoco
  }, [])

  // A saída leva 150 ms; o foco volta no INÍCIO dela, não no fim.
  useEffect(() => {
    if (!presente) devolverFoco()
  }, [presente])

  function devolverFoco(): void {
    const origem = origemRef.current
    origemRef.current = null
    if (origem !== null && origem.isConnected) origem.focus({ preventScroll: true })
  }

  function aoTeclar(evento: KeyboardEvent<HTMLDivElement>): void {
    if (evento.key !== 'Tab') return
    const painel = painelRef.current
    if (painel === null) return
    const focaveis = [...painel.querySelectorAll<HTMLElement>(FOCAVEIS)].filter(
      (el) => el.getClientRects().length > 0,
    )
    const ativo = document.activeElement
    const atual = focaveis.findIndex((el) => el === ativo)
    const destino = proximoFocoPreso(atual, focaveis.length, evento.shiftKey)
    if (focaveis.length === 0) {
      evento.preventDefault()
      return
    }
    if (destino === null) return
    evento.preventDefault()
    focaveis[destino]?.focus()
  }

  return (
    <motion.div
      className="editor-modal-fundo"
      initial={{ opacity: 0 }}
      animate={{ opacity: 1, transition: reduzido ? FADE : ENTRADA }}
      exit={{ opacity: 0, transition: reduzido ? FADE : SAIDA }}
      style={{ pointerEvents: presente ? 'auto' : 'none' }}
    >
      <motion.div
        ref={painelRef}
        role="dialog"
        aria-modal="true"
        aria-label={rotulo}
        tabIndex={-1}
        onKeyDown={aoTeclar}
        className={clsx(
          'mod-vidro mod-vidro--forte editor-modal',
          largura === 'larga' && 'editor-modal--larga',
          className,
        )}
        initial={reduzido ? { opacity: 0 } : { opacity: 0, transform: 'scale(0.96)' }}
        animate={
          reduzido
            ? { opacity: 1, transition: FADE }
            : { opacity: 1, transform: 'scale(1)', transition: ENTRADA }
        }
        exit={
          reduzido
            ? { opacity: 0, transition: FADE }
            : { opacity: 0, transform: 'scale(0.98)', transition: SAIDA }
        }
      >
        {children}
      </motion.div>
    </motion.div>
  )
}

export interface CabecalhoDoModalProps {
  titulo: ReactNode
  /** Controles entre o título e o Fechar (abas do Texto, por exemplo). */
  meio?: ReactNode
  onFechar: () => void
}

/** Título, controles do meio e "Fechar" — a mesma faixa nos três modais. */
export function CabecalhoDoModal({ titulo, meio, onFechar }: CabecalhoDoModalProps): ReactElement {
  return (
    <header className="editor-modal__topo">
      {typeof titulo === 'string' ? <h2 className="editor-modal__titulo">{titulo}</h2> : titulo}
      {meio}
      <Botao tamanho="compacto" onClick={onFechar} className="editor-modal__fechar">
        Fechar
      </Botao>
    </header>
  )
}
