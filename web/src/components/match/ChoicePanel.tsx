import { useEffect, useMemo, useState } from 'react'
import type { ReactElement } from 'react'
import { clsx } from 'clsx'
import { findPassOption, linkChoiceToHand, useMatchStore } from '../../state/matchStore'
import type { ChoiceOption } from '../../types/protocol'

/**
 * A vez do jogador.
 *
 * Enquanto uma pergunta está em aberto, a thread da partida no servidor está
 * BLOQUEADA esperando (`crates/mtg-server/src/human.rs`) — não é algo que dá
 * para ignorar, é o jogo inteiro parado. Mas a pergunta já não é sempre um
 * painel: o Duels of the Planeswalkers separa as duas coisas que cabiam aqui
 * antes, e agora este arquivo também separa.
 *
 *  1. "Passar" vira um botão flutuante no canto — longe da mão, do jeito que
 *     `docs/bar/dotp-mao-e-terrenos.png` mostra ("Continue" com seta).
 *  2. Uma opção que aponta para uma carta da SUA mão (`PlayLand`/`CastSpell`)
 *     não aparece aqui — ela é a própria carta acendendo em `HandRow`, e o
 *     clique nela É a resposta.
 *  3. O que sobra depois de tirar as duas — mulligan, ordenar bloqueadores,
 *     escolher cor, confirmar gatilho, ativar uma habilidade em campo — não
 *     tem carta que sirva de botão, e continua precisando deste painel.
 *
 * Por isso o painel só se desenha quando sobra alguma coisa: numa janela de
 * prioridade comum (passar ou jogar da mão), ele nem aparece — só o botão de
 * Continuar e a mão acesa.
 */
export function ChoicePanel(): ReactElement | null {
  const choice = useMatchStore((s) => s.choice)
  const view = useMatchStore((s) => s.view)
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

  // Atalho de teclado: 1..9 escolhe a opção correspondente, na posição em que
  // ela está em `choice.options` — a MESMA posição usada no número que este
  // painel mostra, mesmo quando o botão visível não é o de índice 1. Numa
  // partida de Commander a mesma pergunta ("passar?") aparece muitas vezes, e
  // obrigar o mouse a cada uma cansa mais rápido que qualquer outra coisa
  // desta tela — e agora ele também responde por quem passa pela mão.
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

  const passOption = findPassOption(choice)
  // As mesmas opções que `HandRow` já desenhou em cima da carta não se
  // repetem aqui — repetir seria devolver o menu que este redesenho existe
  // para apagar. `choice.player` decide de quem é a mão que conta.
  const handIds = choice !== null ? (view?.hands[choice.player] ?? []) : []
  const onCard = useMemo(() => {
    const links = linkChoiceToHand(choice, handIds)
    const indices = new Set<number>()
    for (const options of links.values()) {
      for (const option of options) indices.add(option.index)
    }
    return indices
  }, [choice, handIds])

  const panelOptions: ChoiceOption[] =
    choice === null
      ? []
      : choice.options.filter((o) => o.index !== passOption?.index && !onCard.has(o.index))

  if (choice === null) return null

  const segundos = Math.ceil(restante / 1000)
  const apertado = restante > 0 && restante < 15_000

  return (
    <>
      {passOption !== null ? (
        <PassButton
          onClick={() => answer(passOption.index)}
          segundos={segundos}
          apertado={apertado}
        />
      ) : null}

      {panelOptions.length > 0 ? (
        <div
          // SEM véu escuro e SEM blur. A primeira versão tinha
          // `bg-black/45 backdrop-blur-[2px]`, e a foto mostrou o problema: a
          // mesa sumia atrás dele. Para "Ficar com esta mão?" tanto faz, mas
          // uma habilidade ativada só se decide OLHANDO o campo — cegar o
          // jogador no instante exato em que ele precisa enxergar é o pior
          // momento possível.
          //
          // `pointer-events-none` no fundo e `auto` no painel: o clique fora
          // não faz nada (o jogo está parado mesmo), mas o hover continua
          // chegando às cartas, então dá para ler uma carta antes de decidir.
          className="pointer-events-none fixed inset-0 z-[95] flex items-end justify-center p-6"
          role="dialog"
          aria-modal="true"
          aria-label={choice.prompt}
        >
          <div className="metal-plate pointer-events-auto w-full max-w-3xl rounded-xl border border-accent/60 p-4 shadow-2xl ring-1 ring-black/50">
            <header className="mb-3 flex items-baseline gap-3">
              <h2 className="font-display text-[18px] text-ink-strong">{choice.prompt}</h2>
              {/* O relógio só mora aqui quando não há botão de Continuar para
                  carregá-lo — as duas nunca mostram o mesmo prazo duas vezes. */}
              {passOption === null ? (
                <span
                  className={clsx(
                    'caps text-hud ml-auto tabular-nums',
                    apertado ? 'text-danger' : 'text-ink-faint',
                  )}
                  title="Passado o prazo, um bot decide por você"
                >
                  {segundos}s
                </span>
              ) : null}
            </header>

            <div className="flex flex-wrap gap-2">
              {panelOptions.map((opcao) => (
                <button
                  key={opcao.index}
                  type="button"
                  // `autoFocus` no primeiro: o teclado tem que ter onde
                  // pousar assim que o painel abre, senão Enter não faz nada
                  // e o jogador acha que travou.
                  autoFocus={opcao.index === panelOptions[0].index}
                  className="metal-plate accent-ring rounded-lg px-3 py-2 text-[13px] text-ink-strong hover:text-accent-bright focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-accent"
                  onClick={() => answer(opcao.index)}
                >
                  {/* O número é a posição em `choice.options`, não nesta
                      lista filtrada — é essa posição que o atalho de teclado
                      1..9 usa, e o dígito tem que continuar batendo com ele
                      mesmo com "Passar" e as cartas da mão fora daqui. */}
                  <span className="caps text-hud mr-2 text-ink-faint">
                    {choice.options.indexOf(opcao) + 1}
                  </span>
                  {opcao.label}
                </button>
              ))}
            </div>
          </div>
        </div>
      ) : null}
    </>
  )
}

