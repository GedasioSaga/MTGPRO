/**
 * O modal de zona (defeito 10): clicar no ícone de cemitério/exílio/comando/
 * mão no `PlayerDetailsPanel` abre o conteúdo real dela.
 *
 * Avaliei reusar `card/CardGallery.tsx` e `card/CardModal.tsx` antes de
 * escrever este arquivo (pedido explícito da tarefa) — nenhum dos dois serve:
 * `CardGallery` é uma vitrine estática de design, com cartas sintéticas
 * cravadas no arquivo, sem prop de entrada nenhuma. `CardModal` existe para o
 * CATÁLOGO (`CardBrowser`) e exige `CardSummary`/`oracleId` para buscar
 * legalidade e outras impressões no servidor — uma carta de PARTIDA
 * (`CardView`) não tem `oracleId`, e mostrar "consultando legalidade…" para
 * uma carta que já está em jogo seria informação que não faz sentido aqui.
 * O que sobra em comum é só a moldura (`metal-plate`, portal pro `body`) —
 * pouco o bastante para justificar um componente PRÓPRIO, pequeno, em vez de
 * forçar util alheio a fazer um papel que não é o dele.
 *
 * **A carta aqui é `CardFace`, não `Card`, desde 27/08/2026.** Esta era a
 * última superfície da MESA que desenhava a carta montada em HTML mesmo
 * quando a imagem impressa existia — todas as outras (campo, mão, pilha, log,
 * painel de imagem) já passam por `CardFace`, que tenta a imagem primeiro e
 * só cai na moldura enquanto ela não chega. O usuário pediu "eu quero só
 * imagem"; era aqui que a exceção morava.
 */

import { useEffect, useRef } from 'react'
import type { ReactElement } from 'react'
import { createPortal } from 'react-dom'
import { CardFace } from '../play/CardFace'
import type { CardView } from '../../../types/protocol'

export interface ZoneModalProps {
  title: string
  cards: readonly CardView[]
  /**
   * Mensagem no lugar da grade — usada quando a zona é OCULTA por regra
   * (biblioteca de qualquer um, mão alheia) ou quando o motor simplesmente
   * não modela aquela zona ainda (flashback/extra/sideboard, sempre 0 em
   * `PlayerDetailsPanel.tsx:177-179`). Um clique que abre e explica por que
   * não há nada para ver é melhor que um clique que não faz nada — é
   * exatamente o padrão de bug que este defeito (10) já era: clique morto e
   * sem explicação.
   */
  aviso?: string | null
  onClose: () => void
}

export function ZoneModal({ title, cards, aviso = null, onClose }: ZoneModalProps): ReactElement {
  const painelRef = useRef<HTMLDivElement | null>(null)

  useEffect(() => {
    painelRef.current?.focus()
  }, [])

  useEffect(() => {
    function onKeyDown(event: KeyboardEvent): void {
      if (event.key === 'Escape') onClose()
    }
    window.addEventListener('keydown', onKeyDown)
    return () => window.removeEventListener('keydown', onKeyDown)
  }, [onClose])

  return createPortal(
    <div
      className="fixed inset-0 z-[300] flex items-center justify-center bg-[rgba(6,6,9,0.82)] p-8 backdrop-blur-[2px]"
      onClick={onClose}
    >
      <div
        ref={painelRef}
        tabIndex={-1}
        role="dialog"
        aria-modal="true"
        aria-label={title}
        onClick={(event) => event.stopPropagation()}
        className="metal-plate flex max-h-full w-full max-w-[1100px] flex-col gap-5 overflow-hidden rounded-2xl border border-edge-hair p-8 outline-none"
      >
        <header className="flex shrink-0 items-center justify-between gap-4">
          <h2 className="font-display m-0 text-[22px] leading-none text-ink-strong">{title}</h2>
          <button
            type="button"
            onClick={onClose}
            className="metal-plate caps cursor-pointer rounded-lg px-4 py-2 text-[11px] tracking-wide-caps text-ink hover:brightness-125"
          >
            Fechar
          </button>
        </header>

        <div className="min-h-0 flex-1 overflow-y-auto">
          {aviso !== null ? (
            <p className="text-[13px] text-ink-muted">{aviso}</p>
          ) : cards.length === 0 ? (
            <p className="text-[13px] text-ink-muted">Vazia.</p>
          ) : (
            <div className="grid grid-cols-[repeat(auto-fill,minmax(150px,150px))] justify-start gap-x-5 gap-y-6">
              {cards.map((card) => (
                <CardFace key={card.id} card={card} size="medium" detailOnHover={false} />
              ))}
            </div>
          )}
        </div>
      </div>
    </div>,
    document.body,
  )
}
