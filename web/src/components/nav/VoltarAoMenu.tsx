import { clsx } from 'clsx'
import { useEffect, useRef, useState } from 'react'
import type { ReactElement } from 'react'

/**
 * A única saída para o menu principal, em uma peça só.
 *
 * Quatro telas precisam voltar (editor, profile, configurações e a mesa), e uma
 * delas — a partida em curso — não pode voltar num clique só: sair de um duelo
 * em andamento destrói a simulação inteira. Em vez de dois botões parecidos com
 * comportamentos diferentes, é um botão com uma pergunta opcional, no mesmo
 * vocabulário de confirmação que o menu já usa em `Sair` (EXIT_PROMPT).
 *
 * Sobre o `Escape`: sem pergunta ele volta, que é o que a sala de despedida já
 * fazia. Com pergunta ele só DESARMA, e desarma na fase de captura, porque a
 * mesa (`MatchScreen`) também escuta `Escape` para fechar os painéis — sem a
 * captura, cancelar a saída fecharia o registro junto.
 */

export interface VoltarAoMenuProps {
  /** O caminho de volta. Quem sabe fazê-lo é o `App`. */
  onBack: () => void
  /**
   * Pergunta feita ANTES de sair. Presente: são necessárias duas ações, e a
   * segunda confirma. Ausente: o clique volta direto.
   */
  confirmacao?: string
  /** Recebe o foco na montagem — tela sem foco é tela sem saída no teclado. */
  foco?: boolean
  /**
   * `false` devolve o `Escape` à tela. Existe porque `Escape` é uma tecla só:
   * enquanto um painel ou uma sobreposição estiver aberta, fechá-la é o que a
   * tecla significa, e dois ouvintes disputando a mesma tecla na `window` é
   * exatamente o bug que `CardBrowser` documenta.
   */
  atalhoEsc?: boolean
  /** Posicionamento, que é da tela e não do botão. */
  className?: string
}

export function VoltarAoMenu({
  onBack,
  confirmacao,
  foco = false,
  atalhoEsc = true,
  className,
}: VoltarAoMenuProps): ReactElement {
  const botaoRef = useRef<HTMLButtonElement | null>(null)
  const [armado, setArmado] = useState(false)
  const pergunta = typeof confirmacao === 'string'
  // Onde há pergunta, `Escape` nunca volta: no máximo cancela.
  const escVolta = atalhoEsc && !pergunta

  useEffect(() => {
    if (foco) botaoRef.current?.focus()
  }, [foco])

  useEffect(() => {
    // Desarmado e sem direito à tecla, não há nada a escutar.
    if (!armado && !escVolta) return
    const captura = armado

    function onKeyDown(event: globalThis.KeyboardEvent): void {
      if (event.key !== 'Escape') return
      // Esc num campo de texto é do campo (limpar a busca, sair da edição) e
      // Esc já tratado é de outro dono: nenhum dos dois é pedido de sair da tela.
      if (!armado && (event.defaultPrevented || ehCampoDeTexto(event.target))) return
      event.preventDefault()
      if (armado) {
        event.stopPropagation()
        setArmado(false)
        return
      }
      onBack()
    }

    window.addEventListener('keydown', onKeyDown, captura)
    return () => window.removeEventListener('keydown', onKeyDown, captura)
  }, [armado, escVolta, onBack])

  function acionar(): void {
    if (pergunta && !armado) {
      setArmado(true)
      return
    }
    onBack()
  }

  return (
    <button
      ref={botaoRef}
      type="button"
      aria-label={armado ? confirmacao : 'Voltar ao menu principal'}
      onClick={acionar}
      // Perder o foco cancela: pergunta armada fora da atenção do usuário vira
      // armadilha no próximo clique.
      onBlur={() => setArmado(false)}
      // O peso segue a CONSEQUÊNCIA. Voltar é navegação, não ação: pílula de
      // vidro discreta, que não empata com o botão primário da tela. Armado
      // ele VIROU decisão — aí ganha o tom de perigo (`.mod-voltar[data-armado]`
      // em `design/moderno/moderno.css`), e a mudança de peso é a resposta.
      data-armado={armado ? '' : undefined}
      className={clsx('mod-voltar', className)}
    >
      {armado ? null : <SetaVoltar />}
      <span aria-live="polite">{armado ? confirmacao : 'Menu'}</span>
    </button>
  )
}

/** Campo onde o Esc tem significado próprio. Botão, rádio e caixa não contam. */
function ehCampoDeTexto(alvo: EventTarget | null): boolean {
  if (!(alvo instanceof HTMLElement)) return false
  if (alvo.isContentEditable || alvo instanceof HTMLTextAreaElement || alvo instanceof HTMLSelectElement) return true
  if (!(alvo instanceof HTMLInputElement)) return false
  return !['button', 'checkbox', 'radio', 'range', 'submit', 'reset', 'color', 'file'].includes(alvo.type)
}

function SetaVoltar(): ReactElement {
  return (
    <svg className="mod-voltar__seta" viewBox="0 0 16 16" aria-hidden="true" focusable="false">
      <path
        d="M13 8H3.5M7.5 3.5 3 8l4.5 4.5"
        fill="none"
        stroke="currentColor"
        strokeWidth="1.6"
        strokeLinecap="round"
        strokeLinejoin="round"
      />
    </svg>
  )
}
