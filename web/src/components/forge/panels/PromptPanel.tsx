/**
 * O painel de prompt — o mais importante da tela (`VPrompt.java:125-142`).
 *
 * Barra cinza com a situação corrente, corpo de texto grande com o estado do
 * turno, e exatamente dois botões — "OK" e "Cancel"/"End Turn"
 * (`VPrompt.java:137-139`). `Escape` aciona o botão da direita
 * (`VPrompt.java:74-85`).
 *
 * É AQUI que a decisão do jogador mora agora — o painel flutuante que
 * cobria a mão saiu (`components/match/ChoicePanel.tsx`, apagado). Com uma
 * `ChoiceFrame` em aberto:
 *
 *  - opções que tocam uma carta (mão ou campo, via `ChoiceOption.objects`)
 *    NÃO aparecem aqui — são a própria carta acendendo (`play/CardPanel.tsx`,
 *    `hand/Hand.tsx`) e o clique nela É a resposta;
 *  - a opção que passa a prioridade vira o botão da direita, com o rótulo
 *    "End Turn"/"Cancel" que `ForgeMatch` já decide (VPrompt.java:80);
 *  - uma decisão binária pura sem opção de passar (mulligan: "Ficar"/"Novo
 *    sete") cai direto nos dois botões, cada um com o texto que o servidor
 *    mandou para aquela opção — não faz sentido rotular isso "OK"/"Cancel"
 *    genéricos quando o servidor já disse o nome certo;
 *  - o que sobra (mais de duas opções sem carta e sem "passar" — escolher
 *    cor, ordenar bloqueadores) vira lista rolável ACIMA dos botões, nunca
 *    um painel cobrindo a mesa.
 */

import { useEffect, useState } from 'react'
import type { ReactElement } from 'react'
import type { CSSProperties } from 'react'
import { clsx } from 'clsx'
import { motion, useReducedMotion } from 'motion/react'
import { EASE } from '../../../fx/fxMotion'
import type { ChoiceFrame, ChoiceOption } from '../../../types/protocol'
import type { PanelProps, MatchState } from '../types'
import { SKIN, FONT_SIZE, FORGE_FONT_STACK } from '../skin'
import './panels.css'

export interface PromptPanelProps extends PanelProps {
  /** Rótulo da barra cinza (VPrompt.java:130). Ver nota acima. */
  title?: string
  /** Rótulo do botão da direita quando ele é a opção de PASSAR a prioridade
   *  (VPrompt.java:80) — "End Turn" quando é sua prioridade, "Cancel" fora
   *  disso. Decidir QUANDO trocar é do chamador (`ForgeMatch`); uma decisão
   *  binária pura (mulligan) ignora este texto e usa o rótulo que o próprio
   *  servidor mandou para a opção, que é mais específico. */
  cancelLabel?: string
  /** A pergunta em aberto, ou `null` sem decisão pendente — os botões ficam
   *  desabilitados: sem `ChoiceFrame` não há `index` nenhum para responder. */
  choice: ChoiceFrame | null
  /** A opção que passa a prioridade, dentro de `choice.options` — `null`
   *  quando esta pergunta não tem uma (mulligan, cor, ordem de bloqueio).
   *  Calculada em `ForgeMatch` (`findPassOption`, `state/matchStore.ts`)
   *  porque é a MESMA opção que o botão "End Turn" do dock usa — duas
   *  contas divergentes aqui seria o clássico bug de duas fontes de verdade. */
  passOption: ChoiceOption | null
  /** Responde a pergunta. `index` é posição em `choice.options`. */
  onAnswer: (index: number) => void
}

function isTyping(target: EventTarget | null): boolean {
  return (
    target instanceof HTMLElement &&
    (target.tagName === 'INPUT' || target.tagName === 'TEXTAREA' || target.isContentEditable)
  )
}