interface PassButtonProps {
  onClick: () => void
  segundos: number
  apertado: boolean
}

/**
 * "Continue" com seta, canto inferior direito, longe da mão — a mesma régua
 * do DotP (`docs/bar/dotp-mao-e-terrenos.png`, `dotp-bloqueio.png`): passar a
 * vez e jogar uma carta são DUAS ações, e ficam em dois lugares.
 *
 * `bottom-12` (48px), não `bottom-6`: o MESMO canto tem a pastilha de
 * playback fechada (`Hud.tsx`, `right-3 bottom-2`) — medido ao vivo, ela
 * ocupa até 38px de altura a partir da borda. Em `bottom-6` (24px) as duas
 * caixas se cravavam (14px de sobreposição vertical); 48px deixa ~10px de
 * folga acima da pastilha em qualquer estado dela.
 */
function PassButton({ onClick, segundos, apertado }: PassButtonProps): ReactElement {
  return (
    <button
      type="button"
      onClick={onClick}
      title="Passar a vez"
      className="metal-plate accent-ring pointer-events-auto fixed bottom-12 right-6 z-[94] flex items-center gap-2 rounded-full px-4 py-2.5 text-ink-strong shadow-2xl transition-transform hover:scale-105 hover:text-accent-bright focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-accent"
    >
      <span className="caps text-hud text-[13px]">Continuar</span>
      <ArrowIcon className="size-4" />
      <span
        className={clsx(
          'caps text-hud tabular-nums text-[11px]',
          apertado ? 'text-danger' : 'text-ink-faint',
        )}
        title="Passado o prazo, um bot decide por você"
      >
        {segundos}s
      </span>
    </button>
  )
}

function ArrowIcon({ className }: { className?: string }): ReactElement {
  return (
    <svg
      viewBox="0 0 24 24"
      fill="none"
      stroke="currentColor"
      strokeWidth={2.4}
      strokeLinecap="round"
      strokeLinejoin="round"
      className={className}
      aria-hidden="true"
      focusable="false"
    >
      <path d="M4 12h16M13 5l7 7-7 7" />
    </svg>
  )
}
