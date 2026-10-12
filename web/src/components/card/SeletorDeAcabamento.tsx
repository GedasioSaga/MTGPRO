import { clsx } from 'clsx'
import { useRef } from 'react'
import type { KeyboardEvent, ReactElement } from 'react'
import { AmostraDeFoil } from './CamadaFoil'
import type { Acabamento, OpcaoDeAcabamento } from './acabamento'
import './seletorDeAcabamento.css'

export interface SeletorDeAcabamentoProps {
  /** Os acabamentos que a impressão tem (`opcoesDeAcabamento`). */
  opcoes: readonly OpcaoDeAcabamento[]
  /** O escolhido; `null` é o normal. */
  valor: Acabamento | null
  onEscolher: (acabamento: Acabamento | null) => void
  /** Nome do grupo para leitor de tela. */
  rotulo: string
}

/**
 * Os acabamentos de UMA impressão, como um grupo de escolha única.
 *
 * Só aparece o que a impressão tem de verdade (`card/acabamento.ts`): oferecer
 * um galaxy foil de uma carta que nunca saiu em galaxy seria prometer uma carta
 * que não existe. Com uma opção só, o grupo continua lá (é a informação "esta
 * impressão só saiu assim"), marcado e sem ter para onde ir.
 *
 * Teclado como abas: o grupo é UMA parada do Tab, as setas trocam e a troca vale
 * na hora, Home e End vão às pontas. A amostra de cada chip passa um reflexo
 * no hover/foco (`foil.css`), e o desenho do chip é o da `mod-pilula` dos
 * chips de coleção da galeria, ciano quando escolhido.
 */
export function SeletorDeAcabamento({ opcoes, valor, onEscolher, rotulo }: SeletorDeAcabamentoProps): ReactElement {
  const grupoRef = useRef<HTMLDivElement | null>(null)
  const atual = Math.max(
    0,
    opcoes.findIndex((o) => o.id === valor),
  )

  function irPara(indice: number): void {
    const destino = opcoes[indice]
    if (destino === undefined) return
    onEscolher(destino.id)
    // O foco acompanha a escolha, como numa fileira de abas.
    grupoRef.current?.querySelectorAll<HTMLButtonElement>('[role="radio"]')[indice]?.focus()
  }

  function aoTeclar(evento: KeyboardEvent<HTMLDivElement>): void {
    const ultimo = opcoes.length - 1
    let destino: number | null = null
    if (evento.key === 'ArrowRight' || evento.key === 'ArrowDown') destino = atual === ultimo ? 0 : atual + 1
    else if (evento.key === 'ArrowLeft' || evento.key === 'ArrowUp') destino = atual === 0 ? ultimo : atual - 1
    else if (evento.key === 'Home') destino = 0
    else if (evento.key === 'End') destino = ultimo
    if (destino === null) return
    evento.preventDefault()
    irPara(destino)
  }

  return (
    <div ref={grupoRef} role="radiogroup" aria-label={rotulo} className="acabamentos" onKeyDown={aoTeclar}>
      {opcoes.map((opcao, indice) => {
        const marcado = indice === atual
        return (
          <button
            key={opcao.id ?? 'normal'}
            type="button"
            role="radio"
            aria-checked={marcado}
            tabIndex={marcado ? 0 : -1}
            onClick={() => irPara(indice)}
            className={clsx(
              'mod-pilula mod-pressionavel foil-gatilho acabamentos__opcao',
              marcado && 'mod-pilula--ciano',
            )}
          >
            {opcao.estilo === null ? (
              <span className="acabamentos__sem-brilho" aria-hidden="true" />
            ) : (
              <AmostraDeFoil acabamento={opcao.id} />
            )}
            {opcao.rotulo}
          </button>
        )
      })}
    </div>
  )
}