export function PromptPanel({
  match,
  title,
  cancelLabel = 'Cancel',
  choice,
  passOption,
  onAnswer,
}: PromptPanelProps): ReactElement {
  // Opções que NÃO são a de passar e NÃO tocam nenhuma carta (objects vazio)
  // — essas duas categorias já têm representação própria (o botão da
  // direita e o realce na carta) e repeti-las aqui seria o mesmo menu
  // aparecendo duas vezes.
  const panelOptions: ChoiceOption[] =
    choice === null
      ? []
      : choice.options.filter((o) => o.objects.length === 0 && o.index !== passOption?.index)

  // Binário puro: exatamente duas opções, nenhuma delas "passar" — cabem
  // inteiras nos dois botões principais (ex.: mulligan "Ficar"/"Mulligar").
  const isBinary = passOption === null && panelOptions.length === 2
  const okOption = panelOptions[0] ?? null
  const cancelOption = isBinary ? panelOptions[1] : passOption
  // "Muitas opções" (escolher cor, ordenar bloqueadores): sobra pra lista
  // rolável ACIMA dos botões — nunca um painel cobrindo a mesa.
  const listOptions = !isBinary && panelOptions.length > 1 ? panelOptions : []

  const okLabel = okOption?.label ?? 'OK'
  // A opção de passar usa o rótulo Forge (End Turn/Cancel) que `ForgeMatch`
  // decide; qualquer outra decisão binária usa o texto que o servidor mandou
  // para ELA, que é mais específico que um "Cancel" genérico.
  const cancelLabelResolved =
    cancelOption === null
      ? cancelLabel
      : cancelOption.index === passOption?.index
        ? cancelLabel
        : cancelOption.label

  const okDisabled = okOption === null
  const cancelDisabled = cancelOption === null

  function handleOk(): void {
    if (okOption !== null) onAnswer(okOption.index)
  }

  function handleCancel(): void {
    if (cancelOption !== null) onAnswer(cancelOption.index)
  }

  // Atalho de teclado: 1..9 escolhe a opção correspondente na posição em que
  // ela está em `choice.options` — a MESMA posição que o número ao lado de
  // cada botão da lista mostra (herdado do antigo `ChoicePanel`, que já
  // fazia isto para não obrigar o mouse numa pergunta que se repete a
  // partida inteira). Enter confirma a opção do botão OK; Escape aciona o
  // da direita (VPrompt.java:74-85).
  useEffect(() => {
    function handleKeyDown(event: KeyboardEvent): void {
      if (isTyping(event.target)) return

      if (event.key === 'Escape') {
        if (cancelOption !== null) onAnswer(cancelOption.index)
        return
      }
      if (event.key === 'Enter') {
        if (okOption !== null) onAnswer(okOption.index)
        return
      }
      if (choice === null) return
      const n = Number.parseInt(event.key, 10)
      if (Number.isNaN(n) || n < 1 || n > choice.options.length) return
      event.preventDefault()
      onAnswer(choice.options[n - 1].index)
    }
    window.addEventListener('keydown', handleKeyDown)
    return () => window.removeEventListener('keydown', handleKeyDown)
  }, [choice, okOption, cancelOption, onAnswer])

  // Relógio próprio, ancorado no instante em que a pergunta chegou — contar
  // em cima de `timeoutMs` direto daria um relógio que reinicia a cada
  // render. Passado o prazo um bot decide (`crates/mtg-server/src/human.rs`);
  // o jogador precisa ver isso chegando.
  const [remainingMs, setRemainingMs] = useState(0)
  useEffect(() => {
    if (choice === null) return
    const fim = Date.now() + choice.timeoutMs
    setRemainingMs(choice.timeoutMs)
    const id = window.setInterval(() => {
      const resta = Math.max(0, fim - Date.now())
      setRemainingMs(resta)
      if (resta === 0) window.clearInterval(id)
    }, 250)
    return () => window.clearInterval(id)
  }, [choice])

  const view = match.view
  const priorityName = view.priorityPlayer !== null ? seatName(match, view.priorityPlayer) : '—'
  const activeName = seatName(match, view.activePlayer)
  const stackLabel = view.stack.length === 0 ? 'Empty' : String(view.stack.length)
  const segundos = Math.ceil(remainingMs / 1000)
  const apertado = remainingMs > 0 && remainingMs < 15_000

  const chrome: CSSProperties = {
    background: SKIN.THEME.css,
    color: SKIN.TEXT.css,
    fontFamily: FORGE_FONT_STACK,
    fontSize: FONT_SIZE.default,
  }
  const barStyle: CSSProperties = {
    background: `linear-gradient(180deg, ${SKIN.INACTIVE.css}, #2b2b2b)`,
    borderBottom: `1px solid ${SKIN.BORDERS.css}`,
  }

  return (
    <div className="forgePanel forgePrompt" style={chrome}>
      <div className="forgePrompt__bar" style={barStyle}>
        {title ?? view.stepLabel}
      </div>

      <div className="forgePrompt__body" style={{ fontSize: FONT_SIZE.prompt }}>
        {choice !== null ? (
          <p className="forgePrompt__line forgePrompt__question">{choice.prompt}</p>
        ) : view.prompt !== null ? (
          <p className="forgePrompt__line">{view.prompt}</p>
        ) : null}
        <p className="forgePrompt__line">Priority: {priorityName}</p>
        <p className="forgePrompt__line">
          Turn: {view.turn} ({activeName})
        </p>
        <p className="forgePrompt__line">Phase: {view.stepLabel}</p>
        <p className="forgePrompt__line">Stack: {stackLabel}</p>
      </div>

      {/* O relógio fica FORA do corpo rolável, e isso não é detalhe de estilo.
          Dentro dele, com a mesa cheia, a linha do prazo caía abaixo da dobra e
          aparecia cortada ao meio na borda de rolagem — um prazo que só se lê
          rolando não serve como prazo. Aqui ele é `flex: none`, encostado nos
          botões, e some junto com a pergunta. */}
      {choice !== null ? (
        <p className={clsx('forgePrompt__timer', apertado && 'forgePrompt__timer--tight')}>
          {segundos}s — sem resposta, um bot decide por você
        </p>
      ) : null}

      {listOptions.length > 0 ? (
        <div className="forgePrompt__optionList" role="menu">
          {listOptions.map((option) => (
            <button
              key={option.index}
              type="button"
              role="menuitem"
              className="forgePrompt__optionBtn"
              onClick={() => onAnswer(option.index)}
            >
              {/* A posição em `choice.options`, não nesta lista filtrada — é
                  essa posição que o atalho de teclado 1..9 usa, e o dígito
                  tem que continuar batendo com ela mesmo com "passar" e as
                  cartas da mão/campo fora daqui. */}
              <span className="forgePrompt__optionNum">
                {choice !== null ? choice.options.indexOf(option) + 1 : ''}
              </span>
              {option.label}
            </button>
          ))}
        </div>
      ) : null}

      <div className="forgePrompt__actions">
        <PromptButton label={okLabel} tone="primary" onClick={handleOk} disabled={okDisabled} />
        <PromptButton
          label={cancelLabelResolved}
          tone="secondary"
          onClick={handleCancel}
          disabled={cancelDisabled}
        />
      </div>
    </div>
  )
}

function seatName(match: MatchState, id: number): string {
  return match.seats.find((seat) => seat.id === id)?.name ?? `Player ${id + 1}`
}

function PromptButton({
  label,
  tone,
  onClick,
  disabled = false,
}: {
  label: string
  tone: 'primary' | 'secondary'
  onClick: () => void
  disabled?: boolean
}): ReactElement {
  const reduceMotion = useReducedMotion() === true

  return (
    <motion.button
      type="button"
      className={`forgePrompt__btn forgePrompt__btn--${tone}`}
      onClick={onClick}
      disabled={disabled}
      title={disabled ? 'Nenhuma decisão pendente' : undefined}
      whileTap={reduceMotion || disabled ? undefined : { scale: 0.96 }}
      transition={{ duration: 0.1, ease: EASE.out }}
    >
      {label}
    </motion.button>
  )
}
