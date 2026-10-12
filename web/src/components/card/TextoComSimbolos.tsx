import { Fragment, memo, useMemo } from 'react'
import type { CSSProperties, ReactElement } from 'react'
import clsx from 'clsx'
import type { InlineRun, LoyaltyRun, TextRun } from './cardVisuals'
import { parseRulesText } from './cardVisuals'
import { ManaSymbol } from './ManaCost'
import { classeDaLealdade, rotuloDaLealdade } from './simbolos'
import './card.css'

type EstiloComSym = CSSProperties & { '--sym'?: string }

/** Diâmetro do disco dentro de texto corrido: um pouco acima da altura da
 *  letra, para o símbolo se ler sem empurrar a entrelinha. */
const TAMANHO_PADRAO = '1.1em'

export interface TextoComSimbolosProps {
  /** Texto cru do motor ou do catálogo: `"{1}{B}{R}: ..."`, com `\n` entre linhas. */
  texto: string
  /** Diâmetro CSS de cada disco de mana (vira `--sym`). */
  tamanho?: string
  className?: string
  /**
   * Parêntese em itálico, como lembrete. Desligue onde parêntese não é
   * lembrete: no log, `"Goblin Token (200)"` é o id do objeto.
   */
  lembretes?: boolean
}

/**
 * Texto de regras com os símbolos oficiais no lugar das chaves cruas: `{X}`
 * vira `ManaSymbol`, o custo de lealdade no começo da linha vira o escudo, e o
 * texto entre parênteses sai em itálico (com os símbolos de dentro também).
 *
 * Linhas separadas por `<br>`, não por `\n`: funciona com ou sem
 * `white-space: pre-line` em quem está em volta. É um `span`, então cabe em
 * `<p>`, `<button>` e em outro `span`.
 *
 * `memo` porque o prompt da mesa re-renderiza a cada tique do relógio (250 ms)
 * e o log tem dezenas de linhas: com o mesmo texto, nada é refeito.
 */
export const TextoComSimbolos = memo(function TextoComSimbolos({
  texto,
  tamanho = TAMANHO_PADRAO,
  className,
  lembretes = true,
}: TextoComSimbolosProps): ReactElement {
  const linhas = useMemo(() => parseRulesText(texto), [texto])
  const estilo: EstiloComSym = { '--sym': tamanho }
  return (
    <span className={clsx('mtgc-texto', className)} style={estilo}>
      {linhas.map((runs, indice) => (
        <Fragment key={indice}>
          {indice > 0 ? <br /> : null}
          <TrechosComSimbolos runs={runs} lembretes={lembretes} />
        </Fragment>
      ))}
    </span>
  )
})

export interface TrechosComSimbolosProps {
  /** Uma linha já quebrada por `parseRulesText`. */
  runs: readonly TextRun[]
  lembretes?: boolean
  /** Classe do `<em>` do lembrete; a carta desenhada usa a dela. */
  classeDoLembrete?: string
}

/**
 * Uma linha de texto de regras, sem invólucro: quem chama decide se é `<p>`,
 * `<span>` ou item de lista. É o que `Card.tsx` usa para manter os parágrafos.
 */
export function TrechosComSimbolos({
  runs,
  lembretes = true,
  classeDoLembrete = 'mtgc-texto__lembrete',
}: TrechosComSimbolosProps): ReactElement {
  return (
    <>
      {runs.map((run, indice) => {
        if (run.kind === 'loyalty') return <Lealdade key={indice} run={run} />
        if (run.kind !== 'reminder') return <Trecho key={indice} run={run} />
        const dentro = run.runs.map((interno, i) => <Trecho key={i} run={interno} />)
        return lembretes ? (
          <em key={indice} className={classeDoLembrete}>
            {dentro}
          </em>
        ) : (
          <Fragment key={indice}>{dentro}</Fragment>
        )
      })}
    </>
  )
}

function Trecho({ run }: { run: InlineRun }): ReactElement {
  if (run.kind === 'symbol') return <ManaSymbol token={run.token} />
  return <>{run.text}</>
}

function Lealdade({ run }: { run: LoyaltyRun }): ReactElement {
  const classe = classeDaLealdade(run)
  if (classe === null) return <>{run.text}</>
  return <i role="img" aria-label={rotuloDaLealdade(run)} className={clsx('ms', classe, 'mtgc-lealdade')} />
}
