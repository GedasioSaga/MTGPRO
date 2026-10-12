import { clsx } from 'clsx'
import { motion } from 'motion/react'
import type { Transition } from 'motion/react'
import { useCallback, useEffect, useId, useRef, useState } from 'react'
import type { CSSProperties, KeyboardEvent, ReactElement } from 'react'
import { estiloCascata, useMovimentoReduzido } from '../../design/moderno'
import { exitApp } from './exitApp'
import { EXIT_PROMPT, MENU_ITEMS } from './menuItems'
import type { MenuId, MenuItem } from './menuItems'

/**
 * As cinco opções.
 *
 * `<nav><ul><li><button>` e nada de `role="menu"`: aquilo é contrato de
 * menubar de aplicação, muda o modo do leitor de tela e importa um teclado que
 * não queremos. Isto é navegação de página, e o padrão dela é lista vertical.
 *
 * A lista é UMA parada de tab (roving tabindex). Componente burro: ele desenha
 * e avisa; quem decide para onde a escolha leva é o `App`.
 *
 * O realce de vidro é UM elemento só (`layoutId`): ele desliza de item em item
 * quando o ponteiro anda e salta, sem animação, quando quem anda é o teclado —
 * seta é ação de cem vezes por dia, e animação nela só atrasa o olho. Em
 * repouso ele fica no item do foco (o `Duelo`, na abertura), que é o que o
 * Enter escolheria.
 */

/** O realce alcança o item novo sem quicar e retoma do meio se interrompido. */
const MOLA_REALCE: Transition = { type: 'spring', visualDuration: 0.26, bounce: 0.08 }
const SEM_ANIMACAO: Transition = { duration: 0 }

type Origem = 'ponteiro' | 'teclado'

export interface MenuNavProps {
  /** O item que venceu a escolha; os outros quatro saem de cena na ignição. */
  chosen: MenuId | null
  /** Item que recebe o foco na montagem, ao voltar de uma sala. */
  returnFocus: MenuId | null
  onChoose: (id: MenuId) => void
  /** Saída negada pelo navegador: não há janela para fechar. */
  onFarewell: () => void
  /** A fonte chegou: os itens entram em cascata a partir de `cascata`. */
  entrou: boolean
  cascata: number
}

function indexOfId(id: MenuId | null): number {
  if (id === null) return -1
  return MENU_ITEMS.findIndex((item) => item.id === id)
}

/** Próximo item cuja inicial casa, começando DEPOIS do atual (ciclo completo). */
function indexByInitial(letter: string, from: number): number {
  const upper = letter.toUpperCase()
  for (let step = 1; step <= MENU_ITEMS.length; step += 1) {
    const index = (from + step) % MENU_ITEMS.length
    if (MENU_ITEMS[index].initial === upper) return index
  }
  return -1
}

