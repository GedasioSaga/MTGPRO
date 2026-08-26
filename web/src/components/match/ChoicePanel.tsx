import { useEffect, useState } from 'react'
import type { ReactElement } from 'react'
import { clsx } from 'clsx'
import { useMatchStore } from '../../state/matchStore'

/**
 * A vez do jogador.
 *
 * Enquanto este painel está na tela, a thread da partida no servidor está
 * BLOQUEADA esperando (`crates/mtg-server/src/human.rs`) — não é um diálogo
 * que dá para ignorar, é o jogo inteiro parado. Por isso ele é modal de fato:
 * cobre a mesa com um véu, prende o foco no primeiro botão e mostra o relógio
 * que o servidor mandou. Passado o prazo, um bot decide no lugar do jogador,
 * e é melhor ele ver isso chegando do que descobrir depois.
 *
 * O painel NÃO decide o que é legal: ele desenha o que veio em `options` e
 * devolve o índice. Toda a régua de regras fica no motor — se o cliente
 * pudesse propor uma ação, as regras teriam duas fontes de verdade e a que o
 * usuário controla seria a mais fácil de corromper.
 */
export function ChoicePanel(): ReactElement | null {
  const choice = useMatchStore((s) => s.choice)
  const answer = useMatchStore((s) => s.answerChoice)
  const [restante, setRestante] = useState(0)

  // Relógio próprio, ancorado no instante em que a pergunta chegou. Contar em
  // cima de `timeoutMs` direto daria um relógio que reinicia a cada render.
  useEffect(() => {
    if (choice === null) return
    const fim = Date.now() + choice.timeoutMs
    setRestante(choice.timeoutMs)
    const id = setInterval(() => {
      const resta = Math.max(0, fim - Date.now())
      setRestante(resta)
      if (resta === 0) clearInterval(id)
    }, 250)
    return () => clearInterval(id)
  }, [choice])

  // Atalho de teclado: 1..9 escolhe a opção correspondente. Numa partida de
  // Commander a mesma pergunta ("passar?") aparece muitas vezes, e obrigar o
  // mouse a cada uma cansa mais rápido que qualquer outra coisa desta tela.
  useEffect(() => {
    if (choice === null) return
    const aoTeclar = (evento: KeyboardEvent): void => {
      const n = Number.parseInt(evento.key, 10)
      if (Number.isNaN(n) || n < 1 || n > choice.options.length) return
      evento.preventDefault()
      answer(choice.options[n - 1].index)
    }
    window.addEventListener('keydown', aoTeclar)
    return () => window.removeEventListener('keydown', aoTeclar)
  }, [choice, answer])

  if (choice === null) return null

  const segundos = Math.ceil(restante / 1000)
  const apertado = restante > 0 && restante < 15_000

  return (
    <div
      // SEM véu escuro e SEM blur. A primeira versão tinha
      // `bg-black/45 backdrop-blur-[2px]`, e a foto mostrou o problema: a mesa
      // sumia atrás dele. Para "Ficar com esta mão?" tanto faz, mas "Sua vez
      // de agir" só se decide OLHANDO o campo — cegar o jogador no instante
      // exato em que ele precisa enxergar é o pior momento possível.
      //
      // `pointer-events-none` no fundo e `auto` no painel: o clique fora não
      // faz nada (o jogo está parado mesmo), mas o hover continua chegando às
      // cartas, então dá para ler o texto de uma carta antes de decidir.
      className="pointer-events-none fixed inset-0 z-[95] flex items-end justify-center p-6"
      role="dialog"
      aria-modal="true"
      aria-label={choice.prompt}
    >
      <div className="metal-plate pointer-events-auto w-full max-w-3xl rounded-xl border border-accent/60 p-4 shadow-2xl ring-1 ring-black/50">
        <header className="mb-3 flex items-baseline gap-3">
          <h2 className="font-display text-[18px] text-ink-strong">{choice.prompt}</h2>
          <span
            className={clsx(
              'caps text-hud ml-auto tabular-nums',
              apertado ? 'text-danger' : 'text-ink-faint',
            )}
            title="Passado o prazo, um bot decide por você"
          >
            {segundos}s
          </span>
        </header>

        <div className="flex flex-wrap gap-2">
          {choice.options.map((opcao, posicao) => (
            <button
              key={opcao.index}
              type="button"
              // `autoFocus` no primeiro: o teclado tem que ter onde pousar
              // assim que o painel abre, senão Enter não faz nada e o jogador
              // acha que travou.
              autoFocus={posicao === 0}
              className="metal-plate accent-ring rounded-lg px-3 py-2 text-[13px] text-ink-strong hover:text-accent-bright focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-accent"
              onClick={() => answer(opcao.index)}
            >
              <span className="caps text-hud mr-2 text-ink-faint">{posicao + 1}</span>
              {opcao.label}
            </button>
          ))}
        </div>
      </div>
    </div>
  )
}
