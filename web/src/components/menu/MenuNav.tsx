import { useCallback, useEffect, useId, useRef, useState } from 'react'
import type { CSSProperties, KeyboardEvent, ReactElement } from 'react'
import type { FxPoint } from '../../fx/fxTypes'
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
 */

/** Deslocamento do trilho até o centro dele, para o rastro da ignição sair de
 *  onde a luz está e não do canto do botão. */
const RAIL_HALF_PX = 2

export interface MenuNavProps {
  /** O item que venceu a escolha; os outros quatro saem de cena na ignição. */
  chosen: MenuId | null
  /** Item que recebe o foco na montagem, ao voltar de uma sala. */
  returnFocus: MenuId | null
  onChoose: (id: MenuId, origin: FxPoint) => void
  /** Saída negada pelo navegador: não há janela para fechar. */
  onFarewell: () => void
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

export function MenuNav({ chosen, returnFocus, onChoose, onFarewell }: MenuNavProps): ReactElement {
  const ids = useId()
  const buttonsRef = useRef<(HTMLButtonElement | null)[]>([])
  const [focusIndex, setFocusIndex] = useState(() => Math.max(indexOfId(returnFocus), 0))
  const [confirmingExit, setConfirmingExit] = useState(false)

  const focusAt = useCallback((index: number): void => {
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
    (item: MenuItem, index: number): void => {
      const button = buttonsRef.current[index]
      if (item.kind !== 'exit') {
        const box = button?.getBoundingClientRect()
        const origin: FxPoint =
          box === undefined
            ? { x: 0, y: 0 }
            : { x: box.left + RAIL_HALF_PX, y: box.top + box.height / 2 }
        onChoose(item.id, origin)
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

  function onKeyDown(event: KeyboardEvent<HTMLUListElement>): void {
    if (event.ctrlKey || event.metaKey || event.altKey) return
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

  return (
    <nav className="menu-nav" aria-label="Menu principal">
      <ul className="menu-nav__list" onKeyDown={onKeyDown}>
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
              // sublinha (EXIT_PROMPT), não o rótulo, e mandar `Sair` a
              // `primary` daria um salto de tipo e disputaria a primazia com
              // `Duelo` no exato instante em que o usuário precisa ler.
              data-rank={armed ? 'normal' : item.rank}
              data-chosen={chosen === item.id}
              style={{ '--i': index } as CSSProperties}
            >
              <button
                ref={(node) => {
                  buttonsRef.current[index] = node
                }}
                type="button"
                className="menu-item__hit"
                tabIndex={index === focusIndex ? 0 : -1}
                aria-labelledby={labelId}
                aria-describedby={subId}
                onFocus={() => setFocusIndex(index)}
                onClick={() => activate(item, index)}
              >
                <span className="menu-item__rail" aria-hidden="true" />
                <span className="menu-item__line">
                  <span className="menu-item__label" id={labelId}>
                    {item.label}
                  </span>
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
            </li>
          )
        })}
      </ul>
    </nav>
  )
}