export function MenuNav({
  chosen,
  returnFocus,
  onChoose,
  onFarewell,
  entrou,
  cascata,
}: MenuNavProps): ReactElement {
  const ids = useId()
  const reduzido = useMovimentoReduzido()
  const buttonsRef = useRef<(HTMLButtonElement | null)[]>([])
  const [focusIndex, setFocusIndex] = useState(() => Math.max(indexOfId(returnFocus), 0))
  const [hoverIndex, setHoverIndex] = useState<number | null>(null)
  const [origem, setOrigem] = useState<Origem>('teclado')
  const [confirmingExit, setConfirmingExit] = useState(false)

  const ativo = hoverIndex ?? focusIndex
  const transicaoRealce = reduzido || origem === 'teclado' ? SEM_ANIMACAO : MOLA_REALCE

  const focusAt = useCallback((index: number): void => {
    // Teclado manda: o realce para de seguir o ponteiro até ele andar de novo.
    setOrigem('teclado')
    setHoverIndex(null)
    setFocusIndex(index)
    buttonsRef.current[index]?.focus()
  }, [])

  // Voltar de uma sala devolve o foco ao item de origem. Na primeira montagem
  // `returnFocus` é nulo e NADA recebe foco — roubo de foco é hostil.
  useEffect(() => {
    const index = indexOfId(returnFocus)
    if (index === -1) return
    buttonsRef.current[index]?.focus()
  }, [returnFocus])

  const activate = useCallback(
    (item: MenuItem): void => {
      if (item.kind !== 'exit') {
        onChoose(item.id)
        return
      }

      // Fechar sem confirmar é hostil, e um modal contradiz uma tela sem
      // caixas. A confirmação mora na própria sublinha, e o foco não sai daqui.
      if (!confirmingExit) {
        setConfirmingExit(true)
        return
      }
      setConfirmingExit(false)
      void exitApp().then((closed) => {
        if (!closed) onFarewell()
      })
    },
    [confirmingExit, onChoose, onFarewell],
  )

  // Foco inicial existe, mas ninguém o toma: a lista só recebe o foco quando o
  // usuário pede por ela. Não há campo de texto nesta tela, então a seta pode
  // ser capturada sem checar se alguém está digitando.
  useEffect(() => {
    function onWindowKey(event: globalThis.KeyboardEvent): void {
      if (event.key !== 'ArrowDown' && event.key !== 'ArrowUp') return
      if (event.ctrlKey || event.metaKey || event.altKey) return
      const active = document.activeElement
      if (active !== null && buttonsRef.current.includes(active as HTMLButtonElement)) return
      event.preventDefault()
      setOrigem('teclado')
      setHoverIndex(null)
      buttonsRef.current[focusIndex]?.focus()
    }
    window.addEventListener('keydown', onWindowKey)
    return () => window.removeEventListener('keydown', onWindowKey)
  }, [focusIndex])

  const move = useCallback(
    (index: number): void => {
      setConfirmingExit(false)
      focusAt(index)
    },
    [focusAt],
  )

  // Teclado voltou a mandar (Tab, Enter, Espaço, Esc — as setas já passam por
  // `focusAt`): o realce larga o item sob o ponteiro e volta ao do foco, que é
  // o que a tecla vai acionar. Só o ponteiro andando o leva de novo.
  function soltarPonteiroPeloTeclado(): void {
    if (hoverIndex === null) return
    setOrigem('teclado')
    setHoverIndex(null)
  }

  function onKeyDown(event: KeyboardEvent<HTMLUListElement>): void {
    if (event.ctrlKey || event.metaKey || event.altKey) return
    soltarPonteiroPeloTeclado()
    const last = MENU_ITEMS.length - 1

    switch (event.key) {
      case 'ArrowDown':
        event.preventDefault()
        move(focusIndex === last ? 0 : focusIndex + 1)
        return
      case 'ArrowUp':
        event.preventDefault()
        move(focusIndex === 0 ? last : focusIndex - 1)
        return
      case 'Home':
        event.preventDefault()
        move(0)
        return
      case 'End':
        event.preventDefault()
        move(last)
        return
      case 'Escape':
        // Esc não é tecla de sair: no menu ele não faz nada, e só cancela a
        // confirmação de saída.
        if (confirmingExit) {
          event.preventDefault()
          setConfirmingExit(false)
        }
        return
      default:
        break
    }

    if (event.key.length !== 1) return
    const target = indexByInitial(event.key, focusIndex)
    if (target === -1) return
    event.preventDefault()
    move(target)
  }

  function seguirPonteiro(index: number): void {
    // Depois da escolha o realce fica no escolhido: é ele que acende.
    if (chosen !== null || hoverIndex === index) return
    setOrigem('ponteiro')
    setHoverIndex(index)
  }

  function soltarPonteiro(): void {
    if (chosen !== null || hoverIndex === null) return
    setOrigem('ponteiro')
    setHoverIndex(null)
  }

  return (
    <nav className="menu-nav" aria-label="Menu principal">
      <ul className="menu-nav__lista" onKeyDown={onKeyDown} onPointerLeave={soltarPonteiro}>
        {MENU_ITEMS.map((item, index) => {
          const labelId = `${ids}-${item.id}-label`
          const subId = `${ids}-${item.id}-sub`
          const armed = item.kind === 'exit' && confirmingExit
          return (
            <li
              key={item.id}
              className="menu-item"
              data-kind={item.kind}
              // O peso é do DADO (`menuItems.ts`); armado, o item PARA DE
              // RECUAR — não vira o principal. Quem carrega a pergunta é a
              // sublinha (EXIT_PROMPT), não o rótulo.
              data-rank={armed ? 'normal' : item.rank}
              data-chosen={chosen === item.id}
              // `--i` escalona a SAÍDA na ignição; a entrada é do filho.
              style={{ '--i': index } as CSSProperties}
              onPointerMove={() => seguirPonteiro(index)}
            >
              <div
                className={entrou ? 'mod-entrada' : 'menu-espera'}
                style={estiloCascata(cascata + index)}
              >
                <button
                  ref={(node) => {
                    buttonsRef.current[index] = node
                  }}
                  type="button"
                  className="menu-item__botao mod-pressionavel"
                  tabIndex={index === focusIndex ? 0 : -1}
                  aria-labelledby={labelId}
                  aria-describedby={subId}
                  onFocus={() => {
                    setFocusIndex(index)
                    // Foco que chega por Tab num item diferente do que está
                    // sob o ponteiro. O clique foca o próprio item apontado,
                    // e aí não há o que soltar.
                    if (hoverIndex !== index) soltarPonteiroPeloTeclado()
                  }}
                  onClick={() => activate(item)}
                >
                  {ativo === index ? (
                    <motion.span
                      layoutId="menu-realce"
                      className={clsx('menu-realce', armed && 'menu-realce--perigo')}
                      transition={transicaoRealce}
                      aria-hidden="true"
                    >
                      <span className="menu-realce__seta">→</span>
                    </motion.span>
                  ) : null}
                  <span className="menu-item__rotulo" id={labelId}>
                    {item.label}
                  </span>
                  <span
                    className="menu-item__sub"
                    id={subId}
                    data-armed={armed}
                    aria-live={item.kind === 'exit' ? 'polite' : undefined}
                  >
                    {armed ? EXIT_PROMPT : item.subline}
                  </span>
                </button>
              </div>
            </li>
          )
        })}
      </ul>
    </nav>
  )
}
