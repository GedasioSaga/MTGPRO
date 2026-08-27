import { useEffect } from 'react'
import { useMatchStore } from '../../state/matchStore'

const SPEED_KEYS = [
  { value: 0.5, key: '1' },
  { value: 1, key: '2' },
  { value: 2, key: '3' },
  { value: 4, key: '4' },
] as const

/**
 * Transporte da partida — hoje só o ouvinte de teclado.
 *
 * A pastilha flutuante que este componente desenhava saiu da tela: pausar,
 * avançar um evento e trocar velocidade viraram botões do dock
 * (`forge/panels/DockPanel.tsx`, defeito 3 da análise de jogabilidade), que
 * lê e escreve `matchStore` sozinho, sem passar por aqui.
 *
 * O que sobra é o atalho de teclado (Espaço pausa, → avança, 1-4 velocidade).
 * Ele precisa de um componente sempre montado ENQUANTO A PARTIDA DURA, e não
 * enquanto uma aba específica do dock está aberta — o dock é redimensionável
 * e reempilhável, a aba do jogador pode nem existir no layout dele. Este
 * componente continua sendo esse "sempre montado": `hud/Hud.tsx` já o
 * renderiza sem condição por baixo de `match/MatchScreen.tsx`, e isso não
 * mudou. Por isso ele não devolve mais interface nenhuma — só o efeito.
 */
export function PlaybackBar(): null {
  const playing = useMatchStore((s) => s.playing)
  const connection = useMatchStore((s) => s.connection)
  const pause = useMatchStore((s) => s.pause)
  const resume = useMatchStore((s) => s.resume)
  const setSpeed = useMatchStore((s) => s.setSpeed)
  const step = useMatchStore((s) => s.step)

  const finished = connection === 'done'

  useEffect(() => {
    function onKeyDown(event: KeyboardEvent): void {
      const target = event.target
      const typing =
        target instanceof HTMLElement &&
        (target.tagName === 'INPUT' || target.tagName === 'TEXTAREA' || target.isContentEditable)
      if (typing) return

      if (event.code === 'Space') {
        event.preventDefault()
        if (finished) return
        if (playing) pause()
        else resume()
        return
      }
      if (event.code === 'ArrowRight') {
        event.preventDefault()
        if (!finished) step()
        return
      }
      const found = SPEED_KEYS.find((s) => s.key === event.key)
      if (found) setSpeed(found.value)
    }
    window.addEventListener('keydown', onKeyDown)
    return () => window.removeEventListener('keydown', onKeyDown)
  }, [playing, finished, pause, resume, step, setSpeed])

  return null
}
